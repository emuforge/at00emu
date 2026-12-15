//! Atari GTIA (George's Television Interface Adapter, C014805) for the Atari 5200.
//!
//! Public sources: *Atari 400/800 Hardware Manual* (1982) and Avery Lee, *Altirra Hardware
//! Reference Manual* (GTIA chapter, facts only — never appendix F.2).

use forge_state::{StateIo, Stateful};

/// Visible normal-playfield width in HiRes pixels (`320` = `160` color clocks).
pub const WIDTH: usize = 320;
/// Color clock at which normal playfield pixel `0` begins (`48` color clocks from left edge).
pub const HPOS_LEFT: i32 = 48;

/// GTIA registers, color palette, Player/Missile graphics, collisions, and triggers.
#[derive(Clone, Debug)]
pub struct Gtia {
    /// Player horizontal positions (`HPOSP0..HPOSP3`, `$00..$03`).
    pub hposp: [u8; 4],
    /// Missile horizontal positions (`HPOSM0..HPOSM3`, `$04..$07`).
    pub hposm: [u8; 4],
    /// Player widths (`SIZEP0..SIZEP3`, `$08..$0B`): `0/2` = 1x, `1` = 2x, `3` = 4x.
    pub sizep: [u8; 4],
    /// Missile widths (`SIZEM`, `$0C`), 2 bits per missile.
    pub sizem: u8,
    /// Player graphics shift latches (`GRAFP0..GRAFP3`, `$0D..$10`).
    pub grafp: [u8; 4],
    /// Missile graphics latch (`GRAFM`, `$11`), 2 bits per missile.
    pub grafm: u8,
    /// Player/Missile colors (`COLPM0..COLPM3`, `$12..$15`, 7-bit indices in bits 7..1).
    pub colpm: [u8; 4],
    /// Playfield colors (`COLPF0..COLPF3`, `$16..$19`).
    pub colpf: [u8; 4],
    /// Background color (`COLBK`, `$1A`).
    pub colbk: u8,
    /// Priority and GTIA mode register (`PRIOR`, `$1B`).
    pub prior: u8,
    /// Vertical delay (`VDELAY`, `$1C`).
    pub vdelay: u8,
    /// Graphics control (`GRACTL`, `$1D`: bit 0 = missile DMA, bit 1 = player DMA, bit 2 = trigger latch).
    pub gractl: u8,
    /// Console port/control (`CONSOL`, `$1F`: bits 0..1 = controller select, bit 2 = pot enable).
    pub consol: u8,

    // --- Collision latches (`$00..$0F` read) ---
    /// Missile-to-Playfield (`M0PF..M3PF`).
    pub m_pf: [u8; 4],
    /// Player-to-Playfield (`P0PF..P3PF`).
    pub p_pf: [u8; 4],
    /// Missile-to-Player (`M0PL..M3PL`).
    pub m_pl: [u8; 4],
    /// Player-to-Player (`P0PL..P3PL`).
    pub p_pl: [u8; 4],

    // --- Fire triggers (`TRIG0..TRIG3`, active low: true = released/1, false = pressed/0) ---
    /// Live trigger pin levels (true = released, false = pressed).
    pub trig_live: [bool; 4],
    /// Latched trigger states (used when `GRACTL.2` is set).
    pub trig_latch: [bool; 4],
}

impl Default for Gtia {
    fn default() -> Self {
        Self::new()
    }
}

impl Gtia {
    /// Creates a GTIA at power on.
    #[must_use]
    pub fn new() -> Self {
        Self {
            hposp: [0; 4],
            hposm: [0; 4],
            sizep: [0; 4],
            sizem: 0,
            grafp: [0; 4],
            grafm: 0,
            colpm: [0; 4],
            colpf: [0; 4],
            colbk: 0,
            prior: 0,
            vdelay: 0,
            gractl: 0,
            consol: 0,
            m_pf: [0; 4],
            p_pf: [0; 4],
            m_pl: [0; 4],
            p_pl: [0; 4],
            trig_live: [true; 4],
            trig_latch: [true; 4],
        }
    }

