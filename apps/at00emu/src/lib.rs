//! at00emu's standalone mode. The app is forge's: this describes the Atari 2600, 7800, and 5200
//! and joins their core to it.
#![deny(unsafe_code)]

use std::path::Path;

use at00emu_core::input::{stick, switch};
use at00emu_core::{Console as Atari, Input as Held, Settings, System, Video, palette};
use forge_app::files;
use forge_app::screen::Screen;
use forge_app::standalone::{
    Axis, Button, Console, Core, Emulator, Input, Opens, PLAYERS, Setting, Start, Values,
};

const fn button(name: &'static str, pad: &'static str) -> Button {
    Button { name, pad }
}

/// File extensions recognised inside archives and on disk.
const EXTENSIONS: &[&str] = &["a26", "a52", "a78", "bin", "rom"];

/// Standard controller and console switches: directions, fire buttons, Game Reset (`start`),
/// Game Select (`select`).
static BUTTONS: [Button; 8] = [
    button("up", "up"),
    button("down", "down"),
    button("left", "left"),
    button("right", "right"),
    button("fire", "south"),
    button("fire 2", "east"),
    button("reset", "start"),
    button("select", "select"),
];

const STICK_BITS: [u8; 6] =
    [stick::UP, stick::DOWN, stick::LEFT, stick::RIGHT, stick::FIRE, stick::FIRE2];

static AXES_5200: [Axis; 2] = [
    Axis { names: ["stick_left", "stick_right"], pad: "left_x", keys: 32767 },
    Axis { names: ["stick_down", "stick_up"], pad: "left_y", keys: 32767 },
];

static SETTINGS: [Setting; 4] = [
    Setting {
        name: "region",
        label: "Region",
        values: Values::Choice(&["Auto", "NTSC", "PAL"]),
        default: 0,
        at_reset: true,
        on_controls: false,
        excludes: "",
    },
    Setting {
        name: "tv_type",
        label: "TV Type",
        values: Values::Choice(&["Color", "B&W"]),
        default: 0,
        at_reset: false,
        on_controls: false,
        excludes: "",
    },
    Setting {
        name: "left_difficulty",
        label: "Left Difficulty",
        values: Values::Choice(&["B (Novice)", "A (Expert)"]),
        default: 0,
        at_reset: false,
        on_controls: false,
        excludes: "",
    },
    Setting {
        name: "right_difficulty",
        label: "Right Difficulty",
        values: Values::Choice(&["B (Novice)", "A (Expert)"]),
        default: 0,
        at_reset: false,
        on_controls: false,
        excludes: "",
    },
];

/// What forge-app runs.
pub static EMULATOR: Emulator = Emulator {
    name: "at00emu",
    version: env!("CARGO_PKG_VERSION"),
    commit: option_env!("EMUFORGE_BUILD_COMMIT"),
    files: &["a26", "a52", "a78", "bin", "rom", "zip"],
    buttons: &BUTTONS,
    own_screen: false,
    settings: &SETTINGS,
    help: "\
Joystick: D-pad or left stick and bottom button (Fire)
Console switches: Start (Game Reset) and Select (Game Select)",
    load: |game, start| Ok(Box::new(Game::load(game, start, None)?)),
};

/// Best-effort TV standard from parenthesized or bracketed region tags in a file's name.
fn region_from_name(name: &str) -> Option<Video> {
    let mut saw_ntsc = false;
    let mut saw_pal = false;
    let mut rest = name;
    while let Some(open_at) = rest.find(['(', '[']) {
        let close = if rest.as_bytes()[open_at] == b'(' { ')' } else { ']' };
        let after = &rest[open_at + 1..];
        let Some(close_at) = after.find(close) else {
            break;
        };
        for raw in after[..close_at].split([',', ';', '+', '/']) {
            match raw.trim().to_ascii_lowercase().as_str() {
                "usa" | "us" | "u" | "ue" | "canada" | "ca" | "japan" | "jp" | "j" | "ntsc"
                | "world" | "w" => saw_ntsc = true,
                "europe" | "eur" | "eu" | "e" | "france" | "fr" | "germany" | "de" | "uk"
                | "australia" | "au" | "pal" => saw_pal = true,
                _ => {}
            }
        }
        rest = &after[close_at + 1..];
    }
    if saw_ntsc {
        Some(Video::Ntsc)
    } else if saw_pal {
        Some(Video::Pal)
    } else {
        None
    }
}

struct Game {
    console: Atari,
    data: Vec<u8>,
    colours: [[u8; 4]; 128],
    sound: Vec<i16>,
    switches: u8,
}

impl Game {
    fn open(path: &Path, start: &Start) -> Result<Box<dyn Console>, String> {
        let game = files::read_game(path, EXTENSIONS)?;
        Ok(Box::new(Self::load(&game, start, Some(path))?))
    }

    fn load(game: &[u8], start: &Start, path: Option<&Path>) -> Result<Self, String> {
        let name = path.and_then(|p| p.file_name()).and_then(|n| n.to_str());
        let video = match start.settings()[0] {
            1 => Video::Ntsc,
            2 => Video::Pal,
            _ => name.and_then(region_from_name).unwrap_or(Video::Ntsc),
        };
        let system = Atari::detect_system(game, path);
        let console = Atari::load(system, game, Settings { video }).map_err(|e| e.to_string())?;
        let colours = palette::build_rgba(console.video());
        let mut switches = 0u8;
        if start.settings()[1] != 0 {
            switches |= switch::BW_PAUSE;
        }
        if start.settings()[2] != 0 {
            switches |= switch::DIFF_LEFT;
        }
        if start.settings()[3] != 0 {
            switches |= switch::DIFF_RIGHT;
        }
        Ok(Self { console, data: game.to_vec(), colours, sound: Vec::new(), switches })
    }

