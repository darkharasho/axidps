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

/// The replacements for `choices` from files in `dir` (the player's) or in `packs`, and why any
/// choice made none, by id. A choice from a pack that is gone or turned off is "file missing".
pub fn entries(
    choices: &BTreeMap<u64, Choice>,
    dir: &Path,
    packs: &[crate::pack::Pack],
) -> (Vec<Entry>, BTreeMap<u64, String>) {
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
        let path = match &c.plugin {
            None => Some(dir.join(&c.file)),
            Some(p) => packs.iter().find(|k| &k.id == p).and_then(|k| k.file(&c.file)).cloned(),
        };
        let img = match path.map(std::fs::read) {
            None | Some(Err(_)) => Err("file missing".to_string()),
            Some(Ok(b)) => crate::image::decode(&b, ext),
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
    use crate::pack::Pack;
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
        let (es, problems) = entries(&c, d.path(), &[]);
        assert_eq!(es.len(), 1);
        assert_eq!((es[0].id, es[0].w, es[0].h, es[0].hot_x, es[0].hot_y), (1, 48, 48, 3, 3));
        assert_eq!(problems.keys().copied().collect::<Vec<_>>(), [2]);
    }

    #[test]
    fn a_pack_choice_reads_the_packs_file() {
        let mine = tempfile::tempdir().unwrap();
        let pack_dir = tempfile::tempdir().unwrap();
        write_cur(mine.path(), "a.cur", 32, (1, 1));
        std::fs::create_dir(pack_dir.path().join("c")).unwrap();
        write_cur(&pack_dir.path().join("c"), "a.cur", 64, (5, 5));
        let pack = Pack {
            id: "m.cutlass".into(), name: "Cutlass".into(), version: "1.0.0".into(),
            files: vec![("c/a.cur".into(), pack_dir.path().join("c/a.cur"))],
        };
        let c = parse(&json!({
            "0000000000000001": {"file": "c/a.cur", "plugin": "m.cutlass", "size": 64},
            "0000000000000002": {"file": "a.cur", "size": 64},
            "0000000000000003": {"file": "c/a.cur", "plugin": "m.gone", "size": 64},
            "0000000000000004": {"file": "c/b.cur", "plugin": "m.cutlass", "size": 64},
        }));
        assert_eq!(c[&1].plugin.as_deref(), Some("m.cutlass"));
        let (es, problems) = entries(&c, mine.path(), std::slice::from_ref(&pack));
        let hot: Vec<_> = es.iter().map(|e| (e.id, e.hot_x)).collect();
        assert_eq!(hot, [(1, 5), (2, 2)], "the pack's own file, not the player's same-named one");
        assert_eq!(problems.get(&3).map(String::as_str), Some("file missing"), "pack gone or off");
        assert_eq!(problems.get(&4).map(String::as_str), Some("file missing"), "not in the pack");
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
    fn choice_hotspot_overrides_file() {
        let d = tempfile::tempdir().unwrap();
        write_cur(d.path(), "a.cur", 32, (2, 2));
        let c = parse(&json!({"00000000000000ff": {"file": "a.cur", "size": 32, "hotspot": [10, 11]}}));
        let (es, _) = entries(&c, d.path(), &[]);
        assert_eq!((es[0].hot_x, es[0].hot_y), (10, 11));
        // Outside the image: clamped.
        let c = parse(&json!({"00000000000000ff": {"file": "a.cur", "size": 32, "hotspot": [99, 0]}}));
        assert_eq!(entries(&c, d.path(), &[]).0[0].hot_x, 31);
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
