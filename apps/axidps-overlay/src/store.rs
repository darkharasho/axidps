//! The plugin store, host side: fetches the signed index (at start, every hour, and when the
//! Store tab opens on a cache older than 10 minutes), keeps the last accepted copy in
//! `<config>/store/`, installs, updates and uninstalls store plugins, and gives the page its
//! Store tab as `axidps.store(json)`. Network and file work run on one worker thread; the main
//! thread only queues jobs and reads replies.
//!
//! The store page's media (thumbnails, screenshots, READMEs and their images, pinned by the signed
//! index) is fetched only when the page asks for an item, on a second worker so a slow image
//! never holds up an install. Each file is checked against the index's size and SHA-256, kept in
//! `<config>/store/media/<sha256>`, and handed to the page as `axidps.storeMedia({...})`.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axidps_plugins::{API_TOO_OLD, MAX_API, NEEDS_NEWER, api_supported};
use axidps_plugins::index::{self, Index, Listing, MAX_IMAGE, MAX_README, Media, Version};
use axidps_plugins::install::{self, Record};
use axidps_plugins::keys::Keys;
use axidps_plugins::logline::clean;
use axidps_plugins::scan;
use axidps_plugins::trust::{self, Ctx, Decision, Signed, Trust};
use serde_json::{Value, json};

pub const INDEX_URL: &str =
    "https://github.com/darkharasho/axidps-plugins/releases/download/index/index.json";
pub const SIG_URL: &str =
    "https://github.com/darkharasho/axidps-plugins/releases/download/index/index.json.sig";
/// Package zips download from the registry's releases only.
pub const PACKAGE_PREFIX: &str = "https://github.com/darkharasho/axidps-plugins/releases/download/";
const INDEX_CAP: usize = 8 * 1024 * 1024;
const SIG_CAP: usize = 4 * 1024;
/// A package unpacks to at most `MAX_UNPACKED`; the zip may carry a little overhead on top.
const ZIP_CAP: usize = install::MAX_UNPACKED as usize + 1024 * 1024;
/// Hourly, so a revoked plugin stops within the hour on every running AxiDPS (~130 KB a fetch).
const FETCH_EVERY: Duration = Duration::from_secs(60 * 60);
const STALE_MS: u64 = 10 * 60 * 1000;

/// Downloads `url`, at most `cap` bytes. Shared by the store's two workers.
pub trait Fetch: Send + Sync {
    fn get(&self, url: &str, cap: usize) -> Result<Vec<u8>, String>;
}

/// The real network: one agent, 15 s for the whole request, a generic user agent.
pub struct Ureq(ureq::Agent);

impl Ureq {
    pub fn new() -> Ureq {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .user_agent("axidps")
            .build()
            .into();
        Ureq(agent)
    }
}

impl Fetch for Ureq {
    fn get(&self, url: &str, cap: usize) -> Result<Vec<u8>, String> {
        let mut r = self.0.get(url).call().map_err(|e| clean(&e.to_string()))?;
        r.body_mut()
            .with_config()
            .limit(cap as u64)
            .read_to_vec()
            .map_err(|e| clean(&e.to_string()))
    }
}

pub enum Event {
    /// A page call (`axidps.store(...)`).
    Page(String),
    /// Files or trust decisions changed: rescan the plugin folders.
    Rescan,
}

enum Job {
    Fetch,
    Show,
    Install(String),
    /// Install over a folder the player added, keeping theirs in `<store>/replaced/`.
    Replace(String),
    /// Uninstall; true also deletes the plugin's files folder.
    Uninstall(String, bool),
    /// The size of the plugin's files folder, for the uninstall question.
    FilesSize(String),
}

struct Reply {
    job: Job,
    page: Value,
    signed: Signed,
    store_ids: HashSet<String>,
    rescan: bool,
    media: Arc<MediaTable>,
    /// A page call this job answers.
    call: Option<String>,
}

/// What the page may ask for: plugin id → media key (`thumb`, `shot0`, `readme`, `img0`, ...)
/// → the file the index pins.
type MediaTable = HashMap<String, HashMap<String, Item>>;

#[derive(Clone)]
struct Item {
    media: Media,
    /// The listing's `owner/name`, which the file must come from.
    repo: String,
    readme: bool,
}

/// One media item for the media worker.
struct MediaJob {
    id: String,
    key: String,
    item: Item,
}

/// The media worker's answer: the page call, ready to send.
struct MediaReply {
    id: String,
    key: String,
    call: String,
}

/// The main thread's side.
pub struct Store {
    config: PathBuf,
    tx: mpsc::Sender<Job>,
    rx: mpsc::Receiver<Reply>,
    signed: Signed,
    store_ids: HashSet<String>,
    /// The worker's last page payload (without busy marks).
    last: RefCell<Value>,
    busy: RefCell<HashSet<String>>,
    fetching: Cell<bool>,
    last_fetch: Cell<Option<Instant>>,
    /// Jobs sent and not yet answered, media included.
    pending: Cell<usize>,
    out: RefCell<Vec<Event>>,
    media: RefCell<Arc<MediaTable>>,
    media_tx: mpsc::Sender<MediaJob>,
    media_rx: mpsc::Receiver<MediaReply>,
    /// Media items asked for and not yet answered: one fetch each, one answer for all asks.
    media_busy: RefCell<HashSet<(String, String)>>,
}

impl Store {
    /// The store for config folder `config`, installing into `<config>/plugins`.
    #[allow(dead_code)]
    pub fn new(config: &Path, keys: Keys) -> Store {
        Store::open(config, &config.join("plugins"), &config.join("ui.json"), keys, Box::new(Ureq::new()))
    }

    /// The store with its plugin folder, saved UI file and network given. Loads the cached
    /// index (`<config>/store/index.json`, `.sig`, `revoked-seq`) and starts the worker.
    pub fn open(config: &Path, plugins: &Path, ui: &Path, keys: Keys, fetch: Box<dyn Fetch>) -> Store {
        Store::open_with_files(config, plugins, ui, keys, fetch, crate::files::default_root())
    }

    /// As `open`, with the folder plugin files live under given.
    pub fn open_with_files(
        config: &Path,
        plugins: &Path,
        ui: &Path,
        keys: Keys,
        fetch: Box<dyn Fetch>,
        files_root: Option<PathBuf>,
    ) -> Store {
        let fetch: Arc<dyn Fetch> = Arc::from(fetch);
        let mut core = Core {
            fetch: fetch.clone(),
            keys,
            config: config.to_path_buf(),
            store_dir: config.join("store"),
            plugins_dir: plugins.to_path_buf(),
            ui: ui.to_path_buf(),
            cache: None,
            signed: Signed::default(),
            seq: 0,
            fetched: None,
            state: "offline",
            error: None,
            errors: HashMap::new(),
            owned: HashSet::new(),
            files_root,
            call: None,
            tester: false,
        };
        core.load();
        core.refresh_owned();
        let page = core.page();
        let store_ids = core.store_ids();
        let signed = core.signed.clone();
        let media = Arc::new(core.media_table());
        let (tx, jobs) = mpsc::channel::<Job>();
        let (replies, rx) = mpsc::channel::<Reply>();
        std::thread::Builder::new()
            .name("store".into())
            .spawn(move || {
                for job in jobs {
                    // The player may have changed folders since: who owns what, hashed once.
                    core.refresh_owned();
                    core.call = None;
                    let rescan = core.run(&job);
                    let reply = Reply {
                        job,
                        page: core.page(),
                        signed: core.signed.clone(),
                        store_ids: core.store_ids(),
                        rescan,
                        media: Arc::new(core.media_table()),
                        call: core.call.take(),
                    };
                    if replies.send(reply).is_err() {
                        break;
                    }
                }
            })
            .expect("store worker thread");
        let (media_tx, media_jobs) = mpsc::channel::<MediaJob>();
        let (media_replies, media_rx) = mpsc::channel::<MediaReply>();
        let dir = config.join("store").join("media");
        std::thread::Builder::new()
            .name("store-media".into())
            .spawn(move || {
                for job in media_jobs {
                    let call = media_call(&job, load_media(&*fetch, &dir, &job));
                    if media_replies.send(MediaReply { id: job.id, key: job.key, call }).is_err() {
                        break;
                    }
                }
            })
            .expect("store media thread");
        Store {
            config: config.to_path_buf(),
            tx,
            rx,
            signed,
            store_ids,
            last: RefCell::new(page),
            busy: RefCell::default(),
            fetching: Cell::new(false),
            last_fetch: Cell::new(None),
            pending: Cell::new(0),
            out: RefCell::default(),
            media: RefCell::new(media),
            media_tx,
            media_rx,
            media_busy: RefCell::default(),
        }
    }

    /// The trust context for a scan: the cached index's approvals, passes and revocation.
    pub fn ctx(&self, dev: bool) -> Ctx {
        make_ctx(&self.signed, dev, &self.config, self.store_ids.clone())
    }

    /// A page message's `store` value: `"open"`, `"refresh"`,
    /// `{"install"|"update"|"replace"|"uninstall": id}` (the page asks the player before `replace`),
    /// or `{"media": id, "key": key}` for one of the keys `axidps.store` gave the plugin.
    pub fn request(&self, msg: &Value) {
        if let Some((id, key)) = msg.get("media").and_then(Value::as_str).zip(msg.get("key").and_then(Value::as_str)) {
            self.ask_media(id, key);
            return;
        }
        match msg {
            Value::String(s) if s == "open" => {
                let fresh = self.last.borrow()["fetched"]
                    .as_u64()
                    .is_some_and(|t| now_ms().saturating_sub(t) < STALE_MS);
                if fresh || self.fetching.get() {
                    self.send(Job::Show);
                } else {
                    self.queue_fetch(Instant::now());
                }
            }
            Value::String(s) if s == "refresh" => self.queue_fetch(Instant::now()),
            Value::Object(o) => {
                let job = |k: &str| o.get(k).and_then(Value::as_str).map(str::to_owned);
                let (id, job) = if let Some(id) = job("install").or_else(|| job("update")) {
                    (id.clone(), Job::Install(id))
                } else if let Some(id) = job("replace") {
                    (id.clone(), Job::Replace(id))
                } else if let Some(id) = job("filesSize") {
                    // Only asked at an uninstall click: one walk of one plugin's folder, off this thread.
                    if crate::log_id(&id) != "?" {
                        self.send(Job::FilesSize(id));
                    }
                    return;
                } else if let Some(id) = job("uninstall") {
                    // Old pages send only the id: their files stay.
                    let files = o.get("deleteFiles").and_then(Value::as_bool) == Some(true);
                    (id.clone(), Job::Uninstall(id, files))
                } else {
                    return;
                };
                if crate::log_id(&id) == "?" || !self.busy.borrow_mut().insert(id) {
                    return;
                }
                self.send(job);
                self.emit_page();
            }
            _ => {}
        }
    }

