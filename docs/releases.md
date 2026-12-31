# Releases

Versioned release notes for at00emu. Per-game test results live in the
[compatibility database](https://emuforge.org/emulators/at00emu/compatibility/).

## 0.1.2

Shared `forge` runtime upgrade bringing the new standalone mini-frontend pause menu, cross-platform
savestate handling, Android performance hints, and `wasmemu` WebAssembly runtime integration.

- **Shared mini-frontend pause menu:** standalone builds on desktop and mobile now use `forge-app`'s
  in-game pause overlay with 16-language localization (matching OS locale automatically), DPI-aware
  landscape and portrait layouts, savestate slot cards with thumbnails, and mouse, keyboard,
  gamepad, and touch navigation.
- **Cross-platform savestates:** `forge-state` and `forge-app` now support section peek/skip and
  `EMUFORG` auto-unpack for seamless savestate sharing across standalone, `emuforge` frontend,
  `emuserver`, and `wasmemu`.
- **Android performance hints:** picks up `forge-app`'s Android ADPF `APerformanceHint` frame-pacing
  hints.
- **WebAssembly and `wasmemu`:** integrates `forge`'s shared `emuforge-worker.mjs` runtime, 180 ms
  audio ring-buffer latency cap, `soundRate` reporting on every audio packet, `wasmemu-ui.wasm`
  overlay support, and automatic publishing to `wasmemu.emuforge.org`'s `stable` channel.
- **Developer CLI and docs:** `at00emu-dev --help` now exits cleanly with status 0, `tools/check.sh`
  runs the `bins` verification step, and documentation covers the full emuforge ecosystem
  (`emuforge` frontend, `emuserver`, and `wasmemu`).

## 0.1.1

The same emulation as 0.1.0, with the newer shared app and core interface from `forge`.

- **Smaller downloads:** the Linux programs, libraries and AppImages have no debug information. CI keeps
  it apart, for reading crash reports.
- **Every button has a default key,** also one that a gamepad does not have.
- **For front ends:** core interface 0.3. A page is told the exact shape of the picture, so a game in a
  browser looks as it does in the app.
- **The app** looks at gamepads less often while there is none, which uses less of the processor.

## 0.1.0 - Alpha baseline

First alpha baseline release of at00emu, our pure-Rust Atari 2600, 7800, and 5200 emulator core
and multi-platform app suite under MPL-2.0.

### Supported consoles and formats

- **Consoles:** Atari 2600 (VCS), Atari 7800 (ProSystem), and Atari 5200 (SuperSystem).
- **File formats:** `.a26`, `.a52`, `.a78`, `.bin`, and `.rom`, directly or inside `.zip` archives.
- **No BIOS dump required:** includes our own 2 KB Atari 5200 BIOS replacement and 8x8 font
  (`a5200/bios.rs`), and initializes the Atari 7800 directly into post-BIOS MARIA mode.

### Published platforms and packages

- **Linux (`x86_64` and `aarch64`, both `glibc` 2.28+ and `musl`):** standalone `.AppImage` and
  `.tar.gz`, `at00emu-lab` tarball, and dual-export libretro + `forge-c` zip.
- **macOS (`universal` arm64 + x86-64):** `at00emu.app` zip and dual-export libretro + `forge-c`
  zip with RetroArch install script.
- **Windows (`x86_64`):** portable `at00emu.exe` zip (static MSVC CRT) and dual-export libretro +
  `forge-c` zip with RetroArch install script.
- **Android (`arm64`):** signed `.apk` and dual-export `at00emu_libretro_android.so` zip.
- **iOS (`arm64`):** unsigned/ad-hoc `.ipa` and `at00emu_core.framework` zip.
- **WebAssembly (`wasm32`):** zero-import `at00emu.wasm` bundle (`emuforge-wasm.mjs` and
  TypeScript definitions) with native ROM and `.zip` loading.

### Implemented hardware and firmware

- **Atari 2600:** bus-cycle-exact MOS 6507 (`forge-6502`), TIA (`forge-tia`, asymmetric playfield
  pipeline, `HMOVE` extra clocking, 15 collision latches with floating bus bits, 2-channel
  polynomial audio, NTSC/PAL/SECAM palettes), MOS 6532 RIOT (`forge-riot`), and 20 classic
  cartridge mappers including SARA Superchip RAM and Activision DPC.
- **Atari 7800:** 6502C SALLY with MARIA DMA cycle stealing and slow/fast bus timing, MARIA with
  all six display modes (`160A`, `160B`, `320A`, `320B`, `320C`, `320D`), 4-byte and 5-byte
  headers, indirect character mode, Kangaroo mode, Holey DMA, NTSC/PAL timing, TIA + POKEY 1:1
  audio mixing (with Expansion Module POKEY at `$0450` and optional stereo split), and `.a78` /
  headerless `.bin` board detection (`Flat`, `SuperGame`, `SuperGame+RAM`, `SuperGame+ROM4000`,
  `Absolute`, `Activision`).
- **Atari 5200:** 6502C SALLY, ANTIC (all 14 display modes, `HSCROL`/`VSCROL`, P/M DMA, DLIs with
  cycle-104 `WSYNC` release), GTIA (all priority modes, multicolor players, modes 9/10/11, 16
  collision latches), POKEY (`forge-pokey`, 4-channel audio, timers, `RANDOM`, keypad IRQ, 8
  analog pots gated on `CONSOL.2`), `4K` to `40K` cartridges (including 16K 1-chip/2-chip
  detection), and our built-in 2 KB BIOS replacement.

### Core and app features

- Ten savestate slots per game with deterministic `forge-state` serialization, fast forward, JPEG
  screenshots, native file picker, and dynamic per-system menu settings.
- Console switches (`TV Type`, `Left/Right Difficulty`, `Reset`, `Select`), paddle and driving
  controller support (mouse or directional input), Atari 5200 analog stick deadzone and Trak-Ball
  mouse mode, and optional 7800 stereo TIA/POKEY separation.
- Default-built app extras (zero overhead when `Off`): CRT phosphor persistence, alternate color
  palettes, overscan crop, fixed-point NTSC filter, `L2`-held 3x5 virtual keypad overlay, and
  twin-stick right-stick-to-P2 mapping.
- Dual-export `apps/at00emu-libretro` (`retro_*` + `forge-c` v0.2 `emuforge_*` ABI) with bundled
  controller SVG/layout assets.

### Known limitations

- Rewind is not yet available in `forge-app`.
- 2600 SaveKey/AtariVox I2C EEPROM persistence, 2600 matrix keypad scanning, Starpath
  Supercharger, Kid Vid, and ARM7TDMI cartridges (`DPC+`/`CDF`/`CDFJ`) are not implemented yet.
- Atari 7800 dynamic 2600-mode switching via `INPTCTRL` and Expansion Module RAM/YM2151 are not
  implemented yet.
- Atari 5200 BIOS attract-mode color cycling (`ATRACT` bit 7) is not applied in `SYSVBV`.

### Links

- [Using at00emu](using.md)
- [Status](status.md)
- [Features](features.md)
- [Architecture](architecture.md)
- [Savestates](savestates.md)
- [Releasing](releasing.md)
- [Attribution](../ATTRIBUTION.md)
- [Compatibility database](https://emuforge.org/emulators/at00emu/compatibility/)

## 0.0.1

Initial tagged release introducing the dual-export `forge-c` v0.2 + libretro ABI, Atari controller
layout assets, standard Atari 2600/7800/5200 menu options, default-built extras, and multi-platform
CI packaging (Linux x86-64 glibc, universal macOS, Windows x86-64, Android arm64, and WebAssembly).
Linux arm64, Alpine musl, and iOS arm64 packages were added immediately afterward for `0.1.0`.
