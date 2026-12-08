# Development

## Checks

Run all checks locally (the same checks CI runs):

```sh
./tools/check.sh
```

## Developer runner (`at00emu-dev`)

`at00emu-dev` runs games without a window for debugging, screenshots, audio capture, savestate
determinism checks, and `forge/tools/builds.py` comparisons:

```sh
cargo run --release -p at00emu-dev -- info GAME.zip
cargo run --release -p at00emu-dev -- run GAME.zip --frames 600
cargo run --release -p at00emu-dev -- shot GAME.zip --at 120,300 --out /tmp/shot
cargo run --release -p at00emu-dev -- reload GAME.zip --frames 300
cargo run --release -p at00emu-dev -- verify GAME.zip --frames 600 --out /tmp/v.bin
cargo run --release -p at00emu-dev -- core GAME.zip --frames 600 --headless --out /tmp/c.bin
```

### Watching the original BIOS (5200)

The `firmware` Cargo feature of `at00emu-dev` is off by default and never included in published
builds or measured runs (`run`, `verify`, and `core` refuse `--firmware`). When verifying our
Atari 5200 BIOS replacement, it runs a developer's own console dump at its boundary through
`forge-firmware` (`guides/firmware.md`):

```sh
cargo run --release -p at00emu-dev --features firmware -- compare GAME.zip --firmware /path/to/5200bios.a52 --frames 320
cargo run --release -p at00emu-dev --features firmware -- handoff GAME.zip --firmware /path/to/5200bios.a52
```

Results and compatibility reports never come from a `--firmware` run.
