# Status

What is implemented today and what is not. [Roadmap](../ROADMAP.md) describes upcoming work. Per-game
test results belong strictly in the
[compatibility database](https://emuforge.org/emulators/at00emu/compatibility/), never here.

## The console

### Atari 2600

| Subsystem | Crate | State |
|---|---|---|
| MOS 6507 CPU | `forge-6502` | Implemented: bus-cycle-exact NMOS 6502 with decimal mode on a 13-bit address bus (`A0..A12`) |
| TIA | `forge-tia` | Implemented: playfield (repeated, reflected, score mode, priority, 2-clock write pipeline + 4-clock boundary latch), P0/P1 (`NUSIZ`/`REFP`/`VDEL`), M0/M1 (`RESMP`), Ball (`VDELBL`), `HMOVE` extra clocking and extended HBLANK, all 15 collision latches with floating bus bits 5..0, 2-channel polynomial audio (all 16 `AUDC` modes), fire/paddle inputs, NTSC/PAL/SECAM palettes |
| RIOT (MOS 6532) | `forge-riot` | Implemented: 128 B static RAM, `SWCHA`/`SWCHB` ports and switches, PA7 edge detect, O(1) batch-tick interval timer (`TIM1T`/`TIM8T`/`TIM64T`/`T1024T`) |
| Cartridges | `crates/at00emu-core` | Implemented: 20 bank-switching schemes (`2K`, `4K`, `CV`, `F8/F8SC`, `F6/F6SC`, `F4/F4SC`, `FE`, `E0`, `E7`, `3F`, `3E`, `FA`, `F0`, `UA`, `DPC`, `32in1`, `0840`) detected from hardware signatures |
| Savestates | `crates/at00emu-core` | Implemented: versioned `forge-state` sections (`AT26` v1, `6502` v1, `TIA ` v1, `RIOT` v1, `C260` v1, optional `DPC ` v1) |

### Atari 7800

| Subsystem | Crate | State |
|---|---|---|
| 6502C SALLY CPU | `forge-6502` | Implemented: NMOS 6502 with MARIA `/HALT` DMA cycle stealing and slow-bus (6 MARIA clock) vs fast-bus (4 MARIA clock) timing |
| MARIA video | `crates/at00emu-core` | Implemented: all six display modes (`160A`, `160B`, `320A`, `320B`, `320C`, `320D`), 4-byte and 5-byte extended headers, indirect character mode (`CW`), Kangaroo mode (`KM`), Holey DMA (`H8`/`H16`), DLL/DLI NMIs, NTSC (`320x240`) and PAL (`320x288`) |
| Sound and I/O | `forge-tia`, `forge-riot`, `forge-pokey` | Implemented: TIA audio-only mode + RIOT + optional cartridge POKEY (`$4000` or `$0450`) and Expansion Module POKEY (`$0450`), mixed 1:1 at ~31.4 kHz NTSC (with optional stereo TIA/POKEY split) |
| Cartridges | `crates/at00emu-core` | Implemented: `.a78` header parsing and headerless `.bin` detection (MARIA `$FFF8/$FFF9` footer + signatures) for `Flat`, `SuperGame`, `SuperGame+RAM`, `SuperGame+ROM4000` (144 KB), `Absolute` (64 KB), and `Activision` (128 KB) |
| Savestates | `crates/at00emu-core` | Implemented: versioned `forge-state` sections (`AT78` v1, `6502` v1, `MARI` v1, `TIA ` v1, `RIOT` v1, `C780` v1, optional `POKY` v1) |

### Atari 5200

| Subsystem | Crate | State |
|---|---|---|
| 6502C SALLY CPU | `forge-6502` | Implemented: NMOS 6502 with ANTIC DMA cycle stealing and cycle-104 `WSYNC` HBLANK release |
| ANTIC and GTIA | `crates/at00emu-core` | Implemented: all 14 ANTIC modes (`2..15`), Display Lists (`LMS`/`JMP`/`JVB`/DLIs), `HSCROL`, `VSCROL`, Player/Missile DMA, GTIA priorities, multicolor players, GTIA modes 9/10/11, all 16 collision latches |
| POKEY and controls | `forge-pokey`, `crates/at00emu-core` | Implemented: 4-channel audio, timers, `RANDOM`, 8 analog pots gated on GTIA `CONSOL.2`, keypad IRQ; analog sticks with deadzone, Trak-Ball mouse mode, Start/Pause/Reset, and full 15-key virtual keypad overlay |
| Cartridges | `crates/at00emu-core` | Implemented: `4K`, `8K`, `16K` 1-chip and 2-chip (quadrant call-distribution detection), `32K`, and `40K` (*Bounty Bob Strikes Back!* bank layout) |
| Built-in 2 KB BIOS | `crates/at00emu-core` | Implemented: written from scratch in Rust (`a5200/bios.rs`) with original 8x8 font at `$F800..$FBFF` and boundary-verified ABI entry points ([hw/bios5200.md](hw/bios5200.md)) |
| Savestates | `crates/at00emu-core` | Implemented: versioned `forge-state` sections (`AT52` v1, `6502` v1, `ANTI` v1, `GTIA` v1, `POKY` v1, `C520` v1) |

## The app

| App | Crate | State |
|---|---|---|
| Standalone app | `apps/at00emu` | Implemented on `forge-app`: Linux (x86-64/arm64, glibc/musl), universal macOS, Windows x86-64, Android arm64, iOS arm64; dynamic per-system settings, 10 savestate slots, fast forward, default-built extras (`phosphor`, `palettes`, `overscan`, `ntsc`, `keypad`, `dual_stick`) |
| Libretro and `forge-c` core | `apps/at00emu-libretro` | Implemented: dual-export dynamic library (`retro_*` + `emuforge_*` v0.2 ABI) with bundled controller SVG/layout assets and `.a78` title identity extraction |
| WebAssembly core | `apps/at00emu-wasm` | Implemented: zero-import `wasm32-unknown-unknown` core via `forge-wasm` |
| Compatibility lab | `apps/at00emu-lab` | Implemented on `forge-sweep`: unattended library sweeps, screenshots, and compatibility batch packing |
| Developer CLI | `apps/at00emu-dev` | Implemented: `run`, `verify`, `core`, `reload`, `shot`, `wav`, `info`, plus opt-in `--features firmware` (`compare`, `handoff`) |

## Commandments not kept yet

Against [emuforge's ten commandments](https://github.com/emuforge/harness/blob/main/guides/commandments.md):

| | Missing |
|---|---|
| 1. The interface | Settings and controller mappings are declared in `apps/at00emu/src/lib.rs` over `at00emu-core` rather than queried directly from `at00emu-core`; `System`, `Region`, `2600 SaveKey EEPROM`, and `7800 Expansion Module` apply on reset |
| 2. One binary | Standalone binaries and dual-export libretro/`forge-c` libraries are packaged separately by forge's release scripts |
| 5. The base | Rewind is not yet implemented in `forge-app` |
| 6. Savestates | Byte-layout snapshot tests pinning every section version are not yet in place across all `at00emu-core` sections |
| 8. Standard build and speed | No automated CI speed benchmark gate or movie benchmark suite yet |
| 9. Tested in every mode | CI has no ROM files, so `at00emu-lab`, `--core`, and libretro/Wasm gameplay checks run locally rather than in CI |

## Known gaps and guesses

- **2600 SaveKey / AtariVox:** The `2600 SaveKey EEPROM` menu toggle is present in `apps/at00emu`,
  but the I2C EEPROM peripheral on Port 2 and battery persistence (`Console::battery`) are not yet
  wired into `Atari2600`.
- **2600 special cartridge hardware:** Starpath Supercharger audio-tape images, Kid Vid audio
  tapes, and modern ARM7TDMI coprocessor cartridges (`DPC+`, `CDF`, `CDFJ`) are not implemented.
- **2600 keypad peripheral:** The on-screen keypad overlay is shown on 2600 when `L2` is held, but
  2600 matrix keypad scanning on `SWCHA`/`INPT0..5` is not yet wired in `a2600/mod.rs` (on Atari
  5200 it drives POKEY `KBCODE` directly).
- **Atari 7800 2600-mode switching:** `Atari7800` initializes `INPTCTRL` directly into locked 7800
  MARIA mode (`$07`) and does not dynamically switch into 2600 TIA video mode via `INPTCTRL` (run
  2600 cartridges in Atari 2600 mode directly).
- **Atari 7800 Expansion Module RAM and YM2151:** Enabling `7800 Expansion Module` maps the XM
  POKEY at `$0450..=$045F`; XM 128 KB RAM banking and YM2151 FM audio are not implemented.
- **Atari 5200 BIOS attract-mode color cycling:** `SYSVBV` updates `ATRACT` (`$04`) but does not
  yet apply bit-7 attract-mode color masking to GTIA color registers.
- **Atari 5200 40 KB bank startup:** The `40K-BBSB` bank-switch windows (`$4FF6..$4FF9`,
  `$5FF6..$5FF9`) are implemented, while unattended startup behavior on Display List transitions
  remains under investigation.
- **Hardware validation:** Core behavior is verified against public hardware specifications,
  `SingleStepTests` (`forge-6502`), and `forge-firmware` boundary observations on the 5200 BIOS,
  not direct logic-analyzer captures on physical Atari consoles.
