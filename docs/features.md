# Features

What the base and hardware cover, and what is planned.

## The base

| Feature | State |
|---|---|
| Standalone app (`forge-app`), menu, savestate slots, screenshots, sound, gamepads | Done (2600, 7800, 5200) |
| Libretro core (`apps/at00emu-libretro`) | Done |
| Compatibility lab (`apps/at00emu-lab`) | Done |
| Developer verifier, benchmark runner, and `forge-firmware` watcher (`apps/at00emu-dev`) | Done |
| Fast forward | Done (`forge-app`) |
| Rewind | Planned (shared in `forge`) |

## Console hardware

| Hardware | State |
|---|---|
| Atari 2600 (6507, TIA, RIOT, NTSC/PAL, joysticks, console switches) | Done |
| Atari 2600 classic retail mappers + SARA Superchip + Activision DPC | Done |
| Atari 7800 (6502C SALLY, MARIA, TIA audio, RIOT, POKEY, A78/headerless mappers) | Done |
| Atari 5200 (6502C SALLY, ANTIC, GTIA, POKEY, our own 2 KB BIOS + font) | Done |
| Atari 2600 paddles, keypads, driving controllers, SaveKey/AtariVox | Planned |
| Atari 2600 Starpath Supercharger and ARM7TDMI (`DPC+`/`CDF`/`CDFJ`) | Planned |
| Atari 5200 full numeric keypad (`0–9`, `*`, `#`) bindings in standalone UI | Planned |
