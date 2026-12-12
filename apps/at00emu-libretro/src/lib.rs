//! at00emu as a dual-export core library: exports both emuforge's native zero-overhead C ABI
//! (`emuforge_*`) and the libretro ABI (`retro_*`) over `at00emu::CORE`.

fn identify(path: &std::path::Path) -> Result<forge_c::Identity, String> {
    let bytes = forge_c::forge_app::files::read_game(path, at00emu::CORE.emulator.files)?;
    let header_skip = if bytes.len() > 128 && &bytes[1..10] == b"ATARI7800" { 128 } else { 0 };
    let (label, region) = if header_skip == 128 {
        let raw = &bytes[17..49];
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        let text = std::str::from_utf8(&raw[..end]).ok().map(str::trim).unwrap_or("");
        let label = (!text.is_empty()).then(|| text.to_owned());
        let region = Some(if (bytes[57] & 0x01) != 0 { "PAL" } else { "NTSC" }.to_owned());
        (label, region)
    } else {
        (None, None)
    };
    Ok(forge_c::Identity {
        id: forge_c::forge_app::files::game_id(&bytes[header_skip..]),
        label,
        region,
        header_skip,
        ..forge_c::Identity::default()
    })
}

const ASSETS: forge_c::Assets = forge_c::Assets {
    system_id: "atari2600",
    system_name: "Atari 2600 / 5200 / 7800",
    controller_svg: Some(include_str!("../../../assets/controller/at00emu-controller.svg")),
    controller_layout: Some(include_str!("../../../assets/controller/at00emu-layout.toml")),
    icon_png: Some(include_bytes!("../../../packaging/linux/at00emu.png")),
    license: "MPL-2.0",
    repository: "emuforge/at00emu",
    identify: Some(identify),
};

forge_libretro::export!(at00emu::CORE);
forge_c::export!(at00emu::CORE, ASSETS);
