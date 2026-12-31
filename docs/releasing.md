# Releasing

What the repository's CI workflows build, verify, and publish for each platform.

## Pre-releases and stable releases

A push to `main` runs checks and release builds (`ci.yml`), delegating to `emuforge/forge`'s shared
`emulator.yml` and `emulator-release.yml` workflows. When every job passes, it publishes a GitHub
pre-release named by the commit's short hash (prefix `at00emu-<commit>`). Pushing a version tag
(such as `0.1.0`) publishes a stable release with clean filenames (prefix `at00emu`) so
`/releases/latest/download/...` URLs stay constant.

Release notes on version tags are extracted from [Releases](releases.md) by `./harness release`
into the annotated tag message and GitHub release body, followed by the CI report.

Published files (with `<prefix>` = `at00emu-<commit>` on `main` or `at00emu` on a stable tag):

| File | What |
|---|---|
| `<prefix>-x86_64-linux-glibc.AppImage`, `.tar.gz` | standalone Linux x86-64 app (glibc 2.28+) |
| `<prefix>-x86_64-linux-lab.tar.gz` | compatibility lab (`at00emu-lab`) for Linux x86-64 (glibc 2.28+) |
| `<prefix>-x86_64-linux-libretro.zip` | dual-export libretro + `forge-c` core (`at00emu_libretro.so`, `.info`) for Linux x86-64 glibc |
| `<prefix>-aarch64-linux-glibc.AppImage`, `.tar.gz` | standalone Linux arm64 app (glibc 2.28+) |
| `<prefix>-aarch64-linux-lab.tar.gz` | compatibility lab for Linux arm64 (glibc 2.28+) |
| `<prefix>-aarch64-linux-libretro.zip` | dual-export libretro + `forge-c` core for Linux arm64 glibc |
| `<prefix>-x86_64-linux-musl.AppImage`, `.tar.gz` | standalone Linux x86-64 app (musl / Alpine) |
| `<prefix>-x86_64-linux-musl-lab.tar.gz` | compatibility lab for Linux x86-64 (musl) |
| `<prefix>-x86_64-linux-musl-libretro.zip` | dual-export libretro + `forge-c` core for Linux x86-64 musl |
| `<prefix>-aarch64-linux-musl.AppImage`, `.tar.gz` | standalone Linux arm64 app (musl / Alpine) |
| `<prefix>-aarch64-linux-musl-lab.tar.gz` | compatibility lab for Linux arm64 (musl) |
| `<prefix>-aarch64-linux-musl-libretro.zip` | dual-export libretro + `forge-c` core for Linux arm64 musl |
| `<prefix>-universal-macos.zip` | universal macOS app (`at00emu.app`, arm64 + x86-64) |
| `<prefix>-universal-macos-libretro.zip` | universal macOS dual-export core (`at00emu_libretro.dylib`, `.info`, `install-retroarch.command`) |
| `<prefix>-arm64-ios.ipa` | unsigned/ad-hoc iOS arm64 standalone app |
| `<prefix>-arm64-ios-core.zip` | iOS arm64 dual-export framework (`at00emu_core.framework`) |
| `<prefix>-x86_64-windows.zip` | portable Windows x86-64 app (`at00emu.exe` with static MSVC CRT) |
| `<prefix>-x86_64-windows-libretro.zip` | Windows x86-64 dual-export core (`at00emu_libretro.dll`, `.info`, `install-retroarch.bat`) |
| `<prefix>-arm64-android.apk` | Android arm64 app (signed on `main` and version tags) |
| `<prefix>-arm64-android-libretro.zip` | Android arm64 dual-export core (`at00emu_libretro_android.so`, `.info`) |
| `<prefix>-wasm32.zip` | WebAssembly core (`at00emu.wasm`, `at00emu.json`, `emuforge-wasm.mjs`, `emuforge-wasm.d.ts`, license/attribution) |
| `SHA256SUMS` | SHA-256 checksums of all release artifacts |
| `ci-report.json` | CI job summary (status and timings), uploaded after release creation |

Every published artifact carries a GitHub build provenance attestation verifiable with:

```sh
gh attestation verify <file> --repo emuforge/at00emu --signer-repo emuforge/forge
```

`at00emu --version` prints the version and commit the binary was built from.

## Local release builds

All release packages can be reproduced locally from a checkout using a sibling `../forge`
checkout:

- **Linux (glibc and musl, via Docker or Podman):**

```sh
../forge/release/build-linux.sh .
../forge/release/check-linux.sh at00emu target/release-linux/dist "$(git rev-parse --short=7 HEAD)-local"

LIBC=musl ../forge/release/build-linux.sh .
LIBC=musl ../forge/release/check-linux.sh at00emu target/release-linux-musl/dist "$(git rev-parse --short=7 HEAD)-local"
```

- **macOS (universal arm64 + x86-64, on a Mac):**

```sh
../forge/release/build-macos.sh .
```

- **iOS (arm64, on a Mac with Xcode):**

```sh
../forge/release/build-ios.sh .
```

- **Windows (x86-64, on Windows with MSVC):**

```sh
../forge/release/build-windows.sh .
```

- **WebAssembly (`wasm32-unknown-unknown`, with optional `wasm-opt` and Node.js):**

```sh
../forge/release/build-wasm.sh . "$(git rev-parse --short=7 HEAD)-local"
```

## Workflows

| Workflow | Runs on | Does |
|---|---|---|
| `ci.yml` | pull requests, pushes to `main`, version tags (`[0-9].*`, `v[0-9].*`) | calls `emuforge/forge`'s `emulator.yml` (format, clippy, tests, bins, docs check, cargo-deny) and `emulator-release.yml` (`linux_arm64: true`, `linux_musl: true`, `macos: true`, `ios: true`, `windows: true`, plus Linux x86-64 glibc, Android arm64, and WebAssembly) |
| `report.yml` | completion of `ci.yml` | calls `emuforge/forge`'s `build-report.yml`: attaches `ci-report.json` to the release, posts a Discord build summary, and dispatches refreshes of `hub`, `wasmemu`, and `emuforge.org` |
