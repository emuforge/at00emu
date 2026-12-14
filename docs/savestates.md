# Savestates

at00emu supports deterministic full-console savestates for the Atari 2600, 7800, and 5200 through
`Console::save_state` and `Console::load_state` (`crates/at00emu-core/src/lib.rs`). The standalone
app provides ten slots per game (`F2` save, `F4` load, `F6`/`F7` select slot) with thumbnail
pictures and `--state N|FILE` startup loading.

## File envelope and encoding

All state serialization uses forge's `forge-state` crate (`StateIo` and `Stateful`): values are
little-endian and unpadded, sequences carry their length, and every section is framed by a
4-byte ASCII tag, a version number, and a byte length.

- **Raw core state (`Console::save_state` / libretro / Wasm):** returns the uncompressed
  `StateIo` section stream directly.
- **Standalone `.state` slot files (`forge-app`):** wrapped by `forge_state::pack` with the
  8-byte magic `EMUFORG\x01`, followed by a `FILE` (v1) header section containing the emulator
  name (`"at00emu"`), the game's SHA-1 ID, and a 64-bit FNV-1a integrity checksum of the core
  state payload. `forge_state::unpack` rejects files belonging to another emulator, another game,
  or damaged bytes before calling `Console::load_state`.

## Ordered sections

Each console wraps its complete machine state inside a top-level console section, so a savestate
from one Atari console (e.g. 2600) is rejected cleanly if loaded into another (e.g. 7800 or 5200).

### Atari 2600 (outer section `AT26`, v1)

| Order | Tag | Version | Owning crate | Contents |
|---|---|---|---|---|
| 0 | `AT26` | 1 | `at00emu-core` | Outer container for Atari 2600; also stores trailing `data_bus` (`u8`) after child sections |
| 1 | `6502` | 1 | `forge-6502` | MOS 6507 registers (`A`, `X`, `Y`, `SP`, `PC`, `P`), cycle/opcode state, interrupt latches |
| 2 | `TIA ` | 1 | `forge-tia` | Scanline/color-clock counters, `WSYNC`, playfield/player/missile/ball registers and counters, `HMOVE` state, collision latches, 2-channel audio LFSRs/dividers, paddle/fire latches |
| 3 | `RIOT` | 1 | `forge-riot` | 128 B RAM, `PORTA`/`PORTB` latches and DDRs, PA7 edge detect, interval timer counter/prescaler/IRQ flag |
| 4 | `C260` | 1 | `at00emu-core` | Active bank registers, on-cartridge RAM (SARA / CV / E7 / FA / 3E), `FE` snoop state |
| 5 | `DPC ` | 1 | `at00emu-core` | Nested inside `C260` only for Activision DPC cartridges: 8 data fetchers, LFSR RNG, 3-voice music counters |

### Atari 7800 (outer section `AT78`, v1)

| Order | Tag | Version | Owning crate | Contents |
|---|---|---|---|---|
| 0 | `AT78` | 1 | `at00emu-core` | Outer container for Atari 7800; also stores 4 KB main RAM (between `RIOT` and `C780`) plus `inptctrl`, `line_clocks`, and `data_bus` |
| 1 | `6502` | 1 | `forge-6502` | 6502C SALLY registers and cycle state |
| 2 | `MARI` | 1 | `at00emu-core` | MARIA registers (`BACKGRND`, `CTRL`, `DPPH`/`DPPL`, `CHBASE`, `OFFSET`), 8x3 palettes, scanline/DLL cursor, `WSYNC` and `nmi_pending` flags |
| 3 | `TIA ` | 1 | `forge-tia` | TIA audio and fire-input state |
| 4 | `RIOT` | 1 | `forge-riot` | 128 B RIOT RAM, ports, and interval timer |
| 5 | `C780` | 1 | `at00emu-core` | Active bank register, optional 16 KB SuperGame RAM |
| 6 | `POKY` | 1 | `forge-pokey` | Nested inside `C780` when a cartridge or XM POKEY is present: 4 audio channels, `AUDCTL`, `IRQEN`/`IRQST`, `SKCTL`/`SKSTAT`, polynomial counters, pots, keypad state |

### Atari 5200 (outer section `AT52`, v1)

| Order | Tag | Version | Owning crate | Contents |
|---|---|---|---|---|
| 0 | `AT52` | 1 | `at00emu-core` | Outer container for Atari 5200; also stores 16 KB main DRAM (between `POKY` and `C520`) plus `line_cycles` and `pot_live` |
| 1 | `6502` | 1 | `forge-6502` | 6502C SALLY registers and cycle state |
| 2 | `ANTI` | 1 | `at00emu-core` | ANTIC registers (`DMACTL`, `CHACTL`, `DLIST`, `HSCROL`, `VSCROL`, `PMBASE`, `CHBASE`, `NMIEN`, `NMIST`), scanline/display-list state, `WSYNC` and `nmi_pending` flags |
| 3 | `GTIA` | 1 | `at00emu-core` | Player/missile positions/sizes/graphics, playfield/PM color registers, `PRIOR`, `GRACTL`, `CONSOL`, 16 collision latches, trigger latches |
| 4 | `POKY` | 1 | `forge-pokey` | 4 audio channels, timers, `RANDOM` LFSR, 8 analog pot counters, keypad scanner state |
| 5 | `C520` | 1 | `at00emu-core` | Active bank registers (`40K-BBSB` switchable 4 KB banks) |

## Save and load protocol

1. **Flush before save:** Every console flushes all lazily batched chip clocks (`flush_all` on
   2600, `flush_chips` on 7800, `flush_pokey` on 5200) before serializing any section so saved
   state never depends on internal batching boundaries.
2. **Transactional load:** `load_state` clones the current console, loads the byte stream into the
   clone, resets all `pending_*` lazy batch accumulators to `0`, and checks `io.failed()`. Only if
   every section succeeds does the clone replace live state; any malformed, truncated, or
   wrong-console state leaves the running game untouched.
3. **App filter reset:** After a successful load in `apps/at00emu`, temporal post-processing
   filters (`phosphor`, `ntsc`) and the on-screen keypad overlay state are reset so stale frames
   from before the load do not bleed into the restored scene.

## Versioning and testing

- Adding new fields to any section bumps that section's version number and appends the new fields
  at the end while retaining read compatibility for earlier versions.
- `at00emu-core` unit tests verify full save/load roundtrips on all three consoles, and
  `at00emu-dev reload GAME --frames N` verifies bit-for-bit determinism across a mid-run save and
  reload on real cartridges.

## Limitations

- Standalone app settings (such as palette preset, phosphor mode, overscan crop, or controller
  port mode) are not stored in the savestate; only console hardware state is saved.
- Explicit per-section byte-layout snapshot tests (`the_saved_layout_of_...`) are planned for a
  future pass (tracked in [Status](status.md)).
