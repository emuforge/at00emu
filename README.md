<p align="center">
  <img src="assets/logo/at00emu-text.svg" alt="at00emu" width="420">
</p>

An Atari 2600, 7800 and 5200 emulator core in Rust, part of [emuforge](https://emuforge.org),
written from scratch from public documentation, tests, and hardware behavior. **It needs no file
but the game:** at00emu includes its own 2 KB Atari 5200 BIOS replacement.

It is new: `docs/status.md` says what works, and `ROADMAP.md` what comes next.

- **Documentation:** <https://emuforge.org/emulators/at00emu/docs/>
- **What games do on it:** <https://emuforge.org/emulators/at00emu/compatibility/>
- **All-in-one app:** [emuforge](https://emuforge.org/frontend/) runs at00emu and every other emuforge core on Linux, macOS, Windows, Android, and iOS.
- **Self-hosted library:** [emuserver](https://emuforge.org/server/) serves your games in any browser, streams from your server, and syncs saves with the emuforge app.
- **In the browser:** [wasmemu](https://emuforge.org/web/) embeds the at00emu WebAssembly core on websites and web apps via hosted `stable` and `nightly` channels.
- **To help,** with an agent or without, start from the
  [harness](https://github.com/emuforge/harness).

at00emu builds on the work of others, which `ATTRIBUTION.md` credits. You need your
own games. None are here, and please do not ask for any.

MPL-2.0 (`COPYING`).
