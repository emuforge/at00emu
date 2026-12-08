# Status

What works today, and what does not. [Roadmap](../ROADMAP.md) says what comes next.

## Atari 2600

| Part | State |
|---|---|
| 6507 CPU | Implemented via `forge-6502` (`Variant::Nmos`, bus-cycle-exact with decimal mode) on a 13-bit address bus |
| TIA | Implemented in `forge-tia`: playfield (repeated, reflected, score mode, playfield priority, 2-clock write pipeline), P0/P1 with `NUSIZ`/`REFP`/`VDEL`, M0/M1 with `RESMP`, Ball with `VDELBL`, HMOVE extra-clocking and extended HBLANK, all 15 collision latches with floating bus, 2-channel polynomial audio (all 16 `AUDC` modes), fire/paddle inputs, NTSC and PAL palettes |
| RIOT (6532) | Implemented in `forge-riot`: 128 B RAM, `SWCHA`/`SWCHB` ports and switches, O(1) batch-tick interval timer (`TIM1T`/`TIM8T`/`TIM64T`/`T1024T`) |
| Cartridges | 20 bank-switching schemes (`2K`, `4K`, `CV`, `F8/F8SC`, `F6/F6SC`, `F4/F4SC`, `FE`, `E0`, `E7`, `3F`, `3E`, `FA`, `F0`, `UA`, `DPC`, `32in1`, `0840`) detected from hardware signatures |
| Savestates | Versioned `forge-state` sections (`AT26` v1, `6502` v1, `TIA ` v1, `RIOT` v1, `C260` v1, `DPC ` v1) |

## Atari 7800

| Part | State |
|---|---|
| 6502C SALLY | Implemented via `forge-6502` (`Variant::Nmos`) with MARIA `/HALT` DMA cycle stealing and slow-bus timing |
| MARIA | All six display modes (`160A`, `160B`, `320A`, `320B`, `320C`, `320D`), 4-byte & 5-byte extended headers, indirect character mode (`CW`), Kangaroo mode (`KM`), Holey DMA (`H8`/`H16`), DLL/DLI NMIs, NTSC (`320×240`) and PAL (`320×288`) |
| Sound & I/O | `forge-tia` audio-only mode + `forge-riot` + optional on-cartridge `forge-pokey` (`$4000` or `$0450`) mixed 1:1 at the exact same sample rate (~31.4 kHz NTSC) |
| Cartridges | `.a78` header parsing and headerless `.bin` detection for `Flat`, `SuperGame`, `SuperGame+RAM`, `SuperGame+ROM4000` (144 KB), `Absolute` (64 KB), and `Activision` (128 KB) |
| Savestates | Versioned `forge-state` sections (`AT78` v1, `6502` v1, `MARI` v1, `TIA ` v1, `RIOT` v1, `C780` v1, `POKY` v1) |

## Atari 5200

| Part | State |
|---|---|
| 6502C SALLY | Implemented via `forge-6502` (`Variant::Nmos`) with ANTIC DMA cycle stealing and `WSYNC` HBLANK release |
| ANTIC & GTIA | All 14 ANTIC modes (`2..15`), Display Lists (`LMS`/`JMP`/`JVB`/DLIs), `HSCROL`, `VSCROL`, Player/Missile DMA, GTIA priorities, multicolor players, GTIA modes 9/10/11, all 16 collision latches |
| POKEY & controls | Shared `forge-pokey` (4-channel audio, timers, `RANDOM`, 8 analog pots gated on GTIA `CONSOL.2`, keypad IRQ); Start/Pause/Reset and full analog stick (`Console::axes`) + D-pad mapping |
| Cartridges | `4K`, `8K`, `16K` 1-chip and 2-chip (detected from quadrant call distribution), `32K`, and `40K` (*Bounty Bob Strikes Back!*) |
| Our 2 KB BIOS | Written in Rust (`a5200/bios.rs`, documented in [hw/bios5200.md](hw/bios5200.md)), with our own 8×8 font at `$F800..$FBFF` and boundary-verified ABI entry points |
| Savestates | Versioned `forge-state` sections (`AT52` v1, `6502` v1, `ANTI` v1, `GTIA` v1, `POKY` v1, `C520` v1) |

## Commandments not kept yet

| | Missing |
|---|---|
| 1, 2 | C API and external front-end testing of `--core` and `at00emu-libretro` not verified yet |
| 3 | Starpath Supercharger, ARM7TDMI homebrew carts (`DPC+`/`CDF`/`CDFJ`), Atari 7800 2600-mode switching, paddles/keypads/SaveKey UI wiring |
| 4 | End-to-end gamepad button mapping check and full 12-key Atari 5200 keypad UI mapping |
| 5 | Rewind (not yet in forge) |
| 6 | Byte-layout snapshot test for every savestate section version |
| 8 | Automated speed standard and movie benchmark |
| 9 | Full published compatibility sweep and release binaries |
