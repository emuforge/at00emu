//! Atari 7800 MARIA display-list video processor.
//!
//! Public source: *Atari 7800 Software Guide* (8bitdev wiki): MARIA registers (`$20..$3F`),
//! Display List List (DLL), 4-byte and 5-byte Display List headers, Holey DMA (`H8`/`H16`),
//! Indirect character mode (`CW`), Kangaroo mode (`KM`), and all six display modes (`160A`,
//! `160B`, `320A`, `320B`, `320C`, `320D`).

use forge_state::{StateIo, Stateful};
use forge_tia::VideoStandard;

/// Output width in pixels (320 pixels: 160-mode pixels are 2 dots wide, 320-mode are 1 dot).
pub const WIDTH: usize = 320;
/// Active NTSC height in scanlines.
pub const NTSC_HEIGHT: usize = 240;
/// Active PAL height in scanlines.
pub const PAL_HEIGHT: usize = 288;
/// Maximum framebuffer height across video standards.
pub const MAX_HEIGHT: usize = PAL_HEIGHT;

/// MARIA clocks per scanline (`7.15909 MHz / 15.7 kHz = 456` MARIA clocks = 114 fast CPU cycles).
pub const MARIA_CLOCKS_PER_LINE: u32 = 456;

/// MARIA registers and Display List List (DLL) state.
#[derive(Clone, Debug)]
pub struct Maria {
    /// Video standard (NTSC 262 lines or PAL 312 lines).
    pub standard: VideoStandard,
    /// Skip framebuffer writes when headless.
    pub headless: bool,

    /// Background color (`$20`, 8-bit MARIA palette index; top 7 bits = hue/lum matching TIA).
    pub backgrnd: u8,
    /// Eight 3-color palettes (`P0C1..P7C3`, indexed `[pal 0..8][color 1..4]` with `[0]` unused).
    pub palette: [[u8; 4]; 8],
    /// `DPPH` (`$2C`): DLL base address high byte.
    pub dpph: u8,
    /// `DPPL` (`$30`): DLL base address low byte.
    pub dppl: u8,
    /// `CHBASE` (`$34`): character set base high byte for indirect mode.
    pub chbase: u8,
    /// `OFFSET` (`$38`): reserved register.
    pub offset_reg: u8,
    /// `CTRL` (`$3C`): CK(7), DMA(6:5), CW(4), BC(3), KM(2), RM(1:0).
    pub ctrl: u8,

    // --- Scanline & DLL runtime state ---
    /// Current scanline within frame (`0..total_lines`).
    pub scanline: u16,
    /// Active DLL address (`$0000..$FFFF`).
    dll_addr: u16,
    /// Current zone's Display List address.
    dl_addr: u16,
    /// Current zone's remaining line offset (`OFFSET` down to `0`).
    zone_offset: u8,
    /// Current zone's DLI flag (fires NMI on the last line of the zone).
    zone_dli: bool,
    /// Current zone's Holey DMA 16 KB flag.
    zone_h16: bool,
    /// Current zone's Holey DMA 8 KB flag.
    zone_h8: bool,
    /// Whether the active DLL has been latched for this frame.
    dll_active: bool,
    /// Pending NMI pulse (asserted for one CPU instruction boundary when DLI fires).
    pub nmi_pending: bool,
    /// `WSYNC` halt flag (clears at end of current scanline).
    pub wsync: bool,

    /// Output framebuffer (`WIDTH * MAX_HEIGHT`, 7-bit color indices `0..128`).
    frame_buf: Vec<u8>,
}

impl Maria {
    /// Creates a MARIA chip at power on (DMA off, cleared registers).
    #[must_use]
    pub fn new(standard: VideoStandard) -> Self {
        Self {
            standard,
            headless: false,
            backgrnd: 0,
            palette: [[0; 4]; 8],
            dpph: 0,
            dppl: 0,
            chbase: 0,
            offset_reg: 0,
            ctrl: 0,
            scanline: 0,
            dll_addr: 0,
            dl_addr: 0,
            zone_offset: 0,
            zone_dli: false,
            zone_h16: false,
            zone_h8: false,
            dll_active: false,
            nmi_pending: false,
            wsync: false,
            frame_buf: vec![0; WIDTH * MAX_HEIGHT],
        }
    }

    /// Resets MARIA state while keeping `standard` and `headless`.
    pub fn reset(&mut self) {
        let standard = self.standard;
        let headless = self.headless;
        *self = Self::new(standard);
        self.headless = headless;
    }

