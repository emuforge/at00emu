//! Atari 2600 (VCS) machine: MOS 6507, TIA, MOS 6532 RIOT, and cartridge bus.
//!
//! # Timing contract
//!
//! - Master clock: TIA color clock (3.579545 MHz NTSC / 3.546894 MHz PAL).
//! - Each 6507 bus cycle (read or write) advances the TIA by 3 color clocks, the RIOT timer by
//!   1 CPU cycle, and any cartridge coprocessor (DPC) by 1 CPU cycle.
//! - `WSYNC` pulls 6507 `/RDY` low on the **next read cycle**, advancing TIA and RIOT in one
//!   batch to color clock 0 of the next scanline.
//! - The 6507 has 13 address lines (`A0..A12`) and no `/IRQ` or `/NMI` pins.

pub mod cart;
pub mod dpc;

use forge_6502::{Bus as CpuBus, Cpu, Variant};
use forge_riot::Riot;
use forge_state::{StateIo, Stateful};
use forge_tia::{CLOCKS_PER_LINE, Tia, TiaInputs, VISIBLE_WIDTH, VideoStandard};

use crate::a2600::cart::{CartError, Cartridge, Scheme};
use crate::input::{Input, stick, switch};

/// Atari 2600 bus owning the TIA, RIOT, cartridge, and floating data bus.
#[derive(Clone, Debug)]
pub struct Bus {
    /// Television Interface Adapter (video, collisions, sound, fire/paddle inputs).
    pub tia: Tia,
    /// MOS 6532 RIOT (128 B RAM, joystick/switch ports, interval timer).
    pub riot: Riot,
    /// Loaded cartridge and mapper state.
    pub cart: Cartridge,
    /// Last byte observed on the 8-bit CPU data bus (for TIA floating bits 5..0).
    pub data_bus: u8,
    /// Accumulated TIA color clocks not yet flushed to `tia` (lazy batching: 6507 has no IRQ/NMI
    /// so TIA only needs catching up on TIA register reads/writes, WSYNC, or frame boundaries).
    pending_tia: u32,
    /// Accumulated CPU cycles not yet flushed to `riot`'s interval timer.
    pending_riot: u32,
    /// Accumulated CPU cycles not yet flushed to the cartridge coprocessor (DPC).
    pending_dpc: u32,
}

impl Bus {
    /// Creates a new 2600 bus for the given cartridge and video standard.
    #[must_use]
    pub fn new(cart: Cartridge, standard: VideoStandard) -> Self {
        Self {
            tia: Tia::new(standard),
            riot: Riot::new(),
            cart,
            data_bus: 0,
            pending_tia: 0,
            pending_riot: 0,
            pending_dpc: 0,
        }
    }

    /// Catches the TIA up to the current CPU cycle.
    #[inline(always)]
    pub fn flush_tia(&mut self) {
        if self.pending_tia > 0 {
            let clocks = self.pending_tia;
            self.pending_tia = 0;
            self.tia.step_clocks(clocks);
        }
    }

    /// Catches the RIOT timer up to the current CPU cycle.
    #[inline(always)]
    pub fn flush_riot(&mut self) {
        if self.pending_riot > 0 {
            let cycles = self.pending_riot;
            self.pending_riot = 0;
            self.riot.tick(cycles);
        }
    }

    /// Catches cartridge coprocessors (DPC) up to the current CPU cycle.
    #[inline(always)]
    pub fn flush_dpc(&mut self) {
        if self.pending_dpc > 0 {
            let cycles = self.pending_dpc;
            self.pending_dpc = 0;
            self.cart.tick_cycles(cycles);
        }
    }

    /// Flushes all pending chip clocks (required before savestates and end of frame).
    #[inline]
    pub fn flush_all(&mut self) {
        self.flush_tia();
        self.flush_riot();
        self.flush_dpc();
    }

    /// Total color clocks elapsed including unflushed CPU cycles.
    #[inline(always)]
    pub fn total_clocks(&self) -> u64 {
        self.tia.clocks() + u64::from(self.pending_tia)
    }

