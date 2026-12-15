//! Atari 5200 cartridge loading and bank switching (`4K`, `8K`, `16K` 1-chip and 2-chip, `32K`,
//! and `40K` Bounty Bob Strikes Back).

use std::fmt;

use forge_state::{StateIo, Stateful};

/// Atari 5200 cartridge mapping scheme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mapping {
    /// 4 KB mirrored 8× across `$4000..$BFFF`.
    Rom4K,
    /// 8 KB mirrored 4× across `$4000..$BFFF`.
    Rom8K,
    /// 16 KB 1-chip: `$4000..$7FFF` mirrored to `$8000..$BFFF`.
    Rom16KOneChip,
    /// 16 KB 2-chip: first 8 KB mirrored at `$4000..$7FFF`, second 8 KB mirrored at `$8000..$BFFF`.
    Rom16KTwoChip,
    /// 32 KB flat across `$4000..$BFFF`.
    Rom32K,
    /// 40 KB (*Bounty Bob Strikes Back!*): two switchable 4 KB banks at `$4000`/`$5000` plus
    /// fixed 16 KB at `$8000..$BFFF`.
    BountyBob40K,
}

impl Mapping {
    /// Human-readable board name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Rom4K => "4K",
            Self::Rom8K => "8K",
            Self::Rom16KOneChip => "16K-1chip",
            Self::Rom16KTwoChip => "16K-2chip",
            Self::Rom32K => "32K",
            Self::BountyBob40K => "40K-BBSB",
        }
    }

    const fn id(self) -> u8 {
        match self {
            Self::Rom4K => 0,
            Self::Rom8K => 1,
            Self::Rom16KOneChip => 2,
            Self::Rom16KTwoChip => 3,
            Self::Rom32K => 4,
            Self::BountyBob40K => 5,
        }
    }
}

/// Atari 5200 cartridge load error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CartError {
    /// Unsupported ROM size.
    BadSize(usize),
}

impl fmt::Display for CartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadSize(n) => write!(f, "unsupported Atari 5200 ROM size ({n} bytes)"),
        }
    }
}

impl std::error::Error for CartError {}

#[derive(Clone, Debug)]
enum Backing {
    /// Pre-mirrored 32 KB flat image covering `$4000..=$BFFF` (4K, 8K, 16K 1-chip/2-chip, 32K).
    Flat(Box<[u8; 32768]>),
    /// 40 KB Bounty Bob Strikes Back! ROM image (banked `$4000`/`$5000`, fixed `$8000..=$BFFF`).
    BountyBob(Box<[u8; 40960]>),
}

/// An Atari 5200 cartridge.
#[derive(Clone, Debug)]
pub struct Cartridge {
    backing: Backing,
    mapping: Mapping,
    /// Bounty Bob switchable 4 KB banks (`banks[0]` at `$4000`, `banks[1]` at `$5000`).
    banks: [usize; 2],
}

impl Cartridge {
    /// Loads a `.a52` / raw Atari 5200 cartridge ROM.
    pub fn load(data: &[u8]) -> Result<Self, CartError> {
        let mapping = match data.len() {
            4096 => Mapping::Rom4K,
            8192 => Mapping::Rom8K,
            16384 => detect_16k_mapping(data),
            32768 => Mapping::Rom32K,
            40960 => Mapping::BountyBob40K,
            n => return Err(CartError::BadSize(n)),
        };
        let backing = match mapping {
            Mapping::BountyBob40K => {
                let mut rom = vec![0u8; 40960].into_boxed_slice();
                rom.copy_from_slice(data);
                Backing::BountyBob(rom.try_into().expect("40960 bytes"))
            }
            _ => {
                let mut flat = vec![0u8; 32768].into_boxed_slice();
                match mapping {
                    Mapping::Rom4K => {
                        for chunk in flat.as_chunks_mut::<4096>().0 {
                            chunk.copy_from_slice(data);
                        }
                    }
                    Mapping::Rom8K => {
                        for chunk in flat.as_chunks_mut::<8192>().0 {
                            chunk.copy_from_slice(data);
                        }
                    }
                    Mapping::Rom16KOneChip => {
                        flat[..16384].copy_from_slice(data);
                        flat[16384..].copy_from_slice(data);
                    }
                    Mapping::Rom16KTwoChip => {
                        flat[0x0000..0x2000].copy_from_slice(&data[..0x2000]);
                        flat[0x2000..0x4000].copy_from_slice(&data[..0x2000]);
                        flat[0x4000..0x6000].copy_from_slice(&data[0x2000..]);
                        flat[0x6000..0x8000].copy_from_slice(&data[0x2000..]);
                    }
                    Mapping::Rom32K => flat.copy_from_slice(data),
                    Mapping::BountyBob40K => unreachable!(),
                }
                Backing::Flat(flat.try_into().expect("32768 bytes"))
            }
        };
        Ok(Self { backing, mapping, banks: [0, 0] })
    }

