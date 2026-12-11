//! Atari 7800 cartridge boards, A78 header parsing, and headerless hardware detection.
//!
//! Public sources: *Atari 7800 Software Guide* and the A78 header specification (v3/v4).

use std::fmt;

use forge_pokey::Pokey;
use forge_state::{StateIo, Stateful};

/// Atari 7800 cartridge board type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board {
    /// Flat ROM (`16 KB` at `$C000`, `32 KB` at `$8000`, or `48 KB` at `$4000`).
    Flat,
    /// SuperGame bank-switched (`$8000..$BFFF` switchable 16 KB bank, `$C000..$FFFF` fixed last bank).
    SuperGame,
    /// SuperGame with 16 KB extra RAM at `$4000..$7FFF`.
    SuperGameRam,
    /// SuperGame 144 KB (9 × 16 KB banks: bank 0 fixed at `$4000..$7FFF`, banks 1..8 at `$8000..$BFFF`,
    /// bank 8 fixed at `$C000..$FFFF`).
    SuperGameRom4000,
    /// Absolute Entertainment 64 KB (*F-18 Hornet*: `$4000..$7FFF` switches between banks 0 & 1
    /// on writes to `$8000`; `$8000..$FFFF` fixed banks 2 & 3).
    Absolute,
    /// Activision 128 KB (*Double Dragon*, *Rampage*: 8 × 16 KB banks switched via address bits
    /// A0..A2 on writes to `$FF80..$FF87` into `$A000..$DFFF`).
    Activision,
}

impl Board {
    /// Short human-readable board name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Flat => "Flat",
            Self::SuperGame => "SuperGame",
            Self::SuperGameRam => "SuperGame+RAM",
            Self::SuperGameRom4000 => "SuperGame+ROM4000",
            Self::Absolute => "Absolute",
            Self::Activision => "Activision",
        }
    }

    const fn id(self) -> u8 {
        match self {
            Self::Flat => 0,
            Self::SuperGame => 1,
            Self::SuperGameRam => 2,
            Self::SuperGameRom4000 => 3,
            Self::Absolute => 4,
            Self::Activision => 5,
        }
    }
}

/// Optional POKEY sound chip placement on a 7800 cartridge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PokeySlot {
    /// No POKEY on the cartridge.
    None,
    /// POKEY mapped at `$4000..$400F` (e.g. *Ballblazer*, *Commando*).
    At4000,
    /// POKEY mapped at `$0450..$045F`.
    At0450,
}

/// Atari 7800 cartridge load error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CartError {
    /// Empty or unsupported ROM size.
    BadSize(usize),
}

impl fmt::Display for CartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadSize(n) => write!(f, "unsupported Atari 7800 ROM size ({n} bytes)"),
        }
    }
}

impl std::error::Error for CartError {}

/// An Atari 7800 cartridge: ROM, mapper state, optional 16 KB RAM, and optional POKEY chip.
#[derive(Clone, Debug)]
pub struct Cartridge {
    rom: Vec<u8>,
    board: Board,
    bank: usize,
    ram: Vec<u8>,
    pokey_slot: PokeySlot,
    /// Optional on-cartridge POKEY sound chip.
    pub pokey: Option<Pokey>,
    /// Optional TV standard hint from an `.a78` header (`Some(true)` = PAL, `Some(false)` = NTSC).
    pub header_pal: Option<bool>,
}

