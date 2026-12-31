# Using at00emu

How to run games, configure controls and settings, manage savestates, and use at00emu across
supported platforms.

## Starting a game

at00emu opens Atari 2600, 7800, and 5200 cartridge images in `.a26`, `.a52`, `.a78`, `.bin`, or
`.rom` format, directly or inside `.zip` archives. No BIOS file is required: Atari 5200 games boot
with at00emu's built-in 2 KB BIOS replacement, and Atari 7800 games start directly in post-BIOS
MARIA mode.

System detection (`System = Auto`) inspects, in order:
1. A 128-byte `ATARI7800` `.a78` header (Atari 7800).
2. The file extension (`.a78`, `.a52`, `.a26`) or `7800` / `5200` in the path name.
3. Unambiguous cartridge sizes (`40 KB` -> Atari 5200; `48 KB`, `128 KB`, `144 KB` -> Atari 7800).
4. The Atari 7800 MARIA footer at `$FFF8/$FFF9` for headerless 16 KB, 32 KB, and 64 KB ROMs.
5. Otherwise defaults to Atari 2600.

You can override auto-detection from the menu (**System**) when loading ambiguous `.bin` files.

- **Graphical picker:** start `at00emu` with no arguments (from your desktop menu, Finder/Dock on
  macOS, or the app icon on Android/iOS) to open a native file picker.
- **Command line:**

```sh
at00emu path/to/game.a26 [options]
```

Common command-line options (shared across `forge-app` emulators):

| Option | Effect |
|---|---|
| `--data-dir DIR` | Override the data folder (settings, controls, states, screenshots) |
| `--fullscreen` | Start in fullscreen and save the setting |
| `--volume N` | Set output volume (`0` to `100`) for this run |
| `--state N\|FILE` | Start directly from savestate slot `0`..`9` or a `.state` file |
| `--log LEVEL` | Log verbosity: `off`, `error`, `warn`, `info` (default), `debug`, `trace` |
| `--frames N` | Exit after `N` frames (for automated runs) |
| `--screenshot-at N` | Save a screenshot at frame `N` |
| `--screenshot-dir DIR` | Directory for screenshots (default: `screenshots/` in the data folder) |
| `--control[=PATH]` | Open a local Unix control socket alongside the window |
| `--core` | Run front-end core mode over stdin/stdout |
| `--install-desktop` | Install the Linux desktop entry and icon in `~/.local/share` |
| `--install-libretro DIR` | Copy the bundled libretro core and `.info` file into `DIR` |
| `--version`, `--help` | Print build version/commit or command-line help |

## Controls

Up to two players are supported on gamepads through `forge-app` (`gilrs` on desktop), with the
keyboard playing port 1. All bindings can be customized from the menu's **Controls** page and are
saved to `controls.txt`.

### Emulator hotkeys

| Key / Input | Action |
|---|---|
| `F1`, `Escape`, or gamepad Guide button | Open or close the menu (pauses the game) |
| `F2` / `F4` | Save / load state in the current slot |
| `F6` / `F7` | Previous / next savestate slot (`0` to `9`) |
| `Tab` (hold) | Fast forward |
| `F11`, `Alt+Enter`, or double-click | Toggle fullscreen |
| `F12` | Save a JPEG screenshot |

### Default controller mapping

| Gamepad (by position) | Action in at00emu | Atari 2600 / 7800 | Atari 5200 |
|---|---|---|---|
| D-pad / Left stick | `up`, `down`, `left`, `right` | Joystick directions | Analog stick (or D-pad fallback) |
| South button | `fire` | Primary Fire (2600 Fire / 7800 Button 1) | Bottom Fire (`TRIG0`/`TRIG1`) |
| East button | `fire 2` | Secondary Fire (7800 ProLine Button 2) | Secondary Fire |
| Start | `reset` | Console Game Reset switch | 5200 Start key (`KBCODE $18`) |
| Select | `select` | Console Game Select switch | 5200 Pause key (`KBCODE $10`) |
| `L2` (hold) | `keypad` | On-screen 3x5 keypad overlay (2600) | On-screen 5200 keypad (`0`..`9`, `*`, `#`, Start, Pause, Reset) |

