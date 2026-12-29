//! Only load adapters installed alongside this executable. Never search the project or PATH.
use std::{
    env, fs, io,
    path::Path,
    process::{Command, ExitCode},
};

fn valid(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

fn help(bin: &Path) -> io::Result<()> {
    println!("Nuwa {}\n\nUsage\n  nuwa <platform> <command> [args...]\n  nuwa <platform> help\n  nuwa --version\n\nInstalled adapters", env!("CARGO_PKG_VERSION"));
    let mut names = Vec::new();
    for entry in fs::read_dir(bin)? {
        let entry = entry?;
        let file = entry.file_name();
        let Some(name) = file
            .to_str()
            .and_then(|s| s.strip_prefix("nuwa-"))
            .and_then(|s| s.strip_suffix(env::consts::EXE_SUFFIX))
        else {
            continue;
        };
        if valid(name) && entry.path().is_file() {
            names.push(name.to_owned());
        }
    }
    names.sort();
    if names.is_empty() {
        println!("  None. Install nuwa-<platform> in {}", bin.display());
    }
    for name in names {
        println!("  {name}    nuwa {name} help");
    }
    Ok(())
}

fn run() -> io::Result<ExitCode> {
    let exe = env::current_exe()?;
    let bin = exe
        .parent()
        .ok_or_else(|| io::Error::other("Cannot locate the installation directory"))?;
    let mut args = env::args().skip(1);
    let first = args.next().unwrap_or_else(|| "help".into());
    let show_help = matches!(first.as_str(), "help" | "-h" | "--help");
    let name = if show_help {
        args.next().unwrap_or_default()
    } else {
        first
    };
    if show_help && name.is_empty() {
        help(bin)?;
    } else if matches!(name.as_str(), "version" | "-V" | "--version") {
        println!("Nuwa {}", env!("CARGO_PKG_VERSION"));
    } else {
        if !valid(&name) {
            return Err(io::Error::other("Invalid platform name. Run 'nuwa help'."));
        }
        let adapter = bin.join(format!("nuwa-{name}{}", env::consts::EXE_SUFFIX));
        if !adapter.is_file() {
            return Err(io::Error::other(format!(
                "No adapter installed for '{name}'. Run 'nuwa help'."
            )));
        }
        let mut cmd = Command::new(adapter);
        if show_help {
            cmd.arg("help");
        }
        let status = cmd.args(args).status()?;
        return Ok(ExitCode::from(
            status
                .code()
                .and_then(|n| u8::try_from(n).ok())
                .unwrap_or(1),
        ));
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    run().unwrap_or_else(|e| {
        eprintln!("nuwa: {e}");
        ExitCode::FAILURE
    })
}
