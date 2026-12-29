# Build 1698W applications on a Mac with Apple silicon

The Nuwa 0.5.1 development kit includes Nuwa for macOS ARM64, Zig 0.14.1, the build files from the 1698W SDK 1.7.0, ARM runtime libraries, and two C projects. Extract the entire archive to an ASCII path without spaces. You can build the examples without a connected device, an ARM GCC installation, or a `NUWA_ARM_GCC` setting.

## First build

Open Terminal in the extracted directory containing `nuwa`. The first command gives this shell a separate configuration so an existing SDK registration will not affect the build.

```sh
export NUWA_HOME="$PWD/.nuwa"
./nuwa cat1 doctor
cd MacTestF8D
../nuwa cat1 build
```

Choose `MacTestF8D` for NT26F8D0 or `MacTestF9D` for NT26F9D0. Either project works for a compilation test. Only flash the image built for your modem.

`doctor` should report SDK 1.7.0, Zig 0.14.1, and `zig cc + LLD`. If it asks for `NUWA_ARM_GCC`, check that you invoked `./nuwa` or `../nuwa` from the new kit. Run `./nuwa --version` at the kit root to check the version. To clear earlier Zig or runtime overrides in the current shell, run `unset NUWA_ZIG NUWA_ARM_RUNTIME` and retry.

The final `Package` line gives the path to the application package, for example `gccout/MacTestF8D_NT26F8D0_01.binpkg`. Files matching `*_base.binpkg` contain only the base images. Never use them to update the application.

## Edit the application

Edit `src/app.c` and run these commands from the project directory. The second command checks the package offline without opening a device.

```sh
../nuwa cat1 build --incremental
../nuwa cat1 flash --check
```

Run a full build with `../nuwa cat1 build` after changing the SDK, runtime libraries, or embedded binaries. For an existing Nuwa project, open the directory containing `nuwa.toml` and run `cat1 build` using the absolute path to the kit's `nuwa` executable.

## Included tools and test coverage

- `zig cc` compiles the application and SDK C sources, `zig ar` creates archives, LLD links the firmware, and `zig objcopy` extracts the image. Nuwa creates the v111 packages and reuses the precompiled SDK libraries. Keep the headers, `libgcc.a`, `libm.a`, and `libc_nano.a` in `arm-runtime` for compilation and linking.
- The SDK subset covers F8D_A and F9D_A on the 1698W. The examples use pregenerated configuration files and build without a separate Python installation. If you edit an INI file and no pregenerated configuration matches, install Python 3. Other modems require the corresponding full SDK.
- The Mac binaries were cross-compiled on Windows for macOS 11 or later. Windows tests built both examples and an F9D_A LVGL project with the standard layout using Zig, then checked the packages offline. Those tests did not cover execution on a Mac or a physical badge. The binaries lack Apple Developer ID signatures and notarization, so macOS may restrict execution.