    /// Fetches at the first call and every hour after.
    pub fn tick(&mut self, now: Instant) {
        if self.last_fetch.get().is_none_or(|t| now.duration_since(t) >= FETCH_EVERY) {
            self.queue_fetch(now);
        }
    }

    /// What happened since the last poll.
    pub fn poll(&mut self) -> Vec<Event> {
        while let Ok(r) = self.rx.try_recv() {
            self.pending.set(self.pending.get().saturating_sub(1));
            match &r.job {
                Job::Fetch => self.fetching.set(false),
                Job::Install(id) | Job::Replace(id) | Job::Uninstall(id, _) => {
                    self.busy.borrow_mut().remove(id);
                }
                Job::Show | Job::FilesSize(_) => {}
            }
            if let Some(call) = r.call {
                self.out.borrow_mut().push(Event::Page(call));
            }
            self.signed = r.signed;
            self.store_ids = r.store_ids;
            *self.media.borrow_mut() = r.media;
            *self.last.borrow_mut() = r.page;
            if r.rescan {
                self.out.borrow_mut().push(Event::Rescan);
            }
            self.emit_page();
        }
        while let Ok(r) = self.media_rx.try_recv() {
            self.pending.set(self.pending.get().saturating_sub(1));
            self.media_busy.borrow_mut().remove(&(r.id, r.key));
            self.out.borrow_mut().push(Event::Page(r.call));
        }
        std::mem::take(&mut *self.out.borrow_mut())
    }

    /// Queues one media item, or answers at once when the index has no such item.
    fn ask_media(&self, id: &str, key: &str) {
        let item = self.media.borrow().get(id).and_then(|m| m.get(key)).cloned();
        let Some(item) = item else {
            // Echo what the page sent, cut short: it is the page's own string.
            let short = |s: &str| s.chars().take(64).collect::<String>();
            let v = json!({"id": short(id), "key": short(key), "error": "the store has no such picture or page"});
            self.out.borrow_mut().push(Event::Page(media_js(&v)));
            return;
        };
        if !self.media_busy.borrow_mut().insert((id.to_owned(), key.to_owned())) {
            return;
        }
        let job = MediaJob { id: id.to_owned(), key: key.to_owned(), item };
        if self.media_tx.send(job).is_ok() {
            self.pending.set(self.pending.get() + 1);
        }
    }

    fn send(&self, job: Job) {
        if self.tx.send(job).is_ok() {
            self.pending.set(self.pending.get() + 1);
        }
    }

    fn queue_fetch(&self, now: Instant) {
        self.last_fetch.set(Some(now));
        if self.fetching.replace(true) {
            return;
        }
        self.send(Job::Fetch);
        self.emit_page();
    }

    /// The page call for the current state, with busy marks and `loading` while fetching.
    fn emit_page(&self) {
        let mut v = self.last.borrow().clone();
        if self.fetching.get() {
            v["state"] = "loading".into();
        }
        let busy = self.busy.borrow();
        if let Some(list) = v["plugins"].as_array_mut() {
            for p in list {
                let b = p["id"].as_str().is_some_and(|id| busy.contains(id));
                p["busy"] = b.into();
            }
        }
        self.out
            .borrow_mut()
            .push(Event::Page(format!("window.axidps && window.axidps.store && window.axidps.store({v})")));
    }
}

fn make_ctx(signed: &Signed, dev: bool, config: &Path, store_ids: HashSet<String>) -> Ctx {
    Ctx {
        signed: signed.clone(),
        dev,
        dev_key: trust::load_dev_key(config),
        today: today(),
        store_ids,
    }
}

/// The worker's state: the accepted index and everything done with it.
struct Core {
    fetch: Arc<dyn Fetch>,
    keys: Keys,
    config: PathBuf,
    store_dir: PathBuf,
    plugins_dir: PathBuf,
    ui: PathBuf,
    cache: Option<Index>,
    signed: Signed,
    /// The highest `revoked.json` seq seen (`revoked-seq`).
    seq: u64,
    fetched: Option<u64>,
    state: &'static str,
    error: Option<String>,
    /// The last install/update/uninstall failure per plugin.
    errors: HashMap<String, String>,
    /// Record ids whose folder is byte for byte what the store installed (`Record::owns`).
    owned: HashSet<String>,
    /// `<data>/plugin-files`, where plugins keep downloaded files.
    files_root: Option<PathBuf>,
    /// The page call the running job answers.
    call: Option<String>,
    /// This machine's dev key is on the store's tester list: it sees hidden listings and
    /// preview versions.
    tester: bool,
}

impl Core {
    fn load(&mut self) {
        self.seq = std::fs::read_to_string(self.store_dir.join("revoked-seq"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);
        let read = |f: &str| std::fs::read(self.store_dir.join(f));
        if let (Ok(bytes), Ok(sig)) = (read("index.json"), read("index.json.sig")) {
            match index::parse(&bytes, &String::from_utf8_lossy(&sig), &self.keys) {
                Ok(mut idx) => {
                    let (mut signed, log) = Signed::from_index(&idx.raw, &self.keys, self.seq);
                    print_log(&log);
                    signed.cover(&idx.plugins);
                    self.restrict(&mut idx);
                    self.signed = signed;
                    self.cache = Some(idx);
                    self.fetched = std::fs::metadata(self.store_dir.join("index.json"))
                        .and_then(|m| m.modified())
                        .ok()
                        .map(unix_ms);
                    self.state = "ok";
                }
                Err(e) => println!("store: cached index refused: {}", clean(&e)),
            }
        }
    }

    /// Runs one job; true when the plugin folders should be rescanned.
    fn run(&mut self, job: &Job) -> bool {
        match job {
            Job::Show => false,
            Job::FilesSize(id) => {
                let v = json!({"id": id, "size": self.files_size(id)});
                self.call = Some(format!(
                    "window.axidps && window.axidps.storeFilesSize && window.axidps.storeFilesSize({v})"
                ));
                false
            }
            Job::Fetch => self.fetch_index(),
            Job::Install(id) => {
                let r = self.install(id);
                self.done(id, "install", r)
            }
            Job::Replace(id) => {
                let r = self.replace(id);
                self.done(id, "replace", r)
            }
            Job::Uninstall(id, files) => {
                let r = install::uninstall(&self.plugins_dir, &self.store_dir, id);
                if r.is_ok() && *files {
                    self.delete_files(id);
                }
                self.done(id, "uninstall", r)
            }
        }
    }

    /// Removes the plugin's files folder; the id is checked as one safe segment first.
    fn delete_files(&self, id: &str) {
        let Some(root) = &self.files_root else { return };
        match crate::files::Stores::new(root.clone(), 0).folder(id) {
            Ok(dir) => {
                if let Err(e) = std::fs::remove_dir_all(&dir) {
                    if e.kind() != std::io::ErrorKind::NotFound {
                        println!("store: files of {} not deleted: {e}", crate::log_id(id));
                    }
                }
            }
            Err(_) => println!("store: files of {} not deleted: bad id", crate::log_id(id)),
        }
    }

    /// Bytes in the plugin's files folder, None when there is none.
    fn files_size(&self, id: &str) -> Option<u64> {
        let dir = crate::files::Stores::new(self.files_root.clone()?, 0).folder(id).ok()?;
        fn walk(d: &Path) -> u64 {
            std::fs::read_dir(d)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| match e.file_type() {
                    Ok(t) if t.is_dir() => walk(&e.path()),
                    Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
                    _ => 0,
                })
                .sum()
        }
        dir.is_dir().then(|| walk(&dir))
    }

    fn done(&mut self, id: &str, what: &str, r: Result<(), String>) -> bool {
        match r {
            Ok(()) => {
                println!("store: {what} {id} done");
                self.errors.remove(id);
                self.refresh_owned();
                true
            }
            Err(e) => {
                let e = clean(&e);
                println!("store: {what} {id} failed: {e}");
                self.errors.insert(id.to_owned(), e);
                false
            }
        }
    }

    fn fetch_index(&mut self) -> bool {
        let got = self
            .fetch
            .get(INDEX_URL, INDEX_CAP)
            .and_then(|b| Ok((b, self.fetch.get(SIG_URL, SIG_CAP)?)));
        let (bytes, sig) = match got {
            Ok(x) => x,
            Err(e) => {
                println!("store: can't reach the registry: {}", clean(&e));
                self.state = "offline";
                self.error = Some(clean(&format!("can't reach the plugin store: {e}")));
                return false;
            }
        };
        let mut idx = match index::parse(&bytes, &String::from_utf8_lossy(&sig), &self.keys) {
            Ok(i) => i,
            Err(e) => return self.refuse(&format!("the store index was refused: {e}")),
        };
        print_log(&idx.skipped);
        let (signed, log) = Signed::from_index(&idx.raw, &self.keys, self.seq);
        print_log(&log);
        // Never go backwards: an index without a revocation at least as new as the last one
        // seen is an old copy, so the cached one stays.
        if self.seq > 0 && signed.revoked.is_none() {
            return self.refuse(&format!(
                "the store sent an index older than the last revocation seen (seq {}); \
                 keeping the cached one",
                self.seq
            ));
        }
        let before = self.decisions();
        if let Err(e) = self.save_cache(&bytes, &sig) {
            println!("store: can't save the index: {}", clean(&e));
        }
        let seq = signed.revoked.as_ref().map_or(0, |r| r.seq);
        if seq > self.seq {
            match write_atomic(&self.store_dir, "revoked-seq", seq.to_string().as_bytes()) {
                Ok(()) => self.seq = seq,
                Err(e) => println!("store: can't save revoked-seq: {}", clean(&e)),
            }
        }
        let mut signed = signed;
        signed.cover(&idx.plugins);
        self.restrict(&mut idx);
        self.cache = Some(idx);
        self.signed = signed;
        self.fetched = Some(now_ms());
        self.state = "ok";
        self.error = None;
        let updated = self.auto_update();
        updated || self.decisions() != before
    }

    /// Drops what this player may not see (`Index::restrict`). Trust is worked out before this,
    /// from the whole index, so it never depends on the tester list.
    fn restrict(&mut self, idx: &mut Index) {
        self.tester = idx.is_tester(trust::load_dev_key(&self.config));
        let installed = Record::load(&self.store_dir)
            .plugins
            .into_iter()
            .map(|(id, r)| (id, r.version))
            .collect();
        idx.restrict(self.tester, &installed);
    }

    fn refuse(&mut self, why: &str) -> bool {
        let why = clean(why);
        println!("store: {why}");
        self.state = "error";
        self.error = Some(why);
        false
    }

    fn save_cache(&self, bytes: &[u8], sig: &[u8]) -> Result<(), String> {
        write_atomic(&self.store_dir, "index.json", bytes)?;
        write_atomic(&self.store_dir, "index.json.sig", sig)
    }

