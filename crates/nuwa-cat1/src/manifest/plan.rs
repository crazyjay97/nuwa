//! Resolve SDK layout and project options to data. The Zig runner owns the
//! build graph. The SDK's Make rules are not executed.
use super::{Lvgl, Manifest};
use crate::{fail, pack::map::MemoryMap, sdk::Sdk, Result};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Serialize)]
struct Group {
    archive: String, // empty = link each object directly
    sources: Vec<String>,
    flags: Vec<String>,
}

#[derive(Serialize)]
pub struct Plan {
    sdk: String,
    project: String,
    tools: String,
    zig_cc: bool,
    adapter: PathBuf,
    base: String,
    product: String,
    name: String,
    version: String,
    defs: Vec<String>,
    cflags: Vec<String>,
    groups: Vec<Group>,
    libraries: Vec<String>,
    default_ini: String,
    io_ini: String,
    default_config: Option<String>,
    pin_config: Option<String>,
    python: Option<String>,
}

fn path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

// Portable kits ship the outputs of the SDK's two configuration generators
// for the stock INIs. A different INI or generator falls back to the SDK.
fn prepared_config(top: &str, generator: &str, ini: &[u8], extension: &str) -> Option<String> {
    use sha2::{Digest, Sha256};
    let prep = format!("{top}/tools/precfg");
    let mut hasher = Sha256::new();
    hasher.update(fs::read(format!("{prep}/{generator}.py")).ok()?);
    hasher.update([0]);
    hasher.update(ini);
    let file = format!("{prep}/generated/{:x}.{extension}", hasher.finalize());
    Path::new(&file).is_file().then_some(file)
}

fn entries(dir: &str) -> Result<Vec<String>> {
    let mut files = fs::read_dir(dir)
        .map_err(|e| format!("{dir}: {e}"))?
        .map(|item| item.map(|f| path(&f.path())).map_err(fail))
        .collect::<Result<Vec<_>>>()?;
    files.sort();
    Ok(files)
}

fn sources(dir: &str) -> Result<Vec<String>> {
    Ok(entries(dir)?
        .into_iter()
        .filter(|s| s.ends_with(".c"))
        .collect())
}

fn partition(table: &str, name: &str, kind: &str, virtual_address: bool) -> Result<(u32, u32)> {
    let mut rows = table
        .lines()
        .map(|line| line.split('│').map(str::trim).collect::<Vec<_>>())
        .filter(|r| r.get(1) == Some(&name));
    let fail = || format!("Invalid {name} partition in partition_info.txt");
    let row = rows.next().ok_or_else(fail)?;
    if rows.next().is_some() || row.get(2) != Some(&kind) {
        return Err(fail());
    }
    let number = |i: usize| {
        let v = row.get(i).ok_or_else(fail)?;
        let hex = v
            .strip_prefix("0x")
            .or_else(|| v.strip_prefix("0X"))
            .ok_or_else(fail)?;
        u32::from_str_radix(hex, 16).map_err(|_| fail())
    };
    let idx = if virtual_address { 5 } else { 3 };
    let (start, size) = (number(idx)?, number(idx + 1)?);
    if size == 0 || start.checked_add(size).is_none() {
        return Err(fail());
    }
    Ok((start, size))
}

type Options<'a> = BTreeMap<&'a str, &'a str>;
fn flag(opts: &mut Options, name: &str, default: bool) -> Result<bool> {
    match opts.remove(name) {
        None => Ok(default),
        Some("y") => Ok(true),
        Some("n") => Ok(false),
        _ => Err(format!("{name} must be y or n")),
    }
}

