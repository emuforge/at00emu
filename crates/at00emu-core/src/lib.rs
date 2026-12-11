//! The Atari 2600, 7800, and 5200 core library.
//!
//! Written from public hardware documentation and tests, with no window, sound device, gamepad,
//! or file I/O of its own.
#![forbid(unsafe_code)]

pub mod a2600;
pub mod a5200;
pub mod a7800;
pub mod input;
pub mod lab;

use std::fmt;

use forge_tia::VideoStandard;
pub use forge_tia::{VideoStandard as Video, palette};

use crate::a2600::Atari2600;
use crate::a2600::cart::CartError as CartError2600;
use crate::a5200::Atari5200;
use crate::a5200::cart::CartError as CartError5200;
use crate::a7800::Atari7800;
use crate::a7800::cart::CartError as CartError7800;
pub use crate::input::Input;

/// Which Atari console is running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    /// Atari 2600 (VCS).
    Atari2600,
    /// Atari 5200 (SuperSystem).
    Atari5200,
    /// Atari 7800 (ProSystem).
    Atari7800,
}

impl System {
    /// Human-readable system name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Atari2600 => "Atari 2600",
            Self::Atari5200 => "Atari 5200",
            Self::Atari7800 => "Atari 7800",
        }
    }
}

/// Core configuration settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// Video timing standard (NTSC or PAL).
    pub video: VideoStandard,
}

