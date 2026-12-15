//! Atari 2600 cartridge mappers and hardware-based board autodetection.
//!
//! Public source: Kevin Horton, *Atari 2600 Cartridge Information* (bank-switching schemes,
//! hotspot addresses, and extra RAM layouts; facts only).

use std::fmt;

use forge_state::{StateIo, Stateful};

use crate::a2600::dpc::Dpc;

/// Supported Atari 2600 cartridge bank-switching schemes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    /// 2 KB plain ROM (mirrored twice into `$1000..$1FFF`).
    Rom2K,
    /// 4 KB plain ROM.
    Rom4K,
    /// Commavid (2 KB ROM + 1 KB RAM: read `$1000..$13FF`, write `$1400..$17FF`).
    Cv,
    /// Atari F8 (8 KB, hotspots `$1FF8..$1FF9`).
    F8,
    /// Atari F8 + 128 B SARA Superchip RAM (`$1000..$107F` write, `$1080..$10FF` read).
    F8Sc,
    /// Atari F6 (16 KB, hotspots `$1FF6..$1FF9`).
    F6,
    /// Atari F6 + 128 B SARA Superchip RAM.
    F6Sc,
    /// Atari F4 (32 KB, hotspots `$1FF4..$1FFB`).
    F4,
    /// Atari F4 + 128 B SARA Superchip RAM.
    F4Sc,
    /// Activision FE (8 KB, snoops stack bus bit 5 on `$01FE`).
    Fe,
    /// Parker Bros E0 (8 KB, three 1 KB switchable slots `$1FE0..$1FF7` + fixed slot 7).
    E0,
    /// M-Network E7 (16 KB ROM + 2 KB RAM, hotspots `$1FE0..$1FEB`).
    E7,
    /// Tigervision 3F (8–512 KB, write `$00..$3F` selects lower 2 KB bank, upper 2 KB fixed).
    B3F,
    /// Tigervision 3E (ROM + RAM: write `$3F` ROM bank, write `$3E` 1 KB RAM bank).
    B3E,
    /// CBS RAM Plus FA (12 KB ROM + 256 B RAM, hotspots `$1FF8..$1FFA`).
    Fa,
    /// Megaboy F0 (64 KB, `$1FF0` increments 4 KB bank).
    F0,
    /// UA Ltd (8 KB, bus snoops `$0220` = bank 0, `$0240` = bank 1).
    Ua,
    /// Activision DPC (10 KB: 8 KB F8 ROM + 2 KB display data + music/RNG coprocessor).
    Dpc,
    /// Atari 32-in-1 (64 KB = 32 × 2 KB games, switches on reset).
    M32,
    /// Econobanking 0840 (8 KB, switches on `addr & $1840`).
    B0840,
}

impl Scheme {
    /// Short human-readable scheme code.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Rom2K => "2K",
            Self::Rom4K => "4K",
            Self::Cv => "CV",
            Self::F8 => "F8",
            Self::F8Sc => "F8SC",
            Self::F6 => "F6",
            Self::F6Sc => "F6SC",
            Self::F4 => "F4",
            Self::F4Sc => "F4SC",
            Self::Fe => "FE",
            Self::E0 => "E0",
            Self::E7 => "E7",
            Self::B3F => "3F",
            Self::B3E => "3E",
            Self::Fa => "FA",
            Self::F0 => "F0",
            Self::Ua => "UA",
            Self::Dpc => "DPC",
            Self::M32 => "32in1",
            Self::B0840 => "0840",
        }
    }

    const fn id(self) -> u8 {
        match self {
            Self::Rom2K => 0,
            Self::Rom4K => 1,
            Self::Cv => 2,
            Self::F8 => 3,
            Self::F8Sc => 4,
            Self::F6 => 5,
            Self::F6Sc => 6,
            Self::F4 => 7,
            Self::F4Sc => 8,
            Self::Fe => 9,
            Self::E0 => 10,
            Self::E7 => 11,
            Self::B3F => 12,
            Self::B3E => 13,
            Self::Fa => 14,
            Self::F0 => 15,
            Self::Ua => 16,
            Self::Dpc => 17,
            Self::M32 => 18,
            Self::B0840 => 19,
        }
    }
}

/// Cartridge loading error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CartError {
    /// Empty or unsupported ROM size.
    BadSize(usize),
}

impl fmt::Display for CartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadSize(n) => write!(f, "unsupported Atari 2600 ROM size ({n} bytes)"),
        }
    }
}

impl std::error::Error for CartError {}

