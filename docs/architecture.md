# Architecture

at00emu emulates three Atari consoles (2600, 7800, and 5200) inside a single deterministic,
frame-stepped Rust core (`crates/at00emu-core`) built on shared chip crates from `forge`. There
are no threads, host clocks, file I/O, or platform APIs inside the core.

## Crates and apps

Dependencies flow strictly downward from `apps/` into `crates/at00emu-core` and shared `forge`
crates. None of `crates/at00emu-core` depends on any front end or optional extra.

| Layer | Crate / App | Owns |
|---|---|---|
| Shared chips (`forge`) | `forge-6502` | Bus-cycle-exact NMOS 6502 (with decimal mode) driving the 2600's 6507 and the 7800/5200's 6502C SALLY |
| Shared chips (`forge`) | `forge-tia` | Atari TIA video, horizontal counters, `HMOVE`, collisions, 2-channel polynomial audio, fire/paddle inputs, NTSC/PAL palettes |
| Shared chips (`forge`) | `forge-riot` | MOS 6532 RIOT (128 B RAM, `SWCHA`/`SWCHB`, PA7 edge detect, O(1) batch-tick interval timer) |
| Shared chips (`forge`) | `forge-pokey` | Atari POKEY (4-channel audio, timers, `RANDOM`, 8 analog pots, keypad IRQ) |
| Core | `crates/at00emu-core` | `#![forbid(unsafe_code)]`; `a2600`, `a7800`, and `a5200` machines, MARIA, ANTIC, GTIA, cartridge mappers, DPC, built-in 5200 BIOS replacement, unified `Console` facade, `forge-state` savestates, and `lab::identify` |
| Standalone app | `apps/at00emu` | `forge-app` wrapper: menu settings, dynamic per-system visibility, controller/mouse/paddle/driving/5200-stick mapping, optional extras (`phosphor`, `palettes`, `overscan`, `ntsc`, `keypad`, `dual_stick`), and `--core` / `--control` modes |
| Core library | `apps/at00emu-libretro` | Dual-export `cdylib` (`forge-libretro` + `forge-c` v0.2 ABI) over `at00emu::CORE` with controller assets and `.a7800` header identity |
| WebAssembly | `apps/at00emu-wasm` | Zero-import `wasm32-unknown-unknown` core via `forge-wasm` over `at00emu::CORE` |
| Compatibility lab | `apps/at00emu-lab` | Headless unattended library sweeps and compatibility batch packing via `forge-sweep` |
| Developer CLI | `apps/at00emu-dev` | `run`, `verify`, `core`, `reload`, `shot`, `wav`, `info`, plus opt-in `--features firmware` boundary watcher (`compare`, `handoff`) |

## Clocks and timing

| Console | Master clock | CPU clock | Line geometry | Frame geometry | Audio sample rate |
|---|---|---|---|---|---|
| Atari 2600 (NTSC) | 3.579545 MHz (TIA color clock) | 1.193182 MHz (master / 3) | 228 color clocks = 76 CPU cycles (`68` HBLANK + `160` visible) | ~262 scanlines; `160x220` capture starting line 32 post-`VSYNC` | ~31,399.5 Hz (`color_clock / 114`, 2 samples/line) |
| Atari 2600 (PAL) | 3.546894 MHz (TIA color clock) | 1.182298 MHz (master / 3) | 228 color clocks = 76 CPU cycles | ~312 scanlines; `160x256` capture starting line 42 post-`VSYNC` | ~31,113.1 Hz (`color_clock / 114`, 2 samples/line) |
| Atari 7800 (NTSC) | 7.15909 MHz (MARIA clock) | 1.78977 MHz fast (`4` MARIA clocks) / 1.19318 MHz slow (`6` MARIA clocks) | 456 MARIA clocks = 114 fast CPU cycles | 262 scanlines (`19` VBLANK + `243` active DLL lines -> `320x240`) | ~31,399.5 Hz (TIA `color_clock / 114` and POKEY `1.79 MHz / 57`, mixed 1:1) |
| Atari 7800 (PAL) | 7.09379 MHz (MARIA clock) | 1.77345 MHz fast / 1.18230 MHz slow | 456 MARIA clocks = 114 fast CPU cycles | 312 scanlines (`24` VBLANK + `288` active DLL lines -> `320x288`) | ~31,113.1 Hz (TIA + POKEY mixed 1:1) |
| Atari 5200 (NTSC) | 1.7897725 MHz (6502C / ANTIC / POKEY) | 1.7897725 MHz (1:1) | 114 CPU cycles | 262 scanlines (`8..248` active = `320x240`; VBI at line 248) | ~31,399.5 Hz (`1.79 MHz / 57`) |

