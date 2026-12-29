use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

struct Space(PathBuf);
impl Space {
    fn new(name: &str) -> Self {
        let p = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "check_{}_{}",
            std::process::id(),
            name
        ));
        fs::create_dir(&p).unwrap();
        fs::create_dir(p.join("app")).unwrap();
        Self(p)
    }

    fn cli(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_nuwa-cat1"))
            .current_dir(self.0.join("app"))
            .env("NUWA_HOME", self.0.join(".profile"))
            .env("CAT1_SDK", self.0.join("sdk"))
            .env("NUWA_ZIG", self.0.join("missing-zig"))
            .env_remove("NUWA_ARM_GCC")
            .args(args)
            .output()
            .unwrap()
    }

    fn register(&self) {
        fixture(&self.0.join("sdk"));
        let output = self.cli(&["sdk", "install", "--dir", "../sdk"]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

impl Drop for Space {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// Shape of the upstream archive, without standalone-project patches.
fn fixture(root: &Path) {
    for f in [
        "Makefile",
        "rules/Makefile.vars",
        "rules/Makefile.tools",
        "rules/Makefile.modem",
        "components/Makefile",
        "components/kernel/Makefile",
        "components/basePkg/Makefile",
        "config/default.ini",
        "config/iodriver.ini",
        "tools/precfg/ioResource.exe",
        "tools/precfg/defaultCfg.exe",
        "tools/precfg/ioResource.py",
        "tools/precfg/defaultCfg.py",
        "components/kernel/core/main.c",
        "components/kernel/core/syscalls.c",
        "components/kernel/core/appram.c",
        "components/kernel/app.ld",
        "components/kernel/include/mem_map.h",
        "components/precfg/src/defconfig.c",
        "components/precfg/src/driveio.c",
        "tools/7z/7z.exe",
        "tools/toolchain/gcc-arm-none-eabi-windows.7z",
        "tools/toolchain/gcc-arm-none-eabi-linux.tar.bz2.partaa",
        "tools/toolchain/gcc-arm-none-eabi-linux.tar.bz2.partab",
        "tools/toolchain/gcc-arm-none-eabi-linux.tar.bz2.partac",
    ] {
        let path = root.join(f);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"fixture").unwrap();
    }
    if !cfg!(any(
        windows,
        all(target_os = "linux", target_arch = "x86_64")
    )) {
        let bin = root.join("tools/toolchain/gcc/bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("arm-none-eabi-gcc"), "fixture").unwrap();
    }
    for (pkg, chip) in [
        ("F9D_A", "EC718HM"),
        ("F9D_B", "EC718HM"),
        ("F6D_A", "EC718PM"),
        ("F6B_A", "EC718PM"),
    ] {
        let dir = root.join("components/basePkg").join(pkg);
        fs::create_dir_all(dir.join("lib")).unwrap();
        for file in [
            "partition_info.txt",
            "ap_bootloader.bin",
            "ap_lierda_app.bin",
            "cp-demo-flash.bin",
            "comdb.txt",
            "lib/base.a",
        ] {
            fs::write(dir.join(file), "fixture").unwrap();
        }
        fs::write(
            dir.join("mem_map.txt"),
            format!("#define PKG_PRODUCT {chip}_PRD\n"),
        )
        .unwrap();
    }
    fs::write(
        root.join("rules/Makefile.modem"),
        "F6B_A_SUPPORT_MODEMS := NT26FCNB60WNA\n",
    )
    .unwrap();
    fs::write(
        root.join("rules/Makefile.rules"),
        "include $(TOP)/examples/Makefile\n",
    )
    .unwrap();
    fs::write(
        root.join("rules/Makefile.defs"),
        "SDK_VERSION_MAJOR ?= 1\nSDK_VERSION_MINOR ?= 6\nSDK_VERSION_PATCH ?= 02\n",
    )
    .unwrap();
}

#[test]
fn registration_and_init_accept_an_sdk_without_host_compilers() {
    let space = Space::new("mac_kit");
    let sdk = space.0.join("sdk");
    fixture(&sdk);
    fs::rename(sdk.join("tools/toolchain"), sdk.join("unused-archives")).unwrap();
    assert!(space
        .cli(&["sdk", "install", "--dir", "../sdk"])
        .status
        .success());
    assert!(space.cli(&["init"]).status.success());
    assert!(space.cli(&["config"]).status.success());
    for args in [
        ["build", "--zig-cc", "--gcc"],
        ["build", "--make", "--zig-cc"],
    ] {
        let out = space.cli(&args);
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("--"));
    }
    let build = space.cli(&["build", "--zig-cc"]);
    assert!(String::from_utf8_lossy(&build.stderr).contains("NUWA_ZIG"));
    assert!(!space.0.join("app/gccout").exists());
}

#[test]
fn help_is_in_english() {
    let s = Space::new("help");
    for args in [
        &["--help"][..],
        &["sdk", "--help"],
        &["pack", "--help"],
        &["flash", "--help"],
    ] {
        let output = s.cli(args);
        assert!(output.status.success());
        assert!(output.stdout.starts_with(b"Nuwa "));
        assert!(output.stdout.is_ascii());
    }
}

#[test]
fn flash_rejects_invalid_options_ambiguous_outputs_and_invalid_packages_offline() {
    let s = Space::new("flash");
    let out = s.0.join("app/gccout");
    fs::create_dir(&out).unwrap();
    fs::write(s.0.join("app/nuwa.toml"), "").unwrap();
    fs::write(out.join("F9D_A_base.binpkg"), "not an application").unwrap();
    let check = || String::from_utf8(s.cli(&["flash", "--check"]).stderr).unwrap();
    assert!(check().contains("Expected one application"));
    fs::write(out.join("one.binpkg"), "invalid").unwrap();
    assert!(check().contains("four-image"));
    fs::write(out.join("two.binpkg"), "invalid").unwrap();
    assert!(check().contains("Expected one application"));
    for args in [
        &["flash", "--probe", "--yes"][..],
        &["flash", "--check", "--yes"],
        &["flash", "--force"],
        &["flash", "--full"],
    ] {
        let err = s.cli(args);
        assert!(!err.status.success());
        assert!(String::from_utf8_lossy(&err.stderr).contains("Invalid flash arguments"));
    }
    assert!(!s.0.join(".profile").exists());
}

#[test]
fn zig_build_requires_neither_make_msys_nor_fcelf() {
    let s = Space::new("zig_only");
    s.register();
    let sdk = s.0.join("sdk");
    for file in ["Makefile", "rules/Makefile.rules", "components/Makefile"] {
        fs::remove_file(sdk.join(file)).unwrap();
    }
    assert!(s.cli(&["init"]).status.success());
    let previous = s.0.join("app/gccout");
    fs::create_dir(&previous).unwrap();
    for args in [&["doctor"][..], &["build"], &["build", "--native-pack"]] {
        let error = s.cli(args);
        assert!(!error.status.success());
        assert!(String::from_utf8_lossy(&error.stderr).contains("NUWA_ZIG"));
    }
    assert!(previous.exists());
    assert!(!s.0.join(".profile/cat1/cache").exists());
}

#[test]
fn local_install_only() {
    let s = Space::new("local");
    assert!(s.cli(&["help"]).status.success());
    assert!(s.cli(&["help", "sdk"]).status.success());
    for args in [
        &["sdk", "install", "--dir", "."][..],
        &["sdk", "install", "https://example.invalid/sdk"],
        &["sdk", "install", "--dir", "https://example.invalid/sdk"],
        &["sdk", "install", "--dir"],
        &["sdk", "list"],
    ] {
        assert!(!s.cli(args).status.success(), "{args:?}");
    }
    assert!(!s.0.join(".profile").exists());
}

#[test]
fn registration_is_required_even_with_a_legacy_environment() {
    let s = Space::new("clean_profile");
    fixture(&s.0.join("sdk"));
    for op in ["init", "build", "doctor"] {
        let output = s.cli(&[op]);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("sdk install --dir"));
    }
    assert_eq!(fs::read_dir(s.0.join("app")).unwrap().count(), 0);
}

#[test]
fn empty_init_no_overwrite_and_clean_scope() {
    let s = Space::new("init");
    s.register();
    let app = s.0.join("app");
    assert!(s.cli(&["init"]).status.success());
    assert!(app.join("src/app.c").is_file());
    assert!(app.join("nuwa.toml").is_file());
    assert!(!app.join("config").exists());
    assert!(!app.join("Makefile").exists());
    assert!(!app.join("tools").exists());
    let source = fs::read_to_string(app.join("src/app.c")).unwrap();
    assert!(source.contains("void user_main(void)"));
    assert!(source.contains("badge_display_run(badge_frame)"));
    let output = s.cli(&["config"]);
    assert!(output.status.success());
    let config = String::from_utf8(output.stdout)
        .unwrap()
        .parse::<toml::Table>()
        .unwrap();
    assert_eq!(config["cat1"]["board"].as_str(), Some("badge1698"));
    assert_eq!(config["cat1"].as_table().unwrap().len(), 3);
    fs::write(app.join("src/app.c"), "my app").unwrap();
    assert!(!s.cli(&["init"]).status.success());
    fs::create_dir(app.join("gccout")).unwrap();
    assert!(s.cli(&["clean"]).status.success());
    assert!(!app.join("gccout").exists());
    assert_eq!(fs::read_to_string(app.join("src/app.c")).unwrap(), "my app");
}

#[test]
fn config_only_projects_are_not_recognized() {
    let s = Space::new("old");
    s.register();
    let app = s.0.join("app");
    fs::create_dir(app.join("src")).unwrap();
    fs::create_dir(app.join("gccout")).unwrap();
    fs::write(app.join("config"), "PROJECT := old").unwrap();
    for op in ["build", "config", "clean"] {
        let output = s.cli(&[op]);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("nuwa.toml"));
    }
    assert!(app.join("gccout").is_dir());
}