    /// Store installs the store still owns: an edited, replaced or missing folder isn't one.
    fn refresh_owned(&mut self) {
        let record = Record::load(&self.store_dir);
        self.owned = record
            .plugins
            .keys()
            .filter(|id| record.owns(id, &self.plugins_dir.join(id)))
            .cloned()
            .collect();
    }

    fn store_ids(&self) -> HashSet<String> {
        self.owned.clone()
    }

    fn ctx(&self) -> Ctx {
        make_ctx(&self.signed, crate::saved_dev(&self.ui), &self.config, self.store_ids())
    }

    /// The player folder's plugins as trusted now.
    fn scan(&self) -> Vec<scan::Plugin> {
        scan::scan_trusted(Path::new(""), &self.plugins_dir, &self.ctx()).0
    }

    /// Each player plugin's trust decision, by folder.
    fn decisions(&self) -> BTreeMap<String, Decision> {
        self.scan().into_iter().map(|p| (p.folder, p.trust)).collect()
    }

    fn listing(&self, id: &str) -> Option<&Listing> {
        self.cache.as_ref()?.plugins.iter().find(|l| l.id == id)
    }

    /// The version to install for `id`, or why there is none.
    fn offered(&self, id: &str) -> Result<(Listing, Version), String> {
        let l = supported(self.listing(id).ok_or_else(|| format!("{id} isn't in the store"))?);
        if l.versions.is_empty() {
            return Err(unsupported_reason(self.listing(id).unwrap_or(&l)).into());
        }
        let v = l.offer(&self.signed).ok_or("it was withdrawn from the store")?.clone();
        Ok((l, v))
    }

    fn install(&self, id: &str) -> Result<(), String> {
        let (_, v) = self.offered(id)?;
        self.download_install(id, &v)
    }

    fn download_install(&self, id: &str, v: &Version) -> Result<(), String> {
        let zip = self.download(v)?;
        install::install(&self.plugins_dir, &self.store_dir, id, v, &zip)
    }

    /// Installs the offered version over the player's own folder, keeping theirs.
    fn replace(&self, id: &str) -> Result<(), String> {
        let (_, v) = self.offered(id)?;
        let zip = self.download(&v)?;
        let kept = install::install_replacing(&self.plugins_dir, &self.store_dir, id, &v, &zip)?;
        let name = kept.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        println!("store: kept the player's {id} as store/replaced/{}", clean(&name));
        Ok(())
    }

    fn download(&self, v: &Version) -> Result<Vec<u8>, String> {
        if !registry_url(&v.url) {
            return Err("its download isn't on the plugin store".into());
        }
        self.fetch.get(&v.url, ZIP_CAP).map_err(|e| format!("download failed: {e}"))
    }

    /// Updates store installs whose newer version asks for nothing new and keeps the same trust
    /// level, unless the player turned that off. True if anything was installed.
    fn auto_update(&mut self) -> bool {
        let on = crate::saved_ui(&self.ui)
            .and_then(|v| v.get("storeAutoUpdate").cloned())
            != Some(Value::Bool(false));
        if !on {
            return false;
        }
        let plugins = self.scan();
        let record = Record::load(&self.store_dir);
        let mut any = false;
        for (id, have) in &record.plugins {
            let Some(p) = plugins.iter().find(|p| p.store && p.folder == *id) else { continue };
            let Some(m) = p.manifest.as_ref().filter(|m| m.id == *id) else { continue };
            let Ok((l, new)) = self.offered(id) else { continue };
            if !newer(&new.version, &have.version) {
                continue;
            }
            let level = l.cleared(&new, &self.signed).unwrap_or(Trust::Unverified);
            if !install::auto_update_ok(m, p.trust.level, &new, level) {
                println!("store: {id} {} needs the player's OK to update", new.version);
                continue;
            }
            let r = self.download_install(id, &new);
            any |= self.done(id, &format!("update to {}", new.version), r);
        }
        any
    }

    /// Every listing's media by key, for the page's `{"media": id, "key": key}` asks.
    fn media_table(&self) -> MediaTable {
        self.cache
            .iter()
            .flat_map(|c| &c.plugins)
            .map(|l| {
                let items = media_items(l)
                    .into_iter()
                    .map(|(key, media, readme)| (key, Item { media, repo: l.repo.clone(), readme }))
                    .collect();
                (l.id.clone(), items)
            })
            .collect()
    }

    /// The `axidps.store(...)` payload (busy marks are the main thread's).
    fn page(&self) -> Value {
        let record = Record::load(&self.store_dir);
        let player = scan::scan_trusted(Path::new(""), &self.plugins_dir, &Ctx::none()).0;
        let mut list = Vec::new();
        for raw in self.cache.iter().flat_map(|c| &c.plugins) {
            let id = &raw.id;
            let has_folder = self.plugins_dir.join(id).symlink_metadata().is_ok();
            // Installed only while the folder is byte for byte the store's: a missing one is
            // offered again, an edited or replaced one is the player's.
            let owned = self.owned.contains(id);
            let installed = record.plugins.get(id).filter(|_| owned).map(|i| i.version.clone());
            let hand = !owned
                && (has_folder || player.iter().any(|p| p.manifest.as_ref().is_some_and(|m| m.id == *id)));
            let l = supported(raw);
            let offer = l.offer(&self.signed);
            if l.versions.is_empty() || offer.is_some() || installed.is_some() {
                // Shown: offered, needs a newer axidps, or installed (and so uninstallable).
            } else {
                continue;
            }
            let shown = offer.or(raw.versions.last());
            let update = match (offer, &installed) {
                (Some(o), Some(i)) if newer(&o.version, i) => Some(o.version.clone()),
                _ => None,
            };
            let contents = shown.and_then(|s| s.contents.as_ref()).map(|c| {
                json!({"windows": c.windows, "cursors": c.cursors, "fonts": c.fonts, "themes": c.themes})
            });
            // No code: the pack has no windows and asks for nothing.
            let no_code = shown.is_some_and(|s| {
                s.permissions.is_empty() && s.contents.as_ref().is_some_and(|c| c.windows == 0)
            });
            let mut v = json!({
                "id": id, "name": raw.name, "author": raw.author, "description": raw.description,
                "icon": raw.icon, "repo": raw.repo, "media": media_json(raw), "tags": raw.tags,
                "popularity": raw.popularity, "listed": raw.listed,
                "version": shown.map(|s| s.version.clone()),
                "trust": offer.and_then(|o| l.cleared(o, &self.signed)).unwrap_or(Trust::Unverified).as_str(),
                "awaiting": l.awaiting_review(&self.signed),
                "permissions": shown.map(|s| s.permissions.clone()).unwrap_or_default(),
                "network": shown.map(|s| s.network.clone()).unwrap_or_default(),
                "installed": installed, "handInstalled": hand, "update": update, "busy": false,
                "hidden": raw.hidden, "preview": shown.is_some_and(|s| s.preview),
                "contents": contents, "noCode": no_code,
            });
            let error = self.errors.get(id).cloned().or_else(|| {
                if l.versions.is_empty() { Some(unsupported_reason(raw).to_owned()) } else { None }
            });
            if let Some(e) = error {
                v["error"] = e.into();
            }
            list.push(v);
        }
        let mut v = json!({"state": self.state, "fetched": self.fetched, "plugins": list, "tester": self.tester});
        if let Some(e) = &self.error {
            v["error"] = e.clone().into();
        }
        v
    }
}

/// `l`'s media under the keys the page asks with, and whether each is the README.
fn media_items(l: &Listing) -> Vec<(String, Media, bool)> {
    let mut v = Vec::new();
    if let Some(t) = &l.thumbnail {
        v.push(("thumb".to_owned(), t.clone(), false));
    }
    for (i, s) in l.screenshots.iter().enumerate() {
        v.push((format!("shot{i}"), s.clone(), false));
    }
    for (i, c) in l.cursor_media.iter().enumerate() {
        v.push((format!("cursor{i}"), c.clone(), false));
    }
    if let Some(r) = &l.readme {
        v.push(("readme".to_owned(), r.media.clone(), true));
        for (i, (_, m)) in r.images.iter().enumerate() {
            v.push((format!("img{i}"), m.clone(), false));
        }
    }
    v
}

/// A plugin item's `media`: the keys to ask for (same naming as [`media_items`]).
fn media_json(l: &Listing) -> Value {
    let images: serde_json::Map<String, Value> = l
        .readme
        .iter()
        .flat_map(|r| r.images.iter().enumerate())
        .map(|(i, (src, _))| (src.clone(), format!("img{i}").into()))
        .collect();
    json!({
        "thumbnail": l.thumbnail.as_ref().map(|_| "thumb"),
        "screenshots": (0..l.screenshots.len()).map(|i| format!("shot{i}")).collect::<Vec<_>>(),
        "cursors": (0..l.cursor_media.len()).map(|i| format!("cursor{i}")).collect::<Vec<_>>(),
        "readme": l.readme.as_ref().map(|_| "readme"),
        "readmeImages": images,
    })
}

/// One media file: from `<dir>/<sha256>` when that still hashes right, else downloaded from the
/// listing's repo, checked against the index's size and hash, and cached.
fn load_media(fetch: &dyn Fetch, dir: &Path, job: &MediaJob) -> Result<Vec<u8>, String> {
    let m = &job.item.media;
    let what = |e: &str| format!("{} {}: {e}", crate::log_id(&job.id), clean(&job.key));
    // The index only holds 64-hex hashes, so this is a plain file name.
    let path = dir.join(&m.sha256);
    if let Ok(bytes) = std::fs::read(&path) {
        if install::sha256_hex(&bytes) == m.sha256 {
            return Ok(bytes);
        }
        println!("store: media {}", what("cached copy is damaged; fetching it again"));
        let _ = std::fs::remove_file(&path);
    }
    let cap = if job.item.readme { MAX_README } else { MAX_IMAGE };
    if !index::media_url_ok(&m.url, &job.item.repo) {
        println!("store: media {}", what("not on raw.githubusercontent.com under the plugin's repo"));
        return Err("it isn't in the plugin's repo".into());
    }
    if m.size > cap {
        return Err("it's too big to show".into());
    }
    let bytes = fetch.get(&m.url, m.size as usize).map_err(|e| {
        println!("store: media {}", what(&clean(&e)));
        "can't download it right now".to_owned()
    })?;
    if bytes.len() as u64 > m.size {
        println!("store: media {}", what("bigger than the index says"));
        return Err("it's bigger than the store said".into());
    }
    if install::sha256_hex(&bytes) != m.sha256 {
        println!("store: media {}", what("SHA-256 doesn't match the index"));
        return Err("it doesn't match the store's copy".into());
    }
    if let Err(e) = write_atomic(dir, &m.sha256, &bytes) {
        println!("store: media {}", what(&format!("can't cache it: {}", clean(&e))));
    }
    Ok(bytes)
}

const CUR_ERROR: &str = "it isn't a cursor AxiDPS can show";

