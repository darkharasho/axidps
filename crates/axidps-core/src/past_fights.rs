//! Past fights for the overlay (its fight picker and Fights window), read back from the logs
//! core saved (`<time>_axidps.zevtc`; other loggers' logs are left out).
//!
//! The feed lists the newest [`MAX`] (`fights`, newest first) that ended since the game run
//! started (`PastFights::set_session_start`). Each entry's name, length and map
//! come from a cheap read of its log, kept in `fights.json` in the config folder so a restart
//! doesn't read them all again. When the overlay picks one (ui.json `past`), it is read on a
//! background thread: from the `.axlog` core saved beside its log (its `VIEW`, the live meter's own numbers; an
//! older `.axilog` still reads), else the log is parsed with axilog. The feed then carries that fight's numbers in place of the
//! live ones, in the same shapes, until Live is picked or a new fight starts.
//!
//! A fight's id is its log's time stamp as digits (`20261128-194623` -> `20261128194623`): the
//! same across restarts, and known as soon as the log is written.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};

use crate::log_view::{self, LogView, Summary};

/// A line to stderr (core's log); a closed stderr is not fatal.
fn note(msg: std::fmt::Arguments) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "{msg}");
}

/// How many fights are listed.
pub const MAX: usize = 30;
/// How many parsed fights stay in memory (the one shown and the one before it).
const KEEP: usize = 2;
const SUFFIX: &str = "_axidps.zevtc";

/// A listed fight.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: u64,
    pub path: PathBuf,
    pub end_unix_ms: u64,
    pub duration_ms: u64,
    pub map: u32,
    pub name: Option<String>,
    /// A boss log's "kill" or "fail" ([`Summary::result`]).
    pub result: log_view::FightResult,
    /// For a log written this session: when its fight started (game ms), so the live numbers
    /// of that ended fight can be matched to it.
    pub start_ms: Option<u64>,
}

impl Entry {
    fn new(path: PathBuf, s: Summary) -> Option<Self> {
        let id = id_of(&path)?;
        Some(Self {
            id,
            path,
            end_unix_ms: s.end_unix_ms,
            duration_ms: s.duration_ms,
            map: s.map,
            name: s.name,
            result: s.result,
            start_ms: None,
        })
    }

    fn value(&self) -> Value {
        json!({"id": self.id, "name": self.name, "end": self.end_unix_ms,
            "duration_ms": self.duration_ms, "map": self.map, "result": self.result})
    }
}

/// A log's id from its file name, if it is one of ours.
pub fn id_of(path: &Path) -> Option<u64> {
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_suffix(SUFFIX)?;
    let (day, time) = stem.split_once('-')?;
    if day.len() != 8
        || time.len() != 6
        || !(day.bytes().chain(time.bytes())).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    format!("{day}{time}").parse().ok()
}

#[derive(Debug, Default)]
struct List {
    entries: Vec<Entry>,
    generation: u64,
}

/// The listed fights, shared by the reading thread, the log writer and the feed.
#[derive(Debug, Clone, Default)]
pub struct Index {
    list: Arc<Mutex<List>>,
    /// `fights.json`, where summaries are kept between runs.
    cache: Option<PathBuf>,
}

