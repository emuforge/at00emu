//! The at00emu compatibility lab: forge's lab of stepped consoles for the Atari 2600, 7800, and
//! 5200.
#![forbid(unsafe_code)]

use std::path::Path;
use std::process::ExitCode;

use at00emu_core::input::{stick, switch};
use at00emu_core::{Console as Atari, Input, Settings, Video};
use forge_app::files;
use forge_sweep::serde_json::json;
use forge_sweep::{Buttons, Lab, Machine, NotStarted, Notes, Picture};

/// Cartridge file extensions recognised on disk and inside `.zip` archives.
const GAMES: &[&str] = &["a26", "a52", "a78", "bin", "rom"];

static LAB: Lab = Lab {
    emulator: "at00emu",
    system: "atari",
    commit: env!("LAB_COMMIT"),
    games: include_str!("../games.tsv"),
    kinds: GAMES,
    identify,
    start,
};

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

fn identify(path: &Path) -> Result<String, String> {
    Ok(at00emu_core::lab::identify(&files::read_game(path, GAMES)?))
}

fn start(path: &Path) -> Result<Box<dyn Machine>, NotStarted> {
    let game = files::read_game(path, GAMES).map_err(|_| NotStarted::File)?;
    let name = path.file_name().and_then(|n| n.to_str());
    let video = name.and_then(region_from_name).unwrap_or(Video::Ntsc);
    let system = Atari::detect_system(&game, Some(path));
    let console = Atari::load(system, &game, Settings { video })
        .map_err(|e| NotStarted::Game(e.to_string()))?;
    Ok(Box::new(Console { console }))
}

struct Console {
    console: Atari,
}

/// Maps the lab's 7 buttons onto Atari 2600 controls:
/// - `start` -> Game Reset switch (`SWCHB.0`), which starts most 2600 games
/// - `yes` -> Player 0 Fire (`INPT4`), which starts many later games and shoots
/// - `no` -> Game Select switch (`SWCHB.1`)
/// - directions -> Player 0 joystick
fn held(buttons: Buttons) -> Input {
    let Buttons { start, yes, no, right, left, up, down } = buttons;
    let pad = [
        (up, stick::UP),
        (down, stick::DOWN),
        (left, stick::LEFT),
        (right, stick::RIGHT),
        (yes, stick::FIRE),
    ]
    .into_iter()
    .fold(0u8, |all, (on, bit)| if on { all | bit } else { all });
    let mut switches = 0u8;
    if start {
        switches |= switch::RESET;
    }
    if no {
        switches |= switch::SELECT;
    }
    Input { joysticks: [pad, 0], switches, paddles: [None; 4] }
}

impl Machine for Console {
    fn rate(&self) -> f64 {
        self.console.frame_rate()
    }

    fn run_frame(&mut self, buttons: Buttons) -> Result<(), String> {
        self.console.run_frame(held(buttons));
        Ok(())
    }

    fn picture(&self) -> Picture {
        Picture {
            width: self.console.width(),
            height: self.console.height(),
            rgb: self.console.picture_rgb(),
        }
    }

    fn save_state(&mut self) -> Vec<u8> {
        self.console.save_state()
    }

    fn load_state(&mut self, state: &[u8]) -> Result<(), String> {
        self.console.load_state(state)
    }

    fn notes(&self) -> Option<Notes> {
        let what = json!({
            "system": self.console.system().name(),
            "video": format!("{:?}", self.console.video()),
            "mapper": self.console.mapper_name(),
        });
        Some(Notes { look: false, what })
    }
}

fn main() -> ExitCode {
    forge_sweep::main(&LAB)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_list_is_valid() {
        forge_sweep::games::check(LAB.games).unwrap();
    }

    #[test]
    fn each_button_is_its_own() {
        let press = |change: fn(&mut Buttons)| {
            let mut b = Buttons::default();
            change(&mut b);
            held(b)
        };
        let all = [
            press(|b| b.start = true),
            press(|b| b.yes = true),
            press(|b| b.no = true),
            press(|b| b.right = true),
            press(|b| b.left = true),
            press(|b| b.up = true),
            press(|b| b.down = true),
        ];
        let mut seen_stick = 0u8;
        let mut seen_sw = 0u8;
        for input in all {
            assert_eq!(input.joysticks[0].count_ones() + input.switches.count_ones(), 1);
            assert_eq!(seen_stick & input.joysticks[0], 0);
            assert_eq!(seen_sw & input.switches, 0);
            seen_stick |= input.joysticks[0];
            seen_sw |= input.switches;
        }
        assert_eq!(seen_stick.count_ones() + seen_sw.count_ones(), 7);
        assert_eq!(held(Buttons::default()), Input::default());
    }
}
