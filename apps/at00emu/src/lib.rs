//! at00emu's standalone mode. The app is forge's: this describes the Atari 2600, 7800, and 5200
//! and joins their core to it.
#![deny(unsafe_code)]

use std::path::Path;

use at00emu_core::input::{stick, switch};
use at00emu_core::{Console as Atari, Input as Held, Settings, System, Video, palette};
use forge_app::screen::Screen;
use forge_app::standalone::{
    Axis, Button, Console, Core, Emulator, Input, Opens, PLAYERS, Pointer, Setting, Start, Values,
};
#[cfg(feature = "ntsc")]
use forge_extra_ntsc::{NtscFilter, NtscMode};
#[cfg(feature = "overscan")]
use forge_extra_overscan::{OverscanPreset, STANDARD_CHOICES, crop_rgba};
#[cfg(feature = "phosphor")]
use forge_extra_phosphor::{PhosphorFilter, PhosphorMode};
#[cfg(feature = "keypad")]
use forge_keypad::{ATARI5200_3X5, KeypadConfig, KeypadOverlay, OPACITY_CHOICES, Opacity};

const fn button(name: &'static str, pad: &'static str) -> Button {
    Button { name, pad }
}

const fn setting(
    name: &'static str,
    label: &'static str,
    values: Values,
    default: i32,
    at_reset: bool,
    on_controls: bool,
) -> Setting {
    Setting { name, label, values, default, at_reset, on_controls, excludes: "", per_game: false }
}

/// Standard controller and console switches: directions, fire buttons, Game Reset (`start`),
/// Game Select (`select`), and on-screen keypad (`l2`).
static BUTTONS: [Button; 9] = [
    button("up", "up"),
    button("down", "down"),
    button("left", "left"),
    button("right", "right"),
    button("fire", "south"),
    button("fire 2", "east"),
    button("reset", "start"),
    button("select", "select"),
    button("keypad", "l2"),
];

const STICK_BITS: [u8; 6] =
    [stick::UP, stick::DOWN, stick::LEFT, stick::RIGHT, stick::FIRE, stick::FIRE2];

#[cfg(feature = "keypad")]
const KEYPAD_TRIGGER_BIT: u32 = 8;
#[cfg(feature = "keypad")]
const KEYPAD_CONFIRM_BIT: u32 = 4;

#[cfg(feature = "dual_stick")]
static AXES_5200: [Axis; 4] = [
    Axis { names: ["stick_left", "stick_right"], pad: "left_x", keys: 32767 },
    Axis { names: ["stick_down", "stick_up"], pad: "left_y", keys: 32767 },
    Axis { names: ["right_stick_left", "right_stick_right"], pad: "right_x", keys: 32767 },
    Axis { names: ["right_stick_down", "right_stick_up"], pad: "right_y", keys: 32767 },
];

#[cfg(not(feature = "dual_stick"))]
static AXES_5200: [Axis; 2] = [
    Axis { names: ["stick_left", "stick_right"], pad: "left_x", keys: 32767 },
    Axis { names: ["stick_down", "stick_up"], pad: "left_y", keys: 32767 },
];

/// Right-stick-only axes for 2600/7800 twin-stick games (leaves the left stick bound to D-pad).
#[cfg(feature = "dual_stick")]
static AXES_RIGHT_ONLY: [Axis; 2] = [
    Axis { names: ["right_stick_left", "right_stick_right"], pad: "right_x", keys: 32767 },
    Axis { names: ["right_stick_down", "right_stick_up"], pad: "right_y", keys: 32767 },
];

const PORT_CHOICES: &[&str] =
    &["Auto", "Joystick", "Paddles", "Driving", "Trak-Ball", "ProLine 2-Button", "5200 Analog"];

#[cfg(feature = "palettes")]
const PALETTE_CHOICES: &[&str] = &["Standard", "Z26", "7800 Cool", "7800 Warm", "7800 Hot"];

static SETTINGS: &[Setting] = &[
    setting(
        "system",
        "System",
        Values::Choice(&["Auto", "Atari 2600", "Atari 7800", "Atari 5200"]),
        0,
        true,
        false,
    ),
    setting(
        "region",
        "Region",
        Values::Choice(&["Auto", "NTSC", "PAL", "SECAM", "PAL60", "NTSC50"]),
        0,
        true,
        false,
    ),
    setting("tv_type", "TV Type", Values::Choice(&["Color", "B&W"]), 0, false, false),
    setting(
        "left_difficulty",
        "Left Difficulty",
        Values::Choice(&["B (Novice)", "A (Expert)"]),
        0,
        false,
        false,
    ),
    setting(
        "right_difficulty",
        "Right Difficulty",
        Values::Choice(&["B (Novice)", "A (Expert)"]),
        0,
        false,
        false,
    ),
    setting("port_1", "Port 1", Values::Choice(PORT_CHOICES), 0, false, true),
    setting("port_2", "Port 2", Values::Choice(PORT_CHOICES), 0, false, true),
    setting(
        "paddle_sensitivity",
        "Paddle Sensitivity",
        Values::Range(1, 30, 1, ""),
        10,
        false,
        true,
    ),
    setting("stick_deadzone", "5200 Stick Deadzone", Values::Range(0, 35, 5, "%"), 15, false, true),
    #[cfg(feature = "dual_stick")]
    setting("dual_stick", "Dual Stick (P1 Right -> P2)", Values::Toggle, 0, false, false),
    #[cfg(feature = "phosphor")]
    setting(
        "phosphor",
        "Phosphor Persistence",
        Values::Choice(PhosphorMode::CHOICES),
        0,
        false,
        false,
    ),
    #[cfg(feature = "palettes")]
    setting("palette", "Color Palette", Values::Choice(PALETTE_CHOICES), 0, false, false),
    #[cfg(feature = "overscan")]
    setting("overscan", "Overscan Crop", Values::Choice(STANDARD_CHOICES), 0, false, false),
    #[cfg(feature = "ntsc")]
    setting("ntsc_filter", "NTSC Filter", Values::Choice(NtscMode::CHOICES), 0, false, false),
    #[cfg(feature = "keypad")]
    setting("keypad_opacity", "Keypad Opacity", Values::Choice(&OPACITY_CHOICES), 1, false, false),
    setting(
        "audio_stereo",
        "Audio Output",
        Values::Choice(&["Auto", "Mono", "Stereo"]),
        0,
        false,
        false,
    ),
    setting("savekey", "2600 SaveKey EEPROM", Values::Toggle, 0, true, false),
    setting(
        "xm_7800",
        "7800 Expansion Module",
        Values::Choice(&["Auto", "On", "Off"]),
        0,
        true,
        false,
    ),
];