    /// Applies one frame's controller and console-switch snapshot to RIOT ports and TIA inputs.
    pub fn apply_input(&mut self, input: Input) {
        self.flush_all();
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

        // SWCHB: bit 0 = Reset (0=pressed), bit 1 = Select (0=pressed), bit 3 = Color (1=color),
        // bit 6 = Left Diff (1=A), bit 7 = Right Diff (1=A). Unused bits 2,4,5 high.
        let mut swchb = 0x3Fu8; // Reset=1, Select=1, Color=1, unused=1, Diff=0 (B/Novice)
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

        let paddles = input.paddles.map(|p| p.map(|v| u16::from(v) + 10));
        self.tia.set_inputs(TiaInputs {
            fire0: (input.joysticks[0] & stick::FIRE) != 0,
            fire1: (input.joysticks[1] & stick::FIRE) != 0,
            paddles,
        });
    }

    #[inline(always)]
    fn service_wsync(&mut self) {
        if self.tia.wsync() {
            self.flush_tia();
            let cpu_cycles = self.tia.step_wsync();
            self.pending_riot += cpu_cycles;
            self.pending_dpc += cpu_cycles;
        }
    }

    #[inline(always)]
    fn tick_one_cycle(&mut self) {
        self.pending_tia += 3;
        self.pending_riot += 1;
        self.pending_dpc += 1;
    }
}

impl CpuBus for Bus {
    #[inline(always)]
    fn program(&mut self, address: u16) -> Option<[u8; 3]> {
        self.cart.peek_program(address)
    }

    #[inline(always)]
    fn read_known(&mut self, _address: u16, value: u8) -> u8 {
        self.service_wsync();
        self.tick_one_cycle();
        self.data_bus = value;
        value
    }

    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        // WSYNC pulls 6507 RDY low on read cycles.
        self.service_wsync();
        self.tick_one_cycle();

        let addr = address & 0x1FFF;
        let value = if (addr & 0x1000) != 0 {
            if self.cart.scheme() == Scheme::Dpc && (addr & 0x0FFF) < 0x0040 {
                self.flush_dpc();
            }
            self.cart.read(addr)
        } else {
            let val = if (addr & 0x0080) == 0 {
                self.flush_tia();
                self.tia.read(addr, self.data_bus)
            } else if (addr & 0x0200) == 0 {
                self.riot.read_ram(addr)
            } else {
                self.flush_riot();
                self.riot.read_reg(addr)
            };
            self.cart.snoop_low(addr, val, false);
            val
        };
        self.data_bus = value;
        value
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        // Writes complete even when WSYNC is asserted; TIA/RIOT advance through the CPU cycle
        // before the register write latches at Φ2 end.
        self.tick_one_cycle();
        self.data_bus = value;

        let addr = address & 0x1FFF;
        if (addr & 0x1000) != 0 {
            if self.cart.scheme() == Scheme::Dpc && (addr & 0x0FFF) < 0x0080 {
                self.flush_dpc();
            }
            self.cart.write(addr, value);
        } else {
            self.cart.snoop_low(addr, value, true);
            if (addr & 0x0080) == 0 {
                self.flush_tia();
                self.tia.write(addr, value);
            } else if (addr & 0x0200) == 0 {
                self.riot.write_ram(addr, value);
            } else {
                self.flush_riot();
                self.riot.write_reg(addr, value);
            }
        }
    }
}

/// Complete Atari 2600 console state.
#[derive(Clone, Debug)]
pub struct Atari2600 {
    /// MOS 6507 CPU (NMOS 6502 core with 13-bit address bus).
    pub cpu: Cpu,
    /// Machine bus (TIA, RIOT, cartridge).
    pub bus: Bus,
}

impl Atari2600 {
    /// Loads a 2600 ROM and creates a powered-on console.
    pub fn load(rom: &[u8], standard: VideoStandard) -> Result<Self, CartError> {
        let cart = Cartridge::load(rom)?;
        Ok(Self::from_cartridge(cart, standard))
    }

    /// Creates a powered-on 2600 from a pre-loaded [`Cartridge`].
    #[must_use]
    pub fn from_cartridge(cart: Cartridge, standard: VideoStandard) -> Self {
        let mut cpu = Cpu::new(Variant::Nmos);
        let mut bus = Bus::new(cart, standard);
        // Run the 7-cycle reset sequence so PC starts at the cartridge reset vector.
        cpu.step(&mut bus);
        Self { cpu, bus }
    }

