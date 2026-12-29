//! Reference digests from the SDK fcelf.exe 1.1.79.171 with bytes 12..16
//! (Unix build time) zeroed. All inputs here are synthetic, no SDK needed.
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};

const IMAGES: [(&str, &str, &str); 8] = [
    ("one", "BL_PKGIMG_LNA", "BOOTLOADER_PKGIMG_LIMIT_SIZE"),
    ("two", "AP_PKGIMG_LNA", "AP_PKGIMG_LIMIT_SIZE"),
    ("three", "CP_PKGIMG_LNA", "CP_PKGIMG_LIMIT_SIZE"),
    ("test.app", "PKGFLXAPP_APP0_LNA", "PKGFLXAPP_APP0_SIZE"),
    ("tts", "PKGFLXTTS_RES_LNA", "PKGFLXTTS_RES_SIZE"),
    ("file", "PKGFLXFS_IMG_LNA", "PKGFLXFS_IMG_SIZE"),
    ("ext", "EF_IMG_LFS_LNA", "EF_IMG_LFS_SIZE"),
    ("ext2", "EFID01_IMG_LFS_LNA", "EFID01_IMG_LFS_SIZE"),
];

fn fixture(dir: &Path, count: usize) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_nuwa-cat1"));
    cmd.current_dir(dir).args(["pack", "-M"]);
    let mut defs = String::from("#define PKG_PRODUCT EC718HM_PRD\n");
    for (i, (name, addr, size)) in IMAGES[..count].iter().enumerate() {
        let path = format!("{name}.bin");
        let n = if count == 8 { 4 * i + 4 } else { 2 * i + 1 };
        fs::write(dir.join(&path), (0..n as u8).collect::<Vec<_>>()).unwrap();
        defs.push_str(&format!(
            "#define {addr} (0x{:08X})\n#define {size} (0x1000)\n",
            0x803000 + i * 0x10000
        ));
        cmd.args(["-input", &path, "-addrname", addr, "-flashsize", size]);
    }
    fs::write(dir.join("map.txt"), defs).unwrap();
    cmd.args([
        "-pkgmode",
        "1",
        "-banoldtool",
        "1",
        "-productname",
        "EC718HM_PRD",
        "-def",
        "map.txt",
        "-outfile",
        "out.binpkg",
    ]);
    cmd
}

#[test]
fn matches_sdk_files_including_unaligned_images_and_optional_partitions() {
    for (count, expected) in [
        (
            3,
            "c58b0d2620ad0ebb97c5e3ecce7561840634bcc68390ffed6c94ac690bde8312",
        ),
        (
            4,
            "65505b62a639c50ab9545d1c38a2dcea8c4605ac95c5756f21406e376c301ed2",
        ),
        (
            8,
            "73ad53b9c836b8d9cf2250483747f3fbd6efb1b17841e4101077d100d5cb6392",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let out = fixture(dir.path(), count).output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let mut data = fs::read(dir.path().join("out.binpkg")).unwrap();
        assert_ne!(&data[12..16], &[0; 4]);
        data[12..16].fill(0);
        assert_eq!(format!("{:x}", Sha256::digest(&data)), expected);
    }
}

#[test]
fn invalid_inputs_do_not_replace_previous_package() {
    let dir = tempfile::tempdir().unwrap();
    let mut cmd = fixture(dir.path(), 4);
    let dest = dir.path().join("out.binpkg");
    fs::write(&dest, b"previous").unwrap();
    let path = dir.path().join("map.txt");
    let defs = fs::read_to_string(&path).unwrap();
    for invalid in [
        defs.replace("EC718HM_PRD", "EC718UM_PRD"),
        defs.replace("0x00833000", "0x00803000"),
        defs.replace("0x00833000", "0xFFFFFF00"),
        defs.replace("PKGFLXAPP_APP0_SIZE", "UNKNOWN"),
        defs.replace("PKGFLXAPP_APP0_SIZE (0x1000)", "PKGFLXAPP_APP0_SIZE (6)"),
    ] {
        fs::write(&path, invalid).unwrap();
        assert!(!cmd.output().unwrap().status.success());
        assert_eq!(fs::read(&dest).unwrap(), b"previous");
    }
    fs::write(path, defs).unwrap();
    fs::write(dir.path().join("test.app.bin"), []).unwrap();
    assert!(!cmd.output().unwrap().status.success());
    assert_eq!(fs::read(&dest).unwrap(), b"previous");
    assert!(!cmd.arg("-unsupported").output().unwrap().status.success());
}