/// Errors returned when loading a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// Atari 2600 cartridge error.
    Atari2600(CartError2600),
    /// Atari 5200 cartridge error.
    Atari5200(CartError5200),
    /// Atari 7800 cartridge error.
    Atari7800(CartError7800),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Atari2600(e) => write!(f, "{e}"),
            Self::Atari5200(e) => write!(f, "{e}"),
            Self::Atari7800(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// Unified console facade for Atari 2600, Atari 5200, and Atari 7800.
#[derive(Clone, Debug)]
pub enum Console {
    /// Atari 2600 console.
    Atari2600(Box<Atari2600>),
    /// Atari 5200 console.
    Atari5200(Box<Atari5200>),
    /// Atari 7800 console.
    Atari7800(Box<Atari7800>),
}

impl Console {
    /// Loads a cartridge image for the Atari 2600.
    pub fn load_2600(rom: &[u8], settings: Settings) -> Result<Self, LoadError> {
        let m = Atari2600::load(rom, settings.video).map_err(LoadError::Atari2600)?;
        Ok(Self::Atari2600(Box::new(m)))
    }

    /// Loads a cartridge image for the Atari 5200.
    pub fn load_5200(rom: &[u8]) -> Result<Self, LoadError> {
        let m = Atari5200::load(rom).map_err(LoadError::Atari5200)?;
        Ok(Self::Atari5200(Box::new(m)))
    }

    /// Loads a cartridge image for the Atari 7800.
    pub fn load_7800(rom: &[u8], settings: Settings) -> Result<Self, LoadError> {
        let m = Atari7800::load(rom, settings.video).map_err(LoadError::Atari7800)?;
        Ok(Self::Atari7800(Box::new(m)))
    }

    /// Loads a cartridge for the specified system.
    pub fn load(system: System, rom: &[u8], settings: Settings) -> Result<Self, LoadError> {
        match system {
            System::Atari2600 => Self::load_2600(rom, settings),
            System::Atari5200 => Self::load_5200(rom),
            System::Atari7800 => Self::load_7800(rom, settings),
        }
    }

    /// Detects the likely Atari system from an optional path (extension / parent folder name)
    /// and cartridge header/size.
    #[must_use]
    pub fn detect_system(rom: &[u8], path: Option<&std::path::Path>) -> System {
        if rom.len() > 128 && &rom[1..10] == b"ATARI7800" {
            return System::Atari7800;
        }
        if let Some(p) = path {
            if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                if ext.eq_ignore_ascii_case("a78") {
                    return System::Atari7800;
                }
                if ext.eq_ignore_ascii_case("a52") {
                    return System::Atari5200;
                }
                if ext.eq_ignore_ascii_case("a26") {
                    return System::Atari2600;
                }
            }
            let full = p.to_string_lossy().to_ascii_lowercase();
            if full.contains("7800") {
                return System::Atari7800;
            }
            if full.contains("5200") {
                return System::Atari5200;
            }
        }
        if rom.len() == 40960 {
            return System::Atari5200;
        }
        if matches!(rom.len(), 49152 | 131072 | 147456) {
            return System::Atari7800;
        }
        // Headerless 16 KB / 32 KB / 64 KB Atari 7800 ROMs carry the hardware Maria/region
        // footer at $FFF8/$FFF9 (0xFF followed by 0xX7 where X >= 4 is the cart start page).
        if matches!(rom.len(), 16384 | 32768 | 65536) {
            let n = rom.len();
            if rom[n - 8] == 0xFF && (rom[n - 7] & 0x0F) == 0x07 && (rom[n - 7] >> 4) >= 4 {
                return System::Atari7800;
            }
        }
        System::Atari2600
    }

    /// Which console is running.
    #[must_use]
    pub const fn system(&self) -> System {
        match self {
            Self::Atari2600(_) => System::Atari2600,
            Self::Atari5200(_) => System::Atari5200,
            Self::Atari7800(_) => System::Atari7800,
        }
    }

    /// Active video standard.
    #[must_use]
    pub const fn video(&self) -> VideoStandard {
        match self {
            Self::Atari2600(m) => m.standard(),
            Self::Atari5200(m) => m.standard(),
            Self::Atari7800(m) => m.standard(),
        }
    }

    /// Nominal frame rate in Hz.
    #[must_use]
    pub const fn frame_rate(&self) -> f64 {
        self.video().frame_rate()
    }

    /// Native audio sample rate in Hz.
    #[must_use]
    pub const fn sound_rate(&self) -> f64 {
        self.video().audio_hz()
    }

    /// Current framebuffer width in pixels.
    #[must_use]
    pub const fn width(&self) -> usize {
        match self {
            Self::Atari2600(m) => m.width(),
            Self::Atari5200(m) => m.width(),
            Self::Atari7800(m) => m.width(),
        }
    }

    /// Current framebuffer height in pixels.
    #[must_use]
    pub const fn height(&self) -> usize {
        match self {
            Self::Atari2600(m) => m.height(),
            Self::Atari5200(m) => m.height(),
            Self::Atari7800(m) => m.height(),
        }
    }

    /// Resets the console.
    pub fn reset(&mut self) {
        match self {
            Self::Atari2600(m) => m.reset(),
            Self::Atari5200(m) => m.reset(),
            Self::Atari7800(m) => m.reset(),
        }
    }

    /// Advances the console by one video frame.
    pub fn run_frame(&mut self, input: Input) {
        match self {
            Self::Atari2600(m) => m.run_frame(input),
            Self::Atari5200(m) => m.run_frame(input),
            Self::Atari7800(m) => m.run_frame(input),
        }
    }

    /// Current palette-index framebuffer (`width * height` bytes, `0..128`).
    #[must_use]
    pub fn picture(&self) -> &[u8] {
        match self {
            Self::Atari2600(m) => m.picture(),
            Self::Atari5200(m) => m.picture(),
            Self::Atari7800(m) => m.picture(),
        }
    }

    /// Converts the current picture to tightly packed RGB (`width * height * 3` bytes).
    #[must_use]
    pub fn picture_rgb(&self) -> Vec<u8> {
        let lut = palette::build_rgb(self.video());
        let src = self.picture();
        let mut rgb = Vec::with_capacity(src.len() * 3);
        for &idx in src {
            rgb.extend_from_slice(&lut[usize::from(idx & 0x7F)]);
        }
        rgb
    }

    /// Audio samples (mono `i16`) generated during the last frame.
    #[must_use]
    pub fn audio(&self) -> &[i16] {
        match self {
            Self::Atari2600(m) => m.audio(),
            Self::Atari5200(m) => m.audio(),
            Self::Atari7800(m) => m.audio(),
        }
    }

    /// Main RAM bytes for frame verification hashes.
    #[must_use]
    pub fn ram(&self) -> &[u8] {
        match self {
            Self::Atari2600(m) => m.ram(),
            Self::Atari5200(m) => m.ram(),
            Self::Atari7800(m) => m.ram(),
        }
    }

    /// Mutable main RAM bytes for libretro `RETRO_MEMORY_SYSTEM_RAM`.
    #[must_use]
    pub fn ram_mut(&mut self) -> &mut [u8] {
        match self {
            Self::Atari2600(m) => m.ram_mut(),
            Self::Atari5200(m) => m.ram_mut(),
            Self::Atari7800(m) => m.ram_mut(),
        }
    }

    /// Sets an explicit Atari 5200 POKEY `KBCODE` key press (no-op on 2600 and 7800).
    pub fn set_5200_keypad(&mut self, kbcode: Option<u8>) {
        if let Self::Atari5200(m) = self {
            m.bus.keypad_override = kbcode;
        }
    }

    /// Configures the Atari 7800 Expansion Module POKEY (`0` = Auto, `1` = On, `2` = Off).
    pub fn configure_xm_7800(&mut self, mode: i32) {
        if let Self::Atari7800(m) = self {
            match mode {
                1 => m.bus.cart.set_xm_pokey(true),
                2 => m.bus.cart.set_xm_pokey(false),
                _ => {}
            }
        }
    }

    /// Separate TIA and POKEY audio slices on Atari 7800 when a POKEY chip is active.
    #[must_use]
    pub fn tia_and_pokey_audio(&self) -> Option<(&[i16], &[i16])> {
        if let Self::Atari7800(m) = self { m.tia_and_pokey_audio() } else { None }
    }

    /// Enables or disables headless mode (no framebuffer writes, identical logic/collisions/audio).
    pub fn set_headless(&mut self, headless: bool) {
        match self {
            Self::Atari2600(m) => m.set_headless(headless),
            Self::Atari5200(m) => m.set_headless(headless),
            Self::Atari7800(m) => m.set_headless(headless),
        }
    }

    /// Short description of the detected board / mapper for lab notes.
    #[must_use]
    pub const fn mapper_name(&self) -> &'static str {
        match self {
            Self::Atari2600(m) => m.scheme().name(),
            Self::Atari5200(m) => m.mapping().name(),
            Self::Atari7800(m) => m.board().name(),
        }
    }

    /// Saves the complete console state.
    #[must_use]
    pub fn save_state(&mut self) -> Vec<u8> {
        match self {
            Self::Atari2600(m) => m.save_state(),
            Self::Atari5200(m) => m.save_state(),
            Self::Atari7800(m) => m.save_state(),
        }
    }

    /// Loads a saved console state, leaving the machine untouched on error.
    pub fn load_state(&mut self, bytes: &[u8]) -> Result<(), String> {
        match self {
            Self::Atari2600(m) => m.load_state(bytes),
            Self::Atari5200(m) => m.load_state(bytes),
            Self::Atari7800(m) => m.load_state(bytes),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::a2600::cart::Scheme;

    /// Builds a minimal valid 2 KB Atari 2600 ROM that writes a stable NTSC VSYNC/VBLANK frame
    /// with a colored background (`COLUBK = $44`) and playfield (`PF1 = $FF`, `COLUPF = $88`).
    fn minimal_2600_rom() -> Vec<u8> {
        let mut rom = vec![0xEAu8; 2048]; // NOP fill
        // Assemble at $F000 (mapped to $1000..$17FF):
        //   SEI; CLD; LDX #$FF; TXS
        // loop:
        //   LDA #$02; STA $00 (VSYNC on); STA $02 (WSYNC); STA $02; STA $02
        //   LDA #$00; STA $00 (VSYNC off); STA $01 (VBLANK off)
        //   LDA #$44; STA $09 (COLUBK)
        //   LDA #$88; STA $08 (COLUPF)
        //   LDA #$FF; STA $0E (PF1)
        //   LDY #250
        // line:
        //   STA $02 (WSYNC)
        //   DEY
        //   BNE line
        //   JMP loop
        let code: &[u8] = &[
            0x78, 0xD8, 0xA2, 0xFF, 0x9A, // init
            // loop ($F005):
            0xA9, 0x02, 0x85, 0x00, 0x85, 0x02, 0x85, 0x02, 0x85, 0x02, // 3 VSYNC lines
            0xA9, 0x00, 0x85, 0x00, 0x85, 0x01, // VSYNC off, VBLANK off
            0xA9, 0x44, 0x85, 0x09, // COLUBK = $44 (idx $22)
            0xA9, 0x88, 0x85, 0x08, // COLUPF = $88 (idx $44)
            0xA9, 0xFF, 0x85, 0x0E, // PF1 = $FF
            0xA0, 0xFA, // LDY #250
            // line ($F021):
            0x85, 0x02, // STA WSYNC
            0x88, // DEY
            0xD0, 0xFB, // BNE line (-5)
            0x4C, 0x05, 0xF0, // JMP loop
        ];
        rom[..code.len()].copy_from_slice(code);
        // Reset vector at $17FC..$17FD ($07FC..$07FD) -> $F000.
        rom[0x07FC] = 0x00;
        rom[0x07FD] = 0xF0;
        rom
    }

    #[test]
    fn minimal_2600_rom_renders_and_savestates_cleanly() {
        let rom = minimal_2600_rom();
        let mut console = Console::load_2600(&rom, Settings::default()).unwrap();
        assert_eq!(console.mapper_name(), Scheme::Rom2K.name());
        console.run_frame(Input::default());
        console.run_frame(Input::default());

        let pic = console.picture();
        assert_eq!(pic.len(), 160 * 220);
        // X=0..16 is background ($22), X=16..48 is PF1 ($44).
        let mid_row = 100 * 160;
        assert_eq!(pic[mid_row + 4], 0x22);
        assert_eq!(pic[mid_row + 20], 0x44);

        // Savestate roundtrip determinism check.
        let saved = console.save_state();
        console.run_frame(Input::default());
        let after_pic = console.picture().to_vec();
        let after_audio = console.audio().to_vec();

        console.load_state(&saved).unwrap();
        console.run_frame(Input::default());
        assert_eq!(console.picture(), after_pic.as_slice());
        assert_eq!(console.audio(), after_audio.as_slice());
    }

    /// Builds a minimal valid 16 KB Atari 7800 ROM (`$C000..=$FFFF`) that configures MARIA with
    /// background `$44`, palette 0 color 1 `$88`, a 16-zone DLL pointing to a 160A sprite header,
    /// and enables MARIA DMA (`CTRL = $40`).
    fn minimal_7800_rom() -> Vec<u8> {
        let mut rom = vec![0xEAu8; 16384];
        // Code at $C000 (offset 0x0000):
        //   SEI; CLD; LDX #$FF; TXS
        //   LDA #$07; STA $01 (INPTCTRL = lock 7800 mode)
        //   LDA #$44; STA $20 (BACKGRND)
        //   LDA #$88; STA $21 (P0C1)
        //   LDA #$C1; STA $2C (DPPH = $C100)
        //   LDA #$00; STA $30 (DPPL = $C100)
        //   LDA #$40; STA $3C (CTRL = DMA on, 160A)
        // loop: JMP loop
        let code: &[u8] = &[
            0x78, 0xD8, 0xA2, 0xFF, 0x9A, // init
            0xA9, 0x07, 0x85, 0x01, // INPTCTRL = $07
            0xA9, 0x44, 0x85, 0x20, // BACKGRND = $44 (idx $22)
            0xA9, 0x88, 0x85, 0x21, // P0C1 = $88 (idx $44)
            0xA9, 0xC1, 0x85, 0x2C, // DPPH = $C1
            0xA9, 0x00, 0x85, 0x30, // DPPL = $00
            0xA9, 0x40, 0x85, 0x3C, // CTRL = $40 (DMA on, 160A)
            0x4C, 0x1D, 0xC0, // JMP $C01D
        ];
        rom[..code.len()].copy_from_slice(code);

        // DLL at $C100 (offset 0x0100): 20 zones of 16 lines (`$0F`), pointing to DL at $C200.
        for z in 0..20 {
            let off = 0x0100 + z * 3;
            rom[off] = 0x0F; // 16 lines, no DLI, no holey
            rom[off + 1] = 0xC2; // DL high ($C200)
            rom[off + 2] = 0x00; // DL low
        }
        // DL at $C200 (offset 0x0200): 4-byte header drawing 1 byte (`width = 1 -> 31 = $1F`) of
        // palette 0 from `$C300` at horizontal position `16` (32 pixels in 320-dot framebuffer),
        // followed by 2 zero bytes terminating the Display List.
        rom[0x0200..0x0206].copy_from_slice(&[0x00, 0x1F, 0xC3, 0x10, 0x00, 0x00]);
        // Graphic data at $C300..$D200 (offset 0x0300..0x1200): pixel pattern `$55` (all color 1).
        for row in 0..16usize {
            rom[0x0300 + row * 256] = 0x55;
        }
        // Reset vector at $FFFC..$FFFD (offset 0x3FFC..0x3FFD) -> $C000.
        rom[0x3FFC] = 0x00;
        rom[0x3FFD] = 0xC0;
        rom
    }

    #[test]
    fn minimal_7800_rom_renders_savestates_and_headless_invariant() {
        let rom = minimal_7800_rom();
        let mut console = Console::load_7800(&rom, Settings::default()).unwrap();
        let mut headless = Console::load_7800(&rom, Settings::default()).unwrap();
        headless.set_headless(true);

        for _ in 0..3 {
            console.run_frame(Input::default());
            headless.run_frame(Input::default());
        }
        assert_eq!(console.ram(), headless.ram());
        assert_eq!(console.audio(), headless.audio());

        let pic = console.picture();
        assert_eq!(pic.len(), 320 * 240);
        let row = 50 * 320;
        // Background at x=4 (`$44 >> 1 = $22`), sprite at x=32..40 (`$88 >> 1 = $44`).
        assert_eq!(pic[row + 4], 0x22);
        assert_eq!(pic[row + 34], 0x44);

        let saved = console.save_state();
        console.run_frame(Input::default());
        let after_pic = console.picture().to_vec();
        let after_audio = console.audio().to_vec();
        console.load_state(&saved).unwrap();
        console.run_frame(Input::default());
        assert_eq!(console.picture(), after_pic.as_slice());
        assert_eq!(console.audio(), after_audio.as_slice());
    }

    /// Builds a minimal valid 4 KB Atari 5200 ROM (`$B000..=$BFFF`, mirrored across `$4000..$BFFF`)
    /// that boots through our 2 KB BIOS, installs an ANTIC Mode 6 text Display List via OS shadows
    /// (`$05/$06` = `$B100`, `$07` = `$22`, `$0C` = `$88` PF0, `$10` = `$44` BK), and draws text
    /// using our `$F800` BIOS font.
    fn minimal_5200_rom() -> Vec<u8> {
        let mut rom = vec![0xEAu8; 4096];
        // Code at $B000 (offset 0x0000):
        let code: &[u8] = &[
            0xA9, 0x00, 0x85, 0x05, // SDLSTL ($05) = $00
            0xA9, 0xB1, 0x85, 0x06, // SDLSTH ($06) = $B1 -> $B100
            0xA9, 0x22, 0x85, 0x07, // SDMCTL ($07) = $22
            0xA9, 0x88, 0x85, 0x0C, // COLOR0 ($0C -> COLPF0) = $88 (idx $44)
            0xA9, 0x44, 0x85, 0x10, // COLOR4 ($10 -> COLBK)  = $44 (idx $22)
            0x4C, 0x14, 0xB0, // JMP $B014
        ];
        rom[..code.len()].copy_from_slice(code);

        // ANTIC Display List at $B100 (offset 0x0100):
        //   3 × 8 blank lines ($70), Mode 6 + LMS ($46) -> $B200, JVB ($41) -> $B100.
        rom[0x0100..0x0109]
            .copy_from_slice(&[0x70, 0x70, 0x70, 0x46, 0x00, 0xB2, 0x41, 0x00, 0xB1]);
        // Text screen at $B200 (offset 0x0200): 20 chars of 'A' (Atari screen code $21, PF0).
        rom[0x0200..0x0214].fill(0x21);
        // Cartridge start vector at $BFFE..$BFFF (offset 0x0FFE..0x0FFF) -> $B000; $BFFD = 0x00.
        rom[0x0FFD] = 0x00;
        rom[0x0FFE] = 0x00;
        rom[0x0FFF] = 0xB0;
        rom
    }

    #[test]
    fn minimal_5200_rom_boots_our_bios_renders_and_savestates_cleanly() {
        let bios = a5200::bios::build_bios();
        // Verify public ABI hardware vectors at $FFFA..$FFFF.
        assert_eq!(u16::from_le_bytes([bios[0x7FA], bios[0x7FB]]), 0xFCA2); // NMI
        assert_eq!(u16::from_le_bytes([bios[0x7FE], bios[0x7FF]]), 0xFC00); // IRQ

        let rom = minimal_5200_rom();
        let mut console = Console::load_5200(&rom).unwrap();
        let mut headless = Console::load_5200(&rom).unwrap();
        headless.set_headless(true);

        // Run enough frames to clear BIOS init (~7 frames) and render via VBI shadows.
        for _ in 0..12 {
            console.run_frame(Input::default());
            headless.run_frame(Input::default());
        }
        assert_eq!(console.ram(), headless.ram());
        assert_eq!(console.audio(), headless.audio());

        let pic = console.picture();
        assert_eq!(pic.len(), 320 * 240);
        // Background (`$44 >> 1 = $22`) and rendered 'A' glyph pixels (`$88 >> 1 = $44`).
        assert!(pic.contains(&0x22), "expected background color $22");
        assert!(pic.contains(&0x44), "expected BIOS font glyph color $44");

        let saved = console.save_state();
        console.run_frame(Input::default());
        let after_pic = console.picture().to_vec();
        let after_audio = console.audio().to_vec();
        console.load_state(&saved).unwrap();
        console.run_frame(Input::default());
        assert_eq!(console.picture(), after_pic.as_slice());
        assert_eq!(console.audio(), after_audio.as_slice());
    }

    #[test]
    fn detect_system_recognizes_headers_extensions_and_sizes() {
        let mut a78 = vec![0u8; 256];
        a78[1..10].copy_from_slice(b"ATARI7800");
        assert_eq!(Console::detect_system(&a78, None), System::Atari7800);
        assert_eq!(
            Console::detect_system(&[0u8; 16384], Some(std::path::Path::new("game.a52"))),
            System::Atari5200
        );
        assert_eq!(
            Console::detect_system(&[0u8; 16384], Some(std::path::Path::new("game.a78"))),
            System::Atari7800
        );
        assert_eq!(
            Console::detect_system(&[0u8; 4096], Some(std::path::Path::new("game.a26"))),
            System::Atari2600
        );
        assert_eq!(Console::detect_system(&[0u8; 40960], None), System::Atari5200);
        assert_eq!(Console::detect_system(&[0u8; 131072], None), System::Atari7800);
    }
}
