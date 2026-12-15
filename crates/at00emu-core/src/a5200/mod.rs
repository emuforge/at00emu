//! Atari 5200 (SuperSystem) machine: 6502C SALLY, ANTIC, GTIA, POKEY, 16 KB DRAM, cartridge,
//! and our own 2 KB BIOS replacement.

pub mod antic;
pub mod bios;
pub mod cart;
pub mod gtia;

use forge_6502::{Bus as CpuBus, Cpu, Variant};
use forge_pokey::Pokey;
use forge_state::{StateIo, Stateful};
use forge_tia::VideoStandard;

use crate::a5200::antic::{Antic, CYCLES_PER_LINE, HEIGHT, TOTAL_LINES};
use crate::a5200::cart::{CartError, Cartridge, Mapping};
use crate::a5200::gtia::{Gtia, WIDTH};
use crate::input::{Input, stick, switch};

/// Atari 5200 bus owning ANTIC, GTIA, POKEY, 16 KB DRAM, cartridge, and 2 KB BIOS ROM.
#[derive(Clone, Debug)]
pub struct Bus {
    /// ANTIC video/DMA controller.
    pub antic: Antic,
    /// GTIA color/P/M/collision/trigger chip.
    pub gtia: Gtia,
    /// POKEY sound/keypad/pot/IRQ/RNG chip.
    pub pokey: Pokey,
    /// 16 KB main DRAM (`$0000..$3FFF`).
    pub ram: [u8; 16384],
    /// Loaded Atari 5200 cartridge.
    pub cart: Cartridge,
    /// 2 KB BIOS ROM mapped at `$F800..$FFFF` (our own replacement by default).
    pub bios: [u8; 2048],
    /// CPU cycles elapsed in the current scanline (`0..114`).
    pub line_cycles: u32,
    /// Batched CPU cycles pending for POKEY.
    pending_pokey: u32,
    /// True when any POKEY timer IRQ bit (`IRQEN & 0x07`) may be enabled.
    pokey_timer_irq_possible: bool,
    /// 4-bit mask of POKEY channels with non-zero volume (`AUDC & 0x0F != 0`).
    pokey_audc_nonzero: u8,
    /// True when a `POTGO` scan may still be active.
    pokey_pot_possible: bool,
    /// Previous keypad press code (for edge-triggered keyboard IRQ).
    prev_key: Option<u8>,
    /// Live analog pot values (`16..=212`, `114` centered) from the controller.
    /// Forwarded to POKEY only while GTIA `CONSOL` bit 2 (`$04`) enables pot power; when bit 2
    /// is 0, standard 5200 joysticks float high to `228` (`$E4`), which games such as *Centipede*
    /// check to distinguish a standard joystick from a Trak-Ball.
    pot_live: [u8; 8],
    /// Optional explicit POKEY `KBCODE` override from a 5200 keypad overlay or host keyboard.
    pub keypad_override: Option<u8>,
}

impl Bus {
    /// Creates an Atari 5200 bus with our own 2 KB BIOS replacement.
    #[must_use]
    pub fn new(cart: Cartridge) -> Self {
        Self::with_bios(cart, bios::build_bios())
    }

    /// Creates an Atari 5200 bus with a custom 2 KB BIOS image (used by `at00emu-dev --firmware`
    /// to watch the original BIOS at its boundary).
    #[must_use]
    pub fn with_bios(cart: Cartridge, bios_rom: [u8; 2048]) -> Self {
        let mut bus = Self {
            antic: Antic::new(),
            gtia: Gtia::new(),
            pokey: Pokey::new(),
            ram: [0; 16384],
            cart,
            bios: bios_rom,
            line_cycles: 0,
            pending_pokey: 0,
            pokey_timer_irq_possible: false,
            pokey_audc_nonzero: 0,
            pokey_pot_possible: false,
            prev_key: None,
            pot_live: [114; 8],
            keypad_override: None,
        };
        bus.sync_pokey_pots();
        bus
    }

    #[inline]
    fn sync_pokey_pots(&mut self) {
        let powered = (self.gtia.consol & 0x04) != 0;
        for i in 0..8 {
            self.pokey.set_pot(i, if powered { self.pot_live[i] } else { 228 });
        }
    }

