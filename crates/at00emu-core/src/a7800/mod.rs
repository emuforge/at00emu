//! Atari 7800 (ProSystem) machine: 6502C SALLY, MARIA, TIA (sound/inputs), MOS 6532 RIOT,
//! 4 KB main RAM, and optional cartridge POKEY / RAM.
//!
//! # Boot & BIOS handoff
//!
//! Retail Atari 7800 games do not call into the console's boot ROM after startup: the boot ROM
//! validates the cartridge signature, locks `INPTCTRL` to 7800 MARIA mode (`$07`), disables itself,
//! and jumps to the cartridge's reset vector (`$FFFC..$FFFD`). We initialize the console directly
//! into the post-handoff state (no proprietary BIOS needed). A developer build with the `firmware`
//! feature can run a developer's own 7800 BIOS dump to verify exact handoff state at the boundary.

pub mod cart;
pub mod maria;

use forge_6502::{Bus as CpuBus, Cpu, Variant};
use forge_riot::Riot;
use forge_state::{StateIo, Stateful};
use forge_tia::{Tia, TiaInputs, VideoStandard};

use crate::a7800::cart::{Board, CartError, Cartridge};
use crate::a7800::maria::{MARIA_CLOCKS_PER_LINE, Maria};
use crate::input::{Input, stick, switch};

#[inline]
fn dma_read_parts(
    ram: &[u8; 4096],
    riot: &Riot,
    cart: &Cartridge,
    bios: Option<&[u8]>,
    inptctrl: u8,
    address: u16,
) -> u8 {
    match address {
        0x0040..=0x00FF => ram[0x0800 + usize::from(address)],
        0x0140..=0x01FF => ram[0x0800 + usize::from(address)],
        0x0480..=0x04FF | 0x0580..=0x05FF => riot.read_ram(address),
        0x1800..=0x27FF => ram[usize::from(address - 0x1800)],
        0x2800..=0x3FFF => ram[0x0800 + usize::from(address & 0x07FF)],
        0x4000..=0xFFFF => {
            if (inptctrl & 0x04) == 0
                && let Some(b) = bios
            {
                let base = 0x10000usize.saturating_sub(b.len());
                if usize::from(address) >= base {
                    return b[usize::from(address) - base];
                }
            }
            cart.read(address)
        }
        _ => 0x00,
    }
}

/// Atari 7800 bus owning MARIA, TIA (audio/inputs), RIOT, 4 KB main RAM, and cartridge.
#[derive(Clone, Debug)]
pub struct Bus {
    /// MARIA video processor.
    pub maria: Maria,
    /// TIA sound and fire-button input chip.
    pub tia: Tia,
    /// MOS 6532 RIOT (128 B RAM at `$0480`, joystick/switch ports, timer).
    pub riot: Riot,
    /// 4 KB main SRAM (`$1800..$27FF`, with `$2040..$20FF` and `$2140..$21FF` aliased to pages 0–1).
    pub ram: [u8; 4096],
    /// Loaded Atari 7800 cartridge (and optional POKEY / extra RAM).
    pub cart: Cartridge,
    /// `INPTCTRL` latch (`$01` while unlocked): bit 0 = lock, bit 1 = MARIA, bit 2 = disable BIOS.
    pub inptctrl: u8,
    /// Optional developer-only 7800 BIOS ROM (never included in standard builds; used only to
    /// observe power-on handoff at the boundary).
    pub bios: Option<Vec<u8>>,
    /// MARIA clocks elapsed within the current scanline (`0..456`).
    pub line_clocks: u32,
    /// Accumulated fast/slow CPU cycles for RIOT/POKEY ticking.
    pending_riot: u32,
    pending_pokey: u32,
    pending_tia_clocks: u32,
    /// Last byte seen on the data bus.
    pub data_bus: u8,
    /// Cached two-button joystick state (`fire0`, `fire0_b`, `fire1`, `fire1_b`).
    fire: [bool; 4],
}

impl Bus {
    /// Creates a new Atari 7800 bus initialized into post-BIOS 7800 MARIA mode (`INPTCTRL = $07`).
    #[must_use]
    pub fn new(cart: Cartridge, standard: VideoStandard) -> Self {
        let mut bus = Self {
            maria: Maria::new(standard),
            tia: Tia::new(standard),
            riot: Riot::new(),
            ram: [0; 4096],
            cart,
            inptctrl: 0x07, // Locked, MARIA enabled, BIOS disabled
            bios: None,
            line_clocks: 0,
            pending_riot: 0,
            pending_pokey: 0,
            pending_tia_clocks: 0,
            data_bus: 0,
            fire: [false; 4],
        };
        // Set SWCHB DDR for 7800 ProLine two-button mode as the BIOS leaves it (`$14` = bits 2,4 out).
        bus.riot.write_reg(0x03, 0x14);
        bus.riot.write_reg(0x02, 0x14);
        bus
    }

