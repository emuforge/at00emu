# Atari 2600, 7800 and 5200 games

at00emu is an Atari 2600, 7800 and 5200 emulator in Rust, written from scratch under MPL-2.0.
In unattended developer runs of the owner's No-Intro libraries, **824 of 859** Atari 2600 ROMs,
**115 of 124** Atari 7800 ROMs, and **172 of 184** Atari 5200 ROMs (with our own 2 KB BIOS)
produced pictures with **0 retail jams**. **This does not say that they can be played to the end:**
nobody has played a game to its end yet. at00emu opens `.a26`, `.a52`, `.a78`, `.bin`, and `.rom`
files, including inside `.zip` archives. See [Status](status.md) and
[How it was made](how-it-was-made.md).

## Where it comes from

at00emu is our own implementation, written from public hardware documentation, tests, and boundary
observations — not a port of any other Atari emulator. It builds on emuforge's shared `forge-6502`,
`forge-riot`, `forge-tia`, and `forge-pokey` crates. [The credits](../ATTRIBUTION.md) name the
people whose hardware research all of this rests on, with our thanks.

## What we added

- **Atari 2600:** bus-cycle-exact 6507, `forge-tia` (asymmetric playfield 2-clock write pipeline,
  hardware `HMOVE` extra clocking, 15 collision latches, 2-channel polynomial audio, NTSC/PAL
  palettes), `forge-riot` (O(1) batch-tick interval timer), and hardware-signature detection for
  20 cartridge mappers including SARA Superchip RAM and Activision DPC (*Pitfall II*).
- **Atari 7800:** 6502C SALLY with MARIA DMA cycle stealing, all six MARIA display modes (`160A`,
  `160B`, `320A`, `320B`, `320C`, `320D`), 4-byte and 5-byte extended headers, indirect character
  mode, Kangaroo mode, Holey DMA, `.a78` and headerless `.bin` board detection (`Flat`,
  `SuperGame`, `SuperGame+RAM`, `SuperGame+ROM4000`, `Absolute`, `Activision`), and 1:1 TIA +
  POKEY audio mixing.
- **Atari 5200:** 6502C SALLY, all 14 ANTIC modes (`HSCROL`/`VSCROL`, P/M DMA, DLIs with cycle-104
  `WSYNC` release), GTIA (priorities, multicolor players, modes 9/10/11, 16 collision latches),
  shared `forge-pokey`, 4K–40K cartridges (including 16K 1-chip/2-chip quadrant detection and
  *Bounty Bob Strikes Back!*), and our own 2 KB BIOS replacement + 8×8 font verified at the
  boundary via `forge-firmware` ([hw/bios5200.md](hw/bios5200.md)).
- **Shared apps and tooling:** standalone app (`forge-app`), libretro core (`forge-libretro`),
  compatibility lab (`forge-sweep`), and developer runner (`at00emu-dev`) running 2,050–4,640 FPS
  across all three consoles with verified savestate determinism and `--headless` invariance.
