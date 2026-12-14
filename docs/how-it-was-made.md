# How it was made

AI agents wrote at00emu together with a person, in December 2026. It is not a port of another
emulator. Its 6502 processor was already in `forge` (`forge-6502`), written for nesemu; the other
three shared chips (the MOS 6532 RIOT in `forge-riot`, the Atari TIA in `forge-tia`, and the Atari
POKEY in `forge-pokey`) were written from scratch for `forge` alongside this work, followed by the
three consoles in order: **Atari 2600**, **Atari 7800**, and **Atari 5200** (including our own 2 KB
5200 BIOS replacement).

This page says how that was done, with real examples, and what it can and cannot show. It is for
people who want to do the same for another console, or who want to check how it was done. Per-game
test outcomes live strictly in the
[compatibility database](https://emuforge.org/emulators/at00emu/compatibility/), never here.

The general rules are in
[from scratch](https://github.com/emuforge/harness/blob/main/guides/from-scratch.md) and
[replacing firmware](https://github.com/emuforge/harness/blob/main/guides/firmware.md).
[The credits](../ATTRIBUTION.md) name the people whose research all of this rests on.

## What the person decided, and what agents did

| The person (an owner of emuforge) | Agents |
|---|---|
| to write at00emu from scratch under **MPL-2.0**, staged 2600 -> 7800 -> 5200, rather than porting a GPL emulator | the initial survey of public hardware documents, licenses, shared chips, and BIOS requirements |
| to keep CPU usage and performance in mind from the start, without trading away accuracy | designed branch-light LUTs, O(1) batch ticking, zero-allocation scanlines, and verified every optimization bit-for-bit |
| which games and reference BIOS dumps are on the machine (all the person's own, read-only, outside every repository) | ran automated tests without a window, inspected pictures, measured timings, and tracked down hardware bugs |
| that our Atari 5200 BIOS replacement is our own Rust code and our own 8x8 font, with no splash logo | built the `forge-firmware` boundary watcher (`at00emu-dev --features firmware`) and wrote `a5200/bios.rs` one finding at a time |
| the logo, standard options, extras, and multi-platform release targets | wrote all of the code, the shared `forge` chip crates, the unit tests, and these pages |

The game files are the person's own. They stay where they are and are only read in memory. Nobody
compared anything directly against real Atari hardware, and nobody has played every game to its
end.

## From scratch, and why

The best-known Atari emulators are under copyleft licenses, so porting them would close off
**MPL-2.0**. At the same time, the Atari family is unusually well documented in public: the MOS
6532 data sheet, Andrew Towers' schematic-derived TIA notes, the *Stella Programmer's Guide*,
Kevin Horton's cartridge notes, David Crane's DPC patent, the *Atari 7800 Software Guide*, and the
*Atari 400/800 Hardware Manual*.

Starting from scratch also let the three consoles share real chip crates in `forge`:

- **`forge-6502`** (NMOS variant with decimal mode) drives all three consoles: the 2600's 6507,
  the 7800's 6502C SALLY, and the 5200's 6502C SALLY.
- **`forge-riot`** serves both the 2600 and the 7800.
- **`forge-tia`** serves the 2600's video/sound/inputs and the 7800's audio-only mode.
- **`forge-pokey`** serves both 7800 cartridges (at `$4000` or `$0450`) and the 5200, running at
  `1.79 MHz / 57` - the exact same rational sample rate as `forge-tia`'s `color_clock / 114`
  (~31,399.5 Hz NTSC) so the 7800 mixes TIA and POKEY 1:1 with zero resampling.

## Which sources, and why

| Used | Not used |
|---|---|
| MOS 6532 data sheet, Andrew Towers' *Atari 2600 TIA Hardware Notes*, *Stella Programmer's Guide*, Kevin Horton's cartridge notes, US Patent 4,644,495 (DPC) | the source code of any other Atari emulator |
| *Atari 7800 Software Guide*, A78 header specification, *Atari 400/800 Hardware Manual*, *Altirra Hardware Reference Manual* (hardware facts only) | AtariAge's 7800 BIOS disassembly / encryption document and *Altirra Hardware Reference Manual* appendix F.2 (BIOS disassembly) |
| what games do from outside: bank-switch signatures, ROM address references, pictures, and frame hashes | any console maker BIOS bytes, disassemblies, or listings; any game-title lookup database |
| a developer's own 4-port Atari 5200 BIOS dump watched strictly at its boundary through `forge-firmware` | any trace of instructions running inside the original BIOS ROM |

**What cannot be ruled out:** agents learned from a large body of public text before this work
started, and nobody can prove where every idea came from. at00emu is therefore **not called a
clean room**; it is our own implementation, written from public documentation, tests, and boundary
observations.

## How the three consoles were built and tested

### Stage 1: Atari 2600

Each chip was tested in isolation before being wired together:

- **`forge-riot`:** tested that the O(1) multi-cycle `tick(cycles)` matches single-cycle
  `tick_one()` across prescalers, underflow wraps, and `INSTAT` clears.
- **`forge-tia`:** tested playfield reflection, score mode, `HMOVE` extra clocking, `VDELP`/`VDELBL`,
  collisions, and the 2-color-clock write pipeline + 4-clock boundary latch needed by cycle-48
  asymmetric playfield kernels.

Testing against real cartridges caught four hardware bugs early:

- **NTSC palette phase:** adjusting the NTSC hue start angle to `160 deg - (hue - 1) * 25.7 deg`
  aligned greens, blues, and reds across color-burst phase math.
- **Activision DPC and RIOT power-on state:** DPC write offsets were aligned (removing a `$10`
  shift), the display ROM index was inverted (`2047 - counter`), and RIOT power-on state was
  initialized to `T1024T` with `timer = 10` for cartridges that poll `INTIM == 0` on frame 0
  before writing `TIM64T`.
- **RIOT post-underflow `/1` wrap and `3F` hotspot snoop:** tightening `3F` bank snooping to
  `addr == $3F` (instead of `addr <= $3F`) and setting `timer_irq_flag` on post-underflow
  `0 -> $FF` wraps fixed cartridges that poll `INSTAT` on frame 0.
- **Hardware-signature mapper detection:** tightening `E0`, `E7`, `UA`, and `0840` to check
  explicit opcodes and bypassing `Bus::program` on `FE` (so `read_known` never skips `fe_armed`
  during `JSR` high-byte fetches) prevented misclassified hotspots.

#### Keeping the 2600 fast without changing a single frame

Following [optimize](https://github.com/emuforge/harness/blob/main/guides/playbooks/optimize.md),
we added lazy TIA/RIOT/DPC clock batching plus a hoisted `render_visible_span` and playfield-only
fast span in `forge-tia`, verified with `at00emu-dev verify` (per-frame memory, picture, sound,
and savestate hashes) against a saved baseline binary. That verification caught a subtle timing
shift when a non-VSYNC safety scanline cap fired under batched TIA clocks; flushing TIA whenever
`pending_tia >= to_cap` restored bit-for-bit identity across the verification suite.

### Stage 2: Atari 7800

Many Atari 7800 dumps are headerless `.bin` images without a 128-byte `.a78` header, so
`a7800/cart.rs` supports both `.a78` headers and hardware detection (including the hardware MARIA
footer at `$FFF8/$FFF9` for 16 KB, 32 KB, and 64 KB ROMs) for `Flat`, `SuperGame`, `SuperGame+RAM`,
`SuperGame+ROM4000` (144 KB), `Absolute` (64 KB), `Activision` (128 KB), and POKEY@4000.

Hardware debugging caught four MARIA and mapper details:

1. `CTRL.4` (`CW`) selects 1-byte (`0`) vs 2-byte (`1`) indirect character width.
2. Detecting 5-byte extended headers requires `(b1 & 0x1F) == 0 && (b1 & 0x40) != 0` rather than
   testing bit 6 alone, which otherwise misparses 4-byte headers using palettes 2, 3, 6, and 7.
3. MARIA walks all 243 active NTSC lines (`19..262`) and fires DLI on DLL fetch so end-of-frame
   DLIs on lines 240 and 241 trigger reliably.
4. Activision 128 KB boards swap the 8 KB halves of their fixed banks, placing the reset vector at
   ROM offset `0x1DFFC` rather than `0x1FFFC`.

Replacing a per-scanline buffer swap with a borrow-split DMA helper (`dma_read_parts`) eliminated
heap allocations inside `run_frame`.

### Stage 3: Atari 5200 and our own 2 KB BIOS

The Atari 5200 combines two problems that reinforce each other if not separated: **16 KB 1-chip vs
2-chip cartridge mapping** and **the 2 KB BIOS at `$F800..$FFFF`**.

#### Separating mapper bugs from BIOS bugs

Running `at00emu-dev --features firmware` isolated the cartridge layout first:

- **40 KB bank layout:** the fixed 8 KB bank sits at file offset `32768` (mirrored across
  `$8000..$BFFF`), not `24576`.
- **16 KB 1-chip vs 2-chip detection:** the cartridge window `$4000..$BFFF` spans four 8 KB
  quadrants (`Q0=$4000`, `Q1=$6000`, `Q2=$8000`, `Q3=$A000`). Scoring `JSR`/`JMP` targets in each
  8 KB half with `2x` weight for self-quadrant calls and `1x` for cross-half calls cleanly
  separates 1-chip (`Q0/Q1` or `Q2/Q3`) from 2-chip (`Q1/Q2`, `Q0/Q2`, `Q1/Q3`) boards.

#### Finding the 5200 BIOS ABI at the boundary

With cartridge mapping fixed, `at00emu-dev compare` and `handoff` (using `forge-firmware`) watched
a developer's own 4-port 5200 BIOS dump strictly at its call boundary without ever logging
instructions inside the original ROM. That revealed five BIOS entry points and data tables
referenced by cartridges:

| Address | What boundary watching showed |
|---|---|
| `$FC00` | Hardware IRQ vector (`$FFFE`): `JMP ($0200)` in 5 cycles |
| `$FCA2` | Hardware NMI vector (`$FFFA`): `BIT $D40F; STA $D40F; BPL vbi; JMP ($0206); vbi: JMP ($0202)` (15 cycles DLI, 16 cycles VBI; does **not** push `A/X/Y`) |
| `$FCB2` | `XITVBV` (`PLA; TAY; PLA; TAX; PLA; RTI`, 6 bytes) |
| `$FCB8` / `$FCBD` | Default `VVBLKI` (`$0202`) at `$FCB8` pushes `A/X/Y` (5 bytes) and falls straight into `SYSVBV` at `$FCBD`, updating `RTCLOK`/`ATRACT` and copying the 13 ANTIC/GTIA/POKEY shadow writes in order |
| `$FE95..$FEB0` | 28-byte default RAM vector table (`$0200..$021B`) copied by diagnostic cartridges, pointing to **our own** routines |

Additional boundary findings:

1. **Diagnostic fast boot (`$BFFD == $FF`):** jumps straight to `($BFFE)` in 21 cycles with zero
   RAM or hardware writes.
2. **Clean `$2000` Display List and `SDMCTL = $22`:** standard handoff leaves `SDMCTL ($07) = $22`,
   `NMIEN = $40`, `CHBASE = $F8`, and a clean 4-byte blank Display List (`$70, $41, $00, $20`) at
   `$2000` (`SDLST = $2000`) without cloning Atari's splash screen.
3. **Keypad continuation (`$0208 -> $020A`):** default `VKEYBD` translates `(KBCODE >> 1) & $0F` to
   the Atari 5200 logical key code in `A` and dispatches to `($020A)` (`VKEYCNT`).
4. **DLI `WSYNC` release and Trak-Ball pot probe:** releasing `WSYNC` at cycle `104` (HBLANK) lets
   DLI color and `CHBASE` writes settle before the next scanline draws, and gating POKEY pot
   targets on GTIA `CONSOL` bit 2 (returning `228`/`$E4` when unpowered) matches how cartridges
   distinguish a standard joystick from a Trak-Ball.

Full details of every BIOS observation are kept in [Atari 5200 BIOS replacement](hw/bios5200.md).

### Stage 4: Standard options, extras, and multi-platform packaging

After the three cores were working, the standalone app, dual-export `apps/at00emu-libretro`
(`retro_*` + `forge-c` v0.2), and `apps/at00emu-wasm` were wired with dynamic per-system settings,
console switches, paddle/driving/Trak-Ball modes, 7800 Expansion Module POKEY, and six
default-built app-layer extras (`phosphor`, `palettes`, `overscan`, `ntsc`, `keypad`, `dual_stick`),
along with CI release packaging for Linux (x86-64/arm64, glibc/musl), universal macOS, Windows
x86-64, Android arm64, iOS arm64, and WebAssembly.

## What it can show, and what it cannot

- **No hardware measurements were taken on real consoles.** `forge-6502` is tested against
  `SingleStepTests`, and `forge-tia`, `forge-riot`, and `forge-pokey` are tested against documented
  chip rules, unit tests, and savestate/headless invariance checks (`at00emu-dev reload` and
  `core`), but edge-case bus timings (such as mid-scanline TIA writes or exact MARIA DMA cycle
  steals) have not been captured on real Atari hardware.
- **What no 5200 cartridge called is not in our BIOS.** Boundary watching only exercises the paths
  games take during watched frames; unexercised serial/timer IRQ vectors or attract-mode color
  cycling (`ATRACT` bit 7) may still differ.
- **Known remaining gaps** are listed in [Status](status.md#known-gaps-and-guesses), and per-game
  evidence lives in the [compatibility database](https://emuforge.org/emulators/at00emu/compatibility/).

## How to check it, or do it again

1. Run `./tools/check.sh` to check formatting, Clippy (`-D warnings`), unit tests across all three
   consoles (`at00emu-core` and `at00emu-lab`), license policy (`cargo-deny`), and documentation
   links (`forge-docs check .`).
2. Run `at00emu-dev` (`run`, `reload`, `core`, `verify`, `shot`, `wav`) on your own games.
3. If you own an Atari 5200 BIOS dump, build `at00emu-dev` with `--features firmware` and run
   `compare` or `handoff` to independently repeat the boundary observations in
   [hw/bios5200.md](hw/bios5200.md).
