//! In-memory USB device. It validates host framing, reconstructs 64-byte
//! transfers and returns fragmented replies, including late handshake echoes.
use super::*;

#[derive(Default)]
struct Device {
    pending: VecDeque<Vec<u8>>,
    frame: Vec<u8>,
    rom: bool,
    sync_count: usize,
    part: usize,
    data: Vec<u8>,
    flash: Vec<u8>,
    tag: [u8; 32],
    fault: &'static str,
    erased: usize,
    resets: usize,
    probes: usize,
    sent: usize,
    reads: usize,
    calls: usize,
}
impl Device {
    fn new(tag: [u8; 32], fault: &'static str) -> Self {
        Self {
            rom: true,
            flash: vec![0; APP_SIZE],
            tag,
            fault,
            ..Self::default()
        }
    }
    fn process(&mut self, b: &[u8]) -> Result<()> {
        let cmd = b[0];
        self.calls += 1;
        let mut out = Vec::new();
        let lpc = b[2..4] == [0x4c, 0xb3];
        if !self.rom {
            let mut body = b[..b.len() - 4].to_vec();
            body[7] = 0;
            assert_eq!(crc32fast::hash(&body), word(b, b.len() - 4));
        } else if cmd == 0x32 {
            assert_eq!(
                b[..b.len() - 4].iter().map(|v| *v as u32).sum::<u32>(),
                word(b, b.len() - 4)
            );
        }
        if lpc {
            assert!(!self.rom);
            match cmd {
                0x21 => {
                    let n = word(b, 8) as usize;
                    let addr = word(b, 12);
                    if matches!(addr, 0x8c3378 | 0x8c33e0) {
                        assert_eq!(self.erased, 0);
                        self.probes += 1;
                        out = self.tag.to_vec();
                        if self.fault == "wrong" {
                            out[1] = b'9';
                        }
                        if addr == 0x8c3378 && self.fault == "shift" {
                            out.fill(0x7d);
                        }
                        if self.fault == "short" {
                            out.pop();
                        }
                    } else {
                        let pos = (addr - APP_START) as usize;
                        assert!(n <= 240 && n > 0);
                        out = self.flash[pos..pos + n].to_vec();
                        if self.sent != 0 {
                            self.reads += n;
                            if self.fault == "verify" {
                                out[0] ^= 1;
                            }
                        }
                    }
                }
                0x10 => {
                    let pos = (word(b, 12) - APP_START) as usize;
                    let n = word(b, 8) as usize;
                    assert_eq!(pos, self.erased);
                    assert_eq!(n, (APP_SIZE - pos).min(65536));
                    self.erased += n;
                    self.flash[pos..pos + n].fill(255);
                    if self.fault == "drop" {
                        return Err("simulated USB write failure".into());
                    }
                }
                0x42 => {
                    assert_eq!(word(b, 8), 0x464c5849);
                    assert_eq!(self.erased, APP_SIZE);
                }
                0x44 => out = vec![0; 4],
                0xaa => {
                    self.resets += 1;
                    out = b"ZzZzZzZz\0\0".to_vec();
                }
                _ => panic!("Unexpected LPC command"),
            }
        } else {
            assert_eq!(&b[2..4], &[0xcd, 0x32]);
            let n = (word(b, 4) & 0xffffff) as usize;
            match cmd {
                0x20 => {
                    out = vec![0, 0, 3, 3, 1, 0, 0, 0];
                    if self.fault == "rom" {
                        out[0] = 1;
                    }
                }
                0x21 => {
                    let id: u32 = match self.part {
                        0 | 2 => 0x54494d48,
                        1 => 0x4f424d49,
                        _ => 0x464c5849,
                    };
                    out = id.to_le_bytes().to_vec();
                }
                0x22 => {}
                0x31 => out = word(b, 8).min(4096).to_le_bytes().to_vec(),
                0x32 => self.data.extend(&b[8..8 + n]),
                0x3a => {
                    match self.part {
                        0 => {
                            assert_eq!(word(&self.data, 64), 0x4f424d49);
                            assert_eq!(word(&self.data, 20), 0xa40000ee);
                        }
                        1 => assert_eq!(self.data, AGENT),
                        2 => {
                            assert_eq!(word(&self.data, 68), 0x271000);
                            assert_eq!(word(&self.data, 64), 0x464c5849);
                        }
                        _ => {
                            let end = self.sent + self.data.len();
                            self.flash[self.sent..end].copy_from_slice(&self.data);
                            self.sent = end;
                        }
                    }
                    self.data.clear();
                    self.part += 1;
                }
                _ => panic!("Unexpected download command"),
            }
        }
        let mut response = vec![
            cmd,
            b[1].wrapping_add(u8::from(cmd == 0x32)),
            b[2],
            b[3],
            0,
            out.len() as u8,
        ];
        response.extend(out);
        if !self.rom {
            response.extend(crc32fast::hash(&response).to_le_bytes());
            if self.fault == "crc" && cmd == 0x21 {
                response[6] ^= 1;
            }
            if !lpc && cmd == 0x20 {
                let mut echoes = 1;
                if self.sent == 65536 {
                    match self.fault {
                        "no-echo" => echoes = 0,
                        "double" | "double-split" => echoes = 2,
                        "excess" => echoes = 5,
                        "version-index" => response[1] = 1,
                        "version-crc" => response[6] ^= 1,
                        "partial-echo" => {
                            response.splice(0..0, [0xaa, 0xd3, 2, 0x2a]);
                        }
                        _ => {}
                    }
                }
                response.splice(0..0, wire::Link::Agent.sync().repeat(echoes));
            }
        }
        let packet = match self.fault {
            "double" => 64,
            "double-split" => 1,
            _ => 7,
        };
        self.pending
            .extend(response.chunks(packet).map(|s| s.to_vec()));
        Ok(())
    }
}
impl Transport for Device {
    fn send(&mut self, b: &[u8]) -> Result<()> {
        assert!(!b.is_empty() && b.len() <= 64);
        if self.frame.is_empty() && b.len() == 4 && b[1..] == [0xd3, 2, 0x2b] {
            self.sync_count += 1;
            if b == wire::Link::Rom.sync() {
                if self.sync_count % 2 == 1 {
                    return Ok(());
                }
                if !self.rom {
                    let last = if self.fault == "unknown" { 0xef } else { 0xee };
                    self.pending.push_back(vec![0x2b, 0x02]);
                    self.pending.push_back(vec![0xd3, last]);
                    return Ok(());
                }
            }
            self.pending.extend(b.iter().map(|&n| vec![n]));
            if self.rom {
                self.pending
                    .push_back(vec![if self.fault == "tail" { 1 } else { 0 }]);
            }
            return Ok(());
        }
        self.frame.extend(b);
        let expected = 8
            + (word(&self.frame, 4) & 0xffffff) as usize
            + if !self.rom || self.frame[0] == 0x32 {
                4
            } else {
                0
            };
        assert!(self.frame.len() <= expected);
        if self.frame.len() == expected {
            let b = std::mem::take(&mut self.frame);
            self.process(&b)?;
        }
        Ok(())
    }
    fn receive(&mut self, _: Duration) -> Result<Packet> {
        Ok(self
            .pending
            .pop_front()
            .map_or(Packet::Timeout, Packet::Bytes))
    }
    fn pause(&self, _: u64) {}
}
fn sample() -> Package {
    let mut tag = [0; 32];
    tag[..6].copy_from_slice(b"F8D_A_");
    Package {
        model: "F8D_A",
        tag,
        app: (0..70201).map(|i| i as u8).collect(),
        sha: String::new(),
    }
}
fn run(pkg: &Package, fault: &'static str) -> (Device, Result<()>) {
    let mut stream = Stream::new(Device::new(pkg.tag, fault));
    let result = download::load_agent(&mut stream).and_then(|_| {
        stream.io.rom = false;
        download::application(&mut stream, pkg)
    });
    (stream.io, result)
}
fn expect_success(pkg: &Package, fault: &'static str) {
    let (d, r) = run(pkg, fault);
    r.unwrap();
    assert_eq!(d.erased, APP_SIZE);
    assert_eq!(d.reads, pkg.app.len());
    assert_eq!(d.sent, pkg.app.len());
    assert_eq!(&d.flash[..d.sent], pkg.app);
    assert_eq!(d.resets, 1);
    assert_eq!(d.probes, if fault == "shift" { 2 } else { 1 });
}
#[test]
fn fragmented_upload_erase_write_full_readback_and_reset() {
    expect_success(&sample(), "");
    expect_success(&sample(), "shift");
}
#[test]
fn agent_echoes_at_second_block() {
    let mut pkg = sample();
    pkg.app.resize(72048, 0x5a);
    for fault in ["no-echo", "double", "double-split"] {
        expect_success(&pkg, fault);
    }
    for (fault, reason) in [
        ("excess", "AA, D3, 02, 2B"),
        ("version-index", "20, 01"),
        ("partial-echo", "AA, D3, 02, 2A"),
        ("version-crc", "Bad Agent CRC"),
    ] {
        let (d, r) = run(&pkg, fault);
        let msg = r.unwrap_err();
        assert!(
            msg.contains("offset 0x00010000") && msg.contains(reason),
            "{msg}"
        );
        assert_eq!((d.sent, d.reads, d.resets), (65536, 0, 0));
    }
}
#[test]
fn recover_only_resets_a_matching_previous_agent() {
    let pkg = sample();
    for fault in ["", "wrong", "short", "crc", "unknown"] {
        let mut stream = Stream::new(Device::new(pkg.tag, fault));
        stream.io.rom = false;
        let result = download::recover(&mut stream, &pkg);
        if fault.is_empty() {
            assert_eq!(result.unwrap(), download::Recovery::AwaitAt);
        } else {
            assert!(result.is_err());
        }
        let d = stream.io;
        assert_eq!(d.probes, usize::from(fault != "unknown"));
        assert_eq!(d.resets, usize::from(fault.is_empty()));
        assert_eq!((d.erased, d.sent, d.part), (0, 0, 0));
    }
    let mut stream = Stream::new(Device::new(pkg.tag, ""));
    stream.io.rom = false;
    assert!(download::load_agent(&mut stream).is_err());
    assert_eq!(stream.io.calls, 0);
}