#[test]
fn invalid_toml_fails_before_clean_or_toolchain_extraction() {
    let s = Space::new("bad_manifest");
    s.register();
    assert!(s.cli(&["init"]).status.success());
    let app = s.0.join("app");
    fs::create_dir(app.join("gccout")).unwrap();
    let path = app.join("nuwa.toml");
    let text = fs::read_to_string(&path).unwrap();
    for bad in [
        format!("{text}\nrtc = true"),
        format!("{text}\ntilt = false"),
        text.replace("badge1698", "unknown"),
        text.replace("cat1", "other"),
        text.replace("01", "$(shell echo invalid)"),
        format!("{text}\n[build]\nextra_src_dirs = ['../other']"),
        format!("{text}\n[build]\nextra_sources = ['readme.txt']"),
        format!("{text}\n[unfinished"),
    ] {
        fs::write(&path, bad).unwrap();
        let output = s.cli(&["build"]);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("nuwa.toml"));
        assert!(app.join("gccout").is_dir());
        assert!(!s.0.join(".profile/cat1/cache").exists());
    }
    fs::write(&path, text).unwrap();
    for arg in ["BADGE_RTC=y", "BADGE_TILT=y"] {
        let output = s.cli(&["build", arg]);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("Unsupported build option"));
        assert!(app.join("gccout").is_dir());
    }
}

