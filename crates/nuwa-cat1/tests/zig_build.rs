//! Opt-in, offline build against an unmodified local SDK. No serial or network access.
use std::{env, fs, process::Command};

#[test]
#[ignore = "requires NUWA_TEST_SDK, Zig 0.14.1 and ARM GCC or NUWA_ARM_RUNTIME"]
fn build_badge_and_rebuild_its_header_dependencies() {
    let sdk = env::var("NUWA_TEST_SDK").expect("Set NUWA_TEST_SDK to the SDK root");
    let tmp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let project = tmp.path().join("ZigBadge");
    fs::create_dir(&project).unwrap();
    let run = |args: &[&str]| {
        let mut args = args.to_vec();
        if env::var_os("NUWA_ARM_RUNTIME").is_some() && matches!(args[0], "doctor" | "build") {
            args.push("--zig-cc");
        }
        let out = Command::new(env!("CARGO_BIN_EXE_nuwa-cat1"))
            .current_dir(&project)
            .env("NUWA_HOME", tmp.path().join("profile"))
            .args(&args)
            .output()
            .unwrap();
        let log = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "{args:?}\n{log}");
        log
    };
    run(&["sdk", "install", "--dir", &sdk]);
    run(&["doctor"]);
    run(&["init"]);
    let header = project.join("src/level.h");
    fs::write(&header, "#define LEVEL 1\n").unwrap();
    fs::write(
        project.join("src/app.c"),
        "#include \"level.h\"\nvolatile int level;\nvoid user_main(void) { level = LEVEL; }\n",
    )
    .unwrap();
    let log = run(&["build"]);
    assert!(log.contains("Zig 0.14.1") && log.contains("Nuwa packed 4 images"));
    let out = project.join("gccout");
    assert!(out.join(".nuwa/build.zig").is_file());
    assert!(!out.join(".nuwa/build.mk").exists());
    let app = out.join("ZigBadge_NT26F9D0.bin");
    let first = fs::read(&app).unwrap();
    assert!(!first.is_empty());
    run(&["build", "--incremental"]);
    assert_eq!(first, fs::read(&app).unwrap());
    fs::write(header, "#define LEVEL 2026\n").unwrap();
    run(&["build", "--incremental"]);
    let second = fs::read(&app).unwrap();
    assert_ne!(first, second);
    let package = fs::read(out.join("ZigBadge_NT26F9D0_01.binpkg")).unwrap();
    assert_eq!(&package[8..12], b"bpkg");
    assert_eq!(&package[16..20], &4u32.to_le_bytes());
    assert!(package.ends_with(&second));
    let base = fs::read(out.join("F9D_A_base.binpkg")).unwrap();
    assert_eq!(&base[16..20], &3u32.to_le_bytes());
}