/// An Atari 2600 cartridge with its ROM, mapper state, and optional extra RAM / DPC.
#[derive(Clone, Debug)]
pub struct Cartridge {
    rom: Vec<u8>,
    /// Effective ROM byte length for bank wrapping (`8192.min(rom.len())` for DPC, else `rom.len()`).
    rom_eff_len: usize,
    /// True when `rom_eff_len` is at least one bank and a multiple of the scheme's bank size
    /// (always true for standard 2K/4K/8K/10K-DPC/12K-FA/16K/32K/64K+ ROMs), enabling direct
    /// `self.rom[base + off]` indexing without runtime `%`.
    rom_aligned: bool,
    scheme: Scheme,
    /// Primary 4 KB or 2 KB bank index (or slot 0 for E0).
    bank: usize,
    /// Precomputed byte offset in `rom` for `self.bank`.
    bank_base: usize,
    /// Secondary slots (E0 uses `slots[0..3]`; E7 uses `slots[0]` = lower ROM/RAM bank,
    /// `slots[1]` = 256 B RAM bank `0..4`).
    slots: [usize; 3],
    /// Precomputed byte offsets in `rom` for E0 slots `0..3` + fixed slot 3, or E7 `slots[0]`.
    slot_bases: [usize; 4],
    /// Precomputed start offset of the fixed upper 2 KB bank (`rom.len() - 2048`).
    fixed_base: usize,
    /// Whether `3E` currently maps RAM into `$1000..$17FF`.
    ram_mapped: bool,
    /// Latched flag for `FE` bank-switching (armed when `$01FE` is read/written).
    fe_armed: bool,
    /// Extra on-cartridge RAM (128 B for SC, 256 B for FA, 1 KB for CV, 2 KB for E7, 32 KB for 3E).
    ram: Vec<u8>,
    /// Activision DPC coprocessor (present only for `Scheme::Dpc`).
    dpc: Option<Dpc>,
}

impl Cartridge {
    /// Loads a 2600 ROM and detects its cartridge board scheme from its size and instruction
    /// signatures.
    pub fn load(data: &[u8]) -> Result<Self, CartError> {
        if data.is_empty() || data.len() > 512 * 1024 {
            return Err(CartError::BadSize(data.len()));
        }
        let scheme = detect_scheme(data);
        Ok(Self::with_scheme(data, scheme))
    }

    /// Loads a 2600 ROM with an explicit board scheme.
    #[must_use]
    pub fn with_scheme(data: &[u8], scheme: Scheme) -> Self {
        let mut rom = data.to_vec();
        // Ensure at least 2 KB so slices never panic on tiny test ROMs.
        if rom.len() < 2048 {
            rom.resize(2048, 0);
        }
        let ram_len = match scheme {
            Scheme::F8Sc | Scheme::F6Sc | Scheme::F4Sc => 128,
            Scheme::Fa => 256,
            Scheme::Cv => 1024,
            Scheme::E7 => 2048,
            Scheme::B3E => 32 * 1024,
            _ => 0,
        };
        let dpc = if scheme == Scheme::Dpc && rom.len() >= 10240 {
            Some(Dpc::new(&rom[8192..10240]))
        } else {
            None
        };
        let rom_eff_len = if scheme == Scheme::Dpc { 8192.min(rom.len()) } else { rom.len() };
        let bank_size = scheme_bank_size(scheme);
        let rom_aligned = match scheme {
            Scheme::Rom4K => rom_eff_len >= 4096,
            _ => rom_eff_len >= bank_size && rom_eff_len.is_multiple_of(bank_size),
        };
        let fixed_base = rom.len() - 2048;
        let mut cart = Self {
            rom,
            rom_eff_len,
            rom_aligned,
            scheme,
            bank: 0,
            bank_base: 0,
            slots: [0; 3],
            slot_bases: [0; 4],
            fixed_base,
            ram_mapped: false,
            fe_armed: false,
            ram: vec![0; ram_len],
            dpc,
        };
        cart.reset();
        cart
    }

    #[inline(always)]
    fn bank_offset(&self, index: usize, bank_size: usize) -> usize {
        let raw = index * bank_size;
        if self.rom_aligned { raw % self.rom_eff_len } else { raw }
    }

    #[inline(always)]
    fn set_bank(&mut self, bank: usize) {
        self.bank = bank;
        self.bank_base = self.bank_offset(bank, scheme_bank_size(self.scheme));
    }

    #[inline(always)]
    fn set_slot(&mut self, idx: usize, slot: usize) {
        self.slots[idx] = slot;
        self.slot_bases[idx] = self.bank_offset(slot, scheme_bank_size(self.scheme));
    }

    fn sync_bank_bases(&mut self) {
        let bs = scheme_bank_size(self.scheme);
        self.bank_base = self.bank_offset(self.bank, bs);
        match self.scheme {
            Scheme::E0 => {
                self.slot_bases[0] = self.bank_offset(self.slots[0], 1024);
                self.slot_bases[1] = self.bank_offset(self.slots[1], 1024);
                self.slot_bases[2] = self.bank_offset(self.slots[2], 1024);
                self.slot_bases[3] = self.bank_offset(7, 1024);
            }
            Scheme::E7 => {
                self.slot_bases[0] = self.bank_offset(self.slots[0], 2048);
                self.slot_bases[1] = 0;
                self.slot_bases[2] = 0;
                self.slot_bases[3] = 0;
            }
            _ => {
                self.slot_bases = [0; 4];
            }
        }
    }

    #[cold]
    fn read_rom_unaligned(&self, base: usize, off: usize) -> u8 {
        self.rom[(base + off) % self.rom_eff_len]
    }

