# Performance

How `at00emu-core` was profiled and optimized across Atari 2600, Atari 5200, and Atari 7800
without changing a single bit of emulated output.

## Methodology

Every optimization round follows the emuforge optimization loop:

1. Build the baseline `at00emu-dev` release binary (`1a5ba27`) and compare every frame of the
   candidate build against it with `forge/tools/builds.py compare --headless` (hashing RAM,
   palette framebuffer, mono audio, full savestate, and headless core state on every frame) plus
   `builds.py reload` (mid-run savestate reload determinism).
2. Time both builds on an idle pinned CPU (`AMD Ryzen 9 5950X`, `taskset -c 4`, 3 alternating
   rounds, `--quiet`, self-check noise floor `1.001x`) across 15 diverse titles (5 Atari 2600,
   5 Atari 5200, 5 Atari 7800; 3,600 frames per title), plus `perf stat -e instructions:u`.
3. When a profiling check flags any regression on a title, inspect with `perf record` /
   `perf stat`, fix the bottleneck, and re-verify bit-exactness and timing.

## What helped (all verified 100% bit-exact)

| Commit | Change | Why output cannot change |
|---|---|---|
| `239a1fa` | **Atari 2600 cached cartridge bank bases** (`crates/at00emu-core/src/a2600/cart.rs`): caches `bank_base`, `slot_bases`, and `fixed_base` on bank switch, reset, and savestate load (`C260` v1 wire format unchanged), masks 3E RAM with `& 0x7FFF`, and eliminates runtime `% self.rom.len()` on aligned ROMs (with a cold fallback for unaligned sizes). | Every bank index maps to the same ROM/RAM byte as `(bank * bank_size + off) % rom_len`, resynced on every switch, reset, and load. |
| `f3ded35` | **Atari 5200 POKEY `Bus::irq()` batching and `Bus::program`/`read_known`** (`crates/at00emu-core/src/a5200/{mod.rs,cart.rs}`): stops flushing POKEY on every 6502 instruction when no POKEY timer IRQ is enabled and no silent pot scan can finish, chunking `> 256`-cycle flushes to preserve `forge-pokey`'s silent-path `poly17` advance, and implements `forge_6502::Bus::program`/`read_known` for safe ROM, BIOS, and non-stack RAM ranges. | POKEY `IRQST` can only assert inside `tick()` when `IRQEN & 0x07 != 0`, and silent `POTGO` completion is flushed per instruction; `program` excludes stack `$0100..=$01FF` and Bounty Bob hotspots; savestate `AT52` v1 conservatively re-enables flushing until the next `IRQEN`/`AUDC` write. |
| `2137b76` | **Atari 5200 ANTIC/GTIA direct-row compositing and P/M fast paths** (`crates/at00emu-core/src/a5200/{antic.rs,gtia.rs}`): composites GTIA directly into `frame_buf[y * WIDTH..]` (eliminating per-line 320-byte stack buffer and copy), skips `p_bits`/`m_bits` zeroing when no Player/Missile is active, adds an inline `(pb | mb) == 0` fast path inside P/M scanlines, and adds a headless collision-only pass. | Identical playfield tags, P/M priority, special HiRes modes, and collision latches on every pixel. |
| `57ad7a9` | **Atari 7800 cached cartridge bank bases and `Bus::program`/`read_known`** (`crates/at00emu-core/src/a7800/{cart.rs,mod.rs}`): caches `bank_base`, `flat_base`, `last_bank_base`, `low_bank_base`, and Activision fixed offsets across all 6 boards (updated on write, reset, and `C780` v1 load), and implements `forge_6502::Bus::program`/`read_known` for safe ROM and non-stack-aliased RAM. | Every ROM read resolves to the exact same byte without runtime division/modulo; `program` excludes POKEY@4000 (`$4000..$7FFF`), active developer BIOS, and stack-aliased `$2100..=$21FF`. |
| `8404592` | **Atari 7800 MARIA direct scanlines, overscan skip, and hoisted `(rm, wm)` dispatch** (`crates/at00emu-core/src/a7800/maria.rs`): skips pixel rasterization on non-visible overscan lines while charging identical `dma_clocks`, pre-fills the visible `frame_buf` row with background and draws directly in place (removing `line_buf`, `written`, and the 320-pixel merge loop), hoists `(rm, wm)` dispatch and palette shifts out of the inner byte loops, and skips `data == 0 && !kangaroo` (guarded by `(pal & 3) == 0` in 320D). | Overscan pixels are outside the framebuffer and DMA reads are side-effect free; direct writes preserve exact transparency and kangaroo overwrite rules; 320D retains non-zero palette-bit pixels on zero bytes. |
| `80dacba` | **Atari 5200 flat 32 KB pre-mirrored cartridge ROM and outlined `> 256` POKEY chunking** (`crates/at00emu-core/src/a5200/{cart.rs,mod.rs}`): pre-mirrors 4K/8K/16K/32K 5200 ROMs into a flat `Box<[u8; 32768]>` so `read`/`dma_read`/`peek_program` inline to direct loads without out-of-line `dma_read` calls, outlines the rare `> 256`-cycle POKEY loop into a cold helper, and marks `Bus::irq` `#[inline(always)]`. | Fixed an initial -6.47% regression on 5200 *Missile Command* (caused by 3x out-of-line `dma_read` calls per instruction in `peek_program` plus an inlined `while rem > 256` loop in `Bus::irq`), flipping it to +9.10% faster (`1.100x`). |

