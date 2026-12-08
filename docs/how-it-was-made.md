# How it was made

AI agents wrote at00emu together with a person, in December 2026. It is not a port of another
emulator. Its 6502 processor was already in `forge` (`forge-6502`), written for nesemu; the other
three shared chips — the MOS 6532 RIOT (`forge-riot`), the Atari TIA (`forge-tia`), and the Atari
POKEY (`forge-pokey`) — were written from scratch for `forge` alongside this work, followed by the
three consoles in order: **Atari 2600**, **Atari 7800**, and **Atari 5200** (including our own 2 KB
5200 BIOS replacement).

This page says how that was done, with real examples, and what it can and cannot show. It is for
people who want to do the same for another console, or who want to check how it was done.

The general rules are in
[from scratch](https://github.com/emuforge/harness/blob/main/guides/from-scratch.md) and
[replacing firmware](https://github.com/emuforge/harness/blob/main/guides/firmware.md).
[The credits](../ATTRIBUTION.md) name the people whose research all of this rests on.

## What the person decided, and what agents did

| The person (an owner of emuforge) | Agents |
|---|---|
| to write at00emu from scratch under **MPL-2.0**, staged 2600 → 7800 → 5200, rather than porting a GPL emulator | the initial survey of public hardware documents, licenses, shared chips, and BIOS requirements |
| to keep CPU usage and performance in mind from the start, without trading away accuracy | designed branch-light LUTs, O(1) batch ticking, zero-allocation scanlines, and verified every optimization bit-for-bit |
| which games and reference BIOS dumps are on the machine (all the person's own, read-only, outside every repository) | ran the libraries without a window, inspected pictures, measured timings, and tracked down causes |
| that our Atari 5200 BIOS replacement is our own Rust code and our own 8×8 font, with no splash logo | built the `forge-firmware` boundary watcher (`at00emu-dev --features firmware`) and wrote `a5200/bios.rs` one finding at a time |
| the logo, chosen from drafts (`at00emu-{icon,mark,text}.svg`) | wrote all of the code, the shared `forge` chip crates, the unit tests, and these pages |

The game files are the person's own. They stay where they are and are only read in memory. Nobody
compared anything directly against real Atari hardware, and nobody has played a game to its end
yet.

## From scratch, and why

The best-known Atari emulators (Stella, Gopher2600, Altirra, atari800, A7800) are under the GPL,
so porting any of them would close off **MPL-2.0**. At the same time, the Atari family is unusually
well documented in public: the MOS 6532 data sheet, Andrew Towers' schematic-derived TIA notes,
the *Stella Programmer's Guide*, Kevin Horton's cartridge notes, David Crane's DPC patent, the
*Atari 7800 Software Guide*, and the *Atari 400/800 Hardware Manual*.

Starting from scratch also let the three consoles share real chip crates in `forge`:

- **`forge-6502`** (already in `forge`, NMOS variant with decimal mode) drives all three consoles:
  the 2600's 6507, the 7800's 6502C SALLY, and the 5200's 6502C SALLY.
- **`forge-riot`** serves both the 2600 and the 7800.
- **`forge-tia`** serves the 2600's video/sound/inputs and the 7800's audio-only mode.
- **`forge-pokey`** serves both 7800 cartridges (at `$4000` or `$0450`) and the 5200 — and runs at
  `1.79 MHz / 57`, the exact same rational sample rate as `forge-tia`'s `color_clock / 114`
  (~31,399.5 Hz NTSC), so the 7800 mixes TIA and POKEY 1:1 with zero resampling.

## Which sources, and why

| Used | Not used |
|---|---|
| MOS 6532 data sheet, Andrew Towers' *Atari 2600 TIA Hardware Notes*, *Stella Programmer's Guide*, Kevin Horton's cartridge notes, US Patent 4,644,495 (DPC) | the source code of Stella, Gopher2600, Altirra, atari800, ProSystem, A7800, MAME, ares, or any other emulator |
| *Atari 7800 Software Guide*, A78 header specification, *Atari 400/800 Hardware Manual*, *Altirra Hardware Reference Manual* (hardware facts only) | AtariAge's 7800 BIOS disassembly / encryption document and *Altirra Hardware Reference Manual* appendix F.2 (BIOS disassembly) |
| what games do from outside: bank-switch signatures, ROM address references, pictures, and frame hashes | any console maker BIOS bytes, disassemblies, or listings; any game-title lookup database |
| a developer's own 4-port Atari 5200 BIOS dump watched strictly at its boundary through `forge-firmware` | any trace of instructions running inside the original BIOS ROM |

**What cannot be ruled out:** agents learned from a large body of public text before this work
started, and nobody can prove where every idea came from. at00emu is therefore **not called a
clean room** — it is our own implementation, written from public documentation, tests, and boundary
observations.

## How the three consoles were built and tested

### Stage 1: Atari 2600 (859 ROMs)

Each chip was tested in isolation before being wired together:

- **`forge-riot`:** tested that the O(1) multi-cycle `tick(cycles)` matches single-cycle
  `tick_one()` across prescalers, underflow wraps, and `INSTAT` clears.
- **`forge-tia`:** tested playfield reflection, score mode, `HMOVE` extra clocking, `VDELP`/`VDELBL`,
  collisions, and the 2-color-clock write pipeline + 4-clock boundary latch needed by cycle-48
  asymmetric playfield kernels.

Sweeping all 859 No-Intro Atari 2600 ROMs and visually inspecting screenshots of 12 titles caught
four real hardware bugs immediately:

- **NTSC palette phase:** the initial UV start angle put *Pitfall!* in a purple jungle and *River
  Raid* on a brown river. Adjusting the NTSC hue start to `160° - (hue - 1) × 25.7°` matched the
  expected greens, blues, and reds across all inspected titles.
- **Activision DPC (*Pitfall II*) and RIOT power-on state:** the DPC write offsets were shifted by
  `$10` and the display ROM index needed inversion (`2047 - counter`), and *Pitfall II* polls
  `INTIM == 0` on frame 0 in a 14-cycle loop before writing `TIM64T`. Starting RIOT in `T1024T`
  with `timer = 10` let *Pitfall II* boot cleanly while staying within hardware power-on behavior.
- **RIOT post-underflow `/1` wrap (*Miner 2049er*):** *Miner 2049er* (3F mapper) stayed blank for
  two reasons: `3F` snooped `addr <= $3F` instead of `addr == $3F` (catching every TIA write), and
  `forge-riot` did not re-set `timer_irq_flag` on post-underflow `0 -> $FF` wraps during frame-0
  `INSTAT` polling. Fixing both brought *Miner 2049er* right up.
- **Hardware-signature mapper detection:** tightening `E0`, `E7`, `UA`, and `0840` to check
  explicit opcodes and removing `FE` from `Bus::program` (because `read_known` bypassed `fe_armed`
  during `JSR` high-byte fetch in *Activision Decathlon*) dropped retail cartridge jams to **0**
  and raised working pictures to **824 / 859** (the remaining blanks are primarily Starpath
  Supercharger tape images and Kid Vid audio tapes).

#### Keeping the 2600 fast without changing a single frame

Following [optimize](https://github.com/emuforge/harness/blob/main/guides/playbooks/optimize.md),
we saved a baseline `at00emu-dev` binary, added lazy TIA/RIOT/DPC clock batching plus a hoisted
`render_visible_span` and playfield-only fast span in `forge-tia`, and verified with `verify`
(per-frame memory, picture, sound, and savestate hashes) across 10 games. That caught one subtle
difference on *BurgerTime* at frame 60 (Reset): a non-VSYNC safety scanline cap fired slightly
later when TIA clocks were batched. Flushing TIA whenever `pending_tia >= to_cap` restored
**10/10 bit-for-bit identical** runs while cutting *River Raid* (1,000 frames) from **8.22B to
4.24B CPU instructions** (`415 µs -> 224 µs/frame`, ~4,460 FPS).

### Stage 2: Atari 7800 (124 ROMs)

All 124 No-Intro Atari 7800 files in the library are headerless `.bin` images (no `.a78` header),
so `a7800/cart.rs` supports both `.a78` headers and hardware-signature detection for `Flat`,
`SuperGame`, `SuperGame+RAM`, `SuperGame+ROM4000` (144 KB), `Absolute` (64 KB), `Activision`
(128 KB), and POKEY@4000.

Visual inspection of 12 titles (*Joust*, *Galaga*, *Dig Dug*, *Ms. Pac-Man*, *Centipede*, *Food
Fight*, *Robotron: 2084*, *Ballblazer*, *Commando*, *Tower Toppler*, *Double Dragon*, *Xenophobe*)
caught four MARIA and mapper details:

1. `CTRL.4` (`CW`) was inverted (`0` = 1 byte/char, `1` = 2 bytes/char), which had doubled every
   character glyph.
2. Checking `(b1 & 0x40) != 0` alone for 5-byte extended headers misparsed 4-byte headers using
   palettes 2, 3, 6, and 7; requiring `(b1 & 0x1F) == 0 && (b1 & 0x40) != 0` fixed it.
3. MARIA must walk all 243 active NTSC lines (`19..262`) and fire DLI on DLL fetch so end-of-frame
   DLIs at line 240/241 (*Joust*, *Galaga*, *Dig Dug*) fire reliably.
4. Activision 128 KB boards swap the 8 KB halves of their fixed banks, putting the reset vector at
   ROM offset `0x1DFFC` rather than `0x1FFFC`.

Replacing a per-scanline `std::mem::replace` with a borrow-split DMA helper eliminated all heap
allocations inside `run_frame`. The sweep produced pictures on **115+ / 124** titles (including
*Basketbrawl* after its ~2-second fade-in) with **0 retail jams**.

### Stage 3: Atari 5200 and our own 2 KB BIOS (184 ROMs)

The Atari 5200 combines two problems that reinforce each other if not separated: **16 KB 1-chip vs
2-chip cartridge mapping** and **the 2 KB BIOS at `$F800..$FFFF`**.

#### Separating mapper bugs from BIOS bugs

Running `at00emu-dev state --firmware` (behind the off-by-default `firmware` feature) on all 184
ROMs immediately isolated the mapper problem:

- **40 KB *Bounty Bob Strikes Back!*:** its fixed 8 KB bank sits at file offset `32768` (mirrored
  across `$8000..$BFFF`), not `24576`.
- **16 KB 1-chip vs 2-chip detection:** the cartridge window `$4000..$BFFF` has four 8 KB quadrants
  (`Q0=$4000`, `Q1=$6000`, `Q2=$8000`, `Q3=$A000`). Both mappings agree on `Q0` and `Q3`, while
  1-chip pairs `(h0=Q0, h1=Q1)` or `(h0=Q2, h1=Q3)` and 2-chip pairs `(h0=Q1, h1=Q2)`,
  `(h0=Q0, h1=Q2)`, or `(h0=Q1, h1=Q3)`. Scoring `JSR`/`JMP` targets in each 8 KB half with `2×`
  weight for self-quadrant calls and `1×` for cross-half calls cleanly separated every 1-chip and
  2-chip retail cart (*Joust*, *Centipede*, *Defender*, *Dig Dug*, *Astro Chase*, *Buck Rogers*,
  *Frogger II*, *Moon Patrol*, *Star Trek*).

#### Finding the 5200 BIOS ABI at the boundary

With cartridge mapping fixed, `at00emu-dev compare` (using `forge-firmware`) ran across all 184
ROMs against a developer's own 4-port 5200 BIOS dump, logging only boundary crossings and never
any instruction inside the original ROM. Across the entire 184-ROM library, games entered only
**five** BIOS addresses — four retail ABI entry points plus one early prototype splash loop:

| Address | What boundary watching showed | Games that proved it |
|---|---|---|
| `$FC00` | Hardware IRQ vector (`$FFFE`): `JMP ($0200)` in 5 cycles | *River Raid*, *Blue Print*, *Pac-Man*, *Defender* |
| `$FCA2` | Hardware NMI vector (`$FFFA`): `BIT $D40F; STA $D40F; BPL vbi; JMP ($0206); vbi: JMP ($0202)` (15 cycles DLI, 16 cycles VBI; does **not** push `A/X/Y`) | *River Raid* (805/805 exact), *Robotron 2084* (35/35 exact), *Defender* (116/116 exact) |
| `$FCB2` | `XITVBV` (`PLA; TAY; PLA; TAX; PLA; RTI`, 6 bytes) | *Robotron 2084* (21/21 exact), *Congo Bongo* |
| `$FCB8` / `$FCBD` | Default `VVBLKI` (`$0202`) at `$FCB8` pushes `A/X/Y` (5 bytes) and falls straight into `SYSVBV` at `$FCBD`, which increments `RTCLOK`/`ATRACT` and copies the 13 ANTIC/GTIA/POKEY shadow writes in order | *Blue Print* (chains directly into `$FCBD`, 270/270 `visible 0`), *Pac-Man* (94/96 exact + 2 harmless flag diffs) |
| `$FE95..$FEB0` | 28-byte default RAM vector table (`$0200..$021B`), pointing to **our own** routines | *Pitfall!*, *K-Razy Shoot-Out*, *A.E.* copy `$FE95,X` into `$0200,X` after diagnostic boot |

Three more boundary findings closed the remaining gaps:

1. **Diagnostic fast boot (`$BFFD == $FF`):** `handoff` on *Pitfall!* and *K-Razy Shoot-Out* showed
   a 21-cycle jump to `($BFFE)` with zero RAM or hardware writes.
2. **Clean `$2000` Display List and `SDMCTL = $22`:** *Countermeasure* relies on `SDMCTL ($07) =
   $22` from the BIOS, while leaving `SDLST ($05/$06) = $0000` caused ANTIC to execute zero-page
   RAM as a Display List in *Defender* (rendering random BIOS font letters and spurious DLIs).
   Writing a 4-byte blank Display List (`$70, $41, $00, $20` = 8 blank lines + `JVB $2000`) at
   `$2000` fixed both without cloning Atari's splash screen.
3. **Keypad continuation (`$0208 -> $020A`):** `compare` on *Pac-Man* and *Defender* with Start
   pressed showed the default `VKEYBD` translates `(KBCODE >> 1) & $0F` to the Atari 5200 logical
   key code in `A` and dispatches to `($020A)` (`VKEYCNT`). With that in place, pressing Start
   launched both *Pac-Man* and *Defender* cleanly into gameplay.

Visual inspection of 12 screenshots (*Pac-Man*, *Centipede*, *Joust*, *Defender*, *River Raid*,
*Pitfall!*, *Robotron: 2084*, *Galaxian*, *Space Invaders*, *Super Breakout*, *Ballblazer*,
*Missile Command*) also caught DLI timing on `WSYNC`: releasing `WSYNC` at cycle 104 (HBLANK of
the current scanline) instead of cycle 114 let DLI color and `CHBASE` writes take effect before
the next scanline rendered, fixing clipped text rows in *Pac-Man* and a stray DLI line in
*Robotron: 2084*.

A pre-launch playtest of 10 classics across all three consoles caught one more Atari 5200 hardware
detail: *Centipede* and *Missile Command* could only move vertically at first because both probe
for a Trak-Ball by reading `POT0` with GTIA `CONSOL` bit 2 = `0` (expecting `228`/`$E4` when a
standard joystick's pot power is switched off). Gating POKEY's pot targets on `CONSOL.2` and
wiring `forge-app`'s analog stick axes (`Console::axes`) fixed both titles immediately.

Full details of every BIOS observation are kept in [Atari 5200 BIOS replacement](hw/bios5200.md).

## Determinism and speed checks

Before committing, ten games spanning all three consoles were verified with `at00emu-dev` for speed
(`run`), mid-run savestate roundtrip determinism (`reload`), and `--headless` RAM+audio invariance
(`core`):

| Console | Game | Frame time | Headless | `reload` | `--headless` invariance |
|---|---|---:|---:|---|---|
| Atari 2600 | *River Raid* | 223.9 µs (~4,467 FPS) | 199.1 µs | OK | OK |
| Atari 2600 | *Pitfall II* (DPC) | 269.4 µs (~3,712 FPS) | 255.3 µs | OK | OK |
| Atari 2600 | *Solaris* | 215.5 µs (~4,641 FPS) | 208.1 µs | OK | OK |
| Atari 7800 | *Joust* | 254.0 µs (~3,937 FPS) | 200.9 µs | OK | OK |
| Atari 7800 | *Ballblazer* (POKEY) | 438.8 µs (~2,279 FPS) | 406.1 µs | OK | OK |
| Atari 7800 | *Double Dragon* | 320.4 µs (~3,121 FPS) | 222.1 µs | OK | OK |
| Atari 5200 | *Pac-Man* | 341.3 µs (~2,930 FPS) | 317.5 µs | OK | OK |
| Atari 5200 | *Pitfall!* | 328.7 µs (~3,043 FPS) | 304.3 µs | OK | OK |
| Atari 5200 | *Ballblazer* | 487.6 µs (~2,051 FPS) | 426.1 µs | OK | OK |
| Atari 5200 | *River Raid* | 371.4 µs (~2,693 FPS) | 323.5 µs | OK | OK |

## What it can show, and what it cannot

- **Library counts measure boot and picture output, not playability.** Showing a title screen or
  moving sprites in unattended runs does not mean a game can be played to its end, nor that its
  sound is right.
- **No hardware measurements were taken on real consoles.** `forge-6502` is tested against
  SingleStepTests, and `forge-tia`, `forge-riot`, and `forge-pokey` are tested against documented
  chip rules and games, but edge-case bus timings (such as mid-scanline TIA register writes or
  exact MARIA DMA cycle steals) have not been measured on real Atari hardware.
- **What no 5200 game called is not in our BIOS.** Boundary watching only exercises the paths
  games take in the tested frames; games that depend on attract-mode color cycling (`ATRACT` bit 7)
  or unexercised serial/timer IRQ vectors may still show differences.
- **Known remaining gaps:** *Bounty Bob Strikes Back!* (5200) leaves its Display List at `$2000`
  in unattended runs; *Midnight Mutants* and *Motor Psycho (Europe)* (7800) stay blank; Starpath
  Supercharger, ARM7TDMI homebrew carts (`DPC+`/`CDF`/`CDFJ`), paddles, and full 12-key 5200
  keypad bindings in the standalone UI are not wired yet.

## How to check it, or do it again

1. Run `./tools/check.sh` to check formatting, Clippy (`-D warnings`), unit tests across all three
   consoles (`at00emu-core` and `at00emu-lab`), license policy (`cargo-deny`), and documentation
   links (`forge-docs check .`).
2. Run `at00emu-dev` (`run`, `reload`, `core`, `verify`, `shot`, `wav`) on your own games.
3. If you own an Atari 5200 BIOS dump, build `at00emu-dev` with `--features firmware` and run
   `compare` or `handoff` to independently repeat every boundary observation in
   [hw/bios5200.md](hw/bios5200.md).