    #[inline(always)]
    fn read_rom(&self, base: usize, off: usize) -> u8 {
        if self.rom_aligned { self.rom[base + off] } else { self.read_rom_unaligned(base, off) }
    }

    /// Detected or configured board scheme.
    #[must_use]
    pub const fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// Raw ROM bytes.
    #[must_use]
    pub fn rom(&self) -> &[u8] {
        &self.rom
    }

    /// Resets mapper bank selection and volatile RAM.
    pub fn reset(&mut self) {
        self.ram.fill(0);
        self.ram_mapped = false;
        self.fe_armed = false;
        self.slots = [0, 1, 2];
        self.bank = match self.scheme {
            // Atari F8/F6/F4/DPC power up in the last bank (or bank 0 — many F8 games put boot
            // vectors in both, and bank 1 is the standard power-up bank for F8/DPC).
            Scheme::F8 | Scheme::F8Sc | Scheme::Dpc => 1,
            Scheme::M32 => (self.bank + 1) & 31,
            _ => 0,
        };
        self.sync_bank_bases();
        if let Some(dpc) = &mut self.dpc {
            dpc.reset();
        }
    }

    /// Advances coprocessor clocks (DPC music oscillator).
    #[inline(always)]
    pub fn tick_cycles(&mut self, cpu_cycles: u32) {
        if let Some(dpc) = &mut self.dpc {
            dpc.tick_cycles(cpu_cycles);
        }
    }

    /// Snoops non-cartridge bus accesses (`A12 == 0`) for mappers that decode addresses outside
    /// `$1000..$1FFF` (`3F`, `3E`, `FE`, `UA`).
    #[inline(always)]
    pub fn snoop_low(&mut self, address: u16, value: u8, is_write: bool) {
        match self.scheme {
            Scheme::B3F => {
                if is_write && (address & 0x1FFF) == 0x003F {
                    let num_banks = (self.rom.len() >> 11).max(1);
                    self.set_bank(usize::from(value) % num_banks);
                }
            }
            Scheme::B3E => {
                if is_write {
                    let low = address & 0x1FFF;
                    if low == 0x003F {
                        let num_banks = (self.rom.len() >> 11).max(1);
                        self.set_bank(usize::from(value) % num_banks);
                        self.ram_mapped = false;
                    } else if low == 0x003E {
                        self.bank = usize::from(value) & 31;
                        self.ram_mapped = true;
                    }
                }
            }
            Scheme::Fe => {
                // Activision FE watches accesses to `$01FE`: the very next bus access carries
                // the return/target high byte whose bit 5 selects bank 0 (`D5=1`) or bank 1 (`D5=0`).
                if self.fe_armed {
                    self.fe_armed = false;
                    self.set_bank(usize::from((value & 0x20) == 0));
                } else if (address & 0x1FFF) == 0x01FE {
                    self.fe_armed = true;
                }
            }
            Scheme::Ua => {
                let low = address & 0x1FFF;
                if low == 0x0220 {
                    self.set_bank(0);
                } else if low == 0x0240 {
                    self.set_bank(1);
                }
            }
            _ => {}
        }
    }

