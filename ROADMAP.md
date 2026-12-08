# Roadmap

at00emu is built in stages, sharing chips in `forge`:

1. **Atari 2600 (VCS)** — *Done:* MOS 6507 (`forge-6502`), TIA (`forge-tia`), MOS 6532 RIOT
   (`forge-riot`), 20 classic retail cartridge mappers (including SARA Superchip and Activision DPC),
   standalone app, libretro core, compatibility lab, and verified performance optimization.
2. **Atari 7800 (ProSystem)** — *Done:* 6502C SALLY (`/HALT` DMA), MARIA display-list processor
   (all 6 display modes, 4/5-byte headers, indirect characters, Holey DMA, NTSC/PAL), POKEY
   (`forge-pokey`), A78 and headerless `.bin` mappers (`Flat`, `SuperGame`, `SuperGame+RAM`,
   `SuperGame+ROM4000`, `Absolute`, `Activision`).
3. **Atari 5200 (SuperSystem)** — *Done:* 6502C SALLY, ANTIC (all 14 modes, `HSCROL`/`VSCROL`,
   P/M DMA, DLIs), GTIA (priorities, modes 9/10/11, collisions), POKEY (`forge-pokey`), analog
   sticks and Start/Pause/Reset keypad, and our own 2 KB BIOS replacement + 8×8 font verified at
   the boundary via `forge-firmware`.
4. **Remaining polish and add-on hardware** — Starpath Supercharger, ARM7TDMI carts
   (`DPC+`/`CDF`/`CDFJ` via `forge-arm7tdmi`), Atari 7800 2600-mode switching, paddles, driving
   controllers, full 12-key Atari 5200 keypad bindings in the standalone UI, SaveKey/AtariVox,
   and *Bounty Bob Strikes Back!* display list startup.