## Subsystem interactions

| Pair | Console | Where they meet | Who can hold up whom |
|---|---|---|---|
| 6507 <-> TIA | 2600 | `$0000..$007F` (mirrored on 13-bit bus when `A12 = 0, A7 = 0`), plus `data_bus` floating bits 5..0 on reads | Writing `WSYNC` (`$02`) pulls 6507 `/RDY` low on the next **read** cycle, stalling the CPU until color clock `0` of the next scanline |
| 6507 <-> RIOT | 2600 | `$0080..$00FF` RAM (`A12 = 0, A7 = 1, A9 = 0`) and `$0280..$029F` I/O + timer (`A9 = 1`) | Neither stalls the other; 6507 has no `/IRQ` or `/NMI` pins so games poll `INTIM`/`INSTAT` |
| 6507 <-> Cartridge | 2600 | `$1000..$1FFF` (`A12 = 1`), plus low-bus snooping (`snoop_low`) for `FE` stack snoop, `3F`/`3E` zero-page writes, and `UA` (`$0220`/`$0240`) | No stall; DPC fetchers and audio tick in lockstep with CPU cycles |
| 6502C <-> MARIA | 7800 | `$0020..$003F` (mirrored in pages `0..3`), `WSYNC` (`$24`), `MSTAT` (`$28`), `/NMI` line | MARIA asserts `/HALT` during active scanline DMA (`0..=400` MARIA clocks stolen per line), stalls CPU on `WSYNC` until end of scanline, and asserts `/NMI` on DLI-marked DLL entries |
| 6502C <-> TIA / RIOT / POKEY | 7800 | TIA at `$0000..$001F` (6-clock slow access), RIOT at `$0280..$02FF` and `$0480..$04FF` (6-clock slow access), POKEY at `$4000..$400F` or `$0450..$045F` (4-clock fast access) | Slow-bus accesses stretch the CPU cycle from 4 to 6 MARIA clocks; cartridge/XM POKEY drives `/IRQ` |
| 6502C <-> ANTIC | 5200 | `$D400..$D7FF`, `WSYNC` (`$D40A`), `/NMI` line | ANTIC steals DMA cycles for DRAM refresh, Display List fetches, P/M DMA, and character/bitmap rows; `WSYNC` halts the CPU until cycle `104` (HBLANK); ANTIC asserts `/NMI` for DLIs and scanline-248 VBI |
| ANTIC <-> GTIA | 5200 | Per-scanline playfield pixel stream + P/M DMA transfers into `GRAFP0..3`/`GRAFM` | Synchronized once per scanline inside `Antic::step_scanline` |
| 6502C <-> GTIA / POKEY | 5200 | GTIA at `$C000..$CFFF`, POKEY at `$E800..$EFFF` | POKEY asserts `/IRQ` for timers (`AUDF1/2/4`) and keypad presses; writing GTIA `CONSOL` (`$C01F`) immediately flushes POKEY and gates analog pot power (`CONSOL.2`) |

## Memory maps

### Atari 2600 (13-bit bus, `address & $1FFF`)