    /// Detected cartridge mapping.
    #[must_use]
    pub const fn mapping(&self) -> Mapping {
        self.mapping
    }

    /// Resets volatile bank-switch state.
    pub fn reset(&mut self) {
        self.banks = [0, 0];
    }

    /// Reads from cartridge space (`$4000..=$BFFF`).
    #[inline(always)]
    pub fn read(&mut self, address: u16) -> u8 {
        match &self.backing {
            Backing::Flat(flat) => flat[usize::from(address - 0x4000)],
            Backing::BountyBob(rom) => {
                if (0x4FF6..=0x4FF9).contains(&address) {
                    self.banks[0] = usize::from(address - 0x4FF6);
                } else if (0x5FF6..=0x5FF9).contains(&address) {
                    self.banks[1] = usize::from(address - 0x5FF6);
                }
                read_bbsb(rom, self.banks, address)
            }
        }
    }

    /// Side-effect-free read for ANTIC DMA (`$4000..=$BFFF`).
    #[inline(always)]
    pub fn dma_read(&self, address: u16) -> u8 {
        match &self.backing {
            Backing::Flat(flat) => flat[usize::from(address - 0x4000)],
            Backing::BountyBob(rom) => read_bbsb(rom, self.banks, address),
        }
    }

    /// Side-effect-free peek of 3 consecutive instruction bytes for `forge_6502::Bus::program`.
    /// Returns `None` near Bounty Bob bank-switch hotspots (`$4FF6..=$4FF9`, `$5FF6..=$5FF9`).
    #[inline(always)]
    #[must_use]
    pub fn peek_program(&self, address: u16) -> Option<[u8; 3]> {
        if !(0x4000..=0xBFFD).contains(&address) {
            return None;
        }
        match &self.backing {
            Backing::Flat(flat) => {
                let off = usize::from(address - 0x4000);
                Some([flat[off], flat[off + 1], flat[off + 2]])
            }
            Backing::BountyBob(rom) => {
                if (0x4FF4..=0x4FF9).contains(&address) || (0x5FF4..=0x5FF9).contains(&address) {
                    return None;
                }
                Some([
                    read_bbsb(rom, self.banks, address),
                    read_bbsb(rom, self.banks, address + 1),
                    read_bbsb(rom, self.banks, address + 2),
                ])
            }
        }
    }

    /// Writes to cartridge space (Bounty Bob bank-switch hotspots).
    #[inline]
    pub fn write(&mut self, address: u16, _value: u8) {
        if self.mapping == Mapping::BountyBob40K {
            if (0x4FF6..=0x4FF9).contains(&address) {
                self.banks[0] = usize::from(address - 0x4FF6);
            } else if (0x5FF6..=0x5FF9).contains(&address) {
                self.banks[1] = usize::from(address - 0x5FF6);
            }
        }
    }
}

#[inline(always)]
fn read_bbsb(rom: &[u8; 40960], banks: [usize; 2], address: u16) -> u8 {
    if address < 0x5000 {
        rom[banks[0] * 4096 + usize::from(address - 0x4000)]
    } else if address < 0x6000 {
        rom[16384 + banks[1] * 4096 + usize::from(address - 0x5000)]
    } else if address >= 0x8000 {
        rom[32768 + (usize::from(address - 0x8000) & 0x1FFF)]
    } else {
        0xFF
    }
}

impl Stateful for Cartridge {
    fn state(&mut self, io: &mut StateIo) {
        io.section(*b"C520", 1, |io, _| {
            let mut id = self.mapping.id();
            id.state(io);
            let mut b = [self.banks[0] as u8, self.banks[1] as u8];
            b.state(io);
            if io.loading() {
                if id != self.mapping.id() {
                    io.fail("savestate 5200 mapping does not match loaded game");
                }
                self.banks = [usize::from(b[0] & 3), usize::from(b[1] & 3)];
            }
        });
    }
}