### Special controllers and overlays

- **Atari 5200 analog stick:** reads the gamepad's left analog stick with a circular deadzone
  configured by **5200 Stick Deadzone** (`0%` to `35%`, default `15%`), mapped onto POKEY pot
  values `16..=212` (center `114`). When centered, digital D-pad directions act as fallback.
- **Atari 5200 / 2600 on-screen keypad:** hold `L2` to bring up the translucent 3x5 keypad overlay,
  move the cursor with the D-pad or left stick, and press South (`fire`) to press the highlighted
  key. On the Atari 5200 this drives POKEY `KBCODE` directly (`1`..`9`, `*`, `0`, `#`, Start,
  Pause, Reset).
- **Paddles (2600/7800):** set **Port 1** or **Port 2** to `Paddles`. On port 1, mouse X position
  controls the paddle directly (left click fires); otherwise Left/Right moves the paddle at the
  speed set by **Paddle Sensitivity**.
- **Driving controller (2600/7800):** set **Port 1** or **Port 2** to `Driving`. Left/Right rotates
  the 2-bit Gray-code wheel at a rate scaled by **Paddle Sensitivity**.
- **Trak-Ball (5200):** set **Port 1** to `Trak-Ball` to map mouse X/Y coordinates directly to
  POKEY pots `POT0`/`POT1` with left/right mouse buttons as primary/secondary fire.
- **Dual Stick (`dual_stick` extra):** maps player 1's right analog stick onto player 2's stick for
  twin-stick games (such as *Robotron: 2084* or *Space Dungeon*).

## Settings

Press `F1`, `Escape`, or the gamepad Guide button in standalone mode to open the shared
`forge-app` mini-frontend pause menu. It supports gamepad, keyboard, mouse, and touch navigation
across 16 languages (matching the OS locale automatically), with DPI-aware landscape and portrait
layouts, ten savestate slot cards with thumbnails, and categorized display, audio, core, controls,
and touch settings.

The menu contains shared `forge-app` settings (Fullscreen, Aspect, VSync, Show FPS, Volume) plus the
console and extra settings below (defined in `apps/at00emu/src/lib.rs`). System-specific settings
appear automatically only when relevant to the running console (`shows_setting`).

| Setting | Values (default first) | Shown on | Applies |
|---|---|---|---|
| System | `Auto`, `Atari 2600`, `Atari 7800`, `Atari 5200` | All | On reset |
| Region | `Auto`, `NTSC`, `PAL`, `SECAM`, `PAL60`, `NTSC50` | All | On reset |
| TV Type | `Color`, `B&W` | 2600, 7800 | Immediately |
| Left Difficulty | `B (Novice)`, `A (Expert)` | 2600, 7800 | Immediately |
| Right Difficulty | `B (Novice)`, `A (Expert)` | 2600, 7800 | Immediately |
| Port 1 | `Auto`, `Joystick`, `Paddles`, `Driving`, `Trak-Ball`, `ProLine 2-Button`, `5200 Analog` | All | Immediately |
| Port 2 | `Auto`, `Joystick`, `Paddles`, `Driving`, `Trak-Ball`, `ProLine 2-Button`, `5200 Analog` | All | Immediately |
| Paddle Sensitivity | `1` to `30` (default `10`) | 2600, 7800 | Immediately |
| 5200 Stick Deadzone | `0%` to `35%`, step `5%` (default `15%`) | 5200 | Immediately |
| Dual Stick (P1 Right -> P2) | `Off`, `On` (`dual_stick` extra) | All | Immediately |
| Phosphor Persistence | `Off`, `Subtle`, `Medium`, `Strong` (`phosphor` extra) | All | Immediately |
| Color Palette | `Standard`, `Z26`, `7800 Cool`, `7800 Warm`, `7800 Hot` (`palettes` extra) | All | Immediately |
| Overscan Crop | `Off`, `Small`, `Medium`, `Large` (`overscan` extra) | All | Immediately |
| NTSC Filter | `Off`, `Composite`, `S-Video`, `RGB` (`ntsc` extra) | All | Immediately |
| Keypad Opacity | `Low`, `Medium` (default), `High`, `Opaque` (`keypad` extra) | 5200, 2600 | Immediately |
| Audio Output | `Auto`, `Mono`, `Stereo` (7800 TIA/POKEY stereo split when `Stereo`) | All | Immediately |
| 2600 SaveKey EEPROM | `Off`, `On` (menu toggle; I2C device wiring planned) | 2600 | On reset |
| 7800 Expansion Module | `Auto`, `On`, `Off` (maps POKEY at `$0450..$045F`) | 7800 | On reset |

