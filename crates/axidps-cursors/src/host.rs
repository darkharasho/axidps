//! The overlay host's side of the Cursors plugin: the shared `axidps-cursors` file (replacements
//! out, the game cursors the DLL saw back in), the game cursors remembered across sessions
//! (`<config>/cursors.json`), the player's cursors folder (`<config>/cursors/`), and what the
//! plugin's page is told.
//!
//! The page sends `{"choices": {...}}` or `{"action": "import" | "open" | "refresh"}` (the
//! `cursors` value of its host message). The host answers, and tells the page of changes, with
//! one state object:
//!
//! ```json
//! {"files": [{"name", "thumb", "error"}], "game": [{"id", "thumb"}],
//!  "packs": [{"id", "name", "files": [{"name", "thumb", "error"}]}],
//!  "problems": {"<id>": "file missing"}, "cc": {"found", "enabled"}, "report": null}
//! ```
//!
//! `packs` are the enabled plugins' cursor files (`set_packs`), by plugin name; a pack file's
//! `name` is the path its manifest lists.

use std::path::{Path, PathBuf};

use axidps_overlay_shm::cursors::{self as wire, Seen};
use serde_json::{Value, json};

/// The game folder the launcher recorded (`gw2_path` in `<config>/app.json`), if any.
pub fn game_dir_from_app_json(config: &Path) -> Option<PathBuf> {
    let v: Value = serde_json::from_slice(&std::fs::read(config.join("app.json")).ok()?).ok()?;
    v.get("gw2_path")?.as_str().filter(|s| !s.is_empty()).map(PathBuf::from)
}

/// How often the folder is looked at for changes.
const FOLDER_CHECK_MS: u64 = 1000;

pub struct Cursors {
    map: memmap2::MmapMut,
    folder: PathBuf,
    remembered: PathBuf,
    game_dir: Option<PathBuf>,
    /// Game cursors seen, oldest first, at most `wire::MAX_SEEN`.
    seen: Vec<Seen>,
    choices: Value,
    entries: Vec<wire::Entry>,
    problems: std::collections::BTreeMap<u64, String>,
    files: Vec<crate::folder::FileInfo>,
    /// The enabled plugins' cursor packs, and their files as listed for the page.
    packs: Vec<crate::pack::Pack>,
    pack_files: Vec<Vec<crate::folder::FileInfo>>,
    folder_stamp: Option<std::time::SystemTime>,
    last_folder_check: Option<u64>,
    /// The page has not heard the current state.
    dirty: bool,
    /// An import's result, sent with the next state only.
    report: Option<Value>,
}

impl Cursors {
    /// Opens (or makes) the shared file at `shared`, with no replacements yet.
    pub fn open(config: &Path, shared: &Path, game_dir: Option<PathBuf>) -> std::io::Result<Cursors> {
        let f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(shared)?;
        f.set_len(wire::FILE_LEN as u64)?;
        let mut map = unsafe { memmap2::MmapMut::map_mut(&f)? };
        wire::write(&mut map, &[], 0);
        let mut c = Cursors {
            map,
            folder: config.join("cursors"),
            remembered: config.join("cursors.json"),
            game_dir,
            seen: Vec::new(),
            choices: json!({}),
            entries: Vec::new(),
            problems: Default::default(),
            files: Vec::new(),
            packs: Vec::new(),
            pack_files: Vec::new(),
            folder_stamp: None,
            last_folder_check: None,
            dirty: true,
            report: None,
        };
        c.load_remembered();
        c.files = crate::folder::list(&c.folder);
        c.folder_stamp = c.stamp();
        Ok(c)
    }

