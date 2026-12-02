//! Plugin file storage: downloads, imports and the small file calls, off the main thread.
//!
//! Each plugin with the `files` permission has a [`Store`] under `<root>/<plugin id>`, opened
//! lazily and shared through [`Stores`] (the scheme handler serves reads from the same cache).
//! A download streams into `<path>.part` and is renamed into place when it is whole; any error
//! removes the `.part`. Redirects are followed by hand so every hop can be checked against the
//! plugin's declared `network` hosts. `Files::poll` hands the page its answers.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use axidps_plugins::files::{FILES_QUOTA, FileInfo, Store, safe_rel};
use axidps_plugins::serve::host_matches;
use serde_json::{Value, json};

/// Downloads running at once per plugin; more wait their turn.
const MAX_RUNNING: usize = 3;
const MAX_HOPS: usize = 5;
/// At most 4 progress calls a second per download.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);
/// How often a running download re-checks the quota against what else is being written.
const RECHECK: u64 = 16 << 20;

/// The answer to one GET.
pub struct HttpResp {
    pub status: u16,
    pub location: Option<String>,
    pub len: Option<u64>,
    pub body: Box<dyn Read + Send>,
}

/// A GET that does not follow redirects.
pub trait Http: Send + Sync {
    fn get(&self, url: &str) -> Result<HttpResp, String>;
}

pub struct UreqHttp(ureq::Agent);

impl UreqHttp {
    pub fn new() -> UreqHttp {
        let agent = ureq::Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent("axidps")
            .timeout_connect(Some(Duration::from_secs(30)))
            // A silent server must not hold a slot forever; the body has no timeout (big packs).
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .build()
            .into();
        UreqHttp(agent)
    }
}

impl Http for UreqHttp {
    fn get(&self, url: &str) -> Result<HttpResp, String> {
        let r = self.0.get(url).call().map_err(|_| "failed".to_string())?;
        let header = |name: &str| r.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
        let location = header("location");
        let len = header("content-length").and_then(|v| v.parse().ok());
        let status = r.status().as_u16();
        let body = r.into_body().into_with_config().limit(u64::MAX).reader();
        Ok(HttpResp { status, location, len, body: Box::new(body) })
    }
}

/// The file picker for imports.
pub trait Pick: Send + Sync {
    /// The chosen file, or `None` when the dialog was closed.
    fn pick(&self) -> Option<PathBuf>;
}

pub struct RfdPick;

impl Pick for RfdPick {
    fn pick(&self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title("Import a file")
            .add_filter("Packs", &["taco", "zip"])
            .add_filter("All files", &["*"])
            .pick_file()
    }
}

/// What the page asks.
pub enum Job {
    Download { n: u64, plugin: String, network: Vec<String>, url: String, path: String },
    Import { n: u64, plugin: String, path: String },
    List { n: u64, plugin: String, path: String },
    Stat { n: u64, plugin: String, path: String },
    Write { n: u64, plugin: String, path: String, data: Vec<u8> },
    Remove { n: u64, plugin: String, path: String },
    Usage { n: u64, plugin: String },
}

/// What goes back to the page.
#[derive(Debug, Clone)]
pub enum Call {
    Progress { n: u64, got: u64, total: Option<u64> },
    Done { n: u64, result: Result<Value, String> },
}

/// The per-plugin stores, opened lazily and shared. Clones share the cache.
#[derive(Clone)]
pub struct Stores {
    root: Arc<PathBuf>,
    quota: u64,
    map: Arc<Mutex<HashMap<String, Arc<Store>>>>,
}

impl Stores {
    pub fn new(root: PathBuf, quota: u64) -> Stores {
        Stores { root: Arc::new(root), quota, map: Arc::default() }
    }

    /// The folder of `plugin` (it may not exist); the id must be one safe path segment.
    pub fn folder(&self, plugin: &str) -> io::Result<PathBuf> {
        if plugin.contains(['/', '\\']) || safe_rel(plugin).is_none() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad path"));
        }
        Ok(self.root.join(plugin))
    }

    /// The store of `plugin`; the id must be one safe path segment so it can't leave the root.
    pub fn get(&self, plugin: &str) -> io::Result<Arc<Store>> {
        let dir = self.folder(plugin)?;
        let mut map = lock(&self.map);
        if let Some(s) = map.get(plugin) {
            return Ok(s.clone());
        }
        let s = Arc::new(Store::with_quota(dir, self.quota)?);
        map.insert(plugin.to_string(), s.clone());
        Ok(s)
    }
}

/// The folder plugin files live under: `<data dir>/plugin-files`.
pub fn default_root() -> Option<PathBuf> {
    axidps_protocol::paths::data_dir().map(|d| d.join("plugin-files"))
}

