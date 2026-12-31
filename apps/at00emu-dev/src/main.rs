//! Developer runner for at00emu: implements forge's `tools/builds.py` commands (`verify`, `core`,
//! `reload`, `run`) as well as `shot`, `wav`, and `info`.
#![forbid(unsafe_code)]

use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

#[cfg(feature = "firmware")]
mod compare;

use at00emu_core::input::{stick, switch};
use at00emu_core::{Console, Input, Settings, System, Video};
use forge_app::files;

const EXTENSIONS: &[&str] = &["a26", "a52", "a78", "bin", "rom"];

const USAGE: &str = "\
usage: at00emu-dev COMMAND GAME [options]

  run      runs frames and prints JSON with us/frame and RAM hash (for forge tools/builds.py)
  verify   writes 32 bytes/frame (memory, picture, sound, state hashes) to --out FILE
  core     writes 8 bytes/frame (memory+sound hash, invariant under --headless) to --out FILE
  reload   verifies savestate roundtrip determinism midway through the run
  shot     writes PPM pictures at frames --at (comma-separated) to --out-N.ppm
  wav      writes mono 16-bit WAV audio to --out FILE
  info     prints detected system, mapper, video standard, and SHA-1 ID

  --frames N      number of frames (default 600)
  --out PATH      output file or prefix
  --at A,B,...    frames to capture for `shot`
  --hold F:NAMES  hold controls from frame F (or F-G): up,down,left,right,fire,reset,select
  --pal           force PAL video timing
  --ntsc          force NTSC video timing
  --system SYS    force console system (2600, 5200, or 7800)
  --headless      skip framebuffer writes (for `core` and timing checks)

Exits with status 3 when the core refuses the game.
";

struct Options {
    frames: usize,
    out: Option<String>,
    at: Vec<usize>,
    holds: Vec<(usize, usize, Input)>,
    video: Option<Video>,
    system: Option<System>,
    headless: bool,
    #[cfg(feature = "firmware")]
    firmware: Option<String>,
    #[cfg(feature = "firmware")]
    detail: usize,
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3)
    })
}

fn fnv1a_i16(samples: &[i16]) -> u64 {
    let mut h = 0xCBF2_9CE4_8422_2325u64;
    for &s in samples {
        for b in s.to_le_bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3);
        }
    }
    h
}

fn region_from_name(name: &str) -> Option<Video> {
    let mut saw_ntsc = false;
    let mut saw_pal = false;
    let mut rest = name;
    while let Some(open_at) = rest.find(['(', '[']) {
        let close = if rest.as_bytes()[open_at] == b'(' { ')' } else { ']' };
        let after = &rest[open_at + 1..];
        let Some(close_at) = after.find(close) else {
            break;
        };
        for raw in after[..close_at].split([',', ';', '+', '/']) {
            match raw.trim().to_ascii_lowercase().as_str() {
                "usa" | "us" | "u" | "ue" | "canada" | "ca" | "japan" | "jp" | "j" | "ntsc"
                | "world" | "w" => saw_ntsc = true,
                "europe" | "eur" | "eu" | "e" | "france" | "fr" | "germany" | "de" | "uk"
                | "australia" | "au" | "pal" => saw_pal = true,
                _ => {}
            }
        }
        rest = &after[close_at + 1..];
    }
    if saw_ntsc {
        Some(Video::Ntsc)
    } else if saw_pal {
        Some(Video::Pal)
    } else {
        None
    }
}

fn parse_holds(text: &str) -> Result<Vec<(usize, usize, Input)>, String> {
    let mut holds = Vec::new();
    for span in text.split(';').filter(|s| !s.is_empty()) {
        let (frames, names) = span.split_once(':').ok_or("--hold F:NAMES")?;
        let (from, to) = match frames.split_once('-') {
            Some((a, b)) => (a.parse().map_err(|_| "frame")?, b.parse().map_err(|_| "frame")?),
            None => (frames.parse().map_err(|_| "frame")?, usize::MAX),
        };
        let mut input = Input::default();
        for name in names.split(',') {
            match name.trim() {
                "up" => input.joysticks[0] |= stick::UP,
                "down" => input.joysticks[0] |= stick::DOWN,
                "left" => input.joysticks[0] |= stick::LEFT,
                "right" => input.joysticks[0] |= stick::RIGHT,
                "fire" => input.joysticks[0] |= stick::FIRE,
                "fire2" => input.joysticks[0] |= stick::FIRE2,
                "reset" => input.switches |= switch::RESET,
                "select" => input.switches |= switch::SELECT,
                other => return Err(format!("unknown control {other}")),
            }
        }
        holds.push((from, to, input));
    }
    Ok(holds)
}

