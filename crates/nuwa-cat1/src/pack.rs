//! Cat.1 SDK's named-product (-M, pkgmode 1) subset of the v111 binpkg format.
//! The SDK still selects the inputs and produces mem_map.txt.
pub(crate) mod map;

use crate::{fail, safe_name, Result};
use map::MemoryMap;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Seek, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const HEAD: usize = 52;
const ATTR: usize = 140;
const FIELD: usize = 364;

pub const HELP: &str = "Nuwa / Cat.1 v111 packer

For a project, run 'nuwa cat1 build'.
To package existing images without compiling or registering an SDK:
  nuwa cat1 pack -M <images> -pkgmode 1 -banoldtool 1 -productname PRODUCT -def MAP -outfile FILE.binpkg

For each image use: -input FILE.bin -addrname ADDRESS_MACRO -flashsize SIZE_MACRO
Use the SDK order BL, AP, CP and optionally APP0 followed by TTS or filesystem images.
Use the base mem_map.txt for a base package and the application map for an application package.";

fn header(product: &str, count: u32, timestamp: u32) -> [u8; HEAD + 3 * ATTR] {
    let mut h = [0; HEAD + 3 * ATTR];
    h[..3].copy_from_slice(b"111");
    h[8..12].copy_from_slice(b"bpkg");
    h[12..16].copy_from_slice(&timestamp.to_le_bytes());
    h[16..20].copy_from_slice(&count.to_le_bytes());
    h[20..26].copy_from_slice(b"SHA256");
    h[28..30].copy_from_slice(&3u16.to_le_bytes());
    h[30..32].copy_from_slice(&(3 * ATTR as u16).to_le_bytes());

    let one = 1u32.to_le_bytes();
    let attrs: [(u16, &str, &[u8]); 3] = [
        (1, "pkgmode", &one),
        (4, "banoldtool", &one),
        (2, "productname", product.as_bytes()),
    ];
    for (row, (ty, name, value)) in h[HEAD..].as_chunks_mut::<ATTR>().0.iter_mut().zip(attrs) {
        row[..2].copy_from_slice(&ty.to_le_bytes());
        row[4..4 + name.len()].copy_from_slice(name.as_bytes());
        row[68..68 + value.len()].copy_from_slice(value);
    }
    h
}

struct Image<'a> {
    path: &'a Path,
    kind: &'static str,
    addr: u32,
    capacity: u32,
}

impl<'a> Image<'a> {
    fn parse(args: &'a [String; 6], map: &MemoryMap, index: usize) -> Result<Self> {
        if args[0] != "-input" || args[2] != "-addrname" || args[4] != "-flashsize" {
            return Err("Expected -input FILE -addrname ADDRESS -flashsize CAPACITY".into());
        }
        let addr_key = args[3].as_str();
        let size_key = args[5].as_str();
        let kind = match (index, addr_key, size_key) {
            (0, "BL_PKGIMG_LNA", "BOOTLOADER_PKGIMG_LIMIT_SIZE") => "BL",
            (1, "AP_PKGIMG_LNA", "AP_PKGIMG_LIMIT_SIZE") => "AP",
            (2, "CP_PKGIMG_LNA", "CP_PKGIMG_LIMIT_SIZE") => "CP",
            (3, "PKGFLXAPP_APP0_LNA", "PKGFLXAPP_APP0_SIZE") => "PKGFLXAPP",
            (4.., "PKGFLXTTS_RES_LNA", "PKGFLXTTS_RES_SIZE") => "PKGFLXTTS",
            (4.., "PKGFLXFS_IMG_LNA", "PKGFLXFS_IMG_SIZE") => "PKGFLXFS",
            (4.., "EF_IMG_LFS_LNA", "EF_IMG_LFS_SIZE") => "EF",
            (4.., "EFID01_IMG_LFS_LNA", "EFID01_IMG_LFS_SIZE") => "EFID01",
            _ => {
                return Err(format!(
                    "Unexpected image {}: {addr_key} / {size_key}",
                    index + 1
                ))
            }
        };
        let addr = map.value(addr_key)?;
        let capacity = map.value(size_key)?;
        if capacity == 0 || addr.checked_add(capacity).is_none() {
            return Err(format!("Invalid flash range for {kind}"));
        }
        Ok(Self {
            path: Path::new(&args[1]),
            kind,
            addr,
            capacity,
        })
    }

