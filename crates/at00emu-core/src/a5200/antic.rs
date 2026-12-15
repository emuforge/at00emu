//! Atari ANTIC (Alpha-Numeric Television Interface Controller, C012296) for the Atari 5200.
//!
//! Public sources: *Atari 400/800 Hardware Manual* (1982) and Avery Lee, *Altirra Hardware
//! Reference Manual* (ANTIC chapter, facts only — never appendix F.2).

use forge_state::{StateIo, Stateful};

use crate::a5200::gtia::{Gtia, WIDTH};

/// Active visible height in scanlines (`240`, scanlines `8..248`).
pub const HEIGHT: usize = 240;
/// Total NTSC scanlines per frame.
pub const TOTAL_LINES: u16 = 262;
/// CPU cycles per scanline (`1.7897725 MHz / 15.7 kHz = 114`).
pub const CYCLES_PER_LINE: u32 = 114;

/// Scanline height of each ANTIC mode (`0..16`).
const MODE_HEIGHT: [u8; 16] = [1, 1, 8, 10, 8, 16, 8, 16, 8, 4, 4, 2, 1, 2, 1, 1];

/// ANTIC display-list processor and DMA controller.
#[derive(Clone, Debug)]
pub struct Antic {
    /// `DMACTL` (`$00`): DL DMA (5), 1-line PM (4), Player DMA (3), Missile DMA (2), PF width (1:0).
    pub dmactl: u8,
    /// `CHACTL` (`$01`): bit 0 = blank inv, bit 1 = invert, bit 2 = vertical flip.
    pub chactl: u8,
    /// Display List address (`DLISTL`/`DLISTH`, `$02`/`$03`).
    pub dlist: u16,
    /// Horizontal fine scroll (`HSCROL`, `$04`, `0..15`).
    pub hscrol: u8,
    /// Vertical fine scroll (`VSCROL`, `$05`, `0..15`).
    pub vscrol: u8,
    /// Player/Missile DMA base high byte (`PMBASE`, `$07`).
    pub pmbase: u8,
    /// Character set base high byte (`CHBASE`, `$09`).
    pub chbase: u8,
    /// NMI enable (`NMIEN`, `$0E`: bit 7 = DLI, bit 6 = VBI).
    pub nmien: u8,
    /// NMI status (`NMIST`, `$0F`: bit 7 = DLI, bit 6 = VBI).
    pub nmist: u8,
    /// `WSYNC` halt flag (cleared at end of scanline).
    pub wsync: bool,

    // --- Runtime scanline and Display List state ---
    /// Current scanline (`0..262`).
    pub scanline: u16,
    /// Current instruction byte fetched from Display List.
    dl_ir: u8,
    /// Current memory scan counter (`MSC`, 12-bit wrap within 4 KB page).
    msc: u16,
    /// Scanline offset within the current mode line (`0..mode_height`).
    row_line: u8,
    /// Total height of the current mode line.
    row_height: u8,
    /// Waiting for VBLANK (`JVB` `$41` executed).
    jvb_wait: bool,
    /// Whether the previous Display List mode line had vertical scroll (bit 5) enabled.
    vscrol_active: bool,
    /// Buffered row data (up to 48 bytes for wide/scrolled playfield).
    row_buf: [u8; 48],
    /// Pending NMI pulse for CPU.
    pub nmi_pending: bool,
    /// Skip framebuffer writes when headless.
    pub headless: bool,

    /// Output framebuffer (`WIDTH * HEIGHT` 7-bit color indices `0..128`).
    frame_buf: Vec<u8>,
}

impl Default for Antic {
    fn default() -> Self {
        Self::new()
    }
}