| Address range | Target | Notes |
|---|---|---|
| `$0000..$007F` (and mirrors where `A12=0, A7=0`) | TIA registers | Write `$00..$2C`; read `$00..$0D` (bits 5..0 preserve last `data_bus`) |
| `$0080..$00FF`, `$0180..$01FF` (`A12=0, A7=1, A9=0`) | RIOT 128 B RAM | Zero page (`$80..$FF`) and stack (`$180..$1FF`) |
| `$0280..$029F` (and mirrors where `A12=0, A7=1, A9=1`) | RIOT I/O and timer | `SWCHA`, `SWACNT`, `SWCHB`, `SWBCNT`, `INTIM`, `INSTAT`, `TIM1T..T1024T` |
| `$1000..$1FFF` (`A12=1`) | Cartridge ROM / RAM / hotspots | Bank-switching hotspots and on-cartridge RAM depend on detected scheme ([hw/cartridges.md](hw/cartridges.md)) |

### Atari 7800 (16-bit bus)

| Address range | Target | Bus speed | Notes |
|---|---|---|---|
| `$0000..$001F` (mirrors `$0100`, `$0200`, `$0300`) | TIA (`INPTCTRL` while unlocked) | Slow (6 MARIA clocks at `$0000`/`$0100`) | Audio registers and ProLine 2-button / 1-button fire inputs |
| `$0020..$003F` (mirrors `$0120`, `$0220`, `$0320`) | MARIA registers | Fast (4 MARIA clocks) | `BACKGRND`, `WSYNC`, `MSTAT`, `DPPH/L`, `CHBASE`, `OFFSET`, `CTRL`, palettes |
| `$0040..$00FF`, `$0140..$01FF` | Main RAM zero-page / stack alias | Fast | Aliases `ram[$0840..$08FF]` and `ram[$0940..$09FF]` (`$2040..$21FF`) |
| `$0280..$02FF` (mirror `$0380..$03FF`) | RIOT I/O and timer | Slow (6 MARIA clocks at `$0280`) | Joystick directions, console switches, interval timer |
| `$0450..$045F` | Optional Expansion Module / cart POKEY | Fast | Active when `.a78` selects POKEY@0450 or `7800 Expansion Module = On` |
| `$0480..$04FF` (mirror `$0580..$05FF`) | RIOT 128 B RAM | Slow (6 MARIA clocks at `$0480`) | Separate from the 4 KB main SRAM |
| `$1800..$27FF` | 4 KB Main SRAM | Fast | Direct window into both 2 KB SRAM chips |
| `$2800..$3FFF` | Main SRAM mirror | Fast | Mirrors upper 2 KB (`ram[$0800..$0FFF]`, `$2000..$27FF`) |
| `$4000..$FFFF` | Cartridge ROM / RAM / POKEY@4000 | Fast | Developer-only BIOS overlays top of `$4000..$FFFF` while `INPTCTRL.2 == 0` |

### Atari 5200 (16-bit bus)

| Address range | Target | Notes |
|---|---|---|
| `$0000..$3FFF` | 16 KB Main DRAM | Zero page (`$00..$18` BIOS shadows), stack (`$0100..$01FF`), RAM vectors (`$0200..$021B`), default blank DL (`$2000`) |
| `$4000..$BFFF` | Cartridge window (32 KB) | `4K`, `8K`, `16K` 1-chip/2-chip, `32K`, or `40K-BBSB` |
| `$C000..$CFFF` | GTIA registers (`addr & $1F`) | Colors, P/M positions/graphics, `PRIOR`, collisions, triggers, `CONSOL` |
| `$D400..$D7FF` | ANTIC registers (`addr & $0F`) | `DMACTL`, `DLIST`, `HSCROL`/`VSCROL`, `PMBASE`, `CHBASE`, `WSYNC`, `VCOUNT`, `NMIEN`/`NMIST` |
| `$E800..$EFFF` | POKEY registers (`addr & $0F`) | Audio, timers, `RANDOM`, `POT0..7`, `KBCODE`, `IRQEN`/`IRQST`, `SKCTL`/`SKSTAT` |
| `$F800..$FFFF` | Built-in 2 KB BIOS ROM | Original 8x8 font (`$F800..$FBFF`), ABI routines (`$FC00..$FFFF`), vectors (`$FFFA..$FFFF`) |

## What runs late (lazy batching) and why nothing can see it