    /// Creates a 7800 bus with a developer-supplied BIOS ROM mapped at top of memory (`INPTCTRL = 0`)
    /// for boundary handoff observation (`guides/firmware.md`).
    #[must_use]
    pub fn with_bios(cart: Cartridge, standard: VideoStandard, bios: Vec<u8>) -> Self {
        let mut bus = Self::new(cart, standard);
        bus.inptctrl = 0x00;
        bus.bios = Some(bios);
        bus
    }

    /// Applies one frame's controller and console-switch inputs.
    pub fn apply_input(&mut self, input: Input) {
        // SWCHA (active low): bits 7..4 = P0 (Right, Left, Down, Up), bits 3..0 = P1.
        let mut swcha = 0xFFu8;
        if (input.joysticks[0] & stick::UP) != 0 {
            swcha &= !0x10;
        }
        if (input.joysticks[0] & stick::DOWN) != 0 {
            swcha &= !0x20;
        }
        if (input.joysticks[0] & stick::LEFT) != 0 {
            swcha &= !0x40;
        }
        if (input.joysticks[0] & stick::RIGHT) != 0 {
            swcha &= !0x80;
        }
        if (input.joysticks[1] & stick::UP) != 0 {
            swcha &= !0x01;
        }
        if (input.joysticks[1] & stick::DOWN) != 0 {
            swcha &= !0x02;
        }
        if (input.joysticks[1] & stick::LEFT) != 0 {
            swcha &= !0x04;
        }
        if (input.joysticks[1] & stick::RIGHT) != 0 {
            swcha &= !0x08;
        }
        self.riot.set_port_a_in(swcha);

        // SWCHB on 7800: bit 0 = Reset (0=pressed), bit 1 = Select (0=pressed),
        // bit 3 = Pause (0=pressed), bit 6 = Left Diff, bit 7 = Right Diff.
        let mut swchb = 0x3Fu8;
        if (input.switches & switch::RESET) != 0 {
            swchb &= !0x01;
        }
        if (input.switches & switch::SELECT) != 0 {
            swchb &= !0x02;
        }
        if (input.switches & switch::BW_PAUSE) != 0 {
            swchb &= !0x08;
        }
        if (input.switches & switch::DIFF_LEFT) != 0 {
            swchb |= 0x40;
        }
        if (input.switches & switch::DIFF_RIGHT) != 0 {
            swchb |= 0x80;
        }
        self.riot.set_port_b_in(swchb);

        self.fire = [
            (input.joysticks[0] & stick::FIRE) != 0,
            (input.joysticks[0] & stick::FIRE2) != 0,
            (input.joysticks[1] & stick::FIRE) != 0,
            (input.joysticks[1] & stick::FIRE2) != 0,
        ];
        // TIA INPT4/INPT5 read active-low when either button is pressed (1-button compatibility).
        self.tia.set_inputs(TiaInputs {
            fire0: self.fire[0] || self.fire[1],
            fire1: self.fire[2] || self.fire[3],
            paddles: [None; 4],
        });
    }

    /// Reads any byte in the 16-bit address space without side effects (used by MARIA DMA).
    #[inline]
    pub fn dma_read(&self, address: u16) -> u8 {
        dma_read_parts(
            &self.ram,
            &self.riot,
            &self.cart,
            self.bios.as_deref(),
            self.inptctrl,
            address,
        )
    }

    #[inline]
    fn read_bios(&self, address: u16) -> Option<u8> {
        if (self.inptctrl & 0x04) != 0 {
            return None;
        }
        let bios = self.bios.as_ref()?;
        let base = 0x10000usize.saturating_sub(bios.len());
        if usize::from(address) >= base { Some(bios[usize::from(address) - base]) } else { None }
    }

    #[inline(always)]
    fn advance_maria_clocks(&mut self, maria_clocks: u32) {
        self.line_clocks += maria_clocks;
        // TIA color clock = MARIA / 2; POKEY/RIOT fast clock = MARIA / 4 (RIOT ticks at 1.19 MHz
        // = MARIA / 6 when slow, or ~MARIA / 4; using MARIA/4 keeps timer accurate to CPU clock).
        self.pending_tia_clocks += maria_clocks / 2;
        self.pending_pokey += maria_clocks / 4;
        self.pending_riot += maria_clocks / 6;
    }