impl Plan {
    pub fn resolve(
        m: &Manifest,
        sdk: &Sdk,
        root: &Path,
        tools: &Path,
        options: &[&str],
        use_startup_fix: bool,
        zig_cc: bool,
    ) -> Result<Self> {
        let mut opts = options
            .iter()
            .filter_map(|s| s.split_once('='))
            .collect::<Options>();
        let app = path(root);
        let top = path(&sdk.root);
        let mut p = Self {
            sdk: top.clone(),
            project: app.clone(),
            tools: path(tools),
            zig_cc,
            adapter: env::current_exe().map_err(fail)?,
            base: m.cat1.base_pkg.clone(),
            product: String::new(),
            name: format!("{}_{}", m.project.name, m.cat1.modem),
            version: opts
                .remove("APP_VERSION")
                .unwrap_or(&m.project.version)
                .to_owned(),
            defs: Vec::new(),
            cflags: Vec::new(),
            groups: Vec::new(),
            libraries: Vec::new(),
            default_ini: format!("{top}/config/default.ini"),
            io_ini: format!("{top}/config/iodriver.ini"),
            default_config: None,
            pin_config: None,
            python: if cfg!(windows) && sdk.root.join("tools/precfg/defaultCfg.exe").is_file() {
                None
            } else {
                Some("python3".into())
            },
        };
        if p.name.len() > 64 {
            return Err("Project and modem name exceed the 64-byte image field".into());
        }
        let base = format!("{top}/components/basePkg/{}", p.base);
        p.layout(&base)?;
        p.defs.push(format!("-DAPP_VERSION=\"appV{}\"", p.version));
        p.defs.push(format!("-DSDK_VERSION=\"V{}\"", sdk.version));
        let use_lvgl = m.cat1.lvgl.is_some();
        let badge = m.cat1.board() == "badge1698";
        let board = format!("{app}/gccout/.nuwa/badge1698");
        if badge && !use_lvgl {
            p.io_ini = format!("{board}/iodriver.ini");
            p.cflags.push(format!("-I{board}"));
            p.group(
                "",
                vec![format!("{board}/board.c"), format!("{board}/paint.c")],
                vec![],
            );
            let sensor = format!("{top}/examples/L_CT4IT02_1698W/driver/src/sc7a20h");
            let sensor_src = vec![
                format!("{sensor}/PAL/sc7a20h.c"),
                format!("{sensor}/HAL/sc7a20h_hal_cfg.c"),
            ];
            if sensor_src.iter().all(|s| Path::new(s).is_file()) {
                let dirs = vec![format!("-I{sensor}/PAL"), format!("-I{sensor}/HAL")];
                p.group("", vec![format!("{board}/tilt.c")], dirs.clone());
                let mut flags = dirs;
                flags.extend(
                    ["-include", "string.h", "-include", "cmsis_os2.h"].map(str::to_string),
                );
                p.group("", sensor_src, flags);
            }
        }
        for (file, dest) in [
            ("default.ini", &mut p.default_ini),
            ("iodriver.ini", &mut p.io_ini),
        ] {
            if root.join(file).is_file() {
                *dest = format!("{app}/{file}");
            }
        }
        if zig_cc {
            let ini = fs::read(&p.default_ini).map_err(fail)?;
            p.default_config = prepared_config(&top, "defaultCfg", &ini, "h");
            let pins = if p.io_ini == format!("{board}/iodriver.ini") {
                include_bytes!("../../assets/badge1698/iodriver.ini").to_vec()
            } else {
                fs::read(&p.io_ini).map_err(fail)?
            };
            p.pin_config = prepared_config(&top, "ioResource", &pins, "c");
        }
        if let Some(python) = &p.python {
            if (p.default_config.is_none() || p.pin_config.is_none())
                && !Command::new(python)
                    .arg("--version")
                    .output()
                    .is_ok_and(|v| v.status.success())
            {
                return Err(
                    "Install Python 3 to run this SDK's custom configuration scripts.".into(),
                );
            }
        }
        let kernel = format!("{top}/components/kernel");
        p.group(
            "",
            vec![
                format!("{kernel}/core/main.c"),
                format!("{kernel}/core/syscalls.c"),
            ],
            vec![],
        );
        let ram = if use_startup_fix {
            format!("{app}/gccout/.nuwa/components/kernel/core/appram.c")
        } else {
            format!("{kernel}/core/appram.c")
        };
        p.group("lib_Kernel.a", vec![ram], vec![]);
        let mp3 = p.application(m, &mut opts)?;
        p.kernel(&kernel)?;
        let cfg = format!("{app}/gccout/components/precfg/src");
        let src = format!("{top}/components/precfg/src");
        p.cflags
            .extend([format!("-I{top}/components/precfg/inc"), format!("-I{cfg}")]);
        p.group(
            "lib_precfg.a",
            vec![
                format!("{src}/driveio.c"),
                format!("{cfg}/pin.c"),
                format!("{src}/defconfig.c"),
            ],
            vec![],
        );
        p.drivers(&mut opts, badge)?;
        p.third_party(&mut opts, use_lvgl, mp3)?;
        if !opts.is_empty() {
            return Err(format!(
                "Unsupported Zig build option(s): {}. Use --make for additional SDK features.",
                opts.keys().copied().collect::<Vec<_>>().join(", ")
            ));
        }
        p.libraries = entries(&format!("{base}/lib"))?
            .into_iter()
            .filter(|s| s.ends_with(".a") && !(use_lvgl && s.ends_with("/liblvgl.a")))
            .collect();
        Ok(p)
    }

