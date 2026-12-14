# The hardware

How the Atari 2600, 7800, and 5200 hardware and cartridge formats work, and how at00emu models
them in pure Rust. Each page documents register and memory maps, timing walkthroughs, public
sources, and known gaps or approximations.

## Hardware map

```text
  Atari 2600 (VCS)                  Atari 7800 (ProSystem)            Atari 5200 (SuperSystem)
  +---------------------------+     +---------------------------+     +---------------------------+
  | MOS 6507 (1.19 MHz, 13b)  |     | 6502C SALLY (1.79/1.19)   |     | 6502C SALLY (1.79 MHz)    |
  | [forge-6502]              |     | [forge-6502]              |     | [forge-6502]              |
  +-----+---------+-----------+     +----+------+-------+-------+     +----+------+-------+-------+
        |         |                      |      |       |                  |      |       |
  +-----+---+ +---+-----+           +----+--+ +-+----+ ++------+      +----+--+ +-+----+ ++------+
  | TIA     | | RIOT    |           | MARIA | | TIA  | | RIOT  |      | ANTIC | | GTIA | | POKEY |
  | [tia]   | | [riot]  |           | [maria] | audio| | [riot]|      |[antic-| |[gtia]| |[pokey]|
  +---------+ +---------+           +-------+ +------+ +-------+      | gtia] | +------+ +-------+
        |                                |       |                    +-------+              |
  +-----+---------------------+     +----+-------+--------------+     +----------------------+---+
  | 2600 Carts (20 schemes)   |     | 4 KB RAM + 7800 Carts     |     | 16 KB RAM + 5200 Carts   |
  | [cartridges.md]           |     | + optional POKEY [pokey]  |     | + 2 KB BIOS [bios5200]   |
  +---------------------------+     +---------------------------+     +--------------------------+
```

## Subsystems

- **[TIA (Television Interface Adapter)](tia.md):** 2600 video, horizontal phase counters,
  `HMOVE`, 15 collision latches, 2-channel polynomial audio (shared with 7800), fire/paddle inputs,
  and NTSC/PAL/SECAM palettes (`forge-tia`).
- **[RIOT (MOS 6532)](riot.md):** 128 B static RAM, `SWCHA`/`SWCHB` I/O ports, PA7 edge detect,
  and O(1) batch-tick interval timer (`forge-riot`, shared by 2600 and 7800).
- **[POKEY (C012294)](pokey.md):** 4-channel audio, timers, `RANDOM` LFSR, 8 analog pots, and
  keypad scanner (`forge-pokey`, shared by 7800 carts/XM and 5200).
- **[MARIA (Atari 7800 video)](maria.md):** 7.16 MHz display-list processor, DLL/DL headers,
  all six display modes (`160A`..`320D`), indirect characters, Kangaroo mode, Holey DMA, and DLI
  NMIs (`a7800/maria.rs`).
- **[ANTIC and GTIA (Atari 5200 video)](antic-gtia.md):** 14 ANTIC modes, Display Lists,
  scrolling, P/M DMA, cycle-104 `WSYNC`, GTIA priority/multicolor/modes 9..11, collisions, and
  `CONSOL.2` pot power gating (`a5200/antic.rs`, `a5200/gtia.rs`).
- **[Atari 5200 BIOS replacement](bios5200.md):** our own 2 KB BIOS and 8x8 font at
  `$F800..$FFFF`, boundary-verified via `forge-firmware` (`a5200/bios.rs`).
- **[Cartridges and mappers](cartridges.md):** Atari 2600 (20 schemes + Activision DPC), Atari
  7800 (`.a78` and headerless boards), Atari 5200 (`4K`..`40K`), and SHA-1 title identity.
