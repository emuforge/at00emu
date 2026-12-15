# Atari 2600, 7800 and 5200 games

at00emu is an Atari 2600, 7800, and 5200 emulator written in pure Rust under MPL-2.0. It opens
`.a26`, `.a52`, `.a78`, `.bin`, and `.rom` cartridge images, including inside `.zip` archives. No
BIOS dump is needed: at00emu includes our own 2 KB Atari 5200 BIOS replacement and 8x8 font, and
initializes the Atari 7800 directly into its post-BIOS MARIA state. See [Status](status.md) and
[How it was made](how-it-was-made.md).

## Where it comes from

at00emu is our own implementation, written from public hardware documentation, unit tests, and
boundary observations rather than ported from another Atari emulator. It builds on emuforge's
shared `forge-6502`, `forge-riot`, `forge-tia`, and `forge-pokey` crates.
[The credits](../ATTRIBUTION.md) name the hardware researchers and specifications this work rests
on, with our thanks.

## What we added

- **Atari 5200 BIOS replacement (no BIOS needed):** our own 2 KB BIOS and 8x8 font in
  `a5200/bios.rs`, verified at the call boundary with `forge-firmware`
  ([hw/bios5200.md](hw/bios5200.md)).
- **Three Atari consoles on shared chips:** bus-cycle-exact 6507/6502C SALLY (`forge-6502`), TIA
  (`forge-tia`), MOS 6532 RIOT (`forge-riot`), POKEY (`forge-pokey`), MARIA with all six display
  modes (`160A`..`320D`), and ANTIC/GTIA with all 14 ANTIC modes and cycle-104 `WSYNC` release.
  Bit-exact MARIA, ANTIC/GTIA, POKEY, and cartridge optimizations deliver a 1.34x geometric mean
  speedup on Atari 7800, 1.17x on Atari 5200, and 1.02x on Atari 2600 (1.17x overall across 15
  titles on Ryzen 9 5950X, 0 diffs across 2,400 frames per title; [Performance](performance.md)).
- **Automatic system and cartridge detection:** detects Atari 2600 (20 bank-switching schemes
  including SARA Superchip and Activision DPC), Atari 7800 (`.a78` headers and headerless `.bin`
  boards via MARIA footer and hardware signatures), and Atari 5200 (`4K` to `40K`, including
  1-chip/2-chip 16K quadrant detection).
- **Controls, options, and optional extras:** console switches, paddle/driving/Trak-Ball mouse and
  analog stick support, 7800 Expansion Module POKEY, L2-held virtual 5200/2600 keypad overlay,
  twin-stick mode, CRT phosphor persistence, alternate color palettes, overscan crop, and NTSC
  composite filtering ([Using at00emu](using.md)).
- **Cross-platform builds and cores:** standalone apps for Linux (x86-64/arm64, glibc/musl),
  universal macOS, Windows x86-64, Android arm64, and iOS arm64; dual-export libretro + `forge-c`
  core libraries; zero-import WebAssembly (`wasm32`); plus `at00emu-lab` and `at00emu-dev`
  ([Releasing](releasing.md)).