/// Looks up the initial value of a named setting from `Start`, falling back to its default.
fn setting_value(start: &Start, name: &str) -> i32 {
    SETTINGS
        .iter()
        .position(|s| s.name == name)
        .and_then(|idx| start.settings().get(idx).copied())
        .unwrap_or_else(|| SETTINGS.iter().find(|s| s.name == name).map_or(0, |s| s.default))
}

/// What forge-app runs.
pub static EMULATOR: Emulator = Emulator {
    name: "at00emu",
    version: env!("CARGO_PKG_VERSION"),
    commit: option_env!("EMUFORGE_BUILD_COMMIT"),
    files: &["a26", "a52", "a78", "bin", "rom"],
    buttons: &BUTTONS,
    own_screen: false,
    settings: SETTINGS,
    help: "\
Joystick: D-pad or left stick and bottom button (Fire)
Console switches: Start (Game Reset) and Select (Game Select)
On-screen keypad (5200 / 2600): hold L2, navigate with D-pad/stick, press south (Fire)",
    load: |game, start| Ok(Box::new(Game::load(game, start, start.game_name().map(Path::new))?)),
};

/// Color encoding standard independent of frame timing (supports PAL60, NTSC50, and SECAM).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ColorStandard {
    Ntsc,
    Pal,
    Secam,
}

/// Best-effort TV standard from parenthesized or bracketed region tags in a file's name.
fn region_from_name(name: &str) -> Option<(Video, ColorStandard)> {
    let mut saw_ntsc = false;
    let mut saw_pal = false;
    let mut saw_secam = false;
    let mut saw_pal60 = false;
    let mut saw_ntsc50 = false;
    let mut rest = name;
    while let Some(open_at) = rest.find(['(', '[']) {
        let close = if rest.as_bytes()[open_at] == b'(' { ')' } else { ']' };
        let after = &rest[open_at + 1..];
        let Some(close_at) = after.find(close) else {
            break;
        };
        for raw in after[..close_at].split([',', ';', '+', '/']) {
            match raw.trim().to_ascii_lowercase().as_str() {
                "pal60" | "pal-60" => saw_pal60 = true,
                "ntsc50" | "ntsc-50" => saw_ntsc50 = true,
                "secam" => saw_secam = true,
                "usa" | "us" | "u" | "ue" | "canada" | "ca" | "japan" | "jp" | "j" | "ntsc"
                | "world" | "w" => saw_ntsc = true,
                "europe" | "eur" | "eu" | "e" | "france" | "fr" | "germany" | "de" | "uk"
                | "australia" | "au" | "pal" => saw_pal = true,
                _ => {}
            }
        }
        rest = &after[close_at + 1..];
    }
    if saw_pal60 {
        Some((Video::Ntsc, ColorStandard::Pal))
    } else if saw_ntsc50 {
        Some((Video::Pal, ColorStandard::Ntsc))
    } else if saw_secam {
        Some((Video::Pal, ColorStandard::Secam))
    } else if saw_ntsc {
        Some((Video::Ntsc, ColorStandard::Ntsc))
    } else if saw_pal {
        Some((Video::Pal, ColorStandard::Pal))
    } else {
        None
    }
}

/// SECAM TIA maps luminance bits `idx & 7` to 8 fixed saturated colors.
fn build_secam_rgba() -> [[u8; 4]; 128] {
    const SECAM8: [[u8; 4]; 8] = [
        [0x00, 0x00, 0x00, 0xFF], // 0: Black
        [0x21, 0x21, 0xFF, 0xFF], // 1: Blue
        [0xF0, 0x3C, 0x3C, 0xFF], // 2: Red
        [0xF0, 0x3C, 0xFF, 0xFF], // 3: Magenta
        [0x3C, 0xF0, 0x3C, 0xFF], // 4: Green
        [0x3C, 0xF0, 0xFF, 0xFF], // 5: Cyan
        [0xFF, 0xFF, 0x3C, 0xFF], // 6: Yellow
        [0xFF, 0xFF, 0xFF, 0xFF], // 7: White
    ];
    std::array::from_fn(|i| SECAM8[i & 7])
}

