# Build Cat.1 firmware with Zig Build

Run `nuwa cat1 build` from a project directory containing `nuwa.toml`. Nuwa 0.5.1 defaults to `zig cc` on macOS and ARM GCC on Windows and Linux. Use `build --zig-cc` or `build --gcc` to select a compiler explicitly. `doctor` accepts both flags. Existing applications can continue to use C. For Macs with Apple silicon, start with [Building on macOS](mac-build.md).

## How the build works

1. Nuwa reads the project configuration, SDK version, and modem-to-base-package mapping. It extracts the application flash, RAM, and file system boundaries from `partition_info.txt`. The application and RAM use mapped addresses. The file system uses raw offsets.
2. Nuwa writes the build plan to `gccout/.nuwa/plan.json`, copies the embedded [build.zig](../crates/nuwa-cat1/assets/build.zig) into the same directory, and starts `zig build`. It reads `rules/Makefile.defs` and `rules/Makefile.modem` only for version and target selection data.
3. Nuwa matches the digests of the SDK generators and INI files against pregenerated configurations. If none match, the SDK tools generate `defaultini.h` and `pin.c`. In Zig compiler mode, `zig cc` generates Cortex-M3 code, `zig ar` builds archives, and LLD links the precompiled SDK libraries, startup code, and Thumb v7-M runtime. The build directory's copy of the linker script puts `.custFAZIData.*` in the initialized data section so LLD avoids a large gap at the RAM address. GCC mode uses ARM GCC and its archiver and linker.
4. `zig objcopy` or `arm-none-eabi-objcopy` produces the application `.bin`. Zig calls the current `nuwa-cat1 pack` twice. The first call combines BL, AP, and CP into the base package. The second combines the original three images with the application to create a four-image package. Nuwa checks partition capacity, overlaps, and image digests. See [The v111 package format](binpkg-v111.md).
5. The top level of `gccout/` contains the `.elf`, `.bin`, `.map`, and `.lds` files, `mem_map.txt`, `comdb.txt`, and two `.binpkg` files. The final `Package` line points to the versioned application package. Leave the generated files in `.nuwa/` untouched.

`nuwa cat1 build --incremental` reuses object files and static libraries from the Zig cache. Changes to compiler options or the source list trigger a rebuild. Run a full build after changing SDK contents, the toolchain, or assets embedded with the assembly directive `.incbin`. Nuwa applies the SDK 1.7.0 ZI word count correction only to the copy in the build directory.

## Tools and platforms

- `nuwa cat1 doctor` checks the SDK, toolchain, and Zig. Nuwa searches for Zig in this order — the absolute executable path in `NUWA_ZIG`, the `zig/` directory next to the adapter, then the system PATH. The build script uses the Zig 0.14.1 build API.
- In Zig compiler mode, Nuwa looks for headers and static libraries in `NUWA_ARM_RUNTIME`, then `arm-runtime` next to the adapter, then `tools/arm-runtime` in the SDK. The Mac ARM64 development kit includes this directory. This path runs without invoking GCC.
- On Windows, the build uses the SDK's `defaultCfg.exe` and `ioResource.exe` or the equivalent Python scripts. GCC mode can reuse an existing toolchain. Initial extraction requires the SDK's copy of 7-Zip.
- On Linux x86_64, Nuwa can extract the toolchain from the SDK's three archive parts using tar with bzip2 support. On other hosts, including macOS, set `NUWA_ARM_GCC` to the root of an ARM GCC 10.2.1 installation that runs on the host. It should contain `bin/arm-none-eabi-gcc`, the corresponding ARM tools for `gcc-ar`, `objcopy`, and `size`, and the `thumb/v7-m/nofp` runtime.
- Linux and macOS require Python 3 and the SDK's `tools/precfg/*.py` scripts when no pregenerated configuration matches. The original test run did not cover the full native toolchain on Linux or macOS.

To try GCC mode from source, run the following commands in the Nuwa repository. Adjust the paths for your machine. On Linux x86_64, omit `NUWA_ARM_GCC` if you use the SDK's split archive.

```sh
cargo build --release --workspace --locked --bins
export NUWA_ZIG=/opt/zig-0.14.1/zig
export NUWA_ARM_GCC=/opt/gcc-arm-none-eabi-10
export PATH="$PWD/target/release:$PATH"
nuwa cat1 sdk install --dir /opt/sdk/CAT1.bis_OpenCPU-main
nuwa cat1 doctor --gcc
nuwa cat1 init MyBadge
cd MyBadge
nuwa cat1 build --gcc
```

The default build supports round display badges, OpenKit, generic templates, and LVGL applications. For LVGL, `APP_OPEN_LAYOUT=y` selects the standard application partition. Use it only if the device has that layout. Nuwa reports an error for options that still require the legacy rules. To use those rules, run `nuwa cat1 build --make` with the SDK Make environment installed. Nuwa still handles packaging. Standard Zig builds run without Make or fcelf.

## Windows x64 test results

Tests of Nuwa 0.5.1 in Zig compiler mode used SDK 1.7.0 and the development kit's runtime on Windows x64. The F8D_A and F9D_A examples produced application images of 72,048 and 71,888 bytes respectively. Both passed Open's base image checks. F9D_A also passed Studio's offline precheck. The F9D_A LVGL application with the standard layout produced a 534,672-byte image and passed Nuwa's offline checks. The table summarizes earlier ARM GCC results.

| Project | SDK | Base package | Application bytes | Offline checks |
| --- | --- | --- | ---: | --- |
| Round display template | 1.6.02 | F9D_A | 71,124 | Open and Studio |
| LVGL application, standard layout | 1.6.02 | F9D_A | 510,584 | Open and Studio |
| OpenKit | 1.6.02 | F6D_A | 22,900 | Studio |
| Generic template | 1.6.02 | F6B_A | 22,900 | Compilation, linking, and packaging |
| Round display balance application | 1.7.0 | F8D_A | 79,560 | Open |

Open's `badge-flash inspect` checked the source and structure of the base images. With the Studio plugin disconnected, the tests called `studio_core::cat1::precheck` locally. For both F9D_A packages, the tools reported identical whole-package digests and the same application range of `0x00A71000` through `0x00D24FFF`. These checks ran offline without flashing or running the firmware on hardware.

The Zig build sorts precompiled SDK libraries by filename. The original Make build used wildcard enumeration, and library order affects link addresses. Relinking the round display template in the original order reproduced the application `.bin` byte for byte. The new LVGL image was 28 bytes smaller than the reference. Both ELF files had the same set of names, sizes, and types for symbols with nonzero size. Some differences remain unexplained, so the output may differ from earlier firmware.

## Reproduce the tests

Run `cargo test --workspace --locked` from the Nuwa repository root. The standard Rust tests run without a real SDK. The additional test below creates an isolated temporary project, runs a full build and two incremental builds, edits a header, and checks that the final application package changes. It requires a local SDK and Zig. Optionally set `NUWA_ARM_GCC` to reuse an extracted toolchain.

```powershell
$env:NUWA_TEST_SDK = nuwa cat1 sdk path
cargo test --locked -p nuwa-cat1 --test zig_build -- --ignored
```
