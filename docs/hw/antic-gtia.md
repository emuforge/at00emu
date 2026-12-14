# ANTIC and GTIA (Atari 5200 video)

Implemented in `crates/at00emu-core/src/a5200/antic.rs` and `crates/at00emu-core/src/a5200/gtia.rs`.

## Timing and geometry

- **Clock:** 1.7897725 MHz NTSC (114 CPU cycles per scanline, 262 scanlines per frame).
- **Visible window:** 240 active display scanlines (`8..248`, `320x240` pixels); Vertical Blank
  Interrupt (VBI) fires at scanline `248`.

## ANTIC register map (`$D400..$D40F`, mirrored across `$D400..$D7FF`)

| Offset | R/W | Name | Function |
|---|---|---|---|
| `$00` | W | `DMACTL` | Playfield width (`1:0`: narrow/normal/wide), Missile DMA (`2`), Player DMA (`3`), single-line P/M (`4`), Display List DMA (`5`) |
| `$01` | W | `CHACTL` | Character reverse (`0`), inverse video (`1`), vertical reflect (`2`) |
| `$02`..`$03` | W | `DLISTL`, `DLISTH` | 16-bit Display List pointer (wraps within 1 KB page on fetch) |
| `$04` | W | `HSCROL` | Fine horizontal scroll (`0..15` color clocks) |
| `$05` | W | `VSCROL` | Fine vertical scroll (`0..15` scanlines) |
| `$07` | W | `PMBASE` | Player/Missile DMA base page (`$00..$FF`) |
| `$09` | W | `CHBASE` | Character set base page (`$F8` points to our built-in 8x8 BIOS font) |
| `$0A` | W | `WSYNC` | Halt 6502C until cycle `104` (HBLANK of current scanline) |
| `$0B` | R | `VCOUNT` | Current scanline divided by 2 (`0..130`) |
| `$0C`..`$0D` | R | `PENH`, `PENV` | Light-pen coordinates (stubbed) |
| `$0E` | W | `NMIEN` | Enable DLI (`bit 7`) and VBI (`bit 6`) NMIs |
| `$0F` | R / W | `NMIST` / `NMIRES` | Read DLI/VBI status (`bits 7:6`); write clears status flags |

ANTIC supports all 14 text and bitmap modes (`2..15`), blank lines (`0`), `JMP`/`JVB` (`1`),
`LMS` (with 4 KB memory-scan counter wrap), wide/normal/narrow playfield DMA, `HSCROL`/`VSCROL`
entry/exit clipping, Player/Missile DMA (single-line and double-line), and per-mode-line DLIs.

## GTIA register map (`$C000..$C01F`, mirrored across `$C000..$CFFF`)

| Offset | Read | Write | Function |
|---|---|---|---|
| `$00`..`$03` | `M0PF`..`M3PF` | `HPOSP0`..`HPOSP3` | Missile-to-playfield collisions / Player horizontal positions |
| `$04`..`$07` | `P0PF`..`P3PF` | `HPOSM0`..`HPOSM3` | Player-to-playfield collisions / Missile horizontal positions |
| `$08`..`$0B` | `M0PL`..`M3PL` | `SIZEP0`..`SIZEP3` | Missile-to-player collisions / Player widths (`1x`, `2x`, `4x`) |
| `$0C` | `P0PL` | `SIZEM` | Player 0-to-player collisions / All four missile widths |
| `$0D`..`$0F` | `P1PL`..`P3PL` | `GRAFP0`..`GRAFP2` | Player 1..3-to-player collisions / Player 0..2 graphics |
| `$10`..`$13` | `TRIG0`..`TRIG3` | `GRAFP3`, `GRAFM`, `COLPM0`, `COLPM1` | Controller fire triggers (live or latched via `GRACTL.2`) / P3 & M graphics, PM0..1 colors |
| `$14`..`$1A` | `PAL` (`$0F` = NTSC) | `COLPM2..3`, `COLPF0..3`, `COLBK` | Video standard ID / Player/playfield/background color registers |
| `$1B` | - | `PRIOR` | Priority order (`bits 3:0`), 5th-player missiles (`4`), multicolor player overlap (`5`), GTIA modes 9/10/11 (`bits 7:6`) |
| `$1C` | - | `VDELAY` | Vertical 1-line delay for P/M DMA |
| `$1D` | - | `GRACTL` | Enable missile (`0`) and player (`1`) DMA transfer to `GRAFM`/`GRAFP`, latch triggers (`2`) |
| `$1E` | - | `HITCLR` | Clear all 16 collision latches |
| `$1F` | `CONSOL` (`$0F`) | `CONSOL` | Bit 2 (`$04`) gates Atari 5200 joystick analog pot power (see below) |

## Step-by-step walkthrough: ANTIC scanline, GTIA compositing, and `CONSOL.2` pot probe

1. On each scanline (`0..261`), `Antic::step_scanline` performs DRAM refresh, Display List fetches
   (when starting a new mode line), P/M DMA (writing `GRAFM`/`GRAFP0..3` when `GRACTL` enables
   them), and playfield character/bitmap DMA, accumulating stolen DMA cycles.
2. On active lines (`8..248`), ANTIC emits tagged playfield pixels into GTIA, which composites
   them with Players 0..3 and Missiles 0..3 according to `PRIOR` (including multicolor overlap and
   GTIA 16-luma / 9-color / 16-hue modes) while updating all 16 collision latches.
3. On the last line of a DLI-marked mode line, ANTIC sets `NMIST.7` and raises `nmi_pending` if
   `NMIEN.7 = 1`. When the DLI executes `STA WSYNC`, `Atari5200::run_frame` releases SALLY at
   cycle `104` (HBLANK) so color and `CHBASE` writes settle before the next scanline draws.
4. When a cartridge writes `CONSOL` (`$C01F`), `a5200/mod.rs` flushes POKEY and checks bit 2: if
   `CONSOL.2 == 0`, pot targets float to `228` (`$E4`), matching the 5200 hardware probe cartridges
   use to tell a standard analog joystick apart from a Trak-Ball.

## Sources

- **Atari 400/800 Hardware Manual** (1982).
- **Avery Lee**, *Altirra Hardware Reference Manual* (ANTIC and GTIA chapters, hardware facts only,
  never appendix F.2).

## Known gaps and guesses

- Mid-scanline GTIA register changes (racing the beam within a single line rather than on HBLANK
  via `WSYNC`) are not interleaved pixel-by-pixel because ANTIC and GTIA render one complete
  scanline per step.
- Light-pen registers (`PENH`/`PENV`) are stubbed.
