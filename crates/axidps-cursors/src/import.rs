//! Importing a Custom Cursors setup: which file each game cursor uses, matched by the game
//! cursor's own pixels (which Custom Cursors keeps in `appcache/previews.json`), so our ids come
//! from `cursor_id` and never from Custom Cursors' own numbering. The files become a set, the
//! folder `Custom Cursors` in the player's cursors folder, one file per cursor name.

use std::path::Path;

use serde_json::Value;

/// What an import did: the set it made, its size, the files written, and what was skipped and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub set: String,
    pub size: u32,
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

/// Imports `<game_dir>/addons/CustomCursors` as the set `cursors_dir/Custom Cursors/`, replacing
/// the `.cur` and `.png` files an earlier import left there. When no cursor can be copied it's an
/// error, and the earlier files stay.
pub fn import(game_dir: &Path, cursors_dir: &Path) -> Result<Report, String> {
    use axidps_overlay_shm::cursors::{cc_pixels, cursor_id};
    const SET: &str = "Custom Cursors";
    let cc = cc_dir(game_dir);
    let settings = read_json(&cc.join("settings.json"))?;
    let previews = read_json(&cc.join("appcache").join("previews.json"))?;
    let empty = Vec::new();
    let list = |v: &Value| v.get("cursors").and_then(Value::as_array).cloned().unwrap_or_default();
    let previews = list(&previews);
    let dir = cursors_dir.join(SET);
    // Everything to write is made first; the earlier set is only cleared once there is some.
    let mut ready: Vec<(String, Vec<u8>, u32)> = Vec::new();
    let mut skipped = Vec::new();
    let mut seen: Vec<&'static str> = Vec::new();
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
        let ext = match crate::cursor_ext(&name) {
            Some(e) if crate::choice::bare_name(&name) => e,
            _ => {
                skipped.push(format!("{name}: not a .cur or .png file"));
                continue;
            }
        };
        let src = cc.join("cursors").join(&name);
        if !src.is_file() {
            skipped.push(format!("{name}: file missing"));
            continue;
        }
        let Some(cname) = crate::names::name_of(cursor_id(w, h, &cc_pixels(&bits))) else {
            skipped.push(format!("{name}: a cursor AxiDPS doesn't know yet"));
            continue;
        };
        if seen.contains(&cname) {
            continue;
        }
        let cc_width = s.get("width").and_then(Value::as_u64).unwrap_or(crate::DEFAULT_SIZE as u64);
        let size = snap(cc_width);
        let hx = s.get("hotspot_x").and_then(Value::as_u64).unwrap_or(0);
        let hy = s.get("hotspot_y").and_then(Value::as_u64).unwrap_or(0);
        let made = if hx == 0 && hy == 0 {
            // Custom Cursors writes 0,0 when the file's own hotspot is used: copy it as it is.
            std::fs::read(&src).map(|b| (format!("{cname}.{ext}"), b)).map_err(|e| format!("{name}: {e}"))
        } else {
            std::fs::read(&src).map_err(|e| format!("{name}: {e}"))
                .and_then(|b| crate::image::decode(&b, ext).map_err(|e| format!("{name}: {e}")))
                .and_then(|imgs| {
                    let mut img = crate::image::scale(
                        crate::image::pick(&imgs, size).ok_or_else(|| format!("{name}: no image in it"))?,
                        size,
                    );
                    let sc = |v: u64| ((v as f64 * size as f64 / cc_width.max(1) as f64).round() as u32).min(size - 1);
                    img.hot_x = sc(hx);
                    img.hot_y = sc(hy);
                    Ok((format!("{cname}.cur"), crate::image::encode_cur(&img)))
                })
        };
        match made {
            Ok((file, bytes)) => {
                seen.push(cname);
                ready.push((file, bytes, size));
            }
            Err(e) => skipped.push(e),
        }
    }
    if ready.is_empty() {
        let why = skipped.first().map(|s| format!(" ({s})")).unwrap_or_default();
        return Err(format!("no cursors could be copied{why}"));
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't make {}: {e}", dir.display()))?;
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| crate::cursor_ext(n).is_some()) {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
    let mut copied: Vec<String> = Vec::new();
    let mut sizes: Vec<u32> = Vec::new();
    for (file, bytes, size) in ready {
        match std::fs::write(dir.join(&file), bytes) {
            Ok(()) => {
                copied.push(file);
                sizes.push(size);
            }
            Err(e) => skipped.push(format!("{file}: {e}")),
        }
    }
    if copied.is_empty() {
        return Err(format!("no cursors could be copied ({})", skipped.last().map(String::as_str).unwrap_or("")));
    }
    Ok(Report { set: format!("folder:{SET}"), size: crate::migrate::common_size(&sizes), copied, skipped })
}

/// The loader axidps chain-loads in `game_dir`, if there is one (arcdps, Nexus or another).
pub fn chain_dll(game_dir: &Path) -> Option<std::path::PathBuf> {
    use axidps_protocol::paths::{CHAIN_DLL, LEGACY_CHAIN_DLL};
    [CHAIN_DLL, LEGACY_CHAIN_DLL].iter().map(|n| game_dir.join(n)).find(|p| p.is_file())
}

