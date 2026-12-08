//! Moving the old per-cursor choices over to a whole set.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::choice::{self, Choice};
use crate::names::{NAMES, TABLE};
use crate::sets::{self, Kind, Set};
use crate::{DEFAULT_SIZE, SIZES};

/// The set (and pointer colour, and size) the old choices become.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migrated {
    pub set: String,
    pub colour: Option<String>,
    pub size: u32,
}

/// The set the old per-cursor `choices` become. See the cursor-sets spec, "Moving existing
/// setups over". The old choices are left alone; this only reads them. Running it again for the
/// same choices finds the folder the first run made. An error when the player's files can't be
/// read or the new folder can't be written.
pub fn migrate(choices: &Value, sets: &[Set], cursors_dir: &Path) -> Result<Migrated, String> {
    let choices = choice::parse(choices);
    let size = common_size(&choices.values().map(|c| c.size).collect::<Vec<_>>());
    if !TABLE.iter().any(|(id, _)| choices.contains_key(id)) {
        return Ok(Migrated { set: "game".into(), colour: None, size });
    }
    if let Some((set, colour)) = exact_pack(&choices, sets) {
        return Ok(Migrated { set, colour, size });
    }
    own_folder(&choices, sets, cursors_dir, size)
}

/// The most common size; a tie goes to the earliest in `SIZES`.
pub(crate) fn common_size(sizes: &[u32]) -> u32 {
    let count = |s: u32| sizes.iter().filter(|&&x| x == s).count();
    let best = SIZES.iter().map(|&s| (count(s), s)).fold((0, DEFAULT_SIZE), |b, c| if c.0 > b.0 { c } else { b });
    best.1
}

/// A pack (and pointer colour) that is exactly what the player has now: every choice is a known
/// id with no hotspot naming that pack's file for its name (pointer ids the colour's file), and
/// every name the pack covers has a choice on at least one of its ids.
fn exact_pack(choices: &std::collections::BTreeMap<u64, Choice>, sets: &[Set]) -> Option<(String, Option<String>)> {
    let name_of = |id: u64| TABLE.iter().find(|t| t.0 == id).map(|t| t.1);
    if choices.values().any(|c| c.hotspot.is_some()) || choices.keys().any(|&id| name_of(id).is_none()) {
        return None;
    }
    for set in sets.iter().filter(|s| s.kind == Kind::Pack) {
        // A pack with no pointer file has no colour to try; the pointer rows are then absent.
        let colours: Vec<Option<String>> = if set.read.colours.is_empty() {
            vec![None]
        } else {
            set.read.colours.iter().map(|c| Some(c.key.clone())).collect()
        };
        for colour in colours {
            let file = |n: usize| sets::file_for(set, colour.as_deref(), n).map(|f| f.0.as_str());
            // Each choice is this pack's file for its name (none outside the pack).
            let each_from_pack = choices.iter().all(|(&id, c)| {
                c.plugin.as_deref() == Some(set.id.as_str()) && name_of(id).and_then(file) == Some(c.file.as_str())
            });
            // Each name the pack covers is chosen on at least one of its ids.
            let covers_all = (0..NAMES.len())
                .filter(|&n| file(n).is_some())
                .all(|n| TABLE.iter().any(|t| t.1 == n && choices.contains_key(&t.0)));
            if each_from_pack && covers_all {
                return Some((set.id.clone(), colour));
            }
        }
    }
    None
}

/// Puts the chosen files (copied, or with a hotspot re-encoded) in a "My cursors" set. A
/// "My cursors" folder already holding exactly those files (an earlier move the page never
/// saved) is used again rather than copied a second time.
fn own_folder(
    choices: &std::collections::BTreeMap<u64, Choice>,
    sets: &[Set],
    cursors_dir: &Path,
    size: u32,
) -> Result<Migrated, String> {
    // What would be written: file name and bytes, per name with a readable file.
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut has_pointer = false;
    for (n, name) in NAMES.iter().enumerate() {
        let Some(c) = TABLE.iter().filter(|t| t.1 == n).find_map(|t| choices.get(&t.0)) else { continue };
        let Some(src) = source(c, sets, cursors_dir) else { continue };
        let Some(ext) = crate::cursor_ext(&c.file) else { continue };
        let made = match c.hotspot {
            None => std::fs::read(&src).ok().map(|b| (format!("{name}.{ext}"), b)),
            Some((hx, hy)) => (|| {
                let imgs = crate::image::decode(&std::fs::read(&src).ok()?, ext).ok()?;
                let mut img = crate::image::scale(crate::image::pick(&imgs, c.size)?, c.size);
                img.hot_x = hx.min(img.w - 1);
                img.hot_y = hy.min(img.h - 1);
                Some((format!("{name}.cur"), crate::image::encode_cur(&img)))
            })(),
        };
        if let Some(f) = made {
            has_pointer |= n == 0;
            files.push(f);
        }
    }
    if files.is_empty() {
        return Err("none of your cursor files could be read".into());
    }
    let dir = match same_folder(cursors_dir, "My cursors", &files) {
        Some(d) => d,
        None => {
            let dir = crate::folder::unique_dir(cursors_dir, "My cursors");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let mut wrote = 0;
            let mut err = None;
            for (f, b) in &files {
                match std::fs::write(dir.join(f), b) {
                    Ok(()) => wrote += 1,
                    Err(e) => err = Some(e.to_string()),
                }
            }
            if wrote == 0 {
                let _ = std::fs::remove_dir(&dir);
                return Err(err.unwrap_or_else(|| "nothing could be written".into()));
            }
            dir
        }
    };
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("My cursors");
    Ok(Migrated { set: format!("folder:{name}"), colour: has_pointer.then(|| "standard".to_string()), size })
}

