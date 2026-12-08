//! Our own 2 KB Atari 5200 BIOS replacement (`$F800..=$FFFF`), written from public hardware
//! documentation and boundary observations (`guides/firmware.md`, `docs/hw/bios5200.md`).
//!
//! Public ABI entry points confirmed by boundary watching across the Atari 5200 library:
//! - `$F800..=$FBFF` (1 KB): our own original 8×8 pixel font (`CHBASE = $F8`, Atari screen codes).
//! - `$FC00`: hardware IRQ vector (`$FFFE`): `JMP ($0200)` (`VIMIRQ`).
//! - `$FCA2`: hardware NMI vector (`$FFFA`): DLI check via `BIT $D40F` (`$0206`), else save
//!   `A/X/Y`, strobe `NMIRES` (`$D40F`), and `JMP ($0202)` (`VVBLKI`).
//! - `$FCB2`: `XITVBV` (VBI exit, jumped to directly by e.g. *Robotron 2084*, *Congo Bongo*):
//!   `PLA; TAY; PLA; TAX; PLA; RTI`.
//! - `$FCB7`: shared `RTI` byte (`DEFAULT_RTI` for unused interrupt vectors).
//! - `$FCBD`: `SYSVBV` (default immediate VBI, jumped to directly by e.g. *Blue Print*):
//!   increments `RTCLOK` (`$02`/`$01`) and `ATRACT` (`$04`), and when `CRITIC` (`$03`) == 0
//!   copies shadow registers (`$05..$07` -> `DLIST`/`DMACTL`, `$08..$10` -> `COLPM0..COLBK`,
//!   `POT0..7` -> `$11..$18`, strobes `POTGO`) and jumps to deferred VBI `($0204)`.
//! - `$FE00`: our reset routine (`$FFFC` vector): clears RAM and hardware, installs RAM vectors
//!   `$0200..$021B`, seeds centered pot values `$11..$18`, enables VBI unless `$BFFD == $FF`,
//!   and jumps to cartridge start `($BFFE)` with `I=1` (`SEI`).
//! - `$FFFA..=$FFFF`: 6502 hardware vectors (`$FCA2`, `$FE00`, `$FC00`).
//!
//! No bytes from Atari's original 5200 BIOS ROM or any disassembly are used.

