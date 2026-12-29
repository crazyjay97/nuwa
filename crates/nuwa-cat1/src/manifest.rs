//! Project settings are data. Only validated values reach the build graph.
pub mod plan;
use crate::{safe_name, Result};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    project: Project,
    cat1: Cat1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    build: Option<Build>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Project {
    name: String,
    version: String,
    platform: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Cat1 {
    #[serde(skip_serializing_if = "Option::is_none")]
    board: Option<String>,
    modem: String,
    base_pkg: String,
    lvgl: Option<Lvgl>,
}

impl Cat1 {
    fn board(&self) -> &str {
        self.board.as_deref().unwrap_or("generic")
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Lvgl {
    open_layout: bool,
    baji: bool,
    watchface: bool,
    watchface_earth_2015: bool,
    attitude: bool,
    salary: bool,
    map: bool,
    mp3: bool,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
struct Build {
    extra_src_dirs: Vec<String>,
    extra_inc_dirs: Vec<String>,
    extra_sources: Vec<String>,
}

fn valid_relative(path: &str) -> bool {
    path.split('/').all(|part| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    })
}

fn yes(enabled: bool) -> &'static str {
    if enabled {
        "y"
    } else {
        "n"
    }
}

impl Manifest {
    pub fn new_project(name: &str, board: &str, modem: &str, base_pkg: &str) -> Result<String> {
        let manifest = Self {
            project: Project {
                name: name.into(),
                version: "01".into(),
                platform: "cat1".into(),
            },
            cat1: Cat1 {
                board: (board != "generic").then(|| board.to_owned()),
                modem: modem.into(),
                base_pkg: base_pkg.into(),
                lvgl: None,
            },
            build: None,
        };
        manifest.validate()?;
        toml::to_string_pretty(&manifest).map_err(|e| e.to_string())
    }

    pub fn load(root: &Path) -> Result<Self> {
        let path = root.join("nuwa.toml");
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("Cannot read {} ({e})", path.display()))?;
        let mut manifest: Self =
            toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        manifest.cat1.modem = crate::targets::normalize(&manifest.cat1.modem);
        manifest.cat1.base_pkg = crate::targets::normalize(&manifest.cat1.base_pkg);
        manifest
            .validate()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(manifest)
    }

    fn validate(&self) -> Result<()> {
        if self.project.platform != "cat1" {
            return Err("project.platform must be 'cat1'".into());
        }
        if !safe_name(&self.project.name) {
            return Err(
                "Invalid project.name. Use letters, digits, underscores and hyphens.".into(),
            );
        }
        if !safe_name(&self.cat1.modem) || !safe_name(&self.cat1.base_pkg) {
            return Err("Invalid cat1.modem or cat1.base_pkg.".into());
        }
        if !self.project.version.split('.').all(safe_name) {
            return Err(
                "Invalid project.version. Use a string such as \"01\" or \"0.1.0\".".into(),
            );
        }
        match self.cat1.board() {
            "badge1698" => (),
            "generic" | "openkit" if self.cat1.lvgl.is_some() => {
                return Err("The LVGL build requires the badge1698 board.".into())
            }
            "generic" | "openkit" => (),
            _ => return Err("Unknown cat1.board. Choose badge1698, openkit or generic.".into()),
        }
        if let Some(b) = &self.build {
            for path in b
                .extra_src_dirs
                .iter()
                .chain(&b.extra_inc_dirs)
                .chain(&b.extra_sources)
            {
                if !valid_relative(path) {
                    return Err(format!("Invalid project-relative path '{path}' in [build]. Use '/' as the separator."));
                }
            }
            if b.extra_sources.iter().any(|s| !s.ends_with(".c")) {
                return Err("build.extra_sources must contain .c files".into());
            }
        }
        Ok(())
    }

    pub fn check_target(&self, catalog: &crate::targets::Catalog) -> Result<String> {
        let c = &self.cat1;
        let t = catalog.select(c.board(), &c.modem, Some(&c.base_pkg))?;
        Ok(format!("{} / {} / {}", c.modem, t.chip, t.base_pkg))
    }

    pub fn check_flash_target(&self, model: &str, path: &Path) -> Result<()> {
        let modem = match model {
            "F8D_A" => "NT26F8D0",
            "F9D_A" => "NT26F9D0",
            _ => return Err("Unsupported flash target".into()),
        };
        let prefix = format!("{}_{modem}_", self.project.name);
        if self.cat1.base_pkg != model
            || self.cat1.modem != modem
            || !path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&prefix))
        {
            return Err(
                "Package does not match nuwa.toml. Rebuild or select a file explicitly.".into(),
            );
        }
        Ok(())
    }

    pub fn settings(&self) -> String {
        let mut out = format!(
            "PROJECT := {}\nAPP_VERSION := {}\nBOARD := {}\nBUILD_COMP_THIRDPART_EN := y\n",
            self.project.name,
            self.project.version,
            self.cat1.board()
        );
        out.push_str(&format!(
            "override MODEM := {}\noverride MODEMPKG := {}\n",
            self.cat1.modem, self.cat1.base_pkg
        ));
        if let Some(lvgl) = &self.cat1.lvgl {
            for (key, value) in [
                ("APP_OPEN_LAYOUT", lvgl.open_layout),
                ("APP_BAJI_EN", lvgl.baji),
                ("APP_WATCHFACE_EN", lvgl.watchface),
                ("APP_WATCHFACE_EARTH_2015_EN", lvgl.watchface_earth_2015),
                ("APP_ATTITUDE_EN", lvgl.attitude),
                ("APP_SALARY_EN", lvgl.salary),
                ("APP_MAP_EN", lvgl.map),
                ("APP_MP3_EN", lvgl.mp3),
            ] {
                out.push_str(&format!("{key} := {}\n", yes(value)));
            }
            out.push_str("NUWA_LVGL := y\ninclude $(NUWA_DIR)/lvgl.mk\n");
        }
        if let Some(build) = &self.build {
            out.push_str(&format!(
                "APP_SRC_DIRS += {}\nAPP_INC_DIRS += {}\nAPP_SOURCES += {}\n",
                build.extra_src_dirs.join(" "),
                build.extra_inc_dirs.join(" "),
                build.extra_sources.join(" ")
            ));
        }
        out
    }
}