    /// Flushes batched TIA audio, RIOT timer, and optional POKEY clocks.
    #[inline]
    pub fn flush_chips(&mut self) {
        if self.pending_tia_clocks > 0 {
            let c = self.pending_tia_clocks;
            self.pending_tia_clocks = 0;
            // Step TIA audio in chunks of at most u16::MAX.
            let mut rem = c;
            while rem > 0 {
                let chunk = rem.min(u32::from(u16::MAX)) as u16;
                self.tia.step_audio_only(chunk);
                rem -= u32::from(chunk);
            }
        }
        if self.pending_riot > 0 {
            let c = self.pending_riot;
            self.pending_riot = 0;
            self.riot.tick(c);
        }
        if self.pending_pokey > 0 {
            let c = self.pending_pokey;
            self.pending_pokey = 0;
            if let Some(p) = &mut self.cart.pokey {
                p.tick(c);
            }
        }
    }

    #[inline]
    fn read_tia_7800(&self, address: u16) -> u8 {
        let reg = address & 0x0F;
        // Two-button ProLine joystick decoding on INPT0..INPT3 when SWCHB bits 2/4 are outputs
        // and driven high (`SWCHB & 0x04` -> P0 two-button, `SWCHB & 0x10` -> P1 two-button).
        let swchb = self.riot.port_b_pins();
        let p0_two_btn = (self.riot.ddr_b & 0x04) != 0 && (swchb & 0x04) != 0;
        let p1_two_btn = (self.riot.ddr_b & 0x10) != 0 && (swchb & 0x10) != 0;
        match reg {
            0x08 if p0_two_btn => (u8::from(self.fire[1]) << 7) | (self.data_bus & 0x7F),
            0x09 if p0_two_btn => (u8::from(self.fire[0]) << 7) | (self.data_bus & 0x7F),
            0x0A if p1_two_btn => (u8::from(self.fire[3]) << 7) | (self.data_bus & 0x7F),
            0x0B if p1_two_btn => (u8::from(self.fire[2]) << 7) | (self.data_bus & 0x7F),
            _ => self.tia.read(reg, self.data_bus),
        }
    }
}

impl CpuBus for Bus {
    #[inline]
    fn nmi(&mut self) -> bool {
        let n = self.maria.nmi_pending;
        self.maria.nmi_pending = false;
        n
    }

    #[inline]
    fn irq(&mut self) -> bool {
        self.cart.pokey.as_ref().is_some_and(forge_pokey::Pokey::irq)
    }

    #[inline(always)]
    fn program(&mut self, address: u16) -> Option<[u8; 3]> {
        match address {
            0x4000..=0xFFFD => {
                if (self.inptctrl & 0x04) == 0 && self.bios.is_some() {
                    return None;
                }
                if self.cart.pokey_slot() == cart::PokeySlot::At4000 && address < 0x8000 {
                    return None;
                }
                Some([
                    self.cart.read(address),
                    self.cart.read(address + 1),
                    self.cart.read(address + 2),
                ])
            }
            // Main RAM excluding `$2100..=$21FF` where stack `$0140..=$01FF` aliases.
            0x1800..=0x20FF | 0x2200..=0x27FD => {
                let off = usize::from(address - 0x1800);
                Some([self.ram[off], self.ram[off + 1], self.ram[off + 2]])
            }
            _ => None,
        }
    }

    #[inline(always)]
    fn read_known(&mut self, _address: u16, value: u8) -> u8 {
        self.advance_maria_clocks(4);
        self.data_bus = value;
        value
    }

    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        let slow = matches!(address, 0x0000..=0x001F | 0x0100..=0x011F | 0x0280..=0x02FF | 0x0480..=0x04FF);
        self.advance_maria_clocks(if slow { 6 } else { 4 });

