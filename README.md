# Nuwa 0.5.1

Nuwa is a Rust command-line tool for building, packaging, and flashing Cat.1 firmware. Applications are written in C.

## Try the round display examples

[MoonBun and DiceCup](https://github.com/crazyjay97/nuwa_cat1_examples) show how to build two games for a 1698W badge with NT26F8D0. Tilt to catch stars in MoonBun or shake the badge to roll dice with sound in DiceCup. Both projects include host tests and previews. You can build and check each package before connecting a device.

These games use board features added after v0.5.1. Follow the [one-time setup](https://github.com/crazyjay97/nuwa_cat1_examples#one-time-setup) to build both CLI binaries from this branch. Once the SDK is registered, run these commands inside either game directory.

```sh
nuwa cat1 build
nuwa cat1 flash --check
```

## Download Nuwa

Get the [latest GitHub Release](https://github.com/crazyjay97/nuwa/releases/latest) or browse [all versions](https://github.com/crazyjay97/nuwa/releases). Download the CLI archive for your platform and verify its SHA-256 against `SHA256SUMS` before extracting it.

| Platform | CLI archive | First command from the extracted directory |
| --- | --- | --- |
| macOS on Apple silicon | `nuwa-<version>-cli-macos-arm64.tar.gz` | `./nuwa cat1 help` |
| Windows x64 | `nuwa-<version>-cli-windows-x64.zip` | `.\nuwa.exe cat1 help` |
| Linux x64 | `nuwa-<version>-cli-linux-x64.tar.gz` | `./nuwa cat1 help` |

Keep `nuwa` and `nuwa-cat1` in the same directory. Each archive includes this README, the guides, and [SKILL.md](SKILL.md). Windows also includes `install.ps1`. The CLI can check and flash supported application packages on its own. Building firmware also requires a [local SDK](#register-a-local-sdk), Zig 0.14.1, and [ARM tools or runtime libraries](docs/zig-build.md). These dependencies are separate from the CLI downloads.

## Build with an AI assistant

Give your coding assistant the [root SKILL.md](SKILL.md) and the path to your project or extracted CLI. The skill covers Nuwa and Zig installation, SDK setup, target selection, project creation, builds, offline checks, flashing, and recovery.

> Read SKILL.md. Install any missing tools, create a 1698W project named MyBadge for NT26F8D0, build it, and verify the application package offline. Report its path and SHA-256. Leave USB untouched.

See [AI setup and example prompts](docs/ai-build.md) to install the skill as `$nuwa-build` or authorize an APP0 update.

## Build on a Mac with Apple silicon

The following instructions apply to the separate development kit. For the standalone CLI, follow the [installation steps in SKILL.md](SKILL.md).

Extract `nuwa-0.5.1-macos-arm64.zip` and open Terminal in the directory containing `nuwa`. The development kit includes Zig, the files needed from the 1698W SDK 1.7.0, ARM runtime libraries, and two examples. These commands use a separate configuration so your registered SDK stays unchanged.

```sh
export NUWA_HOME="$PWD/.nuwa"
./nuwa cat1 doctor
cd MacTestF8D
../nuwa cat1 build
```

For NT26F9D0, use `cd MacTestF9D` instead. On macOS, `zig cc` compiles C, LLD links the firmware, and Nuwa packages it. You can build without installing ARM GCC. The older 0.5.0 universal test archive omits the build tools. See [Building on macOS](docs/mac-build.md).

## Flash a round display badge over USB on macOS

Extract the macOS CLI archive or universal Mac test archive and open Terminal in the directory containing `nuwa` and `nuwa-cat1`. You can flash an existing package without an SDK, Zig, ARM GCC, or a browser. Connect one badge and close any web pages, serial tools, or Studio sessions using it.

```sh
./nuwa cat1 flash --probe
./nuwa cat1 flash --check ./my-app.binpkg
./nuwa cat1 flash ./my-app.binpkg
```

Replace `./my-app.binpkg` with your application package. The first command reads the model over AT. The second checks the file offline. The third asks for confirmation before restarting the device and replacing the application. Inside a Nuwa project, omit the filename to select the single application package in `gccout/`. Flashing supports the standard APP0 partition on F8D_A and F9D_A. See [USB flashing on macOS](docs/mac-usb.md).

If an interrupted update leaves the badge in Boot mode, use a build from this repository and run `./nuwa cat1 flash --recover ./my-app.binpkg`. Recovery erases APP0 again and writes the application from the beginning. If the badge has returned to AT mode, use the regular `flash` command. Check `./nuwa cat1 flash --help` for `--recover`. Older test archives lack this option.

## Build on Windows

The Windows CLI includes the Cat.1 adapter. Install Zig 0.14.1 separately unless you have a development kit that bundles it. When you run `nuwa cat1 build`, Zig Build schedules the build, ARM GCC 10.2.1 compiles and links the firmware, and Nuwa produces the base and application packages. The default workflow requires no Make, MSYS, or fcelf installation.

### Install Nuwa

Extract the entire release archive and open PowerShell in the extracted directory. The installer places the executables in `%USERPROFILE%\.nuwa\bin` and adds that directory to your user PATH. If present, the installer keeps the bundled Zig in `bin\zig`, outside PATH. Existing SDK registrations and cached toolchains remain available.

```powershell
.\install.ps1
nuwa --version
nuwa help
nuwa cat1 help
```

Reopen your terminal if it still has the old PATH. To use a separate installation directory, set the user variable `NUWA_HOME` to an absolute path before installing. To manage PATH yourself, run `.\install.ps1 -NoPath`.

### Register a local SDK

Download and extract the full `main` archive from [CAT1.bis_OpenCPU](https://github.com/lierda-iot/CAT1.bis_OpenCPU). Select the root containing `Makefile`, `rules`, `components`, and `tools`. Use ASCII paths without spaces for the SDK, cache, and projects.

```powershell
nuwa cat1 sdk install --dir D:\SDK\CAT1.bis_OpenCPU-main
nuwa cat1 sdk path
nuwa cat1 doctor
nuwa cat1 targets
```

`sdk install` validates the local SDK and records its path and version in `%USERPROFILE%\.nuwa\cat1\sdk.toml`. Register the SDK again if you move it or change versions. A failed validation leaves the previous registration intact.

Nuwa uses the SDK on disk and requires no global `CAT1_SDK` variable. Keep the entire registered SDK directory. The first build reuses an extracted SDK toolchain or extracts one into Nuwa's `cat1/cache` for use across projects. Use trusted SDKs and application sources.

## Create your first project

```powershell
nuwa cat1 init MyBadge
cd MyBadge
nuwa cat1 config
nuwa cat1 build
```

You can also run `nuwa cat1 init` in an empty directory or one containing only `.git`. It creates `nuwa.toml`, `src/app.c`, and `.gitignore` by default. Commit the application source and configuration. Generated build scripts, caches, and firmware stay in `gccout/`. Application packages include the version in the filename, for example `MyBadge_NT26F9D0_01.binpkg`. Base packages end in `_base.binpkg`.

```toml
[project]
name = "MyBadge"
version = "01"
platform = "cat1"

[cat1]
board = "badge1698"
modem = "NT26F9D0"
base_pkg = "F9D_A"
```

Run `nuwa cat1 config` to read and validate the project. Use a string such as `"01"` or `"0.1.0"` for the version. Omitting `board` selects `generic`. For round displays, keep `board = "badge1698"` to select board support, pin configuration, and base package checks. Full LVGL applications use `[cat1.lvgl]` to select features and partitions. Nuwa reads `nuwa.toml` and ignores the legacy `config` file. You can run commands from project subdirectories.

### Build and package firmware

Existing Nuwa projects can use the same commands. Nuwa generates `gccout/.nuwa/plan.json` from `nuwa.toml` and the SDK, then runs the embedded `build.zig`. Look for `Nuwa packed 3 images` when the base package is ready and `Nuwa packed 4 images` when the application package is ready.

```powershell
nuwa cat1 build
nuwa cat1 build --incremental
```

The preview flag `--native-pack` remains optional. If you need SDK features that still depend on Make, run `nuwa cat1 build --make`. This compatibility path also uses Nuwa's packer. The packer supports the v111 `-M` merge operation only. Secure boot signing is outside its scope.

If you already have images and a memory map, run `nuwa cat1 pack --help` for standalone packaging options. See [Zig Build and platform setup](docs/zig-build.md) and [The v111 package format and validation](docs/binpkg-v111.md).

### Use the badge peripherals from C

In `src/app.c`, call `badge_display_run(badge_frame)` from `user_main()` to start the display loop. Read the inputs you need in the frame callback. This example reads touch input and the real-time clock.

```c
static void badge_frame(BadgeInput *in)
{
    badge_read_touch(in);
    badge_read_rtc(in);
    /* Draw using in->down, in->clock_ok, in->hour, etc. */
}
```

For tilt controls, call `badge_read_tilt(in)` and read the raw accelerometer values `in->ax`, `in->ay`, and `in->az` when `in->tilt_ok` is true. The touch controller and accelerometer initialize on first use. The RTC interface reads the time without setting it. The linker removes unused functions.

After `badge_read_touch(in)`, use `in->touched` for a new press, `in->down` for a held contact and `in->released` for a lift. A quick tap can set both `touched` and `released` in the same frame. The contact started at `(in->x - in->dx, in->y - in->dy)`.

The loop targets 50 ms per frame by default. Set `in->frame_ms` in the callback to request a different interval. Set `in->skip_refresh = true` when the frame is unchanged to keep sampling inputs without transferring the framebuffer. Both settings reset before each callback.

To migrate a round display application from 0.2.0, remove `rtc` and `tilt` from the TOML file, change the callback parameter to a writable `BadgeInput *`, and read the required inputs in the callback. Add the following entry point to your application.

```c
void user_main(void)
{
    badge_display_run(badge_frame);
}
```

### Add source directories

By default, Nuwa collects C files directly under `src/`. Extend the search with the optional `[build]` section. Use forward slashes and paths relative to the project root. Add these entries only if your project contains the corresponding files.

```toml
[build]
extra_src_dirs = ["src/display"]
extra_inc_dirs = ["src/display"]
extra_sources = ["drivers/led.c"]
```

## Modems and base packages

```powershell
nuwa cat1 targets NT26F9D0
nuwa cat1 targets EC718PM
nuwa cat1 targets F6D_B
nuwa cat1 init Kit --board openkit
nuwa cat1 init Sensor --modem NT26K2B3
nuwa cat1 init Europe --modem NT26F6D0-EU
nuwa cat1 init Vsim --modem NT26F6D0 --base-pkg F6D_B
```

- `targets` combines the adapter's catalog with `rules/Makefile.modem` from the registered SDK. It checks the base images, libraries, and `PKG_PRODUCT` under `components/basePkg`. Filter by exact modem, chip, or base package name. `available` means the local files passed validation, `missing` means required files are absent, and `unmapped` means the modem mapping is unknown. Verify hardware compatibility separately.
- `--modem` selects the `generic` template by default. Nuwa converts hyphens in modem names to underscores for the SDK. If multiple base packages are available, specify `--base-pkg`. Nuwa records the selection at initialization and validates it before building. Edit `modem` and `base_pkg` in TOML to change the pairing. Make arguments cannot override this check.
- `badge1698` defaults to NT26F9D0 / F9D_A. For NT26F8D0, run `nuwa cat1 init MyBadge --board badge1698 --modem NT26F8D0` with an SDK that includes the complete F8D_A package. For an existing project, set both `modem = "NT26F8D0"` and `base_pkg = "F8D_A"`, then run a full build. **Never flash one model's firmware onto the other.** They have different application RAM layouts. The F8D_A round display driver still needs hardware validation.
- `openkit` uses NT26F6D0 / F6D_A. `generic` defaults to NT26FCNB60WNA / F6B_A. The F9D_B VSIM package for NT26F9D0 has a different application start address from F9D_A. Use it only in a generic project configured for that package.
- `nuwa cat1 build` runs a full build by default. `--incremental` reuses build results based on C source and header dependencies. Run a full build after changing the SDK, toolchain, or assets embedded through assembly. `nuwa cat1 clean` clears only the current application's `gccout/` directory.

## Automated builds and releases

[GitHub Actions](https://github.com/crazyjay97/nuwa/actions/workflows/release.yml) tests and packages the CLI on hosted macOS, Windows, and Linux runners. Pushes to `main`, pull requests targeting `main`, and manual runs produce downloadable artifacts for 14 days. Each runner extracts its archive and runs the launcher and Cat.1 adapter before uploading.

To publish a release, update the workspace version in `Cargo.toml` and the corresponding entries in `Cargo.lock`, commit the changes, and push a matching tag such as `v0.5.1`. Once all three builds succeed, the workflow publishes the three archives and `SHA256SUMS` using the repository's built-in token. A mismatched tag stops packaging.

## Develop Nuwa

The repository root is a virtual Cargo workspace with a shared version, build settings, `Cargo.lock`, and `target/` directory. You can build and test each crate separately. Distribute both executables in the same directory.

```text
nuwa/
├── Cargo.toml
├── Cargo.lock
├── crates/
│   ├── nuwa/            # Command dispatch and adapter discovery
│   │   ├── Cargo.toml
│   │   ├── src/
│   │   └── tests/
│   └── nuwa-cat1/       # Local SDKs, target selection, projects, and firmware builds
│       ├── Cargo.toml
│       ├── src/
│       ├── assets/      # build.zig, target catalog, templates, board code, compatibility rules
│       └── tests/
└── install.ps1
```

Run these commands from the workspace root. Building the Rust executables leaves Zig in place. Set `NUWA_ZIG` to the absolute path of the Zig 0.14.1 executable for development.

```powershell
cargo test --workspace --locked
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo build --workspace --release --locked --bins
.\install.ps1
```

Run `cargo test -p nuwa` or `cargo test -p nuwa-cat1` to test one crate. Use `-p` to select a package when running from the source tree. Build the whole workspace first so the launcher can find the adapter next to it.

```powershell
cargo build --workspace --locked
cargo run -p nuwa -- cat1 help
cargo run -p nuwa-cat1 -- targets NT26F9D0
```

The `nuwa-cat1` binary embeds the target catalog and templates. After editing either, rebuild the adapter with `cargo build --release --locked -p nuwa-cat1` and rerun `.\install.ps1` to update the installed binary.

## License

Nuwa, including its project templates and board support code, is released under the [MIT License](LICENSE). The separately installed SDK and toolchains have their own licenses.