    /// Resets GTIA state.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Updates external trigger buttons (true = pressed -> active low `0`).
    pub fn set_triggers(&mut self, pressed: [bool; 4]) {
        for i in 0..4 {
            let level = !pressed[i];
            self.trig_live[i] = level;
            if (self.gractl & 0x04) != 0 && !level {
                self.trig_latch[i] = false;
            }
        }
    }

    /// Reads a GTIA register (`address & 0x1F`).
    #[inline]
    #[must_use]
    pub fn read(&self, address: u16) -> u8 {
        match address & 0x1F {
            0x00..=0x03 => self.m_pf[usize::from(address & 3)] & 0x0F,
            0x04..=0x07 => self.p_pf[usize::from(address & 3)] & 0x0F,
            0x08..=0x0B => self.m_pl[usize::from(address & 3)] & 0x0F,
            0x0C..=0x0F => self.p_pl[usize::from(address & 3)] & 0x0F,
            0x10..=0x13 => {
                let i = usize::from(address & 3);
                let high = if (self.gractl & 0x04) != 0 {
                    self.trig_latch[i] && self.trig_live[i]
                } else {
                    self.trig_live[i]
                };
                u8::from(high)
            }
            // PAL register: `$0F` = NTSC (Atari 5200 is NTSC-only).
            0x14 => 0x0F,
            0x1F => 0x0F,
            _ => 0x0F,
        }
    }

    /// Writes a GTIA register (`address & 0x1F`).
    #[inline]
    pub fn write(&mut self, address: u16, value: u8) {
        let reg = address & 0x1F;
        match reg {
            0x00..=0x03 => self.hposp[usize::from(reg)] = value,
            0x04..=0x07 => self.hposm[usize::from(reg - 0x04)] = value,
            0x08..=0x0B => self.sizep[usize::from(reg - 0x08)] = value & 3,
            0x0C => self.sizem = value,
            0x0D..=0x10 => self.grafp[usize::from(reg - 0x0D)] = value,
            0x11 => self.grafm = value,
            0x12..=0x15 => self.colpm[usize::from(reg - 0x12)] = value,
            0x16..=0x19 => self.colpf[usize::from(reg - 0x16)] = value,
            0x1A => self.colbk = value,
            0x1B => self.prior = value,
            0x1C => self.vdelay = value,
            0x1D => {
                if (value & 0x04) == 0 {
                    self.trig_latch = self.trig_live;
                }
                self.gractl = value & 0x07;
            }
            0x1E => {
                self.m_pf = [0; 4];
                self.p_pf = [0; 4];
                self.m_pl = [0; 4];
                self.p_pl = [0; 4];
            }
            0x1F => self.consol = value & 0x0F,
            _ => {}
        }
    }

    #[inline(always)]
    fn active_pm_flags(&self) -> (bool, bool) {
        let any_p = (self.grafp[0] != 0 && self.hposp[0] != 0)
            || (self.grafp[1] != 0 && self.hposp[1] != 0)
            || (self.grafp[2] != 0 && self.hposp[2] != 0)
            || (self.grafp[3] != 0 && self.hposp[3] != 0);
        let any_m = self.grafm != 0
            && (((self.grafm & 0x03) != 0 && self.hposm[0] != 0)
                || ((self.grafm & 0x0C) != 0 && self.hposm[1] != 0)
                || ((self.grafm & 0x30) != 0 && self.hposm[2] != 0)
                || ((self.grafm & 0xC0) != 0 && self.hposm[3] != 0));
        (any_p, any_m)
    }

