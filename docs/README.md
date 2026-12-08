# at00emu

An Atari 2600, 7800 and 5200 emulator core in Rust, part of [emuforge](https://emuforge.org). These
pages are for people who build it and work on it, and for those who want to know how the consoles
work.

**About at00emu**

- [Status](status.md): what works today
- [Features](features.md): the base and each console's hardware, and what is there
- [How it was made](how-it-was-made.md): how agents and a person wrote it from scratch from public
  documents, tests, and boundary observations, and what that can show
- [Development](development.md): how to build, check and test it

**How it works**

- [Architecture](architecture.md): its parts, their clocks, how a cycle and a frame go, how the
  parts talk to each other, and what runs late
- [The hardware](hw/README.md): a page for each part of the three consoles
  - [TIA](hw/tia.md), [RIOT (6532)](hw/riot.md), and [POKEY](hw/pokey.md)
  - [MARIA (Atari 7800)](hw/maria.md)
  - [ANTIC and GTIA (Atari 5200)](hw/antic-gtia.md)
  - [Atari 5200 BIOS replacement](hw/bios5200.md)
  - [Cartridges and mappers](hw/cartridges.md)