/// The busy key: Windows file names ignore case.
fn key(plugin: &str, path: &str) -> (String, String) {
    (plugin.to_string(), path.to_lowercase())
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a plugin is told of an io error: a fixed word, never the OS's own text. The deliberate
/// messages of the storage core pass through; a missing file is "not found"; the rest "failed".
fn es(e: io::Error) -> String {
    const KNOWN: [&str; 7] =
        ["bad path", "not a folder", "is a folder", "entry too large", "too large", "over quota", "too many entries"];
    if e.kind() == io::ErrorKind::NotFound {
        return "not found".into();
    }
    match e.get_ref().map(|i| i.to_string()) {
        Some(m) if KNOWN.contains(&m.as_str()) => m,
        _ => "failed".into(),
    }
}

struct Dl {
    n: u64,
    plugin: String,
    network: Vec<String>,
    url: String,
    path: String,
}

#[derive(Default)]
struct State {
    /// (plugin, path) of every download running or waiting, and imports in progress.
    paths: HashSet<(String, String)>,
    /// Plugins with an import picker open.
    pickers: HashSet<String>,
    running: HashMap<String, usize>,
    queue: VecDeque<Dl>,
}

struct Inner {
    stores: Stores,
    http: Box<dyn Http>,
    pick: Box<dyn Pick>,
    clock: Box<dyn Fn() -> Instant + Send + Sync>,
    replies: mpsc::Sender<Call>,
    state: Mutex<State>,
}

impl Inner {
    fn done(&self, n: u64, result: Result<Value, String>) {
        let _ = self.replies.send(Call::Done { n, result });
    }

    fn info(&self, r: Result<FileInfo, String>) -> Result<Value, String> {
        r.map(|i| json!(i))
    }

    fn download(&self, d: &Dl) -> Result<FileInfo, String> {
        safe_rel(&d.path).ok_or("bad path")?;
        let store = self.stores.get(&d.plugin).map_err(es)?;
        let resp = fetch(self.http.as_ref(), &d.network, &d.url)?;
        let (n, replies) = (d.n, self.replies.clone());
        stream(&store, &d.path, resp.body, resp.len, self.clock.as_ref(), &mut |got, total| {
            let _ = replies.send(Call::Progress { n, got, total });
        })
    }

    fn import(&self, plugin: &str, path: &str) -> Result<FileInfo, String> {
        safe_rel(path).ok_or("bad path")?;
        let store = self.stores.get(plugin).map_err(es)?;
        let picked = self.pick.pick().ok_or("cancelled")?;
        let file = std::fs::File::open(&picked).map_err(es)?;
        let len = file.metadata().ok().map(|m| m.len());
        stream(&store, path, Box::new(file), len, self.clock.as_ref(), &mut |_, _| {})
    }

    fn quick(&self, job: Job) {
        let (n, r) = match job {
            Job::List { n, plugin, path } => (n, self.stores.get(&plugin).and_then(|s| s.list(&path)).map(|l| json!(l))),
            Job::Stat { n, plugin, path } => (n, self.stores.get(&plugin).and_then(|s| s.stat(&path)).map(|i| json!(i))),
            Job::Write { n, plugin, path, data } => {
                (n, self.stores.get(&plugin).and_then(|s| s.write(&path, &data)).map(|_| json!(true)))
            }
            Job::Remove { n, plugin, path } => (n, self.stores.get(&plugin).and_then(|s| s.remove(&path)).map(|_| json!(true))),
            Job::Usage { n, plugin } => (
                n,
                self.stores
                    .get(&plugin)
                    .and_then(|s| Ok(json!({"used": s.usage()?, "quota": s.quota()}))),
            ),
            Job::Download { n, .. } | Job::Import { n, .. } => (n, Err(io::Error::other("not a quick job"))),
        };
        self.done(n, r.map_err(es));
    }

    /// Runs `first` and then whatever of the same plugin is waiting, on this thread.
    fn run_downloads(self: &Arc<Self>, first: Dl) {
        let mut cur = Some(first);
        while let Some(d) = cur {
            let r = guarded(|| self.download(&d));
            let r = self.info(r);
            // Free the path before telling the page, so it may start the next one at once.
            cur = self.finish(&d);
            self.done(d.n, r);
        }
    }

    fn finish(&self, d: &Dl) -> Option<Dl> {
        let mut st = lock(&self.state);
        st.paths.remove(&key(&d.plugin, &d.path));
        if let Some(i) = st.queue.iter().position(|q| q.plugin == d.plugin) {
            return st.queue.remove(i);
        }
        if let Some(c) = st.running.get_mut(&d.plugin) {
            *c = c.saturating_sub(1);
        }
        None
    }
}

/// Runs `f`; a panic becomes the error "failed", so the caller still frees what it holds.
fn guarded<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err("failed".into()))
}

fn job_n(job: &Job) -> u64 {
    match job {
        Job::Download { n, .. }
        | Job::Import { n, .. }
        | Job::List { n, .. }
        | Job::Stat { n, .. }
        | Job::Write { n, .. }
        | Job::Remove { n, .. }
        | Job::Usage { n, .. } => *n,
    }
}

