# MARIA (Atari 7800 video processor)

Implemented in `crates/at00emu-core/src/a7800/maria.rs` from the *Atari 7800 Software Guide*
(public hardware documentation).

## Scanlines and timing

- **Master clock:** 7.15909 MHz (NTSC) / 7.09379 MHz (PAL), 456 MARIA clocks per scanline
  (114 fast 6502C cycles at 1.79 MHz).
- **NTSC:** 262 scanlines total (19 VBLANK lines `0..19`, 243 active DLL lines `19..262`, 240
  visible rows mapped into the `320 × 240` framebuffer).
- **PAL:** 312 scanlines total (24 VBLANK lines `0..24`, 288 active DLL lines `24..312`, 288
  visible rows mapped into the `320 × 288` framebuffer).
- **MSTAT (`$28`):** bit 7 is `1` during VBLANK and `0` during active display.
- **WSYNC (`$24`):** halts the 6502C until the end of the current scanline.

## Display List List (DLL) and Display Lists (DL)

- `DPPH`/`DPPL` (`$2C`/`$30`) point to the 3-byte DLL entries fetched at the start of each zone:
  `[DLI(7) | H16(6) | H8(5) | OFFSET(3:0), DL_HI, DL_LO]`.
- When a DLL entry has bit 7 (`DLI`) set, MARIA asserts `/NMI` to SALLY on the last line of the
  previous zone (when fetching the DLI-marked DLL entry).
- Each DL consists of 4-byte or 5-byte extended headers terminated by a two-byte zero marker:
  - **4-byte header:** `[LO, PAL(7:5)|WIDTH(4:0), HI, HPOS]` (`WIDTH = (-count) & 0x1F`).
  - **5-byte extended header** (`(b1 & 0x1F) == 0 && (b1 & 0x40) != 0`):
    `[LO, WM(7)|1|IND(5)|00000, HI, PAL(7:5)|WIDTH(4:0), HPOS]`.
- **Six display modes** selected by `CTRL` `RM(1:0)` and header `WM` bit:
  `160A`, `160B`, `320A`, `320B`, `320C`, and `320D`.
- **Indirect (character) mode (`IND = 1`):** `CTRL.4` (`CW`) selects 1-byte (`0`) or 2-byte (`1`)
  character width using `CHBASE` (`$34`).
- **Kangaroo mode (`CTRL.2`):** disables transparency for zero-color pixels.
- **Holey DMA (`H8`/`H16`):** suppresses graphic reads from odd 4 KB (`$1000` bit) or odd 8 KB
  (`$2000` bit) pages above `$8000` so vertical sprite clipping wraps cleanly into transparent
  zeros.