        let val = match address {
            0x0000..=0x001F | 0x0100..=0x011F | 0x0200..=0x021F | 0x0300..=0x031F => {
                self.read_tia_7800(address)
            }
            0x0020..=0x003F | 0x0120..=0x013F | 0x0220..=0x023F | 0x0320..=0x033F => {
                self.maria.read(address)
            }
            0x0040..=0x00FF => self.ram[0x0800 + usize::from(address)],
            0x0140..=0x01FF => self.ram[0x0800 + usize::from(address)],
            0x0280..=0x02FF | 0x0380..=0x03FF => {
                if self.pending_riot > 0 {
                    let c = self.pending_riot;
                    self.pending_riot = 0;
                    self.riot.tick(c);
                }
                self.riot.read_reg(address)
            }
            0x0450..=0x045F => {
                if self.pending_pokey > 0 {
                    let c = self.pending_pokey;
                    self.pending_pokey = 0;
                    if let Some(p) = &mut self.cart.pokey {
                        p.tick(c);
                    }
                }
                self.cart.read_0450(address).unwrap_or(0xFF)
            }
            0x0480..=0x04FF | 0x0580..=0x05FF => self.riot.read_ram(address),
            0x1800..=0x27FF => self.ram[usize::from(address - 0x1800)],
            0x2800..=0x3FFF => self.ram[0x0800 + usize::from(address & 0x07FF)],
            0x4000..=0xFFFF => {
                if let Some(b) = self.read_bios(address) {
                    b
                } else {
                    if self.cart.pokey_slot() == cart::PokeySlot::At4000
                        && address < 0x8000
                        && self.pending_pokey > 0
                    {
                        let c = self.pending_pokey;
                        self.pending_pokey = 0;
                        if let Some(p) = &mut self.cart.pokey {
                            p.tick(c);
                        }
                    }
                    self.cart.read(address)
                }
            }
            _ => 0xFF,
        };
        self.data_bus = val;
        val
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        let slow = matches!(address, 0x0000..=0x001F | 0x0100..=0x011F | 0x0280..=0x02FF | 0x0480..=0x04FF);
        self.advance_maria_clocks(if slow { 6 } else { 4 });
        self.data_bus = value;

        match address {
            0x0000..=0x001F | 0x0100..=0x011F | 0x0200..=0x021F | 0x0300..=0x031F => {
                if (self.inptctrl & 0x01) == 0 {
                    // INPTCTRL latch (before lock bit 0 is set).
                    self.inptctrl = value;
                } else {
                    // Flush TIA audio before audio register writes.
                    if matches!(address & 0x1F, 0x15..=0x1A) && self.pending_tia_clocks > 0 {
                        let c = self.pending_tia_clocks;
                        self.pending_tia_clocks = 0;
                        self.tia.step_audio_only(c.min(u32::from(u16::MAX)) as u16);
                    }
                    self.tia.write(address & 0x1F, value);
                }
            }
            0x0020..=0x003F | 0x0120..=0x013F | 0x0220..=0x023F | 0x0320..=0x033F => {
                self.maria.write(address, value);
            }
            0x0040..=0x00FF => self.ram[0x0800 + usize::from(address)] = value,
            0x0140..=0x01FF => self.ram[0x0800 + usize::from(address)] = value,
            0x0280..=0x02FF | 0x0380..=0x03FF => {
                if self.pending_riot > 0 {
                    let c = self.pending_riot;
                    self.pending_riot = 0;
                    self.riot.tick(c);
                }
                self.riot.write_reg(address, value);
            }
            0x0450..=0x045F => {
                if self.pending_pokey > 0 {
                    let c = self.pending_pokey;
                    self.pending_pokey = 0;
                    if let Some(p) = &mut self.cart.pokey {
                        p.tick(c);
                    }
                }
                self.cart.write_0450(address, value);
            }
            0x0480..=0x04FF | 0x0580..=0x05FF => self.riot.write_ram(address, value),
            0x1800..=0x27FF => self.ram[usize::from(address - 0x1800)] = value,
            0x2800..=0x3FFF => self.ram[0x0800 + usize::from(address & 0x07FF)] = value,
            0x4000..=0xFFFF => {
                if self.cart.pokey_slot() == cart::PokeySlot::At4000
                    && address < 0x8000
                    && self.pending_pokey > 0
                {
                    let c = self.pending_pokey;
                    self.pending_pokey = 0;
                    if let Some(p) = &mut self.cart.pokey {
                        p.tick(c);
                    }
                }
                self.cart.write(address, value);
            }
            _ => {}
        }
    }
}

/// Complete Atari 7800 console.
#[derive(Clone, Debug)]
pub struct Atari7800 {
    /// 6502C SALLY CPU (NMOS 6502 core with decimal mode).
    pub cpu: Cpu,
    /// Atari 7800 bus (MARIA, TIA, RIOT, 4 KB RAM, cartridge, optional POKEY).
    pub bus: Bus,
    /// Mixed mono audio output buffer for the last frame (TIA + optional POKEY).
    audio_mix: Vec<i16>,
}