/// Custom Cursors runs in the game: it's a Nexus addon, so its DLL is in `addons/` under its own
/// name (not renamed to turn it off), the chain-loaded loader is Nexus (`chain_is_nexus`, from
/// [`chain_dll`]'s bytes) and Nexus isn't switched off in the hub.
pub fn cc_running(game_dir: &Path, chain_is_nexus: bool) -> bool {
    chain_is_nexus
        && !game_dir.join(axidps_protocol::addons::NEXUS_OFF).exists()
        && std::fs::read_dir(game_dir.join("addons")).is_ok_and(|rd| {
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
    use crate::image::decode;
    use crate::image::tests::{cur, dib32};
    use axidps_overlay_shm::cursors::{cc_pixels, cursor_id};
    use serde_json::json;

    fn game() -> tempfile::TempDir {
        {
            let mut extra = crate::names::TEST_TABLE_EXTRA.lock().unwrap();
            for (bits, name) in [(&BITS_A, 1), (&BITS_B, 3)] {
                let e = (cursor_id(2, 2, &cc_pixels(bits)), name); // Attack, Talk
                if !extra.contains(&e) {
                    extra.push(e);
                }
            }
        }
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
            {"cursor_id": 55, "file_format": 2, "file_path": "addons\\CustomCursors\\cursors\\One.cur", "width": 48, "height": 48, "hotspot_x": 0, "hotspot_y": 0},
        ]});
        let previews = json!({"cursors": [
            {"cursor_id": 11, "default_bits": BITS_A, "default_width": 2, "default_height": 2},
            {"cursor_id": 22, "default_bits": BITS_B, "default_width": 2, "default_height": 2},
            {"cursor_id": 33, "default_bits": BITS_A, "default_width": 2, "default_height": 2},
            {"cursor_id": 44, "default_bits": BITS_B, "default_width": 2, "default_height": 2},
            {"cursor_id": 55, "default_bits": BITS_C, "default_width": 2, "default_height": 2},
        ]});
        std::fs::write(cc.join("settings.json"), settings.to_string()).unwrap();
        std::fs::write(cc.join("appcache/previews.json"), previews.to_string()).unwrap();
        g
    }
    const BITS_A: [u32; 4] = [0xFF00_0000, 0xFFFF_FFFF, 0, 0x8011_2233]; // public-check:ok
    const BITS_B: [u32; 4] = [0xFFFF_0000, 0, 0, 0xFF00_00FF]; // public-check:ok
    const BITS_C: [u32; 4] = [0xFF12_3456, 0xFF65_4321, 0, 0xFF00_FF00]; // public-check:ok

    #[test]
    fn import_makes_the_custom_cursors_set() {
        let g = game();
        let into = tempfile::tempdir().unwrap();
        let dir = into.path();
        let r = import(g.path(), dir).unwrap();
        assert_eq!(r.set, "folder:Custom Cursors");
        assert!(dir.join("Custom Cursors/Attack.cur").is_file());
        let talk = &decode(&std::fs::read(dir.join("Custom Cursors/Talk.cur")).unwrap(), "cur").unwrap()[0];
        assert_eq!((talk.w, talk.hot_x, talk.hot_y), (48, 5, 6)); // 50 px, hotspot 5,6 -> snapped 48
        assert!(r.skipped.iter().any(|s| s.contains("doesn't know yet")), "{:?}", r.skipped);
        assert!(r.skipped.iter().any(|s| s.contains("file missing")), "{:?}", r.skipped);
        assert_eq!(r.copied, ["Attack.cur", "Talk.cur"]);
        assert_eq!(r.size, 48);
    }

    #[test]
    fn import_twice_replaces_the_set() {
        let g = game();
        let into = tempfile::tempdir().unwrap();
        let dir = into.path();
        import(g.path(), dir).unwrap();
        std::fs::write(dir.join("Custom Cursors/Old.cur"), b"x").unwrap();
        std::fs::write(dir.join("Custom Cursors/notes.txt"), b"keep").unwrap();
        import(g.path(), dir).unwrap();
        assert!(!dir.join("Custom Cursors/Old.cur").exists());
        assert!(dir.join("Custom Cursors/notes.txt").exists());
        assert!(!dir.join("Custom Cursors (2)").exists());
    }

    #[test]
    fn nothing_to_copy_keeps_the_old_set() {
        let g = game();
        let into = tempfile::tempdir().unwrap();
        let dir = into.path();
        import(g.path(), dir).unwrap();
        // Custom Cursors' files are gone now: the import fails and the earlier set stays.
        std::fs::remove_dir_all(g.path().join("addons/CustomCursors/cursors")).unwrap();
        let e = import(g.path(), dir).unwrap_err();
        assert!(e.contains("no cursors could be copied"), "{e}");
        assert!(dir.join("Custom Cursors/Attack.cur").is_file());
        assert!(dir.join("Custom Cursors/Talk.cur").is_file());
    }

    #[test]
    fn import_without_setup_is_error() {
        let g = tempfile::tempdir().unwrap();
        assert!(import(g.path(), g.path()).is_err());
    }

    #[test]
    fn cc_running_needs_its_dll_and_nexus_on() {
        let g = game();
        assert!(cc_found(g.path()));
        assert!(!cc_running(g.path(), true), "no DLL");
        std::fs::write(g.path().join("addons/Custom_Cursors.dll.disabled"), b"").unwrap();
        assert!(!cc_running(g.path(), true), "DLL renamed off");
        std::fs::write(g.path().join("addons/custom_cursors.DLL"), b"").unwrap();
        assert!(cc_running(g.path(), true));
        assert!(!cc_running(g.path(), false), "the loader isn't Nexus (arcdps, or none)");
        std::fs::write(g.path().join(axidps_protocol::addons::NEXUS_OFF), b"").unwrap();
        assert!(!cc_running(g.path(), true), "Nexus switched off in the hub");
        assert!(!cc_found(&g.path().join("nope")));
        assert!(chain_dll(g.path()).is_none());
        std::fs::write(g.path().join(axidps_protocol::paths::LEGACY_CHAIN_DLL), b"MZ").unwrap();
        assert!(chain_dll(g.path()).is_some());
    }
}
