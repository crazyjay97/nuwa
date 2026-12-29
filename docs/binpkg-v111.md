# Package Cat.1 firmware with Nuwa

Since Nuwa 0.4.0, you can package firmware by running `nuwa cat1 build` in an existing project. Zig Build calls the current adapter's `pack` command. The log reports `Nuwa packed 3 images` followed by `Nuwa packed 4 images`. The `--make` path uses the same packer. The fcelf command below generates a reference file for comparison.

## Findings from the reference implementation

The reference was the 32-bit Windows executable `tools/fcelf/fcelf.exe` from the badge SDK 1.6.02, version 1.1.79.171. The binary in the archive and the local SDK copy shared the SHA-256 digest `8225bec4c1cf0450e03c5a2cda80001bb00a65f552d59d2676e92e701435de40`.

Static analysis of the packaging code in radare2 was cross-checked against the Linux symbol table from the same SDK and actual package output. The table describes each Windows function by role. Addresses apply only to this binary at its default image base.

| Address | Operation |
| --- | --- |
| `0x0041C4D0` | Collects input images and attributes. Allocates 364 bytes per image descriptor and 140 bytes per attribute. |
| `0x0041CD64` | Calls `0x0041FAF0` to write the package. |
| `0x0041FAF0` | Initializes the header with the version, magic, current time, image count, and digest algorithm. |
| `0x0041FE48` | Writes the 52-byte file header followed by the attribute table. |
| `0x004202FB` through `0x004203A6` | Records the current file position in the descriptor's offset field, writes the descriptor, then copies the raw image in chunks. |

Nuwa implements the SDK's `-M` merge operation independently in Rust. It computes a SHA-256 digest for each image and stores it as uppercase hexadecimal text. ELF processing, unpacking, signing, and flashing are outside the scope of the packer.

## File layout

Integers use little-endian byte order. Unused space contains zeros. With these options, the file starts with a header and three attributes. Each image descriptor immediately precedes its raw image bytes. There is no alignment padding between images. Offsets in the table are relative to the start of each structure.

| Structure | Byte offsets and fields |
| --- | --- |
| File header, 52 bytes | 0 version `111`, 8 magic `bpkg`, 12 Unix time in seconds, 16 image count, 20 algorithm `SHA256`, 28 attribute count (u16), 30 total attribute bytes (u16). |
| Attribute, 140 bytes | 0 type (u16), 4 name, 68 value. Type 1 `pkgmode` and type 4 `banoldtool` both contain 1. Type 2 `productname` contains the SDK product name. |
| Image descriptor, 364 bytes | 0 filename without extension, 64 absolute address, 68 partition capacity, 72 absolute offset of this descriptor in the package, 76 data length, 80 digest text, 336 image type. |
| Image data | The raw bytes start immediately after the descriptor. The next descriptor starts at the current descriptor offset plus 364 plus the data length. |

The three attributes occupy 420 bytes. The first image descriptor starts at byte 472 and the first image at byte 836. The base package contains BL, AP, and CP in that order. The application package appends PKGFLXAPP. The SDK can also append TTS or file system images. Format comparisons for these optional images used synthetic data only.

## Repackage existing images

This PowerShell example uses a compiled F9D_A round display project. For a different project, set `$name` to the application binary's filename without the extension. Use base images, an application, and a memory map from the same build.

```powershell
$sdk = nuwa cat1 sdk path
$base = Join-Path $sdk 'components/basePkg/F9D_A'
$name = 'PackRelease_NT26F9D0'
$merge = @(
  '-M'
  '-input', "$base/ap_bootloader.bin", '-addrname', 'BL_PKGIMG_LNA', '-flashsize', 'BOOTLOADER_PKGIMG_LIMIT_SIZE'
  '-input', "$base/ap_lierda_app.bin", '-addrname', 'AP_PKGIMG_LNA', '-flashsize', 'AP_PKGIMG_LIMIT_SIZE'
  '-input', "$base/cp-demo-flash.bin", '-addrname', 'CP_PKGIMG_LNA', '-flashsize', 'CP_PKGIMG_LIMIT_SIZE'
  '-input', "gccout/$name.bin", '-addrname', 'PKGFLXAPP_APP0_LNA', '-flashsize', 'PKGFLXAPP_APP0_SIZE'
  '-pkgmode', '1', '-banoldtool', '1', '-productname', 'EC718HM_PRD', '-def', 'gccout/mem_map.txt'
)
nuwa cat1 pack @merge -outfile ./nuwa.binpkg
& "$sdk/tools/fcelf/fcelf.exe" @merge -outfile ./reference.binpkg
```

The standalone `pack` command works without a registered SDK. To create a base package, remove the application input and use the base package's own `mem_map.txt`. Address expressions support decimal and hexadecimal numbers, macro references, parentheses, addition, and subtraction. The packer rejects unknown expressions, duplicate definitions, overlapping partitions, empty images, and images that exceed partition capacity. It replaces the destination only after packaging succeeds. A full project build still cleans `gccout/` as usual.

## Validation of the 0.3.0 packer preview

These historical results come from Make builds. See [Zig Build test results](zig-build.md) for the current build system.

On Windows x64, the reference tool and Nuwa processed identical inputs. The 15 base package cases covered all 14 directories in the badge SDK and F8D_A from a separate V0107 SDK. Five application packages covered the F9D_A round display template, an LVGL application, and a generic F6B_A project. Of the 20 pairs, 16 matched byte for byte and four differed only in the header timestamp. The automated comparison zeroed only bytes 12 through 15 in memory before comparing whole-file digests. It left the output files intact.

Nuwa produced `PackRelease_NT26F9D0_01.binpkg` in both full and incremental builds. The incremental build produced 2,481,500 bytes with SHA-256 digest `503013eaf83239fe5dc8885bd3ef35898a47602fa162cb656ed2f8743721703b`. Open's `badge-flash inspect` verified the three base images. With the Studio plugin disconnected, the tests called `studio_core::cat1::precheck` locally. It identified `EC718HM_PRD` and reported the same whole-package digest as Open.

| Image | Address | Bytes |
| --- | --- | ---: |
| BL | `0x00803000` | 131072 |
| AP | `0x00891000` | 1867776 |
| CP | `0x0082D000` | 409600 |
| PKGFLXAPP | `0x00A71000` | 71124 |

All ranges returned by the precheck include the final address. An application-only update covers `0x00A71000` through `0x00D24FFF`. A full update spans `0x00800000` through `0x00822FFF`, `0x0082D000` through `0x00FE3FFF`, and `0x00FFE000` through `0x00FFFFFF`. Those ranges also cover boot, system, communications, and data regions outside the application partition. These tests compared precheck results without connecting or writing to a device. They did not cover Linux, macOS, or execution on hardware.
