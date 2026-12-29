//! Read a local Nuwa v111 image once. Addresses and board profiles are fixed,
//! never supplied by the firmware, a device, or a remote flashing service.
use super::{word, AGENT, APP_SIZE, APP_START};
use crate::{fail, Result};
use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, path::Path};

const LIMIT: usize = 8 * 1024 * 1024;
const LAYOUT: [(&str, u32, usize); 4] = [
    ("BL", 0x803000, 0x20000),
    ("AP", 0x891000, 0x1c8000),
    ("CP", 0x82d000, 0x64000),
    ("PKGFLXAPP", APP_START, APP_SIZE),
];
const BL_16: &str = "f01ca32d9fa452bb764828c9f505ec46edd4a75ff9cfe391fa95a2c37c11ebdb";
const BL_17: &str = "e15ba26d5d7057ae1fd183c7730b9fa2c92a051a603117839f4c8ae784bb2418";
const F8_17: &str = "3b8717a8fed8f8bf554e3fc59c111a0a3d30a2652b28cabfef83d453cb91edb9";
const F9_16: &str = "0256e421ac26ba5bdf4637e77ec7af5691584d9c0223685e26c5a4285e8ced8a";
const F9_17: &str = "5b051469a33837b989500f67d0b3a24fe26fef7086edca91cd47eecf9fc05a9a";
const CP: &str = "a613e4ed7bfe17ef52d5ddd97e763af40b5ee87436e27dde4995900068001797";
const AGENT_SHA: &str = "0db9e8f3462140c7c368723aa144b976ac033ae45fc6d37db5d959b1c9238019";
pub const AP_OFFSET: usize = 0x32378;

pub struct Package {
    pub model: &'static str,
    pub tag: [u8; 32],
    pub app: Vec<u8>,
    pub sha: String,
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn field(b: &[u8]) -> &[u8] {
    b.split(|&v| v == 0).next().unwrap_or_default()
}

impl Package {
    pub fn load(path: &Path) -> Result<Self> {
        if path.extension().is_none_or(|s| s != "binpkg") {
            return Err("Select one application .binpkg file".into());
        }
        let file = File::open(path).map_err(fail)?;
        if !file.metadata().map_err(fail)?.is_file() {
            return Err("Expected a regular file".into());
        }
        let mut bytes = vec![];
        file.take((LIMIT + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(fail)?;
        Self::parse(&bytes)
    }

    fn parse(b: &[u8]) -> Result<Self> {
        if b.len() > LIMIT
            || b.len() < 472
            || &b[..4] != b"111\0"
            || &b[8..12] != b"bpkg"
            || word(b, 16) != 4
            || &b[20..27] != b"SHA256\0"
            || b[28..32] != [3, 0, 0xa4, 1]
        {
            return Err("Expected a four-image v111 application package (up to 8 MiB)".into());
        }
        let attrs = &b[52..472];
        for (row, (ty, name)) in attrs.as_chunks::<140>().0.iter().zip([
            (1, "pkgmode"),
            (4, "banoldtool"),
            (2, "productname"),
        ]) {
            if row[0..2] != [ty, 0]
                || field(&row[4..68]) != name.as_bytes()
                || (ty != 2 && word(row, 68) != 1)
            {
                return Err("Unexpected v111 package attributes".into());
            }
        }
        let model = match field(&attrs[348..412]) {
            b"EC718UM_PRD" => "F8D_A",
            b"EC718HM_PRD" => "F9D_A",
            _ => return Err("USB flash supports only NT26F8D0/F8D_A and NT26F9D0/F9D_A".into()),
        };
        let mut cursor = 472;
        let mut parts = [&[][..]; 4];
        let mut hashes = Vec::new();
        for (index, (kind, address, capacity)) in LAYOUT.into_iter().enumerate() {
            let h = b
                .get(cursor..cursor + 364)
                .ok_or("Truncated image descriptor")?;
            let n = word(h, 76) as usize;
            if field(&h[336..352]) != kind.as_bytes()
                || word(h, 64) != address
                || word(h, 68) as usize != capacity
                || word(h, 72) as usize != cursor
                || h[354..356] != [0, 0]
                || n == 0
                || n > capacity
            {
                return Err(format!(
                    "Invalid {kind} partition. Use the standard 1698W layout."
                ));
            }
            cursor += 364;
            let image = b.get(cursor..cursor + n).ok_or("Truncated image")?;
            let sha = digest(image);
            if !h[80..144].eq_ignore_ascii_case(sha.as_bytes()) {
                return Err(format!("Invalid {kind} digest"));
            }
            hashes.push(sha);
            parts[index] = image;
            cursor += n;
        }
        if cursor != b.len() {
            return Err("Trailing package data".into());
        }
        if hashes[2] != CP
            || !matches!(
                (model, hashes[0].as_str(), hashes[1].as_str()),
                ("F8D_A", BL_17, F8_17) | ("F9D_A", BL_16, F9_16) | ("F9D_A", BL_17, F9_17)
            )
        {
            return Err(format!(
                "Unrecognized {model} base images. Refusing to flash."
            ));
        }
        let tag: [u8; 32] = parts[1]
            .get(AP_OFFSET..AP_OFFSET + 32)
            .ok_or("Missing AP tag")?
            .try_into()
            .unwrap();
        if !tag.starts_with(format!("{model}_").as_bytes()) || digest(AGENT) != AGENT_SHA {
            return Err("Unexpected AP model or RAM agent digest".into());
        }
        Ok(Self {
            model,
            tag,
            app: parts[3].to_vec(),
            sha: digest(b),
        })
    }
}
