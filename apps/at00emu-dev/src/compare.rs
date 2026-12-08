//! Boundary watching of the Atari 5200 BIOS via `forge-firmware` (`guides/firmware.md`).
//!
//! Only compiled when `--features firmware` is passed to `at00emu-dev`. Never enabled in
//! standalone, libretro, lab, or any published build.

use std::borrow::Cow;
use std::collections::BTreeSet;

use at00emu_core::a5200::antic::{CYCLES_PER_LINE, TOTAL_LINES};
use at00emu_core::a5200::cart::Cartridge;
use at00emu_core::a5200::{Atari5200, bios};
use at00emu_core::input::{Input, stick, switch};
use forge_6502::Bus as CpuBus;
use forge_firmware::{Call, Known, Memory, Options, Register, Watched, Write, compare, identify};

/// Known good Atari 5200 BIOS dumps (SHA-1 hashes only).
pub const KNOWN_5200: &[Known] = &[
    Known { sha1: "6ad7a1e8c9fad486fbec9498cb48bf5bc3adc530", name: "Atari 5200 BIOS (4-port)" },
    Known { sha1: "b68917d099e754802711243726c8c383430c18f7", name: "Atari 5200 BIOS (2-port)" },
];

/// Known good Atari 7800 BIOS dumps (SHA-1 hashes only).
#[allow(dead_code)]
pub const KNOWN_7800: &[Known] = &[
    Known { sha1: "d9d134bb6b36907c615a594cc7688f7bfcef5b43", name: "Atari 7800 BIOS (NTSC)" },
    Known { sha1: "5a140136a16d1d83e4ff32a19409ca376a8df874", name: "Atari 7800 BIOS (PAL)" },
];

/// Identifies a BIOS dump against known hashes (printing a warning if unknown).
pub fn check_known(dump: &[u8], known: &[Known]) {
    match identify(dump, known) {
        Ok(name) => eprintln!("firmware: {name}"),
        Err(sha1) => eprintln!("firmware: unknown dump (sha1 {sha1})"),
    }
}

/// Thin `CpuBus` adapter that records BIOS data reads (`$F800..$FFFF`, excluding instruction
/// fetches via `Bus::program`/`read_known`) and chip port writes (`$C000..$EFFF`).
struct WatchingBus<'a> {
    inner: &'a mut at00emu_core::a5200::Bus,
    reads: &'a mut Option<Vec<u32>>,
    writes: &'a mut Option<(Vec<Write>, usize)>,
}

impl CpuBus for WatchingBus<'_> {
    fn nmi(&mut self) -> bool {
        self.inner.nmi()
    }

    fn irq(&mut self) -> bool {
        self.inner.irq()
    }

    fn program(&mut self, address: u16) -> Option<[u8; 3]> {
        if (0xF800..=0xFFFD).contains(&address) {
            let off = usize::from(address - 0xF800);
            Some([self.inner.bios[off], self.inner.bios[off + 1], self.inner.bios[off + 2]])
        } else {
            None
        }
    }

    fn read_known(&mut self, address: u16, _value: u8) -> u8 {
        self.inner.read(address)
    }

    fn read(&mut self, address: u16) -> u8 {
        if address >= 0xF800
            && let Some(reads) = self.reads.as_mut()
        {
            reads.push(u32::from(address));
        }
        self.inner.read(address)
    }

    fn write(&mut self, address: u16, value: u8) {
        if (0xC000..=0xEFFF).contains(&address)
            && let Some((list, total)) = self.writes.as_mut()
        {
            if list.len() < 64 {
                list.push(Write { address: u32::from(address), value: u32::from(value), bytes: 1 });
            }
            *total += 1;
        }
        self.inner.write(address, value);
    }
}

/// Watched Atari 5200 machine for `forge-firmware::compare`.
#[derive(Clone)]
pub struct Watched5200 {
    machine: Atari5200,
    cycles: u64,
    reads: Option<Vec<u32>>,
    writes: Option<(Vec<Write>, usize)>,
}

impl Watched5200 {
    /// Creates a watched Atari 5200 using the supplied 2 KB BIOS dump.
    pub fn new(rom: &[u8], bios_rom: [u8; 2048]) -> Result<Self, String> {
        let cart = Cartridge::load(rom).map_err(|e| e.to_string())?;
        let machine = Atari5200::from_cartridge(cart, bios_rom);
        Ok(Self { machine, cycles: 0, reads: None, writes: None })
    }