/// GET `url` and follow redirects by hand: every hop must be https on port 443 to a declared host.
fn fetch(http: &dyn Http, network: &[String], url: &str) -> Result<HttpResp, String> {
    let mut url = url.to_string();
    for hop in 0..=MAX_HOPS {
        let u = url::Url::parse(&url).map_err(|_| "https only".to_string())?;
        if u.scheme() != "https" || u.port().is_some() {
            return Err("https only".into());
        }
        let host = u.host_str().unwrap_or("");
        if !network.iter().any(|e| host_matches(e, host)) {
            return Err(format!("not allowed: {host}"));
        }
        let r = http.get(u.as_str())?;
        match r.status {
            200..=299 => return Ok(r),
            301 | 302 | 303 | 307 | 308 => {
                let loc = r.location.ok_or_else(|| format!("HTTP {}", r.status))?;
                if hop == MAX_HOPS {
                    return Err("too many redirects".into());
                }
                url = u.join(&loc).map_err(|_| "https only".to_string())?.to_string();
            }
            s => return Err(format!("HTTP {s}")),
        }
    }
    Err("too many redirects".into())
}

/// Copies `body` into `path` of `store` through its `.part` file and renames it into place.
fn stream(
    store: &Store,
    path: &str,
    body: Box<dyn Read + Send>,
    len: Option<u64>,
    clock: &(dyn Fn() -> Instant + Send + Sync),
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<FileInfo, String> {
    let (dest, part) = store.part_path(path).map_err(es)?;
    let old = std::fs::metadata(&dest).map_or(0, |m| if m.is_file() { m.len() } else { 0 });
    let r = copy_part(store, &part, body, len, old, clock, progress).and_then(|got| {
        // Others may have filled the quota while this streamed: check once more before the
        // file counts. (Every unfinished `.part` counts, so two that don't fit together both
        // fail rather than one slipping through.)
        if store.usage().map_err(es)? > store.quota().saturating_add(old) {
            return Err("over quota".to_string());
        }
        std::fs::rename(&part, &dest).map_err(es)?;
        progress(got, Some(got));
        store.stat(path).map_err(es)
    });
    if r.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    r
}

fn copy_part(
    store: &Store,
    part: &std::path::Path,
    mut body: Box<dyn Read + Send>,
    len: Option<u64>,
    old: u64,
    clock: &(dyn Fn() -> Instant + Send + Sync),
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<u64, String> {
    // What this file may grow to, counting the one it replaces as free.
    let room = store.quota().saturating_sub(store.usage().map_err(es)?).saturating_add(old);
    if len.is_some_and(|l| l > room) {
        return Err("over quota".into());
    }
    let mut out = std::fs::File::create(part).map_err(es)?;
    let mut buf = vec![0u8; 64 * 1024];
    let (mut got, mut checked, mut last): (u64, u64, Option<Instant>) = (0, 0, None);
    loop {
        let n = body.read(&mut buf).map_err(es)?;
        if n == 0 {
            break;
        }
        got += n as u64;
        if got > room {
            return Err("over quota".into());
        }
        if got - checked >= RECHECK {
            checked = got;
            // Usage counts this `.part` too; other writers may have used the room meanwhile.
            if store.usage().map_err(es)? > store.quota().saturating_add(old) {
                return Err("over quota".into());
            }
        }
        out.write_all(&buf[..n]).map_err(es)?;
        let now = clock();
        if last.is_none_or(|l| now.saturating_duration_since(l) >= PROGRESS_EVERY) {
            last = Some(now);
            progress(got, len);
        }
    }
    out.flush().map_err(es)?;
    Ok(got)
}

/// The main thread's side.
pub struct Files {
    inner: Arc<Inner>,
    rx: mpsc::Receiver<Call>,
    quick: mpsc::Sender<Job>,
}

impl Files {
    /// `root` holds one folder per plugin.
    pub fn new(root: PathBuf, http: Box<dyn Http>, pick: Box<dyn Pick>) -> Files {
        Files::with_quota(root, http, pick, FILES_QUOTA)
    }

    pub fn with_quota(root: PathBuf, http: Box<dyn Http>, pick: Box<dyn Pick>, quota: u64) -> Files {
        Files::build(root, http, pick, quota, Box::new(Instant::now))
    }

    fn build(
        root: PathBuf,
        http: Box<dyn Http>,
        pick: Box<dyn Pick>,
        quota: u64,
        clock: Box<dyn Fn() -> Instant + Send + Sync>,
    ) -> Files {
        let (replies, rx) = mpsc::channel();
        let inner = Arc::new(Inner {
            stores: Stores::new(root, quota),
            http,
            pick,
            clock,
            replies,
            state: Mutex::new(State::default()),
        });
        let (quick, jobs) = mpsc::channel::<Job>();
        let worker = inner.clone();
        std::thread::spawn(move || {
            for job in jobs {
                let n = job_n(&job);
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| worker.quick(job))).is_err() {
                    worker.done(n, Err("failed".into()));
                }
            }
        });
        Files { inner, rx, quick }
    }

    /// The stores, for serving reads on the plugin origin.
    pub fn stores(&self) -> Stores {
        self.inner.stores.clone()
    }

    pub fn ask(&self, job: Job) {
        match job {
            Job::Download { n, plugin, network, url, path } => {
                let d = Dl { n, plugin, network, url, path };
                let mut st = lock(&self.inner.state);
                if !st.paths.insert(key(&d.plugin, &d.path)) {
                    drop(st);
                    return self.inner.done(n, Err("busy".into()));
                }
                let running = st.running.entry(d.plugin.clone()).or_insert(0);
                if *running >= MAX_RUNNING {
                    st.queue.push_back(d);
                    return;
                }
                *running += 1;
                drop(st);
                let inner = self.inner.clone();
                std::thread::spawn(move || inner.run_downloads(d));
            }
            Job::Import { n, plugin, path } => {
                let k = key(&plugin, &path);
                {
                    let mut st = lock(&self.inner.state);
                    if st.pickers.contains(&plugin) || st.paths.contains(&k) {
                        drop(st);
                        return self.inner.done(n, Err("busy".into()));
                    }
                    st.paths.insert(k.clone());
                    st.pickers.insert(plugin.clone());
                }
                let inner = self.inner.clone();
                // The dialog waits for the player; it gets its own thread.
                std::thread::spawn(move || {
                    let r = guarded(|| inner.import(&plugin, &path));
                    {
                        let mut st = lock(&inner.state);
                        st.paths.remove(&k);
                        st.pickers.remove(&plugin);
                    }
                    let r = inner.info(r);
                    inner.done(n, r);
                });
            }
            other => {
                let _ = self.quick.send(other);
            }
        }
    }

    /// The page calls ready since the last poll.
    pub fn poll(&mut self) -> Vec<Call> {
        self.rx.try_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::sync::atomic::{AtomicUsize, Ordering};

    type Make = Box<dyn Fn(&str) -> Result<HttpResp, String> + Send + Sync>;
    struct Fake(Make);
    impl Http for Fake {
        fn get(&self, url: &str) -> Result<HttpResp, String> {
            (self.0)(url)
        }
    }

    struct Pk(Option<PathBuf>);
    impl Pick for Pk {
        fn pick(&self) -> Option<PathBuf> {
            self.0.clone()
        }
    }

    fn resp(status: u16, location: Option<&str>, body: &[u8], len: Option<u64>) -> HttpResp {
        HttpResp { status, location: location.map(str::to_string), len, body: Box::new(Cursor::new(body.to_vec())) }
    }

    /// A fake web: URL to (status, location, body).
    fn web(pages: &[(&str, u16, Option<&str>, &str)]) -> Box<dyn Http> {
        let pages: HashMap<String, (u16, Option<String>, Vec<u8>)> = pages
            .iter()
            .map(|(u, s, l, b)| (u.to_string(), (*s, l.map(str::to_string), b.as_bytes().to_vec())))
            .collect();
        Box::new(Fake(Box::new(move |url| {
            let (s, l, b) = pages.get(url).ok_or_else(|| format!("no page {url}"))?;
            Ok(resp(*s, l.as_deref(), b, Some(b.len() as u64)))
        })))
    }

    fn files(http: Box<dyn Http>, pick: Option<PathBuf>, quota: u64) -> (tempfile::TempDir, Files) {
        let d = tempfile::tempdir().unwrap();
        let f = Files::with_quota(d.path().join("files"), http, Box::new(Pk(pick)), quota);
        (d, f)
    }

    fn dl(n: u64, net: &[&str], url: &str, path: &str) -> Job {
        Job::Download {
            n,
            plugin: "a.a".into(),
            network: net.iter().map(|s| s.to_string()).collect(),
            url: url.into(),
            path: path.into(),
        }
    }

    thread_local! {
        /// Calls polled while waiting for another `Done`.
        static STASH: std::cell::RefCell<Vec<Call>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    /// Polls until the `Done` for `n`, returning the progress seen before it.
    fn finish(f: &mut Files, n: u64) -> (Vec<Call>, Result<Value, String>) {
        for _ in 0..2000 {
            STASH.with(|s| s.borrow_mut().extend(f.poll()));
            let at = STASH.with(|s| s.borrow().iter().position(|c| matches!(c, Call::Done { n: m, .. } if *m == n)));
            if let Some(i) = at {
                let mut all = STASH.with(|s| std::mem::take(&mut *s.borrow_mut()));
                let Call::Done { result, .. } = all.remove(i) else { unreachable!() };
                let before: Vec<Call> =
                    all.iter().filter(|c| matches!(c, Call::Progress { n: m, .. } if *m == n)).cloned().collect();
                all.retain(|c| !matches!(c, Call::Progress { n: m, .. } if *m == n));
                STASH.with(|s| *s.borrow_mut() = all);
                return (before, result);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("no Done for {n}");
    }

    fn left_over(root: &std::path::Path) -> Vec<String> {
        let mut out = Vec::new();
        fn walk(d: &std::path::Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    walk(&e.path(), out);
                } else {
                    out.push(e.file_name().to_string_lossy().into_owned());
                }
            }
        }
        walk(root, &mut out);
        out
    }

    const NET: [&str; 2] = ["github.com", "objects.githubusercontent.com"];

    #[test]
    fn download_follows_declared_redirects() {
        let http = web(&[
            ("https://github.com/a", 302, Some("https://objects.githubusercontent.com/b"), ""),
            ("https://objects.githubusercontent.com/b", 200, None, "zipbytes"),
        ]);
        let (d, mut f) = files(http, None, 1 << 20);
        f.ask(dl(1, &NET, "https://github.com/a", "p/pack.zip"));
        let (_, r) = finish(&mut f, 1);
        let v = r.unwrap();
        assert_eq!(v["size"], 8);
        assert_eq!(v["name"], "pack.zip");
        assert_eq!(left_over(&d.path().join("files")), vec!["pack.zip"]);
    }

    #[test]
    fn redirect_to_undeclared_host_names_it() {
        let http = web(&[("https://github.com/a", 302, Some("https://evil.example/b"), "")]);
        let (d, mut f) = files(http, None, 1 << 20);
        f.ask(dl(1, &NET, "https://github.com/a", "pack.zip"));
        assert_eq!(finish(&mut f, 1).1, Err("not allowed: evil.example".into()));
        assert!(left_over(&d.path().join("files")).is_empty());
    }

    #[test]
    fn refuses_http_and_other_ports() {
        let http = web(&[("https://github.com/a", 200, None, "x")]);
        let (_d, mut f) = files(http, None, 1 << 20);
        f.ask(dl(1, &NET, "http://github.com/a", "a"));
        f.ask(dl(2, &NET, "https://github.com:8443/a", "b"));
        assert_eq!(finish(&mut f, 1).1, Err("https only".into()));
        assert_eq!(finish(&mut f, 2).1, Err("https only".into()));
    }

    #[test]
    fn too_many_redirects() {
        let pages: Vec<(String, String)> =
            (0..8).map(|i| (format!("https://github.com/{i}"), format!("https://github.com/{}", i + 1))).collect();
        let http = Box::new(Fake(Box::new(move |url| {
            let (_, next) = pages.iter().find(|(u, _)| u == url).ok_or("end")?;
            Ok(resp(302, Some(next), b"", None))
        })));
        let (_d, mut f) = files(http, None, 1 << 20);
        f.ask(dl(1, &NET, "https://github.com/0", "a"));
        assert_eq!(finish(&mut f, 1).1, Err("too many redirects".into()));
    }

    #[test]
    fn http_errors_and_bad_paths() {
        let http = web(&[("https://github.com/a", 404, None, "")]);
        let (_d, mut f) = files(http, None, 1 << 20);
        f.ask(dl(1, &NET, "https://github.com/a", "a"));
        f.ask(dl(2, &NET, "https://github.com/a", "../a"));
        assert_eq!(finish(&mut f, 1).1, Err("HTTP 404".into()));
        assert_eq!(finish(&mut f, 2).1, Err("bad path".into()));
    }

    #[test]
    fn quota_exceeded_mid_stream_removes_part() {
        let http = Box::new(Fake(Box::new(|_| Ok(resp(200, None, &[7u8; 20], None)))));
        let (d, mut f) = files(http, None, 10);
        f.ask(dl(1, &NET, "https://github.com/a", "big.zip"));
        assert_eq!(finish(&mut f, 1).1, Err("over quota".into()));
        assert!(left_over(&d.path().join("files")).is_empty());
    }

    #[test]
    fn content_length_over_quota_fails_early() {
        let http = Box::new(Fake(Box::new(|_| Ok(resp(200, None, b"abc", Some(50))))));
        let (_d, mut f) = files(http, None, 10);
        f.ask(dl(1, &NET, "https://github.com/a", "big.zip"));
        assert_eq!(finish(&mut f, 1).1, Err("over quota".into()));
    }

    /// A body that waits for a release, so a download stays running.
    struct Gate(Arc<(Mutex<bool>, std::sync::Condvar)>, Cursor<Vec<u8>>);
    impl Read for Gate {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            let (m, c) = &*self.0;
            let mut open = m.lock().unwrap();
            while !*open {
                open = c.wait(open).unwrap();
            }
            self.1.read(b)
        }
    }

    fn gated() -> (Arc<(Mutex<bool>, std::sync::Condvar)>, Box<dyn Http>, Arc<AtomicUsize>) {
        gated_len(3)
    }

    fn gated_len(size: usize) -> (Arc<(Mutex<bool>, std::sync::Condvar)>, Box<dyn Http>, Arc<AtomicUsize>) {
        let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let started = Arc::new(AtomicUsize::new(0));
        let (g, s) = (gate.clone(), started.clone());
        let http = Box::new(Fake(Box::new(move |_| {
            s.fetch_add(1, Ordering::SeqCst);
            Ok(HttpResp { status: 200, location: None, len: Some(size as u64), body: Box::new(Gate(g.clone(), Cursor::new(vec![b'a'; size]))) })
        })));
        (gate, http, started)
    }

    fn open(gate: &Arc<(Mutex<bool>, std::sync::Condvar)>) {
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
    }

    #[test]
    fn same_path_twice_is_busy() {
        let (gate, http, _) = gated();
        let (_d, mut f) = files(http, None, 1 << 20);
        f.ask(dl(1, &NET, "https://github.com/a", "pack.zip"));
        f.ask(dl(2, &NET, "https://github.com/a", "pack.zip"));
        assert_eq!(finish(&mut f, 2).1, Err("busy".into()));
        open(&gate);
        assert!(finish(&mut f, 1).1.is_ok());
        // The path is free again.
        f.ask(dl(3, &NET, "https://github.com/a", "pack.zip"));
        assert!(finish(&mut f, 3).1.is_ok());
    }

    #[test]
    fn at_most_three_downloads_run_per_plugin() {
        let (gate, http, started) = gated();
        let (_d, mut f) = files(http, None, 1 << 20);
        for n in 1..=5 {
            f.ask(dl(n, &NET, "https://github.com/a", &format!("f{n}")));
        }
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(started.load(Ordering::SeqCst), 3, "the other two wait");
        open(&gate);
        for n in 1..=5 {
            assert!(finish(&mut f, n).1.is_ok());
        }
        assert_eq!(started.load(Ordering::SeqCst), 5);
    }

    #[test]
    fn import_copies_picked_file() {
        let (d, mut f) = files(web(&[]), None, 1 << 20);
        let src = d.path().join("picked.taco");
        std::fs::write(&src, b"markers").unwrap();
        let mut f2 = Files::with_quota(d.path().join("files2"), web(&[]), Box::new(Pk(Some(src))), 1 << 20);
        f2.ask(Job::Import { n: 1, plugin: "a.a".into(), path: "in/p.taco".into() });
        let v = finish(&mut f2, 1).1.unwrap();
        assert_eq!(v["size"], 7);
        let store = f2.stores().get("a.a").unwrap();
        assert_eq!(store.read("in/p.taco").unwrap(), b"markers");
        assert_eq!(left_over(&d.path().join("files2")), vec!["p.taco"]);
        drop(f.poll());
    }

    #[test]
    fn concurrent_downloads_never_leave_the_quota_exceeded() {
        let (gate, http, _) = gated_len(6);
        let (d, mut f) = files(http, None, 10);
        f.ask(dl(1, &NET, "https://github.com/a", "one"));
        f.ask(dl(2, &NET, "https://github.com/a", "two"));
        std::thread::sleep(Duration::from_millis(200));
        open(&gate);
        let a = finish(&mut f, 1).1;
        let b = finish(&mut f, 2).1;
        assert!(a == Err("over quota".into()) || b == Err("over quota".into()), "{a:?} {b:?}");
        let used = f.stores().get("a.a").unwrap().usage().unwrap();
        assert!(used <= 10, "{used}");
        drop(d);
    }

    struct Blocking(Arc<(Mutex<bool>, std::sync::Condvar)>);
    impl Pick for Blocking {
        fn pick(&self) -> Option<PathBuf> {
            let (m, c) = &*self.0;
            let mut open = m.lock().unwrap();
            while !*open {
                open = c.wait(open).unwrap();
            }
            None
        }
    }

    #[test]
    fn one_picker_per_plugin() {
        let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let d = tempfile::tempdir().unwrap();
        let mut f = Files::with_quota(d.path().join("files"), web(&[]), Box::new(Blocking(gate.clone())), 100);
        f.ask(Job::Import { n: 1, plugin: "a.a".into(), path: "x".into() });
        std::thread::sleep(Duration::from_millis(100));
        f.ask(Job::Import { n: 2, plugin: "a.a".into(), path: "y".into() });
        assert_eq!(finish(&mut f, 2).1, Err("busy".into()));
        open(&gate);
        assert_eq!(finish(&mut f, 1).1, Err("cancelled".into()));
    }

    #[test]
    fn busy_ignores_case() {
        let (gate, http, _) = gated();
        let (_d, mut f) = files(http, None, 1 << 20);
        f.ask(dl(1, &NET, "https://github.com/a", "Pack.zip"));
        f.ask(dl(2, &NET, "https://github.com/a", "pack.ZIP"));
        assert_eq!(finish(&mut f, 2).1, Err("busy".into()));
        open(&gate);
        assert!(finish(&mut f, 1).1.is_ok());
    }

    struct Panics;
    impl Pick for Panics {
        fn pick(&self) -> Option<PathBuf> {
            panic!("dialog blew up");
        }
    }

    #[test]
    fn a_panicking_import_frees_its_path_and_picker() {
        let d = tempfile::tempdir().unwrap();
        let mut f = Files::with_quota(d.path().join("files"), web(&[]), Box::new(Panics), 100);
        f.ask(Job::Import { n: 1, plugin: "a.a".into(), path: "x".into() });
        assert_eq!(finish(&mut f, 1).1, Err("failed".into()));
        f.ask(Job::Import { n: 2, plugin: "a.a".into(), path: "x".into() });
        assert_eq!(finish(&mut f, 2).1, Err("failed".into()), "not busy");
    }

    #[test]
    fn a_panicking_download_frees_its_slot() {
        let http = Box::new(Fake(Box::new(|_| panic!("http blew up"))));
        let (_d, mut f) = files(http, None, 100);
        for n in 1..=5 {
            f.ask(dl(n, &NET, "https://github.com/a", "same"));
            assert_eq!(finish(&mut f, n).1, Err("failed".into()));
        }
    }

    #[test]
    fn import_cancelled() {
        let (_d, mut f) = files(web(&[]), None, 1 << 20);
        f.ask(Job::Import { n: 1, plugin: "a.a".into(), path: "p.taco".into() });
        assert_eq!(finish(&mut f, 1).1, Err("cancelled".into()));
    }

    #[test]
    fn import_over_quota_leaves_nothing() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("big");
        std::fs::write(&src, [1u8; 30]).unwrap();
        let mut f = Files::with_quota(d.path().join("files"), web(&[]), Box::new(Pk(Some(src))), 10);
        f.ask(Job::Import { n: 1, plugin: "a.a".into(), path: "big".into() });
        assert_eq!(finish(&mut f, 1).1, Err("over quota".into()));
        assert!(left_over(&d.path().join("files")).is_empty());
    }

    #[test]
    fn progress_is_throttled_and_final() {
        // Each read of the body takes 100 ms of fake time: 10 chunks a simulated second.
        let base = Instant::now();
        let ticks = Arc::new(AtomicUsize::new(0));
        let t = ticks.clone();
        let clock: Box<dyn Fn() -> Instant + Send + Sync> =
            Box::new(move || base + Duration::from_millis(100 * t.load(Ordering::SeqCst) as u64));
        struct Slow(Arc<AtomicUsize>, usize);
        impl Read for Slow {
            fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
                if self.1 == 0 {
                    return Ok(0);
                }
                self.1 -= 1;
                self.0.fetch_add(1, Ordering::SeqCst);
                b[..10].fill(1);
                Ok(10)
            }
        }
        let t2 = ticks.clone();
        let http = Box::new(Fake(Box::new(move |_| {
            Ok(HttpResp { status: 200, location: None, len: Some(1000), body: Box::new(Slow(t2.clone(), 100)) })
        })));
        let d = tempfile::tempdir().unwrap();
        let mut f = Files::build(d.path().join("files"), http, Box::new(Pk(None)), 1 << 20, clock);
        f.ask(dl(1, &NET, "https://github.com/a", "slow.zip"));
        let (seen, r) = finish(&mut f, 1);
        assert_eq!(r.unwrap()["size"], 1000);
        let got: Vec<(u64, Option<u64>)> = seen
            .iter()
            .filter_map(|c| match c {
                Call::Progress { got, total, .. } => Some((*got, *total)),
                _ => None,
            })
            .collect();
        // 10 simulated seconds: at most 4 a second, plus the final one.
        assert!(got.len() <= 4 * 10 + 1, "{}", got.len());
        assert!(got.len() >= 10, "{}", got.len());
        assert_eq!(*got.last().unwrap(), (1000, Some(1000)));
    }

    #[test]
    fn errors_are_fixed_words_not_os_text() {
        let (_d, mut f) = files(web(&[]), None, 100);
        let p = "a.a".to_string();
        f.ask(Job::Stat { n: 1, plugin: p.clone(), path: "nope".into() });
        assert_eq!(finish(&mut f, 1).1, Err("not found".into()));
        f.ask(Job::List { n: 2, plugin: p.clone(), path: "nope".into() });
        assert_eq!(finish(&mut f, 2).1, Err("not found".into()));
        f.ask(Job::Remove { n: 3, plugin: p.clone(), path: "nope".into() });
        assert_eq!(finish(&mut f, 3).1, Err("not found".into()));
        f.ask(Job::Write { n: 4, plugin: p.clone(), path: "x".into(), data: b"hi".to_vec() });
        assert_eq!(finish(&mut f, 4).1, Ok(json!(true)));
        f.ask(Job::List { n: 5, plugin: p.clone(), path: "x".into() });
        assert_eq!(finish(&mut f, 5).1, Err("not a folder".into()));
        assert_eq!(es(io::Error::from(io::ErrorKind::NotFound)), "not found");
        assert_eq!(es(io::Error::from(io::ErrorKind::PermissionDenied)), "failed");
        assert_eq!(es(io::Error::other("something at C:\\Users\\x")), "failed");
        assert_eq!(es(io::Error::new(io::ErrorKind::InvalidData, "too many entries")), "too many entries");
        assert_eq!(es(io::Error::new(io::ErrorKind::InvalidData, "invalid Zip archive")), "failed");
    }

    #[test]
    fn small_calls_and_usage() {
        let (_d, mut f) = files(web(&[]), None, 100);
        let p = "a.a".to_string();
        f.ask(Job::Write { n: 1, plugin: p.clone(), path: "x/y.txt".into(), data: b"hi".to_vec() });
        assert_eq!(finish(&mut f, 1).1, Ok(json!(true)));
        f.ask(Job::List { n: 2, plugin: p.clone(), path: "x".into() });
        assert_eq!(finish(&mut f, 2).1.unwrap()[0]["name"], "y.txt");
        f.ask(Job::Stat { n: 3, plugin: p.clone(), path: "x/y.txt".into() });
        assert_eq!(finish(&mut f, 3).1.unwrap()["size"], 2);
        f.ask(Job::Usage { n: 4, plugin: p.clone() });
        assert_eq!(finish(&mut f, 4).1, Ok(json!({"used": 2, "quota": 100})));
        f.ask(Job::Remove { n: 5, plugin: p.clone(), path: "x".into() });
        assert_eq!(finish(&mut f, 5).1, Ok(json!(true)));
        f.ask(Job::Stat { n: 6, plugin: "../evil".into(), path: "a".into() });
        assert_eq!(finish(&mut f, 6).1, Err("bad path".into()));
    }

    #[test]
    fn stores_refuse_ids_that_are_not_one_segment() {
        let d = tempfile::tempdir().unwrap();
        let s = Stores::new(d.path().join("files"), 10);
        for bad in ["", "..", "a/b", "../a", "a\\b"] {
            assert!(s.get(bad).is_err(), "{bad}");
        }
        assert!(Arc::ptr_eq(&s.get("a.a").unwrap(), &s.clone().get("a.a").unwrap()));
    }

    #[test]
    fn folder_is_one_safe_segment_under_the_root() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("files");
        let s = Stores::new(root.clone(), 10);
        for bad in ["", "..", "a/b", "a\\b"] {
            assert_eq!(s.folder(bad).unwrap_err().to_string(), "bad path", "{bad}");
        }
        assert_eq!(s.folder("a.a").unwrap(), root.join("a.a"));
    }

    /// Logs every URL asked, so the hosts a real download goes through can be listed.
    struct Logged(UreqHttp, Arc<Mutex<Vec<String>>>);
    impl Http for Logged {
        fn get(&self, url: &str) -> Result<HttpResp, String> {
            let r = self.0.get(url)?;
            lock(&self.1).push(format!("{} {}", r.status, url));
            Ok(r)
        }
    }

    /// Real network: the smallest GitHub-hosted pack of the BlishHUD marker repository, downloaded
    /// with the list a plugin would declare. Run with `--ignored --nocapture` to see the hops.
    #[test]
    #[ignore]
    fn live_download_of_a_real_pack() {
        let net: Vec<String> = ["github.com", "objects.githubusercontent.com", "release-assets.githubusercontent.com", "mp-repo.blishhud.com"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let hops = Arc::new(Mutex::new(Vec::new()));
        let http = Logged(UreqHttp::new(), hops.clone());
        let mut body = String::new();
        fetch(&http, &net, "https://mp-repo.blishhud.com/repo-latest.json").unwrap().body.read_to_string(&mut body).unwrap();
        let repo: Value = serde_json::from_str(&body).unwrap();
        let mut hosts: Vec<String> = Vec::new();
        let mut best: Option<(f64, String)> = None;
        for e in repo.as_array().unwrap() {
            let (Some(url), Some(size)) = (e["Download"].as_str(), e["Size"].as_f64()) else { continue };
            let Ok(u) = url::Url::parse(url) else { continue };
            let host = u.host_str().unwrap_or("").to_string();
            if !hosts.contains(&host) {
                hosts.push(host.clone());
            }
            if host == "github.com" && size > 0.0 && best.as_ref().is_none_or(|(b, _)| size < *b) {
                best = Some((size, url.to_string()));
            }
        }
        println!("download hosts in the repository: {hosts:?}");
        let (size, url) = best.expect("a github.com pack");
        println!("smallest github pack: {size} MB {url}");
        lock(&hops).clear();
        let d = tempfile::tempdir().unwrap();
        let mut f = Files::new(d.path().join("files"), Box::new(Logged(UreqHttp::new(), hops.clone())), Box::new(Pk(None)));
        let p = "live.a".to_string();
        f.ask(Job::Download { n: 1, plugin: p.clone(), network: net, url, path: "packs/pack.taco".into() });
        let mut done = None;
        for _ in 0..24000 {
            if let Some(Call::Done { result, .. }) = f.poll().into_iter().find(|c| matches!(c, Call::Done { .. })) {
                done = Some(result);
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        for h in lock(&hops).iter() {
            println!("hop: {h}");
        }
        let info = done.expect("no answer in 120 s").expect("download failed");
        println!("downloaded: {info}");
        let store = f.stores().get(&p).unwrap();
        let top = store.list("packs/pack.taco").unwrap();
        println!("top-level entries: {}", top.len());
        let mut todo = vec!["packs/pack.taco".to_string()];
        let mut xml = None;
        while let (None, Some(dir)) = (&xml, todo.pop()) {
            for e in store.list(&dir).unwrap() {
                let path = format!("{dir}/{}", e.name);
                if e.dir {
                    todo.push(path);
                } else if e.name.to_lowercase().ends_with(".xml") && xml.is_none() {
                    xml = Some(path);
                }
            }
        }
        let xml = xml.expect("an .xml entry");
        let bytes = store.read(&xml).unwrap();
        println!("read {xml}: {} bytes", bytes.len());
        assert!(!bytes.is_empty());
    }
}