    /// Applies one frame's controller inputs (analog stick mapped to POKEY pots, triggers to GTIA,
    /// Start/Pause/Reset/keypad to POKEY `KBCODE`).
    pub fn apply_input(&mut self, input: Input) {
        self.flush_pokey();
        // Map analog axes (`input.paddles[p*2..p*2+2]`, `0..=255` with `128` center) or digital
        // joystick directions to Atari 5200 analog pot values (`16..=212`, center = `114`).
        for (p, &j) in input.joysticks.iter().enumerate() {
            let x = if let Some(ax) = input.paddles[p * 2] {
                (16 + (u16::from(ax) * 196) / 255) as u8
            } else if (j & stick::LEFT) != 0 {
                16u8
            } else if (j & stick::RIGHT) != 0 {
                212
            } else {
                114
            };
            let y = if let Some(ay) = input.paddles[p * 2 + 1] {
                (16 + (u16::from(ay) * 196) / 255) as u8
            } else if (j & stick::UP) != 0 {
                16u8
            } else if (j & stick::DOWN) != 0 {
                212
            } else {
                114
            };
            self.pot_live[p * 2] = x;
            self.pot_live[p * 2 + 1] = y;
        }
        self.sync_pokey_pots();

        // Bottom fire buttons -> GTIA TRIG0/TRIG1 (active low).
        self.gtia.set_triggers([
            (input.joysticks[0] & stick::FIRE) != 0,
            (input.joysticks[1] & stick::FIRE) != 0,
            false,
            false,
        ]);

        // Atari 5200 keypad codes (shifted left 1 bit in KBCODE, bits 4..1):
        //   Start = $0C ($18 in KBCODE), Pause = $08 ($10), Reset = $04 ($08).
        let key_code = if let Some(code) = self.keypad_override {
            Some(code)
        } else if (input.switches & switch::RESET) != 0 {
            Some(0x18u8) // Start button (starts virtually every 5200 game!)
        } else if (input.switches & switch::SELECT) != 0 {
            Some(0x10u8) // Pause / Select
        } else if (input.switches & switch::BW_PAUSE) != 0 {
            Some(0x08u8) // 5200 Reset key
        } else {
            None
        };
        let is_new_press = key_code.is_some() && key_code != self.prev_key;
        self.prev_key = key_code;
        self.pokey.set_key(key_code, is_new_press);
    }

    #[cold]
    #[inline(never)]
    fn flush_pokey_chunked(&mut self, mut rem: u32) {
        while rem > 256 {
            self.pokey.tick(256);
            rem -= 256;
        }
        self.pokey.tick(rem);
    }

    #[inline(always)]
    fn flush_pokey(&mut self) {
        let rem = self.pending_pokey;
        if rem == 0 {
            return;
        }
        self.pending_pokey = 0;
        if rem <= 256 {
            self.pokey.tick(rem);
        } else {
            self.flush_pokey_chunked(rem);
        }
    }
}

#[inline]
fn dma_read_parts(ram: &[u8; 16384], cart: &Cartridge, bios: &[u8; 2048], address: u16) -> u8 {
    match address {
        0x0000..=0x3FFF => ram[usize::from(address)],
        0x4000..=0xBFFF => cart.dma_read(address),
        0xF800..=0xFFFF => bios[usize::from(address - 0xF800)],
        _ => 0xFF,
    }
}

impl CpuBus for Bus {
    #[inline]
    fn nmi(&mut self) -> bool {
        let n = self.antic.nmi_pending;
        self.antic.nmi_pending = false;
        n
    }

    #[inline(always)]
    fn irq(&mut self) -> bool {
        if self.pokey_audc_nonzero == 0 && self.pokey_pot_possible {
            self.flush_pokey();
            if self.pokey.read(0x08) == 0 {
                self.pokey_pot_possible = false;
            }
            return self.pokey.irq();
        }
        if self.pokey.irq() {
            return true;
        }
        if self.pokey_timer_irq_possible {
            self.flush_pokey();
            return self.pokey.irq();
        }
        false
    }

    #[inline(always)]
    fn program(&mut self, address: u16) -> Option<[u8; 3]> {
        match address {
            0x4000..=0xBFFD => self.cart.peek_program(address),
            0xF800..=0xFFFD => {
                let off = usize::from(address - 0xF800);
                Some([self.bios[off], self.bios[off + 1], self.bios[off + 2]])
            }
            0x0200..=0x3FFD => {
                let off = usize::from(address);
                Some([self.ram[off], self.ram[off + 1], self.ram[off + 2]])
            }
            _ => None,
        }
    }