fn held(options: &Options, frame: usize) -> Input {
    let mut input = Input::default();
    for &(from, to, i) in &options.holds {
        if (from..=to).contains(&frame) {
            input.joysticks[0] |= i.joysticks[0];
            input.joysticks[1] |= i.joysticks[1];
            input.switches |= i.switches;
        }
    }
    input
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        frames: 600,
        out: None,
        at: Vec::new(),
        holds: Vec::new(),
        video: None,
        system: None,
        headless: false,
        #[cfg(feature = "firmware")]
        firmware: None,
        #[cfg(feature = "firmware")]
        detail: 5,
    };
    let mut i = 0;
    while i < args.len() {
        let val = || args.get(i + 1).cloned().ok_or_else(|| format!("{} needs a value", args[i]));
        match args[i].as_str() {
            "--frames" => o.frames = val()?.parse().map_err(|_| "--frames N")?,
            "--out" => o.out = Some(val()?),
            "--at" => {
                o.at = val()?
                    .split(',')
                    .map(|s| s.parse().map_err(|_| "--at A,B"))
                    .collect::<Result<_, _>>()?
            }
            "--hold" => o.holds.extend(parse_holds(&val()?)?),
            "--pal" => {
                o.video = Some(Video::Pal);
                i -= 1;
            }
            "--ntsc" => {
                o.video = Some(Video::Ntsc);
                i -= 1;
            }
            "--system" => {
                o.system = Some(match val()?.as_str() {
                    "2600" => System::Atari2600,
                    "5200" => System::Atari5200,
                    "7800" => System::Atari7800,
                    other => return Err(format!("unknown system {other}")),
                });
            }
            "--headless" => {
                o.headless = true;
                i -= 1;
            }
            #[cfg(feature = "firmware")]
            "--firmware" => o.firmware = Some(val()?),
            #[cfg(feature = "firmware")]
            "--detail" => o.detail = val()?.parse().map_err(|_| "--detail N")?,
            other => return Err(format!("unknown option {other}")),
        }
        i += 2;
    }
    if let Some(&last) = o.at.iter().max() {
        o.frames = o.frames.max(last);
    }
    Ok(o)
}

fn write_ppm(console: &Console, path: &Path) -> Result<(), String> {
    let mut data = format!("P6\n{} {}\n255\n", console.width(), console.height()).into_bytes();
    data.extend(console.picture_rgb());
    std::fs::write(path, data).map_err(|e| format!("{}: {e}", path.display()))
}

