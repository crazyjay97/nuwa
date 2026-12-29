//! APP0-only profile. Open's F8D_A USB sequencing, with Studio's EC718M
//! headers for the shared RAM agent and the standard 1698W application.
use super::{
    deadline,
    package::{Package, AP_OFFSET},
    wire::Link::{self, *},
    word, Stream, Transport, AGENT, APP_SIZE, APP_START,
};
use crate::Result;
use sha2::{Digest, Sha256};

const BLOCK: usize = 65536;
const READ: usize = 240;
const HEADER: u32 = 0x54494d48;
const RAM: u32 = 0x4f424d49;
const APP: u32 = 0x464c5849;

fn header(id: u32, bytes: &[u8]) -> [u8; 272] {
    let mut h = [0u8; 272];
    for (pos, value) in [
        (0, 0x10000001),
        (4, HEADER),
        (8, 0x20180507),
        (16, 1),
        (20, if id == RAM { 0xa40000ee } else { 0xee }),
        (24, u32::from(id == RAM)),
        (64, id),
        (68, if id == RAM { 0 } else { APP_START - 0x800000 }),
        (72, 0x04010000),
        (76, bytes.len() as u32),
    ] {
        h[pos..pos + 4].copy_from_slice(&value.to_le_bytes());
    }
    h[96..128].copy_from_slice(&Sha256::digest(bytes));
    let sum = Sha256::digest(h);
    h[32..64].copy_from_slice(&sum);
    h
}

impl<T: Transport> Stream<T> {
    fn echo_tail(&mut self, first: u8, hello: [u8; 4]) -> Result<()> {
        if first != hello[0] || self.read(3, 500)? != hello[1..] {
            return Err("Invalid handshake echo".into());
        }
        Ok(())
    }
    fn sync(&mut self, link: Link) -> Result<()> {
        let hello = link.sync();
        if !self.buffered.is_empty() {
            return Err("Unexpected bytes before handshake".into());
        }
        for attempt in 0..if link == Rom { 50 } else { 80 } {
            self.send(&hello)?;
            let wait = match link {
                Rom => {
                    self.io.pause(2);
                    self.send(&hello)?;
                    self.io.pause(2);
                    130
                }
                Lpc => 100,
                Agent if attempt % 2 == 0 => 3,
                Agent => 140,
            };
            // Stop sending after the first byte, even when the other three
            // arrive as individual USB transfers.
            let Some(first) = self.byte(deadline(wait), false)? else {
                continue;
            };
            self.echo_tail(first, hello)?;
            if link == Rom {
                if self.byte(deadline(65), false)?.is_some_and(|b| b != 0) {
                    return Err("ROM rejected the handshake".into());
                }
            } else if let Some(extra) = self.byte(deadline(16), false)? {
                self.echo_tail(extra, hello)?;
            }
            if !self.buffered.is_empty() {
                return Err("Unexpected bytes after handshake".into());
            }
            return Ok(());
        }
        Err(format!("{link:?} handshake timed out"))
    }

    fn command(&mut self, link: Link, cmd: u8, index: u8, data: &[u8]) -> Result<Vec<u8>> {
        let frame = link.frame(cmd, index, data);
        self.send(&frame)?;
        let mut reply = self.read(6, if cmd == 0x10 { 12000 } else { 5000 })?;
        if link == Agent && cmd == 0x20 && reply[..4] == Agent.sync() {
            // One exact late echo can be coalesced with GET_VERSION.
            if reply[4..] != [0x20, 0] {
                return Err("Invalid late agent echo".into());
            }
            reply.drain(..4);
            reply.extend(self.read(4, 500)?);
        }
        reply.extend(self.read(link.required(&reply) - 6, 2000)?);
        if !self.buffered.is_empty() {
            return Err("Unexpected trailing download response".into());
        }
        Ok(link.reply(cmd, index, &reply)?.to_vec())
    }

    fn transfer(&mut self, link: Link, id: u32, bytes: &[u8]) -> Result<()> {
        let ver = self.command(link, 0x20, 0, &[])?;
        if link == Rom
            && (ver.len() < 8 || word(&ver, 0) != 0x03030000 || !(1..=3).contains(&word(&ver, 4)))
        {
            return Err("Unrecognized EC718M ROM revision. Nothing erased.".into());
        }
        if self.command(link, 0x21, 0, &[])? != id.to_le_bytes() {
            return Err("Device selected an unexpected image ID".into());
        }
        self.command(link, 0x22, 0, &[])?;
        let mut left = bytes;
        let mut index = 0u8;
        while !left.is_empty() {
            let count = self.command(link, 0x31, 0, &(left.len() as u32).to_le_bytes())?;
            if count.len() != 4 || !(1..=BLOCK as u32).contains(&word(&count, 0)) {
                return Err("Invalid download block size".into());
            }
            let n = left.len().min(word(&count, 0) as usize);
            self.command(link, 0x32, index, &left[..n])?;
            left = &left[n..];
            index = index.wrapping_add(1);
        }
        self.command(link, 0x3a, 0, &[])?;
        Ok(())
    }

