# USB flashing on macOS with the Nuwa 0.5.0 test kit

The kit supports the 1698W badge with NT26F8D0 / F8D_A or NT26F9D0 / F9D_A. It includes universal binaries for Apple silicon and Intel Macs running macOS 11 or later. Nuwa uses the macOS USB interface directly. Flashing an existing package requires no build tools, browser extensions, or serial drivers.

The original test kit was cross-compiled on Windows and had not been run on a Mac at release. It lacks an Apple Developer ID signature and notarization. If macOS blocks the binaries, build from source on your Mac. Leave system security protections enabled.

## Flash your first application

1. Extract the archive and open Terminal in the directory containing `nuwa`, `nuwa-cat1`, and `samples`. Keep the two executables together. Connect one powered badge using a USB data cable. Close any web pages, Studio sessions, and serial terminals that may be using the device.
2. Verify the files and identify the badge. All three commands leave the device in its current mode.

   ```sh
   shasum -a 256 -c SHA256SUMS
   ./nuwa --version
   ./nuwa cat1 flash --probe
   ```

3. Choose the commands that match the AT output from the last step. Run only the pair for your badge. You can substitute your own standard four-image application package. Keep a working copy of the original application package so you can restore it later. The sample replaces the installed application. After startup, it should display a ring and a pulsing dot. Touch and release the screen to change colors.

   **AT output starts with `F8D_A_`**

   ```sh
   ./nuwa cat1 flash --check samples/F8D_A.binpkg
   ./nuwa cat1 flash samples/F8D_A.binpkg
   ```

   **AT output starts with `F9D_A_`**

   ```sh
   ./nuwa cat1 flash --check samples/F9D_A.binpkg
   ./nuwa cat1 flash samples/F9D_A.binpkg
   ```

4. `--check` only reads the file. The flash command displays the file path, SHA-256 digest of the entire package, device model, application size, and erase range. Review them, then type `y` to proceed or press Enter to cancel. Keep the USB cable connected and the device powered during the update.
5. After `Verified APP0 and AT reconnect` appears, check the display, touch input, and startup after a power cycle. If Nuwa reports `APP0 verified, restart not confirmed`, the readback matched but Nuwa could not confirm the AT connection after restart. Check the badge and power supply, then retry `--probe`.

If extraction removed the execute permissions, run `chmod +x ./nuwa ./nuwa-cat1`. If Nuwa cannot find the AT port, check the data cable, power supply, and USB access permissions. If the badge is already in Boot mode, try a normal restart first. If an interrupted update prevents startup, use the official recovery tool and firmware for your hardware. This version of Nuwa does not support full device recovery.

## Scope and safeguards

- In a project, `nuwa cat1 flash` selects the single application package in `gccout/` and validates its name and target. The command uses the existing build. After editing source files, run `nuwa cat1 build` and check that it succeeds before flashing. For automation, `--yes` skips the confirmation prompt while retaining model, partition, and readback checks.
- Nuwa accepts standard four-image v111 packages only. It checks the base images against known digests and verifies each image's length, partition, offset, and SHA-256. Supported base packages are F9D_A from SDK 1.6.02 and F8D_A or F9D_A from SDK 1.7.0. Nuwa rejects custom layouts, base-only packages, VSIM packages, and extra images. For LVGL applications, both the device and package must use the standard layout. Use trusted sources for code and packages. Digest checks alone cannot identify the publisher.
- The USB transport follows Open's `webusb.mjs`, `f8d.mjs`, and `tools/badge-flash`. The AT device is `3505:0003` on interface 3, with bulk IN endpoint 5 and OUT endpoint 11. After the mode switch, Nuwa expects a single `17D1:0001 REV_0200` download device on the same physical USB port. Studio's `ec718m_agentboot_usb.bin` RAM agent has the same digest as Open's F8D_A agent. The F9D_A application partition and download header follow Studio. This local development workflow makes no calls to platform or authorization services.
- Each USB write carries at most 64 bytes. Before erasing, Nuwa checks the ROM revision and the installed AP's 32-byte model record. On F8D_A, it checks the alternate address only if the first read returns a valid record without an explicit model. The AP check compares the identification record only. It does not read back the entire base package. There is no model override.
- Nuwa erases all of APP0 from `0x00A71000` through `0x00D24FFF` inclusive. It leaves BL, AP, CP, and the file system untouched. After writing, Nuwa reads back every application byte in chunks. Only a full match triggers the final reset and AT query. Transfer errors never trigger automatic retries of erase, write, or reset commands.

## Test from source

Install Rust and the Xcode Command Line Tools, then run these commands from the repository root.

```sh
cargo build --release --locked --workspace --bins
./target/release/nuwa cat1 flash --probe
```

Run `cargo test --workspace --locked` for the standard tests. To replay the protocol without USB access, substitute the path to a local application package in the following command.

```sh
NUWA_TEST_BINPKG=/path/to/app.binpkg cargo test --locked -p nuwa-cat1 --bin nuwa-cat1 replay_local_package_without_hardware -- --ignored
```

On Windows, both samples in the original test kit passed offline checks with Nuwa and Open. F9D_A also passed Studio's local precheck. Protocol simulations cover fragmented replies, invalid ROM trailing bytes, AP identification, block erases and writes, readback, reset, and failure handling. Testing on a Mac still needs to cover port contention, USB re-enumeration, and startup on a physical badge.