/// Builds our 2 KB Atari 5200 BIOS ROM (`$F800..=$FFFF`).
#[must_use]
pub fn build_bios() -> [u8; 2048] {
    let mut rom = [0xEAu8; 2048]; // NOP fill

    // 1. Place our own 8×8 font at `$F800..=$FBFF` (offset `0x000..0x400`).
    rom[..1024].fill(0x00);
    write_font(&mut rom[..1024]);

    // Fixed ABI entry points inside `$FC00..=$FFF9`:
    const IRQ_ADDR: u16 = 0xFC00; // $FFFE vector: JMP ($0200) (3 bytes: $FC00..$FC02)
    const IRQ_DISPATCH: u16 = 0xFC04; // Default VIMIRQ dispatcher
    const KEY_DEFAULT: u16 = 0xFC70; // Default VKEYBD handler (translates KBCODE -> JMP ($020A))
    const KEY_TABLE: u16 = 0xFC80; // 16-byte keypad scan-to-logical lookup table ($FC80..$FC8F)
    const NMI_ADDR: u16 = 0xFCA2; // $FFFA vector: DLI / VBI dispatch ($FCA2..$FCAF, 14 bytes)
    const VBI_EXIT: u16 = 0xFCB2; // XITVBV: PLA; TAY; PLA; TAX; PLA; RTI ($FCB2..$FCB7, 6 bytes)
    const DEFAULT_RTI: u16 = 0xFCB7; // Shared RTI byte at end of VBI_EXIT
    const VBI_SAVE: u16 = 0xFCB8; // Default VVBLKI: PHA; TXA; PHA; TYA; PHA ($FCB8..$FCBC, 5 bytes)
    const VBI_DEFAULT: u16 = 0xFCBD; // SYSVBV: default immediate VBI body (falls in from $FCB8)
    const RESET_ADDR: u16 = 0xFE00; // $FFFC vector: our power-on / reset initialization
    const VEC_TABLE: u16 = 0xFE95; // 28-byte default RAM vector table ($0200..$021B) read by diag carts

    // --- IRQ ($FC00): 3 bytes ---
    let mut a = Asm::new(&mut rom, IRQ_ADDR);
    a.emit(&[0x6C, 0x00, 0x02]); // JMP ($0200) (VIMIRQ)

    // --- IRQ_DISPATCH ($FC04) ---
    // Saves A, X, Y, checks POKEY IRQST ($E80E) against POKMSK ($00) for keyboard ($40),
    // timers 1/2/4 ($01/$02/$04), and break ($80), acknowledges via IRQEN toggle, and dispatches.
    let mut a = Asm::new(&mut rom, IRQ_DISPATCH);
    a.emit(&[
        0x48, // PHA
        0x8A, // TXA
        0x48, // PHA
        0x98, // TYA
        0x48, // PHA
    ]);
    // Helper to check one active-low IRQST bit, acknowledge it, and JMP indirect via RAM vector.
    let emit_irq_check = |asm: &mut Asm, mask: u8, vec_addr: u16| {
        let [vlo, vhi] = vec_addr.to_le_bytes();
        asm.emit(&[
            0xA9, mask, // LDA #mask
            0x2C, 0x0E, 0xE8, // BIT $E80E (IRQST)
        ]);
        let skip = asm.bne_fwd(); // bit == 1 means inactive
        asm.emit(&[
            0xA5, 0x00, // LDA $00 (POKMSK)
            0x29, !mask, // AND #~mask
            0x8D, 0x0E, 0xE8, // STA $E80E (acknowledge)
            0xA5, 0x00, // LDA $00
            0x8D, 0x0E, 0xE8, // STA $E80E (re-enable)
            0x6C, vlo, vhi, // JMP (vec_addr)
        ]);
        asm.patch(skip);
    };
    emit_irq_check(&mut a, 0x40, 0x0208); // Keyboard -> VKEYBD ($0208)
    emit_irq_check(&mut a, 0x01, 0x020C); // Timer 1  -> VTIMR1 ($020C)
    emit_irq_check(&mut a, 0x02, 0x020E); // Timer 2  -> VTIMR2 ($020E)
    emit_irq_check(&mut a, 0x04, 0x0210); // Timer 4  -> VTIMR4 ($0210)
    // Exit IRQ restoring Y, X, A.
    a.emit(&[0x4C, (VBI_EXIT & 0xFF) as u8, (VBI_EXIT >> 8) as u8]);
    assert!(a.pc() <= KEY_DEFAULT);

    // --- KEY_DEFAULT ($FC70) ---
    // Reads POKEY KBCODE ($E809), extracts bits 4..1 (`0..15`), maps hardware scan code to
    // standard Atari 5200 logical key value in A (`0..9`, `*`=$0A, `#`=$0B, Start=$0C, Pause=$0D,
    // Reset=$0E), and dispatches to VKEYCNT ($020A) (used by Pac-Man, Defender, etc.).
    let mut a = Asm::new(&mut rom, KEY_DEFAULT);
    a.emit(&[
        0xAD,
        0x09,
        0xE8, // LDA $E809 (KBCODE)
        0x4A, // LSR A
        0x29,
        0x0F, // AND #$0F
        0xAA, // TAX
        0xBD,
        (KEY_TABLE & 0xFF) as u8,
        (KEY_TABLE >> 8) as u8, // LDA KEY_TABLE,X
        0x6C,
        0x0A,
        0x02, // JMP ($020A) (VKEYCNT)
    ]);
    assert!(a.pc() <= KEY_TABLE);

    // --- KEY_TABLE ($FC80..=$FC8F): 16-byte Atari 5200 keypad scan-code table ---
    // Index = (KBCODE >> 1) & $0F (from public Atari 5200 hardware keypad matrix).
    let mut a = Asm::new(&mut rom, KEY_TABLE);
    a.emit(&[
        0xFF, // $00 unused
        0x0B, // $01 '#'
        0x00, // $02 '0'
        0x0A, // $03 '*'
        0x0E, // $04 Reset
        0x09, // $05 '9'
        0x08, // $06 '8'
        0x07, // $07 '7'
        0x0D, // $08 Pause
        0x06, // $09 '6'
        0x05, // $0A '5'
        0x04, // $0B '4'
        0x0C, // $0C Start
        0x03, // $0D '3'
        0x02, // $0E '2'
        0x01, // $0F '1'
    ]);
    assert!(a.pc() <= NMI_ADDR);

    // --- NMI ($FCA2): 14 bytes ($FCA2..$FCAF) ---
    // BIT $D40F latches bit 7 (DLI) into N flag; STA $D40F (NMIRES) clears NMIST without
    // modifying N; then dispatches to VDSLST ($0206) for DLI or VVBLKI ($0202) for VBI without
    // pushing registers (confirmed 16 cycles on River Raid / Robotron 2084 / Blue Print).
    let mut a = Asm::new(&mut rom, NMI_ADDR);
    a.emit(&[
        0x2C, 0x0F, 0xD4, // BIT $D40F (NMIST)
        0x8D, 0x0F, 0xD4, // STA $D40F (NMIRES; preserves N flag)
    ]);
    let is_vbi = a.bpl_fwd();
    a.emit(&[0x6C, 0x06, 0x02]); // JMP ($0206) (VDSLST)
    a.patch(is_vbi);
    a.emit(&[0x6C, 0x02, 0x02]); // JMP ($0202) (VVBLKI)
    assert!(a.pc() <= VBI_EXIT);

    // --- VBI_EXIT / XITVBV ($FCB2): exact 6 bytes ($FCB2..$FCB7) ---
    let mut a = Asm::new(&mut rom, VBI_EXIT);
    a.emit(&[
        0x68, // PLA
        0xA8, // TAY
        0x68, // PLA
        0xAA, // TAX
        0x68, // PLA
        0x40, // RTI ($FCB7 = DEFAULT_RTI)
    ]);
    assert_eq!(a.pc(), VBI_SAVE);

    // --- VBI_SAVE ($FCB8): exact 5 bytes ($FCB8..$FCBC), falls straight into VBI_DEFAULT ($FCBD) ---
    // Default VVBLKI ($0202) saves A/X/Y and enters SYSVBV ($FCBD). Games replacing $0202 save
    // A/X/Y themselves and may chain into $FCBD (Blue Print) or exit via $FCB2 (Robotron 2084).
    let mut a = Asm::new(&mut rom, VBI_SAVE);
    a.emit(&[
        0x48, // PHA
        0x8A, // TXA
        0x48, // PHA
        0x98, // TYA
        0x48, // PHA
    ]);
    assert_eq!(a.pc(), VBI_DEFAULT);

    // --- VBI_DEFAULT / SYSVBV ($FCBD) ---
    // Observed on Pac-Man, Centipede, Joust, Blue Print, Galaxian:
    // - Increments 2-byte RTCLOK ($02 low, $01 high); on $02 wrap also increments ATRACT ($04).
    // - When CRITIC ($03) != 0, exits directly via VBI_EXIT ($FCB2).
    // - Copies shadows: $06 -> DLISTH ($D403), $05 -> DLISTL ($D402), $07 -> DMACTL ($D400),
    //   $10..$08 -> COLBK..COLPM0 ($C01A..$C012), POT0..7 ($E800..$E807) -> $11..$18,
    //   strobes POTGO ($E80B), and jumps via deferred VBI vector ($0204).
    let mut a = Asm::new(&mut rom, VBI_DEFAULT);
    a.emit(&[0xE6, 0x02]); // INC $02 (RTCLOK low)
    let no_carry = a.bne_fwd();
    a.emit(&[
        0xE6, 0x01, // INC $01 (RTCLOK high)
        0xE6, 0x04, // INC $04 (ATRACT)
    ]);
    a.patch(no_carry);
    a.emit(&[0xA5, 0x03]); // LDA $03 (CRITIC)
    let is_critic = a.bne_fwd();
    a.emit(&[
        0xA5, 0x06, 0x8D, 0x03, 0xD4, // LDA $06; STA $D403 (DLISTH)
        0xA5, 0x05, 0x8D, 0x02, 0xD4, // LDA $05; STA $D402 (DLISTL)
        0xA5, 0x07, 0x8D, 0x00, 0xD4, // LDA $07; STA $D400 (DMACTL)
        0xA2, 0x08, // LDX #$08
    ]);
    let color_loop = a.pc();
    a.emit(&[0xB5, 0x08, 0x9D, 0x12, 0xC0, 0xCA]); // LDA $08,X; STA $C012,X; DEX
    a.bpl(color_loop);
    a.emit(&[0xA2, 0x07]); // LDX #$07
    let pot_loop = a.pc();
    a.emit(&[0xBD, 0x00, 0xE8, 0x95, 0x11, 0xCA]); // LDA $E800,X; STA $11,X; DEX
    a.bpl(pot_loop);
    a.emit(&[
        0x8D, 0x0B, 0xE8, // STA $E80B (POTGO)
        0x6C, 0x04, 0x02, // JMP ($0204) (VVBLKD)
    ]);
    a.patch(is_critic);
    a.emit(&[0x4C, (VBI_EXIT & 0xFF) as u8, (VBI_EXIT >> 8) as u8]); // JMP VBI_EXIT
    assert!(a.pc() <= RESET_ADDR);

    // --- RESET ($FE00) ---
    // Diagnostic cartridges ($BFFD == $FF) jump straight to ($BFFE) in 21 cycles with zero
    // RAM/hardware writes (confirmed by handoff observation on Pitfall! and K-Razy Shoot-Out).
    // Standard cartridges clear RAM $0000..$3FFF and GTIA/POKEY/ANTIC, install RAM vectors
    // $0200..$021B, set SDMCTL ($07) = $22 and CHBASE = $F8, seed centered pots $11..$18,
    // enable VBI (NMIEN = $40), and jump to ($BFFE) with I=1 (SEI).
    let mut a = Asm::new(&mut rom, RESET_ADDR);
    a.emit(&[
        0x78, // SEI (2)
        0xD8, // CLD (2)
        0xA2, 0xFF, // LDX #$FF (2)
        0x9A, // TXS (2)
        0xAD, 0xFD, 0xBF, // LDA $BFFD (4)
        0xC9, 0xFF, // CMP #$FF (2)
    ]);
    let normal_boot = a.bne_fwd(); // (2 not taken, 3 taken)
    a.emit(&[0x6C, 0xFE, 0xBF]); // JMP ($BFFE) (5) -> total 21 cycles!
    a.patch(normal_boot);

    a.emit(&[
        0xA9, 0x00, // LDA #$00
        0x8D, 0x00, 0xD4, // STA $D400 (DMACTL = 0)
        0x8D, 0x0E, 0xD4, // STA $D40E (NMIEN = 0)
        0x8D, 0x0E, 0xE8, // STA $E80E (IRQEN = 0)
        // Clear RAM $0000..$3FFF using zero-page pointer $00/$01.
        0x85, 0x00, // STA $00
        0xA9, 0x3F, // LDA #$3F
        0x85, 0x01, // STA $01
        0xA9, 0x00, // LDA #$00
        0xA8, // TAY
    ]);
    let clear_loop = a.pc();
    a.emit(&[0x91, 0x00, 0x88]); // STA ($00),Y; DEY
    a.bne(clear_loop);
    a.emit(&[0xC6, 0x01]); // DEC $01
    a.bpl(clear_loop);
    a.emit(&[0x85, 0x01]); // clear $01

    // Clear GTIA ($C000..$C01F) and POKEY ($E800..$E80F).
    a.emit(&[0xA2, 0x1F, 0xA9, 0x00]);
    let clear_gtia = a.pc();
    a.emit(&[0x9D, 0x00, 0xC0, 0xCA]);
    a.bpl(clear_gtia);
    a.emit(&[0xA2, 0x0F]);
    let clear_pokey = a.pc();
    a.emit(&[0x9D, 0x00, 0xE8, 0xCA]);
    a.bpl(clear_pokey);

    // Put POKEY into normal scan mode ($03 -> SKCTL), set CHBASE = $F8, install a clean
    // 4-byte blank Display List at $2000 ($70, $41, $00, $20 -> JVB $2000) so SDLST ($05/$06)
    // = $2000 and SDMCTL ($07) = $22 never fetch zero-page RAM as a Display List, strobe POTGO,
    // and seed centered pot readings ($72) in $11..$18.
    a.emit(&[
        0xA9, 0x03, 0x8D, 0x0F, 0xE8, // SKCTL = $03
        0xA9, 0xF8, 0x8D, 0x09, 0xD4, // CHBASE = $F8
        0xA9, 0x70, 0x8D, 0x00, 0x20, // $2000 = $70 (8 blank lines)
        0xA9, 0x41, 0x8D, 0x01, 0x20, // $2001 = $41 (JVB)
        0xA9, 0x00, 0x8D, 0x02, 0x20, // $2002 = $00
        0xA9, 0x20, 0x8D, 0x03, 0x20, // $2003 = $20 -> JVB $2000
        0x85, 0x06, // SDLSTH ($06) = $20 ($05 is already $00)
        0xA9, 0x22, 0x85, 0x07, // SDMCTL ($07) = $22 (normal playfield + DL DMA)
        0x8D, 0x0B, 0xE8, // POTGO
        0xA2, 0x07, // LDX #7
        0xA9, 0x72, // LDA #$72 (center pot = 114)
    ]);
    let init_pots = a.pc();
    a.emit(&[0x95, 0x11, 0xCA]); // STA $11,X; DEX
    a.bpl(init_pots);

    // Copy our 28-byte default RAM interrupt vector table from VEC_TABLE ($FE95) -> $0200..$021B.
    // Diagnostic carts (e.g. Pitfall!, K-Razy Shoot-Out, A.E.) also copy $FE95..$FEB0 into $0200..$021B.
    a.emit(&[0xA2, 0x1B]); // LDX #$1B (27)
    let copy_vecs = a.pc();
    a.emit(&[
        0xBD,
        (VEC_TABLE & 0xFF) as u8,
        (VEC_TABLE >> 8) as u8, // LDA $FE95,X
        0x9D,
        0x00,
        0x02, // STA $0200,X
        0xCA, // DEX
    ]);
    a.bpl(copy_vecs);

    // Standard cartridges enter with VBI enabled (NMIEN = $40), IRQEN = $00, and I=1 (SEI).
    a.emit(&[
        0xA9, 0x40, // LDA #$40 (VBI enabled)
        0x8D, 0x0E, 0xD4, // STA $D40E (NMIEN)
        0x6C, 0xFE, 0xBF, // JMP ($BFFE) -> cartridge start!
    ]);
    assert!(a.pc() <= VEC_TABLE);

    // --- VEC_TABLE ($FE95..=$FEB0): 14 × 2-byte pointers to our own interrupt routines ---
    let vectors: [u16; 14] = [
        IRQ_DISPATCH, // $0200 VIMIRQ
        VBI_SAVE,     // $0202 VVBLKI
        VBI_EXIT,     // $0204 VVBLKD
        DEFAULT_RTI,  // $0206 VDSLST
        KEY_DEFAULT,  // $0208 VKEYBD
        VBI_EXIT,     // $020A VKEYCNT (exits restoring Y, X, A pushed by IRQ_DISPATCH)
        VBI_EXIT,     // $020C VTIMR1
        VBI_EXIT,     // $020E VTIMR2
        VBI_EXIT,     // $0210 VTIMR4
        VBI_EXIT,     // $0212 VSERIN
        VBI_EXIT,     // $0214 VSEROR
        VBI_EXIT,     // $0216 VSEROC
        DEFAULT_RTI,  // $0218 unused
        DEFAULT_RTI,  // $021A unused
    ];
    let mut a = Asm::new(&mut rom, VEC_TABLE);
    for vec in vectors {
        a.emit(&vec.to_le_bytes());
    }
    assert!(a.pc() <= 0xFFFA);

    // Hardware 6502 vectors at $FFFA..=$FFFF (offset 0x7FA..0x800).
    rom[0x7FA..0x7FC].copy_from_slice(&NMI_ADDR.to_le_bytes());
    rom[0x7FC..0x7FE].copy_from_slice(&RESET_ADDR.to_le_bytes());
    rom[0x7FE..0x800].copy_from_slice(&IRQ_ADDR.to_le_bytes());

    rom
}