impl Antic {
    /// Creates an ANTIC at power on.
    #[must_use]
    pub fn new() -> Self {
        Self {
            dmactl: 0,
            chactl: 0,
            dlist: 0,
            hscrol: 0,
            vscrol: 0,
            pmbase: 0,
            chbase: 0,
            nmien: 0,
            nmist: 0x1F,
            wsync: false,
            scanline: 0,
            dl_ir: 0,
            msc: 0,
            row_line: 0,
            row_height: 0,
            jvb_wait: false,
            vscrol_active: false,
            row_buf: [0; 48],
            nmi_pending: false,
            headless: false,
            frame_buf: vec![0; WIDTH * HEIGHT],
        }
    }

    /// Resets ANTIC state while preserving `headless`.
    pub fn reset(&mut self) {
        let headless = self.headless;
        *self = Self::new();
        self.headless = headless;
    }

    /// Active framebuffer slice (`320 * 240` palette indices `0..128`).
    #[inline]
    #[must_use]
    pub fn picture(&self) -> &[u8] {
        &self.frame_buf
    }

    /// Reads an ANTIC register (`address & 0x0F`).
    #[inline]
    #[must_use]
    pub fn read(&self, address: u16) -> u8 {
        match address & 0x0F {
            // VCOUNT ($0B): scanline / 2 (`0..130`).
            0x0B => (self.scanline >> 1) as u8,
            // PENH / PENV
            0x0C | 0x0D => 0x00,
            // NMIST ($0F): bit 7 = DLI, bit 6 = VBI, bits 4..0 = 1.
            0x0F => (self.nmist & 0xE0) | 0x1F,
            _ => 0xFF,
        }
    }

    /// Writes an ANTIC register (`address & 0x0F`).
    #[inline]
    pub fn write(&mut self, address: u16, value: u8) {
        match address & 0x0F {
            0x00 => self.dmactl = value & 0x3F,
            0x01 => self.chactl = value & 0x07,
            0x02 => self.dlist = (self.dlist & 0xFF00) | u16::from(value),
            0x03 => self.dlist = (self.dlist & 0x00FF) | (u16::from(value) << 8),
            0x04 => self.hscrol = value & 0x0F,
            0x05 => self.vscrol = value & 0x0F,
            0x07 => self.pmbase = value,
            0x09 => self.chbase = value,
            0x0A => self.wsync = true,
            0x0E => self.nmien = value & 0xC0,
            0x0F => self.nmist = 0x1F,
            _ => {}
        }
    }