#[test]
fn recover_from_rom_still_requires_rom_and_base_checks() {
    let pkg = sample();
    for fault in ["", "rom", "tail", "wrong"] {
        let mut stream = Stream::new(Device::new(pkg.tag, fault));
        let result = download::recover(&mut stream, &pkg);
        if matches!(fault, "rom" | "tail") {
            assert!(result.is_err());
            assert_eq!(stream.io.part, 0);
        } else {
            assert_eq!(result.unwrap(), download::Recovery::AgentLoaded);
            assert_eq!(stream.io.part, 2);
            stream.io.rom = false;
            let write = download::application(&mut stream, &pkg);
            assert_eq!(write.is_ok(), fault.is_empty());
            assert_eq!(stream.io.probes, 1);
        }
        if fault.is_empty() {
            assert_eq!(stream.io.reads, pkg.app.len());
        } else {
            assert_eq!(stream.io.erased, 0);
        }
    }
}

#[test]
fn reject_mismatch_crc_or_short_probe_before_erase() {
    for fault in ["wrong", "crc", "short"] {
        let (d, r) = run(&sample(), fault);
        assert!(r.is_err());
        assert_eq!((d.probes, d.resets, d.erased, d.sent), (1, 1, 0, 0));
    }
}
#[test]
fn reject_rom_and_split_invalid_fifth_byte() {
    for fault in ["rom", "tail"] {
        let (d, r) = run(&sample(), fault);
        assert!(r.is_err());
        assert_eq!(d.erased, 0);
        assert_eq!(d.part, 0);
    }
}
#[test]
fn never_retry_erase_or_report_bad_readback_as_success() {
    let (d, r) = run(&sample(), "drop");
    assert!(r.is_err());
    assert_eq!(d.erased, 65536);
    assert_eq!(d.sent, 0);
    let (d, r) = run(&sample(), "verify");
    assert!(r.is_err());
    assert_eq!(d.reads, 240);
    assert_eq!(d.resets, 0);
}