/// Builds the 128-entry RGBA8 lookup table for the active color standard and optional palette preset.
fn build_palette_rgba(color_std: ColorStandard, palette_preset: i32) -> [[u8; 4]; 128] {
    if color_std == ColorStandard::Secam && palette_preset == 0 {
        return build_secam_rgba();
    }
    let video = match color_std {
        ColorStandard::Ntsc => Video::Ntsc,
        ColorStandard::Pal | ColorStandard::Secam => Video::Pal,
    };
    #[cfg(not(feature = "palettes"))]
    let _ = palette_preset;
    #[cfg(feature = "palettes")]
    if palette_preset != 0 {
        return build_tuned_palette(video, palette_preset);
    }
    palette::build_rgba(video)
}

#[cfg(feature = "palettes")]
fn build_tuned_palette(video: Video, preset: i32) -> [[u8; 4]; 128] {
    let base = palette::build_rgba(video);
    // Pure phase/temperature adjustment relative to our standard YUV palette.
    let (hue_shift_deg, sat_scale, r_gain, g_gain, b_gain) = match preset {
        1 => (8.0f64, 1.12f64, 1.02f64, 1.00f64, 1.02f64), // Z26
        2 => (-5.0f64, 1.04f64, 0.96f64, 1.00f64, 1.06f64), // 7800 Cool
        3 => (6.0f64, 1.06f64, 1.05f64, 1.01f64, 0.94f64), // 7800 Warm
        4 => (14.0f64, 1.10f64, 1.09f64, 0.99f64, 0.89f64), // 7800 Hot
        _ => return base,
    };
    let rad = hue_shift_deg.to_radians();
    let cos_h = rad.cos();
    let sin_h = rad.sin();
    let mut out = [[0u8; 4]; 128];
    for (idx, &[r8, g8, b8, _]) in base.iter().enumerate() {
        let r = f64::from(r8) / 255.0;
        let g = f64::from(g8) / 255.0;
        let b = f64::from(b8) / 255.0;
        let y = 0.299 * r + 0.587 * g + 0.114 * b;
        let u = (b - y) * 0.492111;
        let v = (r - y) * 0.877283;
        let u2 = (u * cos_h - v * sin_h) * sat_scale;
        let v2 = (u * sin_h + v * cos_h) * sat_scale;
        let nr = ((y + 1.13983 * v2) * r_gain).clamp(0.0, 1.0);
        let ng = ((y - 0.39465 * u2 - 0.58060 * v2) * g_gain).clamp(0.0, 1.0);
        let nb = ((y + 2.03211 * u2) * b_gain).clamp(0.0, 1.0);
        out[idx] = [
            (nr * 255.0).round() as u8,
            (ng * 255.0).round() as u8,
            (nb * 255.0).round() as u8,
            255,
        ];
    }
    out
}

/// Maps an [`ATARI5200_3X5`] key cell code (`0..=14`) to the Atari 5200 POKEY `KBCODE` byte.
#[cfg(feature = "keypad")]
const fn atari5200_kbcode(code: u16) -> Option<u8> {
    match code {
        0 => Some(0x1E),  // 1 ($0F << 1)
        1 => Some(0x1C),  // 2 ($0E << 1)
        2 => Some(0x1A),  // 3 ($0D << 1)
        3 => Some(0x16),  // 4 ($0B << 1)
        4 => Some(0x14),  // 5 ($0A << 1)
        5 => Some(0x12),  // 6 ($09 << 1)
        6 => Some(0x0E),  // 7 ($07 << 1)
        7 => Some(0x0C),  // 8 ($06 << 1)
        8 => Some(0x0A),  // 9 ($05 << 1)
        9 => Some(0x06),  // * ($03 << 1)
        10 => Some(0x04), // 0 ($02 << 1)
        11 => Some(0x02), // # ($01 << 1)
        12 => Some(0x18), // Start ($0C << 1)
        13 => Some(0x10), // Pause ($08 << 1)
        14 => Some(0x08), // Reset ($04 << 1)
        _ => None,
    }
}

