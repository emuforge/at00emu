# ANTIC and GTIA (Atari 5200 video)

Implemented in `crates/at00emu-core/src/a5200/{antic,gtia}.rs` from the *Atari 400/800 Hardware
Manual* (1982) and *Altirra Hardware Reference Manual* (ANTIC and GTIA chapters, facts only —
never appendix F.2).

## ANTIC (`$D400..$D40F`)

- 262 NTSC scanlines per frame, 114 CPU cycles per scanline, 240 active display lines (`8..248`),
  VBI NMI at scanline 248.
- Executes Display Lists (`DLISTL`/`DLISTH`, 1 KB wrap) supporting all 14 text and bitmap modes
  (`2..15`), blank lines (`0`), `JMP`/`JVB` (`1`), `LMS` (4 KB MSC wrap), horizontal fine scroll
  (`HSCROL`, wide/normal/narrow fetch widths), vertical fine scroll (`VSCROL` entry/exit clipping),
  and per-mode-line Display List Interrupts (DLIs).
- `WSYNC` (`$D40A`) releases the CPU at cycle 104 (HBLANK of the current scanline) so DLI
  register writes immediately after `STA WSYNC` land before the next scanline renders.
- Player/Missile DMA (`DMACTL` bits 4:2, `PMBASE`, `VDELAY`) feeds GTIA's `GRAFP0..3` and `GRAFM`
  at single-line or double-line resolution.

## GTIA (`$C000..$C01F`)

- Composites 320-pixel scanlines combining ANTIC's playfield pixel tags with 4 Players (`HPOSP0..3`,
  `SIZEP0..3`, `GRAFP0..3`, `COLPM0..3`) and 4 Missiles (`HPOSM0..3`, `SIZEM`, `GRAFM`, fifth-player
  `PRIOR.4` mode).
- Implements all four `PRIOR` priority orderings, multicolor player overlap (`PRIOR.5`), GTIA
  16-luminance / 9-color / 16-hue modes (`PRIOR` bits 7:6 = `1..3`), all 16 collision latches
  (`M0PF..P3PL`, cleared by `HITCLR`), and latched/live controller triggers (`TRIG0..3`, `GRACTL`).