    fn group(&mut self, name: &str, sources: Vec<String>, flags: Vec<String>) {
        self.groups.push(Group {
            archive: name.to_owned(),
            sources,
            flags,
        });
    }

    fn layout(&mut self, base: &str) -> Result<()> {
        let text = fs::read_to_string(format!("{base}/mem_map.txt")).map_err(fail)?;
        let map = MemoryMap::parse(&text);
        let product = text
            .lines()
            .find_map(|s| s.strip_prefix("#define PKG_PRODUCT "))
            .ok_or("Missing PKG_PRODUCT")?
            .trim();
        map.check_product(product)?;
        let chip = product.split('_').next().unwrap_or_default();
        match chip {
            "EC716E" => self.defs.push("-DCHIP_EC716".into()),
            "EC718PM" | "EC718HM" | "EC718UM" => self
                .defs
                .extend(["-DCHIP_EC718", "-DTYPE_EC718M"].map(str::to_owned)),
            _ => return Err(format!("Unsupported product {product}")),
        }
        self.product = product.to_owned();
        self.defs.push(format!("-DTYPE_{chip}"));
        for key in [
            "LIERDA_MAP_FLASH_AP_SIZE",
            "BL_PKGIMG_LNA",
            "BOOTLOADER_PKGIMG_LIMIT_SIZE",
            "AP_PKGIMG_LNA",
            "AP_PKGIMG_LIMIT_SIZE",
            "CP_PKGIMG_LNA",
            "CP_PKGIMG_LIMIT_SIZE",
        ] {
            self.defs.push(format!("-D{key}=(0x{:X})", map.value(key)?));
        }
        let table = fs::read_to_string(format!("{base}/partition_info.txt")).map_err(fail)?;
        let (flash, len) = partition(&table, "appsdk", "flash", true)?;
        let (ram, ram_size) = partition(&table, "appsdkRam", "ram", true)?;
        let (fs, size) = partition(&table, "fs", "raw", false)?;
        for (name, value) in [
            ("BURN_ADDR", flash),
            ("BURN_SIZE", len),
            ("RAM_ORIGIN_ADDR", ram),
            ("RAM_LENGTH_ADDR", ram_size),
            ("DEFAULT_FS_ADDR", fs),
            ("DEFAULT_FS_SIZE", size),
            ("DEFAULT_FS_END_ADDR", fs + size),
        ] {
            self.defs.push(format!("-DCONFIG_APP_{name}=0x{value:X}"));
        }
        Ok(())
    }

    fn kernel(&mut self, kernel: &str) -> Result<()> {
        self.cflags.push("-DconfigUSE_NEWLIB_REENTRANT=1".into());
        for sub in [
            "include",
            "ecapi",
            "ecapi/PLAT/prebuild/PLAT/inc",
            "ecapi/PLAT/driver/chip/ec7xx/ap/inc",
            "ecapi/PLAT/driver/chip/ec7xx/ap/inc_cmsis",
            "ecapi/PLAT/device/target/board/common/ARMCM3/inc",
            "ecapi/PLAT/device/target/board/ec7xx_0h00/ap/inc",
            "lierda_api/inc",
        ] {
            self.cflags.push(format!("-I{kernel}/{sub}"));
        }
        for dir in entries(&format!("{kernel}/lierda_api"))? {
            if dir.starts_with(&format!("{kernel}/lierda_api/liot_")) && Path::new(&dir).is_dir() {
                self.cflags.push(format!("-I{dir}"));
            }
        }
        Ok(())
    }