- **Atari 2600:** Every 6507 bus cycle increments `pending_tia += 3`, `pending_riot += 1`, and
  `pending_dpc += 1` without immediately stepping those chips. Because the 6507 has no `/IRQ` or
  `/NMI` pins, neither TIA, RIOT, nor DPC can affect the CPU except when the CPU reads/writes that
  chip's registers, hits `WSYNC`, or approaches the frame safety scanline cap. Flushing before every
  chip access, `WSYNC`, end-of-frame, and savestate keeps the bus 100% cycle-identical to stepping
  every cycle eagerly.
- **Atari 7800:** `pending_tia_clocks`, `pending_riot`, and `pending_pokey` accumulate per CPU
  cycle and flush before any register access to the corresponding chip, before scanline end, and
  before savestates.
- **Atari 5200:** `pending_pokey` accumulates per CPU and ANTIC DMA cycle and flushes before every
  POKEY register access, every `CpuBus::irq` poll, every `GTIA CONSOL` write (which gates pot
  power), end-of-frame, and savestate.

## Step-by-step walkthroughs

### 1. Atari 2600 `WSYNC` and asymmetric playfield scanline

1. The 6507 executes `STA WSYNC` (`$02`): on the write cycle, `tick_one_cycle()` adds 3 color
   clocks, `flush_tia()` catches TIA up, and `tia.write(0x02, val)` sets TIA's `wsync` latch.
2. On the next instruction's opcode **read** cycle, `service_wsync()` sees `tia.wsync() == true`,
   flushes TIA, and calls `tia.step_wsync()`, advancing TIA in one batch to color clock `0` of the
   next scanline and adding the exact elapsed CPU cycles to `pending_riot` and `pending_dpc`.
3. During HBLANK (`0..68`) and the visible region (`68..228`), the game writes `PF0`, `PF1`, and
   `PF2` for the left half, then writes them again near CPU cycle 48 for the right half. TIA
   applies its 2-color-clock propagation delay and latches on 4-clock boundaries so the right-half
   update takes effect cleanly at visible pixel `X = 80`.

### 2. Atari 7800 MARIA scanline DMA and DLI

1. At the start of each scanline in `Atari7800::run_frame`, `maria.render_scanline` walks the
   current Display List List (DLL) zone. If the zone's `offset` reaches `0` on the previous line,
   MARIA fetches the next 3-byte DLL entry; if bit 7 (`DLI`) is set, MARIA raises `nmi_pending`.
2. MARIA reads 4-byte and 5-byte Display List headers and sprite/character graphics via
   `dma_read_parts` (reading RAM, RIOT RAM, or cartridge ROM directly), rendering into the active
   scanline row and returning the total MARIA DMA clocks stolen (`0..=400`).
3. `bus.line_clocks` advances by the DMA cost and the 6502C executes for the remaining clocks of
   the 456-clock scanline (6 clocks per slow TIA/RIOT access, 4 clocks per fast RAM/MARIA/ROM
   access), servicing any pending DLI `/NMI` immediately and halting early if the CPU writes
   `WSYNC` (`$24`).

### 3. Atari 5200 ANTIC DLI and cycle-104 `WSYNC`

1. On a mode line whose Display List instruction has bit 7 set, ANTIC raises `nmi_pending` on the
   last scanline of that mode line and sets `NMIST` bit 7 (`$80`).
2. SALLY enters the hardware NMI vector (`$FFFA -> $FCA2` in `a5200/bios.rs`), which tests and
   clears `$D40F` (`NMIST`/`NMIRES`) and jumps through `VDSLST` (`$0206`) in 15 cycles without
   pushing registers.
3. The game's DLI saves registers, prepares a new color or `CHBASE`, and writes `STA WSYNC`
   (`$D40A`). `Atari5200::run_frame` advances `line_cycles` to cycle `104` (HBLANK of the current
   scanline) rather than `114`, so the DLI's immediately following color/`CHBASE` stores complete
   before ANTIC/GTIA render the next scanline.

## Savestates

Full section tables, file envelope format, and load/save guarantees are documented in
[Savestates](savestates.md).