    fn advance_line_if_needed(&mut self) {
        while self.machine.bus.line_cycles >= CYCLES_PER_LINE {
            self.machine.bus.line_cycles -= CYCLES_PER_LINE;
            self.machine.bus.antic.next_scanline();
            let bus = &mut self.machine.bus;
            let dma = bus.antic.step_scanline(&mut bus.gtia, |addr| match addr {
                0x0000..=0x3FFF => bus.ram[usize::from(addr)],
                0x4000..=0xBFFF => bus.cart.dma_read(addr),
                0xF800..=0xFFFF => bus.bios[usize::from(addr - 0xF800)],
                _ => 0xFF,
            });
            bus.line_cycles += dma;
            self.cycles += u64::from(dma);
        }
    }
}

fn input_from_bits(bits: u32) -> Input {
    let mut input = Input::default();
    if (bits & 1) != 0 {
        input.switches |= switch::RESET; // 5200 Start
    }
    if (bits & 2) != 0 {
        input.joysticks[0] |= stick::FIRE;
    }
    input
}

impl Watched for Watched5200 {
    fn begin_frame(&mut self, input: u32) -> u64 {
        self.machine.bus.pokey.clear_audio();
        self.machine.bus.apply_input(input_from_bits(input));
        self.cycles + self.frame_cycles()
    }

    fn end_frame(&mut self) {}

    fn step(&mut self) -> bool {
        self.advance_line_if_needed();
        if self.machine.bus.antic.wsync {
            let rem = CYCLES_PER_LINE.saturating_sub(self.machine.bus.line_cycles).max(1);
            self.machine.bus.line_cycles += rem;
            self.cycles += u64::from(rem);
            self.advance_line_if_needed();
            return false;
        }
        let before_cycles = self.machine.cpu.cycles();
        let before_sp = self.machine.cpu.s;
        {
            let mut bus = WatchingBus {
                inner: &mut self.machine.bus,
                reads: &mut self.reads,
                writes: &mut self.writes,
            };
            self.machine.cpu.step(&mut bus);
        }
        let delta = self.machine.cpu.cycles().saturating_sub(before_cycles);
        self.cycles += delta;
        self.advance_line_if_needed();
        // An interrupt (NMI/IRQ) pushes 3 bytes onto the stack and takes 7 cycles.
        delta == 7 && before_sp.wrapping_sub(self.machine.cpu.s) == 3
    }

    fn cycles(&self) -> u64 {
        self.cycles
    }

    fn frame_cycles(&self) -> u64 {
        u64::from(TOTAL_LINES) * u64::from(CYCLES_PER_LINE)
    }

    fn pc(&self) -> u32 {
        u32::from(self.machine.cpu.pc)
    }

    fn sp(&self) -> u32 {
        0x0100 + u32::from(self.machine.cpu.s)
    }

    fn in_firmware(&self, address: u32) -> bool {
        (0xF800..=0xFFFF).contains(&address)
    }

    fn entered(&self, from: u32) -> Option<Call> {
        let now = self.pc();
        if !self.in_firmware(from) && self.in_firmware(now) {
            Some(Call { entry: now, from, back: self.sp() })
        } else {
            None
        }
    }

    fn registers(&self) -> Vec<Register> {
        let c = &self.machine.cpu;
        vec![
            Register { name: "A", value: u64::from(c.a), bytes: 1, compared: 0xFF },
            Register { name: "X", value: u64::from(c.x), bytes: 1, compared: 0xFF },
            Register { name: "Y", value: u64::from(c.y), bytes: 1, compared: 0xFF },
            Register { name: "P", value: u64::from(c.p), bytes: 1, compared: 0xCF },
        ]
    }

    fn take_registers(&mut self, from: &Self) {
        self.machine.cpu.a = from.machine.cpu.a;
        self.machine.cpu.x = from.machine.cpu.x;
        self.machine.cpu.y = from.machine.cpu.y;
        self.machine.cpu.p = from.machine.cpu.p;
    }

    fn memories(&self) -> Vec<Memory<'_>> {
        vec![Memory {
            name: "ram",
            base: 0x0000,
            bytes: Cow::Borrowed(&self.machine.bus.ram),
            stack: true,
            followed: true,
        }]
    }

    fn take_memory(&mut self, name: &str, from: &Self) {
        if name == "ram" {
            self.machine.bus.ram = from.machine.bus.ram;
        }
    }

    fn note_reads(&mut self) {
        self.reads = Some(Vec::new());
    }

    fn take_reads(&mut self) -> Vec<u32> {
        self.reads.take().unwrap_or_default()
    }

    fn note_writes(&mut self) {
        self.writes = Some((Vec::new(), 0));
    }

    fn take_writes(&mut self) -> (Vec<Write>, usize) {
        self.writes.take().unwrap_or_default()
    }

    fn firmware_byte(&self, address: u32) -> u8 {
        if (0xF800..=0xFFFF).contains(&address) {
            self.machine.bus.bios[(address - 0xF800) as usize]
        } else {
            0
        }
    }

    fn use_ours(&mut self) {
        self.machine.bus.bios = bios::build_bios();
    }
}

