//! Registration only inspects local files. Never run Make or extract archives here.
use crate::{fail, safe_path, Result};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

pub const HELP: &str = "Nuwa / Cat.1 SDK\n\nUsage
  nuwa cat1 sdk install --dir <sdk-root>
  nuwa cat1 sdk path
  nuwa cat1 doctor

Extract the full OpenCPU repository. Select the directory containing Makefile, rules, components and tools.
Only the path and SDK version are saved. Run install again to switch SDKs.";

const HINT: &str = "Run nuwa cat1 sdk install --dir <sdk-root>";
pub fn home() -> Result<PathBuf> {
    let home = match env::var_os("NUWA_HOME").filter(|v| !v.is_empty()) {
        Some(h) => PathBuf::from(h),
        None => env::home_dir()
            .ok_or("Cannot locate the home directory. Set NUWA_HOME.")?
            .join(".nuwa"),
    };
    if !home.is_absolute() {
        return Err("NUWA_HOME must be an absolute path".into());
    }
    Ok(home.join("cat1"))
}

fn normalized(dir: &str) -> Result<PathBuf> {
    if dir.is_empty() || dir.contains("://") || dir.starts_with(r"\\") || dir.starts_with("//") {
        return Err("Only local SDK directories are supported".into());
    }
    let path =
        fs::canonicalize(dir).map_err(|e| format!("Cannot open SDK directory '{dir}' ({e})"))?;
    // Windows verbatim paths are not understood by MSYS.
    let s = path.to_str().ok_or("Unsupported path encoding")?;
    let p = PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(s));
    if !p.is_absolute() || !p.is_dir() {
        return Err("Extract the complete repository and specify its local directory".into());
    }
    safe_path(&p)?;
    Ok(p)
}

