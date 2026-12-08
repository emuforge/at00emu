# RIOT (MOS 6532)

Implemented in `forge-riot`, shared between the Atari 2600 and Atari 7800.

- **RAM:** 128 bytes of static RAM mapped at `$0080..$00FF` (mirrored at `$0180..$01FF` for the
  6507 stack).
- **Ports:** `SWCHA` (`PORTA`, active-low joystick directions for Players 0 and 1), `SWACNT`
  (`DDRA`), `SWCHB` (`PORTB`, Game Reset, Game Select, Color/B&W, Left/Right Difficulty switches),
  and `SWBCNT` (`DDRB`).
- **Interval timer:** Prescalers `1`, `8`, `64`, and `1024` (`TIM1T`, `TIM8T`, `TIM64T`, `T1024T`).
  Writing a timer starts the first decrement on the next CPU cycle; on `0 -> $FF` underflow, the
  timer interrupt flag sets and the counter switches to `/1` rate until reloaded. Reading `INTIM`
  clears the flag unless read on the exact underflow cycle. Multi-cycle advances during `WSYNC`
  stalls run in O(1) arithmetic, unit-tested against single-cycle stepping across all prescalers.
