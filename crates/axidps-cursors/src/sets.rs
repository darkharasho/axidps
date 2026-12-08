//! The cursor sets on this install (the game's own, plugin packs, folders the player made) and
//! turning one set plus a pointer colour into replacements for the DLL.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use axidps_overlay_shm::cursors::Entry;

use crate::names::{self, Colour, SetFiles};
use crate::pack::Pack;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Game,
    Pack,
    Folder,
}

/// One set: a name, its files and what those files cover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// Name (or pack path) and file. Packs keep the manifest order, folders are sorted.
    pub files: Vec<(String, PathBuf)>,
    /// What `files` give, with indexes into `files`.
    pub read: SetFiles,
}

fn make(id: String, name: String, kind: Kind, files: Vec<(String, PathBuf)>) -> Set {
    let names: Vec<String> = files.iter().map(|f| f.0.clone()).collect();
    let read = names::read_set(&names);
    Set { id, name, kind, files, read }
}

/// Game's own, then the packs in the order given, then each subfolder of `cursors_dir` by name.
pub fn list(cursors_dir: &Path, packs: &[Pack]) -> Vec<Set> {
    let mut out = vec![make("game".into(), "Game's own".into(), Kind::Game, Vec::new())];
    for p in packs {
        out.push(make(p.id.clone(), p.name.clone(), Kind::Pack, p.files.clone()));
    }
    let mut dirs: Vec<(String, PathBuf)> = std::fs::read_dir(cursors_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| Some((e.file_name().to_str()?.to_string(), e.path())))
        .collect();
    dirs.sort();
    for (name, dir) in dirs {
        let mut files: Vec<(String, PathBuf)> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_file())
            .filter_map(|e| {
                let n = e.file_name().to_str()?.to_string();
                crate::cursor_ext(&n)?;
                Some((n, e.path()))
            })
            .collect();
        files.sort();
        out.push(make(format!("folder:{name}"), name, Kind::Folder, files));
    }
    out
}

/// The latest modification time of `cursors_dir` and its direct subfolders.
pub fn stamp(cursors_dir: &Path) -> Option<SystemTime> {
    let mtime = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let subs = std::fs::read_dir(cursors_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| mtime(&e.path()));
    mtime(cursors_dir).into_iter().chain(subs).max()
}

impl Set {
    /// The pointer colour named `key`, else the first one.
    pub fn colour<'a>(&'a self, key: Option<&str>) -> Option<&'a Colour> {
        key.and_then(|k| self.read.colours.iter().find(|c| c.key == k)).or_else(|| self.read.colours.first())
    }
}

/// The file `set` gives for the `names::NAMES` entry `name_index`: a pointer takes the colour's
/// file (`colour`, else the first), every other name its own. None when the set has none.
pub fn file_for<'a>(set: &'a Set, colour: Option<&str>, name_index: usize) -> Option<&'a (String, PathBuf)> {
    let file = if name_index == 0 { set.colour(colour).map(|c| c.file) } else { set.read.cursors[name_index] };
    file.and_then(|i| set.files.get(i))
}

