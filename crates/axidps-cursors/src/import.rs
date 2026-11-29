//! Importing a Custom Cursors setup: which file each game cursor uses, matched by the game
//! cursor's own pixels (which Custom Cursors keeps in `appcache/previews.json`), so our ids come
//! from `cursor_id` and never from Custom Cursors' own numbering. The files are copied into the
//! player's cursors folder.

use std::path::Path;

use serde_json::Value;

/// What an import did: the choices (in `choice::parse` form), the files copied, and what was
/// skipped and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub choices: Value,
    pub copied: Vec<String>,
    pub skipped: Vec<String>,
}

fn cc_dir(game_dir: &Path) -> std::path::PathBuf {
    game_dir.join("addons").join("CustomCursors")
}

fn read_json(p: &Path) -> Result<Value, String> {
    let b = std::fs::read(p).map_err(|e| format!("can't read {}: {e}", p.display()))?;
    serde_json::from_slice(&b).map_err(|e| format!("can't read {}: {e}", p.display()))
}

/// The nearest size a player can pick.
fn snap(size: u64) -> u32 {
    *crate::SIZES.iter().min_by_key(|&&s| (s as i64 - size as i64).abs()).unwrap()
}

/// `name` copied into `into` (keeping an identical file already there, never replacing a
/// different one: `Name (2).cur` and so on), returning the name it has there.
fn copy_in(src: &Path, name: &str, into: &Path) -> Result<String, String> {
    let bytes = std::fs::read(src).map_err(|e| format!("{name}: {e}"))?;
    std::fs::create_dir_all(into).map_err(|e| format!("can't make {}: {e}", into.display()))?;
    let (stem, ext) = name.rsplit_once('.').map_or((name, ""), |(s, e)| (s, e));
    for n in 1..1000 {
        let candidate = if n == 1 { name.to_string() } else { format!("{stem} ({n}).{ext}") };
        let dest = into.join(&candidate);
        match std::fs::read(&dest) {
            Ok(have) if have == bytes => return Ok(candidate),
            Ok(_) => continue,
            Err(_) => {
                std::fs::write(&dest, &bytes).map_err(|e| format!("{candidate}: {e}"))?;
                return Ok(candidate);
            }
        }
    }
    Err(format!("{name}: too many files with that name"))
}

/// Imports `<game_dir>/addons/CustomCursors` into the cursors folder `into`.
pub fn import(game_dir: &Path, into: &Path) -> Result<Report, String> {
    use axidps_overlay_shm::cursors::{cc_pixels, cursor_id};
    let cc = cc_dir(game_dir);
    let settings = read_json(&cc.join("settings.json"))?;
    let previews = read_json(&cc.join("appcache").join("previews.json"))?;
    let empty = Vec::new();
    let list = |v: &Value| v.get("cursors").and_then(Value::as_array).cloned().unwrap_or_default();
    let previews = list(&previews);
    let mut choices = serde_json::Map::new();
    let mut copied: Vec<String> = Vec::new();
    let mut skipped = Vec::new();
    for s in list(&settings) {
        let path = s.get("file_path").and_then(Value::as_str).unwrap_or("");
        if path.is_empty() {
            continue;
        }
        let name = path.rsplit(['\\', '/']).next().unwrap_or("").to_string();
        let cc_id = s.get("cursor_id").and_then(Value::as_u64);
        let preview = previews.iter().find(|p| cc_id.is_some() && p.get("cursor_id").and_then(Value::as_u64) == cc_id);
        let Some(p) = preview else {
            skipped.push(format!("{name}: no saved picture of the game cursor it replaces"));
            continue;
        };
        let bits: Vec<u32> = p.get("default_bits").and_then(Value::as_array).unwrap_or(&empty)
            .iter().filter_map(|v| v.as_u64().map(|x| x as u32)).collect();
        let w = p.get("default_width").and_then(Value::as_u64).unwrap_or(0) as u32;
        let h = p.get("default_height").and_then(Value::as_u64).unwrap_or(0) as u32;
        if w == 0 || h == 0 || bits.len() != (w * h) as usize {
            skipped.push(format!("{name}: the saved picture of the game cursor is damaged"));
            continue;
        }
        if !crate::choice::bare_name(&name) || crate::cursor_ext(&name).is_none() {
            skipped.push(format!("{name}: not a .cur or .png file"));
            continue;
        }
        let src = cc.join("cursors").join(&name);
        if !src.is_file() {
            skipped.push(format!("{name}: file missing"));
            continue;
        }
        let file = match copy_in(&src, &name, into) {
            Ok(f) => f,
            Err(e) => {
                skipped.push(e);
                continue;
            }
        };
        if !copied.contains(&file) {
            copied.push(file.clone());
        }
        let size = snap(s.get("width").and_then(Value::as_u64).unwrap_or(crate::DEFAULT_SIZE as u64));
        let hx = s.get("hotspot_x").and_then(Value::as_u64).unwrap_or(0);
        let hy = s.get("hotspot_y").and_then(Value::as_u64).unwrap_or(0);
        // Custom Cursors writes 0,0 when the file's own hotspot is used.
        let hotspot = if hx == 0 && hy == 0 { Value::Null } else { serde_json::json!([hx, hy]) };
        let id = crate::id_hex(cursor_id(w, h, &cc_pixels(&bits)));
        choices.insert(id, serde_json::json!({"file": file, "size": size, "hotspot": hotspot}));
    }
    Ok(Report { choices: Value::Object(choices), copied, skipped })
}

