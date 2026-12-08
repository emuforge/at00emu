# Attribution

at00emu is **our own implementation, written from public documentation, tests, and boundary
observations**, under MPL-2.0. It is not called a clean room: agents wrote it, and what they
learned in their training cannot be ruled out. It is not ported from any other Atari emulator's
source code.

## Sources used (facts only)

- **MOS Technology**, *MCS6532 RAM-I/O-Timer (RIOT)* data sheet (1976): `forge-riot`.
- **Andrew Towers**, *Atari 2600 TIA Hardware Notes* (derived from the TIA schematics): horizontal
  counters, HBLANK, HMOVE extra clocking, player/missile reset delays, vertical delay latches, and
  collision matrix in `forge-tia`.
- **Steve Wright**, *Stella Programmer's Guide* (1979): Atari 2600 memory map, TIA register layout,
  audio control modes, and RIOT timer intervals (facts only).
- **Kevin Horton**, *Atari 2600 Cartridge Information*: bank-switching hotspots and on-cartridge
  RAM layouts (facts only).
- **David Crane**, US Patent 4,644,495 (*Video Game Cartridge with Display Processor Chip*):
  Activision DPC data fetchers, LFSR, and 3-voice music synthesizer.
- **Atari 7800 Software Guide** (8bitdev wiki) and the **A78 header specification (v3/v4)**:
  MARIA registers, Display List List / Display List headers, Holey DMA, six display modes, and
  Atari 7800 cartridge boards.
- **Atari 400/800 Hardware Manual** (1982) and **Avery Lee**, *Altirra Hardware Reference Manual*
  (POKEY, ANTIC, and GTIA chapters, hardware facts only — never appendix F.2): `forge-pokey`,
  ANTIC, and GTIA.
- **Atari 5200 BIOS replacement (`a5200/bios.rs`):** Written in Rust source from public Atari 5200
  memory/vector maps, game ROM references, and boundary watching of a developer's own 4-port Atari
  5200 BIOS dump via `forge-firmware` (`docs/hw/bios5200.md`). Never disassembled; no original BIOS
  bytes are in the repository.
- **NESdev Wiki**, **John West & Marko Mäkelä** (*64doc*), **Bruce Clark** (*Decimal Mode*), and
  **SingleStepTests `nes6502`** (MIT, Thomas Harte and others): via `forge-6502`.

## What was not used

- The source code of Stella, Gopher2600, Altirra, atari800, ProSystem, A7800, MAME, ares, or any
  other Atari emulator.
- Console maker ROM bytes, disassemblies, or listings (including AtariAge's 7800 BIOS disassembly /
  encryption document and Altirra Hardware Reference Manual appendix F.2).

## Others

- This software is based in part on the work of the Independent JPEG Group (through the
  `jpeg-encoder` crate, which writes screenshots).