/// Runs `forge_firmware::compare` on an Atari 5200 ROM against a 2 KB reference BIOS dump.
pub fn run_compare_5200(
    rom: &[u8],
    bios_bytes: &[u8],
    frames: usize,
    detail: usize,
) -> Result<(), String> {
    let bios_arr: [u8; 2048] = bios_bytes
        .try_into()
        .map_err(|_| format!("expected 2048-byte 5200 BIOS, got {}", bios_bytes.len()))?;
    check_known(bios_bytes, KNOWN_5200);
    let mut watched = Watched5200::new(rom, bios_arr)?;
    let opts = Options { frames, detail, ..Options::default() };
    let report = compare(
        &mut watched,
        &|f| u32::from((60..70).contains(&f) || (280..290).contains(&f)),
        &opts,
    );
    print!("{}", report.text());
    Ok(())
}

/// Watches the power-on handoff from reset until the first instruction fetched in cartridge space
/// (`$4000..$BFFF`), comparing the real 5200 BIOS with ours at the boundary (hiding any RAM values
/// matching bytes read from the real BIOS ROM).
pub fn run_handoff_5200(rom: &[u8], bios_bytes: &[u8]) -> Result<(), String> {
    let bios_arr: [u8; 2048] = bios_bytes
        .try_into()
        .map_err(|_| format!("expected 2048-byte 5200 BIOS, got {}", bios_bytes.len()))?;
    check_known(bios_bytes, KNOWN_5200);
    let mut real = Watched5200::new(rom, bios_arr)?;
    let mut ours = Watched5200::new(rom, bios::build_bios())?;

    real.note_reads();
    real.note_writes();
    let max_cycles = 500 * real.frame_cycles();
    while real.in_firmware(real.pc()) && real.cycles() < max_cycles {
        real.step();
    }
    let real_reads: BTreeSet<u8> =
        real.take_reads().into_iter().map(|a| real.firmware_byte(a)).collect();
    let (real_writes, real_wc) = real.take_writes();

    ours.note_writes();
    while ours.in_firmware(ours.pc()) && ours.cycles() < max_cycles {
        ours.step();
    }
    let (ours_writes, ours_wc) = ours.take_writes();

    println!(
        "handoff real: PC=${:04X} S=${:02X} P=${:02X} A=${:02X} X=${:02X} Y=${:02X} cycles={} ({:.1} frames) writes={real_wc}",
        real.machine.cpu.pc,
        real.machine.cpu.s,
        real.machine.cpu.p,
        real.machine.cpu.a,
        real.machine.cpu.x,
        real.machine.cpu.y,
        real.cycles(),
        real.cycles() as f64 / real.frame_cycles() as f64,
    );
    println!(
        "handoff ours: PC=${:04X} S=${:02X} P=${:02X} A=${:02X} X=${:02X} Y=${:02X} cycles={} ({:.1} frames) writes={ours_wc}",
        ours.machine.cpu.pc,
        ours.machine.cpu.s,
        ours.machine.cpu.p,
        ours.machine.cpu.a,
        ours.machine.cpu.x,
        ours.machine.cpu.y,
        ours.cycles(),
        ours.cycles() as f64 / ours.frame_cycles() as f64,
    );
    println!(
        "hardware real: DMACTL=${:02X} DLIST=${:04X} CHBASE=${:02X} NMIEN=${:02X} CONSOL=${:02X}",
        real.machine.bus.antic.dmactl,
        real.machine.bus.antic.dlist,
        real.machine.bus.antic.chbase,
        real.machine.bus.antic.nmien,
        real.machine.bus.gtia.consol,
    );
    println!(
        "hardware ours: DMACTL=${:02X} DLIST=${:04X} CHBASE=${:02X} NMIEN=${:02X} CONSOL=${:02X}",
        ours.machine.bus.antic.dmactl,
        ours.machine.bus.antic.dlist,
        ours.machine.bus.antic.chbase,
        ours.machine.bus.antic.nmien,
        ours.machine.bus.gtia.consol,
    );

    // Show non-zero RAM bytes in $0000..$02FF (hiding any byte matching a ROM read).
    println!("RAM $0000..$02FF non-zero differences:");
    for addr in 0..0x0300usize {
        let r = real.machine.bus.ram[addr];
        let o = ours.machine.bus.ram[addr];
        if r != o {
            let r_str =
                if real_reads.contains(&r) { "rom".to_string() } else { format!("${r:02X}") };
            println!("  ${addr:04X}: real={r_str} ours=${o:02X}");
        }
    }
    let _ = (real_writes, ours_writes);
    Ok(())
}