/// The page call answering `job`: a `data:` URL for an image, the text for a README, or why not.
fn media_call(job: &MediaJob, got: Result<Vec<u8>, String>) -> String {
    let mut v = json!({"id": job.id, "key": job.key});
    match got {
        Err(e) => v["error"] = e.into(),
        Ok(b) if job.item.readme => v["text"] = String::from_utf8_lossy(&b).into_owned().into(),
        Ok(b) if index::extension(&job.item.media.url).as_deref() == Some("cur") => {
            // A page can't draw a .cur: answer its best image near 32 px as a PNG.
            match axidps_cursors::image::decode(&b, "cur") {
                Ok(images) => {
                    let img = axidps_cursors::image::pick(&images, 32).or_else(|| images.iter().max_by_key(|i| i.w * i.h));
                    match img {
                        Some(img) => v["data"] = axidps_cursors::image::png_data_url(img).into(),
                        None => v["error"] = CUR_ERROR.into(),
                    }
                }
                Err(e) => {
                    println!("store: media {} {}: {}", crate::log_id(&job.id), clean(&job.key), clean(&e));
                    v["error"] = CUR_ERROR.into();
                }
            }
        }
        Ok(b) => {
            use base64::Engine;
            let mime = match index::extension(&job.item.media.url).as_deref() {
                Some("png") => "image/png",
                Some("jpg" | "jpeg") => "image/jpeg",
                Some("webp") => "image/webp",
                Some("gif") => "image/gif",
                _ => "application/octet-stream",
            };
            let b64 = base64::engine::general_purpose::STANDARD.encode(&b);
            v["data"] = format!("data:{mime};base64,{b64}").into();
        }
    }
    media_js(&v)
}

fn media_js(v: &Value) -> String {
    format!("window.axidps && window.axidps.storeMedia && window.axidps.storeMedia({v})")
}

/// `l` with only the versions this build can load.
fn supported(l: &Listing) -> Listing {
    let mut l = l.clone();
    l.versions.retain(|v| api_supported(v.api));
    l
}

/// Why none of `l`'s versions load here: a newer axidps if any version is past [`MAX_API`],
/// else they are all for an api this build no longer loads.
fn unsupported_reason(l: &Listing) -> &'static str {
    if l.versions.iter().any(|v| v.api > MAX_API) { NEEDS_NEWER } else { API_TOO_OLD }
}

/// `a` is a newer semantic version than `b`.
fn newer(a: &str, b: &str) -> bool {
    match (semver::Version::parse(a), semver::Version::parse(b)) {
        (Ok(a), Ok(b)) => a > b,
        _ => false,
    }
}

/// A download from the registry's own releases: nothing that could resolve elsewhere. Mirrors
/// are tagged `<id>@<version>`; the `@` only ever follows the fixed host prefix.
fn registry_url(url: &str) -> bool {
    url.strip_prefix(PACKAGE_PREFIX).is_some_and(|rest| {
        !rest.is_empty()
            && !rest.contains("..")
            && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._/+@".contains(&b))
    })
}

fn print_log(lines: &[String]) {
    for l in lines {
        println!("store: {}", clean(l));
    }
}

/// Writes `dir/name` through a temp file renamed over it.
fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let err = |e: std::io::Error| format!("{}: {e}", dir.join(name).display());
    std::fs::create_dir_all(dir).map_err(err)?;
    let tmp = dir.join(format!(".{name}.tmp-{}", std::process::id()));
    let w = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&tmp, dir.join(name))
    };
    w().map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        err(e)
    })
}

