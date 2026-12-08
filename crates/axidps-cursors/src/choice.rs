//! The player's choices, as the plugin saves them, and the replacements they make.
//!
//! ```json
//! {"<16 hex id>": {"file": "Arrow Gold.cur", "size": 48, "hotspot": [3, 3] | null,
//!                  "plugin": "<plugin id>" | absent}}
//! ```
//!
//! `hotspot` is in pixels of the chosen size; null takes the file's own, scaled. With `plugin`,
//! `file` is a path the plugin's manifest lists (its cursor pack); without, a file name in the
//! player's cursors folder.

use std::collections::BTreeMap;
use std::path::Path;

use axidps_overlay_shm::cursors::Entry;
use serde_json::Value;

/// One game cursor's replacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub file: String,
    /// The plugin whose cursor pack has `file`; None: the player's cursors folder.
    pub plugin: Option<String>,
    pub size: u32,
    pub hotspot: Option<(u32, u32)>,
}

/// A bare file name: no folders, no `..`.
pub fn bare_name(s: &str) -> bool {
    !s.is_empty() && s != "." && s != ".." && !s.contains(['/', '\\', ':', '\0'])
}

/// A relative path with no `..`, empty or `.` parts, backslashes or colons.
fn pack_path(s: &str) -> bool {
    !s.is_empty() && !s.contains(['\\', ':', '\0']) && s.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}

/// The saved choices; bad keys and entries are dropped, bad sizes become the default.
pub fn parse(v: &Value) -> BTreeMap<u64, Choice> {
    let Some(o) = v.as_object() else { return BTreeMap::new() };
    o.iter()
        .filter_map(|(k, c)| {
            if k.len() != 16 {
                return None;
            }
            let id = u64::from_str_radix(k, 16).ok()?;
            let plugin = match c.get("plugin") {
                None | Some(Value::Null) => None,
                Some(p) => Some(p.as_str().filter(|p| crate::pack::valid_id(p))?.to_string()),
            };
            // A pack's file is a path in its folder; it only has to match one the pack lists.
            let ok = |f: &&str| if plugin.is_some() { pack_path(f) } else { bare_name(f) };
            let file = c.get("file")?.as_str().filter(ok)?.to_string();
            let size = c
                .get("size")
                .and_then(Value::as_u64)
                .map(|s| s as u32)
                .filter(|s| crate::SIZES.contains(s))
                .unwrap_or(crate::DEFAULT_SIZE);
            let hotspot = c.get("hotspot").and_then(Value::as_array).and_then(|a| {
                Some((u32::try_from(a.first()?.as_u64()?).ok()?, u32::try_from(a.get(1)?.as_u64()?).ok()?))
            });
            Some((id, Choice { file, plugin, size, hotspot }))
        })
        .collect()
}

/// One game cursor's replacement from the file at `path`, scaled to `size`; `hotspot` (pixels of
/// that size) overrides the file's own. Errors: "not a cursor file", "file missing", or why the
/// file can't be read as a cursor.
pub fn entry(id: u64, path: &Path, size: u32, hotspot: Option<(u32, u32)>) -> Result<Entry, String> {
    let ext = path.file_name().and_then(|n| n.to_str()).and_then(crate::cursor_ext).ok_or("not a cursor file")?;
    let bytes = std::fs::read(path).map_err(|_| "file missing".to_string())?;
    let imgs = crate::image::decode(&bytes, ext)?;
    let img = crate::image::pick(&imgs, size).cloned().ok_or("no images".to_string())?;
    let img = crate::image::scale(&img, size);
    let (hot_x, hot_y) = hotspot.unwrap_or((img.hot_x, img.hot_y));
    Ok(Entry { id, w: img.w, h: img.h, hot_x: hot_x.min(img.w - 1), hot_y: hot_y.min(img.h - 1), bgra: img.bgra })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::tests::{cur, dib32};
    use serde_json::json;

    fn write_cur(dir: &Path, name: &str, side: u32, hot: (u16, u16)) {
        let px = vec![200u8; (side * side * 4) as usize];
        std::fs::write(dir.join(name), cur(&[(side, side, hot.0, hot.1, dib32(side, side, &px))])).unwrap();
    }

    #[test]
    fn entry_scales_and_keeps_or_overrides_the_hotspot() {
        let d = tempfile::tempdir().unwrap();
        write_cur(d.path(), "a.cur", 32, (2, 2));
        let e = entry(1, &d.path().join("a.cur"), 48, None).unwrap();
        assert_eq!((e.id, e.w, e.h, e.hot_x, e.hot_y), (1, 48, 48, 3, 3));
        assert_eq!(entry(1, &d.path().join("a.cur"), 48, Some((99, 5))).unwrap().hot_x, 47);
        assert_eq!(entry(1, &d.path().join("gone.cur"), 48, None).unwrap_err(), "file missing");
        assert_eq!(entry(1, &d.path().join("a.txt"), 48, None).unwrap_err(), "not a cursor file");
    }

    #[test]
    fn a_pack_choice_keeps_its_path_and_a_bad_plugin_is_dropped() {
        let c = parse(&json!({
            "0000000000000001": {"file": "cursors/x.cur", "plugin": "a.b"},
            "0000000000000002": {"file": "cursors/x.cur"},
            "0000000000000003": {"file": "x.cur", "plugin": "BAD ID"},
            "0000000000000004": {"file": "../x.cur", "plugin": "a.b"},
            "0000000000000005": {"file": "x.cur", "plugin": null},
        }));
        assert_eq!(c.keys().copied().collect::<Vec<_>>(), [1, 5]);
        assert_eq!(c[&5].plugin, None, "null: the player's own folder");
    }

    #[test]
    fn choice_bad_size_becomes_48() {
        let c = parse(&json!({"0000000000000001": {"file": "a.cur", "size": 50}, "0000000000000002": {"file": "a.cur"}}));
        assert!(c.values().all(|x| x.size == 48));
    }

    #[test]
    fn choice_rejects_path_names() {
        let c = parse(&json!({
            "0000000000000001": {"file": "../x.cur", "size": 48},
            "0000000000000002": {"file": "a/b.cur", "size": 48},
            "0000000000000003": {"file": "a\\b.cur", "size": 48},
            "0000000000000004": {"file": "", "size": 48},
            "not-hex": {"file": "a.cur", "size": 48},
            "0000000000000005": {"file": "ok.cur", "size": 48},
        }));
        assert_eq!(c.keys().copied().collect::<Vec<_>>(), [5]);
        assert!(parse(&json!([1, 2])).is_empty());
    }
}