fn write_wav(samples: &[i16], rate: u32, path: &Path) -> Result<(), String> {
    let mut data = Vec::with_capacity(44 + samples.len() * 2);
    let bytes = (samples.len() * 2) as u32;
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&(36 + bytes).to_le_bytes());
    data.extend_from_slice(b"WAVEfmt ");
    data.extend_from_slice(&16u32.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&rate.to_le_bytes());
    data.extend_from_slice(&(rate * 2).to_le_bytes());
    data.extend_from_slice(&2u16.to_le_bytes());
    data.extend_from_slice(&16u16.to_le_bytes());
    data.extend_from_slice(b"data");
    data.extend_from_slice(&bytes.to_le_bytes());
    for &s in samples {
        data.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(path, data).map_err(|e| format!("{}: {e}", path.display()))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(args.first().map(String::as_str), Some("-h" | "--help" | "help")) {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let (Some(command), Some(game)) = (args.first(), args.get(1)) else {
        eprint!("{USAGE}");
        return ExitCode::FAILURE;
    };
    let options = match parse(&args[2..]) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let path = Path::new(game);
    let rom = match files::read_game(path, EXTENSIONS) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{game}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let video = options
        .video
        .or_else(|| path.file_name().and_then(|n| n.to_str()).and_then(region_from_name))
        .unwrap_or(Video::Ntsc);
    let system = options.system.unwrap_or_else(|| Console::detect_system(&rom, Some(path)));

    #[cfg(feature = "firmware")]
    if let Some(fw_path) = options.firmware.as_deref() {
        if matches!(command.as_str(), "run" | "verify" | "core") {
            eprintln!("measured command `{command}` refuses --firmware (guides/firmware.md)");
            return ExitCode::FAILURE;
        }
        let fw = match std::fs::read(fw_path) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("{fw_path}: {e}");
                return ExitCode::FAILURE;
            }
        };
        if command == "compare" {
            let r = compare::run_compare_5200(&rom, &fw, options.frames, options.detail);
            return match r {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            };
        }
        if command == "handoff" {
            let r = compare::run_handoff_5200(&rom, &fw);
            return match r {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            };
        }
        if system == System::Atari5200 && fw.len() == 2048 {
            compare::check_known(&fw, compare::KNOWN_5200);
            let cart = match at00emu_core::a5200::cart::Cartridge::load(&rom) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("{game}: {e}");
                    return ExitCode::from(3);
                }
            };
            let bios_arr: [u8; 2048] = fw.try_into().unwrap();
            let mut console = Console::Atari5200(Box::new(
                at00emu_core::a5200::Atari5200::from_cartridge(cart, bios_arr),
            ));
            if command == "state" {
                for frame in 1..=options.frames {
                    console.run_frame(held(&options, frame));
                }
                if let Console::Atari5200(m) = &console {
                    println!(
                        "PC=${:04X} A={:02X} X={:02X} Y={:02X} S={:02X} P={:02X} jammed={} dmactl={:02X} dlist=${:04X} nmien={:02X} pic_nonzero={}",
                        m.cpu.pc,
                        m.cpu.a,
                        m.cpu.x,
                        m.cpu.y,
                        m.cpu.s,
                        m.cpu.p,
                        m.cpu.halted(),
                        m.bus.antic.dmactl,
                        m.bus.antic.dlist,
                        m.bus.antic.nmien,
                        m.picture().iter().filter(|&&b| b != 0).count(),
                    );
                }
                return ExitCode::SUCCESS;
            }
        }
    }

    let mut console = match Console::load(system, &rom, Settings { video }) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{game}: {e}");
            return ExitCode::from(3);
        }
    };
    console.set_headless(options.headless);

    let result: Result<(), String> = match command.as_str() {
        "info" => {
            println!(
                "system={} video={:?} mapper={} size={} sha1={}",
                console.system().name(),
                console.video(),
                console.mapper_name(),
                rom.len(),
                at00emu_core::lab::identify(&rom)
            );
            Ok(())
        }
        "state" => {
            for frame in 1..=options.frames {
                console.run_frame(held(&options, frame));
            }
            match &console {
                Console::Atari2600(m) => {
                    println!(
                        "PC=${:04X} A={:02X} X={:02X} Y={:02X} S={:02X} P={:02X} jammed={} clocks={} scanline={} hpos={} pic_nonzero={}",
                        m.cpu.pc,
                        m.cpu.a,
                        m.cpu.x,
                        m.cpu.y,
                        m.cpu.s,
                        m.cpu.p,
                        m.cpu.halted(),
                        m.bus.tia.clocks(),
                        m.bus.tia.scanline(),
                        m.bus.tia.hpos(),
                        m.picture().iter().filter(|&&b| b != 0).count(),
                    );
                }
                Console::Atari5200(m) => {
                    println!(
                        "PC=${:04X} A={:02X} X={:02X} Y={:02X} S={:02X} P={:02X} jammed={} dmactl={:02X} dlist=${:04X} nmien={:02X} pic_nonzero={}",
                        m.cpu.pc,
                        m.cpu.a,
                        m.cpu.x,
                        m.cpu.y,
                        m.cpu.s,
                        m.cpu.p,
                        m.cpu.halted(),
                        m.bus.antic.dmactl,
                        m.bus.antic.dlist,
                        m.bus.antic.nmien,
                        m.picture().iter().filter(|&&b| b != 0).count(),
                    );
                }
                Console::Atari7800(m) => {
                    let dpp = u16::from_be_bytes([m.bus.maria.dpph, m.bus.maria.dppl]);
                    println!(
                        "PC=${:04X} A={:02X} X={:02X} Y={:02X} S={:02X} P={:02X} jammed={} ctrl={:02X} dpp=${dpp:04X} pic_nonzero={}",
                        m.cpu.pc,
                        m.cpu.a,
                        m.cpu.x,
                        m.cpu.y,
                        m.cpu.s,
                        m.cpu.p,
                        m.cpu.halted(),
                        m.bus.maria.ctrl,
                        m.picture().iter().filter(|&&b| b != 0).count(),
                    );
                }
            }
            Ok(())
        }
        "run" => {
            let start = Instant::now();
            for frame in 1..=options.frames {
                console.run_frame(held(&options, frame));
            }
            let elapsed = start.elapsed();
            let us = elapsed.as_secs_f64() * 1e6 / options.frames.max(1) as f64;
            let ram = fnv1a(console.ram());
            let pic = fnv1a(console.picture());
            println!("{{\"us\":{us:.3},\"ram\":\"{ram:016x}\",\"picture\":\"{pic:016x}\"}}");
            Ok(())
        }
        "verify" => (|| {
            let out = options.out.as_deref().ok_or("verify needs --out FILE")?;
            let mut buf = Vec::with_capacity(options.frames * 32);
            for frame in 1..=options.frames {
                console.run_frame(held(&options, frame));
                let mem = fnv1a(console.ram());
                let pic = fnv1a(console.picture());
                let snd = fnv1a_i16(console.audio());
                let st = fnv1a(&console.save_state());
                buf.extend_from_slice(&mem.to_le_bytes());
                buf.extend_from_slice(&pic.to_le_bytes());
                buf.extend_from_slice(&snd.to_le_bytes());
                buf.extend_from_slice(&st.to_le_bytes());
            }
            std::fs::write(out, buf).map_err(|e| format!("{out}: {e}"))
        })(),
        "core" => (|| {
            let out = options.out.as_deref().ok_or("core needs --out FILE")?;
            let mut buf = Vec::with_capacity(options.frames * 8);
            for frame in 1..=options.frames {
                console.run_frame(held(&options, frame));
                let mem = fnv1a(console.ram());
                let snd = fnv1a_i16(console.audio());
                let combined = mem ^ snd.rotate_left(17);
                buf.extend_from_slice(&combined.to_le_bytes());
            }
            std::fs::write(out, buf).map_err(|e| format!("{out}: {e}"))
        })(),
        "reload" => (|| {
            let mid = (options.frames / 2).max(1);
            for frame in 1..=mid {
                console.run_frame(held(&options, frame));
            }
            let saved = console.save_state();
            let mut ref_console = console.clone();
            for frame in (mid + 1)..=options.frames {
                ref_console.run_frame(held(&options, frame));
            }
            let ref_pic = ref_console.picture().to_vec();
            let ref_snd = ref_console.audio().to_vec();
            let ref_ram = ref_console.ram().to_vec();

            console.load_state(&saved)?;
            for frame in (mid + 1)..=options.frames {
                console.run_frame(held(&options, frame));
            }
            if console.picture() != ref_pic.as_slice()
                || console.audio() != ref_snd.as_slice()
                || console.ram() != ref_ram.as_slice()
            {
                return Err("state reload diverged from continuous run".into());
            }
            Ok(())
        })(),
        "shot" => (|| {
            let prefix = options.out.as_deref().unwrap_or("shot");
            let at = if options.at.is_empty() { vec![options.frames] } else { options.at.clone() };
            for frame in 1..=options.frames {
                console.run_frame(held(&options, frame));
                if at.contains(&frame) {
                    write_ppm(&console, Path::new(&format!("{prefix}-{frame}.ppm")))?;
                }
            }
            Ok(())
        })(),
        "wav" => {
            let mut samples = Vec::new();
            for frame in 1..=options.frames {
                console.run_frame(held(&options, frame));
                samples.extend_from_slice(console.audio());
            }
            let rate = console.sound_rate().round() as u32;
            write_wav(&samples, rate, Path::new(options.out.as_deref().unwrap_or("sound.wav")))
        }
        other => Err(format!("unknown command {other}")),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
