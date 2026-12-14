# MARIA (Atari 7800 video processor)

Implemented in `crates/at00emu-core/src/a7800/maria.rs`.

## Scanlines and timing

- **Master clock:** 7.15909 MHz (NTSC) / 7.09379 MHz (PAL), 456 MARIA clocks per scanline
  (114 fast 6502C cycles at 1.79 MHz, or 76 slow cycles at 1.19 MHz for TIA/RIOT accesses).
- **NTSC:** 262 scanlines total: 19 VBLANK lines (`0..19`), 243 active DLL lines (`19..262`),
  mapped into the `320x240` framebuffer.
- **PAL:** 312 scanlines total: 24 VBLANK lines (`0..24`), 288 active DLL lines (`24..312`),
  mapped into the `320x288` framebuffer.

## Register map (`$20..$3F`, mirrored at `$0120`, `$0220`, `$0320`)

| Address | R/W | Name | Function |
|---|---|---|---|
| `$20` | W | `BACKGRND` | Background color index (7-bit hue/luma) |
| `$21`..`$23` | W | `P0C1`..`P0C3` | Palette 0 colors 1..3 |
| `$24` | W | `WSYNC` | Halt 6502C until end of current scanline |
| `$25`..`$27` | W | `P1C1`..`P1C3` | Palette 1 colors 1..3 |
| `$28` | R | `MSTAT` | Bit 7 = `1` during VBLANK, `0` during active display |
| `$29`..`$2B` | W | `P2C1`..`P2C3` | Palette 2 colors 1..3 |
| `$2C` | W | `DPPH` | Display List List (DLL) pointer high byte |
| `$2D`..`$2F` | W | `P3C1`..`P3C3` | Palette 3 colors 1..3 |
| `$30` | W | `DPPL` | Display List List (DLL) pointer low byte |
| `$31`..`$33` | W | `P4C1`..`P4C3` | Palette 4 colors 1..3 |
| `$34` | W | `CHBASE` | Character set base high byte for indirect (`IND = 1`) headers |
| `$35`..`$37` | W | `P5C1`..`P5C3` | Palette 5 colors 1..3 |
| `$38` | W | `OFFSET` | Reserved / offset register |
| `$39`..`$3B` | W | `P6C1`..`P6C3` | Palette 6 colors 1..3 |
| `$3C` | W | `CTRL` | `CK` (7), `DMA` (6:5 = `10` enabled), `CW` (4: 1=2-byte chars), `BC` (3), `KM` (2: Kangaroo), `RM` (1:0: read mode) |
| `$3D`..`$3F` | W | `P7C1`..`P7C3` | Palette 7 colors 1..3 |

## Display List List (DLL) and Display Lists (DL)

- At the start of active display (after VBLANK), MARIA loads `DPPH`/`DPPL` and fetches 3-byte DLL
  entries for each horizontal zone:
  `[DLI(7) | H16(6) | H8(5) | OFFSET(3:0), DL_HI, DL_LO]`.
- Each zone spans `OFFSET + 1` scanlines, counting `offset` down from `OFFSET` to `0`. When a
  zone ends and MARIA fetches the next DLL entry with bit 7 (`DLI`) set, MARIA asserts `/NMI` to
  the 6502C.
- Each Display List contains 4-byte or 5-byte headers terminated by a two-byte zero marker
  (`b1 == 0` when not extended):
  - **4-byte header:** `[LO, PAL(7:5) | WIDTH(4:0), HI, HPOS]` (`bytes = (-WIDTH) & 0x1F`).
  - **5-byte extended header** (when `(b1 & 0x1F) == 0 && (b1 & 0x40) != 0`):
    `[LO, WM(7) | 1 | IND(5) | 00000, HI, PAL(7:5) | WIDTH(4:0), HPOS]`.
- **Six display modes** selected by `CTRL` `RM(1:0)` and header `WM` bit: `160A` (`RM=00, WM=0`),
  `160B` (`RM=00, WM=1`), `320A` (`RM=11, WM=0`), `320B` (`RM=10, WM=1`), `320C` (`RM=11, WM=1`),
  and `320D` (`RM=10, WM=0`).
- **Indirect (character) mode (`IND = 1`):** each byte in the DL buffer is an index into the
  character map at `(CHBASE + offset) << 8 | char_index`; `CTRL.4` (`CW`) selects 1-byte (`0`) or
  2-byte (`1`) wide glyphs.
- **Kangaroo mode (`CTRL.2`):** disables transparency for zero-color pixels.
- **Holey DMA (`H8`/`H16`):** suppresses graphic reads from odd 4 KB (`addr & $1000 != 0`) or odd
  8 KB (`addr & $2000 != 0`) pages above `$8000`, returning `0x00` so vertically scrolling sprites
  clip transparently across zone boundaries.

## Step-by-step walkthrough: one active scanline

1. `Atari7800::run_frame` calls `maria.render_scanline` with a borrow-split closure
   (`dma_read_parts`) that reads directly from 4 KB RAM, RIOT RAM, or cartridge ROM.
2. MARIA fills the 320-pixel line with `BACKGRND`, walks every DL header in the current zone's
   Display List, checks Holey DMA masks, decodes direct or indirect pixels in the active read
   mode (`160A..320D`), and tallies DMA startup + header + graphic byte clocks (capped at 400
   MARIA clocks so the CPU always keeps margin).
3. MARIA decrements the zone `offset`; if it underflows, MARIA fetches the next 3-byte DLL entry
   and sets `nmi_pending` when `DLI = 1`.
4. `Atari7800::run_frame` charges the returned DMA clocks to `line_clocks` (halting SALLY for the
   DMA duration) and executes 6502C instructions for the remainder of the 456-clock scanline.

## Sources

- **Atari 7800 Software Guide** (8bitdev wiki, public hardware documentation).

## Known gaps and guesses

- DMA cycle accounting is a close scanline-level budget (`0..=400` MARIA clocks) rather than
  cycle-by-cycle bus interleaving with mid-line register writes.
- `INPTCTRL` starts locked in 7800 MARIA mode (`$07`); dynamic switching into 2600 TIA video mode
  is not implemented (run 2600 games directly in Atari 2600 mode).
- `CTRL.7` color-kill (`CK`) and border-color (`BC`) subtleties on composite output are not
  modeled beyond standard palette indexing.
