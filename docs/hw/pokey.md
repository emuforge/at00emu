# POKEY (C012294)

Implemented as a shared crate in `forge` (`forge-pokey`, `#![forbid(unsafe_code)]`) from the
*Atari 400/800 Hardware Manual* (1982) and *Altirra Hardware Reference Manual* (POKEY chapter,
facts only). Used by both Atari 7800 cartridges (at `$4000..$400F` or `$0450..$045F`) and the
Atari 5200 (at `$E800..$E80F`).

## Audio and timers

- Four independent programmable divider channels (`AUDF1..4` / `AUDC1..4`), clocked from 64 kHz
  (÷28), 15 kHz (÷114), or 1.79 MHz (channels 1 & 3), with 16-bit channel joining (`1+2`, `3+4`),
  high-pass filtering (`1` clocked by `3`, `2` clocked by `4`), volume-only PCM mode, and
  4-bit/5-bit/9-bit/17-bit polynomial noise generators.
- Channels 1, 2, and 4 assert POKEY timer IRQs (`IRQST` bits 0, 1, 2) when enabled in `IRQEN`.
- Mono `i16` audio output is sampled every **57 CPU cycles** (114 TIA color clocks = ~31,399.5 Hz
  NTSC / ~31,113.1 Hz PAL), matching `forge-tia`'s exact sample rate for 1:1 mixing on the 7800
  without resampling.

## Random numbers, pots, and keypad

- **`RANDOM` (`$0A` read):** upper 8 bits of the 17-bit (or 9-bit when `AUDCTL.7 = 1`) LFSR;
  reads `$FF` when `SKCTL` bits 1..0 are zero.
- **Analog pots (`POT0..POT7`, `POTGO`, `ALLPOT`):** 8 counters incremented at the 15 kHz scan
  rate (or every CPU cycle in fast-pot mode `SKCTL.2 = 1`), latching target positions for Atari
  5200 analog sticks.
- **Keypad scanner (`KBCODE`, `SKSTAT`, `IRQST.6`, break `IRQST.7`):** edge-triggered keyboard
  IRQs and held-key status used by the Atari 5200 Start/Pause/Reset/keypad controller.
