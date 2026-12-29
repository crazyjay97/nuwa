//! Direct USB flashing for locally built 1698W applications.
mod download;
mod package;
mod usb;
mod wire;

use crate::{fail, project, Result};
use package::Package;
use std::{
    collections::VecDeque,
    fs,
    io::{self, IsTerminal, Write},
    path::PathBuf,
    time::{Duration, Instant},
};

pub const HELP: &str = "Nuwa / Cat.1 USB flash (1698W F8D_A / F9D_A)

  nuwa cat1 flash --probe              Read AT+CGMR only
  nuwa cat1 flash --check [FILE.binpkg]  Validate locally without opening USB
  nuwa cat1 flash [FILE.binpkg]          Confirm, replace APP0, verify and reboot
  nuwa cat1 flash --recover [FILE.binpkg]  Retry APP0 from Boot mode after interruption
  nuwa cat1 flash --yes [FILE.binpkg]    Skip the interactive confirmation

Without a file, use the project's single application package in gccout/.
Connect one powered badge in AT mode. Close other USB and serial tools.
Recovery checks the installed AP and rewrites APP0 from byte zero.
A recognized previous agent is reset first, then AT and ROM are checked.
Only the standard application partition 0x00A71000..0x00D24FFF is erased.
This command does not build the project or download firmware.";

const AGENT: &[u8] = include_bytes!("../assets/ec718m_agentboot_usb.bin");
const APP_START: u32 = 0x00a71000;
const APP_SIZE: usize = 0x2b4000;
fn word(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}

enum Packet {
    Bytes(Vec<u8>),
    Timeout,
    Disconnected,
}
trait Transport {
    fn send(&mut self, bytes: &[u8]) -> Result<()>;
    fn receive(&mut self, timeout: Duration) -> Result<Packet>;
    fn pause(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

struct Stream<T> {
    io: T,
    buffered: VecDeque<u8>,
}
impl<T: Transport> Stream<T> {
    fn new(io: T) -> Self {
        Self {
            io,
            buffered: VecDeque::new(),
        }
    }
    fn send(&mut self, data: &[u8]) -> Result<()> {
        // Host USB transfers are capped at 64 B even on high-speed devices.
        for packet in data.chunks(64) {
            self.io.send(packet)?;
        }
        Ok(())
    }
    fn byte(&mut self, deadline: Instant, allow_disconnect: bool) -> Result<Option<u8>> {
        loop {
            if let Some(b) = self.buffered.pop_front() {
                return Ok(Some(b));
            }
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return Ok(None);
            };
            match self.io.receive(left)? {
                Packet::Timeout => return Ok(None),
                Packet::Disconnected if allow_disconnect => return Ok(None),
                Packet::Disconnected => return Err("USB disconnected during transfer".into()),
                Packet::Bytes(data) if data.len() <= 1024 => self.buffered.extend(data),
                Packet::Bytes(_) => return Err("Unexpected USB packet size".into()),
            }
        }
    }
    fn read(&mut self, n: usize, ms: u64) -> Result<Vec<u8>> {
        let until = deadline(ms);
        (0..n)
            .map(|_| {
                self.byte(until, false)?
                    .ok_or_else(|| "USB response timed out".into())
            })
            .collect()
    }
    fn at(&mut self, command: &str, ms: u64, reboot: bool) -> Result<Option<String>> {
        self.buffered.clear();
        self.send(format!("{command}\r\n").as_bytes())?;
        let until = deadline(ms);
        let mut line = Vec::new();
        let mut version = None;
        for _ in 0..4096 {
            let Some(b) = self.byte(until, reboot)? else {
                if reboot && line.iter().all(u8::is_ascii_whitespace) {
                    return Ok(None);
                }
                return Err(format!("Missing complete {command} response"));
            };
            if b != b'\n' {
                line.push(b);
                continue;
            }
            let reply = std::str::from_utf8(&line)
                .map_err(|_| "Malformed AT response")?
                .trim();
            if ["ERROR", "+CME ERROR", "+CMS ERROR", "NO CARRIER"]
                .iter()
                .any(|s| reply.starts_with(s))
            {
                return Err(format!("Device rejected {command}"));
            }
            if let Some(s) = reply.strip_prefix("+CGMR:") {
                let text = s.trim();
                if version.is_some()
                    || text.is_empty()
                    || !text.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
                {
                    return Err("Ambiguous or invalid +CGMR response".into());
                }
                version = Some(text.to_owned());
            }
            if reply == "OK" {
                return Ok(version);
            }
            line.clear();
        }
        Err("AT reply exceeded 4096 bytes".into())
    }
    fn identify(&mut self) -> Result<String> {
        self.at("AT", 2000, false)?;
        self.at("AT+CGMR", 4000, false)?
            .ok_or("Missing +CGMR version".into())
    }
}

fn deadline(ms: u64) -> Instant {
    Instant::now() + Duration::from_millis(ms)
}

fn verify_model(version: &str, model: &str) -> Result<()> {
    if !version.starts_with(&format!("{model}_")) {
        return Err(format!(
            "Expected {model}_..., device reports {version}. No override."
        ));
    }
    Ok(())
}

fn default_path() -> Result<PathBuf> {
    let out = project()?.join("gccout");
    let mut paths = vec![];
    for item in
        fs::read_dir(&out).map_err(|_| "Missing gccout/. Build first or specify FILE.binpkg")?
    {
        let entry = item.map_err(fail)?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.ends_with(".binpkg")
            && !name.ends_with("_base.binpkg")
            && entry.file_type().map_err(fail)?.is_file()
        {
            paths.push(entry.path());
        }
    }
    if paths.len() != 1 {
        return Err(
            "Expected one application package under gccout/. Specify FILE.binpkg explicitly."
                .into(),
        );
    }
    Ok(paths.pop().unwrap())
}

fn confirm() -> Result<()> {
    if !io::stdin().is_terminal() {
        return Err("Confirmation requires a terminal. Use --yes for unattended flashing.".into());
    }
    print!("Replace the application on this badge? [y/N] ");
    io::stdout().flush().map_err(fail)?;
    let mut line = String::new();
    io::stdin().read_line(&mut line).map_err(fail)?;
    if !matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        return Err("Cancelled before flashing".into());
    }
    Ok(())
}