/// The DLL entries for `set` at `size`: every game id gets the file for its name, pointer ids the
/// chosen colour's file. Names with no file are left out; unreadable files go in the map by id.
pub fn entries(set: &Set, colour: Option<&str>, size: u32) -> (Vec<Entry>, BTreeMap<u64, String>) {
    let mut out = Vec::new();
    let mut problems = BTreeMap::new();
    for &(id, n) in names::TABLE.iter() {
        let Some(path) = file_for(set, colour, n).map(|f| &f.1) else { continue };
        match crate::choice::entry(id, path, size, None) {
            Ok(e) => out.push(e),
            Err(err) => {
                problems.insert(id, err);
            }
        }
    }
    (out, problems)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::tests::{cur, dib32};

    fn file(w: u32, shade: u8) -> Vec<u8> {
        cur(&[(w, w, 0, 0, dib32(w, w, &vec![shade; (w * w * 4) as usize]))])
    }
    fn put(d: &Path, rel: &str, bytes: &[u8]) {
        let p = d.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }
    fn folder_set(d: &Path) -> Set {
        list(d, &[]).into_iter().find(|s| s.id == "folder:S").unwrap()
    }

    #[test]
    fn lists_game_packs_then_folders() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "loose.cur", &file(2, 1));
        put(d.path(), "Zed/Attack.cur", &file(2, 1));
        put(d.path(), "Alpha/Pointer.cur", &file(2, 1));
        put(d.path(), "Alpha/notes.txt", b"x");
        put(d.path(), "Alpha/sub/Talk.cur", &file(2, 1));
        put(d.path(), "pk/cursors/Attack.cur", &file(2, 1));
        let pack = Pack {
            id: "p.x".into(), name: "Pack X".into(), version: "1".into(),
            files: vec![("cursors/Attack.cur".into(), d.path().join("pk/cursors/Attack.cur"))],
        };
        let sets = list(d.path(), &[pack.clone()]);
        let ids: Vec<_> = sets.iter().map(|s| s.id.clone()).collect();
        // "pk" is also a subfolder of the test dir, so it lists as a folder too.
        assert_eq!(ids, ["game", "p.x", "folder:Alpha", "folder:Zed", "folder:pk"]);
        assert_eq!(sets[0].name, "Game's own");
        assert_eq!(sets[0].kind, Kind::Game);
        assert_eq!(sets[1].kind, Kind::Pack);
        assert_eq!(sets[1].read.cursors[1], Some(0));
        let alpha = &sets[2];
        assert_eq!(alpha.files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["Pointer.cur"]);
        assert_eq!(alpha.name, "Alpha");
        assert_eq!(alpha.kind, Kind::Folder);
    }

    fn setup_pointers() -> (tempfile::TempDir, Set) {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "S/Pointer.cur", &file(2, 10));
        put(d.path(), "S/Pointer white.cur", &file(3, 200));
        put(d.path(), "S/Resize left-right.cur", &file(2, 50));
        let s = folder_set(d.path());
        (d, s)
    }

    #[test]
    fn entries_fill_every_id_sharing_a_name() {
        let (_d, set) = setup_pointers();
        let (es, problems) = entries(&set, Some("white"), 48);
        let ids: Vec<u64> = es.iter().map(|e| e.id).collect();
        assert_eq!(
            ids,
            [0x64ee0a1310ad472b, 0x0f5a70cd968590c8, 0x3806be9f46cb78b7, 0x8c7e288f86c7eae1, 0xe62b1c2c6b83ba83] // public-check:ok
        );
        assert!(problems.is_empty());
        let white = crate::choice::entry(1, &set.files.iter().find(|f| f.0 == "Pointer white.cur").unwrap().1, 48, None).unwrap();
        let plain = crate::choice::entry(1, &set.files.iter().find(|f| f.0 == "Pointer.cur").unwrap().1, 48, None).unwrap();
        assert_ne!(white.bgra, plain.bgra);
        for e in &es[..3] {
            assert_eq!(e.bgra, white.bgra);
        }
    }

    #[test]
    fn unknown_colour_falls_back_to_the_first() {
        let (_d, set) = setup_pointers();
        let (es, _) = entries(&set, Some("nope"), 48);
        let plain = crate::choice::entry(1, &set.files.iter().find(|f| f.0 == "Pointer.cur").unwrap().1, 48, None).unwrap();
        assert_eq!(es[0].bgra, plain.bgra);
        assert_eq!(set.colour(None).unwrap().key, "standard");
        assert_eq!(entries(&set, None, 48).0[0].bgra, plain.bgra);
    }

    #[test]
    fn game_set_has_no_entries() {
        let d = tempfile::tempdir().unwrap();
        assert!(entries(&list(d.path(), &[])[0], None, 48).0.is_empty());
    }

    #[test]
    fn damaged_file_is_a_problem_not_a_crash() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "S/Attack.cur", b"garbage");
        let (es, problems) = entries(&folder_set(d.path()), None, 48);
        assert!(es.is_empty());
        assert!(problems.contains_key(&0xc61bf5c62d2e6dd8)); // public-check:ok
    }

    /// A folder opened so its times can be set: Windows needs backup semantics and write access.
    fn open_dir(p: &Path) -> std::fs::File {
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
            std::fs::OpenOptions::new().write(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(p).unwrap()
        }
        #[cfg(not(windows))]
        {
            std::fs::File::open(p).unwrap()
        }
    }

    #[test]
    fn stamp_changes_when_a_set_folder_changes() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "S/Attack.cur", &file(2, 1));
        let before = stamp(d.path());
        assert!(before.is_some());
        std::thread::sleep(std::time::Duration::from_millis(10));
        put(d.path(), "S/Talk.cur", &file(2, 1));
        let later = before.unwrap() + std::time::Duration::from_secs(5);
        open_dir(&d.path().join("S")).set_modified(later).unwrap();
        assert_ne!(stamp(d.path()), before);
        assert_eq!(stamp(&d.path().join("missing")), None);
    }
}