    /// Renders the current scanline, executes Player/Missile & Display List DMA, triggers DLI/VBI
    /// NMIs when enabled, and returns the number of CPU cycles stolen by ANTIC DMA.
    pub fn step_scanline<F>(&mut self, gtia: &mut Gtia, mut read_mem: F) -> u32
    where
        F: FnMut(u16) -> u8,
    {
        self.nmi_pending = false;
        let mut dma_cycles = 9u32; // DRAM refresh cycles per scanline.

        // Scanline 248: Vertical Blank Interrupt (VBI).
        if self.scanline == 248 {
            self.nmist = (self.nmist & !0x80) | 0x40;
            if (self.nmien & 0x40) != 0 {
                self.nmi_pending = true;
            }
            return dma_cycles;
        }

        // Only scanlines `8..248` are active display lines.
        if !(8..248).contains(&self.scanline) {
            if self.scanline == 0 {
                self.jvb_wait = false;
                self.vscrol_active = false;
                self.row_line = 0;
                self.row_height = 0;
            }
            return dma_cycles;
        }

        let y = usize::from(self.scanline - 8);

        // 1. Player/Missile DMA (when DMACTL bit 3 or bit 2 is enabled and GTIA GRACTL enables it).
        if (self.dmactl & 0x0C) != 0 {
            let one_line = (self.dmactl & 0x10) != 0;
            let base = if one_line {
                u16::from(self.pmbase & 0xF8) << 8
            } else {
                u16::from(self.pmbase & 0xFC) << 8
            };
            let stride = if one_line { 256u16 } else { 128u16 };
            let off = if one_line { self.scanline } else { self.scanline >> 1 };
            let odd = (self.scanline & 1) != 0;

            if (self.dmactl & 0x04) != 0 && (gtia.gractl & 0x01) != 0 {
                if !one_line || (gtia.vdelay & 0x0F) == 0 || odd {
                    let m_addr = base.wrapping_add(stride * 3).wrapping_add(off);
                    gtia.grafm = read_mem(m_addr);
                }
                dma_cycles += 1;
            }
            if (self.dmactl & 0x08) != 0 && (gtia.gractl & 0x02) != 0 {
                for p in 0..4u16 {
                    if !one_line || (gtia.vdelay & (0x10 << p)) == 0 || odd {
                        let p_addr = base.wrapping_add(stride * (4 + p)).wrapping_add(off);
                        gtia.grafp[usize::from(p)] = read_mem(p_addr);
                    }
                    dma_cycles += 1;
                }
            }
        }

        // 2. Display List & Playfield rendering.
        let mut pf_tags = [0u8; WIDTH];
        let mut hires = false;
        let pf_width_mode = self.dmactl & 0x03;

        if (self.dmactl & 0x20) != 0 && !self.jvb_wait {
            // Fetch a new Display List instruction when starting a new mode line.
            if self.row_line >= self.row_height {
                self.row_line = 0;
                let ir = self.fetch_dl_byte(&mut read_mem);
                dma_cycles += 1;
                self.dl_ir = ir;
                let mode = ir & 0x0F;
                if mode == 1 {
                    // JMP ($01) or JVB ($41): load 16-bit Display List target.
                    let lo = self.fetch_dl_byte(&mut read_mem);
                    let hi = self.fetch_dl_byte(&mut read_mem);
                    dma_cycles += 2;
                    self.dlist = u16::from_le_bytes([lo, hi]);
                    if (ir & 0x40) != 0 {
                        self.jvb_wait = true;
                    }
                    self.vscrol_active = false;
                    self.row_height = 1;
                } else if mode == 0 {
                    // Blank lines: bits 6..4 = count - 1 (`1..=8` blank lines).
                    self.vscrol_active = false;
                    self.row_height = ((ir >> 4) & 7) + 1;
                } else {
                    // Graphics or text mode (`2..=15`) with optional vertical fine scroll (bit 5).
                    let normal_h = MODE_HEIGHT[usize::from(mode)];
                    let cur_vscrol = (ir & 0x20) != 0;
                    if !self.vscrol_active && cur_vscrol {
                        self.row_line = self.vscrol.min(normal_h.saturating_sub(1));
                        self.row_height = normal_h;
                    } else if self.vscrol_active && !cur_vscrol {
                        self.row_line = 0;
                        self.row_height = (self.vscrol + 1).min(normal_h);
                    } else {
                        self.row_line = 0;
                        self.row_height = normal_h;
                    }
                    self.vscrol_active = cur_vscrol;
                    if (ir & 0x40) != 0 {
                        // LMS: load 16-bit Memory Scan Counter.
                        let lo = self.fetch_dl_byte(&mut read_mem);
                        let hi = self.fetch_dl_byte(&mut read_mem);
                        dma_cycles += 2;
                        self.msc = u16::from_le_bytes([lo, hi]);
                    }
                    if pf_width_mode != 0 {
                        let bytes = mode_bytes_per_line(mode, pf_width_mode, (ir & 0x10) != 0);
                        for slot in self.row_buf.iter_mut().take(bytes) {
                            *slot = read_mem(self.msc);
                            // MSC wraps within 4 KB boundary (`$xFFF -> $x000`).
                            self.msc = (self.msc & 0xF000) | ((self.msc + 1) & 0x0FFF);
                        }
                        dma_cycles += bytes as u32;
                    }
                }
            }

            let mode = self.dl_ir & 0x0F;
            if mode >= 2 && pf_width_mode != 0 && !self.jvb_wait {
                // For bitmap modes (8..15), re-fetch on each new scanline of multi-line modes?
                // Actually bitmap modes only have 1 row per mode line (`row_buf` already holds it!).
                // For character modes (2..7), each scanline fetches character glyphs from CHBASE.
                let h_scrolled = (self.dl_ir & 0x10) != 0;
                let h_shift = if h_scrolled { usize::from(self.hscrol) } else { 0 };
                hires = matches!(mode, 2 | 3 | 15);
                self.render_mode_line(
                    mode,
                    pf_width_mode,
                    h_shift,
                    &mut pf_tags,
                    &mut read_mem,
                    &mut dma_cycles,
                );
            }

            // Advance row line; DLI fires on the LAST scanline of the mode line when bit 7 is set.
            self.row_line += 1;
            if self.row_line >= self.row_height && (self.dl_ir & 0x80) != 0 {
                self.nmist = (self.nmist & !0x40) | 0x80;
                if (self.nmien & 0x80) != 0 {
                    self.nmi_pending = true;
                }
            }
        }

        // 3. Composite playfield + P/M through GTIA directly into framebuffer row `y`.
        if self.headless {
            gtia.composite_scanline_headless(&pf_tags, hires);
        } else {
            let out_row: &mut [u8; WIDTH] =
                (&mut self.frame_buf[y * WIDTH..(y + 1) * WIDTH]).try_into().expect("WIDTH row");
            gtia.composite_scanline(&pf_tags, hires, out_row, false);
        }

        dma_cycles.min(CYCLES_PER_LINE - 8)
    }