impl Cartridge {
    /// Loads a headered `.a78` or raw `.bin` Atari 7800 ROM.
    pub fn load(data: &[u8]) -> Result<Self, CartError> {
        let (payload, board, pokey_slot, header_pal) =
            if data.len() > 128 && &data[1..10] == b"ATARI7800" {
                let hdr = &data[..128];
                let cart_type = u16::from_be_bytes([hdr[53], hdr[54]]);
                let pokey_slot = if (cart_type & 0x0001) != 0 {
                    PokeySlot::At4000
                } else if (cart_type & 0x0040) != 0 {
                    PokeySlot::At0450
                } else {
                    PokeySlot::None
                };
                let board = if (cart_type & 0x0100) != 0 {
                    Board::Absolute
                } else if (cart_type & 0x0200) != 0 {
                    Board::Activision
                } else if (cart_type & 0x0004) != 0 {
                    Board::SuperGameRam
                } else if (cart_type & 0x0008) != 0 {
                    Board::SuperGameRom4000
                } else if (cart_type & 0x0002) != 0 {
                    Board::SuperGame
                } else {
                    detect_board(&data[128..]).0
                };
                let pal = Some((hdr[57] & 0x01) != 0);
                (&data[128..], board, pokey_slot, pal)
            } else {
                let (board, pokey_slot) = detect_board(data);
                (data, board, pokey_slot, None)
            };

        if payload.len() < 4096 || payload.len() > 512 * 1024 {
            return Err(CartError::BadSize(payload.len()));
        }

        let ram_len = if board == Board::SuperGameRam { 16384 } else { 0 };
        let pokey = if pokey_slot != PokeySlot::None { Some(Pokey::new()) } else { None };
        let mut cart = Self {
            rom: payload.to_vec(),
            board,
            bank: 0,
            ram: vec![0; ram_len],
            pokey_slot,
            pokey,
            header_pal,
        };
        cart.reset();
        Ok(cart)
    }

    /// Active cartridge board type.
    #[must_use]
    pub const fn board(&self) -> Board {
        self.board
    }

    /// Optional POKEY slot.
    #[must_use]
    pub const fn pokey_slot(&self) -> PokeySlot {
        self.pokey_slot
    }

    /// Enables or disables an Expansion Module POKEY mapped at `$0450..=$045F`.
    pub fn set_xm_pokey(&mut self, enable: bool) {
        if enable && self.pokey_slot == PokeySlot::None {
            self.pokey_slot = PokeySlot::At0450;
            self.pokey = Some(Pokey::new());
        } else if !enable && self.pokey_slot == PokeySlot::At0450 {
            self.pokey_slot = PokeySlot::None;
            self.pokey = None;
        }
    }

    /// Resets volatile mapper state, extra RAM, and optional POKEY.
    pub fn reset(&mut self) {
        self.bank = 0;
        self.ram.fill(0);
        if let Some(p) = &mut self.pokey {
            p.reset();
        }
    }

    /// Reads an address in `$0450..=$045F` (POKEY@450).
    #[inline]
    pub fn read_0450(&self, address: u16) -> Option<u8> {
        if self.pokey_slot == PokeySlot::At0450 {
            self.pokey.as_ref().map(|p| p.read(address))
        } else {
            None
        }
    }

    /// Writes an address in `$0450..=$045F` (POKEY@450).
    #[inline]
    pub fn write_0450(&mut self, address: u16, value: u8) -> bool {
        if self.pokey_slot == PokeySlot::At0450
            && let Some(p) = &mut self.pokey
        {
            p.write(address, value);
            return true;
        }
        false
    }