/// Applies circular deadzone (`deadzone_pct` in `0..=35`) and maps `(ax, ay)` to 5200 pot `(0..=255)`.
fn map_5200_stick(ax: i16, ay: i16, deadzone_pct: i32) -> Option<(u8, u8)> {
    if ax == 0 && ay == 0 {
        return None;
    }
    let nx = f32::from(ax) / 32767.0;
    let ny = f32::from(ay) / 32767.0;
    let dz = (deadzone_pct.clamp(0, 35) as f32) / 100.0;
    let len = nx.hypot(ny);
    if len <= dz || !len.is_finite() {
        return None;
    }
    let scale = if dz > 0.0 { ((len - dz) / (1.0 - dz)) / len } else { 1.0 };
    let rx = (nx * scale).clamp(-1.0, 1.0);
    let ry = (ny * scale).clamp(-1.0, 1.0);
    // X: -1..+1 -> 0..255; Y: +1 (up) -> 0, -1 (down) -> 255.
    let px = (((rx + 1.0) * 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
    let py = (((1.0 - ry) * 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
    Some((px, py))
}

/// Converts a right-stick axis pair into digital joystick direction bits for twin-stick games.
#[cfg(feature = "dual_stick")]
fn stick_axes_to_bits(ax: i16, ay: i16) -> u8 {
    const THRESH: i16 = 12_000;
    let mut bits = 0u8;
    if ax <= -THRESH {
        bits |= stick::LEFT;
    } else if ax >= THRESH {
        bits |= stick::RIGHT;
    }
    if ay >= THRESH {
        bits |= stick::UP;
    } else if ay <= -THRESH {
        bits |= stick::DOWN;
    }
    bits
}

struct Game {
    console: Atari,
    data: Vec<u8>,
    color_std: ColorStandard,
    colours: [[u8; 4]; 128],
    sound: Vec<i16>,
    switches: u8,
    ports: [i32; 2],
    paddle_sensitivity: i32,
    stick_deadzone: i32,
    paddle_pos: [f32; 4],
    driving_pos: [f32; 2],
    pointer: Pointer,
    audio_stereo: i32,
    #[allow(dead_code)]
    savekey: bool,
    #[cfg(feature = "palettes")]
    palette_preset: i32,
    #[cfg(feature = "dual_stick")]
    dual_stick: bool,
    #[cfg(feature = "phosphor")]
    phosphor_mode: PhosphorMode,
    #[cfg(feature = "phosphor")]
    phosphor: PhosphorFilter,
    #[cfg(feature = "overscan")]
    overscan: OverscanPreset,
    #[cfg(feature = "overscan")]
    crop_rgba: Vec<u8>,
    #[cfg(feature = "ntsc")]
    ntsc_mode: NtscMode,
    #[cfg(feature = "ntsc")]
    ntsc: NtscFilter,
    #[cfg(feature = "keypad")]
    keypad_ui: KeypadOverlay,
    #[cfg(feature = "keypad")]
    keypad_opacity: Opacity,
    #[cfg(any(feature = "phosphor", feature = "ntsc", feature = "overscan", feature = "keypad"))]
    frame_rgba: Vec<u8>,
}

impl Game {
    fn load(game: &[u8], start: &Start, path: Option<&Path>) -> Result<Self, String> {
        let name = path.and_then(|p| p.file_name()).and_then(|n| n.to_str());
        let (video, color_std) = match setting_value(start, "region") {
            1 => (Video::Ntsc, ColorStandard::Ntsc),
            2 => (Video::Pal, ColorStandard::Pal),
            3 => (Video::Pal, ColorStandard::Secam),
            4 => (Video::Ntsc, ColorStandard::Pal),
            5 => (Video::Pal, ColorStandard::Ntsc),
            _ => name.and_then(region_from_name).unwrap_or((Video::Ntsc, ColorStandard::Ntsc)),
        };
        let system = match setting_value(start, "system") {
            1 => System::Atari2600,
            2 => System::Atari7800,
            3 => System::Atari5200,
            _ => Atari::detect_system(game, path),
        };
        let mut console =
            Atari::load(system, game, Settings { video }).map_err(|e| e.to_string())?;
        if system == System::Atari7800 {
            console.configure_xm_7800(setting_value(start, "xm_7800"));
        }
        let color_std = if console.system() == System::Atari5200 {
            ColorStandard::Ntsc
        } else if setting_value(start, "region") == 0 {
            match console.video() {
                Video::Ntsc => ColorStandard::Ntsc,
                Video::Pal => ColorStandard::Pal,
            }
        } else {
            color_std
        };
        #[cfg(feature = "palettes")]
        let palette_preset = setting_value(start, "palette");
        #[cfg(not(feature = "palettes"))]
        let palette_preset = 0;
        let colours = build_palette_rgba(color_std, palette_preset);

        let mut switches = 0u8;
        if setting_value(start, "tv_type") != 0 {
            switches |= switch::BW_PAUSE;
        }
        if setting_value(start, "left_difficulty") != 0 {
            switches |= switch::DIFF_LEFT;
        }
        if setting_value(start, "right_difficulty") != 0 {
            switches |= switch::DIFF_RIGHT;
        }

        Ok(Self {
            console,
            data: game.to_vec(),
            color_std,
            colours,
            sound: Vec::new(),
            switches,
            ports: [setting_value(start, "port_1"), setting_value(start, "port_2")],
            paddle_sensitivity: setting_value(start, "paddle_sensitivity").clamp(1, 30),
            stick_deadzone: setting_value(start, "stick_deadzone").clamp(0, 35),
            paddle_pos: [128.0; 4],
            driving_pos: [0.0; 2],
            pointer: Pointer::default(),
            audio_stereo: setting_value(start, "audio_stereo"),
            savekey: setting_value(start, "savekey") != 0,
            #[cfg(feature = "palettes")]
            palette_preset,
            #[cfg(feature = "dual_stick")]
            dual_stick: setting_value(start, "dual_stick") != 0,
            #[cfg(feature = "phosphor")]
            phosphor_mode: PhosphorMode::from_index(setting_value(start, "phosphor") as usize),
            #[cfg(feature = "phosphor")]
            phosphor: PhosphorFilter::new(),
            #[cfg(feature = "overscan")]
            overscan: OverscanPreset::from_standard_index(setting_value(start, "overscan") as usize),
            #[cfg(feature = "overscan")]
            crop_rgba: Vec::new(),
            #[cfg(feature = "ntsc")]
            ntsc_mode: NtscMode::from_index(setting_value(start, "ntsc_filter") as usize),
            #[cfg(feature = "ntsc")]
            ntsc: NtscFilter::new(),
            #[cfg(feature = "keypad")]
            keypad_ui: KeypadOverlay::new(KeypadConfig::with_buttons(
                KEYPAD_TRIGGER_BIT,
                KEYPAD_CONFIRM_BIT,
            )),
            #[cfg(feature = "keypad")]
            keypad_opacity: Opacity::from_index(setting_value(start, "keypad_opacity") as usize),
            #[cfg(any(
                feature = "phosphor",
                feature = "ntsc",
                feature = "overscan",
                feature = "keypad"
            ))]
            frame_rgba: Vec::new(),
        })
    }

    fn stick_bits(buttons: u32) -> u8 {
        STICK_BITS
            .iter()
            .enumerate()
            .fold(0, |all, (at, bit)| if buttons & (1 << at) != 0 { all | bit } else { all })
    }

    fn has_post_processing(&self) -> bool {
        #[cfg(feature = "phosphor")]
        if !self.phosphor_mode.is_off() {
            return true;
        }
        #[cfg(feature = "ntsc")]
        if !self.ntsc_mode.is_off() {
            return true;
        }
        #[cfg(feature = "overscan")]
        if !self.overscan.is_off() {
            return true;
        }
        #[cfg(feature = "keypad")]
        if self.keypad_ui.is_active() {
            return true;
        }
        false
    }

    fn reset_filters(&mut self) {
        #[cfg(feature = "phosphor")]
        self.phosphor.reset();
        #[cfg(feature = "ntsc")]
        self.ntsc.reset();
        #[cfg(feature = "keypad")]
        self.keypad_ui.reset();
    }
}

impl Console for Game {
    fn data(&self) -> Vec<u8> {
        self.data.clone()
    }

    fn about(&self) -> (&'static str, String) {
        let region = match (self.console.video(), self.color_std) {
            (_, ColorStandard::Secam) => "SECAM",
            (Video::Ntsc, ColorStandard::Pal) => "PAL60",
            (Video::Pal, ColorStandard::Ntsc) => "NTSC50",
            (Video::Ntsc, ColorStandard::Ntsc) => "NTSC",
            (Video::Pal, ColorStandard::Pal) => "PAL",
        };
        (
            "System",
            format!("{} ({region}, {})", self.console.system().name(), self.console.mapper_name()),
        )
    }

    fn axes(&self) -> &'static [Axis] {
        if self.console.system() == System::Atari5200 {
            &AXES_5200
        } else {
            #[cfg(feature = "dual_stick")]
            {
                &AXES_RIGHT_ONLY
            }
            #[cfg(not(feature = "dual_stick"))]
            {
                &[]
            }
        }
    }

    fn uses_mouse(&self) -> bool {
        self.ports.iter().any(|&p| matches!(p, 2 | 4))
    }

    fn set_pointer(&mut self, pointer: Pointer) {
        self.pointer = pointer;
    }

    fn step(&mut self, input: &[Input; PLAYERS]) -> Result<(), String> {
        let sys = self.console.system();
        let mut sw = self.switches;
        if (input[0].buttons & (1 << 6)) != 0 {
            sw |= switch::RESET;
        }
        if (input[0].buttons & (1 << 7)) != 0 {
            sw |= switch::SELECT;
        }

        // On-screen keypad overlay for Atari 5200 and 2600 (zero work unless L2 is held).
        #[cfg(feature = "keypad")]
        let p0_captured = if sys != System::Atari7800 {
            let (ax, ay) = if sys == System::Atari5200 {
                (input[0].axes[0], input[0].axes[1])
            } else {
                (0, 0)
            };
            let (active, code) = self.keypad_ui.update(input[0].buttons, ax, ay, &ATARI5200_3X5);
            if sys == System::Atari5200 {
                self.console.set_5200_keypad(code.and_then(atari5200_kbcode));
            }
            active
        } else {
            self.keypad_ui.reset();
            false
        };
        #[cfg(not(feature = "keypad"))]
        let p0_captured = false;

        let mut joysticks = [
            if p0_captured { 0 } else { Self::stick_bits(input[0].buttons) },
            Self::stick_bits(input[1].buttons),
        ];
        let mut paddles = [None; 4];

        if sys == System::Atari5200 {
            for p in 0..2 {
                if p == 0 && p0_captured {
                    continue;
                }
                if self.ports[p] == 4
                    && p == 0
                    && let Some((mx, my)) = self.pointer.dot
                {
                    let w = self.console.width().max(1) as i32;
                    let h = self.console.height().max(1) as i32;
                    paddles[0] = Some(((mx * 255) / w).clamp(0, 255) as u8);
                    paddles[1] = Some(((my * 255) / h).clamp(0, 255) as u8);
                    if self.pointer.buttons[0] {
                        joysticks[0] |= stick::FIRE;
                    }
                    if self.pointer.buttons[1] {
                        joysticks[0] |= stick::FIRE2;
                    }
                } else if let Some((px, py)) =
                    map_5200_stick(input[p].axes[0], input[p].axes[1], self.stick_deadzone)
                {
                    paddles[p * 2] = Some(px);
                    paddles[p * 2 + 1] = Some(py);
                }
            }
        } else {
            // Optional 2600/7800 Paddles (port == 2) or Driving controller (port == 3).
            let sens = self.paddle_sensitivity as f32 * 0.45;
            for p in 0..2 {
                if p == 0 && p0_captured {
                    continue;
                }
                match self.ports[p] {
                    2 => {
                        // Paddle: mouse X (for port 1) or Left/Right controls paddle position.
                        if p == 0
                            && let Some((mx, _)) = self.pointer.dot
                        {
                            let w = self.console.width().max(1) as f32;
                            self.paddle_pos[0] = ((mx as f32 / w) * 255.0).clamp(0.0, 255.0);
                        } else {
                            let j = joysticks[p];
                            if (j & stick::LEFT) != 0 {
                                self.paddle_pos[p * 2] = (self.paddle_pos[p * 2] - sens).max(0.0);
                            }
                            if (j & stick::RIGHT) != 0 {
                                self.paddle_pos[p * 2] = (self.paddle_pos[p * 2] + sens).min(255.0);
                            }
                        }
                        paddles[p * 2] = Some(self.paddle_pos[p * 2].round() as u8);
                        // On 2600, Paddle 0 fire button drives SWCHA right bit (bit 7 / bit 3).
                        let fire = (joysticks[p] & stick::FIRE) != 0
                            || (p == 0 && self.pointer.buttons[0]);
                        joysticks[p] = if fire { stick::RIGHT | stick::FIRE } else { 0 };
                    }
                    3 => {
                        // Driving controller: 2-bit Gray-code wheel on UP/DOWN bits.
                        const GRAY: [u8; 4] = [0, stick::UP, stick::UP | stick::DOWN, stick::DOWN];
                        let j = joysticks[p];
                        let step = sens * 0.15;
                        if (j & stick::LEFT) != 0 {
                            self.driving_pos[p] -= step;
                        }
                        if (j & stick::RIGHT) != 0 {
                            self.driving_pos[p] += step;
                        }
                        let phase = (self.driving_pos[p].floor() as i32).rem_euclid(4) as usize;
                        joysticks[p] = GRAY[phase] | (j & stick::FIRE);
                    }
                    _ => {}
                }
            }
        }

        // Twin-stick mode: map P1 right stick onto Port 2 stick (zero-cost when Off).
        #[cfg(feature = "dual_stick")]
        if self.dual_stick && !p0_captured {
            let (rx, ry) = if sys == System::Atari5200 {
                (input[0].axes[2], input[0].axes[3])
            } else {
                (input[0].axes[0], input[0].axes[1])
            };
            if sys == System::Atari5200 {
                if let Some((px, py)) = map_5200_stick(rx, ry, self.stick_deadzone) {
                    paddles[2] = Some(px);
                    paddles[3] = Some(py);
                }
            } else {
                let r_bits = stick_axes_to_bits(rx, ry);
                if r_bits != 0 {
                    joysticks[1] = (joysticks[1] & (stick::FIRE | stick::FIRE2)) | r_bits;
                }
            }
        }

        let held = Held { joysticks, switches: sw, paddles };
        self.console.run_frame(held);

        self.sound.clear();
        if self.audio_stereo == 2
            && let Some((tia_snd, pokey_snd)) = self.console.tia_and_pokey_audio()
        {
            // 7800 stereo separation: TIA weighted left, POKEY weighted right.
            let n = tia_snd.len().max(pokey_snd.len());
            self.sound.reserve(n * 2);
            for i in 0..n {
                let t = i32::from(tia_snd.get(i).copied().unwrap_or(0));
                let p = i32::from(pokey_snd.get(i).copied().unwrap_or(0));
                let left =
                    ((t * 3 + p) >> 2).clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                let right =
                    ((t + p * 3) >> 2).clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                self.sound.push(left);
                self.sound.push(right);
            }
        } else {
            self.sound.extend(self.console.audio().iter().flat_map(|&sample| [sample; 2]));
        }
        Ok(())
    }

    fn reset(&mut self) -> bool {
        self.console.reset();
        self.reset_filters();
        true
    }

    fn present(&mut self, screen: &mut Screen<'_>) -> Result<(), String> {
        let w = self.console.width();
        let h = self.console.height();
        let picture = self.console.picture();

        if !self.has_post_processing() {
            // Strict zero-cost path: write directly into screen memory with zero scratch buffers.
            let into = screen.pixels(w as u32, h as u32);
            for (&colour, out) in picture.iter().zip(into.as_chunks_mut::<4>().0) {
                *out = self.colours[usize::from(colour & 0x7F)];
            }
            return Ok(());
        }

        #[cfg(any(
            feature = "phosphor",
            feature = "ntsc",
            feature = "overscan",
            feature = "keypad"
        ))]
        {
            let needed = w * h * 4;
            if self.frame_rgba.len() != needed {
                self.frame_rgba.resize(needed, 0);
            }
            for (&colour, out) in picture.iter().zip(self.frame_rgba.as_chunks_mut::<4>().0) {
                *out = self.colours[usize::from(colour & 0x7F)];
            }

            #[cfg(feature = "phosphor")]
            if !self.phosphor_mode.is_off() {
                self.phosphor.apply_mode_rgba(&mut self.frame_rgba, self.phosphor_mode);
            }

            #[cfg(feature = "ntsc")]
            if !self.ntsc_mode.is_off() {
                self.ntsc.apply_rgba(&mut self.frame_rgba, w, h, self.ntsc_mode);
            }

            #[cfg(feature = "overscan")]
            let (out_w, out_h, use_crop) = {
                let crop = self.overscan.crop_for_dimensions(w, h);
                if crop.is_empty() {
                    (w, h, false)
                } else {
                    let (cw, ch) = crop_rgba(&self.frame_rgba, w, h, crop, &mut self.crop_rgba);
                    (cw, ch, true)
                }
            };
            #[cfg(not(feature = "overscan"))]
            let (out_w, out_h, use_crop) = (w, h, false);

            #[cfg(feature = "overscan")]
            let target_buf: &mut [u8] =
                if use_crop { &mut self.crop_rgba } else { &mut self.frame_rgba };
            #[cfg(not(feature = "overscan"))]
            let target_buf: &mut [u8] = {
                let _ = use_crop;
                &mut self.frame_rgba
            };

            #[cfg(feature = "keypad")]
            if self.keypad_ui.is_active() {
                self.keypad_ui.draw_rgba(
                    target_buf,
                    out_w,
                    out_h,
                    &ATARI5200_3X5,
                    true,
                    self.keypad_opacity,
                );
            }

            let into = screen.pixels(out_w as u32, out_h as u32);
            into.copy_from_slice(target_buf);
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

    fn shows_setting(&self, setting: usize) -> bool {
        let Some(def) = SETTINGS.get(setting) else {
            return false;
        };
        let sys = self.console.system();
        match def.name {
            "tv_type" | "left_difficulty" | "right_difficulty" | "paddle_sensitivity" => {
                matches!(sys, System::Atari2600 | System::Atari7800)
            }
            "stick_deadzone" => sys == System::Atari5200,
            "savekey" => sys == System::Atari2600,
            "xm_7800" => sys == System::Atari7800,
            "keypad_opacity" => matches!(sys, System::Atari5200 | System::Atari2600),
            _ => true,
        }
    }

    fn set(&mut self, setting: usize, value: i32) {
        let Some(def) = SETTINGS.get(setting) else {
            return;
        };
        match def.name {
            "tv_type" => {
                if value != 0 {
                    self.switches |= switch::BW_PAUSE;
                } else {
                    self.switches &= !switch::BW_PAUSE;
                }
            }
            "left_difficulty" => {
                if value != 0 {
                    self.switches |= switch::DIFF_LEFT;
                } else {
                    self.switches &= !switch::DIFF_LEFT;
                }
            }
            "right_difficulty" => {
                if value != 0 {
                    self.switches |= switch::DIFF_RIGHT;
                } else {
                    self.switches &= !switch::DIFF_RIGHT;
                }
            }
            "port_1" => self.ports[0] = value,
            "port_2" => self.ports[1] = value,
            "paddle_sensitivity" => self.paddle_sensitivity = value.clamp(1, 30),
            "stick_deadzone" => self.stick_deadzone = value.clamp(0, 35),
            "audio_stereo" => self.audio_stereo = value,
            #[cfg(feature = "dual_stick")]
            "dual_stick" => self.dual_stick = value != 0,
            #[cfg(feature = "phosphor")]
            "phosphor" => {
                self.phosphor_mode = PhosphorMode::from_index(value as usize);
                if self.phosphor_mode.is_off() {
                    self.phosphor.reset();
                }
            }
            #[cfg(feature = "palettes")]
            "palette" => {
                self.palette_preset = value;
                self.colours = build_palette_rgba(self.color_std, self.palette_preset);
            }
            #[cfg(feature = "overscan")]
            "overscan" => {
                self.overscan = OverscanPreset::from_standard_index(value as usize);
            }
            #[cfg(feature = "ntsc")]
            "ntsc_filter" => {
                self.ntsc_mode = NtscMode::from_index(value as usize);
                if self.ntsc_mode.is_off() {
                    self.ntsc.reset();
                }
            }
            #[cfg(feature = "keypad")]
            "keypad_opacity" => {
                self.keypad_opacity = Opacity::from_index(value as usize);
            }
            _ => {}
        }
    }

    fn save_state(&mut self) -> Vec<u8> {
        self.console.save_state()
    }

    fn load_state(&mut self, state: &[u8]) -> Result<(), String> {
        self.console.load_state(state)?;
        self.reset_filters();
        Ok(())
    }

    fn battery(&self) -> Option<&[u8]> {
        None
    }

    fn system_ram(&mut self) -> Option<&mut [u8]> {
        Some(self.console.ram_mut())
    }
}

