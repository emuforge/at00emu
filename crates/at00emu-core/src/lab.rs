//! Title identification for the compatibility lab (`guides/spec.md`, "The lab").

/// Returns the lowercase SHA-1 hex digest of a cartridge's ROM payload.
///
/// Strips a 128-byte `.a78` header (magic `"ATARI7800"` at offset 1) if present so headered and
/// raw Atari 7800 dumps share the same title ID.
#[must_use]
pub fn identify(bytes: &[u8]) -> String {
    let payload =
        if bytes.len() > 128 && &bytes[1..10] == b"ATARI7800" { &bytes[128..] } else { bytes };
    let mut sha = sha1_smol::Sha1::new();
    sha.update(payload);
    sha.digest().to_string()
}
