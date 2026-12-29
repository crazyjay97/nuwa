mod build;
mod flash;
mod manifest;
mod pack;
mod sdk;
mod targets;
mod toolchain;
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

const HELP: &str = "Nuwa / Cat.1\n\nUsage
  nuwa cat1 sdk install --dir <sdk-root>
  nuwa cat1 sdk path
  nuwa cat1 targets [modem|chip|base-pkg]
  nuwa cat1 init [directory] [--board badge1698|openkit|generic] [--modem MODEL] [--base-pkg PACKAGE]
  nuwa cat1 config
  nuwa cat1 build [--incremental] [--zig-cc | --gcc | --make] [KEY=VALUE ...]
  nuwa cat1 flash [--probe | --check [FILE.binpkg] | [--recover] [--yes] [FILE.binpkg]]
  nuwa cat1 pack -M <SDK merge arguments>
  nuwa cat1 clean
  nuwa cat1 doctor
  nuwa cat1 help

By default, init creates a badge1698 project in the current empty directory.
For an NT26F8D0 badge use init --board badge1698 --modem NT26F8D0.
Use --modem for a generic project. Choose --base-pkg when a modem has multiple packages.
Use nuwa.toml for the build target and src/app.c for peripheral access.
Run 'nuwa cat1 config' to check the project.
Zig Build 0.14.1 uses zig cc on macOS and ARM GCC elsewhere. Nuwa packs both outputs.
--zig-cc needs the ARM runtime only. --make selects legacy SDK rules and ARM GCC.
Build output goes to gccout/. Use --incremental to reuse objects with unchanged dependencies.";
type Result<T> = std::result::Result<T, String>;
fn fail(e: io::Error) -> String {
    e.to_string()
}
fn safe_name(s: &str) -> bool {
    !s.is_empty()
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
}
fn safe_path(p: &Path) -> Result<()> {
    let t = p.to_string_lossy();
    if !t
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"_-.\\/:".contains(&b))
    {
        return Err(format!(
            "Unsupported path '{}'. Use ASCII letters, digits, dots, underscores and hyphens without spaces.",
            p.display()
        ));
    }
    Ok(())
}
fn init(args: &[String], catalog: &targets::Catalog) -> Result<()> {
    let mut iter = args.iter();
    let mut dir = None;
    let mut board = None;
    let mut modem = None;
    let mut base = None;
    while let Some(a) = iter.next() {
        match a.as_str() {
            "--board" => {
                board = Some(
                    iter.next()
                        .ok_or("Expected a board name after --board")?
                        .as_str(),
                )
            }
            "--modem" => {
                modem = Some(targets::normalize(
                    iter.next().ok_or("Expected a model after --modem")?,
                ))
            }
            "--base-pkg" => {
                base = Some(targets::normalize(
                    iter.next().ok_or("Expected a package after --base-pkg")?,
                ))
            }
            _ if !a.starts_with('-') && dir.is_none() => dir = Some(a),
            _ => return Err(format!("Invalid argument '{a}'")),
        }
    }
    let board = board.unwrap_or(if modem.is_some() {
        "generic"
    } else {
        "badge1698"
    });
    let (code, default_model, default_pkg) = match board {
        "badge1698" if modem.as_deref() == Some("NT26F8D0") || base.as_deref() == Some("F8D_A") => {
            (
                include_str!("../assets/templates/badge.c"),
                "NT26F8D0",
                "F8D_A",
            )
        }
        "badge1698" => (
            include_str!("../assets/templates/badge.c"),
            "NT26F9D0",
            "F9D_A",
        ),
        "openkit" => (
            include_str!("../assets/templates/main.c"),
            "NT26F6D0",
            "F6D_A",
        ),
        "generic" => (
            include_str!("../assets/templates/main.c"),
            "NT26FCNB60WNA",
            "F6B_A",
        ),
        _ => return Err(format!("Unknown board '{board}'")),
    };
    let package = base
        .as_deref()
        .or_else(|| (modem.is_none() || board != "generic").then_some(default_pkg));
    let modem = modem.as_deref().unwrap_or(default_model);
    let target = catalog.select(board, modem, package)?;
    let base_pkg = &target.base_pkg;
    let cwd = env::current_dir().map_err(fail)?;
    let dest = match dir {
        Some(d) if d != "." => cwd.join(d),
        _ => cwd,
    };
    safe_path(&dest)?;
    let name = dest
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| safe_name(s))
        .ok_or("Start the project name with a letter or digit. Use ASCII letters, digits, hyphens and underscores.")?;
    if dest.exists() {
        for entry in fs::read_dir(&dest).map_err(fail)? {
            if entry.map_err(fail)?.file_name() != ".git" {
                return Err("Directory is not empty. Choose a new directory.".into());
            }
        }
    }
    fs::create_dir_all(dest.join("src")).map_err(fail)?;
    let add = |file: &str, data: &str| -> Result<()> {
        let mut f = fs::File::create_new(dest.join(file)).map_err(fail)?;
        f.write_all(data.as_bytes()).map_err(fail)
    };
    let manifest = manifest::Manifest::new_project(name, board, modem, base_pkg)?;
    add("nuwa.toml", &manifest)?;
    add("src/app.c", code)?;
    if board != "badge1698" {
        fs::create_dir(dest.join("inc")).map_err(fail)?;
        add("inc/user_main.h", "#pragma once\nvoid user_main(void);\n")?;
    }
    add(".gitignore", "/gccout/\n/local.h\n")?;
    println!(
        "Created {board} project in {}\nRun 'nuwa cat1 build' inside the project.",
        dest.display()
    );
    Ok(())
}
fn project() -> Result<PathBuf> {
    let cwd = env::current_dir().map_err(fail)?;
    let root = cwd
        .ancestors()
        .find(|d| d.join("nuwa.toml").is_file())
        .ok_or("No nuwa.toml found. Open an application directory or run 'nuwa cat1 init'.")?;
    safe_path(root)?;
    Ok(root.to_owned())
}
fn run() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let op = args.first().map(String::as_str).unwrap_or("help");
    let rest = args.get(1..).unwrap_or_default();
    #[cfg(windows)]
    if op == "__cc" {
        return build::compile_windows(rest);
    }
    if matches!(op, "help" | "-h" | "--help") || rest.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "{}",
            if op == "sdk" || rest.first().is_some_and(|s| s == "sdk") {
                sdk::HELP
            } else if op == "flash" || rest.first().is_some_and(|s| s == "flash") {
                flash::HELP
            } else if op == "pack" || rest.first().is_some_and(|s| s == "pack") {
                pack::HELP
            } else {
                HELP
            }
        );
        return Ok(());
    }
    if op == "sdk" {
        return sdk::run(rest);
    }
    match op {
        "init" => init(rest, &sdk::current()?.catalog),
        "targets" if rest.len() <= 1 => sdk::current()?.catalog.print(rest.first()),
        "build" => build::run(&sdk::current()?, rest),
        "flash" => flash::run(rest),
        "pack" => pack::run(rest),
        "config" if rest.is_empty() => {
            let manifest = manifest::Manifest::load(&project()?)?;
            if sdk::home()?.join("sdk.toml").is_file() {
                manifest.check_target(&sdk::current()?.catalog)?;
            }
            print!(
                "{}",
                toml::to_string_pretty(&manifest).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "clean" if rest.is_empty() => {
            let root = project()?;
            manifest::Manifest::load(&root)?;
            let out = root.join("gccout");
            build::clean(&out)?;
            println!("Cleaned {}", out.display());
            Ok(())
        }
        "doctor" if rest.is_empty() || rest == ["--zig-cc"] || rest == ["--gcc"] => {
            let sdk = sdk::current()?;
            println!("SDK  {}  {}", sdk.version, sdk.root.display());
            println!("Zig  0.14.1  {}", build::zig()?.display());
            sdk::check_build_inputs(&sdk.root)?;
            if rest == ["--zig-cc"] || (rest.is_empty() && cfg!(target_os = "macos")) {
                println!(
                    "CC   zig cc + LLD  {}",
                    toolchain::runtime(&sdk.root)?.display()
                );
            } else {
                let gcc = toolchain::locate(&sdk.root)?;
                let status = if gcc.ready() {
                    gcc.check_files()?;
                    "ready"
                } else {
                    "will extract on first build"
                };
                println!("GCC  {}  {}", gcc.dir.display(), status);
            }
            println!("Packer  Nuwa (binpkg v111)");
            println!("Boards  badge1698 / openkit / generic");
            Ok(())
        }
        _ => Err("Invalid command or arguments. Run 'nuwa cat1 help'.".into()),
    }
}
fn main() -> ExitCode {
    if let Err(e) = run() {
        eprintln!("nuwa: {e}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