pub struct Sdk {
    pub catalog: crate::targets::Catalog,
    pub root: PathBuf,
    pub version: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Registration {
    root: PathBuf,
    version: String,
}

fn version(root: &Path) -> Result<String> {
    let defs = fs::read_to_string(root.join("rules/Makefile.defs")).map_err(fail)?;
    let mut values = vec![];
    for field in [
        "SDK_VERSION_MAJOR",
        "SDK_VERSION_MINOR",
        "SDK_VERSION_PATCH",
    ] {
        let value = defs
            .lines()
            .find_map(|line| {
                let (key, value) = line.split_once('=')?;
                let value = value.split('#').next()?.trim();
                (key.trim_end_matches([' ', '\t', '?', ':']) == field
                    && !value.is_empty()
                    && value.bytes().all(|b| b.is_ascii_digit()))
                .then_some(value)
            })
            .ok_or_else(|| format!("Missing or invalid SDK version field {field}"))?;
        values.push(value);
    }
    Ok(values.join("."))
}

fn inspect(root: PathBuf) -> Result<Sdk> {
    // These two files provide version and model metadata even without Make.
    for f in [
        "rules/Makefile.defs",
        "rules/Makefile.modem",
        "config/default.ini",
        "config/iodriver.ini",
    ] {
        if !root.join(f).is_file() {
            return Err(format!("Incomplete SDK at {}. Missing {f}", root.display()));
        }
    }
    let version = version(&root)?;
    Ok(Sdk {
        catalog: crate::targets::Catalog::load(&root)?,
        root,
        version,
    })
}

pub fn check_build_inputs(root: &Path) -> Result<()> {
    for file in [
        "components/kernel/core/main.c",
        "components/kernel/core/syscalls.c",
        "components/kernel/core/appram.c",
        "components/kernel/app.ld",
        "components/kernel/include/mem_map.h",
        "components/precfg/src/defconfig.c",
        "components/precfg/src/driveio.c",
    ] {
        if !root.join(file).is_file() {
            return Err(format!(
                "Incomplete SDK at {}. Missing {file}",
                root.display()
            ));
        }
    }
    let ext = if cfg!(windows) && root.join("tools/precfg/defaultCfg.exe").is_file() {
        "exe"
    } else {
        "py"
    };
    for name in ["defaultCfg", "ioResource"] {
        let file = root.join(format!("tools/precfg/{name}.{ext}"));
        if !file.is_file() {
            return Err(format!("Missing SDK configuration tool {}", file.display()));
        }
    }
    Ok(())
}

// Read the legacy rules only for an explicit --make build.
pub fn legacy_rules(root: &Path) -> Result<String> {
    // Redirect the SDK's example include in a build-only copy of its native rules.
    // The local standalone-capable SDK uses a second include in an ifeq branch.
    let original = fs::read_to_string(root.join("rules/Makefile.rules")).map_err(fail)?;
    let hook = if original.contains("include $(TOP)/rules/Makefile.external") {
        "include $(TOP)/rules/Makefile.external"
    } else {
        "include $(TOP)/examples/Makefile"
    };
    if original.lines().filter(|l| l.trim() == hook).count() != 1 {
        return Err("Unsupported application entry in rules/Makefile.rules".into());
    }
    let rules = original
        .lines()
        .map(|l| {
            if l.trim() == hook {
                "include $(NUWA_DIR)/application.mk"
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(rules)
}

fn install(dir: &str) -> Result<()> {
    let sdk = inspect(normalized(dir)?)?;
    let parent = home()?;
    let path = parent.join("sdk.toml");
    let data = toml::to_string(&Registration {
        root: sdk.root.clone(),
        version: sdk.version.clone(),
    })
    .map_err(|e| e.to_string())?;
    fs::create_dir_all(&parent).map_err(fail)?;
    let tmp = parent.join(format!(".sdk-{}.tmp", std::process::id()));
    let mut f = fs::File::create_new(&tmp).map_err(fail)?;
    let save = || -> std::io::Result<()> {
        f.write_all(data.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, &path)
    };
    if let Err(e) = save() {
        let _ = fs::remove_file(&tmp);
        return Err(fail(e));
    }
    println!(
        "Registered Cat.1 SDK {} at {}\nConfig  {}",
        sdk.version,
        sdk.root.display(),
        path.display()
    );
    Ok(())
}

pub fn current() -> Result<Sdk> {
    let profile = home()?.join("sdk.toml");
    // A portable development kit works without modifying the user's profile.
    // An explicit registration always takes precedence.
    if !profile.try_exists().map_err(fail)? {
        if let Some(bin) = env::current_exe().map_err(fail)?.parent() {
            let local = bin.join("sdk");
            if local.join("rules/Makefile.defs").is_file() {
                return inspect(normalized(local.to_str().ok_or("Invalid SDK path")?)?);
            }
        }
    }
    let text = fs::read_to_string(&profile).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("No Cat.1 SDK registered. {HINT}")
        } else {
            fail(e)
        }
    })?;
    let saved: Registration =
        toml::from_str(&text).map_err(|e| format!("Invalid {}: {e}\n{HINT}", profile.display()))?;
    let dir = saved
        .root
        .to_str()
        .filter(|p| Path::new(p).is_absolute())
        .ok_or_else(|| format!("Invalid SDK path in profile. {HINT}"))?;
    let sdk = normalized(dir)
        .and_then(inspect)
        .map_err(|e| format!("{e}. {HINT}"))?;
    if saved.version != sdk.version {
        return Err(format!("SDK version has changed. {HINT}"));
    }
    Ok(sdk)
}

pub fn run(args: &[String]) -> Result<()> {
    match args {
        [cmd, flag, dir] if cmd == "install" && flag == "--dir" => install(dir),
        [cmd] if cmd == "path" => {
            println!("{}", current()?.root.display());
            Ok(())
        }
        [] | [_] if args.is_empty() || args[0] == "help" => {
            println!("{HELP}");
            Ok(())
        }
        _ => Err(format!(
            "Only local installation is supported. {HINT} or nuwa cat1 sdk path"
        )),
    }
}