/// The core as a front end takes it.
pub static CORE: Core = Core { emulator: &EMULATOR, opens: Opens::Files };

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
    forge_app::standalone::main(&EMULATOR)
}

/// Android entry point.
#[cfg(all(target_os = "android", feature = "activity"))]
#[allow(unsafe_code, reason = "the activity finds the app by this name")]
#[unsafe(no_mangle)]
fn android_main(app: forge_app::standalone::AndroidApp) {
    forge_app::standalone::android_main(&EMULATOR, app);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_settings_vec() -> Vec<i32> {
        SETTINGS.iter().map(|s| s.default).collect()
    }

    fn setting_index(name: &str) -> usize {
        SETTINGS.iter().position(|s| s.name == name).expect("setting exists")
    }

    fn minimal_2600_rom() -> Vec<u8> {
        let mut rom = vec![0xEAu8; 2048];
        rom[0x07FC] = 0x00;
        rom[0x07FD] = 0xF0;
        rom
    }

    fn minimal_5200_rom() -> Vec<u8> {
        let mut rom = vec![0xEAu8; 4096];
        rom[0x0FFD] = 0x00;
        rom[0x0FFE] = 0x00;
        rom[0x0FFF] = 0xB0;
        rom
    }

    fn minimal_7800_rom() -> Vec<u8> {
        let mut rom = vec![0xEAu8; 16384];
        rom[0x3FFC] = 0x00;
        rom[0x3FFD] = 0xC0;
        rom
    }

    #[test]
    fn default_extras_are_off_and_zero_cost() {
        let defs = default_settings_vec();
        for name in ["phosphor", "palette", "overscan", "ntsc_filter", "dual_stick"] {
            if let Some(s) = SETTINGS.iter().find(|s| s.name == name) {
                assert_eq!(s.default, 0, "{name} must default to 0 (Off)");
            }
        }

        let rom = minimal_2600_rom();
        let mut game = Game::load(&rom, &Start::for_tests(&defs), None).unwrap();
        assert!(!game.has_post_processing());

        let idle = [Input::default(); PLAYERS];
        game.step(&idle).unwrap();
        let (mut memory, mut scratch) = (Vec::new(), Vec::new());
        let mut screen = Screen::in_memory(&mut memory, &mut scratch);
        game.present(&mut screen).unwrap();
        assert_eq!(screen.pixels_put(), Some((160, 220)));

        #[cfg(any(
            feature = "phosphor",
            feature = "ntsc",
            feature = "overscan",
            feature = "keypad"
        ))]
        assert_eq!(game.frame_rgba.capacity(), 0);
        #[cfg(feature = "phosphor")]
        assert!(!game.phosphor.has_history());
        #[cfg(feature = "ntsc")]
        assert!(!game.ntsc.has_scratch_allocation());
    }

    #[test]
    fn shows_setting_hides_irrelevant_console_options() {
        let defs = default_settings_vec();

        let mut g26 =
            Game::load(&minimal_2600_rom(), &Start::for_tests(&defs), Some(Path::new("game.a26")))
                .unwrap();
        assert!(g26.shows_setting(setting_index("tv_type")));
        assert!(g26.shows_setting(setting_index("savekey")));
        assert!(!g26.shows_setting(setting_index("stick_deadzone")));
        assert!(!g26.shows_setting(setting_index("xm_7800")));
        assert_eq!(g26.system_ram().unwrap().len(), 128);

        let mut g78 =
            Game::load(&minimal_7800_rom(), &Start::for_tests(&defs), Some(Path::new("game.a78")))
                .unwrap();
        assert!(g78.shows_setting(setting_index("tv_type")));
        assert!(g78.shows_setting(setting_index("xm_7800")));
        assert!(!g78.shows_setting(setting_index("savekey")));
        assert!(!g78.shows_setting(setting_index("stick_deadzone")));
        assert_eq!(g78.system_ram().unwrap().len(), 4096);

        let mut g52 =
            Game::load(&minimal_5200_rom(), &Start::for_tests(&defs), Some(Path::new("game.a52")))
                .unwrap();
        assert!(!g52.shows_setting(setting_index("tv_type")));
        assert!(g52.shows_setting(setting_index("stick_deadzone")));
        assert!(!g52.shows_setting(setting_index("savekey")));
        assert!(!g52.shows_setting(setting_index("xm_7800")));
        assert_eq!(g52.system_ram().unwrap().len(), 16384);
    }

    #[cfg(feature = "keypad")]
    #[test]
    fn atari5200_keypad_maps_all_cells_and_draws_when_held() {
        for cell in ATARI5200_3X5.cells {
            assert!(atari5200_kbcode(cell.code).is_some(), "missing kbcode for {}", cell.label);
        }

        let defs = default_settings_vec();
        let mut game =
            Game::load(&minimal_5200_rom(), &Start::for_tests(&defs), Some(Path::new("game.a52")))
                .unwrap();

        let mut input = [Input::default(); PLAYERS];
        input[0].buttons = (1u32 << KEYPAD_TRIGGER_BIT) | (1u32 << KEYPAD_CONFIRM_BIT);
        game.step(&input).unwrap();
        assert!(game.keypad_ui.is_active());

        let (mut memory, mut scratch) = (Vec::new(), Vec::new());
        let mut screen = Screen::in_memory(&mut memory, &mut scratch);
        game.present(&mut screen).unwrap();
        assert!(memory.iter().any(|&b| b != 0));
    }

    #[test]
    fn stick_deadzone_filters_small_deflections() {
        assert_eq!(map_5200_stick(0, 0, 15), None);
        assert_eq!(map_5200_stick(3000, 0, 15), None);
        assert_eq!(map_5200_stick(32767, 0, 15), Some((255, 128)));
        assert_eq!(map_5200_stick(-32767, 32767, 15), Some((0, 0)));
    }
}