    /// Reads from cartridge space (`$4000..=$FFFF`).
    #[inline]
    pub fn read(&self, address: u16) -> u8 {
        if self.pokey_slot == PokeySlot::At4000
            && (0x4000..0x8000).contains(&address)
            && let Some(p) = &self.pokey
        {
            return p.read(address);
        }
        let len = self.rom.len();
        match self.board {
            Board::Flat => {
                // Flat ROMs are right-aligned to `$FFFF`:
                // 48 KB -> `$4000..$FFFF`, 32 KB -> `$8000..$FFFF`, 16 KB -> `$C000..$FFFF`,
                // 8 KB -> `$E000..$FFFF`, 4 KB -> `$F000..$FFFF`.
                let base = 0x10000usize.saturating_sub(len);
                if usize::from(address) >= base {
                    self.rom[usize::from(address) - base]
                } else {
                    0xFF
                }
            }
            Board::SuperGame => {
                let num_banks = (len / 16384).max(1);
                if address >= 0xC000 {
                    let last = (num_banks - 1) * 16384;
                    self.rom[last + usize::from(address - 0xC000)]
                } else if address >= 0x8000 {
                    let b = (self.bank % num_banks) * 16384;
                    self.rom[b + usize::from(address - 0x8000)]
                } else if num_banks >= 7 {
                    // Fixed bank 6 mapped at `$4000..$7FFF` on SuperGame ROM carts without RAM.
                    let b = (num_banks - 2) * 16384;
                    self.rom[b + usize::from(address - 0x4000)]
                } else {
                    0xFF
                }
            }
            Board::SuperGameRam => {
                let num_banks = (len / 16384).max(1);
                if address >= 0xC000 {
                    let last = (num_banks - 1) * 16384;
                    self.rom[last + usize::from(address - 0xC000)]
                } else if address >= 0x8000 {
                    let b = (self.bank % num_banks) * 16384;
                    self.rom[b + usize::from(address - 0x8000)]
                } else {
                    self.ram[usize::from(address - 0x4000)]
                }
            }
            Board::SuperGameRom4000 => {
                // 144 KB (9 × 16 KB): bank 0 fixed at `$4000..$7FFF`, banks 1..8 at `$8000..$BFFF`,
                // bank 8 fixed at `$C000..$FFFF`.
                let num_banks = (len / 16384).max(1);
                if address >= 0xC000 {
                    let last = (num_banks - 1) * 16384;
                    self.rom[last + usize::from(address - 0xC000)]
                } else if address >= 0x8000 {
                    let switch_banks = num_banks.saturating_sub(1).max(1);
                    let b = (1 + (self.bank % switch_banks)) * 16384;
                    self.rom[(b + usize::from(address - 0x8000)) % len]
                } else {
                    self.rom[usize::from(address - 0x4000) % len]
                }
            }
            Board::Absolute => {
                // 64 KB: `$4000..$7FFF` = bank 0 or 1; `$8000..$BFFF` = bank 2; `$C000..$FFFF` = bank 3.
                if address >= 0x8000 {
                    self.rom[(32768 + usize::from(address - 0x8000)) % len]
                } else {
                    let b = (self.bank & 1) * 16384;
                    self.rom[(b + usize::from(address - 0x4000)) % len]
                }
            }
            Board::Activision => {
                // 128 KB (8 × 16 KB): `$A000..$DFFF` switchable 16 KB bank (`0..7`), while banks
                // 6 and 7 occupy `$4000..$9FFF` and `$E000..$FFFF` with swapped 8 KB halves:
                // - `$4000..$5FFF`: bank 6 upper (`$1A000..$1BFFF`)
                // - `$6000..$7FFF`: bank 6 lower (`$18000..$19FFF`)
                // - `$8000..$9FFF`: bank 7 upper (`$1E000..$1FFFF`)
                // - `$E000..$FFFF`: bank 7 lower (`$1C000..$1DFFF`, holds reset vector)
                let off = usize::from(address);
                if (0xA000..0xE000).contains(&address) {
                    let b = (self.bank & 7) * 16384;
                    self.rom[(b + (off - 0xA000)) % len]
                } else if address >= 0xE000 {
                    self.rom[(len.saturating_sub(16384) + (off - 0xE000)) % len]
                } else if address >= 0x8000 {
                    self.rom[(len.saturating_sub(8192) + (off - 0x8000)) % len]
                } else if address >= 0x6000 {
                    self.rom[(len.saturating_sub(32768) + (off - 0x6000)) % len]
                } else {
                    self.rom[(len.saturating_sub(24576) + (off - 0x4000)) % len]
                }
            }
        }
    }

    /// Writes to cartridge space (`$4000..=$FFFF`).
    #[inline]
    pub fn write(&mut self, address: u16, value: u8) {
        if self.pokey_slot == PokeySlot::At4000
            && (0x4000..0x8000).contains(&address)
            && let Some(p) = &mut self.pokey
        {
            p.write(address, value);
            return;
        }
        match self.board {
            Board::Flat => {}
            Board::SuperGame | Board::SuperGameRom4000 => {
                if (0x8000..0xC000).contains(&address) {
                    self.bank = usize::from(value);
                }
            }
            Board::SuperGameRam => {
                if (0x4000..0x8000).contains(&address) {
                    self.ram[usize::from(address - 0x4000)] = value;
                } else if (0x8000..0xC000).contains(&address) {
                    self.bank = usize::from(value);
                }
            }
            Board::Absolute => {
                if (0x8000..0x9000).contains(&address) {
                    self.bank = usize::from(value.wrapping_sub(1) & 1);
                }
            }
            Board::Activision => {
                if (0xFF80..=0xFF87).contains(&address) {
                    self.bank = usize::from(address & 7);
                }
            }
        }
    }
}

