# Features

What the emuforge base, Atari 2600/7800/5200 hardware emulation, and optional extras cover today.

## The base

| Feature | State |
|---|---|
| Standalone app (`forge-app`), menu, 10 savestate slots, JPEG screenshots, audio, gamepads | Done (Linux, macOS, Windows, Android, iOS) |
| Dual-export Libretro and `forge-c` core (`apps/at00emu-libretro`) | Done |
| Zero-import WebAssembly core (`apps/at00emu-wasm`) | Done |
| Compatibility lab (`apps/at00emu-lab`) | Done |
| Developer verifier, benchmark runner, WAV/PPM capture, and `forge-firmware` watcher (`apps/at00emu-dev`) | Done |
| Fast forward | Done (`forge-app`) |
| Rewind | Planned (shared in `forge`) |
| System RAM exposure (`Console::system_ram`) | Done |

## Console hardware

| Hardware | State |
|---|---|
| Atari 2600: MOS 6507, TIA (video, collisions, polynomial audio, NTSC/PAL/SECAM), RIOT (128 B RAM, ports, interval timer) | Done |
| Atari 2600: 20 bank-switching schemes including SARA Superchip RAM and Activision DPC | Done |
| Atari 2600: Console panel switches (Reset, Select, TV Type Color/B&W, Left/Right Difficulty) | Done |
| Atari 2600 / 7800: Paddles (mouse X or Left/Right) and Driving controllers (Gray-code wheel) | Done |
| Atari 7800: 6502C SALLY, MARIA (all 6 modes, 4/5-byte headers, indirect chars, Kangaroo, Holey DMA, NTSC/PAL) | Done |
| Atari 7800: TIA audio + RIOT + on-cartridge POKEY (`$4000`/`$0450`) + XM POKEY (`$0450`) with 1:1 mixing and optional stereo split | Done |
| Atari 7800: `.a78` headers and headerless `.bin` board detection (`Flat`, `SuperGame`, `SuperGame+RAM`, `SuperGame+ROM4000`, `Absolute`, `Activision`) | Done |
| Atari 5200: 6502C SALLY, ANTIC (all 14 modes, `HSCROL`/`VSCROL`, P/M DMA, DLIs, cycle-104 `WSYNC`), GTIA (priorities, modes 9/10/11, collisions) | Done |
| Atari 5200: POKEY audio/timers/RNG/pots (`CONSOL.2` power gating)/keypad IRQ, analog sticks with deadzone, Trak-Ball mouse mode | Done |
| Atari 5200: Built-in 2 KB BIOS replacement and original 8x8 font (no console ROM dump needed) | Done |
| Atari 2600: SaveKey / AtariVox I2C EEPROM persistence and 2600 keypad matrix scanning | Planned |
| Atari 2600: Starpath Supercharger and ARM7TDMI coprocessor carts (`DPC+`/`CDF`/`CDFJ`) | Planned |
| Atari 7800: Dynamic 2600-mode switching via `INPTCTRL` and XM RAM / YM2151 | Planned |

## Default-built extras

All extras live in the app layer (`apps/at00emu`, zero dependencies in `crates/at00emu-core`), are
enabled by default in published builds, and carry zero runtime overhead when turned off:

| Extra feature | Setting | Purpose |
|---|---|---|
| `phosphor` (`forge-extra-phosphor`) | Phosphor Persistence | CRT phosphor persistence blending to cure 30 Hz sprite flicker |
| `palettes` | Color Palette | Alternate tuned palettes (`Standard`, `Z26`, `7800 Cool`, `7800 Warm`, `7800 Hot`) |
| `overscan` (`forge-extra-overscan`) | Overscan Crop | Crops TV overscan borders (`Off`, `Small`, `Medium`, `Large`) |
| `ntsc` (`forge-extra-ntsc`) | NTSC Filter | Pure fixed-point composite / S-Video / RGB NTSC color bleed simulation |
| `keypad` (`forge-keypad`) | Keypad Opacity | Translucent `L2`-held 3x5 keypad overlay for Atari 5200 (15 keys) |
| `dual_stick` | Dual Stick (P1 Right -> P2) | Maps player 1's right analog stick onto port 2 for twin-stick games |
