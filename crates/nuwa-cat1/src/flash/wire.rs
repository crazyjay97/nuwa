//! Wire encoding. No native struct layout or alignment is assumed.
//! Adapted from Open tools/badge-flash/src/protocol.rs.
use super::word;
use crate::Result;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Link {
    Rom,
    Agent,
    Lpc,
}
impl Link {
    pub fn sync(self) -> [u8; 4] {
        [
            match self {
                Self::Rom => 0,
                Self::Agent => 0xaa,
                Self::Lpc => 0xcd,
            },
            0xd3,
            2,
            0x2b,
        ]
    }
    fn ids(self) -> [u8; 2] {
        if self == Self::Lpc {
            [0x4c, 0xb3]
        } else {
            [0xcd, 0x32]
        }
    }
    pub fn frame(self, cmd: u8, index: u8, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len() + 12);
        out.extend([cmd, index]);
        out.extend(self.ids());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        if self != Self::Rom {
            // In V2.4 CRC32 is computed with the high length byte still zero.
            let crc = crc32fast::hash(&out);
            out[7] = crc8(&out[4..7]);
            out.extend(crc.to_le_bytes());
        } else if cmd == 0x32 {
            let sum = out.iter().map(|&x| u32::from(x)).sum::<u32>();
            out.extend(sum.to_le_bytes());
        }
        out
    }
    pub fn required(self, b: &[u8]) -> usize {
        if b.len() < 6 {
            6
        } else {
            6 + b[5] as usize + if self == Self::Rom { 0 } else { 4 }
        }
    }
    pub fn valid_header(self, cmd: u8, index: u8, b: &[u8]) -> bool {
        b.len() >= 6
            && b[0] == cmd
            && b[1] == index.wrapping_add(u8::from(cmd == 0x32))
            && b[2..4] == self.ids()
            && b[4] == 0
    }
    pub fn reply(self, cmd: u8, index: u8, b: &[u8]) -> Result<&[u8]> {
        if !self.valid_header(cmd, index, b) || self.required(b) != b.len() {
            return Err(format!(
                "Invalid {self:?} reply for command 0x{cmd:02x}, index {index}"
            ));
        }
        let end = 6 + b[5] as usize;
        if self != Self::Rom && word(b, end) != crc32fast::hash(&b[..end]) {
            return Err(format!("Bad {self:?} CRC for command 0x{cmd:02x}"));
        }
        Ok(&b[6..end])
    }
}
fn crc8(data: &[u8]) -> u8 {
    let mut v = 0;
    for b in data {
        v ^= b;
        for _ in 0..8 {
            v = if v & 1 == 0 { v >> 1 } else { (v >> 1) ^ 0x8c }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wire_checks() {
        assert_eq!(Link::Rom.sync(), [0, 0xd3, 2, 0x2b]);
        assert_eq!(crc8(b"123456789"), 0xa1);
        assert_eq!(
            Link::Rom.frame(0x32, 0, &[1]),
            [0x32, 0, 0xcd, 0x32, 1, 0, 0, 0, 1, 0x33, 1, 0, 0]
        );
        let mut r = vec![0x32, 1, 0xcd, 0x32, 0, 0];
        r.extend(crc32fast::hash(&r).to_le_bytes());
        assert!(Link::Agent.reply(0x32, 0, &r).is_ok());
        for i in 0..r.len() {
            let mut bad = r.clone();
            bad[i] ^= 1;
            assert!(Link::Agent.reply(0x32, 0, &bad).is_err());
            assert!(Link::Agent.reply(0x32, 0, &r[..i]).is_err());
        }
    }
}