impl Index {
    pub fn new(cache: Option<PathBuf>) -> Self {
        Self {
            list: Arc::default(),
            cache,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, List> {
        self.list.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn generation(&self) -> u64 {
        self.lock().generation
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.lock().entries.clone()
    }

    pub fn get(&self, id: u64) -> Option<Entry> {
        self.lock().entries.iter().find(|e| e.id == id).cloned()
    }

    /// Add (or replace) a fight, keeping the newest [`MAX`], and save the summaries.
    pub fn insert(&self, e: Entry) {
        {
            let mut l = self.lock();
            l.entries.retain(|x| x.id != e.id);
            l.entries.push(e);
            l.entries.sort_by_key(|x| std::cmp::Reverse(x.id));
            l.entries.truncate(MAX);
            l.generation += 1;
        }
        self.save();
    }

    /// A log core just wrote, of the fight that started at `start_ms`.
    pub fn add_written(&self, path: &Path, start_ms: u64) {
        match log_view::summary_of(path) {
            Ok(s) => {
                if let Some(mut e) = Entry::new(path.to_owned(), s) {
                    e.start_ms = Some(start_ms);
                    self.insert(e);
                }
            }
            Err(e) => note(format_args!(
                "past fights: cannot read {}: {e}",
                path.display()
            )),
        }
    }

    /// List the newest of our logs in `dirs` (the current log folder first, then the folder
    /// older versions saved to): summaries from `fights.json`, the rest read from their logs
    /// (newest first, so the list fills from the top). Each fight keeps the path it was found
    /// at, so it is opened from that folder. Run on its own thread.
    pub fn scan(&self, dirs: &[PathBuf]) {
        let cached = self.load_cache();
        let mut files: Vec<(u64, PathBuf)> = Vec::new();
        let mut ids = HashSet::new();
        let mut seen = HashSet::new();
        for dir in dirs {
            // The same folder reached two ways (the log folder set to the old one) is read once.
            if !seen.insert(std::fs::canonicalize(dir).unwrap_or_else(|_| dir.clone())) {
                continue;
            }
            for p in std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|d| d.path())
            {
                // A fight in two folders is listed from the first one.
                if let Some(id) = id_of(&p)
                    && ids.insert(id)
                {
                    files.push((id, p));
                }
            }
        }
        files.sort_by_key(|(id, _)| std::cmp::Reverse(*id));
        files.truncate(MAX);
        // Those found in the cache first, in one go.
        let mut todo = Vec::new();
        {
            let mut l = self.lock();
            for (id, path) in files {
                if l.entries.iter().any(|e| e.id == id) {
                    continue;
                }
                match cached.iter().find(|e| e.id == id) {
                    Some(c) => l.entries.push(Entry { path, ..c.clone() }),
                    None => todo.push(path),
                }
            }
            l.entries.sort_by_key(|x| std::cmp::Reverse(x.id));
            l.entries.truncate(MAX);
            l.generation += 1;
        }
        for path in todo {
            match log_view::summary_of(&path) {
                Ok(s) => {
                    if let Some(e) = Entry::new(path, s) {
                        self.insert(e);
                    }
                }
                Err(e) => note(format_args!(
                    "past fights: cannot read {}: {e}",
                    path.display()
                )),
            }
        }
        self.save();
    }

    fn load_cache(&self) -> Vec<Entry> {
        let Some(v) = self
            .cache
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        else {
            return Vec::new();
        };
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| {
                let file = e.get("file")?.as_str()?;
                let path = PathBuf::from(file);
                Some(Entry {
                    id: id_of(&path)?,
                    path,
                    end_unix_ms: e.get("end")?.as_u64()?,
                    duration_ms: e.get("duration_ms")?.as_u64()?,
                    map: u32::try_from(e.get("map")?.as_u64()?).ok()?,
                    name: e.get("name").and_then(Value::as_str).map(str::to_owned),
                    result: e.get("result").and_then(Value::as_str).and_then(log_view::result_str),
                    start_ms: None,
                })
            })
            .collect()
    }

    fn save(&self) {
        let Some(path) = &self.cache else { return };
        let v: Vec<Value> = self
            .entries()
            .iter()
            .filter_map(|e| {
                Some(
                    json!({"file": e.path.file_name()?.to_str()?, "end": e.end_unix_ms,
                    "duration_ms": e.duration_ms, "map": e.map, "name": e.name,
                    "result": e.result}),
                )
            })
            .collect();
        if let Ok(b) = serde_json::to_vec(&v) {
            let _ = crate::live::write_atomic(path, &b);
        }
    }
}

type Loaded = Result<Arc<LogView>, String>;

/// The fight the overlay shows: what it asked for, and the parsed logs kept for it.
/// Feed pieces made for (fight, detail account, detail skill, pinned Details).
type Made = ((u64, Option<String>, Option<u32>, Vec<(String, Option<u32>)>), Value);

#[derive(Default)]
pub struct PastFights {
    pub index: Index,
    asked: Option<u64>,
    loaded: VecDeque<(u64, Arc<LogView>)>,
    loading: Option<(u64, Receiver<Loaded>)>,
    /// The last feed pieces made, by (fight, detail account, detail skill, pinned Details).
    cache: Option<Made>,
    /// The live state seen last (a new fight goes back to the live numbers).
    was_fighting: bool,
    generation: u64,
    /// When this game run started (unix ms): only fights that ended since are listed. `None`
    /// (no game yet): every listed fight.
    since: Option<u64>,
}

impl PastFights {
    pub fn new(index: Index) -> Self {
        Self {
            index,
            ..Self::default()
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation.wrapping_add(self.index.generation())
    }

    /// A new game run started at `unix_ms`: the fights of earlier runs are no longer listed.
    pub fn set_session_start(&mut self, unix_ms: u64) {
        if self.since != Some(unix_ms) {
            self.since = Some(unix_ms);
            self.generation += 1;
        }
    }

    /// The listed fights: those of this game run.
    fn listed(&self) -> Vec<Entry> {
        let mut entries = self.index.entries();
        if let Some(since) = self.since {
            entries.retain(|e| e.end_unix_ms >= since);
        }
        entries
    }

    /// Show fight `id` (ui.json `past`; `None`: the live numbers).
    pub fn set_asked(&mut self, id: Option<u64>) {
        if self.asked != id {
            self.asked = id;
            self.generation += 1;
        }
    }

    /// Start or finish loading the fight asked for. `fighting`: a fight is being recorded now
    /// (one starting drops the ask).
    pub fn poll(&mut self, fighting: bool) {
        if fighting && !self.was_fighting && self.asked.is_some() {
            self.asked = None;
            self.generation += 1;
        }
        self.was_fighting = fighting;
        if let Some((id, rx)) = &self.loading {
            let id = *id;
            match rx.try_recv() {
                Ok(Ok(view)) => {
                    self.loaded.retain(|(i, _)| *i != id);
                    self.loaded.push_front((id, view));
                    self.loaded.truncate(KEEP);
                    self.loading = None;
                    self.generation += 1;
                }
                Ok(Err(e)) => {
                    note(format_args!("past fights: cannot read fight {id}: {e}"));
                    self.loading = None;
                    // Not asked again until the overlay asks anew.
                    if self.asked == Some(id) {
                        self.asked = None;
                    }
                    self.generation += 1;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.loading = None,
            }
        }
        let Some(id) = self.asked else { return };
        if self.loading.is_some() || self.loaded.iter().any(|(i, _)| *i == id) {
            return;
        }
        let Some(e) = self.index.get(id) else { return };
        let (tx, rx) = channel();
        let path = e.path;
        let spawned = std::thread::Builder::new()
            .name("past-fight".into())
            .spawn(move || {
                let _ = tx.send(
                    LogView::open(&path)
                        .map(Arc::new)
                        .map_err(|e| e.to_string()),
                );
            });
        if spawned.is_ok() {
            self.loading = Some((id, rx));
        }
    }

    /// The past fight shown: the one asked for, once its log is read.
    pub fn shown(&self) -> Option<(u64, Arc<LogView>)> {
        self.asked
            .and_then(|id| self.loaded.iter().find(|(i, _)| *i == id).cloned())
    }

    /// Keep `view` as fight `id`'s, as if its log had been read.
    #[cfg(test)]
    pub(crate) fn hold(&mut self, id: u64, view: LogView) {
        self.loaded.push_front((id, Arc::new(view)));
    }

    /// Add `fights`, `live`, `live_fight`, `past` and `loading` to the live snapshot `v`, and
    /// when a past fight is shown, put its numbers in place of the live ones. `start_ms`: when
    /// the live numbers' fight started (game ms). `pins`: the pinned Details (account, skill).
    pub fn apply(
        &mut self,
        v: &mut Value,
        start_ms: u64,
        detail: Option<&str>,
        skill: Option<u32>,
        pins: &[(String, Option<u32>)],
    ) {
        let entries = self.listed();
        let live = v.get("state").cloned().unwrap_or(Value::Null);
        let live_fight = entries
            .iter()
            .find(|e| live == "last" && e.start_ms == Some(start_ms))
            .map(|e| e.id);
        let shown = self.shown();
        let loading = self.asked.filter(|_| shown.is_none());
        if let Some((id, view)) = shown {
            let key = (id, detail.map(str::to_owned), skill, pins.to_vec());
            let parts = match &self.cache {
                Some((k, p)) if *k == key => p.clone(),
                _ => {
                    let mut p = view.feed(detail, skill);
                    p["pins"] = Value::Array(pins.iter().map(|(a, s)| view.detail(a, *s)).collect());
                    self.cache = Some((key, p.clone()));
                    p
                }
            };
            for k in ["fight", "players", "timeline", "healing", "detail", "pins"] {
                v[k] = parts.get(k).cloned().unwrap_or(Value::Null);
            }
            v["state"] = json!("last");
            v["past"] = json!(id);
        } else {
            v["past"] = Value::Null;
        }
        v["fights"] = Value::Array(entries.iter().map(Entry::value).collect());
        v["live"] = live;
        v["live_fight"] = json!(live_fight);
        v["loading"] = json!(loading);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_come_from_our_log_names_only() {
        assert_eq!(
            id_of(Path::new("/l/20261128-194623_axidps.zevtc")),
            Some(20261128194623)
        );
        assert_eq!(
            id_of(Path::new("20261128-194623.zevtc")),
            None,
            "arcdps's own"
        );
        assert_eq!(id_of(Path::new("20261128-1946_axidps.zevtc")), None);
        assert_eq!(id_of(Path::new("2026x128-194623_axidps.zevtc")), None);
    }

    fn entry(id: u64) -> Entry {
        Entry {
            id,
            path: PathBuf::from(format!("{id}")),
            end_unix_ms: id,
            duration_ms: 1000,
            map: 38,
            name: Some("EBG".into()),
            result: None,
            start_ms: None,
        }
    }

    #[test]
    fn the_newest_are_kept_newest_first() {
        let ix = Index::new(None);
        for id in 0..(MAX as u64 + 5) {
            ix.insert(entry(id));
        }
        let e = ix.entries();
        assert_eq!(e.len(), MAX);
        assert_eq!(e[0].id, MAX as u64 + 4);
        assert!(e.windows(2).all(|w| w[0].id > w[1].id));
    }

    #[test]
    fn the_list_and_live_match_go_in_the_feed() {
        let ix = Index::new(None);
        ix.insert(entry(5));
        ix.insert(Entry {
            start_ms: Some(700),
            ..entry(9)
        });
        let mut p = PastFights::new(ix);
        let mut v = json!({"state": "last", "players": [1]});
        p.apply(&mut v, 700, None, None, &[]);
        assert_eq!(v["fights"][0]["id"], 9);
        assert_eq!(v["live"], "last");
        assert_eq!(v["live_fight"], 9);
        assert_eq!(v["past"], Value::Null);
        assert_eq!(v["players"], json!([1]), "live numbers untouched");
        // Asked for but not parsed yet: still the live numbers, marked loading.
        p.set_asked(Some(5));
        p.apply(&mut v, 700, None, None, &[]);
        assert_eq!(v["loading"], 5);
        assert_eq!(v["past"], Value::Null);
        // A new fight drops the ask.
        p.poll(true);
        p.apply(&mut v, 700, None, None, &[]);
        assert_eq!(v["loading"], Value::Null);
    }

    #[test]
    fn only_this_game_runs_fights_are_listed() {
        let ix = Index::new(None);
        for id in [3, 5, 9] {
            ix.insert(entry(id));
        }
        let mut p = PastFights::new(ix);
        let ids = |p: &mut PastFights| {
            let mut v = json!({});
            p.apply(&mut v, 0, None, None, &[]);
            v["fights"].as_array().unwrap().iter().map(|f| f["id"].as_u64().unwrap()).collect::<Vec<_>>()
        };
        assert_eq!(ids(&mut p), [9, 5, 3], "no game yet: all");
        let g = p.generation();
        p.set_session_start(5);
        assert_ne!(p.generation(), g, "the feed is written again");
        assert_eq!(ids(&mut p), [9, 5]);
    }

    #[test]
    fn the_cache_file_round_trips() {
        let dir = std::env::temp_dir().join(format!("axidps-past-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let cache = dir.join("fights.json");
        let ix = Index::new(Some(cache.clone()));
        ix.insert(Entry {
            path: dir.join("20261128-194623_axidps.zevtc"),
            ..entry(20261128194623)
        });
        let back = Index::new(Some(cache)).load_cache();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].id, 20261128194623);
        assert_eq!(back[0].name.as_deref(), Some("EBG"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A boss log's result is listed in the feed and kept in the cache file.
    #[test]
    fn a_fights_result_is_listed_and_cached() {
        let dir = std::env::temp_dir().join(format!("axidps-past-result-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let cache = dir.join("fights.json");
        let ix = Index::new(Some(cache.clone()));
        ix.insert(Entry {
            path: dir.join("20261128-194623_axidps.zevtc"),
            result: Some("kill"),
            ..entry(20261128194623)
        });
        let back = Index::new(Some(cache)).load_cache();
        assert_eq!(back[0].result, Some("kill"));
        ix.insert(entry(3));
        let mut p = PastFights::new(ix);
        let mut v = json!({});
        p.apply(&mut v, 0, None, None, &[]);
        assert_eq!(v["fights"][0]["result"], "kill");
        assert_eq!(v["fights"][1]["result"], Value::Null);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Fights in both the current and the legacy folder are listed, each with the folder it was
    /// found in; the same folder given twice (spelled differently) lists its fights once.
    #[test]
    fn scan_lists_both_folders_without_duplicates() {
        let root = std::env::temp_dir().join(format!("axidps-past-two-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (new, old) = (root.join("new"), root.join("old"));
        std::fs::create_dir_all(&new).unwrap();
        std::fs::create_dir_all(&old).unwrap();
        let a = "20261128-194623_axidps.zevtc";
        let b = "20261129-101010_axidps.zevtc";
        std::fs::write(new.join(a), b"x").unwrap();
        std::fs::write(old.join(b), b"x").unwrap();
        let cache = root.join("fights.json");
        let row =
            |f: &str| json!({"file": f, "end": 1, "duration_ms": 1000, "map": 38, "name": "EBG"});
        std::fs::write(
            &cache,
            serde_json::to_vec(&json!([row(a), row(b)])).unwrap(),
        )
        .unwrap();
        let ix = Index::new(Some(cache));
        let alias = new.join("..").join("new");
        ix.scan(&[new.clone(), old.clone(), alias]);
        let e = ix.entries();
        assert_eq!(e.len(), 2, "{e:?}");
        assert_eq!(
            e[0].path,
            old.join(b),
            "opened from the folder it was found in"
        );
        assert_eq!(e[1].path, new.join(a));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The whole path on a real log folder: `AXIDPS_LOG_DIR=<dir> cargo test --release -p
    /// axidps-core --lib past_fights::tests::real_folder -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_folder() {
        let Ok(dir) = std::env::var("AXIDPS_LOG_DIR") else {
            return;
        };
        let ix = Index::new(None);
        let t = std::time::Instant::now();
        ix.scan(&[PathBuf::from(&dir)]);
        let list = ix.entries();
        eprintln!("scan {:?}, {} fights", t.elapsed(), list.len());
        for e in &list {
            eprintln!(
                "  {} {:>4} {:>7} ms  {:?}",
                e.id, e.map, e.duration_ms, e.name
            );
        }
        assert!(!list.is_empty() && list.len() <= MAX);
        assert!(list.windows(2).all(|w| w[0].id > w[1].id), "newest first");
        let mut pf = PastFights::new(ix);
        let id = list[0].id;
        pf.set_asked(Some(id));
        let t = std::time::Instant::now();
        let mut v = json!({"state": "idle", "fight": {}, "players": [], "timeline": {}, "healing": {}, "detail": null});
        loop {
            pf.poll(false);
            v = json!({"state": "idle", "fight": {}, "players": [], "timeline": {}, "healing": {}, "detail": null});
            pf.apply(&mut v, 0, None, None, &[]);
            if v["past"] == json!(id) || t.elapsed().as_secs() > 30 {
                break;
            }
            assert_eq!(v["loading"], json!(id));
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        eprintln!(
            "load {:?}: {}",
            t.elapsed(),
            serde_json::to_string(&v["fight"]).unwrap()
        );
        assert_eq!(v["past"], json!(id));
        assert_eq!(v["state"], "last");
        assert_eq!(v["live"], "idle");
        assert_eq!(v["fights"].as_array().unwrap().len(), list.len());
        // A fight starting drops the ask.
        pf.poll(true);
        let mut w = json!({"state": "fight", "fight": {}});
        pf.apply(&mut w, 0, None, None, &[]);
        assert!(w.get("past").is_none_or(|p| p.is_null()), "{w}");
    }
}