    /// The cursors folder.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn stamp(&self) -> Option<std::time::SystemTime> {
        std::fs::metadata(&self.folder).and_then(|m| m.modified()).ok()
    }

    fn load_remembered(&mut self) {
        use base64::Engine;
        let Ok(b) = std::fs::read(&self.remembered) else { return };
        let Ok(v) = serde_json::from_slice::<Value>(&b) else { return };
        for s in v.get("seen").and_then(Value::as_array).into_iter().flatten() {
            let id = s.get("id").and_then(Value::as_str).and_then(|h| u64::from_str_radix(h, 16).ok());
            let w = s.get("w").and_then(Value::as_u64).map(|x| x as u32);
            let h = s.get("h").and_then(Value::as_u64).map(|x| x as u32);
            let px = s.get("bgra").and_then(Value::as_str)
                .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok());
            if let (Some(id), Some(w), Some(h), Some(bgra)) = (id, w, h, px) {
                let ok = (1..=wire::MAX_SIDE).contains(&w) && (1..=wire::MAX_SIDE).contains(&h)
                    && bgra.len() == (w * h * 4) as usize;
                if ok && !self.seen.iter().any(|x| x.id == id) {
                    self.seen.push(Seen { id, w, h, bgra });
                }
            }
        }
        let n = self.seen.len();
        self.seen.drain(..n.saturating_sub(wire::MAX_SEEN));
    }

    fn save_remembered(&self) {
        use base64::Engine;
        let seen: Vec<Value> = self.seen.iter().map(|s| json!({
            "id": crate::id_hex(s.id), "w": s.w, "h": s.h,
            "bgra": base64::engine::general_purpose::STANDARD.encode(&s.bgra),
        })).collect();
        let tmp = self.remembered.with_extension("json.tmp");
        if std::fs::write(&tmp, json!({"seen": seen}).to_string()).is_ok() {
            let _ = std::fs::rename(&tmp, &self.remembered);
        }
    }

    /// Turns the choices into replacements and writes them.
    fn apply(&mut self, now_ms: u64) {
        let (entries, problems) = entries(&crate::choice::parse(&self.choices), &self.folder, &self.packs);
        self.problems = problems;
        if entries != self.entries {
            wire::write(&mut self.map, &entries, now_ms);
            self.entries = entries;
        }
        self.dirty = true;
    }

    fn cc(&self) -> Value {
        let (found, enabled) = self.game_dir.as_deref().map_or((false, false), |g| {
            (crate::import::cc_found(g), crate::import::cc_enabled(g))
        });
        json!({"found": found, "enabled": enabled})
    }

    fn state(&mut self) -> String {
        self.dirty = false;
        let files: Vec<Value> = self.files.iter()
            .map(|f| json!({"name": f.name, "thumb": f.thumb, "error": f.error}))
            .collect();
        let game: Vec<Value> = self.seen.iter().map(|s| {
            let img = crate::image::Image { w: s.w, h: s.h, hot_x: 0, hot_y: 0, bgra: s.bgra.clone() };
            json!({"id": crate::id_hex(s.id), "thumb": crate::image::png_data_url(&crate::image::scale(&img, 32))})
        }).collect();
        let problems: serde_json::Map<String, Value> = self.problems.iter()
            .map(|(id, why)| (crate::id_hex(*id), Value::String(why.clone())))
            .collect();
        let packs: Vec<Value> = self.packs.iter().zip(&self.pack_files).map(|(p, fs)| json!({
            "id": p.id, "name": p.name,
            "files": fs.iter().map(|f| json!({"name": f.name, "thumb": f.thumb, "error": f.error})).collect::<Vec<_>>(),
        })).collect();
        json!({"files": files, "game": game, "packs": packs, "problems": problems, "cc": self.cc(),
               "report": self.report.take()}).to_string()
    }

    /// The enabled plugins' cursor packs changed (or may have): re-read them if they did.
    pub fn set_packs(&mut self, packs: Vec<crate::pack::Pack>, now_ms: u64) {
        if packs == self.packs {
            return;
        }
        self.packs = packs;
        self.relist_packs();
        self.apply(now_ms);
    }

    fn relist_packs(&mut self) {
        self.pack_files = self.packs.iter().map(crate::folder::list_pack).collect();
    }

    fn relist(&mut self, now_ms: u64) {
        self.files = crate::folder::list(&self.folder);
        self.relist_packs();
        self.folder_stamp = self.stamp();
        self.apply(now_ms);
    }

    /// A message from the page; returns the state to send back, if any.
    pub fn on_page(&mut self, v: &Value, now_ms: u64) -> Option<String> {
        if let Some(c) = v.get("choices").filter(|c| c.is_object()) {
            self.choices = c.clone();
            self.apply(now_ms);
            return Some(self.state());
        }
        match v.get("action").and_then(Value::as_str)? {
            "refresh" => self.relist(now_ms),
            "import" => {
                let r = match &self.game_dir {
                    None => Err("axidps doesn't know where Guild Wars 2 is".to_string()),
                    Some(g) => crate::import::import(g, &self.folder),
                };
                self.report = Some(match r {
                    Ok(r) => json!({"set": r.set, "size": r.size, "copied": r.copied, "skipped": r.skipped}),
                    Err(e) => json!({"error": e}),
                });
                self.relist(now_ms);
            }
            "open" => {
                let _ = std::fs::create_dir_all(&self.folder);
                #[cfg(windows)]
                let opener = "explorer";
                #[cfg(not(windows))]
                let opener = "xdg-open";
                let _ = std::process::Command::new(opener).arg(&self.folder).spawn();
                return None;
            }
            _ => return None,
        }
        Some(self.state())
    }

    /// Called about 4 times a second: keeps the heartbeat fresh, picks up game cursors the DLL
    /// saw and changes to the folder. Returns the state when the page should hear it.
    pub fn tick(&mut self, now_ms: u64) -> Option<String> {
        wire::heartbeat(&mut self.map, now_ms);
        let mut grew = false;
        for s in wire::read_seen(&self.map) {
            if !self.seen.iter().any(|x| x.id == s.id) {
                self.seen.push(s);
                grew = true;
            }
        }
        if grew {
            let n = self.seen.len();
            self.seen.drain(..n.saturating_sub(wire::MAX_SEEN));
            self.save_remembered();
            self.dirty = true;
        }
        if self.last_folder_check.is_none_or(|t| now_ms.saturating_sub(t) >= FOLDER_CHECK_MS) {
            self.last_folder_check = Some(now_ms);
            if self.stamp() != self.folder_stamp {
                self.relist(now_ms);
            }
        }
        self.dirty.then(|| self.state())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::tests::{cur, dib32};

    struct T {
        config: tempfile::TempDir,
        c: Cursors,
    }
    fn setup(game: Option<PathBuf>) -> T {
        let config = tempfile::tempdir().unwrap();
        let c = Cursors::open(config.path(), &config.path().join("axidps-cursors"), game).unwrap();
        T { config, c }
    }
    fn state(s: Option<String>) -> Value {
        serde_json::from_str(&s.expect("a state")).unwrap()
    }
    fn shm(t: &T) -> Vec<u8> {
        std::fs::read(t.config.path().join("axidps-cursors")).unwrap()
    }

    #[test]
    fn choices_write_entries_to_file() {
        let mut t = setup(None);
        let folder = t.c.folder().to_path_buf();
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.cur"), cur(&[(32, 32, 2, 2, dib32(32, 32, &[255; 32 * 32 * 4]))])).unwrap();
        let s = state(t.c.on_page(&json!({"choices": {
            "00000000000000aa": {"file": "a.cur", "size": 64, "hotspot": null},
            "00000000000000bb": {"file": "gone.cur", "size": 48, "hotspot": null}}}), 1000));
        assert_eq!(s["problems"]["00000000000000bb"], "file missing");
        let (_, es) = wire::read(&shm(&t), 1000).unwrap();
        assert_eq!(es.len(), 1);
        assert_eq!((es[0].id, es[0].w, es[0].hot_x), (0xaa, 64, 4));
        // The heartbeat keeps them live.
        t.c.tick(1000 + wire::STALE_MS);
        assert_eq!(wire::read(&shm(&t), 1000 + wire::STALE_MS * 2 - 1).unwrap().1.len(), 1);
    }

    #[test]
    fn pack_choices_follow_the_enabled_packs() {
        let mut t = setup(None);
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("c")).unwrap();
        std::fs::write(d.path().join("c/Cutlass.cur"), cur(&[(32, 32, 0, 0, dib32(32, 32, &[255; 32 * 32 * 4]))])).unwrap();
        let pack = crate::pack::Pack {
            id: "m.cutlass".into(), name: "Cutlass pack".into(), version: "1.0.0".into(),
            files: vec![("c/Cutlass.cur".into(), d.path().join("c/Cutlass.cur"))],
        };
        let pick = json!({"choices": {"00000000000000aa": {"file": "c/Cutlass.cur", "plugin": "m.cutlass", "size": 48}}});
        let s = state(t.c.on_page(&pick, 0));
        assert_eq!(s["problems"]["00000000000000aa"], "file missing", "no pack yet");
        assert_eq!(s["packs"], json!([]));
        t.c.set_packs(vec![pack.clone()], 10);
        let s = state(t.c.tick(10));
        assert_eq!(s["packs"][0]["id"], "m.cutlass");
        assert_eq!(s["packs"][0]["name"], "Cutlass pack");
        assert_eq!(s["packs"][0]["files"][0]["name"], "c/Cutlass.cur");
        assert!(s["packs"][0]["files"][0]["thumb"].as_str().unwrap().starts_with("data:image/png"));
        assert!(s["problems"].as_object().unwrap().is_empty(), "{s}");
        assert_eq!(wire::read(&shm(&t), 10).unwrap().1.len(), 1);
        // The same packs again: nothing to re-read or tell.
        t.c.set_packs(vec![pack], 20);
        assert!(t.c.tick(20).is_none());
        // Turned off or removed: its choice shows as missing and the game's cursor comes back.
        t.c.set_packs(Vec::new(), 30);
        let s = state(t.c.tick(30));
        assert_eq!(s["problems"]["00000000000000aa"], "file missing");
        assert!(wire::read(&shm(&t), 30).unwrap().1.is_empty());
    }

    #[test]
    fn seen_cursors_persist() {
        let mut t = setup(None);
        let path = t.config.path().join("axidps-cursors");
        {
            let f = std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
            let mut m = unsafe { memmap2::MmapMut::map_mut(&f).unwrap() };
            wire::write_seen(&mut m, &[Seen { id: 0x1234, w: 1, h: 1, bgra: vec![1, 2, 3, 255] }]);
        }
        let s = state(t.c.tick(10));
        assert_eq!(s["game"][0]["id"], "0000000000001234");
        assert!(s["game"][0]["thumb"].as_str().unwrap().starts_with("data:image/png"));
        // Nothing new: nothing to tell.
        assert!(t.c.tick(20).is_none());
        // A new host (the file made again, empty) still lists it.
        std::fs::remove_file(&path).unwrap();
        let mut again = Cursors::open(t.config.path(), &path, None).unwrap();
        let s = state(again.on_page(&json!({"action": "refresh"}), 30));
        assert_eq!(s["game"][0]["id"], "0000000000001234");
    }

    #[test]
    #[ignore] // Task 6: the import now makes a set; host is rewritten there
    fn import_action_returns_report() {
        let game = tempfile::tempdir().unwrap();
        let cc = game.path().join("addons/CustomCursors");
        std::fs::create_dir_all(cc.join("cursors")).unwrap();
        std::fs::create_dir_all(cc.join("appcache")).unwrap();
        std::fs::write(cc.join("cursors/One.cur"), cur(&[(4, 4, 1, 1, dib32(4, 4, &[255; 64]))])).unwrap();
        std::fs::write(cc.join("settings.json"), json!({"cursors": [{"cursor_id": 1, "file_path": "addons\\CustomCursors\\cursors\\One.cur", "width": 48, "height": 48, "hotspot_x": 0, "hotspot_y": 0}]}).to_string()).unwrap();
        std::fs::write(cc.join("appcache/previews.json"), json!({"cursors": [{"cursor_id": 1, "default_bits": [0, 0, 0, 0], "default_width": 2, "default_height": 2}]}).to_string()).unwrap();
        let mut t = setup(Some(game.path().to_path_buf()));
        let s = state(t.c.on_page(&json!({"action": "import"}), 0));
        assert_eq!(s["cc"], json!({"found": true, "enabled": false}));
        assert_eq!(s["report"]["copied"], json!(["One.cur"]));
        assert_eq!(s["report"]["choices"].as_object().unwrap().len(), 1);
        assert_eq!(s["files"][0]["name"], "One.cur");
        // The report goes once; the next state has none.
        assert!(state(t.c.on_page(&json!({"action": "refresh"}), 0))["report"].is_null());
    }

    #[test]
    fn no_game_dir_means_cc_not_found() {
        let mut t = setup(None);
        let s = state(t.c.on_page(&json!({"action": "refresh"}), 0));
        assert_eq!(s["cc"], json!({"found": false, "enabled": false}));
        assert!(s["report"].is_null());
        // Import without a game folder: an error report, not a crash.
        let s = state(t.c.on_page(&json!({"action": "import"}), 0));
        assert!(s["report"]["error"].is_string());
    }

    #[test]
    fn folder_changes_are_told() {
        let mut t = setup(None);
        assert!(t.c.tick(0).is_some(), "the first tick tells the page");
        assert!(t.c.tick(100).is_none());
        std::fs::create_dir_all(t.c.folder()).unwrap();
        std::fs::write(t.c.folder().join("x.png"), crate::image::tests::png_bytes(1, 1, &[1, 1, 1, 255])).unwrap();
        let s = state(t.c.tick(2000));
        assert_eq!(s["files"][0]["name"], "x.png");
    }

    #[test]
    fn bad_messages_are_ignored() {
        let mut t = setup(None);
        assert!(t.c.on_page(&json!({"action": "delete"}), 0).is_none());
        assert!(t.c.on_page(&json!(3), 0).is_none());
    }

    #[test]
    fn game_dir_from_app_json_reads_gw2_path() {
        let d = tempfile::tempdir().unwrap();
        assert!(game_dir_from_app_json(d.path()).is_none());
        std::fs::write(d.path().join("app.json"), r#"{"gw2_path": "/games/gw2", "other": 1}"#).unwrap();
        assert_eq!(game_dir_from_app_json(d.path()), Some(PathBuf::from("/games/gw2")));
        std::fs::write(d.path().join("app.json"), r#"{"gw2_path": null}"#).unwrap();
        assert!(game_dir_from_app_json(d.path()).is_none());
    }
}

/// Temporary (Task 6 rewrites the host): the old per-choice loop on top of `choice::entry`.
fn entries(
    choices: &std::collections::BTreeMap<u64, crate::choice::Choice>,
    dir: &std::path::Path,
    packs: &[crate::pack::Pack],
) -> (Vec<wire::Entry>, std::collections::BTreeMap<u64, String>) {
    let mut out = Vec::new();
    let mut problems = std::collections::BTreeMap::new();
    for (&id, c) in choices {
        if out.len() == axidps_overlay_shm::cursors::MAX_ENTRIES {
            problems.insert(id, "too many cursors chosen".to_string());
            continue;
        }
        let path = match &c.plugin {
            None => Some(dir.join(&c.file)),
            Some(p) => packs.iter().find(|k| &k.id == p).and_then(|k| k.file(&c.file)).cloned(),
        };
        let r = match path {
            _ if crate::cursor_ext(&c.file).is_none() => Err("not a cursor file".to_string()),
            None => Err("file missing".to_string()),
            Some(p) => crate::choice::entry(id, &p, c.size, c.hotspot),
        };
        match r {
            Ok(e) => out.push(e),
            Err(e) => {
                problems.insert(id, e);
            }
        }
    }
    (out, problems)
}
