# TIA (Television Interface Adapter)

Implemented in `forge-tia`, shared between the Atari 2600 (full video, sound, and inputs) and the
Atari 7800 (sound and fire inputs in MARIA mode).

## Timing and geometry

- **Master clock:** 3.579545 MHz (NTSC) / 3.546894 MHz (PAL), exactly 3 color clocks per 6507 CPU
  cycle.
- **Scanline:** 228 color clocks (`0..68` HBLANK, `68..228` = 160 visible color clocks).
- **Frame window:** NTSC captures 220 scanlines starting at line 32 after `VSYNC` ends (`160x220`);
  PAL captures 256 scanlines starting at line 42 (`160x256`). A safety scanline cap ends a frame
  if a cartridge never strobes `VSYNC`.
- **Palettes:** 128-entry NTSC YIQ (`160 deg - (hue - 1) * 25.7 deg`) and PAL YUV palettes
  computed from color-burst phase math, plus SECAM 8-color luminance mapping and optional tuned
  presets in `apps/at00emu`.

## Register map

### Write registers (`$00..$2C`)

| Address | Name | Function |
|---|---|---|
| `$00` | `VSYNC` | Vertical sync set/clear (bit 1) |
| `$01` | `VBLANK` | Vertical blank (bit 1), latch `INPT4/5` (bit 6), dump paddle caps `INPT0..3` (bit 7) |
| `$02` | `WSYNC` | Strobe: pulls 6507 `/RDY` low on next read until color clock `0` of next scanline |
| `$03` | `RSYNC` | Reset horizontal sync counter |
| `$04`..`$05` | `NUSIZ0`, `NUSIZ1` | Player copy count/width and missile size (`1x`, `2x`, `4x`, `8x`) |
| `$06`..`$09` | `COLUP0`, `COLUP1`, `COLUPF`, `COLUBK` | 7-bit color/luminance registers (bits 7..1) |
| `$0A` | `CTRLPF` | Bit 0 reflect PF, bit 1 score mode, bit 2 PF priority, bits 5..4 ball size |
| `$0B`..`$0C` | `REFP0`, `REFP1` | Horizontal player reflection (bit 3) |
| `$0D`..`$0F` | `PF0`, `PF1`, `PF2` | 20-bit playfield (`PF0` bits 4..7 LSB-first, `PF1` MSB-first, `PF2` LSB-first) |
| `$10`..`$14` | `RESP0`, `RESP1`, `RESM0`, `RESM1`, `RESBL` | Horizontal position reset strobes |
| `$15`..`$1A` | `AUDC0/1`, `AUDF0/1`, `AUDV0/1` | 2-channel polynomial audio control, 5-bit divider, 4-bit volume |
| `$1B`..`$1D` | `GRP0`, `GRP1`, `ENAM0`, `ENAM1`, `ENABL` (`$1B..$1F`) | Player 8-bit graphics, missile/ball enable (bit 1); writing `GRP0`/`GRP1` updates vertical-delay shadow latches |
| `$20`..`$24` | `HMP0`, `HMP1`, `HMM0`, `HMM1`, `HMBL` | Signed 4-bit horizontal motion values (bits 7..4) |
| `$25`..`$27` | `VDELP0`, `VDELP1`, `VDELBL` | Vertical 1-line delay enables (bit 0) |
| `$28`..`$29` | `RESMP0`, `RESMP1` | Lock missile 0/1 horizontally to player 0/1 center (bit 1) |
| `$2A` | `HMOVE` | Apply horizontal motion extra clocks and extend HBLANK by 8 color clocks when strobed in HBLANK |
| `$2B` | `HMCLR` | Clear all five `HM*` registers to `0` |
| `$2C` | `CXCLR` | Clear all 15 collision latches |

### Read registers (`$00..$0D`)

Bits 7..6 carry collision or input state (bit 7 only on `$08..$0D`); bits 5..0 (or 6..0) preserve
the floating CPU `data_bus` from the previous cycle:

| Address | Name | Bits |
|---|---|---|
| `$00`..`$07` | `CXM0P`..`CXPPMM` | 15 hardware collision latches (bits 7..6; `$07` bit 6 = `CXPPMM`, bit 7 = `CXP0FB`/pair) |
| `$08`..`$0B` | `INPT0`..`INPT3` | Paddle charge comparators (bit 7 = `1` once cap charges past threshold after `VBLANK.7` clears) |
| `$0C`..`$0D` | `INPT4`..`INPT5` | Player 0/1 fire buttons (bit 7 = `0` when pressed; latched when `VBLANK.6 = 1`) |

## Step-by-step walkthrough: `HMOVE` and asymmetric playfield

1. **Asymmetric playfield:** Writing `PF0`, `PF1`, or `PF2` stages the new playfield bits into a
   2-color-clock propagation pipeline that latches on 4-clock boundaries. When a 6507 kernel writes
   `PF1`/`PF2` around CPU cycle 48, the change takes effect cleanly at visible pixel `X = 80`,
   producing an asymmetric 40-bit playfield without tearing the left half.
2. **Sprite positioning and `HMOVE`:** Strobing `RESP0`/`RESM0`/`RESBL` resets that object's
   modulo-160 horizontal counter after its hardware startup delay (`+5` clocks for 1x players, `+6`
   for 2x/4x, `+4` for missiles/ball; resets during HBLANK land at `X = 3` / `X = 2`). Writing
   `HMOVE` starts a 16-step `/4`-rate extra-clock counter comparing against `HM ^ 8` and extends
   HBLANK by 8 color clocks when triggered at `hpos < 76` (supporting both standard HBLANK
   `HMOVE` and cycle-73/74 comb-free `HMOVE`).
3. **Collisions and audio:** On every visible dot, active object bits index a 64-entry LUT to set
   all 15 collision latches. Twice per scanline (color clocks `0` and `114`, ~31.4 kHz NTSC /
   ~31.1 kHz PAL), the two audio channels clock their 4/5/9-bit LFSRs and dividers across all 16
   `AUDC` modes.

## Sources

- **Andrew Towers**, *Atari 2600 TIA Hardware Notes* (schematic-derived horizontal counters,
  HBLANK, `HMOVE` extra clocking, reset delays, vertical delay latches, collision matrix).
- **Steve Wright**, *Stella Programmer's Guide* (1979) (register map and audio control modes).

## Known gaps and guesses

- Exotic mid-line `HMOVE` counter-starve tricks ("cosmic ark" starfield edge cases) and sub-cycle
  analog starfield/color-bleed behavior have not been verified against logic-analyzer captures on
  real silicon.
- Floating-bus decay over long un-driven periods is modeled by holding the last `data_bus` byte
  rather than simulating capacitive discharge.