#[test]
fn config_reads_toml_without_sdk_or_legacy_config() {
    let s = Space::new("toml");
    let app = s.0.join("app");
    fs::write(
        app.join("nuwa.toml"),
        r#"
[project]
name = "Timer"
platform = "cat1"
version = "0.1.0"
[cat1]
modem = "NT26F9D0"
base_pkg = "F9D_A"
[build]
extra_src_dirs = ["src/display"]
"#,
    )
    .unwrap();
    fs::write(app.join("config"), "PROJECT := ignored").unwrap();
    let output = s.cli(&["config"]);
    assert!(output.status.success());
    let data = String::from_utf8(output.stdout)
        .unwrap()
        .parse::<toml::Table>()
        .unwrap();
    assert_eq!(data["project"]["name"].as_str(), Some("Timer"));
    assert_eq!(data["cat1"]["modem"].as_str(), Some("NT26F9D0"));
    assert_eq!(data["cat1"]["base_pkg"].as_str(), Some("F9D_A"));
    assert_eq!(data["cat1"].as_table().unwrap().len(), 2);
    assert_eq!(
        data["build"]["extra_src_dirs"][0].as_str(),
        Some("src/display")
    );
    assert!(!s.0.join(".profile").exists());
}

#[test]
fn registration_persists_without_copying_or_editing_the_sdk() {
    let s = Space::new("sdk");
    s.register();
    s.register();
    let profile = s.0.join(".profile/cat1");
    assert_eq!(fs::read_dir(&profile).unwrap().count(), 1);
    let saved = fs::read_to_string(profile.join("sdk.toml")).unwrap();
    assert_eq!(
        saved.parse::<toml::Table>().unwrap()["version"].as_str(),
        Some("1.6.02")
    );
    let dir = s.0.join("sdk");
    assert_eq!(
        fs::read_to_string(dir.join("rules/Makefile.rules")).unwrap(),
        "include $(TOP)/examples/Makefile\n"
    );
    assert!(!dir.join("tools/toolchain/gcc").exists());
    assert!(!dir.join("components/badge1698").exists());
    fixture(&s.0.join("bad"));
    fs::write(s.0.join("bad/rules/Makefile.defs"), "unsupported").unwrap();
    for invalid in ["missing", "../bad"] {
        assert!(!s
            .cli(&["sdk", "install", "--dir", invalid])
            .status
            .success());
    }
    assert_eq!(fs::read_to_string(profile.join("sdk.toml")).unwrap(), saved);
    let p = s.cli(&["sdk", "path"]);
    assert!(p.status.success());
    assert_eq!(
        fs::canonicalize(String::from_utf8(p.stdout).unwrap().trim()).unwrap(),
        dir.canonicalize().unwrap()
    );
    fs::rename(&dir, s.0.join("other")).unwrap();
    assert!(!s.cli(&["init"]).status.success());
    assert!(s
        .cli(&["sdk", "install", "--dir", "../other"])
        .status
        .success());
    assert!(s.cli(&["init"]).status.success());
}