    fn write(&self, out: &mut fs::File) -> Result<()> {
        let name = self
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| s.is_ascii() && s.len() <= 64)
            .ok_or_else(|| format!("Invalid image name: {}", self.path.display()))?;
        let mut input = fs::File::open(self.path).map_err(fail)?;
        let metadata = input.metadata().map_err(fail)?;
        if !metadata.is_file() || metadata.len() == 0 || metadata.len() > u64::from(self.capacity) {
            return Err(format!(
                "{} size {} outside 1..={}",
                self.kind,
                metadata.len(),
                self.capacity
            ));
        }
        // Offset is the start of the descriptor, not the start of its data.
        let start = out.stream_position().map_err(fail)?;
        let end = start + FIELD as u64 + metadata.len();
        if end > u64::from(u32::MAX) {
            return Err("Package exceeds the v111 offset range".into());
        }
        let mut field = [0; FIELD];
        field[..name.len()].copy_from_slice(name.as_bytes());
        field[64..68].copy_from_slice(&self.addr.to_le_bytes());
        field[68..72].copy_from_slice(&self.capacity.to_le_bytes());
        field[72..76].copy_from_slice(&(start as u32).to_le_bytes());
        field[76..80].copy_from_slice(&(metadata.len() as u32).to_le_bytes());
        field[336..336 + self.kind.len()].copy_from_slice(self.kind.as_bytes());

        // Stream once and backfill the digest of exactly the bytes written.
        out.seek(io::SeekFrom::Start(start + FIELD as u64))
            .map_err(fail)?;
        let mut digest = Sha256::new();
        let mut buf = [0; 65536];
        let mut left = metadata.len();
        while left > 0 {
            let n = left.min(buf.len() as u64) as usize;
            let chunk = &mut buf[..n];
            input.read_exact(chunk).map_err(fail)?;
            digest.update(&*chunk);
            out.write_all(chunk).map_err(fail)?;
            left -= chunk.len() as u64;
        }
        if input.read(&mut buf[..1]).map_err(fail)? != 0 {
            return Err("Image size changed while packaging".into());
        }
        write!(&mut field[80..144], "{:X}", digest.finalize()).map_err(fail)?;
        out.seek(io::SeekFrom::Start(start)).map_err(fail)?;
        out.write_all(&field).map_err(fail)?;
        out.seek(io::SeekFrom::Start(end)).map_err(fail)?;
        Ok(())
    }
}

pub fn run(args: &[String]) -> Result<()> {
    let Some((mode, rest)) = args.split_first() else {
        return Err("Expected -M and the SDK merge arguments".into());
    };
    let Some((inputs, tail)) = rest.split_last_chunk::<10>() else {
        return Err("Incomplete SDK merge command".into());
    };
    let [pkgmode, mode_value, ban, ban_value, product_flag, product, def, map_file, outfile, dest] =
        tail;
    let (inputs, extra) = inputs.as_chunks::<6>();
    if mode != "-M"
        || pkgmode != "-pkgmode"
        || mode_value != "1"
        || ban != "-banoldtool"
        || ban_value != "1"
        || product_flag != "-productname"
        || def != "-def"
        || outfile != "-outfile"
        || !extra.is_empty()
        || !(3..=8).contains(&inputs.len())
    {
        return Err("Expected the SDK -M command with -pkgmode 1 -banoldtool 1 -productname PRODUCT -def MAP -outfile FILE".into());
    }
    if !safe_name(product) || product.len() > 64 || !product.ends_with("_PRD") {
        return Err(format!("Invalid product name: {product}"));
    }
    let dest = Path::new(dest);
    if dest.extension().is_none_or(|ext| ext != "binpkg") || dest.is_symlink() {
        return Err("Output must be a .binpkg file, not a symlink".into());
    }
    let text = fs::read_to_string(map_file).map_err(|e| format!("{map_file}: {e}"))?;
    let map = MemoryMap::parse(&text);
    map.check_product(product)?;
    let mut images: Vec<Image> = Vec::new();
    for (index, input) in inputs.iter().enumerate() {
        let img = Image::parse(input, &map, index)?;
        for other in &images {
            // Each external flash has a separate address space.
            if img.kind == other.kind
                || (!img.kind.starts_with("EF")
                    && !other.kind.starts_with("EF")
                    && img.addr < other.addr + other.capacity
                    && other.addr < img.addr + img.capacity)
            {
                return Err(format!(
                    "Conflicting partitions: {} and {}",
                    img.kind, other.kind
                ));
            }
        }
        images.push(img);
    }

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs()
        .try_into()
        .map_err(|_| "Timestamp out of range")?;
    let dir = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(fail)?;
    tmp.write_all(&header(product, images.len() as u32, timestamp))
        .map_err(fail)?;
    for img in images {
        img.write(tmp.as_file_mut())
            .map_err(|e| format!("{}: {e}", img.path.display()))?;
    }
    tmp.persist(dest)
        .map_err(|e| format!("{}: {e}", dest.display()))?;
    println!(
        "Nuwa packed {} images into {}",
        inputs.len(),
        dest.display()
    );
    Ok(())
}
