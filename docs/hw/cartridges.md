# Cartridges and mappers

at00emu detects cartridge hardware across all three consoles from headers (when present), ROM
size, and hardware access signatures - never by game title lookup.

## Atari 2600 schemes (`a2600/cart.rs`, `a2600/dpc.rs`)

Atari 2600 ROMs carry no header; `Cartridge::load` classifies the board from file size and
instruction signatures targeting bank-switching hotspots and SARA RAM windows:

| Scheme | Size / RAM | Mechanism |
|---|---|---|
| `2K`, `4K` | 2 KB / 4 KB | Plain ROM (`2K` mirrored across `$1000..$1FFF`) |
| `CV` | 2 KB + 1 KB RAM | Commavid (`$1000..$13FF` read, `$1400..$17FF` write) |
| `F8`, `F8SC` | 8 KB (+128 B SARA) | Hotspots `$1FF8..$1FF9`; SARA write `$1000..$107F`, read `$1080..$10FF` |
| `F6`, `F6SC` | 16 KB (+128 B SARA) | Hotspots `$1FF6..$1FF9` |
| `F4`, `F4SC` | 32 KB (+128 B SARA) | Hotspots `$1FF4..$1FFB` |
| `FE` | 8 KB | Activision stack-bus bit 5 snoop on `$01FE` (bypasses `Bus::program` fast fetch) |
| `E0` | 8 KB | Parker Bros three 1 KB switchable slots (`$1FE0..$1FF7`) + fixed bank 7 |
| `E7` | 16 KB + 2 KB RAM | M-Network (`$1FE0..$1FEB`) |
| `3F`, `3E` | 8 to 512 KB (+32 KB RAM for `3E`) | Tigervision low-bus writes to `$003F` (`3F`/`3E`) and `$003E` (`3E` RAM bank) |
| `FA` | 12 KB + 256 B RAM | CBS RAM Plus (`$1FF8..$1FFA`) |
| `F0` | 64 KB | Megaboy (`$1FF0` increments 4 KB bank) |
| `UA` | 8 KB | UA Ltd low-bus snoop at `$0220` / `$0240` |
| `DPC` | 10 KB (8 KB + 2 KB display) | Activision *Pitfall II* 8 data fetchers (`$1000..$107F`), LFSR RNG, 3-voice music synthesizer |
| `32in1` | 64 KB | Atari 32-in-1 (advances 2 KB game slot on console reset) |
| `0840` | 8 KB | Econobanking (`$0800` / `$0840`) |

## Atari 7800 boards (`a7800/cart.rs`)

Supports both 128-byte `ATARI7800` `.a78` headers (parsing board flags, POKEY@4000 / POKEY@0450,
and NTSC/PAL flag) and headerless `.bin` files (detected via the hardware MARIA footer at
`$FFF8/$FFF9` and ROM signatures):

| Board | Size / RAM | Mapping |
|---|---|---|
| `Flat` | 16 KB / 32 KB / 48 KB | Flat ROM at `$C000`, `$8000`, or `$4000` |
| `SuperGame` | 64 KB / 128 KB | Switchable 16 KB bank at `$8000..$BFFF` (write to `$8000..$BFFF`), fixed last bank at `$C000..$FFFF` |
| `SuperGame+RAM` | 64 KB / 128 KB + 16 KB RAM | SuperGame with 16 KB RAM at `$4000..$7FFF` |
| `SuperGame+ROM4000` | 144 KB | Bank 0 fixed at `$4000..$7FFF`, switchable banks 1..8 at `$8000..$BFFF`, bank 8 fixed at `$C000..$FFFF` |
| `Absolute` | 64 KB | `$4000..$7FFF` switches between banks 0 and 1 on writes to `$8000`; `$8000..$FFFF` fixed banks 2 and 3 |
| `Activision` | 128 KB | 8x16 KB banks switched via `A0..A2` on writes to `$FF80..$FF87` into `$A000..$DFFF` (swapped fixed 8 KB halves) |

Optional POKEY chips can reside at `$4000..$400F` (`PokeySlot::At4000`) or `$0450..$045F`
(`PokeySlot::At0450`, including via the `7800 Expansion Module` setting).

## Atari 5200 mappings (`a5200/cart.rs`)

| Mapping | Size | Layout across `$4000..$BFFF` |
|---|---|---|
| `4K` | 4 KB | Mirrored 8x across `$4000..$BFFF` |
| `8K` | 8 KB | Mirrored 4x across `$4000..$BFFF` |
| `16K-1chip` | 16 KB | `$4000..$7FFF` mirrored to `$8000..$BFFF` |
| `16K-2chip` | 16 KB | First 8 KB mirrored at `$4000..$7FFF`; second 8 KB mirrored at `$8000..$BFFF` |
| `32K` | 32 KB | Flat across `$4000..$BFFF` |
| `40K-BBSB` | 40 KB | Switchable 4 KB banks at `$4000` (`$4FF6..$4FF9`) and `$5000` (`$5FF6..$5FF9`), fixed 8 KB mirrored across `$8000..$BFFF` |

For 16 KB Atari 5200 ROMs, `detect_16k_mapping` scores `JSR`/`JMP` targets across the four 8 KB
quadrants (`$4000`, `$6000`, `$8000`, `$A000`) with `2x` weight for self-quadrant calls and `1x`
for cross-half calls to distinguish 1-chip and 2-chip wiring automatically.

## Title identification

`at00emu-core::lab::identify` and `apps/at00emu-libretro`'s `identify` hook compute lowercase
SHA-1 over the raw ROM payload after stripping any 128-byte `ATARI7800` `.a78` header.

## Sources

- **Kevin Horton**, *Atari 2600 Cartridge Information*.
- **David Crane**, US Patent 4,644,495 (Activision DPC).
- **Atari 7800 Software Guide** and the **A78 header specification (v3/v4)**.

## Known gaps and guesses

- 2600 Starpath Supercharger, Kid Vid audio tapes, and ARM7TDMI homebrew mappers (`DPC+`, `CDF`,
  `CDFJ`) are not implemented.
- 7800 `.a78` v4 exotic flags (bankset ROMs, YM2151, High Score Cart, SaveKey) are not yet
  emulated beyond POKEY@0450 and standard boards.