    /// Total scanlines per frame (262 NTSC, 312 PAL).
    #[inline]
    #[must_use]
    pub const fn total_lines(&self) -> u16 {
        match self.standard {
            VideoStandard::Ntsc => 262,
            VideoStandard::Pal => 312,
        }
    }

    /// First scanline after VBLANK where MARIA begins fetching the DLL (`19` NTSC -> 243 active
    /// lines; `24` PAL -> 288 active lines; *Atari 7800 Software Guide*).
    #[inline]
    #[must_use]
    pub const fn active_start(&self) -> u16 {
        match self.standard {
            VideoStandard::Ntsc => 19,
            VideoStandard::Pal => 24,
        }
    }

    /// Active visible framebuffer height in scanlines (`240` NTSC, `288` PAL).
    #[inline]
    #[must_use]
    pub const fn height(&self) -> usize {
        match self.standard {
            VideoStandard::Ntsc => NTSC_HEIGHT,
            VideoStandard::Pal => PAL_HEIGHT,
        }
    }

    /// Whether the beam is currently in VBLANK (`MSTAT` bit 7 = 1).
    ///
    /// On NTSC, lines `0..19` are VBLANK and lines `19..262` (243 lines) run MARIA DLL/DMA
    /// continuously (the final 3 overscan lines still execute DLL entries and end-of-frame DLIs).
    #[inline]
    #[must_use]
    pub const fn in_vblank(&self) -> bool {
        self.scanline < self.active_start()
    }

    /// Whether MARIA DMA is enabled (`CTRL` bits 6:5 == `10`).
    #[inline]
    #[must_use]
    pub const fn dma_enabled(&self) -> bool {
        (self.ctrl & 0x60) == 0x40
    }

    /// Active framebuffer slice (`WIDTH * height()` 7-bit color indices `0..128`).
    #[inline]
    #[must_use]
    pub fn picture(&self) -> &[u8] {
        &self.frame_buf[..WIDTH * self.height()]
    }

    /// Reads a MARIA register (`$20..=$3F`, offset `0x00..=0x1F`).
    #[inline]
    #[must_use]
    pub fn read(&self, address: u16) -> u8 {
        match address & 0x1F {
            // MSTAT ($28): bit 7 = 1 during VBLANK, 0 during visible display.
            0x08 if self.in_vblank() => 0x80,
            _ => 0x00,
        }
    }

    /// Writes a MARIA register (`$20..=$3F`, offset `0x00..=0x1F`).
    #[inline]
    pub fn write(&mut self, address: u16, value: u8) {
        let reg = address & 0x1F;
        match reg {
            0x00 => self.backgrnd = value,
            0x04 => self.wsync = true,
            0x0C => self.dpph = value,
            0x10 => self.dppl = value,
            0x14 => self.chbase = value,
            0x18 => self.offset_reg = value,
            0x1C => self.ctrl = value,
            _ => {
                // Palette registers: reg = pal * 4 + c (where c = 1..=3).
                let c = usize::from(reg & 3);
                if c != 0 {
                    let pal = usize::from(reg >> 2);
                    self.palette[pal][c] = value;
                }
            }
        }
    }

