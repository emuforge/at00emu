# RIOT (MOS 6532)

Implemented in `forge-riot`, shared between the Atari 2600 and the Atari 7800.

## Memory and register map

| 2600 address | 7800 address | Name | Function |
|---|---|---|---|
| `$0080..$00FF` (mirror `$0180..$01FF`) | `$0480..$04FF` (mirror `$0580..$05FF`) | Static RAM | 128 bytes of zero-page / stack RAM (2600) or auxiliary RAM (7800) |
| `$0280` | `$0280` | `SWCHA` (`PORTA`) | Active-low joystick directions: bits 7..4 = P0 (`Right, Left, Down, Up`), bits 3..0 = P1 |
| `$0281` | `$0281` | `SWACNT` (`DDRA`) | Port A data direction register (`1` = output, `0` = input) |
| `$0282` | `$0282` | `SWCHB` (`PORTB`) | Console panel switches (see bit map below) |
| `$0283` | `$0283` | `SWBCNT` (`DDRB`) | Port B data direction register (`$14` on 7800 enables ProLine 2-button decoding) |
| `$0284` (read) | `$0284` (read) | `INTIM` | Current interval timer value; clears timer interrupt flag (unless read on exact underflow cycle) |
| `$0285` (read) | `$0285` (read) | `INSTAT` | Interrupt flags: bit 7 = timer underflow flag, bit 6 = PA7 edge-detect flag (clears PA7 flag on read) |
| `$0294` (write) | `$0294` (write) | `TIM1T` | Load timer with prescaler `/1` (1 CPU cycle per tick) |
| `$0295` (write) | `$0295` (write) | `TIM8T` | Load timer with prescaler `/8` |
| `$0296` (write) | `$0296` (write) | `TIM64T` | Load timer with prescaler `/64` |
| `$0297` (write) | `$0297` (write) | `T1024T` | Load timer with prescaler `/1024` |

### `SWCHB` switch bits

- **Atari 2600:** bit 0 = Game Reset (`0` = pressed), bit 1 = Game Select (`0` = pressed), bit 3 =
  TV Type (`0` = B&W, `1` = Color), bit 6 = Left Difficulty (`0` = B/Novice, `1` = A/Expert),
  bit 7 = Right Difficulty (`0` = B/Novice, `1` = A/Expert).
- **Atari 7800:** bit 0 = Reset (`0` = pressed), bit 1 = Select (`0` = pressed), bit 3 = Pause
  (`0` = pressed), bits 2 and 4 = P0/P1 ProLine two-button mode outputs when configured in
  `SWBCNT`, bits 6..7 = Left/Right Difficulty.

## Step-by-step walkthrough: O(1) interval timer underflow

1. A 2600 VBLANK loop writes `LDA #43; STA TIM64T` (`$0296`). RIOT loads `timer = 43`,
   `prescaler = 64`, clears the timer interrupt flag, and decrements `timer` by 1 on the very next
   CPU cycle (subsequent decrements occur every 64 cycles).
2. While the CPU runs game logic or stalls in `WSYNC`, the bus accumulates `pending_riot` CPU
   cycles. When the CPU reads `INTIM` (`$0284`) or `INSTAT` (`$0285`), the bus calls
   `riot.tick(pending_riot)` in O(1) integer arithmetic.
3. On the cycle `timer` decrements from `0` to `$FF`, RIOT sets the timer interrupt flag
   (`INSTAT.7 = 1`) and switches the counter to `/1` rate (decrementing every CPU cycle) until the
   next `TIM*T` write. Post-underflow wraps from `0` to `$FF` also re-assert `INSTAT.7`. Reading
   `INTIM` clears `INSTAT.7` unless the read lands on the exact underflow cycle.

## Sources

- **MOS Technology**, *MCS6532 RAM-I/O-Timer (RIOT)* data sheet (1976).
- **Steve Wright**, *Stella Programmer's Guide* (1979).

## Known gaps and guesses

- At power-on, `forge-riot` initializes the interval timer in `T1024T` mode with `timer = 10` (an
  approximation of undefined hardware power-on state chosen so cartridges that poll `INTIM == 0`
  on frame 0 before writing `TIM64T` exit their boot loop cleanly).
- On the Atari 7800, RIOT ticks at `maria_clocks / 6` (matching the 1.19 MHz slow clock).