#[test]
fn catalog_checks_model_package_and_product_before_writing() {
    let s = Space::new("selection");
    s.register();
    let table = s.cli(&["targets", "NT26F9D0"]);
    let lines = String::from_utf8(table.stdout).unwrap();
    assert!(lines.contains("F9D_A") && lines.contains("F9D_B") && !lines.contains("F6D_A"));
    let missing = s.cli(&["targets", "NT26F8D0"]);
    assert!(String::from_utf8_lossy(&missing.stdout).contains("missing"));
    for args in [
        vec!["--modem", "NT26F9D0"],
        vec!["--modem", "NT26F9D0", "--base-pkg", "F6D_A"],
        vec!["--board", "badge1698", "--base-pkg", "F9D_B"],
        vec!["--modem", "NT26F8D0", "--base-pkg", "F8D_A"],
    ] {
        let mut cmd = vec!["init", "bad"];
        cmd.extend(args);
        assert!(!s.cli(&cmd).status.success());
        assert!(!s.0.join("app/bad").exists());
    }
    assert!(s
        .cli(&["init", "eu", "--modem", "NT26F6D0-EU"])
        .status
        .success());
    let eu = fs::read_to_string(s.0.join("app/eu/nuwa.toml")).unwrap();
    assert!(eu.contains("NT26F6D0_EU") && eu.contains("F6D_A"));
    assert!(s
        .cli(&["init", "vsim", "--modem", "NT26F9D0", "--base-pkg", "F9D_B"])
        .status
        .success());
    fs::write(
        s.0.join("sdk/components/basePkg/F9D_B/mem_map.txt"),
        "#define PKG_PRODUCT EC716E_PRD",
    )
    .unwrap();
    let bad = s.cli(&["init", "bad", "--modem", "NT26F9D0", "--base-pkg", "F9D_B"]);
    assert!(!bad.status.success());
    assert!(String::from_utf8_lossy(&bad.stderr).contains("mismatch"));
}

#[test]
fn badge_f8d_requires_matching_modem_and_installed_base() {
    let s = Space::new("badge_f8d");
    s.register();
    let args = [
        "init",
        "badge",
        "--board",
        "badge1698",
        "--modem",
        "NT26F8D0",
    ];
    assert!(!s.cli(&args).status.success());
    let base = s.0.join("sdk/components/basePkg");
    let dst = base.join("F8D_A");
    fs::create_dir_all(dst.join("lib")).unwrap();
    for name in [
        "partition_info.txt",
        "ap_bootloader.bin",
        "ap_lierda_app.bin",
        "cp-demo-flash.bin",
        "comdb.txt",
        "lib/base.a",
    ] {
        fs::write(dst.join(name), "fixture").unwrap();
    }
    fs::write(dst.join("mem_map.txt"), "#define PKG_PRODUCT EC718UM_PRD\n").unwrap();
    assert!(s.cli(&args).status.success());
    let raw = fs::read_to_string(s.0.join("app/badge/nuwa.toml")).unwrap();
    let conf = raw.parse::<toml::Table>().unwrap();
    assert_eq!(conf["cat1"]["base_pkg"].as_str(), Some("F8D_A"));
    assert_eq!(conf["cat1"]["modem"].as_str(), Some("NT26F8D0"));
    for (model, pkg) in [
        ("NT26F9D0", "F8D_A"),
        ("NT26F8D0", "F9D_A"),
        ("NT26F6D0", "F6D_A"),
    ] {
        let bad = s.cli(&[
            "init",
            "bad",
            "--board",
            "badge1698",
            "--modem",
            model,
            "--base-pkg",
            pkg,
        ]);
        assert!(!bad.status.success());
        assert!(!s.0.join("app/bad").exists());
    }
}

#[test]
fn other_boards() {
    let s = Space::new("boards");
    s.register();
    for board in ["openkit", "generic"] {
        assert!(s.cli(&["init", board, "--board", board]).status.success());
        assert!(s
            .0
            .join("app")
            .join(board)
            .join("inc/user_main.h")
            .is_file());
        let raw = fs::read_to_string(s.0.join("app").join(board).join("nuwa.toml")).unwrap();
        let data = raw.parse::<toml::Table>().unwrap();
        let cat1 = data["cat1"].as_table().unwrap();
        assert_eq!(cat1.contains_key("board"), board != "generic");
        assert!(!cat1.contains_key("rtc") && !cat1.contains_key("tilt"));
    }
    assert!(!s
        .cli(&["init", "bad", "--board", "missing"])
        .status
        .success());
    assert!(!s.0.join("app/bad").exists());
}