    /// Renders the current scanline via MARIA DMA (if enabled and inside active display),
    /// advances the DLL state, sets `nmi_pending` when a DLI triggers, and returns the number of
    /// **MARIA clocks** consumed by DMA (`0..=400`) so the CPU can be halted accurately.
    pub fn render_scanline<F>(&mut self, mut read_mem: F) -> u32
    where
        F: FnMut(u16) -> u8,
    {
        self.nmi_pending = false;
        let active_start = self.active_start();

        // First line after VBLANK latches the DLL base from DPPH/DPPL.
        if self.scanline == active_start {
            self.dll_addr = u16::from_be_bytes([self.dpph, self.dppl]);
            self.dll_active = false;
        }

        if self.scanline < active_start {
            return 0;
        }

        let y = usize::from(self.scanline - active_start);
        let visible = y < self.height();
        let bg = self.backgrnd >> 1;

        if !self.dma_enabled() {
            if !self.headless && visible {
                let border = if (self.ctrl & 0x08) != 0 { bg } else { 0 };
                let row = &mut self.frame_buf[y * WIDTH..(y + 1) * WIDTH];
                row.fill(border);
            }
            return 0;
        }

        let mut dma_clocks: u32 = 16; // DMA startup + shutdown overhead.

        // Load a new DLL entry at the start of active display or when the previous zone finished.
        // Per the Atari 7800 Software Guide, MARIA triggers DLI NMI when fetching a DLL entry
        // whose bit 7 (DLI) is set (at the transition into that zone, e.g. line 240/241 for the
        // end-of-frame VBLANK DLI).
        if !self.dll_active {
            self.load_dll_entry(&mut read_mem);
            self.dll_active = true;
            if self.zone_dli {
                self.nmi_pending = true;
            }
            dma_clocks += 12;
        }

        // Render the Display List into the scanline buffer (or just count DMA cycles when headless).
        let mut line_buf = [0u8; WIDTH];
        let mut written = [false; WIDTH];
        let rm = self.ctrl & 0x03;
        // CTRL bit 4 (CW): 0 = 1 byte per character, 1 = 2 bytes per character.
        let cw_two_bytes = (self.ctrl & 0x10) != 0;
        let kangaroo = (self.ctrl & 0x04) != 0;
        let mut write_mode = false;

        let mut dl = self.dl_addr;
        // Safety bound: at most 96 DL objects per scanline (~400 MARIA clocks).
        for _ in 0..96 {
            let b0 = read_mem(dl);
            let b1 = read_mem(dl.wrapping_add(1));
            if (b1 & 0x5F) == 0 {
                // End of Display List (bits 4..0 == 0 and bit 6 == 0).
                dma_clocks += 8;
                break;
            }
            let (low, high, pal, width, xpos, indirect) = if (b1 & 0x1F) == 0 && (b1 & 0x40) != 0 {
                // 5-byte extended header (bits 4..0 == 0 and bit 6 == 1).
                let b2 = read_mem(dl.wrapping_add(2));
                let b3 = read_mem(dl.wrapping_add(3));
                let b4 = read_mem(dl.wrapping_add(4));
                dl = dl.wrapping_add(5);
                dma_clocks += 10;
                write_mode = (b1 & 0x80) != 0;
                let ind = (b1 & 0x20) != 0;
                let pal = usize::from(b3 >> 5);
                let w = decode_width(b3 & 0x1F);
                (b0, b2, pal, w, b4, ind)
            } else {
                // 4-byte normal header.
                let b2 = read_mem(dl.wrapping_add(2));
                let b3 = read_mem(dl.wrapping_add(3));
                dl = dl.wrapping_add(4);
                dma_clocks += 8;
                let pal = usize::from(b1 >> 5);
                let w = decode_width(b1 & 0x1F);
                (b0, b2, pal, w, b3, false)
            };

            if !self.headless {
                let mut x_cursor = u16::from(xpos) * 2; // 0..510 (wraps mod 512)
                if indirect {
                    let map_base = u16::from_be_bytes([high, low]);
                    let char_hi = self.chbase.wrapping_add(self.zone_offset);
                    for i in 0..width {
                        let ch_code = read_mem(map_base.wrapping_add(u16::from(i)));
                        dma_clocks += 3;
                        let addr0 = u16::from_be_bytes([char_hi, ch_code]);
                        let d0 = self.read_holey(addr0, &mut read_mem);
                        dma_clocks += 3;
                        self.draw_byte(
                            d0,
                            rm,
                            write_mode,
                            kangaroo,
                            pal,
                            &mut x_cursor,
                            &mut line_buf,
                            &mut written,
                        );
                        if cw_two_bytes {
                            let addr1 = u16::from_be_bytes([char_hi, ch_code.wrapping_add(1)]);
                            let d1 = self.read_holey(addr1, &mut read_mem);
                            dma_clocks += 3;
                            self.draw_byte(
                                d1,
                                rm,
                                write_mode,
                                kangaroo,
                                pal,
                                &mut x_cursor,
                                &mut line_buf,
                                &mut written,
                            );
                        }
                    }
                } else {
                    let gfx_hi = high.wrapping_add(self.zone_offset);
                    for i in 0..width {
                        let addr = u16::from_be_bytes([gfx_hi, low.wrapping_add(i)]);
                        let d = self.read_holey(addr, &mut read_mem);
                        dma_clocks += 3;
                        self.draw_byte(
                            d,
                            rm,
                            write_mode,
                            kangaroo,
                            pal,
                            &mut x_cursor,
                            &mut line_buf,
                            &mut written,
                        );
                    }
                }
            } else {
                // Headless: still charge accurate DMA clocks so CPU timing is invariant.
                let fetches = if indirect {
                    u32::from(width) * if cw_two_bytes { 3 } else { 2 }
                } else {
                    u32::from(width)
                };
                dma_clocks += fetches * 3;
            }

            if dma_clocks >= 412 {
                break;
            }
        }

        if !self.headless && visible {
            let row = &mut self.frame_buf[y * WIDTH..(y + 1) * WIDTH];
            for x in 0..WIDTH {
                row[x] = if written[x] { line_buf[x] } else { bg };
            }
        }

        // Advance zone offset; when reaching 0, the next scanline loads the next DLL entry.
        if self.zone_offset == 0 {
            self.dll_active = false;
        } else {
            self.zone_offset -= 1;
        }

        dma_clocks.min(412)
    }