    fn stick_bits(buttons: u32) -> u8 {
        STICK_BITS
            .iter()
            .enumerate()
            .fold(0, |all, (at, bit)| if buttons & (1 << at) != 0 { all | bit } else { all })
    }
}

impl Console for Game {
    fn data(&self) -> Vec<u8> {
        self.data.clone()
    }

    fn about(&self) -> (&'static str, String) {
        let region = match self.console.video() {
            Video::Ntsc => "NTSC",
            Video::Pal => "PAL",
        };
        (
            "System",
            format!("{} ({region}, {})", self.console.system().name(), self.console.mapper_name()),
        )
    }

    fn axes(&self) -> &'static [Axis] {
        if self.console.system() == System::Atari5200 { &AXES_5200 } else { &[] }
    }

    fn step(&mut self, input: &[Input; PLAYERS]) -> Result<(), String> {
        let mut sw = self.switches;
        if (input[0].buttons & (1 << 6)) != 0 {
            sw |= switch::RESET;
        }
        if (input[0].buttons & (1 << 7)) != 0 {
            sw |= switch::SELECT;
        }
        let mut paddles = [None; 4];
        if self.console.system() == System::Atari5200 {
            // Use the analog stick axes when moved off center; otherwise fall back to D-pad/arrows.
            for p in 0..2 {
                let ax = input[p].axes[0];
                let ay = input[p].axes[1];
                if ax != 0 || ay != 0 {
                    // X: -32767..32767 -> 0..255; Y: +32767 (up) -> 0, -32767 (down) -> 255.
                    let px = (((i32::from(ax) + 32767) * 255) / 65534).clamp(0, 255) as u8;
                    let py = (((32767 - i32::from(ay)) * 255) / 65534).clamp(0, 255) as u8;
                    paddles[p * 2] = Some(px);
                    paddles[p * 2 + 1] = Some(py);
                }
            }
        }
        let held = Held {
            joysticks: [Self::stick_bits(input[0].buttons), Self::stick_bits(input[1].buttons)],
            switches: sw,
            paddles,
        };
        self.console.run_frame(held);
        self.sound.clear();
        self.sound.extend(self.console.audio().iter().flat_map(|&sample| [sample; 2]));
        Ok(())
    }

    fn reset(&mut self) -> bool {
        self.console.reset();
        true
    }

    fn present(&mut self, screen: &mut Screen<'_>) -> Result<(), String> {
        let w = self.console.width() as u32;
        let h = self.console.height() as u32;
        let picture = self.console.picture();
        let into = screen.pixels(w, h);
        for (&colour, out) in picture.iter().zip(into.as_chunks_mut().0) {
            *out = self.colours[usize::from(colour & 0x7F)];
        }
        Ok(())
    }

    fn square(&self) -> f64 {
        // Classic 4:3 television display aspect ratio (160 color clocks wide stretched to 4:3).
        4.0 / 3.0
    }

    fn sound(&self) -> &[i16] {
        &self.sound
    }

    fn sound_rate(&self) -> f64 {
        self.console.sound_rate()
    }

    fn frame_rate(&self) -> f64 {
        self.console.frame_rate()
    }

    fn set(&mut self, setting: usize, value: i32) {
        let bit = match setting {
            1 => switch::BW_PAUSE,
            2 => switch::DIFF_LEFT,
            3 => switch::DIFF_RIGHT,
            _ => return,
        };
        if value != 0 {
            self.switches |= bit;
        } else {
            self.switches &= !bit;
        }
    }

    fn save_state(&mut self) -> Vec<u8> {
        self.console.save_state()
    }

    fn load_state(&mut self, state: &[u8]) -> Result<(), String> {
        self.console.load_state(state)
    }

    fn battery(&self) -> Option<&[u8]> {
        None
    }
}

/// The core as a front end takes it.
pub static CORE: Core = Core { emulator: &EMULATOR, opens: Opens::Paths(Game::open) };

/// Desktop metadata (icon and desktop entry).
pub const DESKTOP: forge_app::desktop::App = forge_app::desktop::App {
    id: "at00emu",
    icon: Some(include_bytes!("../../../packaging/linux/at00emu.png")),
    entry: Some(include_str!("../../../packaging/linux/at00emu.desktop")),
};

/// Desktop standalone entry point.
#[cfg(not(target_os = "android"))]
pub fn main() -> std::process::ExitCode {
    forge_app::desktop::set(DESKTOP);
    forge_app::standalone::main_with_paths(&EMULATOR, Game::open)
}

/// Android entry point.
#[cfg(all(target_os = "android", feature = "activity"))]
#[allow(unsafe_code, reason = "the activity finds the app by this name")]
#[unsafe(no_mangle)]
fn android_main(app: forge_app::standalone::AndroidApp) {
    forge_app::standalone::android_main_with_paths(&EMULATOR, Game::open, app);
}
