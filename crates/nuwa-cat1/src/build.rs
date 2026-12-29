use crate::{
    fail,
    manifest::{plan::Plan, Manifest},
    project, safe_name,
    sdk::{self, Sdk},
    toolchain, Result,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

// Preserve the same relative paths inside the application's gccout/.nuwa.
macro_rules! assets {
    ($($path:literal),+ $(,)?) => {
        &[$(($path, include_str!(concat!("../assets/", $path)))),+]
    };
}

const FILES: &[(&str, &str)] = assets!(
    "badge1698/board.c",
    "badge1698/tilt.c",
    "badge1698/paint.c",
    "badge1698/badge.h",
    "badge1698/iodriver.ini",
    "badge1698/user_main.h",
    "badge1698/pinmap.h",
    "badge1698/lierda_log.h",
);

// In the affected SDK, a byte count is used as a uint32_t element count.
// Shadow only this exact loop in the build directory. Leave the SDK intact.
fn corrected_zi(source: &str) -> Option<String> {
    let source = source.replace("\r\n", "\n");
    let original = r#"void setZiDataToZero(void)
{
    uint32_t *start_addr = &(Image$$LOAD_DRAM_SHARED$$ZI$$Base);
    uint32_t *end_addr   = &(Image$$LOAD_DRAM_SHARED$$ZI$$Limit);
    uint32_t length      = (uint32_t)end_addr - (uint32_t)start_addr;

    while (length > 0)
    {
        start_addr[length - 1] = 0;
        length--;
    }
}"#;
    let fixed = original.replace(
        "(uint32_t)end_addr - (uint32_t)start_addr;",
        "((uint32_t)end_addr - (uint32_t)start_addr) / sizeof(*start_addr);",
    );
    source
        .contains(original)
        .then(|| source.replacen(original, &fixed, 1))
}

#[test]
fn zi_fix_leaves_other_startup_code_untouched() {
    assert_eq!(corrected_zi("void setZiDataToZero(void) {}"), None);
}

pub fn clean(out: &Path) -> Result<()> {
    if out.is_symlink() {
        return Err("gccout must not be a symbolic link".into());
    }
    if out.exists() {
        fs::remove_dir_all(out).map_err(fail)?;
    }
    Ok(())
}

pub(crate) fn startup_fix(sdk: &Sdk) -> Option<String> {
    if sdk.version != "1.7.0" {
        return None;
    }
    let src = fs::read_to_string(sdk.root.join("components/kernel/core/appram.c")).ok()?;
    corrected_zi(&src)
}

pub fn zig() -> Result<PathBuf> {
    let exe = format!("zig{}", env::consts::EXE_SUFFIX);
    let tool = if let Some(path) = env::var_os("NUWA_ZIG").filter(|s| !s.is_empty()) {
        let p = PathBuf::from(path);
        if !p.is_absolute() {
            return Err("NUWA_ZIG must be the absolute path to Zig 0.14.1".into());
        }
        p
    } else {
        let bin = env::current_exe().map_err(fail)?;
        let bundled = bin
            .parent()
            .ok_or("Cannot locate Nuwa")?
            .join("zig")
            .join(&exe);
        if bundled.is_file() {
            bundled
        } else {
            PathBuf::from(&exe)
        }
    };
    let out = Command::new(&tool).arg("version").output().map_err(|e| {
        format!(
            "Cannot run {} ({e}). Set NUWA_ZIG to Zig 0.14.1.",
            tool.display()
        )
    })?;
    let version = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() || version.trim() != "0.14.1" {
        return Err(format!(
            "Expected Zig 0.14.1, found '{}'. Set NUWA_ZIG to a compatible binary.",
            version.trim()
        ));
    }
    Ok(tool)
}

fn prepare(out: &Path, startup: Option<&str>, incremental: bool, key: &str) -> Result<PathBuf> {
    use sha2::{Digest, Sha256};
    let key = format!("{:x}", Sha256::digest(key));
    let dir = out.join(".nuwa");
    if out.is_symlink() || dir.is_symlink() {
        return Err("The build directory must not be a symbolic link".into());
    }
    if !incremental || fs::read_to_string(dir.join("settings")).as_deref().ok() != Some(&key) {
        clean(out)?;
    } else {
        fs::remove_dir_all(&dir).map_err(fail)?;
    }
    fs::create_dir_all(dir.join("badge1698")).map_err(fail)?;
    for (name, src) in FILES {
        fs::write(dir.join(name), src).map_err(fail)?;
    }
    if let Some(fixed) = startup {
        fs::create_dir_all(dir.join("components/kernel/core")).map_err(fail)?;
        fs::write(dir.join("components/kernel/core/appram.c"), fixed).map_err(fail)?;
        println!("SDK      Corrected ZI word count in the build directory");
    }
    fs::write(dir.join("settings"), key).map_err(fail)?;
    Ok(dir)
}

fn legacy_command(
    sdk: &Sdk,
    dir: &Path,
    gcc: &Path,
    settings: &str,
    rules: &str,
    options: &[&str],
) -> Result<Command> {
    for (name, src) in assets!("build.mk", "lvgl.mk", "application.mk") {
        fs::write(dir.join(name), src).map_err(fail)?;
    }
    fs::write(dir.join("rules.mk"), rules).map_err(fail)?;
    fs::write(dir.join("project.mk"), settings).map_err(fail)?;
    let mut cmd = if cfg!(windows) {
        let bin = sdk.root.join("tools/msys64/usr/bin");
        let paths = env::var_os("PATH").unwrap_or_default();
        let mut make = Command::new(bin.join("make.exe"));
        make.env(
            "PATH",
            env::join_paths(std::iter::once(bin).chain(env::split_paths(&paths)))
                .map_err(|e| e.to_string())?,
        );
        make
    } else {
        Command::new("make")
    };
    cmd.env("NUWA_CAT1_BIN", env::current_exe().map_err(fail)?)
        .env("CAT1_SDK", &sdk.root)
        .env("NUWA_GCC", gcc)
        .env_remove("CAT1_PROJECT_DIR")
        .args([
            "-j4",
            "-f",
            "build.mk",
            "build",
            "FCELF=\"$$NUWA_CAT1_BIN\" pack",
        ])
        .args(options);
    Ok(cmd)
}

// ARM GNU 10 escapes drive colons in Make dependencies (E\:/...). Zig
// interprets that backslash as a path separator. Normalize only the .d file.
#[cfg(windows)]
pub fn compile_windows(args: &[String]) -> Result<()> {
    let (gcc, args) = args.split_first().ok_or("Expected ARM GCC")?;
    let dep = args
        .windows(2)
        .find(|a| a[0] == "-MF")
        .map(|a| Path::new(&a[1]))
        .filter(|p| p.file_name().is_some_and(|f| f == "headers.d"))
        .ok_or("Expected headers.d")?;
    if !Path::new(gcc).is_absolute() || !Path::new(gcc).ends_with("arm-none-eabi-gcc.exe") {
        return Err("Expected absolute ARM GCC path".into());
    }
    if !Command::new(gcc)
        .args(args)
        .status()
        .map_err(fail)?
        .success()
    {
        return Err("ARM GCC compilation failed".into());
    }
    let deps = fs::read_to_string(dep).map_err(fail)?;
    fs::write(dep, deps.replace(r"\:", ":")).map_err(fail)
}

// GNU ld assigns the APP-specific section a flash load address implicitly.
// LLD treats it as a new RAM segment unless placed with the initialized data.
fn lld_script(sdk: &Sdk) -> Result<String> {
    let original = fs::read_to_string(sdk.root.join("components/kernel/app.ld")).map_err(fail)?;
    if original.contains(".custFAZIData") {
        return Ok(original);
    }
    if original.matches("*(.data*)").count() != 1 || !original.contains("LOADADDR(.data)") {
        return Err("Unsupported SDK linker script for zig cc".into());
    }
    Ok(original.replacen("*(.data*)", "*(.data*)\n    *(.custFAZIData.*)", 1))
}

pub fn run(sdk: &Sdk, args: &[String]) -> Result<()> {
    let root = project()?;
    let manifest = Manifest::load(&root)?;
    println!("Target   {}", manifest.check_target(&sdk.catalog)?);
    let out = root.join("gccout");
    let mut incremental = false;
    let mut legacy = false;
    let mut compiler = None;
    let mut options = vec![];
    for a in args {
        match a.as_str() {
            "--zig-cc" | "--gcc" => {
                if compiler.replace(a == "--zig-cc").is_some() {
                    return Err("Choose only one of --zig-cc and --gcc".into());
                }
                continue;
            }
            "--native-pack" => continue, // Backward-compatible. Both backends use Nuwa.
            "--incremental" => {
                incremental = true;
                continue;
            }
            "--make" => {
                legacy = true;
                continue;
            }
            _ => (),
        }
        let (k, v) = a
            .split_once('=')
            .ok_or_else(|| format!("Invalid build option '{a}'"))?;
        if !(k.starts_with("APP_") || k.starts_with("BUILD_")) || !safe_name(k) || !safe_name(v) {
            return Err(format!("Unsupported build option '{a}'"));
        }
        options.push(a.as_str());
    }
    if legacy && compiler == Some(true) {
        return Err("--make requires ARM GCC. Remove --make for zig cc.".into());
    }
    let zig_cc = compiler.unwrap_or(cfg!(target_os = "macos"));
    let startup = startup_fix(sdk);
    // Resolve and validate the complete plan before replacing previous outputs.
    let (mut cmd, dir) = if legacy {
        let gcc = toolchain::locate(&sdk.root)?;
        let rules = sdk::legacy_rules(&sdk.root)?;
        let settings = manifest.settings();
        let key = format!(
            "make\n{}\n{}\n{}\n{:?}\n{settings}",
            sdk.root.display(),
            sdk.version,
            gcc.dir.display(),
            options
        );
        gcc.prepare(&sdk.root)?;
        let dir = prepare(&out, startup.as_deref(), incremental, &key)?;
        println!("Build    SDK Make (explicit)");
        (
            legacy_command(sdk, &dir, &gcc.dir, &settings, &rules, &options)?,
            dir,
        )
    } else {
        let tool = zig()?;
        sdk::check_build_inputs(&sdk.root)?;
        let gcc = (!zig_cc)
            .then(|| toolchain::locate(&sdk.root))
            .transpose()?;
        let tools = match &gcc {
            Some(gcc) => gcc.dir.clone(),
            None => toolchain::runtime(&sdk.root)?,
        };
        let script = zig_cc.then(|| lld_script(sdk)).transpose()?;
        let plan = Plan::resolve(
            &manifest,
            sdk,
            &root,
            &tools,
            &options,
            startup.is_some(),
            zig_cc,
        )?;
        let json = serde_json::to_string_pretty(&plan).map_err(|e| e.to_string())?;
        if let Some(gcc) = gcc {
            gcc.prepare(&sdk.root)?;
            gcc.check_files()?;
        }
        let dir = prepare(&out, startup.as_deref(), incremental, &json)?;
        fs::create_dir_all(out.join("components/precfg/src")).map_err(fail)?;
        fs::write(dir.join("build.zig"), include_str!("../assets/build.zig")).map_err(fail)?;
        fs::write(dir.join("plan.json"), &json).map_err(fail)?;
        if let Some(script) = script {
            fs::write(dir.join("app-zig.ld"), script).map_err(fail)?;
            println!("Build    Zig 0.14.1 (zig cc + LLD)  {}", tools.display());
        } else {
            println!("Build    Zig 0.14.1 + ARM GCC  {}", tools.display());
        }
        let mut cmd = Command::new(tool);
        let summary = if incremental { "new" } else { "failures" };
        cmd.args(["build", "-j4", "--summary", summary, "--prefix"])
            .arg(&out)
            .arg("--cache-dir")
            .arg(out.join(".zig-cache"))
            .env_remove("ZIG_LOCAL_CACHE_DIR");
        (cmd, dir)
    };
    println!(
        "SDK      {}  {}\nProject  {}\nPacker   Nuwa (binpkg v111)",
        sdk.version,
        sdk.root.display(),
        root.display()
    );
    let status = cmd.current_dir(&dir).status().map_err(fail)?;
    if !status.success() {
        return Err("Build failed. Check the compiler output above.".into());
    }
    let mut packages = vec![];
    for f in fs::read_dir(&out).map_err(fail)? {
        let file = f.map_err(fail)?;
        let name = file.file_name();
        let name = name.to_string_lossy();
        if name.ends_with(".binpkg")
            && !name.ends_with("_base.binpkg")
            && file.file_type().map_err(fail)?.is_file()
            && file.metadata().map_err(fail)?.len() > 0
        {
            packages.push(file.path());
        }
    }
    if packages.len() != 1 {
        return Err(
            "Expected exactly one application package. Run 'nuwa cat1 build' for a full rebuild."
                .into(),
        );
    }
    println!("Package  {}", packages[0].display());
    Ok(())
}
