use crate::{fail, safe_path, sdk, Result};
use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const LINUX_PARTS: [&str; 3] = [
    "gcc-arm-none-eabi-linux.tar.bz2.partaa",
    "gcc-arm-none-eabi-linux.tar.bz2.partab",
    "gcc-arm-none-eabi-linux.tar.bz2.partac",
];

/// Zig needs the target C headers and Cortex-M libraries, but no host GCC.
pub fn runtime(sdk: &Path) -> Result<PathBuf> {
    let exe = std::env::current_exe().map_err(fail)?;
    let dir = if let Some(p) = std::env::var_os("NUWA_ARM_RUNTIME").filter(|v| !v.is_empty()) {
        PathBuf::from(p)
    } else {
        [
            exe.parent().ok_or("Cannot locate Nuwa")?.join("arm-runtime"),
            sdk.join("tools/arm-runtime"),
        ].into_iter().find(|d| d.is_dir())
            .ok_or("Missing arm-runtime. Keep the arm-runtime folder beside nuwa-cat1 or set NUWA_ARM_RUNTIME to its absolute path.")?
    };
    if !dir.is_absolute() {
        return Err("NUWA_ARM_RUNTIME must be an absolute directory".into());
    }
    for name in [
        "include/stdio.h",
        "include/newlib-nano/newlib.h",
        "lib/libgcc.a",
        "lib/libc_nano.a",
        "lib/libm.a",
    ] {
        if !dir.join(name).is_file() {
            return Err(format!(
                "Incomplete ARM runtime: missing {}",
                dir.join(name).display()
            ));
        }
    }
    Ok(dir)
}

pub struct Compiler {
    pub dir: PathBuf,
    archive: PathBuf,
}

fn ready(dir: &Path) -> bool {
    dir.join(if cfg!(windows) {
        "bin/arm-none-eabi-gcc.exe"
    } else {
        "bin/arm-none-eabi-gcc"
    })
    .is_file()
}

pub fn locate(root: &Path) -> Result<Compiler> {
    if let Some(value) = std::env::var_os("NUWA_ARM_GCC").filter(|v| !v.is_empty()) {
        let dir = PathBuf::from(value);
        if !dir.is_absolute() || !ready(&dir) {
            return Err(
                "NUWA_ARM_GCC must be an absolute toolchain root containing bin/arm-none-eabi-gcc"
                    .into(),
            );
        }
        return Ok(Compiler {
            dir,
            archive: PathBuf::new(),
        });
    }
    let tools = root.join("tools/toolchain");
    let dir = tools.join("gcc");
    if ready(&dir) {
        return Ok(Compiler {
            dir,
            archive: PathBuf::new(),
        });
    }
    if !cfg!(any(
        windows,
        all(target_os = "linux", target_arch = "x86_64")
    )) {
        return Err("Set NUWA_ARM_GCC to an ARM GCC toolchain for this host.".into());
    }
    let archives = if cfg!(windows) {
        if !root.join("tools/7z/7z.exe").is_file() {
            return Err("SDK is missing tools/7z/7z.exe".into());
        }
        vec!["gcc-arm-none-eabi-windows.7z"]
    } else {
        LINUX_PARTS.to_vec()
    };
    // Separate SDKs and toolchain revisions must not reuse stale binaries.
    let mut key = DefaultHasher::new();
    for file in &archives {
        let file = tools.join(file);
        let meta = fs::metadata(&file)
            .map_err(|_| format!("Missing toolchain archive {}", file.display()))?;
        if !meta.is_file() || meta.len() == 0 {
            return Err(format!("Invalid toolchain archive {}", file.display()));
        }
        file.hash(&mut key);
        meta.len().hash(&mut key);
        meta.modified().map_err(fail)?.hash(&mut key);
    }
    let cache = sdk::home()?
        .join("cache")
        .join(format!("{:016x}", key.finish()));
    safe_path(&cache)?;
    Ok(Compiler {
        dir: cache.join("gcc"),
        archive: tools.join(archives[0]),
    })
}

fn extract_linux(tools: &Path, dir: &Path) -> std::io::Result<std::process::ExitStatus> {
    fs::create_dir(dir)?;
    let mut tar = Command::new("tar")
        .args(["-xjf", "-", "--strip-components=1", "-C"])
        .arg(dir)
        .stdin(Stdio::piped())
        .spawn()?;
    let transfer = LINUX_PARTS.iter().try_for_each(|part| {
        let mut input = fs::File::open(tools.join(part))?;
        std::io::copy(&mut input, tar.stdin.as_mut().unwrap()).map(|_| ())
    });
    // wait() closes the input pipe and reaps the child even on a read error.
    let status = tar.wait();
    transfer?;
    status
}

impl Compiler {
    pub fn check_files(&self) -> Result<()> {
        for tool in ["gcc", "gcc-ar", "objcopy", "size"] {
            let file = self.dir.join(format!(
                "bin/arm-none-eabi-{tool}{}",
                std::env::consts::EXE_SUFFIX
            ));
            if !file.is_file() {
                return Err(format!("Missing ARM tool {}", file.display()));
            }
        }
        for lib in [
            "lib/gcc/arm-none-eabi/10.2.1/thumb/v7-m/nofp/libgcc.a",
            "arm-none-eabi/lib/thumb/v7-m/nofp/libc_nano.a",
            "arm-none-eabi/lib/thumb/v7-m/nofp/libm.a",
        ] {
            if !self.dir.join(lib).is_file() {
                return Err(format!(
                    "Expected ARM GCC 10.2.1. Missing {lib} in {}",
                    self.dir.display()
                ));
            }
        }
        Ok(())
    }

    pub fn ready(&self) -> bool {
        ready(&self.dir)
    }

    pub fn prepare(&self, root: &Path) -> Result<()> {
        if self.ready() {
            return Ok(());
        }
        let cache = self
            .dir
            .parent()
            .ok_or("Invalid toolchain cache directory")?;
        if cache.exists() {
            return Err(format!(
                "Incomplete toolchain cache. Check {}",
                cache.display()
            ));
        }
        fs::create_dir_all(cache.parent().unwrap()).map_err(fail)?;
        let stage = cache.with_extension(format!("tmp-{}", std::process::id()));
        fs::create_dir(&stage).map_err(fail)?;
        println!("Extracting the shared toolchain to {}", cache.display());
        let extract = || -> Result<()> {
            let status = if cfg!(windows) {
                Command::new(root.join("tools/7z/7z.exe"))
                    .current_dir(&stage)
                    .args(["x", "-y"])
                    .arg(&self.archive)
                    .stdout(std::process::Stdio::null())
                    .status()
            } else {
                extract_linux(&root.join("tools/toolchain"), &stage.join("gcc"))
            }
            .map_err(fail)?;
            if !status.success() || !ready(&stage.join("gcc")) {
                return Err("Could not extract the ARM toolchain. Check the SDK archive.".into());
            }
            fs::rename(&stage, cache).map_err(fail)
        };
        let result = extract();
        // A concurrent build may have finished publishing this same cache.
        if result.is_err() {
            let _ = fs::remove_dir_all(&stage);
            if self.ready() {
                return Ok(());
            }
        }
        result
    }
}