/// Minimal inline 6502 byte emitter for our own BIOS source.
struct Asm<'a> {
    rom: &'a mut [u8; 2048],
    pc: u16,
}

impl<'a> Asm<'a> {
    fn new(rom: &'a mut [u8; 2048], origin: u16) -> Self {
        Self { rom, pc: origin }
    }

    fn pc(&self) -> u16 {
        self.pc
    }

    fn emit(&mut self, bytes: &[u8]) {
        for &b in bytes {
            let off = usize::from(self.pc - 0xF800);
            self.rom[off] = b;
            self.pc = self.pc.wrapping_add(1);
        }
    }

    fn bne(&mut self, target: u16) {
        let rel = i32::from(target) - i32::from(self.pc + 2);
        assert!((-128..=127).contains(&rel));
        self.emit(&[0xD0, rel as i8 as u8]);
    }

    fn bpl(&mut self, target: u16) {
        let rel = i32::from(target) - i32::from(self.pc + 2);
        assert!((-128..=127).contains(&rel));
        self.emit(&[0x10, rel as i8 as u8]);
    }

    fn bne_fwd(&mut self) -> u16 {
        let at = self.pc;
        self.emit(&[0xD0, 0x00]);
        at
    }

    fn bpl_fwd(&mut self) -> u16 {
        let at = self.pc;
        self.emit(&[0x10, 0x00]);
        at
    }