## Measured results

Measured on Linux x86-64 (`AMD Ryzen 9 5950X`, `taskset -c 4`, release build, `--quiet`, 3
alternating rounds, 3,600 frames per title; bit-exact `compare --headless` and `reload` verified
over 2,400 frames per title with 0 diffs across all 15 titles):

| System | Game | Baseline (`1a5ba27`) | Optimized (`80dacba`) | Speedup | Ratio | Insn delta |
|---|---|---:|---:|---:|---:|---:|
| Atari 7800 | Ms. Pac-Man | 223.3 us/f | 171.0 us/f | 1.306x | 0.766x | -25.0% |
| Atari 7800 | Galaga | 291.1 us/f | 201.3 us/f | 1.446x | 0.692x | -31.1% |
| Atari 7800 | Ballblazer | 391.8 us/f | 302.4 us/f | 1.296x | 0.772x | -20.1% |
| Atari 7800 | Commando | 467.9 us/f | 374.2 us/f | 1.250x | 0.800x | -16.7% |
| Atari 7800 | Ninja Golf | 280.8 us/f | 197.3 us/f | 1.423x | 0.703x | -31.9% |
| **Atari 7800 geomean** | **5 titles** | - | - | **1.342x** | **0.745x** | - |
| Atari 5200 | Missile Command | 362.3 us/f | 329.4 us/f | 1.100x | 0.909x | -12.8% |
| Atari 5200 | Pole Position | 376.0 us/f | 331.1 us/f | 1.136x | 0.881x | -15.6% |
| Atari 5200 | Ballblazer | 478.2 us/f | 412.8 us/f | 1.158x | 0.863x | -15.6% |
| Atari 5200 | Rescue on Fractalus! | 546.1 us/f | 499.0 us/f | 1.094x | 0.914x | -8.6% |
| Atari 5200 | Bounty Bob Strikes Back! (40K) | 597.4 us/f | 438.0 us/f | 1.364x | 0.733x | -24.0% |
| **Atari 5200 geomean** | **5 titles** | - | - | **1.167x** | **0.857x** | - |
| Atari 2600 | Combat (2K) | 169.7 us/f | 169.2 us/f | 1.003x | 0.997x | - |
| Atari 2600 | Pitfall! (4K) | 215.8 us/f | 208.9 us/f | 1.033x | 0.968x | - |
| Atari 2600 | Ms. Pac-Man (F8) | 171.6 us/f | 166.8 us/f | 1.029x | 0.972x | - |
| Atari 2600 | Solaris (F6) | 239.7 us/f | 230.4 us/f | 1.040x | 0.961x | - |
| Atari 2600 | Pitfall II (DPC) | 274.6 us/f | 270.5 us/f | 1.015x | 0.985x | - |
| **Atari 2600 geomean** | **5 titles** | - | - | **1.024x** | **0.977x** | - |
| **Overall (15 titles)** | **min 1.003x / median 1.136x / max 1.446x** | - | - | **1.170x** | **0.8544x (-14.56%)** | **-14.23%** |

Every measured title across all three Atari consoles improved (15/15 positive, zero regressions),
with the largest gains on Atari 7800 (1.342x geomean from MARIA direct scanlines, overscan skip,
and division-free cartridge reads) and Atari 5200 (1.167x geomean from POKEY `Bus::irq()`
batching, flat 32 KB ROMs, `program`/`read_known`, and direct-row GTIA compositing).