/// Custom Cursors is loaded: its DLL is in `addons/` under its own name (not renamed to disable it).
pub fn cc_enabled(game_dir: &Path) -> bool {
    std::fs::read_dir(game_dir.join("addons")).is_ok_and(|rd| {
        rd.flatten().any(|e| e.file_name().to_str().is_some_and(|n| n.eq_ignore_ascii_case("Custom_Cursors.dll")))
    })
}

/// A Custom Cursors setup exists to import.
pub fn cc_found(game_dir: &Path) -> bool {
    cc_dir(game_dir).join("settings.json").is_file()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::tests::{cur, dib32};
    use axidps_overlay_shm::cursors::{cc_pixels, cursor_id};
    use serde_json::json;

    fn game() -> tempfile::TempDir {
        let g = tempfile::tempdir().unwrap();
        let cc = g.path().join("addons/CustomCursors");
        std::fs::create_dir_all(cc.join("cursors")).unwrap();
        std::fs::create_dir_all(cc.join("appcache")).unwrap();
        for name in ["One.cur", "Two.cur"] {
            std::fs::write(cc.join("cursors").join(name), cur(&[(4, 4, 1, 1, dib32(4, 4, &[255; 64]))])).unwrap();
        }
        let settings = json!({"general": {}, "cursors": [
            {"cursor_id": 11, "file_format": 2, "file_path": "addons\\CustomCursors\\cursors\\One.cur", "width": 48, "height": 48, "hotspot_x": 0, "hotspot_y": 0},
            {"cursor_id": 22, "file_format": 2, "file_path": "addons\\CustomCursors\\cursors\\Two.cur", "width": 50, "height": 50, "hotspot_x": 5, "hotspot_y": 6},
            {"cursor_id": 33, "file_format": 0, "file_path": "", "width": 0, "height": 0, "hotspot_x": 0, "hotspot_y": 0},
            {"cursor_id": 44, "file_format": 2, "file_path": "addons\\CustomCursors\\cursors\\Gone.cur", "width": 48, "height": 48, "hotspot_x": 0, "hotspot_y": 0},
        ]});
        let previews = json!({"cursors": [
            {"cursor_id": 11, "default_bits": BITS_A, "default_width": 2, "default_height": 2},
            {"cursor_id": 22, "default_bits": BITS_B, "default_width": 2, "default_height": 2},
            {"cursor_id": 33, "default_bits": BITS_A, "default_width": 2, "default_height": 2},
            {"cursor_id": 44, "default_bits": BITS_B, "default_width": 2, "default_height": 2},
        ]});
        std::fs::write(cc.join("settings.json"), settings.to_string()).unwrap();
        std::fs::write(cc.join("appcache/previews.json"), previews.to_string()).unwrap();
        g
    }
    const BITS_A: [u32; 4] = [0xFF00_0000, 0xFFFF_FFFF, 0, 0x8011_2233]; // public-check:ok
    const BITS_B: [u32; 4] = [0xFFFF_0000, 0, 0, 0xFF00_00FF]; // public-check:ok
    fn id(bits: &[u32]) -> String {
        crate::id_hex(cursor_id(2, 2, &cc_pixels(bits)))
    }

    #[test]
    fn import_maps_by_pixels() {
        let g = game();
        let into = tempfile::tempdir().unwrap();
        let r = import(g.path(), into.path()).unwrap();
        assert_eq!(r.choices[id(&BITS_A)], json!({"file": "One.cur", "size": 48, "hotspot": null}));
        assert_eq!(r.choices[id(&BITS_B)], json!({"file": "Two.cur", "size": 48, "hotspot": [5, 6]}));
        assert_eq!(r.choices.as_object().unwrap().len(), 2);
        assert_eq!(r.copied, ["One.cur", "Two.cur"]);
        assert_eq!(r.skipped.len(), 1, "{:?}", r.skipped);
        assert!(r.skipped[0].contains("Gone.cur"));
        assert!(into.path().join("One.cur").is_file());
        // The choices it makes are ones the choices module reads back whole.
        assert_eq!(crate::choice::parse(&r.choices).len(), 2);
    }

    #[test]
    fn import_does_not_overwrite_other_file() {
        let g = game();
        let into = tempfile::tempdir().unwrap();
        std::fs::write(into.path().join("One.cur"), b"mine").unwrap();
        let r = import(g.path(), into.path()).unwrap();
        assert_eq!(std::fs::read(into.path().join("One.cur")).unwrap(), b"mine");
        assert_eq!(r.choices[id(&BITS_A)]["file"], "One (2).cur");
        assert!(into.path().join("One (2).cur").is_file());
        // Importing again reuses the identical copy instead of making another.
        let r2 = import(g.path(), into.path()).unwrap();
        assert_eq!(r2.choices[id(&BITS_A)]["file"], "One (2).cur");
        assert!(!into.path().join("One (3).cur").exists());
    }

    #[test]
    fn import_without_setup_is_error() {
        let g = tempfile::tempdir().unwrap();
        assert!(import(g.path(), g.path()).is_err());
    }

    #[test]
    fn cc_enabled_and_found() {
        let g = game();
        assert!(cc_found(g.path()));
        assert!(!cc_enabled(g.path()));
        std::fs::write(g.path().join("addons/Custom_Cursors.dll.disabled"), b"").unwrap();
        assert!(!cc_enabled(g.path()));
        std::fs::write(g.path().join("addons/custom_cursors.DLL"), b"").unwrap();
        assert!(cc_enabled(g.path()));
        assert!(!cc_found(&g.path().join("nope")));
    }
}