impl Atari7800 {
    /// Loads an Atari 7800 ROM (`.a78` or `.bin`) and creates a powered-on console.
    pub fn load(rom: &[u8], standard: VideoStandard) -> Result<Self, CartError> {
        let cart = Cartridge::load(rom)?;
        let std = match cart.header_pal {
            Some(true) => VideoStandard::Pal,
            Some(false) => VideoStandard::Ntsc,
            None => standard,
        };
        Ok(Self::from_cartridge(cart, std))
    }

    /// Creates an Atari 7800 from a loaded cartridge.
    #[must_use]
    pub fn from_cartridge(cart: Cartridge, standard: VideoStandard) -> Self {
        let mut cpu = Cpu::new(Variant::Nmos);
        let mut bus = Bus::new(cart, standard);
        cpu.step(&mut bus);
        bus.flush_chips();
        Self { cpu, bus, audio_mix: Vec::with_capacity(1024) }
    }

    /// Creates an Atari 7800 with a developer BIOS dump loaded (for boundary handoff testing).
    #[must_use]
    pub fn with_bios(cart: Cartridge, standard: VideoStandard, bios: Vec<u8>) -> Self {
        let mut cpu = Cpu::new(Variant::Nmos);
        let mut bus = Bus::with_bios(cart, standard, bios);
        cpu.step(&mut bus);
        bus.flush_chips();
        Self { cpu, bus, audio_mix: Vec::with_capacity(1024) }
    }

    /// Resets the Atari 7800.
    pub fn reset(&mut self) {
        let bios = self.bus.bios.clone();
        self.bus.cart.reset();
        self.bus.maria.reset();
        self.bus.tia.reset();
        self.bus.riot.reset();
        self.bus.ram.fill(0);
        self.bus.line_clocks = 0;
        self.bus.pending_riot = 0;
        self.bus.pending_pokey = 0;
        self.bus.pending_tia_clocks = 0;
        self.bus.data_bus = 0;
        self.bus.inptctrl = if bios.is_some() { 0x00 } else { 0x07 };
        self.bus.riot.write_reg(0x03, 0x14);
        self.bus.riot.write_reg(0x02, 0x14);
        self.cpu.reset();
        self.cpu.step(&mut self.bus);
        self.bus.flush_chips();
    }

    /// Detected cartridge board type.
    #[must_use]
    pub const fn board(&self) -> Board {
        self.bus.cart.board()
    }

    /// Video timing standard.
    #[must_use]
    pub const fn standard(&self) -> VideoStandard {
        self.bus.maria.standard
    }

    /// Frame width (`320`).
    #[must_use]
    pub const fn width(&self) -> usize {
        maria::WIDTH
    }

    /// Frame height (`240` NTSC, `288` PAL).
    #[must_use]
    pub const fn height(&self) -> usize {
        self.bus.maria.height()
    }

    /// Runs one complete video frame (262 NTSC / 312 PAL scanlines).
    pub fn run_frame(&mut self, input: Input) {
        self.bus.tia.clear_audio();
        if let Some(p) = &mut self.bus.cart.pokey {
            p.clear_audio();
        }
        self.bus.apply_input(input);

        let lines = self.bus.maria.total_lines();
        for _ in 0..lines {
            // Render current scanline via MARIA DMA with zero heap allocation and charge HALT clocks.
            let bus = &mut self.bus;
            let dma_clocks = bus.maria.render_scanline(|addr| {
                dma_read_parts(
                    &bus.ram,
                    &bus.riot,
                    &bus.cart,
                    bus.bios.as_deref(),
                    bus.inptctrl,
                    addr,
                )
            });

            self.bus.advance_maria_clocks(dma_clocks);

            // Run 6502C for the remainder of the scanline (or until WSYNC halts it).
            while self.bus.line_clocks < MARIA_CLOCKS_PER_LINE {
                if self.bus.maria.wsync {
                    let rem = MARIA_CLOCKS_PER_LINE - self.bus.line_clocks;
                    self.bus.advance_maria_clocks(rem);
                    break;
                }
                self.cpu.step(&mut self.bus);
            }
            self.bus.line_clocks = self.bus.line_clocks.saturating_sub(MARIA_CLOCKS_PER_LINE);
            self.bus.maria.next_scanline();
        }

        self.bus.flush_chips();

        // Mix TIA + optional POKEY audio (both run at exact 31.4 kHz / 31.1 kHz).
        self.audio_mix.clear();
        let tia_snd = self.bus.tia.audio();
        if let Some(p) = &self.bus.cart.pokey {
            let pokey_snd = p.audio();
            let n = tia_snd.len().max(pokey_snd.len());
            for i in 0..n {
                let a = i32::from(tia_snd.get(i).copied().unwrap_or(0));
                let b = i32::from(pokey_snd.get(i).copied().unwrap_or(0));
                self.audio_mix.push((a + b).clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16);
            }
        } else {
            self.audio_mix.extend_from_slice(tia_snd);
        }
    }