When all post-processing extras (`Phosphor Persistence`, `NTSC Filter`, `Overscan Crop`, and the
active keypad overlay) are `Off`, `at00emu` writes palette colors directly into the output screen
buffer with zero intermediate scratch buffers.

Default aspect ratio is classic `4:3` television geometry (stretching the 2600's 160 color clocks
and the 7800/5200's 320 pixels to 4:3).

## Data directory and savestates

Default location: `$XDG_DATA_HOME/at00emu` (or `~/.local/share/at00emu`) on Linux, standard app
data paths on macOS and Windows, and app-private storage on Android and iOS.

| Path | Contents |
|---|---|
| `settings.txt`, `controls.txt` | Saved menu settings and controller bindings (`name = value`) |
| `screenshots/` | JPEG screenshots captured with `F12` |
| `states/<game id>/` | Ten savestate slots (`slot0.state`..`slot9.state`) and thumbnail images |

See [Savestates](savestates.md) for the exact `forge-state` envelope and section layout.

## Platform notes and the emuforge ecosystem

- **Linux (x86-64 and arm64, glibc and musl):** Available as portable `.AppImage` and `.tar.gz`
  packages. Supports Wayland and X11 with software/GPU presentation via `forge-app`.
- **macOS (universal arm64 + x86-64):** Unpack `at00emu.app` from the `.zip`. Pre-releases are
  ad-hoc signed; allow the app once in Privacy & Security or clear `com.apple.quarantine`.
- **Windows (x86-64):** Portable `.zip` containing `at00emu.exe` linked with static MSVC CRT.
- **Android (arm64):** Install the `.apk` (and optional `at00emu_libretro_android.so` zip for
  RetroArch).
- **iOS (arm64):** Unsigned/ad-hoc `.ipa` and `at00emu_core.framework` zip for sideloading or
  multi-system front ends.
- **WebAssembly (`wasm32`) and [wasmemu](https://emuforge.org/web/):** Zero-import `at00emu.wasm`
  module paired with `forge`'s shared `emuforge-worker.mjs` runtime and `wasmemu-ui.wasm`
  in-game overlay. Published automatically to the `stable` and `nightly` channels at
  `wasmemu.emuforge.org` for embedding with `<emuforge-player>` or bundling with `wasmemu-pack`.
- **[emuforge frontend](https://emuforge.org/frontend/):** Multi-system desktop and mobile app
  that fetches at00emu's SHA-256-verified `forge-c` core on demand and shares saves and savestates
  with standalone builds.
- **[emuserver](https://emuforge.org/server/):** Self-hosted library server that plays your games
  in any browser via WebAssembly or streams them from the server, pairs with the emuforge app for
  native playback, and syncs saves and savestates across devices.
- **Libretro and `forge-c` (`apps/at00emu-libretro`):** Each release publishes a dual-export
  library (`at00emu_libretro.so`, `.dylib`, `.dll`, or `_android.so`) that exports both the
  libretro ABI (`retro_*`) and emuforge's native `forge-c` C ABI (`emuforge_*`), bundled with
  `at00emu_libretro.info` and platform RetroArch install scripts.