fn unix_ms(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn now_ms() -> u64 {
    unix_ms(SystemTime::now())
}

/// Today, UTC, `YYYY-MM-DD`.
fn today() -> String {
    let days = (now_ms() / 86_400_000) as i64;
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The proleptic Gregorian date `days` after 1970-01-01 (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axidps_plugins::sign::{canonical, key_id};
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use ed25519_dalek::{Signer, SigningKey};
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    const ID: &str = "someone.card";

    fn key() -> SigningKey {
        SigningKey::from_bytes(&[7u8; 32])
    }

    fn keys() -> Keys {
        let pk = key().verifying_key().to_bytes();
        Keys { approvers: vec![pk], index: vec![pk] }
    }

    /// Canned downloads by URL; anything else is "offline". Remembers every URL asked for.
    #[derive(Clone, Default)]
    struct Net(Arc<Mutex<HashMap<String, Vec<u8>>>>, Arc<Mutex<Vec<String>>>);

    impl Net {
        fn set(&self, url: &str, bytes: Vec<u8>) {
            self.0.lock().unwrap().insert(url.into(), bytes);
        }
        /// How many times `url` was fetched.
        fn hits(&self, url: &str) -> usize {
            self.1.lock().unwrap().iter().filter(|u| *u == url).count()
        }
        fn clear(&self) {
            self.0.lock().unwrap().clear();
        }
    }

    impl Fetch for Net {
        fn get(&self, url: &str, cap: usize) -> Result<Vec<u8>, String> {
            self.1.lock().unwrap().push(url.into());
            let b = self.0.lock().unwrap().get(url).cloned().ok_or("offline")?;
            if b.len() > cap {
                return Err("too big".into());
            }
            Ok(b)
        }
    }

    struct T {
        _t: tempfile::TempDir,
        config: PathBuf,
        plugins: PathBuf,
        ui: PathBuf,
        net: Net,
    }

    fn t() -> T {
        let t = tempfile::tempdir().unwrap();
        let config = t.path().to_path_buf();
        T { plugins: config.join("plugins"), ui: config.join("ui.json"), config, net: Net::default(), _t: t }
    }

    impl T {
        fn store(&self) -> Store {
            Store::open_with_files(
                &self.config,
                &self.plugins,
                &self.ui,
                keys(),
                Box::new(self.net.clone()),
                Some(self.config.join("plugin-files")),
            )
        }

        /// A package for `ID` `version` asking for `network`, downloadable; its index entry.
        fn publish(&self, version: &str, network: &[&str]) -> Value {
            self.publish_as(version, &["fight"], network)
        }

        /// As `publish`, asking for `permissions` too.
        fn publish_as(&self, version: &str, permissions: &[&str], network: &[&str]) -> Value {
            let manifest = json!({
                "id": ID, "name": "Card", "version": version, "api": 1,
                "permissions": permissions, "network": network,
                "windows": [{"id": "card", "title": "Card", "entry": "card.html"}],
            });
            let files: Vec<(String, Vec<u8>)> = vec![
                (axidps_plugins::MANIFEST_FILE.into(), manifest.to_string().into_bytes()),
                ("card.html".into(), format!("<p>{version}</p>").into_bytes()),
            ];
            let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            for (name, bytes) in &files {
                w.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
                w.write_all(bytes).unwrap();
            }
            let zip = w.finish().unwrap().into_inner();
            let url = format!("{PACKAGE_PREFIX}{ID}-{version}/package.zip");
            let v = json!({
                "version": version, "url": url, "sha256": install::sha256_hex(&zip),
                "tree": axidps_plugins::tree::hex(&axidps_plugins::tree::hash_files(&files)),
                "permissions": permissions, "network": network, "api": 1,
            });
            self.net.set(&url, zip);
            v
        }

        /// Serves an index listing `versions` of `ID` with `extra` top-level fields, signed.
        fn serve(&self, versions: Vec<Value>, extra: Value) {
            self.serve_with(versions, json!({}), extra)
        }

        /// As `serve`, with `fields` added to the listing.
        fn serve_with(&self, versions: Vec<Value>, fields: Value, extra: Value) {
            let mut l = json!({"id": ID, "name": "Card", "author": "someone", "versions": versions});
            for (k, x) in fields.as_object().unwrap() {
                l[k] = x.clone();
            }
            let mut v = json!({"generated": "2026-11-26T00:00:00Z", "plugins": [l]});
            for (k, x) in extra.as_object().unwrap() {
                v[k] = x.clone();
            }
            let bytes = serde_json::to_vec(&v).unwrap();
            let mut msg = index::INDEX_PREFIX.as_bytes().to_vec();
            msg.extend_from_slice(&bytes);
            self.net.set(SIG_URL, STANDARD.encode(key().sign(&msg).to_bytes()).into_bytes());
            self.net.set(INDEX_URL, bytes);
        }

        fn saved(&self, v: Value) {
            std::fs::write(&self.ui, v.to_string()).unwrap();
        }

        fn record(&self) -> Record {
            Record::load(&self.config.join("store"))
        }
    }

    fn approver_signed(kind: &str, mut o: Value) -> Value {
        o["approver"] = key_id(&key().verifying_key().to_bytes()).into();
        let msg = format!("axidps-{kind}-v1\n{}", canonical(&o).unwrap());
        o["sig"] = STANDARD.encode(key().sign(msg.as_bytes()).to_bytes()).into();
        o
    }

    fn approval(v: &Value) -> Value {
        approver_signed(
            "approval",
            json!({"id": ID, "version": v["version"], "tree": v["tree"], "verified": true, "grant": []}),
        )
    }

    fn revoked(seq: u64, ids: Value) -> Value {
        approver_signed(
            "revoked",
            json!({"seq": seq, "versions": [], "verifications": [], "ids": ids, "passes": []}),
        )
    }

    /// Everything the store says until its jobs are all answered.
    fn settle(s: &mut Store) -> Vec<Event> {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut out = Vec::new();
        loop {
            out.extend(s.poll());
            if s.pending.get() == 0 {
                return out;
            }
            assert!(Instant::now() < deadline, "store worker didn't answer");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn page(events: &[Event]) -> Value {
        let call = events
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::Page(p) => Some(p),
                Event::Rescan => None,
            })
            .expect("a page call");
        let json = call
            .strip_prefix("window.axidps && window.axidps.store && window.axidps.store(")
            .and_then(|c| c.strip_suffix(')'))
            .unwrap();
        serde_json::from_str(json).unwrap()
    }

    /// The `axidps.storeMedia(...)` calls in `events`.
    fn media_replies(events: &[Event]) -> Vec<Value> {
        events
            .iter()
            .filter_map(|e| match e {
                Event::Page(p) => p
                    .strip_prefix("window.axidps && window.axidps.storeMedia && window.axidps.storeMedia(")
                    .and_then(|c| c.strip_suffix(')'))
                    .map(|j| serde_json::from_str(j).unwrap()),
                Event::Rescan => None,
            })
            .collect()
    }

    fn rescans(events: &[Event]) -> usize {
        events.iter().filter(|e| matches!(e, Event::Rescan)).count()
    }

    fn ask(s: &mut Store, msg: Value) -> Vec<Event> {
        s.request(&msg);
        settle(s)
    }

    fn card(p: &Value) -> &Value {
        p["plugins"].as_array().unwrap().iter().find(|c| c["id"] == ID).expect("the card")
    }

    #[test]
    fn cache_used_when_offline() {
        let t = t();
        let v = t.publish("1.0.0", &[]);
        t.serve(vec![v.clone()], json!({"approvals": [approval(&v)]}));
        let mut s = t.store();
        let p = page(&ask(&mut s, json!("refresh")));
        assert_eq!(p["state"], "ok");
        assert_eq!(card(&p)["trust"], "verified");
        drop(s);

        // Restarted with no network: the cache lists it, and a fetch keeps it.
        t.net.clear();
        let mut s = t.store();
        assert_eq!(s.ctx(false).signed.approvals.len(), 1, "approvals from the cache");
        let p = page(&ask(&mut s, json!("refresh")));
        assert_eq!(p["state"], "offline");
        assert!(p["error"].is_string());
        assert!(p["fetched"].is_u64());
        assert_eq!(card(&p)["version"], "1.0.0");
        assert_eq!(card(&p)["trust"], "verified");
    }

    #[test]
    fn no_cache_reports_offline() {
        let t = t();
        let mut s = t.store();
        s.tick(Instant::now());
        let ev = settle(&mut s);
        let first = match &ev[0] {
            Event::Page(p) => p.clone(),
            Event::Rescan => panic!("no rescan"),
        };
        assert!(first.contains("\"loading\""), "{first}");
        let p = page(&ev);
        assert_eq!(p["state"], "offline");
        assert_eq!(p["fetched"], Value::Null);
        assert_eq!(p["plugins"], json!([]));
        assert_eq!(rescans(&ev), 0);
        // The hourly clock: no second fetch straight away.
        s.tick(Instant::now());
        assert!(s.poll().is_empty());
        s.tick(Instant::now() + FETCH_EVERY);
        assert!(!settle(&mut s).is_empty());
    }

    #[test]
    fn page_json_carries_popularity_and_listed() {
        let t = t();
        let v = t.publish("1.0.0", &[]);
        let approvals = json!({"approvals": [approval(&v)]});
        t.serve_with(
            vec![v.clone()],
            json!({"popularity": 12, "listed": "2026-12-01T10:00:00Z"}),
            approvals.clone(),
        );
        let mut s = t.store();
        let p = page(&ask(&mut s, json!("refresh")));
        assert_eq!(card(&p)["popularity"], 12);
        assert_eq!(card(&p)["listed"], "2026-12-01T10:00:00Z");

        // A listing without either field: 0 and null.
        t.serve(vec![v], approvals);
        let p = page(&ask(&mut s, json!("refresh")));
        assert_eq!(card(&p)["popularity"], 0);
        assert_eq!(card(&p)["listed"], Value::Null);
    }

    #[test]
    fn bad_signature_keeps_old_cache() {
        let t = t();
        let v = t.publish("1.0.0", &[]);
        t.serve(vec![v.clone()], json!({}));
        let mut s = t.store();
        ask(&mut s, json!("refresh"));
        let cached = std::fs::read(t.config.join("store/index.json")).unwrap();

        let v2 = t.publish("2.0.0", &[]);
        t.serve(vec![v, v2], json!({}));
        t.net.set(SIG_URL, STANDARD.encode([0u8; 64]).into_bytes());
        let p = page(&ask(&mut s, json!("refresh")));
        assert_eq!(p["state"], "error");
        assert!(p["error"].as_str().unwrap().contains("refused"), "{p}");
        assert_eq!(card(&p)["version"], "1.0.0");
        assert_eq!(std::fs::read(t.config.join("store/index.json")).unwrap(), cached);
    }

    #[test]
    fn stale_index_is_refused_whole() {
        let t = t();
        let v = t.publish("1.0.0", &[]);
        t.serve(vec![v.clone()], json!({"approvals": [approval(&v)], "revoked": revoked(5, json!([]))}));
        let mut s = t.store();
        ask(&mut s, json!("refresh"));
        assert_eq!(std::fs::read_to_string(t.config.join("store/revoked-seq")).unwrap(), "5");
        let cached = std::fs::read(t.config.join("store/index.json")).unwrap();

        // A replayed older copy (seq 3), and one with no revocation at all: both refused.
        for extra in [json!({"revoked": revoked(3, json!([]))}), json!({})] {
            let v2 = t.publish("2.0.0", &[]);
            t.serve(vec![v.clone(), v2], extra);
            let p = page(&ask(&mut s, json!("refresh")));
            assert_eq!(p["state"], "error", "{p}");
            assert_eq!(card(&p)["version"], "1.0.0");
            assert_eq!(card(&p)["trust"], "verified");
            assert_eq!(std::fs::read(t.config.join("store/index.json")).unwrap(), cached);
        }
    }

    #[test]
    fn revocation_triggers_rescan() {
        let t = t();
        let v = t.publish("1.0.0", &[]);
        t.serve(vec![v.clone()], json!({"approvals": [approval(&v)]}));
        let mut s = t.store();
        ask(&mut s, json!("refresh"));
        let ev = ask(&mut s, json!({"install": ID}));
        assert_eq!(rescans(&ev), 1, "an install changes files");
        assert_eq!(card(&page(&ev))["installed"], "1.0.0");
        assert!(s.ctx(false).store_ids.contains(ID));

        // The same index again: nothing changed, no rescan.
        assert_eq!(rescans(&ask(&mut s, json!("refresh"))), 0);

        t.serve(
            vec![v.clone()],
            json!({"approvals": [approval(&v)], "revoked": revoked(2, json!([{"id": ID, "reason": "malware"}]))}),
        );
        let ev = ask(&mut s, json!("refresh"));
        assert_eq!(rescans(&ev), 1);
        let ctx = s.ctx(false);
        let (list, _) = scan::scan_trusted(Path::new(""), &t.plugins, &ctx);
        assert_eq!(list[0].trust.level, Trust::Revoked);
        assert_eq!(std::fs::read_to_string(t.config.join("store/revoked-seq")).unwrap(), "2");
        // Still listed while installed, so it can be uninstalled.
        assert_eq!(card(&page(&ev))["installed"], "1.0.0");
        let ev = ask(&mut s, json!({"uninstall": ID}));
        assert_eq!(rescans(&ev), 1);
        assert!(!t.plugins.join(ID).exists());
        assert_eq!(page(&ev)["plugins"], json!([]), "pulled and not installed: not listed");
    }

    /// What the host answers to `{"filesSize": ID}`: the `size` of the page call.
    fn files_size(s: &mut Store) -> Value {
        let ev = ask(s, json!({"filesSize": ID}));
        let call = ev
            .iter()
            .find_map(|e| match e {
                Event::Page(p) if p.contains("storeFilesSize") => Some(p.clone()),
                _ => None,
            })
            .expect("a storeFilesSize call");
        let json = &call[call.find("storeFilesSize({").unwrap() + "storeFilesSize(".len()..call.len() - 1];
        let v: Value = serde_json::from_str(json).unwrap();
        assert_eq!(v["id"], ID);
        v["size"].clone()
    }

    #[test]
    fn uninstall_deletes_files_only_when_asked() {
        for (msg, kept) in [
            (json!({"uninstall": ID, "deleteFiles": true}), false),
            (json!({"uninstall": ID, "deleteFiles": false}), true),
            (json!({"uninstall": ID}), true),
        ] {
            let t = t();
            let v = t.publish("1.0.0", &[]);
            t.serve(vec![v], json!({}));
            let mut s = t.store();
            ask(&mut s, json!("refresh"));
            ask(&mut s, json!({"install": ID}));
            assert_eq!(files_size(&mut s), json!(null), "no folder: no size");
            let dir = t.config.join("plugin-files").join(ID);
            std::fs::create_dir_all(dir.join("sub")).unwrap();
            std::fs::write(dir.join("sub/a.bin"), [0u8; 1500]).unwrap();
            std::fs::write(dir.join("b.bin"), [0u8; 20]).unwrap();
            let other = t.config.join("plugin-files").join("other.plugin");
            std::fs::create_dir_all(&other).unwrap();
            assert_eq!(files_size(&mut s), json!(1520));
            std::fs::remove_file(dir.join("b.bin")).unwrap();
            std::fs::remove_file(dir.join("sub/a.bin")).unwrap();
            assert_eq!(files_size(&mut s), json!(0), "an empty folder is still a folder");
            std::fs::write(dir.join("b.bin"), [0u8; 20]).unwrap();
            std::fs::write(dir.join("sub/a.bin"), [0u8; 1500]).unwrap();
            ask(&mut s, msg);
            assert!(!t.plugins.join(ID).exists());
            assert_eq!(dir.exists(), kept);
            assert!(other.exists(), "another plugin's files stay");
        }
    }

    #[test]
    fn uninstall_never_deletes_outside_the_files_folder() {
        let t = t();
        let outside = t.config.join("plugin-files").join("keep");
        std::fs::create_dir_all(&outside).unwrap();
        let mut s = t.store();
        for id in ["..", "a/../keep", "..\\keep", ""] {
            ask(&mut s, json!({"uninstall": id, "deleteFiles": true}));
        }
        assert!(outside.exists());
        assert!(t.config.join("plugin-files").exists());
    }

    #[test]
    fn auto_update_respects_setting_and_rules() {
        let t = t();
        let v1 = t.publish("1.0.0", &[]);
        t.serve(vec![v1.clone()], json!({}));
        let mut s = t.store();
        ask(&mut s, json!("refresh"));
        ask(&mut s, json!({"install": ID}));

        // Turned off: 1.1.0 is offered as an update, not installed.
        t.saved(json!({"storeAutoUpdate": false}));
        let v11 = t.publish("1.1.0", &[]);
        t.serve(vec![v1.clone(), v11.clone()], json!({}));
        let ev = ask(&mut s, json!("refresh"));
        assert_eq!(t.record().plugins[ID].version, "1.0.0");
        assert_eq!(card(&page(&ev))["update"], "1.1.0");
        assert_eq!(rescans(&ev), 0);

        // On (the default): installed, and the page reloads it.
        t.saved(json!({}));
        let ev = ask(&mut s, json!("refresh"));
        assert_eq!(t.record().plugins[ID].version, "1.1.0");
        assert_eq!(rescans(&ev), 1);
        assert_eq!(card(&page(&ev))["installed"], "1.1.0");
        assert_eq!(card(&page(&ev))["update"], Value::Null);

        // 1.2.0 asks for a network host: the player must OK it.
        let v12 = t.publish("1.2.0", &["api.example.com"]);
        t.serve(vec![v1.clone(), v11.clone(), v12.clone()], json!({}));
        let ev = ask(&mut s, json!("refresh"));
        assert_eq!(t.record().plugins[ID].version, "1.1.0");
        assert_eq!(card(&page(&ev))["update"], "1.2.0");

        // 1.3.0 asks for nothing new but becomes Verified: a different trust level, so it asks.
        let v13 = t.publish("1.3.0", &[]);
        t.serve(vec![v1, v11, v12, v13.clone()], json!({"approvals": [approval(&v13)]}));
        ask(&mut s, json!("refresh"));
        assert_eq!(t.record().plugins[ID].version, "1.1.0");

        // The player's OK.
        let ev = ask(&mut s, json!({"update": ID}));
        assert_eq!(t.record().plugins[ID].version, "1.3.0");
        assert_eq!(rescans(&ev), 1);
    }

    #[test]
    fn testers_see_previews_and_follow_them_to_the_release() {
        let t = t();
        let v1 = t.publish("1.0.0", &[]);
        let b1 = t.publish("1.1.0-beta.1", &[]);
        let previews = |p: Vec<Value>| json!({"preview_versions": p});
        t.serve_with(vec![v1.clone()], previews(vec![b1.clone()]), json!({}));

        // Not a tester: the preview isn't there.
        let mut s = t.store();
        let ev = ask(&mut s, json!("refresh"));
        assert_eq!(page(&ev)["tester"], false);
        assert_eq!(card(&page(&ev))["version"], "1.0.0");
        assert_eq!(card(&page(&ev))["preview"], false);

        // On the list: offered the preview, and auto-update goes beta.1 -> beta.2 -> release.
        let pk = trust::make_dev_key(&t.config).unwrap();
        let testers = json!({"testers": [{"login": "tester", "key": STANDARD.encode(pk)}]});
        t.serve_with(vec![v1.clone()], previews(vec![b1.clone()]), testers.clone());
        let ev = ask(&mut s, json!("refresh"));
        assert_eq!(page(&ev)["tester"], true);
        assert_eq!(card(&page(&ev))["version"], "1.1.0-beta.1");
        assert_eq!(card(&page(&ev))["preview"], true);
        ask(&mut s, json!({"install": ID}));
        assert_eq!(t.record().plugins[ID].version, "1.1.0-beta.1");
        let b2 = t.publish("1.1.0-beta.2", &[]);
        t.serve_with(vec![v1.clone()], previews(vec![b1.clone(), b2.clone()]), testers.clone());
        ask(&mut s, json!("refresh"));
        assert_eq!(t.record().plugins[ID].version, "1.1.0-beta.2");
        let r = t.publish("1.1.0", &[]);
        t.serve_with(vec![v1.clone(), r.clone()], previews(vec![b1.clone(), b2.clone()]), testers);
        ask(&mut s, json!("refresh"));
        assert_eq!(t.record().plugins[ID].version, "1.1.0");
    }

    #[test]
    fn hidden_listing_only_for_testers_and_kept_when_installed() {
        let t = t();
        let v1 = t.publish("0.1.0", &[]);
        let hide = |versions: Vec<Value>, extra: Value| {
            let mut e = extra;
            e["preview"] = json!([{"id": ID, "name": "Card", "versions": versions}]);
            t.serve_with(vec![], json!({}), e);
        };
        // serve_with's public listing has no versions: skipped, so only the hidden one remains.
        hide(vec![v1.clone()], json!({}));
        let mut s = t.store();
        let ev = ask(&mut s, json!("refresh"));
        assert!(page(&ev)["plugins"].as_array().unwrap().is_empty(), "{}", page(&ev));

        let pk = trust::make_dev_key(&t.config).unwrap();
        let testers = json!({"testers": [{"login": "tester", "key": STANDARD.encode(pk)}]});
        hide(vec![v1.clone()], testers);
        let ev = ask(&mut s, json!("refresh"));
        assert_eq!(card(&page(&ev))["hidden"], true);
        ask(&mut s, json!({"install": ID}));

        // Off the list: still shown (installed, so uninstallable), and nothing newer installs.
        let v2 = t.publish("0.2.0", &[]);
        hide(vec![v1, v2], json!({}));
        let ev = ask(&mut s, json!("refresh"));
        assert_eq!(page(&ev)["tester"], false);
        assert_eq!(card(&page(&ev))["installed"], "0.1.0");
        assert_eq!(card(&page(&ev))["update"], Value::Null);
        assert_eq!(t.record().plugins[ID].version, "0.1.0");
    }

    fn standing(grant: &[&str]) -> Value {
        approver_signed("standing", json!({"id": ID, "grant": grant, "signed": "2026-11-27"}))
    }

    #[test]
    fn card_trust_approved_under_standing() {
        let t = t();
        let v = t.publish_as("1.0.0", &["fight", "textures"], &[]);
        t.serve(vec![v], json!({"standing": [standing(&["textures"])]}));
        let mut s = t.store();
        let p = page(&ask(&mut s, json!("refresh")));
        assert_eq!(card(&p)["trust"], "approved");
    }

    #[test]
    fn auto_update_installs_standing_covered_bump() {
        let t = t();
        let v1 = t.publish_as("1.0.0", &["fight", "textures"], &[]);
        t.serve(vec![v1.clone()], json!({"approvals": [approval(&v1)]}));
        let mut s = t.store();
        ask(&mut s, json!("refresh"));
        ask(&mut s, json!({"install": ID}));
        assert_eq!(t.record().plugins[ID].version, "1.0.0");

        // 1.1.0 isn't read by anyone, but the standing approval covers it: it goes live.
        let v11 = t.publish_as("1.1.0", &["fight", "textures"], &[]);
        t.serve(vec![v1.clone(), v11.clone()],
                json!({"approvals": [approval(&v1)], "standing": [standing(&["textures"])]}));
        let ev = ask(&mut s, json!("refresh"));
        assert_eq!(t.record().plugins[ID].version, "1.1.0");
        assert_eq!(card(&page(&ev))["trust"], "approved");
        // And the loader grants it: the scan's context covers exactly that listed version.
        let listed = (ID.to_string(), "1.1.0".to_string(), v11["tree"].as_str().unwrap().to_string());
        assert!(s.ctx(false).signed.covered.contains(&listed));

        // 1.2.0 asks for world too: offered only once someone approves it.
        let v12 = t.publish_as("1.2.0", &["fight", "textures", "world"], &[]);
        t.serve(vec![v1.clone(), v11, v12],
                json!({"approvals": [approval(&v1)], "standing": [standing(&["textures"])]}));
        let ev = ask(&mut s, json!("refresh"));
        assert_eq!(t.record().plugins[ID].version, "1.1.0");
        assert_eq!(card(&page(&ev))["update"], Value::Null);
    }

    #[test]
    fn page_json_marks_hand_installed() {
        let t = t();
        let mine = t.plugins.join(ID);
        std::fs::create_dir_all(&mine).unwrap();
        std::fs::write(mine.join("mine.txt"), "mine").unwrap();
        let v = t.publish("1.0.0", &[]);
        t.serve(vec![v], json!({}));
        let mut s = t.store();
        let p = page(&ask(&mut s, json!("refresh")));
        let c = card(&p);
        assert_eq!(c["handInstalled"], true);
        assert_eq!(c["installed"], Value::Null);
        assert_eq!(c["busy"], false);
        for f in ["name", "author", "description", "icon", "repo", "version", "awaiting", "permissions", "network"] {
            assert!(!c[f].is_null(), "{f}");
        }

        // Install is refused and the player's folder is left alone; busy while in flight.
        s.request(&json!({"install": ID}));
        let busy = page(&s.out.borrow_mut().drain(..).collect::<Vec<_>>());
        assert_eq!(card(&busy)["busy"], true);
        let p = page(&settle(&mut s));
        assert_eq!(card(&p)["busy"], false);
        assert_eq!(card(&p)["error"], install::IN_THE_WAY);
        assert_eq!(std::fs::read_to_string(mine.join("mine.txt")).unwrap(), "mine");
        assert!(!mine.join(axidps_plugins::MANIFEST_FILE).exists());
    }

    #[test]
    fn replace_keeps_the_players_copy() {
        let t = t();
        let mine = t.plugins.join(ID);
        std::fs::create_dir_all(&mine).unwrap();
        std::fs::write(mine.join("mine.txt"), "mine").unwrap();
        let mut s = t.store();
        // Not in the store's index (nothing fetched yet): refused, nothing moved.
        let p = page(&ask(&mut s, json!({"replace": ID})));
        assert_eq!(p["plugins"], json!([]));
        assert_eq!(std::fs::read_to_string(mine.join("mine.txt")).unwrap(), "mine");

        let v = t.publish("1.0.0", &[]);
        t.serve(vec![v], json!({}));
        ask(&mut s, json!("refresh"));
        s.request(&json!({"replace": ID}));
        let busy = page(&s.out.borrow_mut().drain(..).collect::<Vec<_>>());
        assert_eq!(card(&busy)["busy"], true);
        let ev = settle(&mut s);
        assert_eq!(rescans(&ev), 1);
        let c = card(&page(&ev)).clone();
        assert_eq!(c["installed"], "1.0.0", "{c}");
        assert_eq!(c["handInstalled"], false);
        assert_eq!(c["busy"], false);
        assert!(c.get("error").is_none(), "{c}");
        assert!(mine.join(axidps_plugins::MANIFEST_FILE).exists());
        assert!(s.ctx(false).store_ids.contains(ID));
        let kept: Vec<_> = std::fs::read_dir(t.config.join("store/replaced"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read_to_string(kept[0].join("mine.txt")).unwrap(), "mine");

        // Now the store's own: nothing of the player's to replace.
        let p = page(&ask(&mut s, json!({"replace": ID})));
        assert!(card(&p)["error"].is_string(), "{p}");
        assert_eq!(std::fs::read_dir(t.config.join("store/replaced")).unwrap().count(), 1);
    }

    #[test]
    fn missing_folder_offers_reinstall() {
        let t = t();
        let v = t.publish("1.0.0", &[]);
        t.serve(vec![v], json!({}));
        let mut s = t.store();
        ask(&mut s, json!("refresh"));
        ask(&mut s, json!({"install": ID}));
        std::fs::remove_dir_all(t.plugins.join(ID)).unwrap();
        let p = page(&ask(&mut s, json!("open")));
        assert_eq!(card(&p)["installed"], Value::Null);
        assert_eq!(card(&p)["handInstalled"], false);
        let p = page(&ask(&mut s, json!({"install": ID})));
        assert_eq!(card(&p)["installed"], "1.0.0", "{p}");
        assert!(t.plugins.join(ID).join(axidps_plugins::MANIFEST_FILE).exists());
    }

    #[test]
    fn replaced_or_edited_store_folder_counts_as_hand_installed() {
        let t = t();
        let v1 = t.publish("1.0.0", &[]);
        t.serve(vec![v1.clone()], json!({}));
        let mut s = t.store();
        ask(&mut s, json!("refresh"));
        ask(&mut s, json!({"install": ID}));
        let dir = t.plugins.join(ID);

        // The store's folder deleted, the player's own dropped in its place, then a newer
        // version that would auto-update: the player's folder is left alone.
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("mine.txt"), "mine").unwrap();
        let v11 = t.publish("1.1.0", &[]);
        t.serve(vec![v1.clone(), v11.clone()], json!({}));
        let p = page(&ask(&mut s, json!("refresh")));
        assert_eq!(card(&p)["handInstalled"], true, "{p}");
        assert_eq!(card(&p)["installed"], Value::Null);
        assert_eq!(card(&p)["update"], Value::Null);
        assert!(!s.ctx(false).store_ids.contains(ID));
        for msg in [json!({"update": ID}), json!({"uninstall": ID})] {
            let p = page(&ask(&mut s, msg));
            assert_eq!(card(&p)["error"], install::IN_THE_WAY);
        }
        assert_eq!(std::fs::read_to_string(dir.join("mine.txt")).unwrap(), "mine");
        assert!(!dir.join(axidps_plugins::MANIFEST_FILE).exists());

        // A store install with one byte edited is the player's too: never auto-updated.
        std::fs::remove_dir_all(&dir).unwrap();
        t.serve(vec![v1.clone()], json!({}));
        ask(&mut s, json!("refresh"));
        ask(&mut s, json!({"install": ID}));
        assert_eq!(t.record().plugins[ID].version, "1.0.0");
        let html = dir.join("card.html");
        let mut bytes = std::fs::read(&html).unwrap();
        bytes[0] ^= 1;
        std::fs::write(&html, &bytes).unwrap();
        t.serve(vec![v1, v11], json!({}));
        let p = page(&ask(&mut s, json!("refresh")));
        assert_eq!(card(&p)["handInstalled"], true);
        assert_eq!(std::fs::read(&html).unwrap(), bytes);
        assert_eq!(t.record().plugins[ID].version, "1.0.0");
    }

    #[test]
    fn unsupported_api_and_foreign_urls_are_refused() {
        let t = t();
        let mut v = t.publish("1.0.0", &[]);
        v["api"] = (MAX_API + 1).into();
        t.serve(vec![v.clone()], json!({}));
        let mut s = t.store();
        let p = page(&ask(&mut s, json!("refresh")));
        assert_eq!(card(&p)["error"], NEEDS_NEWER);
        let p = page(&ask(&mut s, json!({"install": ID})));
        assert_eq!(card(&p)["error"], NEEDS_NEWER);
        assert!(!t.plugins.join(ID).exists());

        // A download somewhere other than the registry's releases is never fetched.
        let mut v = t.publish("1.0.0", &[]);
        let zip = t.net.0.lock().unwrap()[v["url"].as_str().unwrap()].clone();
        v["url"] = "https://example.com/package.zip".into();
        t.net.set("https://example.com/package.zip", zip);
        t.serve(vec![v], json!({}));
        ask(&mut s, json!("refresh"));
        let p = page(&ask(&mut s, json!({"install": ID})));
        assert!(card(&p)["error"].as_str().unwrap().contains("isn't on the plugin store"), "{p}");
        assert!(!t.plugins.join(ID).exists());

        for (url, ok) in [
            (format!("{PACKAGE_PREFIX}a-1.0.0/p.zip"), true),
            (
                "https://github.com/darkharasho/axidps-plugins/releases/download/tag.colours@0.1.0/tag.colours-0.1.0.zip".into(),
                true,
            ),
            (format!("{PACKAGE_PREFIX}tag.colours%400.1.0/tag.colours-0.1.0.zip"), false),
            (format!("{PACKAGE_PREFIX}a@1.0.0/../../evil/p.zip"), false),
            ("https://evil.example/darkharasho/axidps-plugins/releases/download/a@1.0.0/p.zip".into(), false),
            (format!("{PACKAGE_PREFIX}../../evil/p.zip"), false),
            (format!("{PACKAGE_PREFIX}a/p.zip?x=1"), false),
            ("https://github.com/darkharasho/axidps-plugins.evil/releases/download/a".into(), false),
            (PACKAGE_PREFIX.into(), false),
        ] {
            assert_eq!(registry_url(&url), ok, "{url}");
        }
    }

    #[test]
    fn open_fetches_only_a_stale_cache() {
        let t = t();
        t.serve(vec![t.publish("1.0.0", &[])], json!({}));
        let mut s = t.store();
        ask(&mut s, json!("refresh"));
        t.net.clear();
        // Fresh: shown from the cache, no fetch (which would now say offline).
        assert_eq!(page(&ask(&mut s, json!("open")))["state"], "ok");
        s.last.borrow_mut()["fetched"] = (now_ms() - STALE_MS - 1).into();
        assert_eq!(page(&ask(&mut s, json!("open")))["state"], "offline");
    }

    const RAW: &str = "https://raw.githubusercontent.com/someone/card/v1.0.0/";

    /// `bytes` served at `RAW` + `path`, and its index entry.
    fn media(t: &T, path: &str, bytes: &[u8]) -> Value {
        t.net.set(&format!("{RAW}{path}"), bytes.to_vec());
        json!({"url": format!("{RAW}{path}"), "sha256": install::sha256_hex(bytes), "size": bytes.len()})
    }

    /// A store with a listing carrying a thumbnail, two screenshots and a README with an image.
    fn media_store(t: &T) -> (Store, Value) {
        let v = t.publish("1.0.0", &[]);
        let mut readme = media(t, "README.md", b"# Card\n\n![shot](docs/a.gif)\n");
        readme["images"] = json!({"docs/a.gif": media(t, "docs/a.gif", b"GIF89a")});
        let fields = json!({
            "repo": "someone/card", "tags": ["dps"],
            "thumbnail": media(t, "thumb.png", b"png bytes"),
            "screenshots": [media(t, "s0.jpg", b"jpg bytes"), media(t, "s1.webp", b"webp bytes")],
            "readme": readme,
        });
        t.serve_with(vec![v], fields.clone(), json!({}));
        let mut s = t.store();
        ask(&mut s, json!("refresh"));
        (s, fields)
    }

    fn ask_media(s: &mut Store, key: &str) -> Value {
        let r = media_replies(&ask(s, json!({"media": ID, "key": key})));
        let [r] = r.as_slice() else { panic!("{r:?}") };
        assert_eq!((&r["id"], &r["key"]), (&json!(ID), &json!(key)), "{r}");
        r.clone()
    }

    #[test]
    fn page_lists_media_keys_and_tags() {
        let t = t();
        let (mut s, _) = media_store(&t);
        let p = page(&ask(&mut s, json!("open")));
        let c = card(&p);
        assert_eq!(c["tags"], json!(["dps"]));
        assert_eq!(c["media"], json!({
            "thumbnail": "thumb", "screenshots": ["shot0", "shot1"], "readme": "readme",
            "readmeImages": {"docs/a.gif": "img0"}, "cursors": [],
        }));
        // Nothing is fetched until the page asks.
        assert_eq!(t.net.hits(&format!("{RAW}thumb.png")), 0);

        // No media: empty keys, no tags.
        t.serve(vec![t.publish("1.0.0", &[])], json!({}));
        let c = card(&page(&ask(&mut s, json!("refresh")))).clone();
        assert_eq!(c["tags"], json!([]));
        assert_eq!(c["media"], json!({"thumbnail": null, "screenshots": [], "cursors": [], "readme": null, "readmeImages": {}}));
    }

    #[test]
    fn page_json_carries_contents_and_no_code() {
        let t = t();
        let theme: Value = serde_json::from_str::<Vec<Value>>(include_str!(
            "../../../crates/axidps-plugins/tests/theme-fixtures.json"
        ))
        .unwrap()
        .into_iter()
        .find(|f| f["ok"] == true && f["packFonts"] == json!([]))
        .unwrap()["theme"]
            .clone();
        let mut v = t.publish_as("1.0.0", &[], &[]);
        v["contents"] = json!({"windows": 0, "cursors": 1, "fonts": 0, "themes": [theme.clone()]});
        t.serve(vec![v], json!({}));
        let mut s = t.store();
        let c = card(&page(&ask(&mut s, json!("refresh")))).clone();
        assert_eq!(c["contents"]["windows"], 0);
        assert_eq!(c["contents"]["cursors"], 1);
        assert_eq!(c["contents"]["fonts"], 0);
        assert_eq!(c["contents"]["themes"].as_array().unwrap().len(), 1);
        assert_eq!(c["contents"]["themes"][0]["id"], theme["id"]);
        assert_eq!(c["noCode"], true);

        // Windows, or a permission, and it is code.
        let mut v = t.publish_as("1.0.0", &[], &[]);
        v["contents"] = json!({"windows": 1, "cursors": 0, "fonts": 0, "themes": []});
        t.serve(vec![v], json!({}));
        assert_eq!(card(&page(&ask(&mut s, json!("refresh"))))["noCode"], false);
        let mut v = t.publish_as("1.0.0", &["fight"], &[]);
        v["contents"] = json!({"windows": 0, "cursors": 0, "fonts": 0, "themes": []});
        t.serve(vec![v], json!({}));
        assert_eq!(card(&page(&ask(&mut s, json!("refresh"))))["noCode"], false);
    }

    #[test]
    fn page_json_no_contents_still_listed() {
        let t = t();
        t.serve(vec![t.publish_as("1.0.0", &[], &[])], json!({}));
        let mut s = t.store();
        let c = card(&page(&ask(&mut s, json!("refresh")))).clone();
        assert_eq!(c["contents"], Value::Null);
        assert_eq!(c["noCode"], false);
        // Garbage contents is the same as none.
        let mut v = t.publish_as("1.0.0", &[], &[]);
        v["contents"] = json!("lots");
        t.serve(vec![v], json!({}));
        let c = card(&page(&ask(&mut s, json!("refresh")))).clone();
        assert_eq!(c["contents"], Value::Null);
        assert_eq!(c["noCode"], false);
    }

    #[test]
    fn cursor_media_answers() {
        let t = t();
        let v = t.publish("1.0.0", &[]);
        let fields = json!({"repo": "someone/card", "cursor_media": [media(&t, "c0.png", b"cur0")]});
        t.serve_with(vec![v], fields, json!({}));
        let mut s = t.store();
        let p = page(&ask(&mut s, json!("refresh")));
        assert_eq!(card(&p)["media"]["cursors"], json!(["cursor0"]));
        let r = ask_media(&mut s, "cursor0");
        assert_eq!(r["data"], format!("data:image/png;base64,{}", STANDARD.encode(b"cur0")));
    }

    /// A one-image 32 bpp 1x1 `.cur`.
    fn tiny_cur() -> Vec<u8> {
        let mut d = Vec::new();
        d.extend(40u32.to_le_bytes());
        d.extend(1i32.to_le_bytes());
        d.extend(2i32.to_le_bytes());
        d.extend(1u16.to_le_bytes());
        d.extend(32u16.to_le_bytes());
        d.extend([0u8; 24]);
        d.extend([10, 20, 30, 255]);
        d.extend([0u8; 4]);
        let mut out = vec![0, 0, 2, 0, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0];
        out.extend((d.len() as u32).to_le_bytes());
        out.extend(22u32.to_le_bytes());
        out.extend(d);
        out
    }

    #[test]
    fn cursor_media_cur_answers_png() {
        let t = t();
        let cur = tiny_cur();
        let v = t.publish("1.0.0", &[]);
        let fields = json!({"repo": "someone/card", "cursor_media": [media(&t, "c0.cur", &cur)]});
        t.serve_with(vec![v], fields, json!({}));
        let mut s = t.store();
        ask(&mut s, json!("refresh"));
        let r = ask_media(&mut s, "cursor0");
        assert!(r["data"].as_str().unwrap().starts_with("data:image/png;base64,"), "{r}");
        // The cache keeps the raw .cur.
        let cached = t.config.join("store/media").join(install::sha256_hex(&cur));
        assert_eq!(std::fs::read(cached).unwrap(), cur);
    }

    #[test]
    fn cursor_media_bad_cur_errors() {
        let t = t();
        let v = t.publish("1.0.0", &[]);
        let fields = json!({"repo": "someone/card", "cursor_media": [media(&t, "c0.cur", b"garbage bytes")]});
        t.serve_with(vec![v], fields, json!({}));
        let mut s = t.store();
        ask(&mut s, json!("refresh"));
        let r = ask_media(&mut s, "cursor0");
        assert_eq!(r["error"], "it isn't a cursor AxiDPS can show");
        assert!(r.get("data").is_none());
    }

    #[test]
    fn media_served_as_data_and_text() {
        let t = t();
        let (mut s, _) = media_store(&t);
        let r = ask_media(&mut s, "thumb");
        assert_eq!(r["data"], format!("data:image/png;base64,{}", STANDARD.encode(b"png bytes")));
        assert_eq!(ask_media(&mut s, "shot0")["data"], format!("data:image/jpeg;base64,{}", STANDARD.encode(b"jpg bytes")));
        assert!(ask_media(&mut s, "shot1")["data"].as_str().unwrap().starts_with("data:image/webp;base64,"));
        assert!(ask_media(&mut s, "img0")["data"].as_str().unwrap().starts_with("data:image/gif;base64,"));
        let r = ask_media(&mut s, "readme");
        assert_eq!(r["text"], "# Card\n\n![shot](docs/a.gif)\n");
        assert!(r.get("data").is_none() && r.get("error").is_none());
    }

    #[test]
    fn media_cached_by_hash_never_refetched() {
        let t = t();
        let (mut s, fields) = media_store(&t);
        let url = format!("{RAW}thumb.png");
        let first = ask_media(&mut s, "thumb");
        assert_eq!(t.net.hits(&url), 1);
        let cached = t.config.join("store/media").join(fields["thumbnail"]["sha256"].as_str().unwrap());
        assert_eq!(std::fs::read(&cached).unwrap(), b"png bytes");

        // Asked again, and again after a restart with no network: from the cache.
        assert_eq!(ask_media(&mut s, "thumb"), first);
        drop(s);
        t.net.clear();
        let mut s = t.store();
        assert_eq!(ask_media(&mut s, "thumb"), first);
        assert_eq!(t.net.hits(&url), 1);

        // A damaged cached copy is fetched again.
        std::fs::write(&cached, b"png bytez").unwrap();
        let r = ask_media(&mut s, "thumb");
        assert!(r["error"].is_string(), "offline now: {r}");
        assert_eq!(t.net.hits(&url), 2);
        t.net.set(&url, b"png bytes".to_vec());
        assert_eq!(ask_media(&mut s, "thumb"), first);
        assert_eq!(std::fs::read(&cached).unwrap(), b"png bytes");
    }

    #[test]
    fn media_hash_mismatch_or_oversize_refused() {
        let t = t();
        let (mut s, fields) = media_store(&t);
        // The file was swapped after the index was built: same size, other bytes.
        t.net.set(&format!("{RAW}thumb.png"), b"PNG BYTES".to_vec());
        let r = ask_media(&mut s, "thumb");
        assert_eq!(r["error"], "it doesn't match the store's copy");
        assert!(r.get("data").is_none());
        let sha = fields["thumbnail"]["sha256"].as_str().unwrap();
        assert!(!t.config.join("store/media").join(sha).exists(), "nothing cached");

        // Bigger than the index says: never read past it.
        t.net.set(&format!("{RAW}s0.jpg"), b"jpg bytes and then some".to_vec());
        assert!(ask_media(&mut s, "shot0")["error"].is_string());
        // And a direct check: a fetch that returns more than asked for is refused too.
        struct Liar;
        impl Fetch for Liar {
            fn get(&self, _: &str, _: usize) -> Result<Vec<u8>, String> {
                Ok(b"0123456789".to_vec())
            }
        }
        let item = Item {
            media: Media { url: format!("{RAW}a.png"), sha256: install::sha256_hex(b"0123456789"), size: 4 },
            repo: "someone/card".into(),
            readme: false,
        };
        let job = MediaJob { id: ID.into(), key: "thumb".into(), item };
        assert_eq!(load_media(&Liar, &t.config.join("m"), &job).unwrap_err(), "it's bigger than the store said");
    }

    #[test]
    fn media_from_the_wrong_host_is_never_fetched() {
        let t = t();
        let v = t.publish("1.0.0", &[]);
        let evil = "https://evil.example/someone/card/v1.0.0/thumb.png";
        t.net.set(evil, b"png".to_vec());
        let other = "https://raw.githubusercontent.com/other/card/v1.0.0/thumb.png";
        t.net.set(other, b"png".to_vec());
        let fields = json!({
            "repo": "someone/card",
            "thumbnail": {"url": evil, "sha256": install::sha256_hex(b"png"), "size": 3},
            "screenshots": [{"url": other, "sha256": install::sha256_hex(b"png"), "size": 3}],
        });
        t.serve_with(vec![v], fields, json!({}));
        let mut s = t.store();
        let p = page(&ask(&mut s, json!("refresh")));
        // Dropped from the index (a skipped line), so the page has no key to ask with.
        assert_eq!(card(&p)["media"]["thumbnail"], Value::Null);
        assert_eq!(card(&p)["media"]["screenshots"], json!([]));
        assert!(ask_media(&mut s, "thumb")["error"].is_string());
        assert!(ask_media(&mut s, "shot0")["error"].is_string());
        assert_eq!(t.net.hits(evil) + t.net.hits(other), 0);
        // The worker checks again on its own.
        let item = Item {
            media: Media { url: evil.into(), sha256: install::sha256_hex(b"png"), size: 3 },
            repo: "someone/card".into(),
            readme: false,
        };
        let job = MediaJob { id: ID.into(), key: "thumb".into(), item };
        assert_eq!(load_media(&t.net, &t.config.join("m"), &job).unwrap_err(), "it isn't in the plugin's repo");
        assert_eq!(t.net.hits(evil), 0);
    }

    #[test]
    fn unknown_media_answered_at_once() {
        let t = t();
        let (mut s, _) = media_store(&t);
        for (id, key) in [("someone.nope", "thumb"), (ID, "shot9"), (ID, "img1"), (ID, "../x")] {
            s.request(&json!({"media": id, "key": key}));
            assert_eq!(s.pending.get(), 0, "nothing queued for {id} {key}");
            let r = media_replies(&s.poll());
            let [r] = r.as_slice() else { panic!("{r:?}") };
            assert_eq!((&r["id"], &r["key"]), (&json!(id), &json!(key)));
            assert!(r["error"].is_string());
        }
        // Two asks for the same item while it's in flight: one fetch, one answer.
        s.request(&json!({"media": ID, "key": "thumb"}));
        s.request(&json!({"media": ID, "key": "thumb"}));
        assert_eq!(media_replies(&settle(&mut s)).len(), 1);
        assert_eq!(t.net.hits(&format!("{RAW}thumb.png")), 1);
    }

    /// The registry's own index (`crates/axidps-plugins/tests/fixtures/index-from-python`), its
    /// media served from the fixture's `repo/` folder: every key the page gets answers with the
    /// file Python pinned.
    #[test]
    fn media_from_the_registry_fixture() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/axidps-plugins/tests/fixtures/index-from-python");
        let key = |f: &str| -> [u8; 32] {
            let s = std::fs::read_to_string(dir.join(f)).unwrap();
            STANDARD.decode(s.trim()).unwrap().try_into().unwrap()
        };
        let keys = Keys { approvers: vec![key("approver.pub")], index: vec![key("index.pub")] };
        let t = t();
        t.net.set(INDEX_URL, std::fs::read(dir.join("index.json")).unwrap());
        t.net.set(SIG_URL, std::fs::read(dir.join("index.json.sig")).unwrap());
        let base = "https://raw.githubusercontent.com/someone/hello/v1.0.0/";
        for f in ["README.md", "media/thumb.png", "media/shot1.png", "media/shot2.gif", "media/logo.png"] {
            t.net.set(&format!("{base}{f}"), std::fs::read(dir.join("repo").join(f)).unwrap());
        }
        let mut s = Store::open(&t.config, &t.plugins, &t.ui, keys, Box::new(t.net.clone()));
        let p = page(&ask(&mut s, json!("refresh")));
        let c = p["plugins"].as_array().unwrap().iter().find(|c| c["id"] == "example.hello").unwrap().clone();
        let m = &c["media"];
        assert_eq!((&m["thumbnail"], &m["screenshots"], &m["readme"]), (&json!("thumb"), &json!(["shot0", "shot1"]), &json!("readme")));
        let imgs = m["readmeImages"].as_object().unwrap();
        let mut srcs: Vec<&String> = imgs.keys().collect();
        srcs.sort();
        assert_eq!(srcs, ["./media/logo.png", "media/shot1.png"]);
        let want = |f: &str, mime: &str| {
            format!("data:{mime};base64,{}", STANDARD.encode(std::fs::read(dir.join("repo").join(f)).unwrap()))
        };
        let get = |s: &mut Store, key: &str| {
            let r = media_replies(&ask(s, json!({"media": "example.hello", "key": key})));
            assert_eq!(r.len(), 1, "{r:?}");
            assert!(r[0].get("error").is_none(), "{}", r[0]);
            r[0].clone()
        };
        assert_eq!(get(&mut s, "thumb")["data"], want("media/thumb.png", "image/png"));
        assert_eq!(get(&mut s, "shot1")["data"], want("media/shot2.gif", "image/gif"));
        let logo = imgs["./media/logo.png"].as_str().unwrap().to_owned();
        assert_eq!(get(&mut s, &logo)["data"], want("media/logo.png", "image/png"));
        let readme = std::fs::read_to_string(dir.join("repo/README.md")).unwrap();
        assert_eq!(get(&mut s, "readme")["text"], readme);
        // shot1.png is both a screenshot and a README image: one file in the cache, fetched once.
        get(&mut s, "shot0");
        get(&mut s, imgs["media/shot1.png"].as_str().unwrap());
        assert_eq!(t.net.hits(&format!("{base}media/shot1.png")), 1);
    }

    #[test]
    fn dates_are_utc_civil() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
        assert_eq!(civil_from_days(20_783), (2026, 11, 26));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        assert_eq!(today().len(), 10);
    }
}
