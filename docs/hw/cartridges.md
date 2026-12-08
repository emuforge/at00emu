# Cartridges and mappers

Atari 2600 cartridges carry no header; `at00emu-core` detects the cartridge board hardware from the
ROM size and standard instruction signatures targeting bank-switching hotspots and SARA RAM windows
(never by game title).

## Supported Atari 2600 schemes

| Scheme | Size / RAM | Mechanism |
|---|---|---|
| `2K`, `4K` | 2 KB / 4 KB | Plain ROM |
| `CV` | 2 KB + 1 KB RAM | Commavid (`$1000..$13FF` read, `$1400..$17FF` write) |
| `F8`, `F8SC` | 8 KB (+128 B SARA) | Hotspots `$1FF8..$1FF9` |
| `F6`, `F6SC` | 16 KB (+128 B SARA) | Hotspots `$1FF6..$1FF9` |
| `F4`, `F4SC` | 32 KB (+128 B SARA) | Hotspots `$1FF4..$1FFB` |
| `FE` | 8 KB | Activision stack-bus bit 5 snoop on `$01FE` |
| `E0` | 8 KB | Parker Bros three 1 KB slots (`$1FE0..$1FF7`) + fixed bank 7 |
| `E7` | 16 KB + 2 KB RAM | M-Network (`$1FE0..$1FEB`) |
| `3F`, `3E` | 8–512 KB (+32 KB RAM for 3E) | Tigervision writes to `$00..$3F` / `$3E` |
| `FA` | 12 KB + 256 B RAM | CBS RAM Plus (`$1FF8..$1FFA`) |
| `F0` | 64 KB | Megaboy (`$1FF0` increments bank) |
| `UA` | 8 KB | UA Ltd bus snoop at `$0220` / `$0240` |
| `DPC` | 10 KB (8 KB + 2 KB display) | Activision *Pitfall II* fetchers, LFSR RNG, 3-voice music |
| `32in1` | 64 KB | Atari 32-in-1 (switches 2 KB game on reset) |
| `0840` | 8 KB | Econobanking (`$0800` / `$0840`) |

## Title identification

`at00emu-core::lab::identify` hashes the raw ROM payload with lowercase SHA-1 (stripping any
128-byte `ATARI7800` `.a78` header when present).
