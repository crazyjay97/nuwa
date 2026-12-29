use std::{
    env::consts::EXE_SUFFIX,
    fs,
    path::PathBuf,
    process::{Command, Output},
};

// Use a clean installation so tests never pick up other workspace binaries.
struct Install(PathBuf);

impl Install {
    fn new(name: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("nuwa-{}-{name}", std::process::id()));
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::copy(
            env!("CARGO_BIN_EXE_nuwa"),
            dir.join(format!("bin/nuwa{EXE_SUFFIX}")),
        )
        .unwrap();
        Self(dir)
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(self.0.join(format!("bin/nuwa{EXE_SUFFIX}")))
            .current_dir(&self.0)
            .env("NUWA_HOME", self.0.join("profile"))
            .args(args)
            .output()
            .unwrap()
    }
}

impl Drop for Install {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn runs_without_adapters_or_sdk() {
    let install = Install::new("standalone");
    for arg in ["help", "--help", "--version"] {
        let result = install.run(&[arg]);
        assert!(result.status.success());
        assert!(result.stdout.starts_with(b"Nuwa "));
        assert!(result.stdout.is_ascii());
    }
    assert!(!install
        .run(&["sdk", "install", "--dir", "."])
        .status
        .success());
    assert!(!install.0.join("profile").exists());
}

#[test]
fn forwards_arguments_and_status_only_to_installed_adapters() {
    let install = Install::new("dispatch");
    // Use the CLI itself as a stand-in for a separate adapter executable.
    let name = format!("nuwa-sample{EXE_SUFFIX}");
    fs::copy(env!("CARGO_BIN_EXE_nuwa"), install.0.join(&name)).unwrap();
    assert!(!install.run(&["sample", "--version"]).status.success());
    assert!(!install.run(&["../sample"]).status.success());
    fs::copy(env!("CARGO_BIN_EXE_nuwa"), install.0.join("bin").join(name)).unwrap();
    let result = install.run(&["sample", "--version"]);
    assert!(result.status.success());
    assert_eq!(result.stdout, install.run(&["--version"]).stdout);
    let help = install.run(&["help"]);
    assert!(String::from_utf8_lossy(&help.stdout).contains("nuwa sample help"));
    assert_eq!(install.run(&["help", "sample"]).stdout, help.stdout);
    assert!(!install.run(&["sample", "invalid"]).status.success());
}
