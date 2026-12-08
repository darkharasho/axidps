//! The overlay host's side of the Cursors plugin: the shared `axidps-cursors` file (replacements
//! out, the game cursors the DLL saw back in), the game cursors remembered across sessions
//! (`<config>/cursors.json`), the player's cursors folder (`<config>/cursors/`, one set per
//! subfolder), and what the plugin's page is told.
//!
//! The page sends (the `cursors` value of its host message):
//!
//! - `{"pick": {"set": "<id>", "colour": "<key>" | null, "size": 48}}`: applied straight away.
//!   The host doesn't keep it; the page sends it again on load.
//! - `{"migrate": {<old per-id choices>}}`: makes (or finds) the set they become, reported as
//!   `{"migrated": {"set", "colour", "size"}}`. Nothing is picked; the page picks it.
//! - `{"action": "import" | "open" | "refresh"}`. Import reports
//!   `{"imported": {"set", "size", "copied", "skipped"}}`; open opens the cursors folder.
//!
//! main.rs calls [`Cursors::add_folder`] for "Add your own" (`{"added": "folder:<name>"}`), or
//! [`Cursors::add_cancelled`] when no folder was picked (`{"cancelled": "add"}`).
//! Failed reports are `{"error": "..."}`. The host answers, and tells the page of changes, with
//! one state object:
//!
//! ```json
//! {"sets": [{"id", "name", "kind": "game"|"pack"|"folder", "covers": 24, "pointerOnly": false,
//!            "colours": 6, "card": ["<thumb>", "<thumb>", "<thumb>"]}],
//!  "chosen": {"id", "colours": [{"key", "label", "thumb"}], "colour": "<key>"|null,
//!             "cursors": [{"name", "thumb", "own": true}]} | null,
//!  "game": ["<thumb>" | null, ...24],
//!  "problems": {"<name>": "file missing"}, "cc": {"found", "enabled"}, "report": null}
//! ```
//!
//! `card` is the set's Pointer (default colour), Attack and Talk at 32 px; `chosen.cursors` all
//! 24 names at 64 px. Where a set has no file the game's own picture (`game`, 32 px, from the
//! seen cursors) is used, or null when that cursor hasn't been seen. `chosen` is null when the
//! picked set doesn't exist (its pack is off, its folder gone): nothing is replaced then, and the
//! pick comes back into force when the set does.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use axidps_overlay_shm::cursors::{self as wire, Seen};
use serde_json::{Value, json};

use crate::names::{NAMES, TABLE};
use crate::sets::{self, Kind, Set};

/// The game folder the launcher recorded (`gw2_path` in `<config>/app.json`), if any.
pub fn game_dir_from_app_json(config: &Path) -> Option<PathBuf> {
    let v: Value = serde_json::from_slice(&std::fs::read(config.join("app.json")).ok()?).ok()?;
    v.get("gw2_path")?.as_str().filter(|s| !s.is_empty()).map(PathBuf::from)
}

/// How often the folder is looked at for changes.
const FOLDER_CHECK_MS: u64 = 1000;
/// How often Custom Cursors is looked for (its setup, and whether Nexus loads it).
const CC_CHECK_MS: u64 = 5000;
/// A Try it preview ends this long after the page last asked for it (the page asks again while
/// the mouse stays on a spot), so a page that goes away can't leave it on.
const PREVIEW_MS: u64 = 1500;
/// Thumb sides: cards, colours and the game's pictures; the chosen set's 24 cursors.
const SMALL: u32 = 32;
const LARGE: u32 = 64;
/// The names a card shows: Pointer, Attack, Talk.
const CARD: [usize; 3] = [0, 1, 3];

/// The page's pick: set id, pointer colour, size.
type Pick = (String, Option<String>, u32);

