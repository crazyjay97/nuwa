---
name: nuwa-build
description: Install Nuwa, Zig 0.14.1, and Cat.1 SDK tools. Create C projects, build and verify .binpkg firmware, and flash or recover supported 1698W badges with Nuwa. Use for nuwa.toml, OpenKit, modem selection, or build and USB errors.
---

# Nuwa Cat.1 firmware

Follow the requested scope. A build ends with an offline check where supported. A request to flash an existing package can start at step 6 and needs only the CLI. Do not touch USB for a build-only request. Preserve existing projects, SDKs, and tool versions. Prefer session-local environment variables and ASCII paths without spaces.

## 1. Find or install Nuwa

Check the host OS and CPU, then try `nuwa --version` and `nuwa cat1 help`. Look for an extracted release or `target/release` in a Nuwa checkout if PATH lookup fails. Keep `nuwa` and `nuwa-cat1` together. Use their absolute paths or add the containing directory to the current PATH.

If installation is needed, download the matching CLI archive and `SHA256SUMS` from [Nuwa Releases](https://github.com/crazyjay97/nuwa/releases/latest). Match the exact filename and digest before extraction. Stop on mismatch. The GitHub source archives contain source code only.

| Host | Archive suffix | Installation |
| --- | --- | --- |
| macOS Apple silicon | `-cli-macos-arm64.tar.gz` | Check with `shasum -a 256`. Extract with `tar -xzf`. |
| Linux x64 | `-cli-linux-x64.tar.gz` | Check with `sha256sum`. Extract with `tar -xzf`. |
| Windows x64 | `-cli-windows-x64.zip` | Check with `Get-FileHash -Algorithm SHA256`. Use `Expand-Archive`. |

From the extracted directory use `export PATH="$PWD:$PATH"` on Unix or `$env:Path = "$PWD;$env:Path"` in PowerShell. On Windows, `.\install.ps1` optionally installs for the current user and updates PATH. Respect OS security prompts. To build the CLI from trusted source instead, run `cargo build --workspace --release --locked --bins` in the [Nuwa repository](https://github.com/crazyjay97/nuwa) and use `target/release`. Verify both CLI commands again.

## 2. Install Zig 0.14.1 for firmware builds

Nuwa searches `NUWA_ZIG`, then `zig/` beside the adapter, then PATH. Reuse a matching installation. If needed, install alongside other Zig versions. Keep the whole extracted distribution, including `lib/`. Use the official [Zig download index](https://ziglang.org/download/index.json) for the host archive and SHA-256. Run the following in a new tools directory.

**macOS Apple silicon or Linux x64** (Python 3.9+, curl, and tar with xz support)

```sh
NUWA_ZIG="$(python3 - <<'PY'
import hashlib, json, pathlib, platform, subprocess, urllib.request
host = {("Darwin","arm64"): "aarch64-macos", ("Linux","x86_64"): "x86_64-linux"}
key = host[platform.system(), platform.machine()]
with urllib.request.urlopen("https://ziglang.org/download/index.json") as r:
    entry = json.load(r)["0.14.1"][key]
archive = pathlib.Path(entry["tarball"].split("/")[-1])
subprocess.run(["curl", "-fLsS", entry["tarball"], "-o", str(archive)], check=True)
if hashlib.sha256(archive.read_bytes()).hexdigest() != entry["shasum"]:
    raise SystemExit("Zig checksum mismatch")
subprocess.run(["tar", "-xJf", str(archive)], check=True)
print((pathlib.Path(str(archive).removesuffix(".tar.xz")) / "zig").resolve())
PY
)" && export NUWA_ZIG && "$NUWA_ZIG" version
```

**Windows x64** (PowerShell)

```powershell
$index = Invoke-RestMethod https://ziglang.org/download/index.json
$zig = $index.'0.14.1'.'x86_64-windows'
Invoke-WebRequest $zig.tarball -OutFile zig.zip
if ((Get-FileHash zig.zip -Algorithm SHA256).Hash -ne $zig.shasum) { throw 'Zig checksum mismatch' }
Expand-Archive zig.zip -DestinationPath .\zig-0.14.1
$env:NUWA_ZIG = (Get-ChildItem .\zig-0.14.1 -Recurse -Filter zig.exe -File | Select-Object -First 1).FullName
& $env:NUWA_ZIG version
```

Require the output `0.14.1`. Stop if the download, verification, or extraction failed. Set `NUWA_ZIG` to the absolute executable path, including `zig.exe` on Windows.

## 3. Register the SDK and check the ARM tools

Check `nuwa cat1 sdk path`. Reuse a compatible SDK. If missing, obtain the full [CAT1.bis_OpenCPU](https://github.com/lierda-iot/CAT1.bis_OpenCPU) SDK from `main`, including its base images and libraries. For example, in a fresh tools directory run the commands below. In PowerShell use `(Resolve-Path .\CAT1.bis_OpenCPU).Path` as the SDK path. Set `NUWA_HOME` to an isolated absolute directory before registration if another project needs to retain its default SDK.

```sh
git clone --branch main --single-branch https://github.com/lierda-iot/CAT1.bis_OpenCPU.git
nuwa cat1 sdk install --dir "$PWD/CAT1.bis_OpenCPU"
nuwa cat1 sdk path
nuwa cat1 targets
```

Select the root containing `Makefile`, `rules`, `components`, and `tools`. Registration saves the location and version. Keep the SDK in place. For custom INI files on Unix, provide Python 3 and the SDK configuration scripts.

- **Windows and Linux x64** default to ARM GCC 10.2.1. Nuwa can extract the SDK toolchain on first build. Windows needs the SDK's 7-Zip executable and archive. Linux needs tar with bzip2 support and all three toolchain parts. To reuse an existing host-compatible installation, set `NUWA_ARM_GCC` to its absolute root containing `bin/arm-none-eabi-gcc` or `.exe`. Run `nuwa cat1 doctor --gcc`.
- **macOS** defaults to `zig cc`. Look for `arm-runtime` beside the adapter or under `<sdk>/tools`, or set `NUWA_ARM_RUNTIME` to an absolute runtime directory. If missing, use the target files from a trusted, extracted ARM GCC 10.2.1 distribution. On macOS you can extract the SDK's Linux archive parts into a fresh directory and use the headers and target libraries without executing Linux binaries.

```sh
sdk="$(nuwa cat1 sdk path)"
tools="$sdk/tools/toolchain"
mkdir -p gcc-files arm-runtime/lib
cat "$tools"/gcc-arm-none-eabi-linux.tar.bz2.part{aa,ab,ac} | tar -xjf - --strip-components=1 -C gcc-files
cp -R gcc-files/arm-none-eabi/include arm-runtime/
cp gcc-files/lib/gcc/arm-none-eabi/10.2.1/thumb/v7-m/nofp/libgcc.a arm-runtime/lib/
cp gcc-files/arm-none-eabi/lib/thumb/v7-m/nofp/{libc_nano.a,libm.a} arm-runtime/lib/
export NUWA_ARM_RUNTIME="$PWD/arm-runtime"
nuwa cat1 doctor --zig-cc
```

Run that example in Bash or Zsh only when the SDK contains all three parts. Confirm `include/stdio.h`, `include/newlib-nano/newlib.h`, and the three libraries exist. If a tool or package is missing, report the exact missing path and resolve it before building. Leave the SDK unchanged.

## 4. Select or create a project

For an existing application, work in the intended directory containing `nuwa.toml`. Read `[project]`, `[cat1]`, `[build]`, and `[cat1.lvgl]` if present. For a new project confirm the requested hardware or ask if ambiguous. Check `nuwa cat1 targets <modem>` and require the matching base package to be available. Choose one initialization command and change into the new directory.

| Hardware | Base | Command |
| --- | --- | --- |
| 1698W NT26F8D0 | F8D_A | `nuwa cat1 init MyBadge --board badge1698 --modem NT26F8D0` |
| 1698W NT26F9D0 | F9D_A | `nuwa cat1 init MyBadge --board badge1698 --modem NT26F9D0` |
| OpenKit NT26F6D0 | F6D_A | `nuwa cat1 init MyKit --board openkit` |
| Generic NT26K2B3 | Check catalog | `nuwa cat1 init Sensor --modem NT26K2B3` |

Specify `--base-pkg` for ambiguous modems. Check `components/basePkg/<base_pkg>/` if files are missing. Never swap models to bypass validation. Keep the project version a TOML string. Edit `src/app.c` and use `[build]` for extra source files and include directories. On a badge, start the display with `badge_display_run` and request touch, tilt, or RTC input in the frame callback as needed.

## 5. Build and verify offline

```sh
nuwa cat1 config
nuwa cat1 doctor
nuwa cat1 build
```

Match any `--gcc` or `--zig-cc` override on both `doctor` and `build`. A full build clears `gccout/`. Preserve irreplaceable artifacts first. Use `--incremental` for routine C and header edits. Rebuild fully after changing SDKs, toolchains, or embedded assets.

Require a successful exit and use the final `Package` path. Never select `*_base.binpkg` or an old output from a failed build. Standard F8D_A and F9D_A four-image packages support `nuwa cat1 flash --check "path/to/app.binpkg"` without USB. For other targets report that USB preflight is unsupported and compute SHA-256 separately. Report the modem, base package, artifact path, byte count, digest, and validation results.

## 6. Flash or recover a 1698W badge

Only access a device when requested. Writing requires user authorization to replace APP0 and reboot the target. Check the exact application package offline first. Keep a known working package if available. Connect one powered badge with a USB data cable and close other serial and flash tools.

```sh
nuwa cat1 flash --check "path/to/app.binpkg"
nuwa cat1 flash --probe
nuwa cat1 flash "path/to/app.binpkg"
```

Run one command at a time. Before writing, match the AT model prefix to the package and hardware. Stop on any mismatch. The standard APP0 range is `0x00A71000` through `0x00D24FFF` inclusive. Confirm only the authorized target. Use `--yes` only for an explicitly authorized unattended write. Never disconnect power during the update.

- Require `Verified APP0 and AT reconnect` for full success. Report `APP0 verified, restart not confirmed` separately and recheck power and `--probe`. USB readback does not verify display, touch, or sensor behavior.
- Stop on a transfer error. Record the offset and response. Do not retry destructive commands automatically. If an authorized recovery follows an interrupted write and the same board remains in Boot mode, confirm the exact package, check `nuwa cat1 flash --help` for `--recover` and use `nuwa cat1 flash --recover "path/to/app.binpkg"`. Recovery checks the installed AP, erases APP0, and writes from byte zero. Use normal flashing if AT has returned. Stop on unknown responses or failed model checks.
