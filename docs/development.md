# Development

How to build, check, run headless tools, sweep collections, and verify the Atari 5200 BIOS
replacement locally.

## Prerequisites and checks

at00emu targets Rust `1.90` (edition 2024). To run the same checks as CI locally (requires
`cargo-deny` and `forge-docs`):

```sh
./tools/check.sh
```

You can also run individual stages (`format`, `clippy`, `tests`, `bins`, `licenses`, `markdown`):

```sh
./tools/check.sh format clippy tests bins
./tools/check.sh markdown
```

To build Rustdoc locally:

```sh
cargo doc --workspace --no-deps --open
```

## Building and running apps

### Standalone app (`apps/at00emu`)

```sh
cargo run --release -p at00emu -- path/to/game.a26
```

Start with no arguments to open the native file picker.

### Libretro and `forge-c` dynamic library (`apps/at00emu-libretro`)

```sh
cargo build --release -p at00emu-libretro
```

Produces `target/release/libat00emu_libretro.so` (Linux), `.dylib` (macOS), or
`at00emu_libretro.dll` (Windows), exporting both `retro_*` and `emuforge_*` symbols.

### WebAssembly core (`apps/at00emu-wasm`)

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown -p at00emu-wasm
```

## Developer runner (`at00emu-dev`)

`at00emu-dev` runs games without a window for debugging, screenshots, audio capture, savestate
determinism checks, and `forge/tools/builds.py` comparisons:

```sh
cargo run --release -p at00emu-dev -- info GAME.zip
cargo run --release -p at00emu-dev -- run GAME.zip --frames 600
cargo run --release -p at00emu-dev -- shot GAME.zip --at 120,300 --out /tmp/shot
cargo run --release -p at00emu-dev -- wav GAME.zip --frames 300 --out /tmp/audio.wav
cargo run --release -p at00emu-dev -- reload GAME.zip --frames 300
cargo run --release -p at00emu-dev -- verify GAME.zip --frames 600 --out /tmp/v.bin
cargo run --release -p at00emu-dev -- core GAME.zip --frames 600 --headless --out /tmp/c.bin
```

Supported flags:

| Flag | Effect |
|---|---|
| `--frames N` | Number of frames to run (default `600`) |
| `--out PATH` | Output file path or prefix (`shot` writes `<out>-N.ppm`) |
| `--at A,B,...` | Comma-separated frame indices for `shot` |
| `--hold F:NAMES` | Hold controls from frame `F` (or `F-G`): `up`, `down`, `left`, `right`, `fire`, `fire2`, `reset`, `select` (semicolon-separated spans) |
| `--pal` / `--ntsc` | Force PAL or NTSC video timing |
| `--system 2600\|5200\|7800` | Force console system selection |
| `--headless` | Skip framebuffer pixel writes (for `core` invariance and timing checks) |

### Watching an original BIOS at the boundary (`--features firmware`)

The `firmware` Cargo feature of `at00emu-dev` is off by default and never included in published
builds or measured runs (`run`, `verify`, and `core` refuse `--firmware`). When verifying our
Atari 5200 BIOS replacement (or checking Atari 7800 post-BIOS handoff), it runs a developer's own
console dump strictly at its call boundary through `forge-firmware`
([guides/firmware.md](https://github.com/emuforge/harness/blob/main/guides/firmware.md)):

```sh
cargo run --release -p at00emu-dev --features firmware -- compare GAME.zip --firmware /path/to/5200bios.a52 --frames 320
cargo run --release -p at00emu-dev --features firmware -- handoff GAME.zip --firmware /path/to/5200bios.a52
```

Results and compatibility reports never come from a `--firmware` run.

## Compatibility lab (`at00emu-lab`)

`at00emu-lab` runs unattended sweeps over a local game folder using `forge-sweep` and writes
screenshots and JSON results for the compatibility database:

```sh
cargo run --release -p at00emu-lab -- sweep /path/to/roms --out /tmp/at00emu-sweep
```

## External test suites

`forge-6502` is verified against the MIT-licensed `SingleStepTests/nes6502` test suite (in the
`forge` repository). All `at00emu-core` chip, mapper, BIOS, and savestate roundtrip tests run
with `cargo test --workspace --locked` without requiring any proprietary ROM files.