pub struct Cursors {
    map: memmap2::MmapMut,
    folder: PathBuf,
    remembered: PathBuf,
    game_dir: Option<PathBuf>,
    /// Game cursors seen, oldest first, at most `wire::MAX_SEEN`.
    seen: Vec<Seen>,
    /// Per name, the 32 px picture of the first `TABLE` id for it that's been seen.
    game: Vec<Option<String>>,
    pick: Option<Pick>,
    /// The pick's replacements.
    entries: Vec<wire::Entry>,
    /// What the file holds: `entries`, or a Try it preview's while one is on.
    written: Vec<wire::Entry>,
    /// Try it: every game cursor shows this name's cursor until the time (ms), so the real
    /// cursor over the page is the one being tried. Its replacements, when there's a picture.
    preview: Option<(usize, u64, Option<Vec<wire::Entry>>)>,
    /// Why a name's file couldn't be used, by name.
    problems: BTreeMap<String, String>,
    /// The enabled plugins' cursor packs.
    packs: Vec<crate::pack::Pack>,
    sets: Vec<Set>,
    /// Thumbs by (set id, file, side); None when the file can't be shown. Cleared on relist.
    thumbs: HashMap<(String, PathBuf, u32), Option<String>>,
    folder_stamp: Option<SystemTime>,
    last_folder_check: Option<u64>,
    /// Game cursor ids not in `TABLE` already logged this session.
    logged_unknown: HashSet<u64>,
    /// The page has not heard the current state.
    dirty: bool,
    /// An action's result, sent with the next state only.
    report: Option<Value>,
    /// `{"found", "enabled"}` for Custom Cursors, checked every `CC_CHECK_MS`.
    cc: Value,
    last_cc_check: Option<u64>,
    /// The chain-loaded loader as last read (path, modified, length) and whether it is Nexus.
    chain: Option<(PathBuf, Option<SystemTime>, u64, bool)>,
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
            game: vec![None; NAMES.len()],
            pick: None,
            entries: Vec::new(),
            written: Vec::new(),
            preview: None,
            problems: BTreeMap::new(),
            packs: Vec::new(),
            sets: Vec::new(),
            thumbs: HashMap::new(),
            folder_stamp: None,
            last_folder_check: None,
            logged_unknown: HashSet::new(),
            dirty: true,
            report: None,
            cc: json!({"found": false, "enabled": false}),
            last_cc_check: None,
            chain: None,
        };
        c.cc = c.check_cc();
        c.load_remembered();
        c.game_pictures();
        c.sets = sets::list(&c.folder, &c.packs);
        c.folder_stamp = sets::stamp(&c.folder);
        Ok(c)
    }

    /// The cursors folder.
    pub fn folder(&self) -> &Path {
        &self.folder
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

    /// Rebuilds `game` from the seen cursors.
    fn game_pictures(&mut self) {
        self.game = (0..NAMES.len()).map(|n| {
            let s = TABLE.iter().filter(|t| t.1 == n).find_map(|t| self.seen.iter().find(|s| s.id == t.0))?;
            let img = crate::image::Image { w: s.w, h: s.h, hot_x: 0, hot_y: 0, bgra: s.bgra.clone() };
            Some(crate::image::png_data_url(&crate::image::scale(&img, SMALL)))
        }).collect();
    }

    /// The picked set, if it exists now.
    fn picked(&self) -> Option<(&Set, Option<&str>, u32)> {
        let (id, colour, size) = self.pick.as_ref()?;
        let set = self.sets.iter().find(|s| &s.id == id)?;
        Some((set, colour.as_deref(), *size))
    }

    /// Turns the pick into replacements and writes them when they changed.
    fn apply(&mut self, now_ms: u64) {
        let (entries, problems) = match self.picked() {
            Some((set, colour, size)) => sets::entries(set, colour, size),
            None => (Vec::new(), BTreeMap::new()),
        };
        self.problems = problems.into_iter()
            .filter_map(|(id, why)| Some((crate::names::name_of(id)?.to_string(), why)))
            .collect();
        self.entries = entries;
        if let Some(n) = self.preview.as_ref().map(|p| p.0) {
            let e = self.preview_entries(n);
            if let Some(p) = self.preview.as_mut() {
                p.2 = e;
            }
        }
        self.flush(now_ms);
        self.dirty = true;
    }

    /// Writes the replacements that should show now, when they differ from the file's.
    fn flush(&mut self, now_ms: u64) {
        let want = match &self.preview {
            Some((_, _, Some(e))) => e.clone(),
            _ => self.entries.clone(),
        };
        if want != self.written {
            wire::write(&mut self.map, &want, now_ms);
            self.written = want;
        }
    }

    /// Every game cursor as name `n` of the picked set at its size, or as the game's own picture
    /// of it (hotspot top left) when the set has none. None without a picture.
    fn preview_entries(&self, n: usize) -> Option<Vec<wire::Entry>> {
        let from_set = self.picked().and_then(|(set, colour, size)| {
            sets::file_for(set, colour, n).and_then(|f| crate::choice::entry(0, &f.1, size, None).ok())
        });
        let base = from_set.or_else(|| {
            self.seen.iter()
                .find(|s| crate::names::TABLE.iter().any(|&(id, m)| m == n && id == s.id))
                .map(|s| wire::Entry { id: 0, w: s.w, h: s.h, hot_x: 0, hot_y: 0, bgra: s.bgra.clone() })
        })?;
        Some(crate::names::TABLE.iter().map(|&(id, _)| wire::Entry { id, ..base.clone() }).collect())
    }

    /// Custom Cursors: a setup to import (`found`) and running in the game (`enabled`). The
    /// loader is read again only when its file changes.
    fn check_cc(&mut self) -> Value {
        let Some(g) = self.game_dir.clone() else { return json!({"found": false, "enabled": false}) };
        let chain = crate::import::chain_dll(&g).map(|p| {
            let m = std::fs::metadata(&p).ok();
            let key = (m.as_ref().and_then(|m| m.modified().ok()), m.as_ref().map_or(0, |m| m.len()));
            match &self.chain {
                Some((cp, t, l, n)) if *cp == p && (*t, *l) == key => *n,
                _ => {
                    let n = std::fs::read(&p).is_ok_and(|b| axidps_protocol::addons::is_nexus(&b));
                    self.chain = Some((p, key.0, key.1, n));
                    n
                }
            }
        });
        json!({"found": crate::import::cc_found(&g), "enabled": crate::import::cc_running(&g, chain.unwrap_or(false))})
    }

    /// The thumb of `file` in set `set_id` at `side`, from the cache when it can be.
    fn thumb(&mut self, set_id: &str, file: &Path, side: u32) -> Option<String> {
        self.thumbs
            .entry((set_id.to_string(), file.to_path_buf(), side))
            .or_insert_with(|| crate::folder::thumb(file, side).ok())
            .clone()
    }

    /// The picture for name `n` of set `i` (its own file, else the game's) and whether it's the set's.
    fn picture(&mut self, i: usize, colour: Option<&str>, n: usize, side: u32) -> (Option<String>, bool) {
        let set = &self.sets[i];
        match sets::file_for(set, colour, n).map(|f| f.1.clone()) {
            Some(path) => {
                let id = set.id.clone();
                (self.thumb(&id, &path, side), true)
            }
            None => (self.game[n].clone(), false),
        }
    }

    fn state(&mut self) -> String {
        self.dirty = false;
        let mut sets = Vec::with_capacity(self.sets.len());
        for i in 0..self.sets.len() {
            let card: Vec<Option<String>> = CARD.iter().map(|&n| self.picture(i, None, n, SMALL).0).collect();
            let s = &self.sets[i];
            let kind = match s.kind {
                Kind::Game => "game",
                Kind::Pack => "pack",
                Kind::Folder => "folder",
            };
            sets.push(json!({"id": s.id, "name": s.name, "kind": kind, "covers": s.read.covers(),
                             "pointerOnly": s.read.pointer_only, "colours": s.read.colours.len(), "card": card}));
        }
        let chosen = self.chosen();
        json!({"sets": sets, "chosen": chosen, "game": self.game, "problems": self.problems,
               "cc": self.cc.clone(), "report": self.report.take()}).to_string()
    }

    /// The picked set as the page shows it, or null when it doesn't exist.
    fn chosen(&mut self) -> Value {
        let Some((id, colour)) = self.pick.as_ref().map(|p| (p.0.clone(), p.1.clone())) else { return Value::Null };
        let Some(i) = self.sets.iter().position(|s| s.id == id) else { return Value::Null };
        let colours: Vec<(String, String, PathBuf)> = self.sets[i].read.colours.iter()
            .filter_map(|c| Some((c.key.clone(), c.label.clone(), self.sets[i].files.get(c.file)?.1.clone())))
            .collect();
        let colours: Vec<Value> = colours.into_iter()
            .map(|(key, label, path)| json!({"key": key, "label": label, "thumb": self.thumb(&id, &path, SMALL)}))
            .collect();
        let key = self.sets[i].colour(colour.as_deref()).map(|c| c.key.clone());
        let cursors: Vec<Value> = (0..NAMES.len()).map(|n| {
            let (thumb, own) = self.picture(i, key.as_deref(), n, LARGE);
            json!({"name": NAMES[n], "thumb": thumb, "own": own})
        }).collect();
        json!({"id": id, "colours": colours, "colour": key, "cursors": cursors})
    }

    /// The enabled plugins' cursor packs changed (or may have): re-read them if they did.
    pub fn set_packs(&mut self, packs: Vec<crate::pack::Pack>, now_ms: u64) {
        if packs == self.packs {
            return;
        }
        self.packs = packs;
        self.relist(now_ms);
    }

    fn relist(&mut self, now_ms: u64) {
        self.sets = sets::list(&self.folder, &self.packs);
        self.thumbs.clear();
        self.folder_stamp = sets::stamp(&self.folder);
        self.apply(now_ms);
    }

    /// Copies the cursor files in `src` into a new set folder ("Add your own") and returns the
    /// state, with `{"added": "folder:<name>"}` or `{"error": ...}` as its report.
    pub fn add_folder(&mut self, src: &Path, now_ms: u64) -> String {
        let r = std::fs::create_dir_all(&self.folder)
            .map_err(|e| e.to_string())
            .and_then(|_| crate::folder::add_folder(src, &self.folder));
        self.report = Some(match r {
            Ok(name) => json!({"added": format!("folder:{name}")}),
            Err(e) => json!({"error": e}),
        });
        self.relist(now_ms);
        self.state()
    }

    /// "Add your own" ended without a folder (the picker was closed, or couldn't open): the state,
    /// with `{"cancelled": "add"}` as its report so the page stops waiting.
    pub fn add_cancelled(&mut self) -> String {
        self.report = Some(json!({"cancelled": "add"}));
        self.state()
    }

    /// A message from the page; returns the state to send back, if any.
    pub fn on_page(&mut self, v: &Value, now_ms: u64) -> Option<String> {
        if let Some(p) = v.get("pick").filter(|p| p.is_object()) {
            let set = p.get("set").and_then(Value::as_str)?.to_string();
            let colour = p.get("colour").and_then(Value::as_str).map(str::to_string);
            let size = p.get("size").and_then(Value::as_u64).map(|s| s as u32)
                .filter(|s| crate::SIZES.contains(s))
                .unwrap_or(crate::DEFAULT_SIZE);
            self.pick = Some((set, colour, size));
            // A set made since the last look (a folder just added) is found straight away.
            if sets::stamp(&self.folder) != self.folder_stamp {
                self.relist(now_ms);
            } else {
                self.apply(now_ms);
            }
            return Some(self.state());
        }
        if let Some(p) = v.get("preview") {
            // Try it: on while the mouse is on a spot, off when it leaves. Nothing to tell the page.
            let n = p.as_str().and_then(|name| NAMES.iter().position(|x| *x == name));
            self.preview = match n {
                Some(n) if self.preview.as_ref().is_some_and(|q| q.0 == n) => {
                    self.preview.take().map(|(n, _, e)| (n, now_ms + PREVIEW_MS, e))
                }
                Some(n) => Some((n, now_ms + PREVIEW_MS, self.preview_entries(n))),
                None => None,
            };
            self.flush(now_ms);
            return None;
        }
        if let Some(r) = v.get("rename").filter(|r| r.is_object()) {
            let from = r.get("set").and_then(Value::as_str)?.strip_prefix("folder:")?.to_string();
            let to = r.get("name").and_then(Value::as_str)?;
            self.report = Some(match crate::folder::rename_set(&self.folder, &from, to) {
                Ok(name) => {
                    let (old, new) = (format!("folder:{from}"), format!("folder:{name}"));
                    if let Some(p) = self.pick.as_mut().filter(|p| p.0 == old) {
                        p.0 = new.clone();
                    }
                    json!({"renamed": {"from": old, "to": new}})
                }
                Err(e) => json!({"error": e}),
            });
            self.relist(now_ms);
            return Some(self.state());
        }
        if let Some(old) = v.get("migrate").filter(|c| c.is_object()) {
            self.report = Some(match crate::migrate::migrate(old, &self.sets, &self.folder) {
                Ok(m) => json!({"migrated": {"set": m.set, "colour": m.colour, "size": m.size}}),
                Err(e) => json!({"error": e}),
            });
            self.relist(now_ms);
            return Some(self.state());
        }
        match v.get("action").and_then(Value::as_str)? {
            "refresh" => self.relist(now_ms),
            "import" => {
                let r = match &self.game_dir {
                    None => Err("AxiDPS doesn't know where Guild Wars 2 is".to_string()),
                    Some(g) => crate::import::import(g, &self.folder),
                };
                self.report = Some(match r {
                    Ok(r) => json!({"imported": {"set": r.set, "size": r.size, "copied": r.copied, "skipped": r.skipped}}),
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
        if self.preview.as_ref().is_some_and(|p| now_ms >= p.1) {
            self.preview = None;
            self.flush(now_ms);
        }
        let mut grew = false;
        for s in wire::read_seen(&self.map) {
            if crate::names::name_of(s.id).is_none() && self.logged_unknown.insert(s.id) {
                println!("cursors: unknown game cursor {:016x}", s.id);
            }
            if !self.seen.iter().any(|x| x.id == s.id) {
                self.seen.push(s);
                grew = true;
            }
        }
        if grew {
            let n = self.seen.len();
            self.seen.drain(..n.saturating_sub(wire::MAX_SEEN));
            self.save_remembered();
            self.game_pictures();
            self.dirty = true;
        }
        if self.last_folder_check.is_none_or(|t| now_ms.saturating_sub(t) >= FOLDER_CHECK_MS) {
            self.last_folder_check = Some(now_ms);
            if sets::stamp(&self.folder) != self.folder_stamp {
                self.relist(now_ms);
            }
        }
        if self.last_cc_check.is_none_or(|t| now_ms.saturating_sub(t) >= CC_CHECK_MS) {
            self.last_cc_check = Some(now_ms);
            let cc = self.check_cc();
            if cc != self.cc {
                self.cc = cc;
                self.dirty = true;
            }
        }
        self.dirty.then(|| self.state())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::tests::{cur, dib32};

    const POINTER: u64 = 0x64ee0a1310ad472b; // public-check:ok
    const ATTACK: u64 = 0xc61bf5c62d2e6dd8; // public-check:ok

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
    fn file(w: u32, shade: u8) -> Vec<u8> {
        cur(&[(w, w, 2, 2, dib32(w, w, &vec![shade; (w * w * 4) as usize]))])
    }
    fn put(dir: &Path, rel: &str, bytes: &[u8]) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }
    fn is_thumb(v: &Value) -> bool {
        v.as_str().is_some_and(|s| s.starts_with("data:image/png;base64,"))
    }
    fn ids(s: &Value) -> Vec<String> {
        s["sets"].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap().to_string()).collect()
    }
    fn write_seen(t: &T, seen: &[Seen]) {
        let f = std::fs::OpenOptions::new().read(true).write(true).open(t.config.path().join("axidps-cursors")).unwrap();
        let mut m = unsafe { memmap2::MmapMut::map_mut(&f).unwrap() };
        wire::write_seen(&mut m, seen);
    }

    #[test]
    fn pick_writes_entries_for_every_id_of_the_set() {
        let mut t = setup(None);
        put(t.c.folder(), "Mine/Attack.cur", &file(32, 255));
        let s = state(t.c.on_page(&json!({"pick": {"set": "folder:Mine", "colour": null, "size": 64}}), 1000));
        let (_, es) = wire::read(&shm(&t), 1000).unwrap();
        assert_eq!(es.iter().map(|e| e.id).collect::<Vec<_>>(), [ATTACK]);
        assert_eq!((es[0].w, es[0].h, es[0].hot_x), (64, 64, 4));
        assert_eq!(s["chosen"]["id"], "folder:Mine");
        assert_eq!(s["chosen"]["colour"], Value::Null);
        assert_eq!(s["chosen"]["colours"], json!([]));
        let cs = s["chosen"]["cursors"].as_array().unwrap();
        assert_eq!(cs.len(), 24);
        assert_eq!(cs[1]["name"], "Attack");
        assert_eq!(cs[1]["own"], true);
        assert!(is_thumb(&cs[1]["thumb"]));
        assert_eq!(cs[2]["name"], "Interact");
        assert_eq!(cs[2]["own"], false);
        assert_eq!(cs[2]["thumb"], Value::Null, "unseen game cursor");
        assert!(s["problems"].as_object().unwrap().is_empty(), "{s}");
        // The heartbeat keeps them live.
        t.c.tick(1000 + wire::STALE_MS);
        assert_eq!(wire::read(&shm(&t), 1000 + wire::STALE_MS * 2 - 1).unwrap().1.len(), 1);
        // A damaged file is a problem by name; Game's own takes everything away.
        put(t.c.folder(), "Mine/Talk.cur", b"garbage");
        let s = state(t.c.on_page(&json!({"action": "refresh"}), 2000));
        assert!(s["problems"]["Talk"].is_string(), "{s}");
        let s = state(t.c.on_page(&json!({"pick": {"set": "game", "colour": null, "size": 48}}), 3000));
        assert_eq!(s["chosen"]["id"], "game");
        assert!(s["chosen"]["cursors"].as_array().unwrap().iter().all(|c| c["own"] == false));
        assert!(wire::read(&shm(&t), 3000).unwrap().1.is_empty());
    }

    #[test]
    fn try_it_preview_shows_one_cursor_everywhere_then_ends() {
        let mut t = setup(None);
        put(t.c.folder(), "Mine/Attack.cur", &file(32, 255));
        t.c.on_page(&json!({"pick": {"set": "folder:Mine", "colour": null, "size": 64}}), 1000);
        assert!(t.c.on_page(&json!({"preview": "Attack"}), 1000).is_none(), "nothing to tell the page");
        let (_, es) = wire::read(&shm(&t), 1000).unwrap();
        assert_eq!(es.len(), TABLE.len(), "every game cursor shows Attack");
        assert!(es.iter().any(|e| e.id == POINTER) && es.iter().all(|e| (e.w, e.hot_x) == (64, 4)));
        // Asked again while the mouse stays: still on past the first deadline.
        t.c.on_page(&json!({"preview": "Attack"}), 1000 + PREVIEW_MS - 1);
        t.c.tick(1000 + PREVIEW_MS + 10);
        assert_eq!(wire::read(&shm(&t), 1000 + PREVIEW_MS + 10).unwrap().1.len(), TABLE.len());
        // Not asked again: it ends by itself, and the set's own replacements are back.
        t.c.tick(1000 + 2 * PREVIEW_MS);
        assert_eq!(wire::read(&shm(&t), 1000 + 2 * PREVIEW_MS).unwrap().1.iter().map(|e| e.id).collect::<Vec<_>>(), [ATTACK]);
        // Leaving ends it at once; a name with no picture (unseen, not in the set) changes nothing.
        t.c.on_page(&json!({"preview": "Attack"}), 5000);
        t.c.on_page(&json!({"preview": null}), 5001);
        assert_eq!(wire::read(&shm(&t), 5001).unwrap().1.len(), 1);
        t.c.on_page(&json!({"preview": "Talk"}), 5002);
        assert_eq!(wire::read(&shm(&t), 5002).unwrap().1.len(), 1);
        t.c.on_page(&json!({"preview": "Nope"}), 5003);
        assert_eq!(wire::read(&shm(&t), 5003).unwrap().1.len(), 1);
    }

    #[test]
    fn pick_of_missing_set_writes_no_entries() {
        let mut t = setup(None);
        let s = state(t.c.on_page(&json!({"pick": {"set": "folder:Gone", "colour": null, "size": 48}}), 0));
        assert_eq!(wire::read(&shm(&t), 0).unwrap().1.len(), 0);
        assert_eq!(s["chosen"], Value::Null);
        assert_eq!(ids(&s), ["game"]);
        t.c.tick(10);
        put(t.c.folder(), "Gone/Attack.cur", &file(32, 255));
        // Not looked at again yet.
        assert!(t.c.tick(10 + FOLDER_CHECK_MS - 1).is_none());
        let s = state(t.c.tick(10 + FOLDER_CHECK_MS));
        assert_eq!(s["chosen"]["id"], "folder:Gone");
        let (_, es) = wire::read(&shm(&t), 10 + FOLDER_CHECK_MS).unwrap();
        assert_eq!(es.iter().map(|e| e.id).collect::<Vec<_>>(), [ATTACK]);
    }

    #[test]
    fn sets_in_state() {
        let mut t = setup(None);
        let d = tempfile::tempdir().unwrap();
        for f in ["c/Pointer.cur", "c/Pointer white.cur", "c/Attack.cur"] {
            put(d.path(), f, &file(32, 200));
        }
        let pack = crate::pack::Pack {
            id: "m.arrows".into(), name: "Arrows".into(), version: "1.0.0".into(),
            files: ["c/Pointer.cur", "c/Pointer white.cur", "c/Attack.cur"]
                .iter().map(|f| (f.to_string(), d.path().join(f))).collect(),
        };
        put(t.c.folder(), "Gems/Ruby.cur", &file(32, 10));
        put(t.c.folder(), "Gems/Jade.cur", &file(32, 20));
        put(t.c.folder(), "loose.cur", &file(32, 30));
        t.c.set_packs(vec![pack.clone()], 0);
        let s = state(t.c.tick(0));
        assert_eq!(ids(&s), ["game", "m.arrows", "folder:Gems"]);
        let game = &s["sets"][0];
        assert_eq!((game["name"].as_str(), game["kind"].as_str()), (Some("Game's own"), Some("game")));
        assert_eq!(game["covers"], 0);
        assert_eq!(game["card"], json!([null, null, null]));
        let p = &s["sets"][1];
        assert_eq!((p["name"].as_str(), p["kind"].as_str()), (Some("Arrows"), Some("pack")));
        assert_eq!((p["covers"].as_u64(), p["colours"].as_u64(), p["pointerOnly"].as_bool()), (Some(2), Some(2), Some(false)));
        let card = p["card"].as_array().unwrap();
        assert_eq!(card.len(), 3);
        assert!(is_thumb(&card[0]) && is_thumb(&card[1]));
        assert_eq!(card[2], Value::Null, "no Talk and the game's isn't seen");
        let g = &s["sets"][2];
        assert_eq!((g["name"].as_str(), g["kind"].as_str()), (Some("Gems"), Some("folder")));
        assert_eq!((g["colours"].as_u64(), g["pointerOnly"].as_bool()), (Some(2), Some(true)));
        // Pick the pack's white pointer: chosen lists its colours.
        let s = state(t.c.on_page(&json!({"pick": {"set": "m.arrows", "colour": "white", "size": 48}}), 5));
        assert_eq!(s["chosen"]["colour"], "white");
        let keys: Vec<_> = s["chosen"]["colours"].as_array().unwrap().iter().map(|c| c["key"].as_str().unwrap()).collect();
        assert_eq!(keys, ["standard", "white"]);
        assert!(is_thumb(&s["chosen"]["colours"][1]["thumb"]));
        assert_eq!(wire::read(&shm(&t), 5).unwrap().1.len(), 4, "3 pointer ids + attack");
        // The same packs again: nothing to tell. Turned off: the pick stays, nothing is written.
        t.c.set_packs(vec![pack.clone()], 20);
        assert!(t.c.tick(20).is_none());
        t.c.set_packs(Vec::new(), 30);
        let s = state(t.c.tick(30));
        assert_eq!(ids(&s), ["game", "folder:Gems"]);
        assert_eq!(s["chosen"], Value::Null);
        assert!(wire::read(&shm(&t), 30).unwrap().1.is_empty());
        // Turned back on: the pick is back in force and its entries are written again.
        t.c.set_packs(vec![pack], 40);
        let s = state(t.c.tick(40));
        assert_eq!(ids(&s), ["game", "m.arrows", "folder:Gems"]);
        assert_eq!(s["chosen"]["id"], "m.arrows");
        assert_eq!(s["chosen"]["colour"], "white");
        let es = wire::read(&shm(&t), 40).unwrap().1;
        assert_eq!(es.len(), 4, "3 pointer ids + attack again");
    }

    #[test]
    fn migrate_reports_and_picks_nothing_itself() {
        let mut t = setup(None);
        put(t.c.folder(), "a.cur", &file(32, 255));
        let old = json!({"migrate": {"c61bf5c62d2e6dd8": {"file": "a.cur", "size": 64, "hotspot": null}}});
        let s = state(t.c.on_page(&old, 0));
        assert_eq!(s["report"], json!({"migrated": {"set": "folder:My cursors", "colour": null, "size": 64}}));
        assert!(ids(&s).contains(&"folder:My cursors".to_string()));
        assert_eq!(s["chosen"], Value::Null);
        assert!(wire::read(&shm(&t), 0).unwrap().1.is_empty(), "no pick yet");
        let s = state(t.c.on_page(&json!({"pick": {"set": "folder:My cursors", "colour": null, "size": 64}}), 1));
        assert!(s["report"].is_null(), "the report goes once");
        assert_eq!(wire::read(&shm(&t), 1).unwrap().1.iter().map(|e| e.id).collect::<Vec<_>>(), [ATTACK]);
    }

    #[test]
    fn rename_moves_the_set_and_the_pick() {
        let mut t = setup(None);
        put(t.c.folder(), "Neon/Pointer.cur", &file(32, 255));
        t.c.on_page(&json!({"pick": {"set": "folder:Neon", "colour": null, "size": 48}}), 0);
        let s: Value = serde_json::from_str(&t.c.on_page(&json!({"rename": {"set": "folder:Neon", "name": "Bright"}}), 1).unwrap()).unwrap();
        assert_eq!(s["report"], json!({"renamed": {"from": "folder:Neon", "to": "folder:Bright"}}));
        assert_eq!(ids(&s), ["game", "folder:Bright"]);
        assert_eq!(s["chosen"]["id"], "folder:Bright");
        let s: Value = serde_json::from_str(&t.c.on_page(&json!({"rename": {"set": "folder:Bright", "name": "a/b"}}), 2).unwrap()).unwrap();
        assert!(s["report"]["error"].is_string());
        assert!(t.c.on_page(&json!({"rename": {"set": "p.pack", "name": "x"}}), 3).is_none(), "only folder sets");
    }

    #[test]
    fn add_folder_reports_the_new_set() {
        let mut t = setup(None);
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "Neon/Pointer.cur", &file(32, 255));
        let s: Value = serde_json::from_str(&t.c.add_folder(&d.path().join("Neon"), 0)).unwrap();
        assert_eq!(s["report"], json!({"added": "folder:Neon"}));
        assert_eq!(ids(&s), ["game", "folder:Neon"]);
        assert!(t.c.folder().join("Neon/Pointer.cur").is_file());
        // Again: a second copy with its own name.
        let s: Value = serde_json::from_str(&t.c.add_folder(&d.path().join("Neon"), 1)).unwrap();
        assert_eq!(s["report"], json!({"added": "folder:Neon (2)"}));
        std::fs::create_dir(d.path().join("Empty")).unwrap();
        let s: Value = serde_json::from_str(&t.c.add_folder(&d.path().join("Empty"), 2)).unwrap();
        assert!(s["report"]["error"].is_string());
    }

    #[test]
    fn add_cancelled_reports_once() {
        let mut t = setup(None);
        let s: Value = serde_json::from_str(&t.c.add_cancelled()).unwrap();
        assert_eq!(s["report"], json!({"cancelled": "add"}));
        assert!(s["sets"].is_array());
        assert!(state(t.c.on_page(&json!({"action": "refresh"}), 0))["report"].is_null());
    }

    #[test]
    fn import_reports_the_set() {
        use axidps_overlay_shm::cursors::{cc_pixels, cursor_id};
        const BITS: [u32; 4] = [0xFF01_0203, 0xFF04_0506, 0, 0xFF07_0809]; // public-check:ok
        {
            let e = (cursor_id(2, 2, &cc_pixels(&BITS)), 1); // Attack
            let mut extra = crate::names::TEST_TABLE_EXTRA.lock().unwrap();
            if !extra.contains(&e) {
                extra.push(e);
            }
        }
        let game = tempfile::tempdir().unwrap();
        let cc = game.path().join("addons/CustomCursors");
        put(&cc, "cursors/One.cur", &file(4, 255));
        put(&cc, "settings.json", json!({"cursors": [{"cursor_id": 1, "file_path": "addons\\CustomCursors\\cursors\\One.cur", "width": 64, "height": 64, "hotspot_x": 0, "hotspot_y": 0}]}).to_string().as_bytes());
        put(&cc, "appcache/previews.json", json!({"cursors": [{"cursor_id": 1, "default_bits": BITS, "default_width": 2, "default_height": 2}]}).to_string().as_bytes());
        let mut t = setup(Some(game.path().to_path_buf()));
        let s = state(t.c.on_page(&json!({"action": "import"}), 0));
        assert_eq!(s["cc"], json!({"found": true, "enabled": false}));
        assert_eq!(s["report"]["imported"]["set"], "folder:Custom Cursors");
        assert_eq!(s["report"]["imported"]["size"], 64);
        assert_eq!(s["report"]["imported"]["copied"], json!(["Attack.cur"]));
        assert!(s["report"]["imported"]["skipped"].is_array());
        assert!(ids(&s).contains(&"folder:Custom Cursors".to_string()));
        // The report goes once; the next state has none.
        assert!(state(t.c.on_page(&json!({"action": "refresh"}), 0))["report"].is_null());
    }

    #[test]
    fn seen_cursors_fill_game_pictures() {
        let mut t = setup(None);
        write_seen(&t, &[
            Seen { id: ATTACK, w: 1, h: 1, bgra: vec![1, 2, 3, 255] },
            Seen { id: 0x1234, w: 1, h: 1, bgra: vec![1, 2, 3, 255] },
        ]);
        let s = state(t.c.tick(10));
        let game = s["game"].as_array().unwrap();
        assert_eq!(game.len(), 24);
        assert!(is_thumb(&game[1]));
        assert!(game.iter().enumerate().all(|(i, g)| i == 1 || g.is_null()));
        assert_eq!(s["sets"][0]["card"][1], game[1], "Game's own card shows the game's Attack");
        assert!(t.c.logged_unknown.contains(&0x1234));
        assert!(!t.c.logged_unknown.contains(&ATTACK));
        // Nothing new: nothing to tell.
        assert!(t.c.tick(20).is_none());
        // A new host (the file made again, empty) still has it.
        let path = t.config.path().join("axidps-cursors");
        std::fs::remove_file(&path).unwrap();
        let mut again = Cursors::open(t.config.path(), &path, None).unwrap();
        let s = state(again.on_page(&json!({"action": "refresh"}), 30));
        assert!(is_thumb(&s["game"][1]));
        // A seen pointer fills the cells of sets without one.
        write_seen(&t, &[Seen { id: POINTER, w: 1, h: 1, bgra: vec![9, 9, 9, 255] }]);
        let s = state(again.tick(40));
        assert!(is_thumb(&s["game"][0]));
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
        put(t.c.folder(), "New/x.png", &crate::image::tests::png_bytes(1, 1, &[1, 1, 1, 255]));
        let s = state(t.c.tick(2000));
        assert_eq!(ids(&s), ["game", "folder:New"]);
    }

    #[test]
    fn bad_messages_are_ignored() {
        let mut t = setup(None);
        assert!(t.c.on_page(&json!({"action": "delete"}), 0).is_none());
        assert!(t.c.on_page(&json!(3), 0).is_none());
        assert!(t.c.on_page(&json!({"pick": {"set": 5}}), 0).is_none());
        // A bad size becomes the default.
        put(t.c.folder(), "S/Attack.cur", &file(32, 255));
        t.c.on_page(&json!({"pick": {"set": "folder:S", "size": 7}}), 0).unwrap();
        assert_eq!(wire::read(&shm(&t), 0).unwrap().1[0].w, crate::DEFAULT_SIZE);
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