    #[inline]
    fn fill_pm_bits(
        &self,
        any_p: bool,
        any_m: bool,
        p_bits: &mut [u8; 160],
        m_bits: &mut [u8; 160],
    ) {
        if any_p {
            for p in 0..4 {
                let gfx = self.grafp[p];
                let pos = self.hposp[p];
                if gfx == 0 || pos == 0 {
                    continue;
                }
                let scale = match self.sizep[p] & 3 {
                    1 => 2i32,
                    3 => 4i32,
                    _ => 1i32,
                };
                let start = i32::from(pos) - HPOS_LEFT;
                let mask = 1u8 << p;
                for bit in 0..8 {
                    if (gfx & (0x80 >> bit)) != 0 {
                        let bx = start + bit * scale;
                        for s in 0..scale {
                            let cx = bx + s;
                            if (0..160).contains(&cx) {
                                p_bits[cx as usize] |= mask;
                            }
                        }
                    }
                }
            }
        }

        if any_m {
            for m in 0..4 {
                let gfx = (self.grafm >> (m * 2)) & 3;
                let pos = self.hposm[m];
                if gfx == 0 || pos == 0 {
                    continue;
                }
                let scale = match (self.sizem >> (m * 2)) & 3 {
                    1 => 2i32,
                    3 => 4i32,
                    _ => 1i32,
                };
                let start = i32::from(pos) - HPOS_LEFT;
                let mask = 1u8 << m;
                for bit in 0..2 {
                    if (gfx & (2 >> bit)) != 0 {
                        let bx = start + bit * scale;
                        for s in 0..scale {
                            let cx = bx + s;
                            if (0..160).contains(&cx) {
                                m_bits[cx as usize] |= mask;
                            }
                        }
                    }
                }
            }
        }
    }

    /// Headless collision-only scanline pass (skips framebuffer writes and P/M buffer zeroing
    /// whenever no Player/Missile is active on this scanline).
    pub fn composite_scanline_headless(&mut self, pf_tags: &[u8; WIDTH], hires: bool) {
        let (any_p, any_m) = self.active_pm_flags();
        if !(any_p || any_m) {
            return;
        }
        let mut p_bits = [0u8; 160];
        let mut m_bits = [0u8; 160];
        self.fill_pm_bits(any_p, any_m, &mut p_bits, &mut m_bits);

        for cx in 0..160 {
            let pb = p_bits[cx];
            let mb = m_bits[cx];
            if (pb | mb) == 0 {
                continue;
            }
            let x0 = cx * 2;
            for &tag in &pf_tags[x0..x0 + 2] {
                let pf_col_bit = if hires {
                    if tag == 0x11 { 1u8 << 2 } else { 0 }
                } else if (1..=4).contains(&tag) {
                    1u8 << (tag - 1)
                } else {
                    0
                };
                for i in 0..4 {
                    let bit = 1u8 << i;
                    if (pb & bit) != 0 {
                        self.p_pf[i] |= pf_col_bit;
                        self.p_pl[i] |= pb & !bit;
                    }
                    if (mb & bit) != 0 {
                        self.m_pf[i] |= pf_col_bit;
                        self.m_pl[i] |= pb;
                    }
                }
            }
        }
    }