/// `cursors_dir/<base>` or `<base> (N)` whose cursor files are exactly `files`: the same names
/// and bytes, and no others.
fn same_folder(cursors_dir: &Path, base: &str, files: &[(String, Vec<u8>)]) -> Option<PathBuf> {
    let is_ours = |n: &str| {
        n == base
            || n.strip_prefix(base)
                .and_then(|r| r.strip_prefix(" ("))
                .and_then(|r| r.strip_suffix(')'))
                .is_some_and(|d| d.parse::<u32>().is_ok())
    };
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(cursors_dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().is_dir() && e.file_name().to_str().is_some_and(is_ours))
        .map(|e| e.path())
        .collect();
    dirs.sort();
    dirs.into_iter().find(|d| {
        let Ok(rd) = std::fs::read_dir(d) else { return false };
        let mut have: Vec<String> = rd
            .flatten()
            .filter(|e| e.path().is_file())
            .filter_map(|e| e.file_name().to_str().map(str::to_string))
            .filter(|n| crate::cursor_ext(n).is_some())
            .collect();
        have.sort();
        let mut want: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
        want.sort();
        have == want && files.iter().all(|(f, b)| std::fs::read(d.join(f)).is_ok_and(|x| &x == b))
    })
}

/// Where a choice's file is: in its pack by the manifest path, or in the cursors folder.
fn source(c: &Choice, sets: &[Set], cursors_dir: &Path) -> Option<PathBuf> {
    match &c.plugin {
        Some(p) => sets
            .iter()
            .find(|s| s.kind == Kind::Pack && &s.id == p)?
            .files
            .iter()
            .find(|f| f.0 == c.file)
            .map(|f| f.1.clone()),
        None => Some(cursors_dir.join(&c.file)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::tests::{cur, dib32, png_bytes};
    use crate::image::decode;
    use crate::pack::Pack;
    use serde_json::json;

    const P1: &str = "64ee0a1310ad472b";
    const P2: &str = "0f5a70cd968590c8";
    const P3: &str = "3806be9f46cb78b7";
    const ATTACK: &str = "c61bf5c62d2e6dd8";

    fn cur_bytes(w: u32, shade: u8) -> Vec<u8> {
        cur(&[(w, w, 1, 1, dib32(w, w, &vec![shade; (w * w * 4) as usize]))])
    }

    /// A dir with a pack `p.x` (Pointer, Pointer white, Attack) and `cursors/` inside it.
    fn setup() -> (tempfile::TempDir, PathBuf, Vec<Set>) {
        let d = tempfile::tempdir().unwrap();
        let cd = d.path().join("cursors");
        std::fs::create_dir(&cd).unwrap();
        let mut files = Vec::new();
        for (i, n) in ["cursors/Pointer.cur", "cursors/Pointer white.cur", "cursors/Attack.cur"].iter().enumerate() {
            let p = d.path().join("pk").join(n);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, cur_bytes(4, i as u8 * 50 + 10)).unwrap();
            files.push((n.to_string(), p));
        }
        let pack = Pack { id: "p.x".into(), name: "X".into(), version: "1".into(), files };
        let sets = sets::list(&cd, &[pack]);
        (d, cd, sets)
    }

    fn pk(file: &str, size: u32) -> Value {
        json!({"plugin": "p.x", "file": file, "size": size})
    }

    #[test]
    fn exact_pack_becomes_the_set() {
        let (_d, cd, sets) = setup();
        let w = pk("cursors/Pointer white.cur", 64);
        let choices = json!({P1: w, P2: w, P3: w, ATTACK: pk("cursors/Attack.cur", 64)});
        assert_eq!(
            migrate(&choices, &sets, &cd).unwrap(),
            Migrated { set: "p.x".into(), colour: Some("white".into()), size: 64 }
        );
        assert!(!cd.join("My cursors").exists());
    }

    #[test]
    fn one_pointer_id_and_every_other_name_is_the_pack() {
        let (_d, cd, sets) = setup();
        let choices = json!({P1: pk("cursors/Pointer white.cur", 64), ATTACK: pk("cursors/Attack.cur", 64)});
        assert_eq!(
            migrate(&choices, &sets, &cd).unwrap(),
            Migrated { set: "p.x".into(), colour: Some("white".into()), size: 64 }
        );
        // Pointer ids naming different colours fit no one colour.
        let mixed = json!({P1: pk("cursors/Pointer white.cur", 64), P2: pk("cursors/Pointer.cur", 64),
                           ATTACK: pk("cursors/Attack.cur", 64)});
        assert_eq!(migrate(&mixed, &sets, &cd).unwrap().set, "folder:My cursors");
        assert!(!cd.join("My cursors (2)").exists());
    }

    #[test]
    fn one_pointer_from_a_pack_is_not_the_whole_pack() {
        let (_d, cd, sets) = setup();
        let choices = json!({P1: pk("cursors/Pointer white.cur", 48)});
        let m = migrate(&choices, &sets, &cd).unwrap();
        assert_eq!(m.set, "folder:My cursors");
        assert_eq!(m.colour.as_deref(), Some("standard"));
        assert!(cd.join("My cursors/Pointer.cur").is_file());
        assert!(!cd.join("My cursors/Attack.cur").exists());
    }

    #[test]
    fn a_hotspot_or_unknown_id_blocks_the_exact_pack() {
        let (_d, cd, sets) = setup();
        let w = pk("cursors/Pointer.cur", 48);
        let mut hot = w.clone();
        hot["hotspot"] = json!([1, 1]);
        let a = pk("cursors/Attack.cur", 48);
        let m = migrate(&json!({P1: hot, P2: w.clone(), P3: w.clone(), ATTACK: a.clone()}), &sets, &cd).unwrap();
        assert_eq!(m.set, "folder:My cursors");
        let m = migrate(&json!({P1: w.clone(), P2: w.clone(), P3: w, ATTACK: a.clone(), "0000000000000001": a}), &sets, &cd).unwrap();
        assert_eq!(m.set, "folder:My cursors (2)");
    }

    #[test]
    fn a_missing_choice_for_a_pack_cursor_is_not_exact() {
        let (_d, cd, sets) = setup();
        let w = pk("cursors/Pointer.cur", 48);
        let m = migrate(&json!({P1: w.clone(), P2: w.clone(), P3: w}), &sets, &cd).unwrap();
        assert_eq!(m.set, "folder:My cursors", "the pack also has Attack");
    }

    #[test]
    fn hotspot_is_baked_into_a_cur() {
        let (_d, cd, sets) = setup();
        std::fs::write(cd.join("a.png"), png_bytes(8, 8, &[200u8; 8 * 8 * 4])).unwrap();
        let choices = json!({ATTACK: {"file": "a.png", "size": 48, "hotspot": [5, 6]}});
        migrate(&choices, &sets, &cd).unwrap();
        let img = &decode(&std::fs::read(cd.join("My cursors/Attack.cur")).unwrap(), "cur").unwrap()[0];
        assert_eq!((img.w, img.hot_x, img.hot_y), (48, 5, 6));
    }

    #[test]
    fn folder_choice_without_hotspot_is_copied_as_is() {
        let (_d, cd, sets) = setup();
        let bytes = cur_bytes(6, 77);
        std::fs::write(cd.join("mine.cur"), &bytes).unwrap();
        std::fs::write(cd.join("gone-too.cur"), b"x").unwrap();
        std::fs::remove_file(cd.join("gone-too.cur")).unwrap();
        let choices = json!({"c3d9512fc058cd50": {"file": "mine.cur", "size": 48},
                             "9dbd987cdb1de658": {"file": "gone-too.cur", "size": 48}});
        migrate(&choices, &sets, &cd).unwrap();
        assert_eq!(std::fs::read(cd.join("My cursors/Interact.cur")).unwrap(), bytes);
        assert!(!cd.join("My cursors/Talk.cur").exists(), "unreadable file skipped");
    }

    #[test]
    fn most_common_size_and_first_id_wins_a_name() {
        let (_d, cd, sets) = setup();
        std::fs::write(cd.join("first.cur"), cur_bytes(2, 1)).unwrap();
        std::fs::write(cd.join("second.cur"), cur_bytes(3, 2)).unwrap();
        let choices = json!({
            "374f02c42f5d4dae": {"file": "first.cur", "size": 96},
            "ce9dcd8c8d1f79d6": {"file": "second.cur", "size": 48},
            ATTACK: {"file": "second.cur", "size": 48},
            "c3d9512fc058cd50": {"file": "second.cur", "size": 96},
        });
        let m = migrate(&choices, &sets, &cd).unwrap();
        assert_eq!(m.size, 48, "2 vs 2 ties go to the earlier size");
        assert_eq!(std::fs::read(cd.join("My cursors/Inspect.cur")).unwrap(), cur_bytes(2, 1));
        let m = migrate(&json!({ATTACK: {"file": "first.cur", "size": 128}}), &sets, &cd).unwrap();
        assert_eq!(m.size, 128);
    }

    #[test]
    fn unknown_ids_only_gives_game() {
        let (_d, cd, sets) = setup();
        std::fs::write(cd.join("a.cur"), cur_bytes(2, 1)).unwrap();
        let m = migrate(&json!({"0000000000000001": {"file": "a.cur", "size": 64}}), &sets, &cd).unwrap();
        assert_eq!(m, Migrated { set: "game".into(), colour: None, size: 64 });
        assert!(!cd.join("My cursors").exists());
        let m = migrate(&json!({}), &sets, &cd).unwrap();
        assert_eq!(m, Migrated { set: "game".into(), colour: None, size: DEFAULT_SIZE });
    }

    #[test]
    fn the_same_setup_again_reuses_its_folder() {
        let (_d, cd, sets) = setup();
        std::fs::write(cd.join("a.cur"), cur_bytes(2, 1)).unwrap();
        std::fs::write(cd.join("b.png"), png_bytes(8, 8, &[9u8; 8 * 8 * 4])).unwrap();
        let choices = json!({ATTACK: {"file": "a.cur", "size": 48},
                             "9dbd987cdb1de658": {"file": "b.png", "size": 48, "hotspot": [2, 3]}});
        // The overlay closed before the page saved the set: the next start finds the same folder.
        assert_eq!(migrate(&choices, &sets, &cd).unwrap().set, "folder:My cursors");
        assert_eq!(migrate(&choices, &sets, &cd).unwrap().set, "folder:My cursors");
        assert!(!cd.join("My cursors (2)").exists());
    }

    #[test]
    fn a_different_setup_gets_a_new_folder() {
        let (_d, cd, sets) = setup();
        std::fs::write(cd.join("a.cur"), cur_bytes(2, 1)).unwrap();
        std::fs::write(cd.join("b.cur"), cur_bytes(3, 2)).unwrap();
        let a = json!({ATTACK: {"file": "a.cur", "size": 48}});
        assert_eq!(migrate(&a, &sets, &cd).unwrap().set, "folder:My cursors");
        // Other bytes for the same name.
        let b = json!({ATTACK: {"file": "b.cur", "size": 48}});
        assert_eq!(migrate(&b, &sets, &cd).unwrap().set, "folder:My cursors (2)");
        // An extra file in the folder: not the same either.
        std::fs::write(cd.join("My cursors/Talk.cur"), cur_bytes(2, 5)).unwrap();
        assert_eq!(migrate(&a, &sets, &cd).unwrap().set, "folder:My cursors (3)");
        // The second one is found again.
        assert_eq!(migrate(&b, &sets, &cd).unwrap().set, "folder:My cursors (2)");
    }

    #[test]
    fn nothing_readable_is_an_error() {
        let (_d, cd, sets) = setup();
        let m = migrate(&json!({ATTACK: {"file": "gone.cur", "size": 48}}), &sets, &cd);
        assert!(m.is_err(), "{m:?}");
        assert!(!cd.join("My cursors").exists());
    }

    #[cfg(unix)]
    #[test]
    fn write_failure_is_an_error() {
        use std::os::unix::fs::PermissionsExt;
        let (_d, cd, sets) = setup();
        std::fs::write(cd.join("a.cur"), cur_bytes(2, 1)).unwrap();
        std::fs::set_permissions(&cd, std::fs::Permissions::from_mode(0o555)).unwrap();
        let m = migrate(&json!({ATTACK: {"file": "a.cur", "size": 48}}), &sets, &cd);
        std::fs::set_permissions(&cd, std::fs::Permissions::from_mode(0o755)).unwrap();
        // Root can write anyway; only check when the folder really was read-only.
        if !cd.join("My cursors").exists() {
            assert!(m.is_err(), "{m:?}");
        }
    }
}
