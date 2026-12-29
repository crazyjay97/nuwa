# Contributing to Nuwa

Communicate in Chinese. Run Git and Cargo commands from the repository root. Before you start, run `git status --short --branch` and inspect relevant untracked files. Preserve existing changes. See the [README](README.md) for user instructions.

## Where to find the code

| Task | Entry points |
| --- | --- |
| Command dispatch and adapter discovery | [crates/nuwa/src/main.rs](crates/nuwa/src/main.rs) |
| Cat.1 commands and project initialization | [main.rs](crates/nuwa-cat1/src/main.rs), [project templates](crates/nuwa-cat1/assets/templates) |
| SDK registration and modem selection | [sdk.rs](crates/nuwa-cat1/src/sdk.rs), [targets.rs](crates/nuwa-cat1/src/targets.rs), [target catalog](crates/nuwa-cat1/assets/targets.toml) |
| Project configuration, toolchains, and builds | [manifest.rs](crates/nuwa-cat1/src/manifest.rs), [plan.rs](crates/nuwa-cat1/src/manifest/plan.rs), [toolchain.rs](crates/nuwa-cat1/src/toolchain.rs), [build.rs](crates/nuwa-cat1/src/build.rs), [build.zig](crates/nuwa-cat1/assets/build.zig) |
| 1698W round display drivers and pin assignments | [Board support](crates/nuwa-cat1/assets/badge1698) |
| Writing and reading v111 packages | [pack.rs](crates/nuwa-cat1/src/pack.rs), [package.rs](crates/nuwa-cat1/src/flash/package.rs), [format reference](docs/binpkg-v111.md) |
| USB detection, transport, and flashing | [flash.rs](crates/nuwa-cat1/src/flash.rs), [protocol and offline tests](crates/nuwa-cat1/src/flash), [USB flashing on macOS](docs/mac-usb.md) |

The launcher only loads adapters from its own directory. Keep `nuwa` and `nuwa-cat1` together when testing. Rebuild the adapter after changing embedded templates, board support, the target catalog, or the Zig script. Check that you are running the new binary.

## Build and test Nuwa

Run these commands from the repository root. The standard tests run without a local SDK or USB device.

```sh
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo build --workspace --locked --bins
cargo run --locked -p nuwa -- cat1 help
```

Run the relevant offline tests below for the components you change. Use absolute paths for environment variables and keep the user's default SDK registration intact.

- **Build and incremental dependencies.** Set `NUWA_TEST_SDK` to an SDK root that includes F9D_A and `NUWA_ZIG` to the Zig 0.14.1 executable. Set `NUWA_ARM_RUNTIME` to exercise the Zig compiler path explicitly. Run `cargo test --locked -p nuwa-cat1 --test zig_build -- --ignored`.
- **Package replay.** Set `NUWA_TEST_BINPKG` to a local v111 application package. Run `cargo test --locked -p nuwa-cat1 --bin nuwa-cat1 replay_local_package_without_hardware -- --ignored`.

## Cat.1 projects and SDKs

Run `nuwa cat1 config`, `nuwa cat1 doctor`, and `nuwa cat1 build` in the application directory containing `nuwa.toml`. To isolate integration tests, set `NUWA_HOME` to a separate absolute path. A registered SDK takes precedence over the `sdk/` directory next to the adapter. When a base package is missing, check the active SDK and target status first.

```sh
nuwa cat1 sdk path
nuwa cat1 targets NT26F8D0
nuwa cat1 targets NT26F9D0
```

- `badge1698` supports `NT26F8D0 / F8D_A` and `NT26F9D0 / F9D_A`. If the status is `missing`, inspect `components/basePkg/<base-package>/` in the selected SDK. Never substitute a base package for a different model to bypass validation.
- Zig Build coordinates compilation. The default compiler is `zig cc` on macOS and ARM GCC on Windows and Linux. Select a compiler with `--zig-cc` or `--gcc`. Nuwa packages the images. See [Cross-platform builds](docs/zig-build.md) and [Building on macOS](docs/mac-build.md).
- Leave the SDK intact. Write the build plan and copies of build scripts to the application's `gccout/.nuwa/` directory. Run a full build after changing the SDK, toolchain, or embedded assets. When changing the build plan, check both the fields Rust writes and the definitions Zig reads.

## Verification and commits

- `nuwa cat1 flash --check <app.binpkg>` only reads the file. `--probe` accesses the USB device. Flashing restarts the device and replaces the application. Obtain user authorization and verify the target and application partition first. Never flash `*_base.binpkg` as an application.
- When changing the package format or flashing protocol, check both the producer and the consumer. Report offline testing, cross-compilation, execution on the target OS, and hardware testing separately. State what remains unverified.
- Before committing, run `git diff --cached --stat` and `git diff --cached --check`. Keep the workspace `Cargo.lock`. Exclude SDKs, toolchains, runtime directories, build caches, release archives, personal paths, credentials, and private signing keys from commits.
