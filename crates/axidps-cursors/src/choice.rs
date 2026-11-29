//! The player's choices, as the plugin saves them, and the replacements they make.
//!
//! ```json
//! {"<16 hex id>": {"file": "Arrow Gold.cur", "size": 48, "hotspot": [3, 3] | null}}
//! ```
//!
//! `hotspot` is in pixels of the chosen size; null takes the file's own, scaled.

use std::collections::BTreeMap;
use std::path::Path;

use axidps_overlay_shm::cursors::Entry;
use serde_json::Value;

/// One game cursor's replacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub file: String,
    pub size: u32,
    pub hotspot: Option<(u32, u32)>,
}

/// A bare file name: no folders, no `..`.
pub fn bare_name(s: &str) -> bool {
    !s.is_empty() && s != "." && s != ".." && !s.contains(['/', '\\', ':', '\0'])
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
            let file = c.get("file")?.as_str().filter(|f| bare_name(f))?.to_string();
            let size = c
                .get("size")
                .and_then(Value::as_u64)
                .map(|s| s as u32)
                .filter(|s| crate::SIZES.contains(s))
                .unwrap_or(crate::DEFAULT_SIZE);
            let hotspot = c.get("hotspot").and_then(Value::as_array).and_then(|a| {
                Some((u32::try_from(a.first()?.as_u64()?).ok()?, u32::try_from(a.get(1)?.as_u64()?).ok()?))
            });
            Some((id, Choice { file, size, hotspot }))
        })
        .collect()
}

/// The replacements for `choices` from files in `dir`, and why any choice made none, by id.
pub fn entries(choices: &BTreeMap<u64, Choice>, dir: &Path) -> (Vec<Entry>, BTreeMap<u64, String>) {
    use axidps_overlay_shm::cursors::MAX_ENTRIES;
    let mut out = Vec::new();
    let mut problems = BTreeMap::new();
    for (&id, c) in choices {
        if out.len() == MAX_ENTRIES {
            problems.insert(id, "too many cursors chosen".to_string());
            continue;
        }
        let Some(ext) = crate::cursor_ext(&c.file) else {
            problems.insert(id, "not a cursor file".to_string());
            continue;
        };
        let img = match std::fs::read(dir.join(&c.file)) {
            Err(_) => Err("file missing".to_string()),
            Ok(b) => crate::image::decode(&b, ext),
        };
        let img = match img.and_then(|imgs| crate::image::pick(&imgs, c.size).cloned().ok_or("no images".into())) {
            Ok(i) => crate::image::scale(&i, c.size),
            Err(e) => {
                problems.insert(id, e);
                continue;
            }
        };
        let (hot_x, hot_y) = c.hotspot.unwrap_or((img.hot_x, img.hot_y));
        out.push(Entry {
            id,
            w: img.w,
            h: img.h,
            hot_x: hot_x.min(img.w - 1),
            hot_y: hot_y.min(img.h - 1),
            bgra: img.bgra,
        });
    }
    (out, problems)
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
    fn missing_file_falls_back() {
        let d = tempfile::tempdir().unwrap();
        write_cur(d.path(), "a.cur", 32, (2, 2));
        let c = parse(&json!({
            "0000000000000001": {"file": "a.cur", "size": 48, "hotspot": null},
            "0000000000000002": {"file": "gone.cur", "size": 48, "hotspot": null},
        }));
        let (es, problems) = entries(&c, d.path());
        assert_eq!(es.len(), 1);
        assert_eq!((es[0].id, es[0].w, es[0].h, es[0].hot_x, es[0].hot_y), (1, 48, 48, 3, 3));
        assert_eq!(problems.keys().copied().collect::<Vec<_>>(), [2]);
    }

    #[test]
    fn choice_hotspot_overrides_file() {
        let d = tempfile::tempdir().unwrap();
        write_cur(d.path(), "a.cur", 32, (2, 2));
        let c = parse(&json!({"00000000000000ff": {"file": "a.cur", "size": 32, "hotspot": [10, 11]}}));
        let (es, _) = entries(&c, d.path());
        assert_eq!((es[0].hot_x, es[0].hot_y), (10, 11));
        // Outside the image: clamped.
        let c = parse(&json!({"00000000000000ff": {"file": "a.cur", "size": 32, "hotspot": [99, 0]}}));
        assert_eq!(entries(&c, d.path()).0[0].hot_x, 31);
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
