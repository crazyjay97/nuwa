//! Merge model selection data with the installed SDK. Never execute Make during discovery.
use crate::{fail, safe_name, Result};
use serde::Deserialize;
use std::{fs, path::Path};

#[derive(Deserialize)]
pub struct Catalog {
    target: Vec<Target>,
}

#[derive(Deserialize)]
pub struct Target {
    series: String,
    pub chip: String,
    pub base_pkg: String,
    modems: Vec<String>,
    variant: String,
    #[serde(skip)]
    problem: Option<String>,
}

pub fn normalize(name: &str) -> String {
    name.to_ascii_uppercase().replace('-', "_")
}

fn chip(root: &Path) -> Option<String> {
    let data = fs::read_to_string(root.join("mem_map.txt")).ok()?;
    data.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        if parts.next()? != "#define" || parts.next()? != "PKG_PRODUCT" {
            return None;
        }
        let name = parts.next()?.split('_').next()?;
        safe_name(name).then(|| name.to_owned())
    })
}

fn problem(dir: &Path, expected: &str) -> Option<String> {
    if !dir.is_dir() {
        return Some("missing".into());
    }
    for name in [
        "mem_map.txt",
        "partition_info.txt",
        "ap_bootloader.bin",
        "ap_lierda_app.bin",
        "cp-demo-flash.bin",
        "comdb.txt",
    ] {
        if !dir
            .join(name)
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() > 0)
        {
            return Some(format!("missing {name}"));
        }
    }
    if chip(dir).as_deref() != Some(expected) {
        return Some("PKG_PRODUCT mismatch".into());
    }
    if !fs::read_dir(dir.join("lib")).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|e| e.path().extension().is_some_and(|x| x == "a") && e.path().is_file())
    }) {
        return Some("missing libraries".into());
    }
    None
}

impl Catalog {
    pub fn load(root: &Path) -> Result<Self> {
        let mut catalog: Self =
            toml::from_str(include_str!("../assets/targets.toml")).map_err(|e| e.to_string())?;
        let base = root.join("components/basePkg");
        let rules = fs::read_to_string(root.join("rules/Makefile.modem")).map_err(fail)?;
        for line in rules.replace("\\\r\n", " ").replace("\\\n", " ").lines() {
            let Some((key, values)) = line.split('#').next().unwrap_or("").split_once('=') else {
                continue;
            };
            let Some(pkg) = key
                .trim()
                .trim_end_matches([':', '?', '+'])
                .trim_end()
                .strip_suffix("_SUPPORT_MODEMS")
            else {
                continue;
            };
            if !safe_name(pkg) {
                continue;
            }
            let row = match catalog.target.iter_mut().find(|t| t.base_pkg == pkg) {
                Some(row) => row,
                None => {
                    catalog.target.push(Target {
                        base_pkg: pkg.to_owned(),
                        series: "SDK".into(),
                        variant: "SDK".into(),
                        modems: vec![],
                        chip: chip(&base.join(pkg)).unwrap_or_else(|| "unknown".into()),
                        problem: None,
                    });
                    catalog.target.last_mut().unwrap()
                }
            };
            for modem in values.split_whitespace().filter(|v| safe_name(v)) {
                let name = normalize(modem);
                if !row.modems.contains(&name) {
                    row.modems.push(name);
                }
            }
        }
        // Keep files without a documented model visible without guessing their compatibility.
        for dir in fs::read_dir(&base).map_err(fail)?.flatten() {
            let pkg = dir.file_name().to_string_lossy().into_owned();
            if dir.path().is_dir()
                && safe_name(&pkg)
                && !catalog.target.iter().any(|t| t.base_pkg == pkg)
            {
                catalog.target.push(Target {
                    base_pkg: pkg,
                    series: "SDK".into(),
                    variant: "-".into(),
                    modems: vec![],
                    chip: chip(&dir.path()).unwrap_or_else(|| "unknown".into()),
                    problem: None,
                });
            }
        }
        for row in &mut catalog.target {
            row.problem = if row.modems.is_empty() {
                Some("unmapped".into())
            } else {
                problem(&base.join(&row.base_pkg), &row.chip)
            };
        }
        if !catalog.target.iter().any(|t| t.problem.is_none()) {
            return Err("SDK contains no complete base package with a known modem mapping".into());
        }
        Ok(catalog)
    }

    pub fn print(&self, filter: Option<&String>) -> Result<()> {
        let query = filter.map(|f| normalize(f));
        println!(
            "{:<11} {:<8} {:<10} {:<13} {:<12} MODEMS",
            "SERIES", "CHIP", "BASE_PKG", "VARIANT", "STATUS"
        );
        let mut found = false;
        for t in &self.target {
            if let Some(q) = &query {
                if q != &t.chip && q != &t.base_pkg && !t.modems.contains(q) {
                    continue;
                }
            }
            found = true;
            println!(
                "{:<11} {:<8} {:<10} {:<13} {:<12} {}",
                t.series,
                t.chip,
                t.base_pkg,
                t.variant,
                t.problem.as_deref().unwrap_or("available"),
                t.modems.join(" ")
            );
        }
        if !found {
            return Err("No matching modem, chip or base package.".into());
        }
        Ok(())
    }

    pub fn select(&self, board: &str, modem: &str, package: Option<&str>) -> Result<&Target> {
        let mut matches = self
            .target
            .iter()
            .filter(|t| t.modems.iter().any(|m| m == modem));
        let target = if let Some(pkg) = package {
            matches.find(|t| t.base_pkg == pkg).ok_or_else(|| {
                format!("Unsupported modem/package pair {modem}/{pkg}. Run 'nuwa cat1 targets'.")
            })?
        } else {
            let mut ready = matches.filter(|t| t.problem.is_none());
            let target = ready.next().ok_or_else(|| {
                format!("No available base package for {modem}. Run 'nuwa cat1 targets'.")
            })?;
            if ready.next().is_some() {
                return Err(format!("Multiple packages for {modem}. Select --base-pkg explicitly. Run 'nuwa cat1 targets {modem}'."));
            }
            target
        };
        if let Some(reason) = &target.problem {
            return Err(format!(
                "Cannot use {} for {modem} in this SDK ({reason}).",
                target.base_pkg
            ));
        }
        match board {
            "badge1698"
                if !matches!(
                    (modem, target.base_pkg.as_str()),
                    ("NT26F9D0", "F9D_A") | ("NT26F8D0", "F8D_A")
                ) =>
            {
                Err("badge1698 requires NT26F9D0/F9D_A or NT26F8D0/F8D_A.".into())
            }
            "openkit" if modem != "NT26F6D0" || target.base_pkg != "F6D_A" => {
                Err("openkit requires NT26F6D0/F6D_A.".into())
            }
            _ => Ok(target),
        }
    }
}