    /// Advances to the next scanline, returning `true` when the frame wraps back to scanline 0.
    #[inline]
    pub fn next_scanline(&mut self) -> bool {
        self.wsync = false;
        self.scanline += 1;
        if self.scanline >= self.total_lines() {
            self.scanline = 0;
            true
        } else {
            false
        }
    }

    fn load_dll_entry<F>(&mut self, read_mem: &mut F)
    where
        F: FnMut(u16) -> u8,
    {
        let b0 = read_mem(self.dll_addr);
        let b1 = read_mem(self.dll_addr.wrapping_add(1));
        let b2 = read_mem(self.dll_addr.wrapping_add(2));
        self.dll_addr = self.dll_addr.wrapping_add(3);
        self.zone_dli = (b0 & 0x80) != 0;
        self.zone_h16 = (b0 & 0x40) != 0;
        self.zone_h8 = (b0 & 0x20) != 0;
        self.zone_offset = b0 & 0x0F;
        self.dl_addr = u16::from_be_bytes([b1, b2]);
    }

    #[inline(always)]
    fn read_holey<F>(&self, addr: u16, read_mem: &mut F) -> u8
    where
        F: FnMut(u16) -> u8,
    {
        if (self.zone_h16 && (addr & 0x9000) == 0x9000)
            || (self.zone_h8 && (addr & 0x8800) == 0x8800)
        {
            0x00
        } else {
            read_mem(addr)
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn draw_byte(
        &self,
        data: u8,
        rm: u8,
        wm: bool,
        kangaroo: bool,
        pal: usize,
        x_cursor: &mut u16,
        line_buf: &mut [u8; WIDTH],
        written: &mut [bool; WIDTH],
    ) {
        let bg = self.backgrnd >> 1;
        match (rm, wm) {
            // 160A: 4 pixels/byte, 2 dots wide each.
            (0, false) => {
                for shift in [6, 4, 2, 0] {
                    let c = usize::from((data >> shift) & 3);
                    let x = usize::from(*x_cursor);
                    *x_cursor = (*x_cursor + 2) & 0x1FF;
                    if c != 0 || kangaroo {
                        let color = if c == 0 { bg } else { self.palette[pal][c] >> 1 };
                        if x < WIDTH {
                            line_buf[x] = color;
                            written[x] = true;
                        }
                        if x + 1 < WIDTH {
                            line_buf[x + 1] = color;
                            written[x + 1] = true;
                        }
                    }
                }
            }
            // 160B: 2 pixels/byte (12 colors + transparent), 2 dots wide each.
            (0, true) => {
                // Left pixel: color = bits 7,6; palette_lo = bits 3,2.
                // Right pixel: color = bits 5,4; palette_lo = bits 1,0.
                let pixels =
                    [(((data >> 6) & 3), ((data >> 2) & 3)), (((data >> 4) & 3), (data & 3))];
                for (c, p_lo) in pixels {
                    let x = usize::from(*x_cursor);
                    *x_cursor = (*x_cursor + 2) & 0x1FF;
                    if c != 0 || kangaroo {
                        let eff_pal = (pal & 4) | usize::from(p_lo);
                        let color =
                            if c == 0 { bg } else { self.palette[eff_pal][usize::from(c)] >> 1 };
                        if x < WIDTH {
                            line_buf[x] = color;
                            written[x] = true;
                        }
                        if x + 1 < WIDTH {
                            line_buf[x + 1] = color;
                            written[x + 1] = true;
                        }
                    }
                }
            }
            // 320A: 8 single-bit pixels/byte using PxC2.
            (3, false) => {
                let fg = self.palette[pal][2] >> 1;
                for bit in (0..8).rev() {
                    let x = usize::from(*x_cursor);
                    *x_cursor = (*x_cursor + 1) & 0x1FF;
                    let on = ((data >> bit) & 1) != 0;
                    if (on || kangaroo) && x < WIDTH {
                        line_buf[x] = if on { fg } else { bg };
                        written[x] = true;
                    }
                }
            }
            // 320B: 4 2-bit pixels/byte (hi nibble = bit 1, lo nibble = bit 0).
            (2, true) => {
                let p = [
                    usize::from(((data >> 6) & 2) | ((data >> 3) & 1)),
                    usize::from(((data >> 5) & 2) | ((data >> 2) & 1)),
                    usize::from(((data >> 4) & 2) | ((data >> 1) & 1)),
                    usize::from(((data >> 3) & 2) | (data & 1)),
                ];
                for pair in 0..2 {
                    let c0 = p[pair * 2];
                    let c1 = p[pair * 2 + 1];
                    let pair_opaque = kangaroo || c0 != 0 || c1 != 0;
                    for c in [c0, c1] {
                        let x = usize::from(*x_cursor);
                        *x_cursor = (*x_cursor + 1) & 0x1FF;
                        if pair_opaque && x < WIDTH {
                            line_buf[x] = if c == 0 { bg } else { self.palette[pal][c] >> 1 };
                            written[x] = true;
                        }
                    }
                }
            }
            // 320C: 4 1-bit pixels in high nibble, 2-bit palette selector pairs in low nibble.
            (3, true) => {
                let p_left = (pal & 4) | usize::from((data >> 2) & 3);
                let p_right = (pal & 4) | usize::from(data & 3);
                for i in 0..4 {
                    let on = ((data >> (7 - i)) & 1) != 0;
                    let ep = if i < 2 { p_left } else { p_right };
                    let color = if on { self.palette[ep][2] >> 1 } else { bg };
                    // Each of the 4 pixels in 320C is 2 dots wide (actually 1 dot each for 4 pixels
                    // or 2 dots? Per 7800 Software Guide, 320C draws 4 2-dot pixels per byte).
                    let x = usize::from(*x_cursor);
                    *x_cursor = (*x_cursor + 2) & 0x1FF;
                    if on || kangaroo {
                        if x < WIDTH {
                            line_buf[x] = color;
                            written[x] = true;
                        }
                        if x + 1 < WIDTH {
                            line_buf[x + 1] = color;
                            written[x + 1] = true;
                        }
                    }
                }
            }
            // 320D: 8 1-bit pixels/byte; color index combined with palette bits 1:0.
            _ => {
                let c_odd = usize::from((pal & 1) as u8);
                let c_even = usize::from(((pal >> 1) & 1) as u8);
                let eff_pal = pal & 4;
                for i in 0..8 {
                    let bit = usize::from((data >> (7 - i)) & 1);
                    let c = (bit << 1) | if (i & 1) == 0 { c_even } else { c_odd };
                    let x = usize::from(*x_cursor);
                    *x_cursor = (*x_cursor + 1) & 0x1FF;
                    if (c != 0 || kangaroo) && x < WIDTH {
                        line_buf[x] = if c == 0 { bg } else { self.palette[eff_pal][c] >> 1 };
                        written[x] = true;
                    }
                }
            }
        }
    }
}

#[inline(always)]
const fn decode_width(raw: u8) -> u8 {
    let w = (32u8.wrapping_sub(raw & 0x1F)) & 0x1F;
    if w == 0 { 32 } else { w }
}

impl Stateful for Maria {
    /// Section `MARI`, version 1.
    fn state(&mut self, io: &mut StateIo) {
        io.section(*b"MARI", 1, |io, _| {
            let mut std_id = match self.standard {
                VideoStandard::Ntsc => 0u8,
                VideoStandard::Pal => 1u8,
            };
            std_id.state(io);
            self.backgrnd.state(io);
            for p in &mut self.palette {
                p.state(io);
            }
            self.dpph.state(io);
            self.dppl.state(io);
            self.chbase.state(io);
            self.offset_reg.state(io);
            self.ctrl.state(io);
            self.scanline.state(io);
            self.dll_addr.state(io);
            self.dl_addr.state(io);
            self.zone_offset.state(io);
            self.zone_dli.state(io);
            self.zone_h16.state(io);
            self.zone_h8.state(io);
            self.dll_active.state(io);
            self.nmi_pending.state(io);
            self.wsync.state(io);
            if io.loading() {
                self.standard = match std_id {
                    0 => VideoStandard::Ntsc,
                    1 => VideoStandard::Pal,
                    _ => {
                        io.fail("invalid MARIA video standard");
                        self.standard
                    }
                };
                if self.scanline >= self.total_lines() {
                    self.scanline = 0;
                }
                self.zone_offset &= 0x0F;
            }
        });
    }
}