/// Distinguishes 1-chip vs 2-chip 16 KB Atari 5200 cartridges from `JSR`/`JMP` target quadrants:
///
/// The `$4000..=$BFFF` cartridge window consists of four 8 KB quadrants (`Q0=$4000`, `Q1=$6000`,
/// `Q2=$8000`, `Q3=$A000`):
/// - **1-chip** mirrors `$4000..$7FFF` onto `$8000..$BFFF`, so distinct ROM halves occupy
///   `Q0+Q1` (`$4000..$7FFF`) or `Q2+Q3` (`$8000..$BFFF`).
/// - **2-chip** mirrors chip 0 across `Q0`/`Q1` and chip 1 across `Q2`/`Q3`, so distinct ROM
///   halves occupy `Q1+Q2` (`$6000..$9FFF`, the most common 2-chip layout), `Q0+Q2`, or `Q1+Q3`.
fn detect_16k_mapping(rom: &[u8]) -> Mapping {
    let count_half = |slice: &[u8]| -> [usize; 4] {
        let mut q = [0usize; 4];
        for w in slice.windows(3) {
            if w[0] == 0x20 || w[0] == 0x4C {
                match w[2] {
                    0x40..=0x5F => q[0] += 1,
                    0x60..=0x7F => q[1] += 1,
                    0x80..=0x9F => q[2] += 1,
                    0xA0..=0xBF => q[3] += 1,
                    _ => {}
                }
            }
        }
        q
    };
    let h0 = count_half(&rom[..8192]);
    let h1 = count_half(&rom[8192..]);
    // Weight self-quadrant calls 2× and cross-half calls 1× for each candidate layout:
    // - 1-chip: (h0=Q0, h1=Q1) at $4000..$7FFF, or (h0=Q2, h1=Q3) at $8000..$BFFF.
    // - 2-chip: (h0=Q1, h1=Q2) at $6000..$9FFF, (h0=Q0, h1=Q2), or (h0=Q1, h1=Q3).
    let one_low = 2 * (h0[0] + h1[1]) + h0[1] + h1[0];
    let one_high = 2 * (h0[2] + h1[3]) + h0[3] + h1[2];
    let two_mid = 2 * (h0[1] + h1[2]) + h0[2] + h1[1];
    let two_02 = 2 * (h0[0] + h1[2]) + h0[2] + h1[0];
    let two_13 = 2 * (h0[1] + h1[3]) + h0[3] + h1[1];
    let one_chip = one_low.max(one_high);
    let two_chip = two_mid.max(two_02).max(two_13);
    if two_chip > one_chip { Mapping::Rom16KTwoChip } else { Mapping::Rom16KOneChip }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_pre_mirrored_5200_mappings_match_hardware_mirroring() {
        // 4K mirrored 8x across $4000..$BFFF.
        let rom4k: Vec<u8> = (0..4096).map(|i| (i & 0xFF) as u8 ^ (i >> 8) as u8).collect();
        let mut c4 = Cartridge::load(&rom4k).unwrap();
        assert_eq!(c4.mapping(), Mapping::Rom4K);
        for base in (0x4000u16..0xC000).step_by(0x1000) {
            assert_eq!(c4.read(base + 0x0123), rom4k[0x0123]);
            assert_eq!(
                c4.peek_program(base + 0x0123),
                Some([rom4k[0x0123], rom4k[0x0124], rom4k[0x0125]])
            );
        }

        // 8K mirrored 4x across $4000..$BFFF.
        let rom8k: Vec<u8> = (0..8192).map(|i| ((i * 7) ^ (i >> 6)) as u8).collect();
        let mut c8 = Cartridge::load(&rom8k).unwrap();
        assert_eq!(c8.mapping(), Mapping::Rom8K);
        for base in (0x4000u16..0xC000).step_by(0x2000) {
            assert_eq!(c8.read(base + 0x1234), rom8k[0x1234]);
        }

        // 16K 2-chip: first 8K mirrored at $4000/$6000, second 8K mirrored at $8000/$A000.
        let mut rom16k2 = vec![0u8; 16384];
        for i in 0..8192 {
            rom16k2[i] = 0x11 ^ (i as u8);
            rom16k2[8192 + i] = 0x99 ^ (i as u8);
        }
        // Inject JSR $6100 in first half and JSR $8100 in second half to trigger 2-chip detection.
        for k in 0..8 {
            rom16k2[k * 3] = 0x20;
            rom16k2[k * 3 + 2] = 0x61;
            rom16k2[8192 + k * 3] = 0x20;
            rom16k2[8192 + k * 3 + 2] = 0x81;
        }
        let mut c16 = Cartridge::load(&rom16k2).unwrap();
        assert_eq!(c16.mapping(), Mapping::Rom16KTwoChip);
        assert_eq!(c16.read(0x4050), rom16k2[0x0050]);
        assert_eq!(c16.read(0x6050), rom16k2[0x0050]);
        assert_eq!(c16.read(0x8050), rom16k2[0x2050]);
        assert_eq!(c16.read(0xA050), rom16k2[0x2050]);
    }
}
