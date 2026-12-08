//! Player cursor images for the built-in Cursors plugin: decoding `.cur` and `.png` files,
//! listing the cursors folder, turning saved choices into replacement pixels for the DLL
//! (`axidps_overlay_shm::cursors`), and importing a Custom Cursors setup. No Servo, no game.

pub mod image;
pub mod choice;
pub mod folder;
pub mod import;
pub mod pack;
pub mod names;
pub mod sets;
pub mod migrate;

/// The sizes a player can pick, in pixels.
pub const SIZES: [u32; 5] = [32, 48, 64, 96, 128];
/// The size when none (or a bad one) is saved.
pub const DEFAULT_SIZE: u32 = 48;

/// The extension of a cursor file name (`cur` or `png`, lowercased), or None for other files.
pub fn cursor_ext(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".cur") {
        Some("cur")
    } else if lower.ends_with(".png") {
        Some("png")
    } else {
        None
    }
}

/// An id as the page and saved settings write it: 16 lowercase hex digits.
pub fn id_hex(id: u64) -> String {
    format!("{id:016x}")
}
pub mod host;