    fn memory(&mut self, cmd: u8, addr: u32, len: usize) -> Result<Vec<u8>> {
        let mut arg = (len as u32).to_le_bytes().to_vec();
        arg.extend(addr.to_le_bytes());
        let response = self.command(Lpc, cmd, 0, &arg)?;
        if cmd == 0x21 && response.len() != len {
            return Err(format!("Short memory read at 0x{addr:08X}"));
        }
        Ok(response)
    }
    fn check_base(&mut self, pkg: &Package) -> Result<()> {
        self.sync(Lpc)?;
        let tag = self.memory(0x21, 0x891000 + AP_OFFSET as u32, 32)?;
        if tag == pkg.tag {
            return Ok(());
        }
        // Only F8D_A has a second known placement. Never ignore a conflicting
        // identifier, invalid CRC, short read, or model with a different suffix.
        let explicit = tag[0] == b'F' && tag[1].is_ascii_digit() && &tag[2..4] == b"D_";
        if pkg.model == "F8D_A" && !explicit && self.memory(0x21, 0x8c33e0, 32)? == pkg.tag {
            return Ok(());
        }
        Err("Installed AP does not match the package".into())
    }
    fn reset(&mut self) -> Result<()> {
        self.sync(Lpc)?;
        let ack = self.command(Lpc, 0xaa, 0, &[])?;
        if !ack
            .strip_prefix(b"ZzZzZzZz")
            .is_some_and(|t| t.iter().all(|&x| x == 0))
        {
            return Err("Invalid device reset acknowledgement".into());
        }
        Ok(())
    }
}

pub(super) fn load_agent<T: Transport>(s: &mut Stream<T>) -> Result<()> {
    s.sync(Rom)?;
    s.transfer(Rom, HEADER, &header(RAM, AGENT))?;
    s.sync(Rom)?;
    s.transfer(Rom, RAM, AGENT)
}

pub(super) fn application<T: Transport>(s: &mut Stream<T>, pkg: &Package) -> Result<()> {
    println!("AP       Checking installed base before erase");
    if let Err(e) = s.check_base(pkg) {
        let reset = match s.reset() {
            Ok(()) => "reset acknowledged".to_string(),
            Err(err) => format!("reset unconfirmed ({err})"),
        };
        return Err(format!("{e}. No flash erased, {reset}"));
    }
    println!("Erase    APP0 only");
    s.sync(Lpc)?;
    for pos in (0..APP_SIZE).step_by(BLOCK) {
        let address = APP_START + pos as u32;
        s.memory(0x10, address, (APP_SIZE - pos).min(BLOCK))
            .map_err(|e| format!("Erase 0x{address:08X}: {e}"))?;
    }
    s.sync(Lpc)?;
    if s.memory(0x21, APP_START, READ)?.iter().any(|&b| b != 0xff) {
        return Err("APP0 blank check failed".into());
    }
    s.sync(Lpc)?;
    s.command(Lpc, 0x42, 0, &APP.to_le_bytes())?;
    s.io.pause(150);
    s.sync(Agent)?;
    s.sync(Agent)?;
    s.transfer(Agent, HEADER, &header(APP, &pkg.app))?;
    for (i, chunk) in pkg.app.chunks(BLOCK).enumerate() {
        s.io.pause(30);
        s.sync(Agent)?;
        s.transfer(Agent, APP, chunk)?;
        println!(
            "Write    {}/{} bytes",
            i * BLOCK + chunk.len(),
            pkg.app.len()
        );
    }
    let status = s.command(Lpc, 0x44, 0, &[])?;
    if !matches!(status.len(), 2 | 4) || status.iter().any(|&b| b != 0) {
        return Err("Device reported a flash failure".into());
    }
    println!("Verify   Reading back the entire application");
    s.sync(Lpc)?;
    for (i, chunk) in pkg.app.chunks(READ).enumerate() {
        let address = APP_START + (i * READ) as u32;
        if s.memory(0x21, address, chunk.len())? != chunk {
            return Err(format!("APP0 readback mismatch at 0x{address:08X}"));
        }
    }
    s.reset()
}
