# POKEY (C012294)

Implemented in `forge-pokey` (`#![forbid(unsafe_code)]`), shared between Atari 7800 cartridges and
Expansion Module (at `$4000..$400F` or `$0450..$045F`) and the Atari 5200 (at `$E800..$E80F`,
mirrored across `$E800..$EFFF`).

## Register map (`address & $0F`)

| Offset | Read | Write | Function |
|---|---|---|---|
| `$00` | `POT0` | `AUDF1` | Pot 0 counter / Channel 1 frequency divider |
| `$01` | `POT1` | `AUDC1` | Pot 1 counter / Channel 1 distortion (`7..5`), volume-only (`4`), volume (`3..0`) |
| `$02` | `POT2` | `AUDF2` | Pot 2 counter / Channel 2 frequency divider |
| `$03` | `POT3` | `AUDC2` | Pot 3 counter / Channel 2 control |
| `$04` | `POT4` | `AUDF3` | Pot 4 counter / Channel 3 frequency divider |
| `$05` | `POT5` | `AUDC3` | Pot 5 counter / Channel 3 control |
| `$06` | `POT6` | `AUDF4` | Pot 6 counter / Channel 4 frequency divider |
| `$07` | `POT7` | `AUDC4` | Pot 7 counter / Channel 4 control |
| `$08` | `ALLPOT` | `AUDCTL` | Active pot mask / Audio clock select (15/64 kHz, 1.79 MHz ch1/ch3, 16-bit join 1+2 / 3+4, high-pass, 9-bit poly) |
| `$09` | `KBCODE` | `STIMER` | Last pressed key code / Reset all 4 audio divider counters |
| `$0A` | `RANDOM` | `SKRES` | Upper 8 bits of 17-bit (or 9-bit) LFSR (`$FF` when `SKCTL[1:0] == 0`) / Reset `SKSTAT` latches |
| `$0B` | - | `POTGO` | Start analog pot scan sequence |
| `$0C` | - | - | Unused |
| `$0D` | `SERIN` | `SEROUT` | Serial port (stubbed) |
| `$0E` | `IRQST` | `IRQEN` | Active-low IRQ status / active-high IRQ enable (`0..2` timers 1/2/4, `6` key pressed, `7` break) |
| `$0F` | `SKSTAT` | `SKCTL` | Keyboard/serial status (`bit 2 = 0` while key held) / Control (`bits 1:0` poly/scan enable, `bit 2` fast pot scan) |

## Audio, timers, and mixing

- Four programmable divider channels clocked from 64 kHz (`/28`), 15 kHz (`/114`), or 1.79 MHz
  (channels 1 and 3), supporting 16-bit channel joining (`1+2`, `3+4`), high-pass filtering
  (channel 1 clocked by 3, channel 2 clocked by 4), volume-only DC PCM output, and 4/5/9/17-bit
  polynomial noise generators.
- Channels 1, 2, and 4 assert `/IRQ` (`IRQST` bits 0, 1, 2) when enabled in `IRQEN`.
- Mono `i16` output is sampled every **57 CPU cycles** (~31,399.5 Hz NTSC / ~31,113.1 Hz PAL),
  matching `forge-tia`'s exact `color_clock / 114` rate so Atari 7800 mixes TIA + POKEY 1:1 with
  zero resampling (and optionally pans TIA left / POKEY right when **Audio Output = Stereo**).

## Step-by-step walkthrough: Atari 5200 analog pot scan and keypad IRQ

1. During VBLANK, the 5200 BIOS `SYSVBV` copies `POT0..POT7` (`$E800..$E807`) into zero-page
   shadows `$11..$18` and strobes `POTGO` (`$E80B`), clearing `POT0..7` and setting `ALLPOT` bits.
2. Each scanline (15 kHz rate, or every CPU cycle in fast-pot mode `SKCTL.2 = 1`), POKEY increments
   every active pot counter until it reaches that channel's target value (`16..=212` when GTIA
   `CONSOL.2 = 1`, or `228` / `$E4` when `CONSOL.2 = 0` so cartridges can probe for a Trak-Ball vs
   standard analog stick), then clears that channel's bit in `ALLPOT`.
3. When a 5200 keypad button is pressed (Start `$18`, Pause `$10`, Reset `$08`, or a cell from the
   on-screen `L2` keypad overlay), `a5200/mod.rs` delivers the edge to `pokey.set_key`, latching
   `KBCODE`, clearing `SKSTAT.2`, and asserting `IRQST.6` if `IRQEN.6` is enabled. The CPU enters
   `$FC00` -> `VIMIRQ` -> `VKEYBD`, translates `(KBCODE >> 1) & $0F`, and calls `VKEYCNT` (`$020A`).

## Sources

- **Atari 400/800 Hardware Manual** (1982).
- **Avery Lee**, *Altirra Hardware Reference Manual* (POKEY chapter, hardware facts only).

## Known gaps and guesses

- POKEY serial I/O shifting (`SERIN`/`SEROUT` and serial IRQs) is not emulated because neither
  the Atari 5200 nor Atari 7800 cartridge POKEY boards use the Atari SIO bus.
- Exact 2-tone audio mode and subtle polynomial counter phase reset offsets on `STIMER` writes are
  approximated.
