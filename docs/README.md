# at00emu

at00emu is an Atari 2600, 7800, and 5200 emulator core written in pure Rust. It opens cartridge
images directly, and includes our own 2 KB Atari 5200 BIOS replacement and Atari 7800 post-BIOS
handoff initialization so no console ROM dump is required.

These pages are built from the `docs/` folder of [the repository](https://github.com/emuforge/at00emu)
at `main`. Per-game test results live in the
[compatibility database](https://emuforge.org/emulators/at00emu/compatibility/), never in these pages.

## Using and building

- **[Using at00emu](using.md)**: running games, controls, menu settings, extras, savestates, and platform notes.
- **[Status](status.md)**: what subsystems and apps are implemented, commandments remaining, and known gaps.
- **[Features](features.md)**: emuforge base features, Atari 2600/7800/5200 hardware coverage, and optional extras.
- **[Development](development.md)**: building, `tools/check.sh`, tests, `at00emu-dev`, `at00emu-lab`, and firmware boundary checks.
- **[Releasing](releasing.md)**: CI workflows, published artifacts for each platform, and local release builds.
- **[Releases](releases.md)**: versioned release notes starting from the `0.1.0` alpha baseline.

## Design

- **[Architecture](architecture.md)**: crates, clocks, memory maps, subsystem interactions, lazy batching, and walkthroughs.
- **[Savestates](savestates.md)**: `forge-state` file envelope and ordered section tables for Atari 2600, 7800, and 5200.
- **[Performance](performance.md)**: bit-exact cartridge, POKEY, MARIA, and ANTIC/GTIA optimizations and measured A/B timings.
- **[How it was made](how-it-was-made.md)**: owner decisions, agent work, staged build history, and verification caveats.

## Hardware and formats

- **[The hardware](hw/README.md)**: system map linking [TIA](hw/tia.md), [RIOT (MOS 6532)](hw/riot.md),
  [POKEY](hw/pokey.md), [MARIA](hw/maria.md), [ANTIC and GTIA](hw/antic-gtia.md), our
  [Atari 5200 BIOS replacement](hw/bios5200.md), and [Cartridges and mappers](hw/cartridges.md).

at00emu is our own implementation written from public hardware documentation, tests, and boundary
observations under the Mozilla Public License 2.0 (`MPL-2.0`). Full credits are in
[Attribution](../ATTRIBUTION.md). No game or console maker ROM data is included.
