# TIA (Television Interface Adapter)

Implemented in `forge-tia`, shared between the Atari 2600 (full video, sound, and inputs) and the
Atari 7800 (sound and inputs in MARIA mode, full TIA in 2600 mode).

## Timing and geometry

- **Scanline:** 228 color clocks (`0..68` HBLANK, `68..228` = 160 visible color clocks).
- **Frame window:** NTSC captures 220 scanlines starting at line 32 after `VSYNC` ends (`160×220`);
  PAL captures 256 scanlines starting at line 42 (`160×256`).
- **Playfield:** 40-bit precomputed line (`PF0` bits 4–7 LSB-first, `PF1` MSB-first, `PF2`
  LSB-first, repeated or reflected per `CTRLPF.0`), updated with the hardware's 2-color-clock
  propagation delay and latched on 4-clock boundaries so cycle-48 asymmetric playfield writes settle
  cleanly at X = 80.
- **Players, missiles, ball:** Modulo-160 horizontal phase counters driven through L1-resident bitmask
  tables (`PLAYER_MASK`, `MISSILE_MASK`) with exact `RESP`/`RESM`/`RESBL` strobe delays (+5 clocks
  for 1x players, +6 for 2x/4x, +4 for missiles/ball; HBLANK resets at X = 3 / X = 2), vertical
  delay latches (`VDELP0`, `VDELP1`, `VDELBL`), and missile-to-player locking (`RESMP0`, `RESMP1`).
- **HMOVE:** Extra-clocking counter (`0..15` clocks at `/4` rate compared against `HM ^ 8`) plus
  8-clock extended HBLANK when strobed during HBLANK (`hpos < 76`), supporting both standard HBLANK
  HMOVE and cycle-73/74 HMOVE.
- **Collisions:** All 15 hardware collision latches (`CXM0P`..`CXPPMM`) evaluated on every active
  visible dot via a 64-entry LUT, with floating data bus bits 5..0 preserved on reads.
- **Audio:** Two polynomial channels clocked every 114 color clocks (~31.4 kHz NTSC / ~31.1 kHz
  PAL) implementing all 16 `AUDC` modes (4/5/9-bit LFSRs, divide-by-3, and DC PCM mode).
- **Palettes:** 128-entry NTSC YIQ and PAL YUV palettes computed from color-burst phase math.