struct At(VecDeque<u8>);
impl Transport for At {
    fn send(&mut self, _: &[u8]) -> Result<()> {
        Ok(())
    }
    fn receive(&mut self, _: Duration) -> Result<Packet> {
        Ok(self
            .0
            .pop_front()
            .map_or(Packet::Timeout, |b| Packet::Bytes(vec![b])))
    }
}
#[test]
fn requires_unique_model_and_final_ok_and_stops_on_reset_error() {
    let at = |s: &str| Stream::new(At(s.bytes().collect()));
    for s in [
        "OK\n+CGMR: F8D_A_v\n",
        "OK\n+CGMR: F8D_A_v\nERROR\n",
        "OK\n+CGMR: F8D_A_a\n+CGMR: F8D_A_b\nOK\n",
    ] {
        assert!(at(s).identify().is_err());
    }
    let mut s = at("OK\r\n+CGMR: F8D_A_V0101\r\nOK\r\n+CME ERROR: 3\r\n");
    let v = s.identify().unwrap();
    assert!(verify_model(&v, "F8D_A").is_ok());
    assert!(verify_model(&v, "F9D_A").is_err());
    assert!(s.at("AT+ECRST=delay,599", 1500, true).is_err());
}

#[test]
#[ignore = "set NUWA_TEST_BINPKG to a local v111 application package"]
fn replay_local_package_without_hardware() {
    let path = PathBuf::from(std::env::var_os("NUWA_TEST_BINPKG").unwrap());
    let pkg = Package::load(&path).unwrap();
    expect_success(&pkg, "");
}