fn start_from_at(port: &usb::Location, at: usb::Usb, model: &str, yes: bool) -> Result<()> {
    let mut at = Stream::new(at);
    let version = at.identify()?;
    verify_model(&version, model)?;
    println!("AT       {version}");
    if !yes {
        confirm()?;
        if at.identify()? != version {
            return Err("AT response changed while confirming".into());
        }
    }
    println!("USB      Switching to Boot mode");
    at.at("AT+ECRST=delay,599", 1500, true)?;
    drop(at);
    let boot = usb::wait(port, usb::BOOT, 12)?;
    download::load_agent(&mut Stream::new(boot))
}

pub fn run(args: &[String]) -> Result<()> {
    if args == ["--probe"] {
        let (_, at) = usb::at()?;
        let version = Stream::new(at).identify()?;
        println!("AT       {version}");
        if !["F8D_A_", "F9D_A_"].iter().any(|m| version.starts_with(m)) {
            return Err("Unsupported badge model".into());
        }
        return Ok(());
    }
    let (mut check, mut yes, mut recover, mut file) = (false, false, false, None);
    for arg in args {
        match arg.as_str() {
            "--check" if !check && !yes && !recover => check = true,
            "--recover" if !recover && !check => recover = true,
            "--yes" if !yes && !check => yes = true,
            s if !s.starts_with('-') && file.is_none() => file = Some(PathBuf::from(s)),
            _ => return Err("Invalid flash arguments. See 'nuwa cat1 flash --help'.".into()),
        }
    }
    let automatic = file.is_none();
    let path = match file {
        Some(p) => p,
        None => default_path()?,
    };
    let pkg = Package::load(&path)?;
    if automatic {
        crate::manifest::Manifest::load(&project()?)?.check_flash_target(pkg.model, &path)?;
    }
    println!("Package  {}\nSHA256   {}\nTarget   {} / APP0 ({} bytes)\nErase    0x00A71000..0x00D24FFF (application only)",path.display(),pkg.sha,pkg.model,pkg.app.len());
    if check {
        println!("Offline package checks passed. No device opened.");
        return Ok(());
    }
    let port = if recover {
        let (port, boot) = usb::boot()?;
        println!("Recovery Checking Boot state before rewriting APP0 from byte zero");
        if !yes {
            confirm()?;
        }
        let state = download::recover(&mut Stream::new(boot), &pkg).map_err(|err| {
            format!("{err}. No erase attempted. Reset the badge and check its USB mode.")
        })?;
        if state == download::Recovery::AwaitAt {
            println!("USB      Previous agent reset. Waiting for AT");
            let at = usb::wait(&port, usb::AT, 30)?;
            start_from_at(&port, at, pkg.model, true)?;
        }
        port
    } else {
        let (port, at) = usb::at()?;
        start_from_at(&port, at, pkg.model, yes)?;
        port
    };
    std::thread::sleep(Duration::from_millis(300));
    let agent = usb::wait(&port, usb::BOOT, 6)?;
    download::application(&mut Stream::new(agent), &pkg)?;
    println!("USB      Readback passed. Waiting for AT after reset");
    let restarted = (|| {
        let mut last = String::new();
        let mut io = Stream::new(usb::wait(&port, usb::AT, 30)?);
        for _ in 0..3 {
            match io.identify() {
                Ok(s) => {
                    verify_model(&s, pkg.model)?;
                    return Ok(s);
                }
                Err(e) => last = e,
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        Err(last)
    })()
    .map_err(|e| format!("APP0 verified, restart not confirmed: {e}"))?;
    println!("Verified APP0 and AT reconnect: {restarted}");
    Ok(())
}

#[cfg(test)]
mod tests;