    /// Advances to the next scanline (`0..262`), returning `true` when wrapping to 0.
    #[inline]
    pub fn next_scanline(&mut self) -> bool {
        self.wsync = false;
        self.scanline += 1;
        if self.scanline >= TOTAL_LINES {
            self.scanline = 0;
            true
        } else {
            false
        }
    }

    #[inline]
    fn fetch_dl_byte<F>(&mut self, read_mem: &mut F) -> u8
    where
        F: FnMut(u16) -> u8,
    {
        let b = read_mem(self.dlist);
        // Display List pointer wraps within a 1 KB boundary (`$x3FF -> $x000`).
        self.dlist = (self.dlist & 0xFC00) | ((self.dlist + 1) & 0x03FF);
        b
    }

    fn render_mode_line<F>(
        &self,
        mode: u8,
        pf_width_mode: u8,
        h_shift: usize,
        out: &mut [u8; WIDTH],
        read_mem: &mut F,
        dma_cycles: &mut u32,
    ) where
        F: FnMut(u16) -> u8,
    {
        let h_scrolled = (self.dl_ir & 0x10) != 0;
        let fetched = mode_bytes_per_line(mode, pf_width_mode, h_scrolled);
        // Playfield clip window in 320-wide HiRes dots: narrow is `32..288`, normal/wide is `0..320`.
        let (clip_lo, clip_hi): (i32, i32) = if pf_width_mode == 1 { (32, 288) } else { (0, 320) };
        // Starting X position of byte 0 in HiRes dots:
        // - Wide (or normal + HSCROL): 48/24/12 bytes fetched, starting at -32 + h_shift * 2.
        // - Normal (or narrow + HSCROL): 40/20/10 bytes fetched, starting at 0 + h_shift * 2.
        // - Narrow without HSCROL: 32/16/8 bytes fetched, starting at 32.
        let wide_fetch = pf_width_mode == 3 || (pf_width_mode == 2 && h_scrolled);
        let narrow_unscrolled = pf_width_mode == 1 && !h_scrolled;
        let x_start: i32 = if wide_fetch {
            -32 + (h_shift as i32) * 2
        } else if narrow_unscrolled {
            32
        } else {
            (h_shift as i32) * 2
        };
        let put_px = |buf: &mut [u8; WIDTH], x: i32, tag: u8| {
            if x >= clip_lo && x < clip_hi {
                buf[x as usize] = tag;
            }
        };

        let line_in_char = match mode {
            5 | 7 => self.row_line >> 1,
            _ => self.row_line,
        };
        let char_row = if (self.chactl & 0x04) != 0 {
            7u8.saturating_sub(line_in_char.min(7))
        } else {
            line_in_char
        };

        match mode {
            // Mode 2 & 3: 40-column HiRes text (8×8 or 8×10, 1 bit/pixel, 320 wide).
            2 | 3 => {
                let chbase = u16::from(self.chbase & 0xFC) << 8;
                for (col, &ch) in self.row_buf.iter().enumerate().take(fetched) {
                    let inv = (ch & 0x80) != 0;
                    let code = u16::from(ch & 0x7F);
                    let mut glyph = if mode == 3 && code >= 96 {
                        if char_row < 2 {
                            0
                        } else {
                            read_mem(chbase | (code << 3) | u16::from((char_row - 2) & 7))
                        }
                    } else if char_row < 8 {
                        read_mem(chbase | (code << 3) | u16::from(char_row & 7))
                    } else {
                        0
                    };
                    *dma_cycles += 1;
                    if inv {
                        if (self.chactl & 0x01) != 0 {
                            glyph = 0;
                        } else if (self.chactl & 0x02) != 0 {
                            glyph = !glyph;
                        }
                    }
                    let base_x = x_start + (col as i32) * 8;
                    for bit in 0..8 {
                        let tag = if (glyph & (0x80 >> bit)) != 0 { 0x11 } else { 0x10 };
                        put_px(out, base_x + bit, tag);
                    }
                }
            }
            // Mode 4 & 5: 40-column 5-color character mode (4 pixels/char × 2 dots = 8 dots/char).
            4 | 5 => {
                let chbase = u16::from(self.chbase & 0xFC) << 8;
                for (col, &ch) in self.row_buf.iter().enumerate().take(fetched) {
                    let high_bit = (ch & 0x80) != 0;
                    let code = u16::from(ch & 0x7F);
                    let glyph = read_mem(chbase | (code << 3) | u16::from(char_row & 7));
                    *dma_cycles += 1;
                    let base_x = x_start + (col as i32) * 8;
                    for p in 0..4 {
                        let pair = (glyph >> (6 - p * 2)) & 3;
                        let tag = match pair {
                            0 => 0,
                            1 => 1,
                            2 => 2,
                            _ => {
                                if high_bit {
                                    4
                                } else {
                                    3
                                }
                            }
                        };
                        let px = base_x + p * 2;
                        put_px(out, px, tag);
                        put_px(out, px + 1, tag);
                    }
                }
            }
            // Mode 6 & 7: 20-column 5-color text (8×8 / 8×16, each dot 2 pixels wide -> 16 dots/char).
            6 | 7 => {
                let chbase = u16::from(self.chbase & 0xFE) << 8;
                for (col, &ch) in self.row_buf.iter().enumerate().take(fetched) {
                    let color_tag = (ch >> 6) + 1; // PF0..PF3
                    let code = u16::from(ch & 0x3F);
                    let glyph = read_mem(chbase | (code << 3) | u16::from(char_row & 7));
                    *dma_cycles += 1;
                    let base_x = x_start + (col as i32) * 16;
                    for bit in 0..8 {
                        let tag = if (glyph & (0x80 >> bit)) != 0 { color_tag } else { 0 };
                        let px = base_x + bit * 2;
                        put_px(out, px, tag);
                        put_px(out, px + 1, tag);
                    }
                }
            }
            // Mode 8: 40×24 4-color bitmap (8 dots/pixel, 10 bytes/line normal).
            8 => {
                for (b, &d) in self.row_buf.iter().enumerate().take(fetched) {
                    let base_x = x_start + (b as i32) * 32;
                    for p in 0..4 {
                        let tag = (d >> (6 - p * 2)) & 3;
                        for s in 0..8 {
                            put_px(out, base_x + p * 8 + s, tag);
                        }
                    }
                }
            }
            // Mode 9: 80×48 2-color bitmap (4 dots/pixel, 10 bytes/line normal).
            9 => {
                for (b, &d) in self.row_buf.iter().enumerate().take(fetched) {
                    let base_x = x_start + (b as i32) * 32;
                    for bit in 0..8 {
                        let tag = u8::from((d & (0x80 >> bit)) != 0);
                        for s in 0..4 {
                            put_px(out, base_x + bit * 4 + s, tag);
                        }
                    }
                }
            }
            // Mode A ($A): 80×48 4-color bitmap (4 dots/pixel, 20 bytes/line normal).
            10 => {
                for (b, &d) in self.row_buf.iter().enumerate().take(fetched) {
                    let base_x = x_start + (b as i32) * 16;
                    for p in 0..4 {
                        let tag = (d >> (6 - p * 2)) & 3;
                        for s in 0..4 {
                            put_px(out, base_x + p * 4 + s, tag);
                        }
                    }
                }
            }
            // Mode B ($B) & C ($C): 160-wide 2-color bitmap (2 dots/pixel, 20 bytes/line normal).
            11 | 12 => {
                for (b, &d) in self.row_buf.iter().enumerate().take(fetched) {
                    let base_x = x_start + (b as i32) * 16;
                    for bit in 0..8 {
                        let tag = u8::from((d & (0x80 >> bit)) != 0);
                        let px = base_x + bit * 2;
                        put_px(out, px, tag);
                        put_px(out, px + 1, tag);
                    }
                }
            }
            // Mode D ($D) & E ($E): 160-wide 4-color bitmap (2 dots/pixel, 40 bytes/line normal).
            13 | 14 => {
                for (b, &d) in self.row_buf.iter().enumerate().take(fetched) {
                    let base_x = x_start + (b as i32) * 8;
                    for p in 0..4 {
                        let tag = (d >> (6 - p * 2)) & 3;
                        let px = base_x + p * 2;
                        put_px(out, px, tag);
                        put_px(out, px + 1, tag);
                    }
                }
            }
            // Mode F ($F): 320-wide HiRes 2-color bitmap (1 dot/pixel, 40 bytes/line normal).
            15 => {
                for (b, &d) in self.row_buf.iter().enumerate().take(fetched) {
                    let base_x = x_start + (b as i32) * 8;
                    for bit in 0..8 {
                        let tag = if (d & (0x80 >> bit)) != 0 { 0x11 } else { 0x10 };
                        put_px(out, base_x + bit, tag);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Bytes fetched per mode line for normal/narrow/wide playfield widths.
fn mode_bytes_per_line(mode: u8, pf_width: u8, hscrol: bool) -> usize {
    let wide = pf_width == 3 || (pf_width == 2 && hscrol);
    let narrow = pf_width == 1 && !hscrol;
    match mode {
        2 | 3 | 4 | 5 | 13 | 14 | 15 => {
            if wide {
                48
            } else if narrow {
                32
            } else {
                40
            }
        }
        6 | 7 | 10 | 11 | 12 => {
            if wide {
                24
            } else if narrow {
                16
            } else {
                20
            }
        }
        8 | 9 => {
            if wide {
                12
            } else if narrow {
                8
            } else {
                10
            }
        }
        _ => 0,
    }
}

impl Stateful for Antic {
    /// Section `ANTI`, version 1.
    fn state(&mut self, io: &mut StateIo) {
        io.section(*b"ANTI", 1, |io, _| {
            self.dmactl.state(io);
            self.chactl.state(io);
            self.dlist.state(io);
            self.hscrol.state(io);
            self.vscrol.state(io);
            self.pmbase.state(io);
            self.chbase.state(io);
            self.nmien.state(io);
            self.nmist.state(io);
            self.wsync.state(io);
            self.scanline.state(io);
            self.dl_ir.state(io);
            self.msc.state(io);
            self.row_line.state(io);
            self.row_height.state(io);
            self.jvb_wait.state(io);
            self.vscrol_active.state(io);
            self.row_buf.state(io);
            self.nmi_pending.state(io);
            if io.loading() && self.scanline >= TOTAL_LINES {
                self.scanline = 0;
            }
        });
    }
}