impl Stateful for Cartridge {
    fn state(&mut self, io: &mut StateIo) {
        io.section(*b"C780", 1, |io, _| {
            let mut board_id = self.board.id();
            board_id.state(io);
            let mut bank = self.bank as u32;
            bank.state(io);
            self.ram.state(io);
            if let Some(p) = &mut self.pokey {
                p.state(io);
            }
            if io.loading() {
                if board_id != self.board.id() {
                    io.fail("savestate 7800 board does not match loaded game");
                }
                self.bank = (bank as usize) & 0xFF;
            }
        });
    }
}

fn count_pat(haystack: &[u8], pat: &[u8]) -> usize {
    if pat.is_empty() || haystack.len() < pat.len() {
        return 0;
    }
    haystack.windows(pat.len()).filter(|w| *w == pat).count()
}

/// Detects Atari 7800 cartridge board and optional POKEY from ROM size and hardware register
/// access signatures (never by game title).
fn detect_board(rom: &[u8]) -> (Board, PokeySlot) {
    // Check for POKEY@4000 writes (`STA $4008` AUDCTL or `STA $400F` SKCTL).
    let pokey_4000 = count_pat(rom, &[0x8D, 0x08, 0x40])
        + count_pat(rom, &[0x8D, 0x0F, 0x40])
        + count_pat(rom, &[0x8E, 0x08, 0x40])
        + count_pat(rom, &[0x8E, 0x0F, 0x40]);
    let pokey = if pokey_4000 >= 2 { PokeySlot::At4000 } else { PokeySlot::None };

    let board = match rom.len() {
        0..=49152 => Board::Flat,
        65536 => {
            // Check Absolute (`STA $8000` with bank 1/2 and reset in top 32 KB).
            let abs_hits = count_pat(rom, &[0xA9, 0x01, 0x8D, 0x00, 0x80])
                + count_pat(rom, &[0xA9, 0x02, 0x8D, 0x00, 0x80]);
            if abs_hits >= 2 {
                Board::Absolute
            } else if pokey == PokeySlot::None && writes_4000_ram(rom) {
                Board::SuperGameRam
            } else {
                Board::SuperGame
            }
        }
        131072 => {
            // Activision 128 KB carts have their reset vector at 0x1DFFC (`$E000..$FFFF` = 8K[14])
            // instead of 0x1FFFC (`$0000` or `$FFFF` at 0x1FFFC), and write `$FF80..$FF87`.
            let rst_end = u16::from_le_bytes([rom[rom.len() - 4], rom[rom.len() - 3]]);
            let rst_14 = u16::from_le_bytes([rom[0x1DFFC], rom[0x1DFFD]]);
            if !(0x8000..0xFFFA).contains(&rst_end) && (0xE000..0xFFFA).contains(&rst_14) {
                Board::Activision
            } else if pokey == PokeySlot::None && is_supergame_ram(rom) {
                Board::SuperGameRam
            } else {
                Board::SuperGame
            }
        }
        147456 => Board::SuperGameRom4000,
        _ => Board::SuperGame,
    };
    (board, pokey)
}

/// Checks whether a 128 KB SuperGame ROM expects 16 KB RAM at `$4000..$7FFF` rather than fixed
/// ROM bank 6: RAM carts write into `$4000..$7FFF` while not executing code (`JSR`/`JMP`) from
/// bank 6 (`$4000..$7FFF`) in volume.
fn is_supergame_ram(rom: &[u8]) -> bool {
    let jumps40 = rom
        .windows(3)
        .filter(|w| matches!(w[0], 0x20 | 0x4C) && (0x40..=0x7F).contains(&w[2]))
        .count();
    // Games with fixed ROM bank 6 at `$4000..$7FFF` execute heavily from it (`>300` JSR/JMP).
    jumps40 < 280 && writes_4000_ram(rom)
}

/// Checks whether a SuperGame ROM writes into `$4000..$7FFF` as RAM (e.g. `STA $4000..$7FFF`,
/// `STA $40xx,X`, `STA $60xx,Y`) when no POKEY is present.
fn writes_4000_ram(rom: &[u8]) -> bool {
    let mut hits = 0usize;
    for op in [0x8D, 0x9D, 0x99, 0x8E, 0x8C] {
        for hi in 0x41u8..=0x7F {
            // Count writes to `$4100..$7FFF` (above POKEY `$4000..$400F`).
            hits += rom.windows(3).filter(|w| w[0] == op && w[2] == hi).count();
            if hits >= 8 {
                return true;
            }
        }
    }
    false
}
