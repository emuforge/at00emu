# Architecture

`at00emu` separates the console emulation (`crates/at00emu-core`) from its front ends and tools:

- `crates/at00emu-core` — pure Rust (`#![forbid(unsafe_code)]`), no threads, no window/audio/file
  I/O, plain-data savestates via `forge-state`. Contains `a2600`, `a7800`, and `a5200` behind a
  unified `Console` facade.
- `apps/at00emu` — standalone desktop/Android app and core wrapper on `forge-app`.
- `apps/at00emu-libretro` — one-line libretro adapter via `forge-libretro`.
- `apps/at00emu-lab` — unattended compatibility lab on `forge-sweep`.
- `apps/at00emu-dev` — developer CLI for frame hashing (`verify`, `core`, `reload`), timing (`run`),
  screenshots (`shot`), WAV capture (`wav`), and boundary firmware watching (`firmware` feature).

## Clocks and bus order

### Atari 2600

The TIA color clock (3.579545 MHz NTSC / 3.546894 MHz PAL) is the master clock:

1. Every 6507 bus cycle is **3 TIA color clocks** and **1 RIOT CPU cycle** (76 CPU cycles / 228
   color clocks per scanline).
2. TIA, RIOT, and DPC clocks are lazily batched across non-I/O cycles and flushed before any chip
   register read/write or scanline cap.
3. On a **CPU read cycle**: if TIA's `WSYNC` latch is set, the bus stalls the 6507 (`RDY` low) and
   advances TIA, RIOT, and DPC in one O(1) batch to color clock `0` of the next scanline.
4. Safe ROM fetches away from hotspots use `forge-6502`'s `Bus::program` / `Bus::read_known` fast
   path.
5. Audio ticks twice per scanline (color clocks `0` and `114`, ~31.4 kHz NTSC / ~31.1 kHz PAL).

### Atari 7800

1. Master clock is 7.15909 MHz NTSC / 7.09379 MHz PAL (456 MARIA clocks = 114 fast 6502C cycles
   per scanline).
2. MARIA steals DMA cycles during each active scanline, asserts `/NMI` on DLI-flagged DLL entries,
   and renders directly into a pre-allocated scanline buffer with zero per-line allocations.
3. TIA audio (`forge-tia` audio-only mode) and optional cartridge POKEY (`forge-pokey`) both sample
   at `1.79 MHz / 57` (~31.4 kHz NTSC) and mix 1:1 with zero resampling.

### Atari 5200

1. 6502C SALLY runs at 1.7897725 MHz (114 CPU cycles per scanline, 262 NTSC scanlines per frame).
2. ANTIC steals DMA cycles for DRAM refresh, Player/Missile graphics, Display List fetches, and
   character/bitmap data, asserting `/NMI` for DLIs and scanline-248 VBI.
3. `WSYNC` releases at cycle 104 (HBLANK) so DLI color and `CHBASE` writes take effect before the
   next scanline draws.
4. POKEY cycles are lazily batched and flushed on POKEY register reads/writes, IRQ checks, and end
   of frame.

## Shared chips in `forge`

- `forge-6502` — bus-cycle-exact NMOS 6502 with decimal mode.
- `forge-tia` — Atari TIA video, collisions, polynomial audio, and fire/paddle inputs.
- `forge-riot` — MOS 6532 128 B RAM, I/O ports, PA7 edge detect, and O(1) batch-tick interval timer.
- `forge-pokey` — Atari POKEY 4-channel audio, timers, `RANDOM`, 8 analog pots, and keypad scanner.