    /// Composites one 320-pixel scanline from ANTIC's playfield pixel tags (`pf_tags`: `0`=BK,
    /// `1..4`=PF0..PF3, or HiRes `0x10`/`0x11` = PF2 background / PF1 luminance foreground) with
    /// GTIA Players/Missiles, priorities, GTIA 9/10/11 modes, and collision latches.
    pub fn composite_scanline(
        &mut self,
        pf_tags: &[u8; WIDTH],
        hires: bool,
        out_row: &mut [u8; WIDTH],
        headless: bool,
    ) {
        if headless {
            self.composite_scanline_headless(pf_tags, hires);
            return;
        }

        let (any_p, any_m) = self.active_pm_flags();
        let any_pm = any_p || any_m;
        let gtia_mode = self.prior >> 6;
        let special_hires = hires && gtia_mode != 0;

        let pal = [
            self.colbk >> 1,
            self.colpf[0] >> 1,
            self.colpf[1] >> 1,
            self.colpf[2] >> 1,
            self.colpf[3] >> 1,
        ];
        let hires_bg = self.colpf[2] >> 1;
        let hires_fg = ((self.colpf[2] & 0xF0) | (self.colpf[1] & 0x0E)) >> 1;
        let bk_c = self.colbk >> 1;

        // Fast path when no P/M is active on this scanline and no special HiRes GTIA mode is active:
        // skips zeroing `p_bits`/`m_bits` completely.
        if !any_pm && !special_hires {
            if hires {
                for (dst, &tag) in out_row.iter_mut().zip(pf_tags) {
                    *dst = match tag {
                        0x10 => hires_bg,
                        0x11 => hires_fg,
                        _ => bk_c,
                    };
                }
            } else {
                for (dst, &tag) in out_row.iter_mut().zip(pf_tags) {
                    *dst = pal[usize::from(tag.min(4))];
                }
            }
            return;
        }

        let mut p_bits = [0u8; 160];
        let mut m_bits = [0u8; 160];
        if any_pm {
            self.fill_pm_bits(any_p, any_m, &mut p_bits, &mut m_bits);
        }

        let fifth_player = (self.prior & 0x10) != 0;
        let multi_color = (self.prior & 0x20) != 0;
        let prio = self.prior & 0x0F;

        // Full P/M + collision + priority pass, with an inline fast path for non-P/M pixels.
        for cx in 0..160 {
            let pb = p_bits[cx];
            let mb = m_bits[cx];
            let x0 = cx * 2;

            if (pb | mb) == 0 && !special_hires {
                if hires {
                    for x in x0..x0 + 2 {
                        out_row[x] = match pf_tags[x] {
                            0x10 => hires_bg,
                            0x11 => hires_fg,
                            _ => bk_c,
                        };
                    }
                } else {
                    out_row[x0] = pal[usize::from(pf_tags[x0].min(4))];
                    out_row[x0 + 1] = pal[usize::from(pf_tags[x0 + 1].min(4))];
                }
                continue;
            }

            for x in x0..x0 + 2 {
                let tag = pf_tags[x];

                // Playfield collision bit (`0..4` for PF0..PF3; in HiRes, `0x11` hits PF2).
                let pf_col_bit = if hires {
                    if tag == 0x11 { 1u8 << 2 } else { 0 }
                } else if (1..=4).contains(&tag) {
                    1u8 << (tag - 1)
                } else {
                    0
                };

                if (pb | mb) != 0 {
                    for i in 0..4 {
                        let bit = 1u8 << i;
                        if (pb & bit) != 0 {
                            self.p_pf[i] |= pf_col_bit;
                            self.p_pl[i] |= pb & !bit;
                        }
                        if (mb & bit) != 0 {
                            self.m_pf[i] |= pf_col_bit;
                            self.m_pl[i] |= pb;
                        }
                    }
                }

                // GTIA special 16-shade / 16-hue / 9-color modes (`PRIOR` bits 7..6 != 0 on HiRes).
                if special_hires {
                    let nibble = ((pf_tags[x & !3] & 1) << 3)
                        | ((pf_tags[(x & !3) + 1] & 1) << 2)
                        | ((pf_tags[(x & !3) + 2] & 1) << 1)
                        | (pf_tags[(x & !3) + 3] & 1);
                    let color = match gtia_mode {
                        1 => (self.colbk & 0xF0) | nibble, // Mode 9: 16 luminances of COLBK hue
                        2 => match nibble {
                            0..=3 => self.colpm[usize::from(nibble)],
                            4..=7 => self.colpf[usize::from(nibble - 4)],
                            _ => self.colbk,
                        },
                        _ => {
                            // Mode 11: 16 hues at COLBK luminance
                            if nibble == 0 {
                                self.colbk & 0xF0
                            } else {
                                (nibble << 4) | (self.colbk & 0x0E)
                            }
                        }
                    };
                    out_row[x] = color >> 1;
                    continue;
                }

                // Standard GTIA priority mixing.
                let pm_combined = if fifth_player { pb } else { pb | mb };
                let pf3_from_m = fifth_player && mb != 0;

                let pf_idx = if hires {
                    match tag {
                        0x10 | 0x11 => 3, // PF2 priority group
                        _ => 0,
                    }
                } else if pf3_from_m {
                    4
                } else {
                    tag.min(4)
                };

                let pf_color = if hires {
                    match tag {
                        0x10 => self.colpf[2],
                        0x11 => (self.colpf[2] & 0xF0) | (self.colpf[1] & 0x0E),
                        _ => self.colbk,
                    }
                } else if pf3_from_m {
                    self.colpf[3]
                } else if pf_idx == 0 {
                    self.colbk
                } else {
                    self.colpf[usize::from(pf_idx - 1)]
                };

                let mut out_c = pf_color;
                if pm_combined != 0 {
                    let pm01 = pm_combined & 0x03;
                    let pm23 = pm_combined & 0x0C;
                    let pf01 = pf_idx == 1 || pf_idx == 2;
                    let pf23 = pf_idx == 3 || pf_idx == 4;

                    let pm_color = |mask: u8| -> u8 {
                        if multi_color {
                            let mut c = 0u8;
                            for (i, &col) in self.colpm.iter().enumerate() {
                                if (mask & (1 << i)) != 0 {
                                    c |= col;
                                }
                            }
                            c
                        } else if (mask & 1) != 0 {
                            self.colpm[0]
                        } else if (mask & 2) != 0 {
                            self.colpm[1]
                        } else if (mask & 4) != 0 {
                            self.colpm[2]
                        } else {
                            self.colpm[3]
                        }
                    };

                    // Priority modes per Atari Hardware Manual:
                    // bit 0 ($01): PM0-3 > PF0-3 > BK
                    // bit 1 ($02): PM0-1 > PF0-3 > PM2-3 > BK
                    // bit 2 ($04): PF0-3 > PM0-3 > BK
                    // bit 3 ($08): PF0-1 > PM0-3 > PF2-3 > BK
                    let pm_wins = if (prio & 0x01) != 0 {
                        true
                    } else if (prio & 0x02) != 0 {
                        pm01 != 0 || !(pf01 || pf23)
                    } else if (prio & 0x04) != 0 {
                        !(pf01 || pf23)
                    } else if (prio & 0x08) != 0 {
                        !pf01
                    } else {
                        true
                    };

                    if pm_wins {
                        let chosen = if ((prio & 0x02) != 0 && (pf01 || pf23))
                            || (pm01 != 0 && pm23 != 0 && !multi_color)
                        {
                            pm01
                        } else {
                            pm_combined
                        };
                        if chosen != 0 {
                            out_c = pm_color(chosen);
                            // In HiRes modes, PF1 luminance overlays players in front of PF2!
                            if hires && tag == 0x11 {
                                out_c = (out_c & 0xF0) | (self.colpf[1] & 0x0E);
                            }
                        }
                    }
                }
                out_row[x] = out_c >> 1;
            }
        }
    }
}

impl Stateful for Gtia {
    /// Section `GTIA`, version 1.
    fn state(&mut self, io: &mut StateIo) {
        io.section(*b"GTIA", 1, |io, _| {
            self.hposp.state(io);
            self.hposm.state(io);
            self.sizep.state(io);
            self.sizem.state(io);
            self.grafp.state(io);
            self.grafm.state(io);
            self.colpm.state(io);
            self.colpf.state(io);
            self.colbk.state(io);
            self.prior.state(io);
            self.vdelay.state(io);
            self.gractl.state(io);
            self.consol.state(io);
            self.m_pf.state(io);
            self.p_pf.state(io);
            self.m_pl.state(io);
            self.p_pl.state(io);
            self.trig_live.state(io);
            self.trig_latch.state(io);
        });
    }
}