    /// Palette-index framebuffer (`320 * height` bytes, `0..128`).
    #[must_use]
    pub fn picture(&self) -> &[u8] {
        self.bus.maria.picture()
    }

    /// Mixed mono 16-bit audio samples for the last frame.
    #[must_use]
    pub fn audio(&self) -> &[i16] {
        &self.audio_mix
    }

    /// 4 KB main RAM slice (for verification hashes).
    #[must_use]
    pub fn ram(&self) -> &[u8] {
        &self.bus.ram
    }

    /// Mutable 4 KB main RAM slice (for libretro `RETRO_MEMORY_SYSTEM_RAM`).
    #[must_use]
    pub fn ram_mut(&mut self) -> &mut [u8] {
        &mut self.bus.ram
    }

    /// Separate TIA and optional cartridge/XM POKEY mono sample slices from the last frame.
    #[must_use]
    pub fn tia_and_pokey_audio(&self) -> Option<(&[i16], &[i16])> {
        self.bus.cart.pokey.as_ref().map(|p| (self.bus.tia.audio(), p.audio()))
    }

    /// Enables or disables headless mode.
    pub fn set_headless(&mut self, headless: bool) {
        self.bus.maria.headless = headless;
        self.bus.tia.headless = headless;
    }

    /// Saves the complete 7800 state.
    #[must_use]
    pub fn save_state(&mut self) -> Vec<u8> {
        let mut io = StateIo::save();
        self.state(&mut io);
        io.into_bytes()
    }

    /// Restores the complete 7800 state; leaves the machine unchanged on failure.
    pub fn load_state(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut copy = self.clone();
        let mut io = StateIo::load(bytes.to_vec());
        copy.state(&mut io);
        if let Some(why) = io.failed() {
            return Err(why.to_string());
        }
        *self = copy;
        Ok(())
    }
}

impl Stateful for Atari7800 {
    /// Section `AT78`, version 1.
    fn state(&mut self, io: &mut StateIo) {
        if !io.loading() {
            self.bus.flush_chips();
        }
        io.section(*b"AT78", 1, |io, _| {
            self.cpu.state(io);
            self.bus.maria.state(io);
            self.bus.tia.state(io);
            self.bus.riot.state(io);
            self.bus.ram.state(io);
            self.bus.cart.state(io);
            self.bus.inptctrl.state(io);
            self.bus.line_clocks.state(io);
            self.bus.data_bus.state(io);
            if io.loading() {
                self.bus.pending_riot = 0;
                self.bus.pending_pokey = 0;
                self.bus.pending_tia_clocks = 0;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bus_program_guards_pokey_4000_bios_and_aliased_stack() {
        // 48 KB ROM with POKEY@4000 A78 header (`cart_type = 0x0001`).
        let mut rom = vec![0u8; 128 + 49152];
        rom[1..10].copy_from_slice(b"ATARI7800");
        rom[53..55].copy_from_slice(&0x0001u16.to_be_bytes());
        rom[128 + 0x4000] = 0xAA;
        rom[128 + 0x4001] = 0xBB;
        rom[128 + 0x4002] = 0xCC;
        let cart = Cartridge::load(&rom).unwrap();
        let mut bus = Bus::new(cart, VideoStandard::Ntsc);

        // POKEY@4000 region ($4000..$7FFF) returns None; ROM ($8000..$FFFD) returns Some.
        assert_eq!(bus.program(0x4000), None);
        assert_eq!(bus.program(0x8000), Some([0xAA, 0xBB, 0xCC]));
        // Aliased stack ($2100..=$21FF) returns None; non-stack RAM returns Some.
        assert_eq!(bus.program(0x2140), None);
        assert!(bus.program(0x1800).is_some());
        assert!(bus.program(0x2200).is_some());
    }
}