    fn application(&mut self, m: &Manifest, opts: &mut Options) -> Result<bool> {
        let root = self.project.clone();
        let mut dirs = vec!["src"];
        let mut inc = vec!["inc"];
        let mut flags = vec![];
        let mut mp3 = false;
        if let Some(ui) = &m.cat1.lvgl {
            dirs = vec![
                "app/src",
                "driver/src/lvgl",
                "driver/src/lvgl/generated",
                "driver/src/lvgl/generated/images_opt",
                "driver/src/lvgl/generated/guider_fonts",
                "driver/src/lvgl/baji_photo",
                "driver/src/sc7a20h/PAL",
                "driver/src/sc7a20h/HAL",
            ];
            inc = vec![
                "driver/inc",
                "driver/src/lvgl",
                "driver/src/lvgl/generated",
                "driver/src/lvgl/generated/images_opt",
                "app/inc",
                "driver/src/sc7a20h/PAL",
                "driver/src/sc7a20h/HAL",
            ];
            let mut add = |s: &'static str| {
                dirs.push(s);
                inc.push(s);
            };
            mp3 = self.ui(ui, opts, &m.project.name, &mut add)?;
            let local = format!("{root}/local.h");
            if Path::new(&local).is_file() {
                flags.extend(["-include".into(), local]);
            }
        }
        if let Some(extra) = &m.build {
            dirs.extend(extra.extra_src_dirs.iter().map(String::as_str));
            inc.extend(extra.extra_inc_dirs.iter().map(String::as_str));
        }
        self.cflags
            .extend(inc.iter().map(|s| format!("-I{root}/{s}")));
        let mut files = Vec::new();
        for dir in dirs {
            files.extend(sources(&format!("{root}/{dir}"))?);
        }
        if let Some(extra) = &m.build {
            for source in &extra.extra_sources {
                let file = format!("{root}/{source}");
                if !Path::new(&file).is_file() {
                    return Err(format!("Missing application source {file}"));
                }
                files.push(file);
            }
        }
        let mut seen = std::collections::HashSet::new();
        files.retain(|f| seen.insert(f.clone()));
        if files.is_empty() {
            return Err("No application sources found".into());
        }
        self.group(&format!("lib_custom_{}.a", m.project.name), files, flags);
        Ok(mp3)
    }

    fn ui(
        &mut self,
        ui: &Lvgl,
        opts: &mut Options,
        name: &str,
        add: &mut impl FnMut(&'static str),
    ) -> Result<bool> {
        if !flag(opts, "APP_OPEN_LAYOUT", ui.open_layout)? {
            self.defs
                .push("-DCONFIG_CODE_REGION_ADJUST=0x1F4000".into());
        }
        let mut features = [
            ui.baji,
            ui.watchface,
            ui.attitude,
            ui.salary,
            ui.map,
            ui.mp3,
        ];
        for (feature, on) in ["BAJI", "WATCHFACE", "ATTITUDE", "SALARY", "MAP", "MP3"]
            .into_iter()
            .zip(&mut features)
        {
            let key = format!("APP_{feature}_EN");
            *on = flag(opts, &key, *on)?;
            self.defs.push(format!("-D{key}={}", u8::from(*on)));
        }
        if !features.contains(&true) {
            return Err("Select at least one LVGL application".into());
        }
        let [_, watch, _, salary, map, mp3] = features;
        let earth = flag(opts, "APP_WATCHFACE_EARTH_2015_EN", ui.watchface_earth_2015)? && watch;
        let rev = Command::new("git")
            .args(["rev-parse", "--short", "HEAD"])
            .current_dir(&self.project)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_owned())
            .filter(|s| s.bytes().all(|x| x.is_ascii_hexdigit()))
            .unwrap_or_else(|| "unknown".into());
        self.defs.extend(
            [
                "-DLV_LVGL_H_INCLUDE_SIMPLE",
                "-DBUILD_LVGL_IMAGE_OPT_ENABLE=1",
                "-DBAJI_PHOTO_ENABLE_JPEG_SUPPORT=1",
                "-DBAJI_PHOTO_JPEG_MAX_COMPRESSED_SIZE=1048576",
                "-DAPP_BUILD_MODE=\"app\"",
            ]
            .map(str::to_owned),
        );
        self.defs.extend([
            format!("-DAPP_BUILD_GIT_SHORT=\"{rev}\""),
            format!("-DAPP_BUILD_PROJECT=\"{name}\""),
            format!("-DAPP_WATCHFACE_EARTH_2015_EN={}", u8::from(earth)),
        ]);
        if earth {
            add("driver/src/lvgl/watch_earth_2015");
        }
        if map {
            add("features/gnss");
            add("features/location");
            self.defs
                .extend(["-DHWDEMO_GNSS_EN", "-DHWDEMO_LOCATION_EN"].map(str::to_owned));
        }
        if salary {
            add("features/salary_calculator");
            self.defs.push("-DHWDEMO_SALARY_CALCULATOR_EN".into());
        }
        if salary || mp3 {
            add("features/mp3");
            self.defs.push("-DHWDEMO_MP3_EN".into());
        }
        if mp3
            && !Path::new(&self.project)
                .join("features/mp3/track.mp3")
                .is_file()
        {
            return Err("Provide features/mp3/track.mp3 to enable the music player".into());
        }
        Ok(salary || mp3)
    }

    fn drivers(&mut self, opts: &mut Options, badge: bool) -> Result<()> {
        let base = format!("{}/components/driver", self.sdk);
        for driver in [
            "lcd", "camera", "tp", "ws2812b", "battery", "gx8006", "ch390",
        ] {
            let key = format!("BUILD_DRIVER_{}_EN", driver.to_ascii_uppercase());
            if !flag(opts, &key, badge && matches!(driver, "lcd" | "tp"))? {
                continue;
            }
            let dir = format!("{base}/{driver}");
            let mut files = vec![];
            if driver == "tp" {
                for sub in ["axs5106/axs5106", "axs5106/cst816d", "bl6178", "ft6336"] {
                    self.cflags.push(format!("-I{dir}/{sub}"));
                }
                for f in [
                    "axs5106/axs5106/liot_tpDev_AXS5106",
                    "axs5106/cst816d/liot_tpDev_CST816D",
                    "bl6178/liot_tpDev_BL6178",
                    "bl6178/Tp_ts",
                    "bl6178/fw_update",
                    "ft6336/liot_tpDev_FT6336",
                ] {
                    files.push(format!("{dir}/{f}.c"));
                }
            } else {
                self.cflags.push(format!("-I{dir}/inc"));
                files = sources(&format!("{dir}/src"))?;
                if driver == "lcd" {
                    // The SDK appends the GC9B72 after the older controllers.
                    files.sort_by_key(|f| f.ends_with("_GC9B72.c"));
                }
            }
            self.group(&format!("lib_{driver}drv.a"), files, vec![]);
        }
        Ok(())
    }

    fn third_party(&mut self, opts: &mut Options, lvgl: bool, mp3: bool) -> Result<()> {
        let base = format!("{}/components/thirdparty", self.sdk);
        for (feature, dirs) in [
            ("CJSON", &["CJSON"][..]),
            (
                "FREERTOS",
                &[
                    "freertos/inc",
                    "freertos/CMSIS/common/inc",
                    "freertos/CMSIS/ap/inc",
                    "freertos/portable/mem/tlsf",
                    "freertos/portable/gcc",
                ],
            ),
            ("LWIP", &["lwip/src/include", "lwip/src/include/posix"]),
            (
                "MBEDTLS",
                &[
                    "mbedtls/include",
                    "mbedtls/include/mbedtls",
                    "mbedtls/include/psa",
                    "mbedtls/configs",
                ],
            ),
        ] {
            if !flag(opts, &format!("BUILD_THPART_{feature}_ENABLE"), true)? {
                continue;
            }
            self.cflags
                .extend(dirs.iter().map(|x| format!("-I{base}/{x}")));
            match feature {
                "LWIP" => self.cflags.extend(
                    [
                        "-DLWIP_CONFIG_FILE=\"lwip_config_cat.h\"",
                        "-DDEBUG_LOG_HEADER_FILE=\"debug_trace.h\"",
                    ]
                    .map(str::to_owned),
                ),
                "MBEDTLS" => self.cflags.extend(
                    [
                        "-DMBEDTLS_CONFIG_FILE=\"config_ec_ssl_comm.h\"",
                        "-DFEATURE_APP_TLS_ENABLE",
                    ]
                    .map(str::to_owned),
                ),
                _ => (),
            }
        }
        if flag(opts, "BUILD_THPART_LVGL_ENABLE", lvgl)? {
            let dir = format!("{base}/lvgl/lvgl-8.3.10");
            self.cflags.extend([
                format!("-I{dir}"),
                "-DFEATURE_LVGL_ENABLED".into(),
                "-DLV_LVGL_H_INCLUDE_SIMPLE".into(),
            ]);
            let mut files = tree_sources(format!("{dir}/src"), 3)?;
            if flag(opts, "BUILD_THPART_LVGL_DEMOS_ENABLE", false)? {
                self.cflags.push(format!("-I{dir}/demos"));
                files.extend(tree_sources(format!("{dir}/demos"), 2)?);
            }
            self.group("liblvgl.a", files, vec![]);
        }
        if flag(opts, "BUILD_THPART_MP3_ENABLE", mp3)? {
            let dir = format!("{base}/mp3/libmad-0.15.1b");
            self.cflags.extend([
                format!("-I{dir}/msvc++"),
                format!("-I{dir}"),
                "-DFEATURE_MP3_ENABLED".into(),
            ]);
            let mut files = sources(&dir)?;
            files.extend(sources(&format!("{base}/mp3"))?);
            self.group("libmp3.a", files, vec![]);
        }
        Ok(())
    }
}