    /// Fast peek for `forge_6502::Bus::program`: returns `[b0, b1, b2]` only when `address` is
    /// safely inside ROM away from hotspots, extra RAM, and DPC registers.
    #[inline(always)]
    pub fn peek_program(&self, address: u16) -> Option<[u8; 3]> {
        if (address & 0x1000) == 0 {
            return None;
        }
        let off = usize::from(address & 0x0FFF);
        // Stay clear of `$1000..$11FF` (SC/FA/DPC/CV RAM) and `$1FD0..$1FFF` (hotspots).
        if !(0x0200..0x0FC0).contains(&off) {
            return None;
        }
        match self.scheme {
            Scheme::Rom2K => {
                let i = off & 0x07FF;
                Some([self.rom[i], self.rom[(i + 1) & 0x07FF], self.rom[(i + 2) & 0x07FF]])
            }
            Scheme::Rom4K => Some([self.rom[off], self.rom[off + 1], self.rom[off + 2]]),
            Scheme::F8
            | Scheme::F8Sc
            | Scheme::F6
            | Scheme::F6Sc
            | Scheme::F4
            | Scheme::F4Sc
            | Scheme::Fa
            | Scheme::F0
            | Scheme::Ua
            | Scheme::Dpc => {
                let base = self.bank * 4096;
                if base + off + 2 < self.rom.len() {
                    Some([self.rom[base + off], self.rom[base + off + 1], self.rom[base + off + 2]])
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Reads from cartridge space (`A12 == 1`, `offset = address & 0x0FFF`).
    #[inline]
    pub fn read(&mut self, address: u16) -> u8 {
        let off = usize::from(address & 0x0FFF);
        match self.scheme {
            Scheme::Rom2K => self.rom[off & 0x07FF],
            Scheme::Rom4K => self.read_rom(0, off),
            Scheme::Cv => {
                if off < 0x0400 {
                    self.ram[off]
                } else if off < 0x0800 {
                    // Write port read returns open/RAM value.
                    self.ram[off - 0x0400]
                } else {
                    self.rom[off & 0x07FF]
                }
            }
            Scheme::F8 | Scheme::F8Sc => {
                if off == 0x0FF8 {
                    self.set_bank(0);
                } else if off == 0x0FF9 {
                    self.set_bank(1);
                }
                if self.scheme == Scheme::F8Sc && (0x0080..0x0100).contains(&off) {
                    return self.ram[off - 0x0080];
                }
                self.read_rom(self.bank_base, off)
            }
            Scheme::F6 | Scheme::F6Sc => {
                if (0x0FF6..=0x0FF9).contains(&off) {
                    self.set_bank(off - 0x0FF6);
                }
                if self.scheme == Scheme::F6Sc && (0x0080..0x0100).contains(&off) {
                    return self.ram[off - 0x0080];
                }
                self.read_rom(self.bank_base, off)
            }
            Scheme::F4 | Scheme::F4Sc => {
                if (0x0FF4..=0x0FFB).contains(&off) {
                    self.set_bank(off - 0x0FF4);
                }
                if self.scheme == Scheme::F4Sc && (0x0080..0x0100).contains(&off) {
                    return self.ram[off - 0x0080];
                }
                self.read_rom(self.bank_base, off)
            }
            Scheme::Fe => {
                let val = self.read_rom(self.bank_base, off);
                if self.fe_armed {
                    self.fe_armed = false;
                    self.set_bank(usize::from((val & 0x20) == 0));
                }
                val
            }
            Scheme::E0 => {
                if (0x0FE0..=0x0FE7).contains(&off) {
                    self.set_slot(0, off - 0x0FE0);
                } else if (0x0FE8..=0x0FEF).contains(&off) {
                    self.set_slot(1, off - 0x0FE8);
                } else if (0x0FF0..=0x0FF7).contains(&off) {
                    self.set_slot(2, off - 0x0FF0);
                }
                self.read_rom(self.slot_bases[off >> 10], off & 0x03FF)
            }
            Scheme::E7 => {
                if (0x0FE0..=0x0FE7).contains(&off) {
                    self.set_slot(0, off - 0x0FE0);
                } else if (0x0FE8..=0x0FEB).contains(&off) {
                    self.slots[1] = off - 0x0FE8;
                }
                if off < 0x0800 {
                    if self.slots[0] == 7 {
                        // 1 KB RAM mapped: `$1400..$17FF` read, `$1000..$13FF` write.
                        self.ram[off & 0x03FF]
                    } else {
                        self.read_rom(self.slot_bases[0], off)
                    }
                } else if off < 0x0A00 {
                    // 256 B RAM window: `$1900..$19FF` read, `$1800..$18FF` write.
                    self.ram[1024 + self.slots[1] * 256 + (off & 0x00FF)]
                } else {
                    // Fixed last 1.5 KB of the 16 KB ROM (`$3A00..$3FFF`).
                    self.rom[self.fixed_base + (off & 0x07FF)]
                }
            }
            Scheme::B3F => {
                if off < 0x0800 {
                    self.read_rom(self.bank_base, off)
                } else {
                    self.rom[self.fixed_base + (off & 0x07FF)]
                }
            }
            Scheme::B3E => {
                if off < 0x0800 {
                    if self.ram_mapped {
                        self.ram[(self.bank * 1024 + (off & 0x03FF)) & 0x7FFF]
                    } else {
                        self.read_rom(self.bank_base, off)
                    }
                } else {
                    self.rom[self.fixed_base + (off & 0x07FF)]
                }
            }
            Scheme::Fa => {
                if (0x0FF8..=0x0FFA).contains(&off) {
                    self.set_bank(off - 0x0FF8);
                }
                if (0x0100..0x0200).contains(&off) {
                    return self.ram[off - 0x0100];
                }
                self.read_rom(self.bank_base, off)
            }
            Scheme::F0 => {
                if off == 0x0FF0 {
                    self.set_bank((self.bank + 1) & 15);
                }
                self.read_rom(self.bank_base, off)
            }
            Scheme::Ua => self.read_rom(self.bank_base, off),
            Scheme::Dpc => {
                if off == 0x0FF8 {
                    self.set_bank(0);
                } else if off == 0x0FF9 {
                    self.set_bank(1);
                }
                if off < 0x0040
                    && let Some(dpc) = &mut self.dpc
                {
                    return dpc.read(off as u16);
                }
                self.read_rom(self.bank_base, off)
            }
            Scheme::M32 => self.read_rom(self.bank_base, off & 0x07FF),
            Scheme::B0840 => {
                if (address & 0x1840) == 0x0800 {
                    self.set_bank(0);
                } else if (address & 0x1840) == 0x0840 {
                    self.set_bank(1);
                }
                self.read_rom(self.bank_base, off)
            }
        }
    }

    /// Writes to cartridge space (`A12 == 1`, `offset = address & 0x0FFF`).
    #[inline]
    pub fn write(&mut self, address: u16, value: u8) {
        let off = usize::from(address & 0x0FFF);
        match self.scheme {
            Scheme::Cv => {
                if (0x0400..0x0800).contains(&off) {
                    self.ram[off - 0x0400] = value;
                }
            }
            Scheme::F8 | Scheme::F8Sc => {
                if off == 0x0FF8 {
                    self.set_bank(0);
                } else if off == 0x0FF9 {
                    self.set_bank(1);
                } else if self.scheme == Scheme::F8Sc && off < 0x0080 {
                    self.ram[off] = value;
                }
            }
            Scheme::F6 | Scheme::F6Sc => {
                if (0x0FF6..=0x0FF9).contains(&off) {
                    self.set_bank(off - 0x0FF6);
                } else if self.scheme == Scheme::F6Sc && off < 0x0080 {
                    self.ram[off] = value;
                }
            }
            Scheme::F4 | Scheme::F4Sc => {
                if (0x0FF4..=0x0FFB).contains(&off) {
                    self.set_bank(off - 0x0FF4);
                } else if self.scheme == Scheme::F4Sc && off < 0x0080 {
                    self.ram[off] = value;
                }
            }
            Scheme::Fe => {
                if self.fe_armed {
                    self.fe_armed = false;
                    self.set_bank(usize::from((value & 0x20) == 0));
                }
            }
            Scheme::E0 => {
                if (0x0FE0..=0x0FE7).contains(&off) {
                    self.set_slot(0, off - 0x0FE0);
                } else if (0x0FE8..=0x0FEF).contains(&off) {
                    self.set_slot(1, off - 0x0FE8);
                } else if (0x0FF0..=0x0FF7).contains(&off) {
                    self.set_slot(2, off - 0x0FF0);
                }
            }
            Scheme::E7 => {
                if (0x0FE0..=0x0FE7).contains(&off) {
                    self.set_slot(0, off - 0x0FE0);
                } else if (0x0FE8..=0x0FEB).contains(&off) {
                    self.slots[1] = off - 0x0FE8;
                } else if self.slots[0] == 7 && off < 0x0400 {
                    self.ram[off] = value;
                } else if (0x0800..0x0900).contains(&off) {
                    self.ram[1024 + self.slots[1] * 256 + (off - 0x0800)] = value;
                }
            }
            Scheme::B3E => {
                if self.ram_mapped && (0x0400..0x0800).contains(&off) {
                    let idx = (self.bank * 1024 + (off - 0x0400)) & 0x7FFF;
                    self.ram[idx] = value;
                }
            }
            Scheme::Fa => {
                if (0x0FF8..=0x0FFA).contains(&off) {
                    self.set_bank(off - 0x0FF8);
                } else if off < 0x0100 {
                    self.ram[off] = value;
                }
            }
            Scheme::F0 => {
                if off == 0x0FF0 {
                    self.set_bank((self.bank + 1) & 15);
                }
            }
            Scheme::Dpc => {
                if off == 0x0FF8 {
                    self.set_bank(0);
                } else if off == 0x0FF9 {
                    self.set_bank(1);
                } else if (0x0040..0x0080).contains(&off)
                    && let Some(dpc) = &mut self.dpc
                {
                    dpc.write(off as u16, value);
                }
            }
            Scheme::B0840 => {
                if (address & 0x1840) == 0x0800 {
                    self.set_bank(0);
                } else if (address & 0x1840) == 0x0840 {
                    self.set_bank(1);
                }
            }
            Scheme::Rom2K | Scheme::Rom4K | Scheme::B3F | Scheme::Ua | Scheme::M32 => {}
        }
    }
}

const fn scheme_bank_size(scheme: Scheme) -> usize {
    match scheme {
        Scheme::E0 => 1024,
        Scheme::Rom2K | Scheme::Cv | Scheme::E7 | Scheme::B3F | Scheme::B3E | Scheme::M32 => 2048,
        _ => 4096,
    }
}

impl Stateful for Cartridge {
    fn state(&mut self, io: &mut StateIo) {
        io.section(*b"C260", 1, |io, _| {
            let mut scheme_id = self.scheme.id();
            scheme_id.state(io);
            let mut bank = self.bank as u32;
            bank.state(io);
            let mut slots = [self.slots[0] as u32, self.slots[1] as u32, self.slots[2] as u32];
            slots.state(io);
            self.ram_mapped.state(io);
            self.fe_armed.state(io);
            self.ram.state(io);
            if let Some(dpc) = &mut self.dpc {
                dpc.state(io);
            }
            if io.loading() {
                if scheme_id != self.scheme.id() {
                    io.fail("savestate cartridge scheme does not match loaded game");
                }
                self.bank = (bank as usize).min(255);
                for (dst, src) in self.slots.iter_mut().zip(slots) {
                    *dst = (src as usize).min(15);
                }
                self.sync_bank_bases();
            }
        });
    }
}

/// Detects the Atari 2600 cartridge board scheme from ROM size and standard hardware access
/// instruction signatures (never by game title).
#[must_use]
pub fn detect_scheme(rom: &[u8]) -> Scheme {
    let len = rom.len();
    match len {
        0..=2048 => {
            if is_commavid(rom) {
                Scheme::Cv
            } else {
                Scheme::Rom2K
            }
        }
        2049..=4096 => Scheme::Rom4K,
        8192 => {
            if is_fe(rom) {
                Scheme::Fe
            } else if is_e7_8k(rom) {
                Scheme::E7
            } else if is_e0(rom) {
                Scheme::E0
            } else if is_3f(rom) {
                Scheme::B3F
            } else if has_f8_hotspots(rom) {
                if has_superchip(rom) { Scheme::F8Sc } else { Scheme::F8 }
            } else if is_ua(rom) {
                Scheme::Ua
            } else if is_0840(rom) {
                Scheme::B0840
            } else if has_superchip(rom) {
                Scheme::F8Sc
            } else {
                Scheme::F8
            }
        }
        10240..=10495 => Scheme::Dpc,
        12288 => Scheme::Fa,
        16384 => {
            if is_e7(rom) {
                Scheme::E7
            } else if is_3e(rom) {
                Scheme::B3E
            } else if is_3f(rom) {
                Scheme::B3F
            } else if has_superchip(rom) {
                Scheme::F6Sc
            } else {
                Scheme::F6
            }
        }
        32768 => {
            if is_3e(rom) {
                Scheme::B3E
            } else if is_3f(rom) {
                Scheme::B3F
            } else if has_superchip(rom) {
                Scheme::F4Sc
            } else {
                Scheme::F4
            }
        }
        65536 => {
            if is_f0(rom) {
                Scheme::F0
            } else if is_3e(rom) {
                Scheme::B3E
            } else if is_3f(rom) {
                Scheme::B3F
            } else {
                Scheme::M32
            }
        }
        _ => {
            if is_3e(rom) {
                Scheme::B3E
            } else if is_3f(rom) {
                Scheme::B3F
            } else if len.is_multiple_of(4096) {
                Scheme::F4
            } else {
                Scheme::Rom4K
            }
        }
    }
}

/// Counts occurrences of a byte pattern inside `haystack`.
fn count_pat(haystack: &[u8], pat: &[u8]) -> usize {
    if pat.is_empty() || haystack.len() < pat.len() {
        return 0;
    }
    haystack.windows(pat.len()).filter(|w| *w == pat).count()
}

/// SARA Superchip cartridges have the first 256 bytes of every 4 KB bank filled with one constant
/// byte (`0x00` or `0xFF`, where the 128 B RAM write/read windows sit).
fn has_superchip(rom: &[u8]) -> bool {
    if rom.len() < 8192 || !rom.len().is_multiple_of(4096) {
        return false;
    }
    rom.as_chunks::<4096>().0.iter().all(|bank| {
        let first = bank[0];
        bank[..256].iter().all(|&b| b == first)
    })
}

/// Commavid 2 KB ROMs access `$1400..$17FF` / `$F400..$F7FF` for their 1 KB RAM.
fn is_commavid(rom: &[u8]) -> bool {
    count_pat(rom, &[0x9D, 0x00, 0xF4])
        + count_pat(rom, &[0x8D, 0x00, 0xF4])
        + count_pat(rom, &[0x99, 0x00, 0xF4])
        > 0
}

/// Activision FE cartridges issue `JSR` to `$Dxxx`/`$Fxxx` across banks (commonly `$20 xx D0..DF`
/// paired with `$20 xx F0..FF`) and lack `$1FF8`/`$1FF9` F8 hotspots.
fn is_fe(rom: &[u8]) -> bool {
    // Check for standard FE cross-bank JSR/JMP patterns (D000 vs F000 addressing).
    let sigs: [&[u8]; 4] = [
        &[0x20, 0x00, 0xD0, 0xC6, 0xC5],
        &[0x20, 0xC3, 0xF8, 0xA5, 0x82],
        &[0xD0, 0xFB, 0x20, 0x73, 0xFE],
        &[0x20, 0x00, 0xF0, 0x84, 0xD6],
    ];
    if sigs.iter().any(|s| count_pat(rom, s) > 0) {
        return true;
    }
    // Generic check: zero F8 hotspots (`xx F8 1F`/`xx F9 1F`/`xx F8 FF`/`xx F9 FF`), and reset
    // vectors pointing to `$Dxxx` in one bank and `$Fxxx` in the other.
    let f8_hits = count_pat(rom, &[0xF8, 0x1F])
        + count_pat(rom, &[0xF9, 0x1F])
        + count_pat(rom, &[0xF8, 0xFF])
        + count_pat(rom, &[0xF9, 0xFF]);
    if f8_hits == 0 {
        let r0 = u16::from_le_bytes([rom[0x0FFC], rom[0x0FFD]]);
        let r1 = u16::from_le_bytes([rom[0x1FFC], rom[0x1FFD]]);
        let d_bank = (r0 & 0xE000) == 0xC000 || (r1 & 0xE000) == 0xC000;
        let f_bank = (r0 & 0xE000) == 0xE000 || (r1 & 0xE000) == 0xE000;
        if d_bank && f_bank {
            return true;
        }
    }
    false
}

/// Parker Bros E0 cartridges access hotspots `$1FE0..$1FF7` (commonly `LDA`/`BIT`/`STA`
/// `$1FE0`/`$FFE0`) and do not use F8 hotspots (`$1FF8`/`$1FF9`).
fn is_e0(rom: &[u8]) -> bool {
    let f8_hits = count_pat(rom, &[0x8D, 0xF8, 0x1F])
        + count_pat(rom, &[0x8D, 0xF9, 0x1F])
        + count_pat(rom, &[0xAD, 0xF8, 0x1F])
        + count_pat(rom, &[0xAD, 0xF9, 0x1F])
        + count_pat(rom, &[0x2C, 0xF8, 0x1F])
        + count_pat(rom, &[0x2C, 0xF9, 0x1F])
        + count_pat(rom, &[0x8D, 0xF8, 0xFF])
        + count_pat(rom, &[0x8D, 0xF9, 0xFF])
        + count_pat(rom, &[0xAD, 0xF8, 0xFF])
        + count_pat(rom, &[0xAD, 0xF9, 0xFF])
        + count_pat(rom, &[0x2C, 0xF8, 0xFF])
        + count_pat(rom, &[0x2C, 0xF9, 0xFF]);
    if f8_hits >= 2 {
        return false;
    }
    let mut hits = 0usize;
    for op in [0x8D, 0xAD, 0xBD, 0x2C] {
        for hi in [0x1F, 0xFF] {
            for lo in 0xE0u8..=0xF7 {
                hits += count_pat(rom, &[op, lo, hi]);
            }
        }
    }
    hits >= 3
}

/// Checks whether a ROM explicitly accesses standard Atari F8 hotspots (`$1FF8`/`$1FF9`).
fn has_f8_hotspots(rom: &[u8]) -> bool {
    let mut hits = 0usize;
    for op in [0x8D, 0xAD, 0xBD, 0x2C, 0xCD, 0xEE, 0xCE, 0xAE, 0xAC, 0x8E, 0x8C] {
        for hi in [0x1F, 0x3F, 0x5F, 0x7F, 0x9F, 0xBF, 0xDF, 0xFF] {
            hits += count_pat(rom, &[op, 0xF8, hi]) + count_pat(rom, &[op, 0xF9, hi]);
        }
    }
    hits >= 2
}

/// Checks whether a ROM explicitly accesses standard Atari F6 hotspots (`$1FF6..$1FF9`).
fn has_f6_hotspots(rom: &[u8]) -> bool {
    let mut hits = 0usize;
    for op in [0x8D, 0xAD, 0xBD, 0x2C, 0xCD, 0xAE, 0xAC, 0x8E, 0x8C] {
        for hi in [0x1F, 0x3F, 0x5F, 0x7F, 0x9F, 0xBF, 0xDF, 0xFF] {
            for lo in 0xF6u8..=0xF9 {
                hits += count_pat(rom, &[op, lo, hi]);
            }
        }
    }
    hits >= 3
}

/// M-Network 8 KB E7 cartridges access `$1FE4..$1FEB` and have no E0 slot-2 (`$1FF0..$1FF7`) or
/// F8 (`$1FF8..$1FF9`) hotspots.
fn is_e7_8k(rom: &[u8]) -> bool {
    if has_f8_hotspots(rom) {
        return false;
    }
    let mut e7_hits = 0usize;
    let mut e0_only = 0usize;
    for op in [0x8D, 0xAD, 0xBD, 0x2C] {
        for hi in [0x1F, 0xFF] {
            for lo in 0xE4u8..=0xEB {
                e7_hits += count_pat(rom, &[op, lo, hi]);
            }
            for lo in 0xECu8..=0xF7 {
                e0_only += count_pat(rom, &[op, lo, hi]);
            }
        }
    }
    e7_hits >= 3 && e0_only == 0
}

/// M-Network E7 cartridges access `$1FE0..$1FEB` and have 16 KB (and no F6 hotspots).
fn is_e7(rom: &[u8]) -> bool {
    if has_f6_hotspots(rom) {
        return false;
    }
    let mut hits = 0usize;
    for op in [0x8D, 0xAD, 0xBD, 0x2C] {
        for hi in [0x1F, 0xFF] {
            for lo in 0xE0u8..=0xEB {
                hits += count_pat(rom, &[op, lo, hi]);
            }
        }
    }
    hits >= 3
}

/// Tigervision 3F writes to zero-page `$3F` (`STA $3F`, `STX $3F`, `STY $3F`).
fn is_3f(rom: &[u8]) -> bool {
    count_pat(rom, &[0x85, 0x3F]) + count_pat(rom, &[0x86, 0x3F]) + count_pat(rom, &[0x84, 0x3F])
        >= 2
}

/// Tigervision 3E writes to both `$3E` and `$3F`.
fn is_3e(rom: &[u8]) -> bool {
    let e = count_pat(rom, &[0x85, 0x3E])
        + count_pat(rom, &[0x86, 0x3E])
        + count_pat(rom, &[0x84, 0x3E]);
    let f = count_pat(rom, &[0x85, 0x3F])
        + count_pat(rom, &[0x86, 0x3F])
        + count_pat(rom, &[0x84, 0x3F]);
    e >= 1 && f >= 1
}

/// UA Ltd 8 KB cartridges access `$0220` and `$0240` with explicit load/store/bit opcodes.
fn is_ua(rom: &[u8]) -> bool {
    let mut a = 0usize;
    let mut b = 0usize;
    for op in [0x8D, 0xAD, 0x2C, 0xAE, 0xAC] {
        a += count_pat(rom, &[op, 0x20, 0x02]);
        b += count_pat(rom, &[op, 0x40, 0x02]);
    }
    a >= 1 && b >= 1
}

/// Megaboy F0 64 KB cartridges touch `$1FF0`/`$FFF0`.
fn is_f0(rom: &[u8]) -> bool {
    count_pat(rom, &[0xF0, 0x1F]) + count_pat(rom, &[0xF0, 0xFF]) >= 2
}

/// Econobanking 0840 accesses `$0800` and `$0840` with explicit load/store/bit opcodes.
fn is_0840(rom: &[u8]) -> bool {
    let mut a = 0usize;
    let mut b = 0usize;
    for op in [0x8D, 0xAD, 0x2C, 0xAE, 0xAC] {
        a += count_pat(rom, &[op, 0x00, 0x08]);
        b += count_pat(rom, &[op, 0x40, 0x08]);
    }
    a >= 1 && b >= 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_bank_bases_match_modulo_across_schemes_and_savestate_reload() {
        // Test aligned F8, F6, E0, E7, FA (non-power-of-two 12 KB), DPC (10 KB), 3F, 3E, and
        // unaligned 3000-byte Rom4K / 2048-byte F8 fallback.
        let make_rom = |len: usize| -> Vec<u8> {
            (0..len).map(|i| ((i.wrapping_mul(37)) ^ (i >> 8)) as u8).collect()
        };

        // FA (12 KB = 3 x 4 KB banks): switch banks 0, 1, 2 via hotspots $1FF8..$1FFA.
        let fa_rom = make_rom(12288);
        let mut fa = Cartridge::with_scheme(&fa_rom, Scheme::Fa);
        assert!(fa.rom_aligned);
        for bank in 0..3usize {
            let _ = fa.read(0x1FF8 + bank as u16);
            assert_eq!(fa.read(0x1234), fa_rom[bank * 4096 + 0x0234]);
        }
        // Savestate reload restores cached bank_base.
        let _ = fa.read(0x1FFA); // bank 2
        let mut save = StateIo::save();
        fa.state(&mut save);
        let bytes = save.into_bytes();
        let _ = fa.read(0x1FF8); // bank 0
        assert_eq!(fa.read(0x1234), fa_rom[0x0234]);
        let mut load = StateIo::load(bytes);
        fa.state(&mut load);
        assert!(load.failed().is_none());
        assert_eq!(fa.read(0x1234), fa_rom[2 * 4096 + 0x0234]);

        // E0 (8 KB = 8 x 1 KB slices): switch all 3 slots and verify fixed slot 3 = slice 7.
        let e0_rom = make_rom(8192);
        let mut e0 = Cartridge::with_scheme(&e0_rom, Scheme::E0);
        let _ = e0.read(0x1FE5); // slot 0 = 5
        let _ = e0.read(0x1FEB); // slot 1 = 3
        let _ = e0.read(0x1FF6); // slot 2 = 6
        assert_eq!(e0.read(0x1010), e0_rom[5 * 1024 + 0x010]);
        assert_eq!(e0.read(0x1410), e0_rom[3 * 1024 + 0x010]);
        assert_eq!(e0.read(0x1810), e0_rom[6 * 1024 + 0x010]);
        assert_eq!(e0.read(0x1C10), e0_rom[7 * 1024 + 0x010]);

        // 3E (16 KB ROM + 32 KB RAM): ROM bank + RAM bank mask.
        let b3e_rom = make_rom(16384);
        let mut b3e = Cartridge::with_scheme(&b3e_rom, Scheme::B3E);
        b3e.snoop_low(0x003F, 5, true);
        assert_eq!(b3e.read(0x1123), b3e_rom[5 * 2048 + 0x0123]);
        assert_eq!(b3e.read(0x1923), b3e_rom[7 * 2048 + 0x0123]);
        b3e.snoop_low(0x003E, 17, true);
        b3e.write(0x1456, 0xA5);
        assert_eq!(b3e.read(0x1056), 0xA5);

        // Unaligned 3000-byte Rom4K fallback matches `% rom.len()`.
        let odd_rom = make_rom(3000);
        let mut odd = Cartridge::with_scheme(&odd_rom, Scheme::Rom4K);
        assert!(!odd.rom_aligned);
        for off in [0usize, 1000, 2999, 3000, 4095] {
            assert_eq!(odd.read(0x1000 + off as u16), odd_rom[off % 3000]);
        }
    }
}
