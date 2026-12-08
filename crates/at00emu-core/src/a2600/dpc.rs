//! Activision DPC (Display Processor Chip) used in *Pitfall II: Lost Caverns*.
//!
//! Public source: David Crane's US Patent 4,644,495 ("Video Game Cartridge with Display Processor
//! Chip") and Kevin Horton's *Atari 2600 Cartridge Information* (facts only).
//!
//! The DPC cartridge holds 8 KB of 6507 program ROM (two 4 KB banks switched via `$1FF8`/`$1FF9`),
//! 2 KB of display data ROM accessed through 8 auto-decrementing data fetchers (`DF0..DF7`), an
//! 8-bit LFSR random number generator, and a 3-voice square-wave music synthesizer driven by
//! fetchers 5–7 at ~20 kHz.

use forge_state::{StateIo, Stateful};

/// DPC coprocessor state.
#[derive(Clone, Debug)]
pub struct Dpc {
    /// 2 KB display data ROM (bytes `8192..10240` of the 10 KB cartridge).
    display: Vec<u8>,
    /// 8 data fetcher 11-bit counters (`0..2048`).
    counters: [u16; 8],
    /// Top compare registers (`$1050..$1057`).
    tops: [u8; 8],
    /// Bottom compare registers (`$1058..$105F`).
    bottoms: [u8; 8],
    /// Window flags (`0x00` or `0xFF`) for fetchers 0–7.
    flags: [u8; 8],
    /// Music mode enable for channels 0–2 (fetchers 5–7; bit 4 of `$1070..$1072`).
    music_mode: [bool; 3],
    /// 8-bit Galois/Fibonacci LFSR random number register (`$1000..$1003`).
    rng: u8,
    /// Fractional accumulator for the ~20 kHz music clock driven from TIA color clocks.
    music_accum: u32,
}

impl Dpc {
    /// Creates a DPC from the display ROM slice (padded/truncated to 2,048 bytes).
    #[must_use]
    pub fn new(display_slice: &[u8]) -> Self {
        let mut display = vec![0u8; 2048];
        let n = display_slice.len().min(2048);
        display[..n].copy_from_slice(&display_slice[..n]);
        Self {
            display,
            counters: [0; 8],
            tops: [0; 8],
            bottoms: [0; 8],
            flags: [0; 8],
            music_mode: [false; 3],
            rng: 0x01,
            music_accum: 0,
        }
    }

    /// Resets volatile DPC state (preserving display ROM).
    pub fn reset(&mut self) {
        self.counters = [0; 8];
        self.tops = [0; 8];
        self.bottoms = [0; 8];
        self.flags = [0; 8];
        self.music_mode = [false; 3];
        self.rng = 0x01;
        self.music_accum = 0;
    }

    /// Advances the ~20 kHz DPC music oscillator by `cpu_cycles` (1.193 MHz / ~20 kHz ≈ 60 CPU
    /// cycles per tick).
    #[inline]
    pub fn tick_cycles(&mut self, cpu_cycles: u32) {
        if !(self.music_mode[0] || self.music_mode[1] || self.music_mode[2]) {
            return;
        }
        // ~20 kHz clock relative to 1.193182 MHz CPU clock (ratio 20000 / 1193182).
        self.music_accum += cpu_cycles * 20_000;
        while self.music_accum >= 1_193_182 {
            self.music_accum -= 1_193_182;
            for ch in 0..3 {
                if self.music_mode[ch] {
                    let df = 5 + ch;
                    let low = (self.counters[df] & 0xFF) as u8;
                    if low == self.tops[df] {
                        self.flags[df] = 0xFF;
                    } else if low == self.bottoms[df] {
                        self.flags[df] = 0x00;
                    }
                    self.counters[df] = self.counters[df].wrapping_sub(1) & 0x07FF;
                }
            }
        }
    }

    /// Reads a DPC register (`$1000..=$103F`, offset `0x00..=0x3F`).
    pub fn read(&mut self, offset: u16) -> u8 {
        let reg = (offset & 0x3F) as usize;
        if reg < 4 {
            // Random number generator (`$1000..$1003`): clock LFSR and return.
            let bit = ((self.rng >> 7) ^ (self.rng >> 5) ^ (self.rng >> 4) ^ (self.rng >> 3)) & 1;
            self.rng = (self.rng << 1) | bit;
            if self.rng == 0 {
                self.rng = 1;
            }
            return self.rng;
        }
        if reg < 8 {
            // Music amplitude mix (`$1004..$1007`): 3-voice weighted sum in `0..=15` for AUDV0.
            const AMPS: [u8; 3] = [4, 5, 6];
            let mut sum = 0u8;
            for ch in 0..3 {
                if self.music_mode[ch] && (self.flags[5 + ch] != 0) {
                    sum += AMPS[ch];
                }
            }
            return sum;
        }

        let df = reg & 7;
        let low = (self.counters[df] & 0xFF) as u8;
        if low == self.tops[df] {
            self.flags[df] = 0xFF;
        }
        // Display ROM is indexed backwards (2047 - counter) as counters decrement through graphics.
        let raw = self.display[2047 - usize::from(self.counters[df] & 0x07FF)];
        let flag = self.flags[df];
        if low == self.bottoms[df] {
            self.flags[df] = 0x00;
        }
        self.counters[df] = self.counters[df].wrapping_sub(1) & 0x07FF;

        match reg >> 3 {
            // `$1008..$100F`: raw display byte
            1 => raw,
            // `$1010..$1017`: masked by window flag
            2 => raw & flag,
            // `$1018..$101F`: masked, shifted right 1
            3 => (raw & flag) >> 1,
            // `$1020..$1027`: masked, shifted left 1
            4 => (raw & flag) << 1,
            // `$1028..$102F`: masked, bit-reversed
            5 => (raw & flag).reverse_bits(),
            // `$1030..$1037`: masked, rotated right 1
            6 => (raw & flag).rotate_right(1),
            // `$1038..$103F`: window flag itself
            _ => flag,
        }
    }

    /// Writes a DPC register (`$1040..=$107F`, offset `0x40..=0x7F`).
    pub fn write(&mut self, offset: u16, value: u8) {
        let reg = (offset & 0x3F) as usize;
        let df = reg & 7;
        match reg >> 3 {
            // `$1040..$1047`: top register (also clears flag)
            0 => {
                self.tops[df] = value;
                self.flags[df] = 0;
            }
            // `$1048..$104F`: bottom register
            1 => self.bottoms[df] = value,
            // `$1050..$1057`: counter low byte
            2 => self.counters[df] = (self.counters[df] & 0x0700) | u16::from(value),
            // `$1058..$105F`: counter high 3 bits (and bit 4 = music mode on DF5..7)
            3 => {
                self.counters[df] = (self.counters[df] & 0x00FF) | (u16::from(value & 0x07) << 8);
                if df >= 5 {
                    self.music_mode[df - 5] = (value & 0x10) != 0;
                }
            }
            // `$1070..$1077`: reset RNG
            6 => self.rng = 0x01,
            _ => {}
        }
    }
}

impl Stateful for Dpc {
    fn state(&mut self, io: &mut StateIo) {
        io.section(*b"DPC ", 1, |io, _| {
            self.counters.state(io);
            self.tops.state(io);
            self.bottoms.state(io);
            self.flags.state(io);
            self.music_mode.state(io);
            self.rng.state(io);
            self.music_accum.state(io);
            if io.loading() {
                for c in &mut self.counters {
                    *c &= 0x07FF;
                }
                if self.rng == 0 {
                    self.rng = 1;
                }
            }
        });
    }
}