fn tree_sources(dir: String, depth: usize) -> Result<Vec<String>> {
    let mut dirs = vec![dir];
    let mut files = vec![];
    for _ in 0..=depth {
        let mut next = vec![];
        for dir in dirs {
            for item in entries(&dir)? {
                if Path::new(&item).is_dir() {
                    next.push(item);
                } else if item.ends_with(".c") {
                    files.push(item);
                }
            }
        }
        dirs = next;
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "│ appsdk │ flash │ 0x271000 │ 0x2B4000 │ 0xA71000 │ 0x2B4000 │\r\n\
                         │ fs │ raw │ 0x525000 │ 0x2B2000 │ 0xD25000 │ 0x2B2000 │";

    #[test]
    fn flash_uses_mapped_address_and_fs_uses_raw_offset() {
        assert_eq!(
            partition(TABLE, "appsdk", "flash", true).unwrap(),
            (0xA71000, 0x2B4000)
        );
        assert_eq!(
            partition(TABLE, "fs", "raw", false).unwrap(),
            (0x525000, 0x2B2000)
        );
    }

    #[test]
    fn invalid_partition_data_is_rejected_before_building() {
        for table in [
            String::new(),
            format!("{TABLE}\n{TABLE}"),
            TABLE.replace("flash", "raw"),
            TABLE.replace("0xA71000", "0xfffffff0"),
            TABLE.replace("0x2B4000", "0x0"),
            TABLE.replace("0xA71000", "invalid"),
        ] {
            assert!(partition(&table, "appsdk", "flash", true).is_err());
        }
    }

    #[test]
    fn feature_switches_override_defaults_and_reject_typos() {
        let mut opts = Options::from([
            ("APP_MAP_EN", "y"),
            ("APP_MP3_EN", "n"),
            ("APP_BAJI_EN", "on"),
        ]);
        assert!(flag(&mut opts, "APP_MAP_EN", false).unwrap());
        assert!(!flag(&mut opts, "APP_MP3_EN", true).unwrap());
        assert!(flag(&mut opts, "APP_BAJI_EN", true).is_err());
        assert!(flag(&mut opts, "APP_OPEN_LAYOUT", true).unwrap());
        assert!(opts.is_empty());
    }
}