    #[inline(always)]
    fn read_known(&mut self, _address: u16, value: u8) -> u8 {
        self.line_cycles += 1;
        self.pending_pokey += 1;
        value
    }

    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        self.line_cycles += 1;
        self.pending_pokey += 1;
        match address {
            0x0000..=0x3FFF => self.ram[usize::from(address)],
            0x4000..=0xBFFF => self.cart.read(address),
            0xC000..=0xCFFF => self.gtia.read(address),
            0xD400..=0xD7FF => self.antic.read(address),
            0xE800..=0xEFFF => {
                self.flush_pokey();
                self.pokey.read(address)
            }
            0xF800..=0xFFFF => self.bios[usize::from(address - 0xF800)],
            _ => 0xFF,
        }
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        self.line_cycles += 1;
        self.pending_pokey += 1;
        match address {
            0x0000..=0x3FFF => self.ram[usize::from(address)] = value,
            0x4000..=0xBFFF => self.cart.write(address, value),
            0xC000..=0xCFFF => {
                self.gtia.write(address, value);
                if (address & 0x1F) == 0x1F {
                    self.flush_pokey();
                    self.sync_pokey_pots();
                }
            }
            0xD400..=0xD7FF => self.antic.write(address, value),
            0xE800..=0xEFFF => {
                self.flush_pokey();
                self.pokey.write(address, value);
                match address & 0x0F {
                    0x01 | 0x03 | 0x05 | 0x07 => {
                        let ch = (address & 0x06) >> 1;
                        if (value & 0x0F) != 0 {
                            self.pokey_audc_nonzero |= 1 << ch;
                        } else {
                            self.pokey_audc_nonzero &= !(1 << ch);
                        }
                    }
                    0x0B => self.pokey_pot_possible = true,
                    0x0E => self.pokey_timer_irq_possible = (value & 0x07) != 0,
                    0x0F if (value & 0x03) == 0 => self.pokey_pot_possible = false,
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// Complete Atari 5200 console.
#[derive(Clone, Debug)]
pub struct Atari5200 {
    /// 6502C SALLY CPU.
    pub cpu: Cpu,
    /// Atari 5200 bus (ANTIC, GTIA, POKEY, 16 KB DRAM, cartridge, 2 KB BIOS).
    pub bus: Bus,
}

impl Atari5200 {
    /// Loads an Atari 5200 cartridge with our own 2 KB BIOS replacement.
    pub fn load(rom: &[u8]) -> Result<Self, CartError> {
        let cart = Cartridge::load(rom)?;
        Ok(Self::from_cartridge(cart, bios::build_bios()))
    }

    /// Creates an Atari 5200 with a specific 2 KB BIOS image.
    #[must_use]
    pub fn from_cartridge(cart: Cartridge, bios_rom: [u8; 2048]) -> Self {
        let mut cpu = Cpu::new(Variant::Nmos);
        let mut bus = Bus::with_bios(cart, bios_rom);
        cpu.step(&mut bus);
        bus.flush_pokey();
        Self { cpu, bus }
    }

    /// Resets the Atari 5200.
    pub fn reset(&mut self) {
        self.bus.cart.reset();
        self.bus.antic.reset();
        self.bus.gtia.reset();
        self.bus.pokey.reset();
        self.bus.ram.fill(0);
        self.bus.line_cycles = 0;
        self.bus.pending_pokey = 0;
        self.bus.pokey_timer_irq_possible = false;
        self.bus.pokey_audc_nonzero = 0;
        self.bus.pokey_pot_possible = false;
        self.bus.prev_key = None;
        self.bus.pot_live = [114; 8];
        self.bus.keypad_override = None;
        self.bus.sync_pokey_pots();
        self.cpu.reset();
        self.cpu.step(&mut self.bus);
        self.bus.flush_pokey();
    }

    /// Detected cartridge mapping.
    #[must_use]
    pub const fn mapping(&self) -> Mapping {
        self.bus.cart.mapping()
    }

    /// Video timing standard (always NTSC on Atari 5200).
    #[must_use]
    pub const fn standard(&self) -> VideoStandard {
        VideoStandard::Ntsc
    }

    /// Frame width (`320`).
    #[must_use]
    pub const fn width(&self) -> usize {
        WIDTH
    }

    /// Frame height (`240`).
    #[must_use]
    pub const fn height(&self) -> usize {
        HEIGHT
    }

    /// Runs one complete NTSC frame (262 scanlines × 114 CPU cycles).
    pub fn run_frame(&mut self, input: Input) {
        self.bus.pokey.clear_audio();
        self.bus.apply_input(input);

        for _ in 0..TOTAL_LINES {
            let bus = &mut self.bus;
            let dma_cycles = bus.antic.step_scanline(&mut bus.gtia, |addr| {
                dma_read_parts(&bus.ram, &bus.cart, &bus.bios, addr)
            });
            bus.line_cycles += dma_cycles;
            bus.pending_pokey += dma_cycles;

            while self.bus.line_cycles < CYCLES_PER_LINE {
                if self.bus.antic.wsync {
                    // ANTIC releases RDY at cycle 104 (HBLANK of the current scanline) so DLI
                    // writes immediately after `STA WSYNC` take effect before the next scanline.
                    self.bus.antic.wsync = false;
                    if self.bus.line_cycles < 104 {
                        let rem = 104 - self.bus.line_cycles;
                        self.bus.line_cycles = 104;
                        self.bus.pending_pokey += rem;
                    } else {
                        let rem = CYCLES_PER_LINE - self.bus.line_cycles;
                        self.bus.line_cycles = CYCLES_PER_LINE;
                        self.bus.pending_pokey += rem;
                        break;
                    }
                }
                self.cpu.step(&mut self.bus);
            }
            self.bus.line_cycles = self.bus.line_cycles.saturating_sub(CYCLES_PER_LINE);
            self.bus.antic.next_scanline();
        }
        self.bus.flush_pokey();
    }

    /// Palette-index framebuffer (`320 * 240` bytes, `0..128`).
    #[must_use]
    pub fn picture(&self) -> &[u8] {
        self.bus.antic.picture()
    }

    /// Mono 16-bit POKEY audio samples for the last frame.
    #[must_use]
    pub fn audio(&self) -> &[i16] {
        self.bus.pokey.audio()
    }

    /// 16 KB main DRAM slice (for verification hashes).
    #[must_use]
    pub fn ram(&self) -> &[u8] {
        &self.bus.ram
    }

    /// Mutable 16 KB main DRAM slice (for libretro `RETRO_MEMORY_SYSTEM_RAM`).
    #[must_use]
    pub fn ram_mut(&mut self) -> &mut [u8] {
        &mut self.bus.ram
    }

    /// Enables or disables headless mode.
    pub fn set_headless(&mut self, headless: bool) {
        self.bus.antic.headless = headless;
    }

    /// Saves the complete Atari 5200 state.
    #[must_use]
    pub fn save_state(&mut self) -> Vec<u8> {
        let mut io = StateIo::save();
        self.state(&mut io);
        io.into_bytes()
    }

    /// Restores the complete Atari 5200 state; leaves the machine unchanged on failure.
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

impl Stateful for Atari5200 {
    /// Section `AT52`, version 1.
    fn state(&mut self, io: &mut StateIo) {
        if !io.loading() {
            self.bus.flush_pokey();
        }
        io.section(*b"AT52", 1, |io, _| {
            self.cpu.state(io);
            self.bus.antic.state(io);
            self.bus.gtia.state(io);
            self.bus.pokey.state(io);
            self.bus.ram.state(io);
            self.bus.cart.state(io);
            self.bus.line_cycles.state(io);
            self.bus.pot_live.state(io);
            if io.loading() {
                self.bus.pending_pokey = 0;
                self.bus.pokey_timer_irq_possible = true;
                self.bus.pokey_audc_nonzero = 0;
                self.bus.pokey_pot_possible = true;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batched_pokey_irq_matches_per_cycle_flushing_across_silent_pot_and_timer_modes() {
        let mut rom = vec![0xEAu8; 32768];
        rom[0x7FFE] = 0x00;
        rom[0x7FFF] = 0x40;
        let cart = Cartridge::load(&rom).unwrap();
        let mut batched = Bus::new(cart.clone());
        let mut exact = Bus::new(cart);

        // Phase 1: > 512 silent cycles (tests <= 256 chunking for poly17 RANDOM parity).
        for _ in 0..150 {
            for i in 0..4u16 {
                let _ = batched.read(0x4000 + i);
                let _ = exact.read(0x4000 + i);
            }
            assert!(!batched.irq());
            exact.flush_pokey();
            assert!(!exact.pokey.irq());
        }
        assert_eq!(batched.read(0xE80A), exact.read(0xE80A));

        // Phase 2: Active channel 0 audio + POTGO scan over 300 cycles.
        batched.write(0xE800, 0x10);
        batched.write(0xE801, 0xAF);
        batched.write(0xE80B, 0x00);
        exact.write(0xE800, 0x10);
        exact.write(0xE801, 0xAF);
        exact.write(0xE80B, 0x00);
        for _ in 0..75 {
            for _ in 0..4 {
                let _ = batched.read(0x4000);
                let _ = exact.read(0x4000);
            }
            let b_irq = batched.irq();
            exact.flush_pokey();
            assert_eq!(b_irq, exact.pokey.irq());
        }
        batched.flush_pokey();
        exact.flush_pokey();
        assert_eq!(batched.pokey.audio(), exact.pokey.audio());
        assert_eq!(batched.read(0xE80A), exact.read(0xE80A));

        // Phase 2b: Silent + POTGO + pending keyboard IRQ (`IRQEN = $40`, `set_key`) must still
        // match per-instruction flushing across pot-scan completion so internal dividers stay exact.
        batched.write(0xE801, 0x00); // silence channel 0
        batched.write(0xE80E, 0x40); // keyboard IRQ only (timer IRQs disabled)
        batched.write(0xE80B, 0x00); // POTGO
        batched.pokey.set_key(Some(0x18), true);
        exact.write(0xE801, 0x00);
        exact.write(0xE80E, 0x40);
        exact.write(0xE80B, 0x00);
        exact.pokey.set_key(Some(0x18), true);
        for _ in 0..40 {
            let _ = batched.read(0x4000);
            let _ = exact.read(0x4000);
            assert_eq!(batched.irq(), {
                exact.flush_pokey();
                exact.pokey.irq()
            });
        }
        batched.flush_pokey();
        exact.flush_pokey();
        let mut s_batched = StateIo::save();
        batched.pokey.state(&mut s_batched);
        let mut s_exact = StateIo::save();
        exact.pokey.state(&mut s_exact);
        assert_eq!(s_batched.into_bytes(), s_exact.into_bytes());

        // Phase 3: Enable Timer 1 IRQ (`IRQEN = $01`) and confirm `irq()` fires on exact cycle.
        batched.write(0xE800, 0x01);
        batched.write(0xE809, 0x00); // STIMER reloads channel counters from AUDF
        batched.write(0xE80E, 0x01);
        exact.write(0xE800, 0x01);
        exact.write(0xE809, 0x00);
        exact.write(0xE80E, 0x01);
        let mut fired = false;
        for _ in 0..80 {
            let _ = batched.read(0x4000);
            let _ = exact.read(0x4000);
            let b_irq = batched.irq();
            exact.flush_pokey();
            assert_eq!(b_irq, exact.pokey.irq());
            if b_irq {
                fired = true;
                break;
            }
        }
        assert!(fired, "POKEY timer 1 IRQ must fire when enabled");
    }

    #[test]
    fn bus_program_skips_stack_and_bounty_bob_hotspots() {
        let mut rom = vec![0xEAu8; 40960];
        rom[0x0000] = 0x11;
        rom[0x0001] = 0x22;
        rom[0x0002] = 0x33;
        let cart = Cartridge::load(&rom).unwrap();
        let mut bus = Bus::new(cart);
        assert_eq!(bus.program(0x4000), Some([0x11, 0x22, 0x33]));
        assert_eq!(bus.program(0x4FF6), None);
        assert_eq!(bus.program(0x4FF4), None);
        assert_eq!(bus.program(0x5FF5), None);
        assert_eq!(bus.program(0x0100), None);
        assert!(bus.program(0x0200).is_some());
        assert!(bus.program(0xF800).is_some());
    }
}