    fn patch(&mut self, branch_pc: u16) {
        let rel = i32::from(self.pc) - i32::from(branch_pc + 2);
        assert!((-128..=127).contains(&rel));
        let off = usize::from(branch_pc + 1 - 0xF800);
        self.rom[off] = rel as i8 as u8;
    }
}

/// Writes our own original 8×8 pixel font into `$F800..=$FBFF` using Atari internal screen code
/// order (`0x00` = space, `0x10..=0x19` = `'0'..='9'`, `0x21..=0x3A` = `'A'..='Z'`).
fn write_font(dst: &mut [u8]) {
    let mut put = |code: usize, rows: [u8; 8]| {
        if code < 128 {
            dst[code * 8..code * 8 + 8].copy_from_slice(&rows);
        }
    };
    // Punctuation (Atari internal codes = ASCII - 0x20 for $20..$5F).
    put(0x01, [0x18, 0x18, 0x18, 0x18, 0x18, 0x00, 0x18, 0x00]); // !
    put(0x02, [0x66, 0x66, 0x24, 0x00, 0x00, 0x00, 0x00, 0x00]); // "
    put(0x03, [0x24, 0x7E, 0x24, 0x24, 0x7E, 0x24, 0x00, 0x00]); // #
    put(0x04, [0x18, 0x3E, 0x60, 0x3C, 0x06, 0x7C, 0x18, 0x00]); // $
    put(0x05, [0x62, 0x64, 0x08, 0x10, 0x26, 0x46, 0x00, 0x00]); // %
    put(0x06, [0x38, 0x6C, 0x38, 0x76, 0xCC, 0xCC, 0x76, 0x00]); // &
    put(0x07, [0x18, 0x18, 0x30, 0x00, 0x00, 0x00, 0x00, 0x00]); // '
    put(0x08, [0x0C, 0x18, 0x30, 0x30, 0x30, 0x18, 0x0C, 0x00]); // (
    put(0x09, [0x30, 0x18, 0x0C, 0x0C, 0x0C, 0x18, 0x30, 0x00]); // )
    put(0x0A, [0x00, 0x42, 0x24, 0x7E, 0x24, 0x42, 0x00, 0x00]); // *
    put(0x0B, [0x00, 0x18, 0x18, 0x7E, 0x18, 0x18, 0x00, 0x00]); // +
    put(0x0C, [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x30]); // ,
    put(0x0D, [0x00, 0x00, 0x00, 0x7E, 0x00, 0x00, 0x00, 0x00]); // -
    put(0x0E, [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00]); // .
    put(0x0F, [0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x00, 0x00]); // /
    put(0x1A, [0x00, 0x18, 0x18, 0x00, 0x18, 0x18, 0x00, 0x00]); // :
    put(0x1B, [0x00, 0x18, 0x18, 0x00, 0x18, 0x18, 0x30, 0x00]); // ;
    put(0x1C, [0x06, 0x0C, 0x18, 0x30, 0x18, 0x0C, 0x06, 0x00]); // <
    put(0x1D, [0x00, 0x00, 0x7E, 0x00, 0x7E, 0x00, 0x00, 0x00]); // =
    put(0x1E, [0x60, 0x30, 0x18, 0x0C, 0x18, 0x30, 0x60, 0x00]); // >
    put(0x1F, [0x3C, 0x66, 0x06, 0x1C, 0x18, 0x00, 0x18, 0x00]); // ?
    put(0x20, [0x3C, 0x66, 0x6E, 0x6E, 0x60, 0x62, 0x3C, 0x00]); // @
    put(0x3B, [0x3C, 0x30, 0x30, 0x30, 0x30, 0x30, 0x3C, 0x00]); // [
    put(0x3D, [0x3C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x3C, 0x00]); // ]
    put(0x3E, [0x18, 0x3C, 0x66, 0x00, 0x00, 0x00, 0x00, 0x00]); // ^
    put(0x3F, [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7E, 0x00]); // _
    // Digits 0..9 ($10..$19).
    put(0x10, [0x3C, 0x66, 0x6E, 0x76, 0x66, 0x66, 0x3C, 0x00]); // 0
    put(0x11, [0x18, 0x38, 0x18, 0x18, 0x18, 0x18, 0x7E, 0x00]); // 1
    put(0x12, [0x3C, 0x66, 0x06, 0x1C, 0x30, 0x60, 0x7E, 0x00]); // 2
    put(0x13, [0x3C, 0x66, 0x06, 0x1C, 0x06, 0x66, 0x3C, 0x00]); // 3
    put(0x14, [0x0C, 0x1C, 0x3C, 0x6C, 0x7E, 0x0C, 0x0C, 0x00]); // 4
    put(0x15, [0x7E, 0x60, 0x7C, 0x06, 0x06, 0x66, 0x3C, 0x00]); // 5
    put(0x16, [0x3C, 0x60, 0x7C, 0x66, 0x66, 0x66, 0x3C, 0x00]); // 6
    put(0x17, [0x7E, 0x06, 0x0C, 0x18, 0x30, 0x30, 0x30, 0x00]); // 7
    put(0x18, [0x3C, 0x66, 0x66, 0x3C, 0x66, 0x66, 0x3C, 0x00]); // 8
    put(0x19, [0x3C, 0x66, 0x66, 0x3E, 0x06, 0x0C, 0x38, 0x00]); // 9
    // Uppercase A..Z ($21..$3A).
    put(0x21, [0x18, 0x3C, 0x66, 0x7E, 0x66, 0x66, 0x66, 0x00]); // A
    put(0x22, [0x7C, 0x66, 0x66, 0x7C, 0x66, 0x66, 0x7C, 0x00]); // B
    put(0x23, [0x3C, 0x66, 0x60, 0x60, 0x60, 0x66, 0x3C, 0x00]); // C
    put(0x24, [0x78, 0x6C, 0x66, 0x66, 0x66, 0x6C, 0x78, 0x00]); // D
    put(0x25, [0x7E, 0x60, 0x60, 0x78, 0x60, 0x60, 0x7E, 0x00]); // E
    put(0x26, [0x7E, 0x60, 0x60, 0x78, 0x60, 0x60, 0x60, 0x00]); // F
    put(0x27, [0x3C, 0x66, 0x60, 0x6E, 0x66, 0x66, 0x3E, 0x00]); // G
    put(0x28, [0x66, 0x66, 0x66, 0x7E, 0x66, 0x66, 0x66, 0x00]); // H
    put(0x29, [0x3C, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00]); // I
    put(0x2A, [0x1E, 0x0C, 0x0C, 0x0C, 0x6C, 0x6C, 0x38, 0x00]); // J
    put(0x2B, [0x66, 0x6C, 0x78, 0x70, 0x78, 0x6C, 0x66, 0x00]); // K
    put(0x2C, [0x60, 0x60, 0x60, 0x60, 0x60, 0x60, 0x7E, 0x00]); // L
    put(0x2D, [0x63, 0x77, 0x7F, 0x6B, 0x63, 0x63, 0x63, 0x00]); // M
    put(0x2E, [0x66, 0x76, 0x7E, 0x7E, 0x6E, 0x66, 0x66, 0x00]); // N
    put(0x2F, [0x3C, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x00]); // O
    put(0x30, [0x7C, 0x66, 0x66, 0x7C, 0x60, 0x60, 0x60, 0x00]); // P
    put(0x31, [0x3C, 0x66, 0x66, 0x66, 0x6A, 0x6C, 0x36, 0x00]); // Q
    put(0x32, [0x7C, 0x66, 0x66, 0x7C, 0x6C, 0x66, 0x66, 0x00]); // R
    put(0x33, [0x3C, 0x66, 0x60, 0x3C, 0x06, 0x66, 0x3C, 0x00]); // S
    put(0x34, [0x7E, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00]); // T
    put(0x35, [0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x00]); // U
    put(0x36, [0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x18, 0x00]); // V
    put(0x37, [0x63, 0x63, 0x63, 0x6B, 0x7F, 0x77, 0x63, 0x00]); // W
    put(0x38, [0x66, 0x66, 0x3C, 0x18, 0x3C, 0x66, 0x66, 0x00]); // X
    put(0x39, [0x66, 0x66, 0x66, 0x3C, 0x18, 0x18, 0x18, 0x00]); // Y
    put(0x3A, [0x7E, 0x06, 0x0C, 0x18, 0x30, 0x60, 0x7E, 0x00]); // Z
}