    /// Resets the console (equivalent to power-cycle/reset).
    pub fn reset(&mut self) {
        self.bus.pending_tia = 0;
        self.bus.pending_riot = 0;
        self.bus.pending_dpc = 0;
        self.bus.cart.reset();
        self.bus.tia.reset();
        self.bus.riot.reset();
        self.bus.data_bus = 0;
        self.cpu.reset();
        self.cpu.step(&mut self.bus);
        self.bus.flush_all();
    }

    /// Detected cartridge bank-switching scheme.
    #[must_use]
    pub const fn scheme(&self) -> Scheme {
        self.bus.cart.scheme()
    }

    /// Video timing standard (NTSC or PAL).
    #[must_use]
    pub const fn standard(&self) -> VideoStandard {
        self.bus.tia.standard
    }

    /// Frame width in pixels (`160`).
    #[must_use]
    pub const fn width(&self) -> usize {
        VISIBLE_WIDTH
    }

    /// Frame height in pixels (`220` NTSC, `256` PAL).
    #[must_use]
    pub const fn height(&self) -> usize {
        self.bus.tia.standard.height()
    }

    /// Runs the console until the next `VSYNC` frame boundary (or safety scanline cap).
    pub fn run_frame(&mut self, input: Input) {
        self.bus.flush_all();
        self.bus.tia.clear_audio();
        self.bus.tia.clear_picture();
        self.bus.apply_input(input);
        let _ = self.bus.tia.take_frame_ready();

        // Safety upper bound on clocks per frame (`max_lines + 10`) so a halted/jammed CPU never
        // loops forever. Also flush TIA whenever pending clocks reach the scanline cap so
        // non-VSYNC frames (e.g. during game reset) end on the exact same cycle as unbatched runs.
        let max_lines = u64::from(self.bus.tia.standard.max_lines());
        let max_clocks = (max_lines + 10) * u64::from(CLOCKS_PER_LINE);
        let start = self.bus.total_clocks();
        while !self.bus.tia.take_frame_ready() && self.bus.total_clocks() - start < max_clocks {
            self.cpu.step(&mut self.bus);
            let lines_left = max_lines.saturating_sub(u64::from(self.bus.tia.scanline()));
            let to_cap = lines_left * u64::from(CLOCKS_PER_LINE) - u64::from(self.bus.tia.hpos());
            if u64::from(self.bus.pending_tia) >= to_cap {
                self.bus.flush_tia();
            }
        }
        self.bus.flush_all();
    }

    /// Palette-index framebuffer (`width * height` bytes, values `0..128`).
    #[must_use]
    pub fn picture(&self) -> &[u8] {
        self.bus.tia.picture()
    }

    /// Mono 16-bit audio samples generated during the last frame.
    #[must_use]
    pub fn audio(&self) -> &[i16] {
        self.bus.tia.audio()
    }

    /// 128-byte RIOT RAM slice (for frame hashing and verification).
    #[must_use]
    pub fn ram(&self) -> &[u8] {
        &self.bus.riot.ram
    }

    /// Mutable 128-byte RIOT RAM slice (for libretro `RETRO_MEMORY_SYSTEM_RAM`).
    #[must_use]
    pub fn ram_mut(&mut self) -> &mut [u8] {
        &mut self.bus.riot.ram
    }

    /// Enables or disables headless mode (skips pixel writes while keeping collisions/audio exact).
    pub fn set_headless(&mut self, headless: bool) {
        self.bus.tia.headless = headless;
    }

    /// Saves the complete 2600 state into bytes.
    #[must_use]
    pub fn save_state(&mut self) -> Vec<u8> {
        let mut io = StateIo::save();
        self.state(&mut io);
        io.into_bytes()
    }

    /// Restores the complete 2600 state from bytes; leaves the console unchanged on failure.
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

impl Stateful for Atari2600 {
    /// Section `AT26`, version 1.
    fn state(&mut self, io: &mut StateIo) {
        if !io.loading() {
            self.bus.flush_all();
        }
        io.section(*b"AT26", 1, |io, _| {
            self.cpu.state(io);
            self.bus.tia.state(io);
            self.bus.riot.state(io);
            self.bus.cart.state(io);
            self.bus.data_bus.state(io);
            if io.loading() {
                self.bus.pending_tia = 0;
                self.bus.pending_riot = 0;
                self.bus.pending_dpc = 0;
            }
        });
    }
}
