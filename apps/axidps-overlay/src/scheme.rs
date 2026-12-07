//! `axidps-plugin://<id>/<path>`: serves plugin files to the page's frames, with a
//! Content-Security-Policy, and the host's network backstop.
//!
//! `_sdk/<p>` comes from the overlay's `sdk/` folder; anything else from that plugin's folder.
//! An unknown id, a plugin the player hasn't enabled, or a path that does not resolve is a 404. Every HTML 200 carries the plugin's
//! CSP (`axidps_plugins::serve::csp`) as an injected `<meta>`: at Servo `75d20deef` a CSP
//! *header* on a framed document panics the script thread whenever an ancestor has an opaque
//! origin (`components/script/dom/security/csp.rs:225`, `Url::parse("null")`), and the overlay
//! page's origin is opaque.
//!
//! Only HTML is served as a page (a frame's document, an `<embed>` or `<object>`): any other type
//! there, an SVG above all, would be a document with script and no CSP. As an image, a script or
//! a style, every type is served.
//!
//! A meta policy does not survive a frame navigating itself away, so `PluginState::guard` (called
//! from both `load_web_resource` delegates) also refuses every http(s) load whose host no enabled
//! plugin declared in `network`, and every `file:` load outside the overlay's page and SDK folders
//! (a `file://host/` URL is a UNC path on Windows: SMB or WebDAV to any server). It refuses every
//! `data:` and `blob:` page too: those documents would carry no policy.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, RwLock};

use crate::files::Stores;
use axidps_plugins::manifest::Manifest;
use axidps_plugins::scan::{Plugin, enabled};
use axidps_plugins::serve;
use content_security_policy::Destination;
use http::HeaderValue;
use http::header::CONTENT_TYPE;
use servo::protocol_handler::{
    DoneChannel, FetchContext, HttpStatus, ProtocolHandler, Request, ResourceFetchTiming,
    Response, ResponseBody,
};
use servo::{WebResourceLoad, WebResourceResponse};

pub const SCHEME: &str = "axidps-plugin";

/// What the host knows about the plugins on disk and which of them the player has on: shared by
/// the scheme handler and the `load_web_resource` backstop, recomputed on every rescan and every
/// save of the page's settings.
#[derive(Default)]
pub struct PluginState {
    /// The last scan.
    plugins: RwLock<Vec<Plugin>>,
    /// The saved `plugins` object (`{<id>: {enabled, granted}}`) from ui.json or the page's latest
    /// save.
    saved: RwLock<serde_json::Value>,
    /// Every *enabled* plugin (`scan::enabled`, the page's own rule): id to its folder and
    /// manifest. A plugin the player never enabled is neither served nor reachable, so a frame
    /// can't navigate itself into it (and get its CSP and network).
    map: RwLock<HashMap<String, (PathBuf, Manifest)>>,
    /// The `network` entries of those plugins, recomputed with the map.
    hosts: RwLock<Vec<String>>,
    /// The folders `file:` loads may come from (the overlay's page and SDK), each as a directory
    /// URL to match lexically and as a canonical path.
    files: RwLock<Vec<(url::Url, PathBuf)>>,
    /// The logs core saved this session (the live feed's `logs`), by file name: what
    /// `_logs/<name>` serves to plugins with the `logs` permission. Nothing else on disk is
    /// reachable that way.
    logs: RwLock<HashMap<String, PathBuf>>,
    /// The per-plugin file stores (`_files/<path>` serves to plugins with the `files`
    /// permission). Unset: `_files/` answers 404.
    stores: RwLock<Option<Stores>>,
    /// The enabled plugins with the `world` permission, in scan order (the order layer caps are
    /// shared in).
    world: RwLock<Vec<String>>,
    /// Bumped on every recompute (`generation`).
    generation: std::sync::atomic::AtomicU64,
    blocked: Mutex<Blocked>,
}

/// How many refused hosts are remembered (each logged once); past that, refusals are logged
/// through a rate limit, so a plugin fetching random hosts can neither grow memory nor flood the
/// log.
const MAX_BLOCKED: usize = 256;

struct Blocked {
    seen: HashSet<String>,
    gate: axidps_plugins::logline::Gate,
}

impl Default for Blocked {
    fn default() -> Self {
        Blocked {
            seen: HashSet::new(),
            gate: axidps_plugins::logline::Gate::named(5, "blocked"),
        }
    }
}

impl PluginState {
    /// A new scan.
    pub fn set(&self, plugins: &[Plugin]) {
        *self.plugins.write().unwrap() = plugins.to_vec();
        self.recompute();
    }

    /// The plugins of the last scan that the player has on (`scan::enabled`).
    pub fn enabled_plugins(&self) -> Vec<Plugin> {
        let saved = self.saved.read().unwrap();
        let plugins = self.plugins.read().unwrap();
        plugins.iter().filter(|p| enabled(p, &saved)).cloned().collect()
    }

    /// Enabled plugin `id`'s manifest, or None.
    pub fn manifest(&self, id: &str) -> Option<Manifest> {
        self.map.read().unwrap().get(id).map(|(_, m)| m.clone())
    }

    /// A file `rel` inside enabled plugin `id`'s folder (what `axidps-plugin://<id>/<rel>` would
    /// serve), or None.
    pub fn plugin_file(&self, id: &str, rel: &str) -> Option<PathBuf> {
        let map = self.map.read().unwrap();
        let (dir, _) = map.get(id)?;
        let f = serve::resolve(dir, rel.trim_start_matches('/'))?;
        f.is_file().then_some(f)
    }

    /// Bumped whenever the enabled plugins are worked out again, so a poller can tell when to
    /// look at them (`cursor_packs`) without doing so every frame.
    pub fn generation(&self) -> u64 {
        self.generation.load(std::sync::atomic::Ordering::Acquire)
    }

    /// The enabled plugins that bring cursor files (manifest `cursors`), sorted by name. A listed
    /// file that isn't a file inside the plugin's folder is left out.
    pub fn cursor_packs(&self) -> Vec<axidps_cursors::pack::Pack> {
        let map = self.map.read().unwrap();
        let mut packs: Vec<_> = map
            .iter()
            .filter(|(_, (_, m))| !m.cursors.is_empty())
            .map(|(id, (dir, m))| axidps_cursors::pack::Pack {
                id: id.clone(),
                name: m.name.clone(),
                version: m.version.clone(),
                files: m
                    .cursors
                    .iter()
                    .filter_map(|rel| {
                        let f = serve::resolve(dir, rel)?;
                        f.is_file().then(|| (rel.clone(), f))
                    })
                    .collect(),
            })
            .collect();
        packs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
        packs
    }

    /// The saved `plugins` object changed (ui.json at start, or a `{"save": ...}` from the page).
    pub fn set_saved(&self, saved: serde_json::Value) {
        *self.saved.write().unwrap() = saved;
        self.recompute();
    }

    /// Core's live feed was read again: take its `logs` list. Only `.zevtc`/`.evtc` files whose
    /// listed name is their file name are kept.
    pub fn set_logs(&self, feed: &serde_json::Value) {
        let mut out = HashMap::new();
        for l in feed.get("logs").and_then(|v| v.as_array()).into_iter().flatten() {
            let (Some(name), Some(path)) = (
                l.get("name").and_then(|v| v.as_str()),
                l.get("path").and_then(|v| v.as_str()),
            ) else {
                continue;
            };
            let path = PathBuf::from(path);
            let ext_ok = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("zevtc") || e.eq_ignore_ascii_case("evtc"));
            if ext_ok && path.file_name().and_then(|n| n.to_str()) == Some(name) {
                out.insert(name.to_owned(), path);
            }
        }
        *self.logs.write().unwrap() = out;
    }

    /// The shared per-plugin file stores that `_files/<path>` reads from.
    pub fn set_files(&self, stores: Stores) {
        *self.stores.write().unwrap() = Some(stores);
    }

    /// The bytes at `path` (still percent-encoded) in enabled plugin `id`'s store, for a plugin
    /// with the `files` permission; None for anything else. `Store::read` does the path checks.
    fn files_read(&self, id: &str, path: &str) -> Option<(Vec<u8>, String)> {
        let rel = path.strip_prefix("/_files/")?;
        let has_files = {
            let map = self.map.read().unwrap();
            map.get(id)?.1.permissions.iter().any(|p| p == "files")
        };
        if !has_files {
            return None;
        }
        let name = percent_decode(rel)?;
        if name.is_empty() || name.starts_with('/') || name.contains('\0') {
            return None;
        }
        let store = self.stores.read().unwrap().as_ref()?.get(id).ok()?;
        let body = store.read(&name).ok()?;
        Some((body, name))
    }

    /// The folders `file:` loads may come from. A folder that doesn't exist is left out.
    pub fn set_file_roots(&self, dirs: &[PathBuf]) {
        let mut roots = Vec::new();
        for d in dirs {
            let Ok(canon) = d.canonicalize() else { continue };
            for lexical in [d.as_path(), canon.as_path()] {
                if let Ok(u) = url::Url::from_directory_path(lexical) {
                    roots.push((u, canon.clone()));
                }
            }
        }
        *self.files.write().unwrap() = roots;
    }

    /// Whether a `file:` load of `url` stays inside the overlay's own folders. Checked by the URL
    /// first, so nothing outside them is ever looked up on disk: a host (on Windows a UNC path,
    /// i.e. SMB or WebDAV to any server) is refused outright.
    fn file_allowed(&self, url: &url::Url) -> bool {
        if url
            .host_str()
            .is_some_and(|h| !h.is_empty() && !h.eq_ignore_ascii_case("localhost"))
        {
            return false;
        }
        let path = url.path();
        let roots = self.files.read().unwrap();
        if path.to_ascii_lowercase().contains("%5c")
            || !roots.iter().any(|(u, _)| path.starts_with(u.path()))
        {
            return false;
        }
        let Ok(file) = url.to_file_path() else {
            return false;
        };
        // Inside a root by name; a symlink there must not lead out. A file that isn't there
        // (the page's optional version.js) fails to load by itself.
        match file.canonicalize() {
            Ok(file) => roots.iter().any(|(_, c)| file.starts_with(c)),
            Err(_) => true,
        }
    }

    /// The enabled plugin ids that have the `world` permission, in scan order.
    pub fn world_plugins(&self) -> Vec<String> {
        self.world.read().unwrap().clone()
    }

    fn recompute(&self) {
        let world: Vec<String> = {
            let plugins = self.plugins.read().unwrap();
            let saved = self.saved.read().unwrap();
            plugins
                .iter()
                .filter(|p| enabled(p, &saved))
                .filter_map(|p| p.manifest.as_ref())
                .filter(|m| m.permissions.iter().any(|x| x == "world"))
                .map(|m| m.id.clone())
                .collect()
        };
        *self.world.write().unwrap() = world;
        let map: HashMap<_, _> = {
            let plugins = self.plugins.read().unwrap();
            let saved = self.saved.read().unwrap();
            plugins
                .iter()
                .filter(|p| enabled(p, &saved))
                .filter_map(|p| {
                    p.manifest
                        .clone()
                        .map(|m| (m.id.clone(), (p.dir.clone(), m)))
                })
                .collect()
        };
        let mut hosts: Vec<String> = map
            .values()
            .flat_map(|(_, m)| m.network.iter().cloned())
            .collect();
        hosts.sort();
        hosts.dedup();
        *self.hosts.write().unwrap() = hosts;
        *self.map.write().unwrap() = map;
        // After the map, so whoever sees the new generation reads the new map.
        self.generation.fetch_add(1, std::sync::atomic::Ordering::Release);
    }

    fn host_allowed(&self, host: &str) -> bool {
        self.hosts
            .read()
            .unwrap()
            .iter()
            .any(|e| serve::host_matches(e, host))
    }

    /// What to refuse (and log) for a load of `url`, or `None` to let it through: an http(s)
    /// load to a host no enabled plugin declared, over plain http, or to a port other than 443; a `file:` load from
    /// anywhere but the overlay's page and SDK folders. Every other scheme (`axidps-plugin://`,
    /// `data:`, `blob:`, ...) passes; `refuse_load` refuses `data:` and `blob:` pages.
    fn refuse(&self, url: &url::Url) -> Option<String> {
        // Servo hands this delegate every load, `file:` and the plugin scheme included.
        if url.scheme() == "file" {
            return match self.file_allowed(url) {
                true => None,
                false => Some(match url.host_str() {
                    Some(h) if !h.is_empty() => format!("file://{h}"),
                    _ => "file: outside the overlay".to_owned(),
                }),
            };
        }
        if !matches!(url.scheme(), "http" | "https") {
            return None;
        }
        let host = url.host_str().unwrap_or("").to_owned();
        // HTTPS on its default port only (`port()` is `None` for 443): a declared host's other
        // ports are other services. A WebSocket arrives here rewritten to https.
        if url.scheme() == "https" && url.port().is_none() && self.host_allowed(&host) {
            return None;
        }
        Some(match url.port() {
            Some(p) => format!("{host}:{p}"),
            None => host,
        })
    }

    /// `refuse` for one hop of a load. Servo shows this delegate only a load's first URL, on every
    /// hop of a redirect chain, so a declared host could otherwise send a plugin anywhere: an
    /// http(s) load that has been redirected is refused outright, with its first host in the log.
    /// An http(s) page load (a frame navigating, or an `<embed>`/`<object>`) is refused too: the
    /// host list is every enabled plugin's hosts together, so a plugin could otherwise open a page
    /// another plugin declared, and that page would then run inside the overlay. Plugins only
    /// `fetch` from their hosts, which their own CSP limits.
    ///
    /// A `data:` or `blob:` page is refused as well: a plugin frame navigating itself to one would
    /// run a document its plugin's CSP doesn't reach.
    fn refuse_load(&self, url: &url::Url, is_redirect: bool, dest: Destination) -> Option<String> {
        if matches!(url.scheme(), "data" | "blob") && is_page(dest) {
            return Some(format!("page {}:", url.scheme()));
        }
        if matches!(url.scheme(), "http" | "https") {
            let host = url.host_str().unwrap_or("");
            if is_redirect {
                return Some(format!("redirect from {host}"));
            }
            if builtin_allowed(url, dest) {
                return None;
            }
            if is_page(dest) {
                return Some(format!("page {host}"));
            }
        }
        self.refuse(url)
    }

    /// The log lines for refusing `what` at `now`: `blocked <what>` the first time, for the first
    /// `MAX_BLOCKED` of them; past that, every refusal, at most 5 a second.
    fn blocked_lines(&self, what: &str, now: std::time::Instant) -> Vec<String> {
        let mut b = self.blocked.lock().unwrap();
        let line = format!("blocked {}", axidps_plugins::logline::clean(what));
        if b.seen.contains(what) {
            return Vec::new();
        }
        if b.seen.len() < MAX_BLOCKED {
            b.seen.insert(what.to_owned());
            return vec![line];
        }
        let (pass, dropped) = b.gate.pass(now);
        dropped.into_iter().chain(pass.then_some(line)).collect()
    }

    /// The network backstop: a refused load (`refuse`) gets an empty 403, logged once per host
    /// (`blocked_lines`).
    pub fn guard(&self, load: WebResourceLoad) {
        let url = load.request.url.as_url();
        let Some(host) = self.refuse_load(url, load.request.is_redirect, load.request.destination) else {
            return; // dropped without intercept: the load continues as normal
        };
        for line in self.blocked_lines(&host, std::time::Instant::now()) {
            println!("{line}");
        }
        let resp = WebResourceResponse::new(url.clone())
            .status_code(http::StatusCode::FORBIDDEN)
            .status_message(b"Forbidden".to_vec());
        // Dropping the returned load finishes it with an empty body.
        let _ = load.intercept(resp);
    }
}

/// Whether a load of `dest` becomes a document: a frame's (or the top level's), an `<embed>`'s or
/// an `<object>`'s.
fn is_page(dest: Destination) -> bool {
    matches!(
        dest,
        Destination::Document
            | Destination::IFrame
            | Destination::Frame
            | Destination::Embed
            | Destination::Object
    )
}

/// What the plugin scheme answers.
enum Served {
    /// The body, CSP injected into HTML, and its type.
    File(Vec<u8>, &'static str),
    /// A 404: an unknown or disabled plugin, or a path that does not resolve.
    NotFound,
    /// A 403: a page load of anything but HTML.
    NotAPage,
}

/// The overlay's own loads from ArenaNet's public API: a skill's icon address (a `fetch` from
/// `api.guildwars2.com`) and the icon (an image from `render.guildwars2.com`), for the Details
/// window. HTTPS on the default port, nothing else from either host.
const BUILTIN: &[(&str, Destination)] = &[
    ("api.guildwars2.com", Destination::None),
    ("render.guildwars2.com", Destination::Image),
];

fn builtin_allowed(url: &url::Url, dest: Destination) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && BUILTIN
            .iter()
            .any(|&(h, d)| d == dest && url.host_str() == Some(h))
}

/// `%XX` escapes decoded (a log's name has spaces and parentheses); `None` for a broken escape
/// or a name that isn't UTF-8.
fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

pub struct PluginScheme {
    state: Arc<PluginState>,
    /// `<overlay>/sdk`.
    sdk: PathBuf,
}

impl PluginScheme {
    pub fn new(state: Arc<PluginState>, sdk: PathBuf) -> Self {
        PluginScheme { state, sdk }
    }

    /// `(file, csp)` for a request: `csp` is that plugin's policy, used for HTML only.
    fn find(&self, id: &str, path: &str) -> Option<(PathBuf, String)> {
        let rel = path.strip_prefix('/')?;
        let map = self.state.map.read().unwrap();
        let (dir, manifest) = map.get(id)?;
        if let Some(name) = rel.strip_prefix("_logs/") {
            // A log core listed, to a plugin that asked for `logs` (enabled: so granted).
            if !manifest.permissions.iter().any(|p| p == "logs") {
                return None;
            }
            let name = percent_decode(name)?;
            let file = self.state.logs.read().unwrap().get(&name)?.clone();
            return file.is_file().then(|| (file, serve::csp(manifest)));
        }
        let file = match rel.strip_prefix("_sdk/") {
            Some(p) => serve::resolve(&self.sdk, p)?,
            None => serve::resolve(dir, rel)?,
        };
        Some((file, serve::csp(manifest)))
    }

    /// The answer to a load of `url` as `dest`: HTML gets its plugin's CSP; a page load
    /// (`is_page`) of any other type is refused, since only HTML carries that CSP.
    fn serve(&self, url: &url::Url, dest: Destination) -> Served {
        if url.path().starts_with("/_files/") {
            // Plugin data, never a page: it carries no CSP.
            if is_page(dest) {
                return Served::NotAPage;
            }
            return match self.state.files_read(url.host_str().unwrap_or(""), url.path()) {
                Some((body, name)) => Served::File(body, serve::mime(Path::new(&name))),
                None => Served::NotFound,
            };
        }
        let Some((file, csp)) = self.find(url.host_str().unwrap_or(""), url.path()) else {
            return Served::NotFound;
        };
        let mime = serve::mime(&file);
        let html = mime.starts_with("text/html");
        if is_page(dest) && !html {
            return Served::NotAPage;
        }
        let Ok(body) = std::fs::read(&file) else {
            return Served::NotFound;
        };
        let body = if html {
            serve::with_csp_meta(body, &csp)
        } else {
            body
        };
        Served::File(body, mime)
    }
}

impl ProtocolHandler for PluginScheme {
    fn load<'a>(
        &'a self,
        request: &'a mut Request,
        _done_chan: &mut DoneChannel,
        _context: &FetchContext,
    ) -> Pin<Box<dyn Future<Output = Response> + Send + 'a>> {
        let url = request.current_url();
        let mut r = Response::new(url.clone(), ResourceFetchTiming::new(request.timing_type()));
        match self.serve(url.as_url(), request.destination) {
            Served::File(body, mime) => {
                r.headers
                    .insert(CONTENT_TYPE, HeaderValue::from_static(mime));
                *r.body.lock() = ResponseBody::Done(body);
                r.status = HttpStatus::default();
            }
            Served::NotAPage => {
                println!("plugin scheme: not a page: {url}");
                *r.body.lock() = ResponseBody::Done(Vec::new());
                r.status = HttpStatus::new_raw(403, b"Forbidden".to_vec());
            }
            Served::NotFound => {
                println!("plugin scheme: not found: {url}");
                *r.body.lock() = ResponseBody::Done(Vec::new());
                r.status = HttpStatus::new_raw(404, b"Not Found".to_vec());
            }
        }
        Box::pin(std::future::ready(r))
    }

    /// Local files, like `file:`. Without this Servo blocks the page's frames as mixed content
    /// ("Blocked as mixed content": a frame's URL must be potentially trustworthy).
    fn is_secure(&self) -> bool {
        true
    }

    /// A plugin's `fetch` of its own `_files/` and `_logs/` (`axidps.files.read`,
    /// `axidps.logs.fetch`). `axidps-plugin:` isn't a special scheme, so a plugin frame's origin is
    /// opaque and never "same origin" with its own URLs: without this Servo refuses every such
    /// fetch ("Unsupported scheme"). The plugin's CSP `connect-src` still limits a frame to its
    /// own origin and its `network` hosts.
    fn is_fetchable(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    /// `files.read` and `logs.fetch` are `fetch`es from an opaque origin: Servo answers them only
    /// for a fetchable scheme.
    #[test]
    fn plugin_scheme_is_fetchable() {
        let (_dir, scheme) = setup();
        assert!(scheme.is_fetchable());
        assert!(scheme.is_secure());
    }

    /// A bundled plugin `axidps.b` and two player plugins, `p.on` (declares on.example.com) and
    /// `p.off` (declares off.example.com), each with an index.html; the SDK folder with axidps.js.
    fn setup() -> (tempfile::TempDir, PluginScheme) {
        let t = tempfile::tempdir().unwrap();
        let mk = |dir: &str, id: &str, network: &str| {
            let d = t.path().join(dir).join(id);
            fs::create_dir_all(&d).unwrap();
            fs::write(
                d.join(axidps_plugins::MANIFEST_FILE),
                format!(
                    r#"{{"id":"{id}","name":"n","version":"1.0.0","api":1,"permissions":["fight"],
                    "network":[{network}],"windows":[{{"id":"w","title":"t","entry":"index.html"}}]}}"#
                ),
            )
            .unwrap();
            fs::write(d.join("index.html"), "<p>").unwrap();
        };
        mk("bundled", "axidps.b", "");
        mk("player", "p.on", r#""on.example.com""#);
        mk("player", "p.off", r#""off.example.com""#);
        let sdk = t.path().join("sdk");
        fs::create_dir_all(&sdk).unwrap();
        fs::write(sdk.join("axidps.js"), "1").unwrap();
        let state = Arc::new(PluginState::default());
        state.set(&axidps_plugins::scan::scan(
            &t.path().join("bundled"),
            &t.path().join("player"),
        ));
        let scheme = PluginScheme::new(state, sdk);
        (t, scheme)
    }

    #[test]
    fn world_plugins_are_the_enabled_ones_with_world() {
        let t = tempfile::tempdir().unwrap();
        for (id, perm) in [("p.a", "world"), ("p.b", "world"), ("p.c", "fight")] {
            let d = t.path().join("bundled").join(id);
            fs::create_dir_all(&d).unwrap();
            fs::write(
                d.join(axidps_plugins::MANIFEST_FILE),
                format!(
                    r#"{{"id":"{id}","name":"n","version":"1.0.0","api":1,"permissions":["{perm}"],
                    "windows":[{{"id":"w","title":"t","entry":"index.html"}}]}}"#
                ),
            )
            .unwrap();
            fs::write(d.join("index.html"), "<p>").unwrap();
        }
        let st = PluginState::default();
        st.set(&axidps_plugins::scan::scan(&t.path().join("bundled"), &t.path().join("player")));
        // Bundled plugins are on unless switched off.
        assert_eq!(st.world_plugins(), ["p.a", "p.b"]);
        st.set_saved(json!({"p.b": {"enabled": false}}));
        assert_eq!(st.world_plugins(), ["p.a"]);
        st.set_saved(json!({"p.a": {"enabled": false}, "p.b": {"enabled": false}}));
        assert!(st.world_plugins().is_empty(), "disabled: gone from the list");
    }

    #[test]
    fn cursor_packs_are_the_enabled_plugins_with_cursors() {
        let t = tempfile::tempdir().unwrap();
        for (id, name, cursors) in [("p.a", "Zed", r#"["c/x.cur", "gone.png"]"#), ("p.b", "Alpha", r#"["y.png"]"#), ("p.c", "n", "[]")] {
            let d = t.path().join("bundled").join(id);
            fs::create_dir_all(d.join("c")).unwrap();
            fs::write(
                d.join(axidps_plugins::MANIFEST_FILE),
                format!(
                    r#"{{"id":"{id}","name":"{name}","version":"1.0.0","api":1,"cursors":{cursors},
                    "windows":[{{"id":"w","title":"t","entry":"index.html"}}]}}"#
                ),
            )
            .unwrap();
            fs::write(d.join("index.html"), "<p>").unwrap();
            fs::write(d.join("c/x.cur"), "x").unwrap();
            fs::write(d.join("y.png"), "y").unwrap();
        }
        let st = PluginState::default();
        let g0 = st.generation();
        st.set(&axidps_plugins::scan::scan(&t.path().join("bundled"), &t.path().join("player")));
        assert_ne!(st.generation(), g0, "a scan bumps the generation");
        let packs = st.cursor_packs();
        assert_eq!(packs.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["p.b", "p.a"], "by name");
        assert_eq!(packs[1].name, "Zed");
        assert_eq!(packs[1].files.iter().map(|(r, _)| r.as_str()).collect::<Vec<_>>(), ["c/x.cur"], "a missing file is left out");
        assert!(packs[1].files[0].1.ends_with("c/x.cur"));
        let g1 = st.generation();
        st.set_saved(json!({"p.b": {"enabled": false}}));
        assert_ne!(st.generation(), g1);
        assert_eq!(st.cursor_packs().iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["p.a"], "off: gone");
    }

    #[test]
    fn guard_keeps_file_loads_inside_the_overlay() {
        let t = tempfile::tempdir().unwrap();
        let page = t.path().join("overlay/page");
        let sdk = t.path().join("overlay/sdk");
        fs::create_dir_all(&page).unwrap();
        fs::create_dir_all(&sdk).unwrap();
        fs::write(page.join("index.html"), "<p>").unwrap();
        fs::write(sdk.join("axidps.js"), "1").unwrap();
        fs::write(t.path().join("overlay/secret"), "s").unwrap();
        let st = PluginState::default();
        let file = |p: &std::path::Path| url::Url::from_file_path(p).unwrap();
        // No folders set: every file: load is refused.
        assert!(st.refuse(&file(&page.join("index.html"))).is_some());
        st.set_file_roots(&[page.clone(), page.join("../sdk"), t.path().join("missing")]);
        assert_eq!(st.refuse(&file(&page.join("index.html"))), None);
        let mut q = file(&page.join("index.html"));
        q.set_query(Some("test"));
        q.set_fragment(Some("t=00"));
        assert_eq!(st.refuse(&q), None, "the page's own URL, query and fragment");
        assert_eq!(st.refuse(&file(&page.join("index.html")).join("../sdk/axidps.js").unwrap()), None);
        assert_eq!(st.refuse(&file(&page.join("index.html")).join("version.js").unwrap()), None,
            "a missing file inside the page folder fails to load by itself");
        for bad in [
            file(&t.path().join("overlay/secret")),
            url("file:///etc/hostname"),
            file(&page.join("index.html")).join("../secret").unwrap(),
            url(&format!("{}/..%5Csecret", file(&page).as_str())),
            url(&format!("{}/%2e%2e/secret", file(&page).as_str())),
        ] {
            assert_eq!(st.refuse(&bad).as_deref(), Some("file: outside the overlay"), "{bad}");
        }
        // A host: on Windows a UNC path (SMB/WebDAV), refused without looking.
        let unc = url(&format!("file://attacker.example{}", page.join("index.html").display()));
        assert_eq!(st.refuse(&unc).as_deref(), Some("file://attacker.example"));
        assert_eq!(st.refuse(&url("file://attacker.example/s/x.png")).as_deref(), Some("file://attacker.example"));
        let local = url(&format!("file://localhost{}", page.join("index.html").display()));
        assert_eq!(st.refuse(&local), None, "localhost is the local machine");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(t.path().join("overlay/secret"), page.join("leak")).unwrap();
            assert!(st.refuse(&file(&page.join("leak"))).is_some(), "a symlink out of the folder");
        }
    }

    #[test]
    fn blocked_hosts_are_capped_and_rate_limited() {
        let st = PluginState::default();
        let t0 = std::time::Instant::now();
        for i in 0..MAX_BLOCKED {
            assert_eq!(st.blocked_lines(&format!("h{i}.example"), t0), [format!("blocked h{i}.example")]);
        }
        assert!(st.blocked_lines("h0.example", t0).is_empty(), "once per host");
        let past: Vec<String> = (0..100)
            .flat_map(|i| st.blocked_lines(&format!("x{i}.example"), t0))
            .collect();
        assert_eq!(past.len(), 5, "{past:?}");
        assert_eq!(st.blocked.lock().unwrap().seen.len(), MAX_BLOCKED);
        let later = st.blocked_lines("y.example", t0 + std::time::Duration::from_secs(2));
        assert_eq!(later, ["… 95 blocked lines dropped", "blocked y.example"]);
        assert_eq!(st.blocked_lines("a\nb", t0 + std::time::Duration::from_secs(2)), ["blocked a b"]);
    }

    fn on() -> serde_json::Value {
        json!({"p.on": {"enabled": true, "granted": ["fight", "net:on.example.com"]},
               "p.off": {"enabled": false, "granted": ["fight", "net:off.example.com"]}})
    }

    fn url(s: &str) -> url::Url {
        url::Url::parse(s).unwrap()
    }

    #[test]
    fn find_serves_enabled_plugins_only() {
        let (_t, s) = setup();
        // Nothing saved yet: bundled plugins only.
        assert!(s.find("axidps.b", "/index.html").is_some());
        assert!(s.find("p.on", "/index.html").is_none());
        assert!(s.find("p.off", "/index.html").is_none());
        s.state.set_saved(on());
        assert!(s.find("axidps.b", "/index.html").is_some());
        let (file, csp) = s.find("p.on", "/index.html").unwrap();
        assert!(file.ends_with("p.on/index.html"));
        assert!(csp.contains("connect-src https://on.example.com"), "{csp}");
        assert!(s.find("p.on", "/_sdk/axidps.js").is_some());
        assert!(s.find("p.off", "/index.html").is_none(), "installed, never enabled");
        assert!(s.find("p.off", "/_sdk/axidps.js").is_none());
        assert!(s.find("p.on", "/missing.html").is_none());
        assert!(s.find("p.on", "/../p.off/index.html").is_none());
        // Switched off again (the page saves before it asks for a rescan).
        s.state
            .set_saved(json!({"p.on": {"enabled": false, "granted": []}, "axidps.b": {"enabled": false}}));
        assert!(s.find("p.on", "/index.html").is_none());
        assert!(s.find("axidps.b", "/index.html").is_none());
    }

    #[test]
    fn logs_are_served_to_logs_plugins_only_and_only_listed_ones() {
        let (t, s) = setup();
        s.state.set_saved(on());
        let dir = t.path().join("logs").join("WvW (1)");
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join("20261128-120000.zevtc");
        fs::write(&log, b"PK").unwrap();
        let other = dir.join("secret.txt");
        fs::write(&other, b"x").unwrap();
        s.state.set_logs(&json!({"logs": [
            {"name": "20261128-120000.zevtc", "path": log.to_string_lossy()},
            {"name": "secret.txt", "path": other.to_string_lossy()},
            {"name": "renamed.zevtc", "path": log.to_string_lossy()},
        ]}));
        // p.on doesn't ask for `logs`.
        assert!(s.find("p.on", "/_logs/20261128-120000.zevtc").is_none());
        // A trusted plugin with `logs` (bundled here; a player plugin needs it granted).
        let d = t.path().join("bundled").join("axidps.b");
        let m = fs::read_to_string(d.join(axidps_plugins::MANIFEST_FILE)).unwrap();
        fs::write(d.join(axidps_plugins::MANIFEST_FILE), m.replace(r#"["fight"]"#, r#"["fight","logs"]"#)).unwrap();
        s.state.set(&axidps_plugins::scan::scan(&t.path().join("bundled"), &t.path().join("player")));
        let (file, _) = s.find("axidps.b", "/_logs/20261128-120000.zevtc").unwrap();
        assert_eq!(file, log);
        assert!(s.find("axidps.b", "/_logs/20261128%2D120000.zevtc").is_some(), "escapes decoded");
        assert!(s.find("axidps.b", "/_logs/secret.txt").is_none(), "not a log");
        assert!(s.find("axidps.b", "/_logs/renamed.zevtc").is_none(), "name must be the file's");
        assert!(s.find("axidps.b", "/_logs/other.zevtc").is_none(), "not listed");
        assert!(s.find("axidps.b", "/_logs/%zz").is_none());
        // Gone from the list: gone.
        s.state.set_logs(&json!({"logs": []}));
        assert!(s.find("axidps.b", "/_logs/20261128-120000.zevtc").is_none());
    }

    /// `p.on` with the `files` permission and a store under the temp folder.
    fn files_setup(with_perm: bool) -> (tempfile::TempDir, PluginScheme, std::sync::Arc<axidps_plugins::files::Store>) {
        let (t, s) = setup();
        let d = t.path().join("bundled").join("axidps.b");
        let mf = d.join(axidps_plugins::MANIFEST_FILE);
        if with_perm {
            let m = fs::read_to_string(&mf).unwrap();
            fs::write(&mf, m.replace(r#"["fight"]"#, r#"["fight","files"]"#)).unwrap();
        }
        s.state.set(&axidps_plugins::scan::scan(&t.path().join("bundled"), &t.path().join("player")));
        let stores = Stores::new(t.path().join("pf"), 1 << 30);
        s.state.set_files(stores.clone());
        let store = stores.get("axidps.b").unwrap();
        (t, s, store)
    }

    fn doc_url(path: &str) -> url::Url {
        url(&format!("axidps-plugin://axidps.b{path}"))
    }

    fn body(r: Served) -> Option<(Vec<u8>, &'static str)> {
        match r {
            Served::File(b, m) => Some((b, m)),
            _ => None,
        }
    }

    #[test]
    fn files_are_served_to_files_plugins_only() {
        for (perm, ok) in [(false, false), (true, true)] {
            let (t, s, _store) = files_setup(perm);
            let dir = t.path().join("pf").join("axidps.b").join("sub");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("a b.png"), b"PNGDATA").unwrap();
            let got = body(s.serve(&doc_url("/_files/sub/a%20b.png"), Destination::Image));
            if ok {
                assert_eq!(got, Some((b"PNGDATA".to_vec(), "image/png")));
            } else {
                assert_eq!(got, None, "no `files` permission");
            }
        }
    }

    #[test]
    fn files_are_404_without_stores() {
        let (_t, s, _store) = files_setup(true);
        let s2 = PluginScheme::new(Arc::new(PluginState::default()), PathBuf::new());
        assert!(matches!(s2.serve(&doc_url("/_files/a.png"), Destination::Image), Served::NotFound));
        assert!(matches!(s.serve(&doc_url("/_files/missing.png"), Destination::Image), Served::NotFound));
    }

    #[test]
    fn files_serve_zip_entries() {
        use std::io::Write;
        let (t, s, _store) = files_setup(true);
        let dir = t.path().join("pf").join("axidps.b").join("packs");
        fs::create_dir_all(&dir).unwrap();
        let mut z = zip::ZipWriter::new(fs::File::create(dir.join("p.taco")).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("Data/a.png", o).unwrap();
        z.write_all(b"ZIPPED").unwrap();
        z.start_file("Data/H\u{e9}ros' & co.png", o).unwrap();
        z.write_all(b"HERO").unwrap();
        z.finish().unwrap();
        for p in [
            "/_files/packs/p.taco/Data/a.png",
            "/_files/packs/p.taco/data/A.PNG",
        ] {
            assert_eq!(body(s.serve(&doc_url(p), Destination::Image)), Some((b"ZIPPED".to_vec(), "image/png")), "{p}");
        }
        let enc = "/_files/packs/p.taco/Data/H%C3%A9ros'%20%26%20co.png";
        assert_eq!(body(s.serve(&doc_url(enc), Destination::Image)), Some((b"HERO".to_vec(), "image/png")));
    }

    #[test]
    fn files_refuse_bad_paths() {
        let (t, s, _store) = files_setup(true);
        fs::write(t.path().join("pf").join("x"), b"secret").unwrap();
        fs::write(t.path().join("pf").join("axidps.b").join("ok.png"), b"ok").unwrap();
        for p in [
            "/_files/..%2Fx", "/_files/%2Fetc", "/_files/../x", "/_files/a%00b", "/_files/%zz",
            "/_files/%FF", "/_files/", "/_files/sub/..%2F..%2Fx", "/_files/..%5Cx",
        ] {
            assert!(matches!(s.serve(&doc_url(p), Destination::Image), Served::NotFound), "{p}");
        }
        assert!(body(s.serve(&doc_url("/_files/ok.png"), Destination::Image)).is_some());
    }

    #[test]
    fn files_are_never_pages() {
        let (t, s, _store) = files_setup(true);
        fs::write(t.path().join("pf").join("axidps.b").join("x.html"), b"<b>hi</b>").unwrap();
        fs::write(t.path().join("pf").join("axidps.b").join("x.png"), b"png").unwrap();
        for dest in [Destination::Document, Destination::IFrame, Destination::Frame, Destination::Embed, Destination::Object] {
            assert!(matches!(s.serve(&doc_url("/_files/x.html"), dest), Served::NotAPage), "{dest:?}");
            assert!(matches!(s.serve(&doc_url("/_files/x.png"), dest), Served::NotAPage), "{dest:?}");
        }
        assert!(body(s.serve(&doc_url("/_files/x.html"), Destination::None)).is_some());
    }

    #[test]
    fn find_drops_a_plugin_whose_manifest_asks_for_more() {
        let (t, s) = setup();
        s.state.set_saved(on());
        assert!(s.find("p.on", "/index.html").is_some());
        let m = t.path().join("player/p.on").join(axidps_plugins::MANIFEST_FILE);
        let more = fs::read_to_string(&m)
            .unwrap()
            .replace(r#""on.example.com""#, r#""on.example.com", "more.example.com""#);
        fs::write(&m, more).unwrap();
        s.state.set(&axidps_plugins::scan::scan(
            &t.path().join("bundled"),
            &t.path().join("player"),
        ));
        assert!(s.find("p.on", "/index.html").is_none());
        assert!(s.state.refuse(&url("https://more.example.com/")).is_some());
        assert!(s.state.refuse(&url("https://on.example.com/")).is_some());
    }

    #[test]
    fn guard_allows_enabled_plugins_hosts_only() {
        let (_t, s) = setup();
        let st = &s.state;
        assert_eq!(st.refuse(&url("https://on.example.com/x")).as_deref(), Some("on.example.com"));
        st.set_saved(on());
        assert_eq!(st.refuse(&url("https://on.example.com/x")), None);
        assert_eq!(
            st.refuse(&url("https://off.example.com/x")).as_deref(),
            Some("off.example.com"),
            "declared only by a plugin that is not enabled"
        );
        assert_eq!(st.refuse(&url("http://on.example.com/x")).as_deref(), Some("on.example.com"));
        assert_eq!(st.refuse(&url("https://on.example.com:443/x")), None, "the default port");
        assert_eq!(
            st.refuse(&url("https://on.example.com:8443/x")).as_deref(),
            Some("on.example.com:8443"),
            "another port is another service"
        );
        assert_eq!(st.refuse(&url("https://on.example.com:80/x")).as_deref(), Some("on.example.com:80"));
        assert_eq!(st.refuse(&url("https://evil.example/")).as_deref(), Some("evil.example"));
        assert_eq!(st.refuse(&url("axidps-plugin://p.off/index.html")), None);
        st.set_saved(serde_json::Value::Null);
        assert!(st.refuse(&url("https://on.example.com/x")).is_some());
    }

    #[test]
    fn guard_allows_arenanets_api_and_icons_only() {
        let (_t, s) = setup();
        let st = &s.state;
        let api = url("https://api.guildwars2.com/v2/skills?ids=1,2");
        let icon = url("https://render.guildwars2.com/file/ABC/1.png");
        assert_eq!(st.refuse_load(&api, false, Destination::None), None);
        assert_eq!(st.refuse_load(&icon, false, Destination::Image), None);
        // Each host for its own kind of load only, over HTTPS, never as a page or redirected.
        assert!(st.refuse_load(&api, false, Destination::Image).is_some());
        assert!(st.refuse_load(&icon, false, Destination::None).is_some());
        assert!(st.refuse_load(&icon, false, Destination::Document).is_some());
        assert!(st.refuse_load(&api, true, Destination::None).is_some());
        assert!(st.refuse_load(&url("http://render.guildwars2.com/x.png"), false, Destination::Image).is_some());
        assert!(st.refuse_load(&url("https://render.guildwars2.com:8443/x.png"), false, Destination::Image).is_some());
        assert!(st.refuse_load(&url("https://wiki.guildwars2.com/x.png"), false, Destination::Image).is_some());
    }

    #[test]
    fn guard_refuses_redirected_loads() {
        let (_t, s) = setup();
        let st = &s.state;
        st.set_saved(on());
        let fetch = Destination::None;
        assert_eq!(st.refuse_load(&url("https://on.example.com/x"), false, fetch), None);
        assert_eq!(
            st.refuse_load(&url("https://on.example.com/x"), true, fetch).as_deref(),
            Some("redirect from on.example.com"),
            "Servo reports the first URL on every hop, so the target is unknown"
        );
        assert_eq!(st.refuse_load(&url("axidps-plugin://p.on/index.html"), true, fetch), None);
    }

    #[test]
    fn guard_refuses_page_loads_from_declared_hosts() {
        let (_t, s) = setup();
        let st = &s.state;
        st.set_saved(on());
        for dest in [
            Destination::Document,
            Destination::IFrame,
            Destination::Frame,
            Destination::Embed,
            Destination::Object,
        ] {
            assert_eq!(
                st.refuse_load(&url("https://on.example.com/"), false, dest).as_deref(),
                Some("page on.example.com"),
                "{dest:?}"
            );
        }
        for dest in [Destination::None, Destination::Image, Destination::Script, Destination::Style] {
            assert_eq!(st.refuse_load(&url("https://on.example.com/x"), false, dest), None, "{dest:?}");
        }
        let own = url("axidps-plugin://p.on/index.html");
        assert_eq!(st.refuse_load(&own, false, Destination::IFrame), None, "a plugin's own window");
        let img = url("data:image/png;base64,AA==");
        assert_eq!(st.refuse_load(&img, false, Destination::Image), None);
    }

    #[test]
    fn guard_refuses_data_and_blob_pages() {
        // A frame navigating itself to a data: or blob: document would leave its plugin's CSP
        // behind.
        let (_t, s) = setup();
        let st = &s.state;
        st.set_saved(on());
        for dest in [
            Destination::Document,
            Destination::IFrame,
            Destination::Frame,
            Destination::Embed,
            Destination::Object,
        ] {
            assert_eq!(
                st.refuse_load(&url("data:text/html,<script>x</script>"), false, dest).as_deref(),
                Some("page data:"),
                "{dest:?}"
            );
            assert_eq!(
                st.refuse_load(&url("blob:axidps-plugin://p.on/0f0e"), false, dest).as_deref(),
                Some("page blob:"),
                "{dest:?}"
            );
        }
        let data = url("data:image/png;base64,AA==");
        let blob = url("blob:axidps-plugin://p.on/0f0e");
        for dest in [Destination::None, Destination::Image, Destination::Font, Destination::Style] {
            assert_eq!(st.refuse_load(&data, false, dest), None, "{dest:?}");
            assert_eq!(st.refuse_load(&blob, false, dest), None, "{dest:?}");
        }
    }

    #[test]
    fn scheme_serves_pages_as_html_only() {
        let (t, s) = setup();
        s.state.set_saved(on());
        let svg_body = "<svg><script>x</script></svg>";
        fs::write(t.path().join("player/p.on/icon.svg"), svg_body).unwrap();
        fs::write(t.path().join("player/p.on/a.png"), "png").unwrap();
        let svg = url("axidps-plugin://p.on/icon.svg");
        for dest in [
            Destination::Document,
            Destination::IFrame,
            Destination::Frame,
            Destination::Embed,
            Destination::Object,
        ] {
            assert!(matches!(s.serve(&svg, dest), Served::NotAPage), "{dest:?}");
            let png = url("axidps-plugin://p.on/a.png");
            assert!(matches!(s.serve(&png, dest), Served::NotAPage));
            let sdk = url("axidps-plugin://p.on/_sdk/axidps.js");
            assert!(matches!(s.serve(&sdk, dest), Served::NotAPage));
            match s.serve(&url("axidps-plugin://p.on/index.html"), dest) {
                Served::File(body, mime) => {
                    assert!(mime.starts_with("text/html"), "{mime}");
                    let body = String::from_utf8(body).unwrap();
                    assert!(body.contains("Content-Security-Policy"), "{body}");
                }
                _ => panic!("{dest:?}: the plugin's page"),
            }
        }
        match s.serve(&svg, Destination::Image) {
            Served::File(body, mime) => {
                assert_eq!(mime, "image/svg+xml");
                assert_eq!(body, svg_body.as_bytes());
            }
            _ => panic!("an SVG as an image runs no script"),
        }
        let sdk = url("axidps-plugin://p.on/_sdk/axidps.js");
        assert!(matches!(s.serve(&sdk, Destination::Script), Served::File(..)));
        let off = url("axidps-plugin://p.off/icon.svg");
        assert!(matches!(s.serve(&off, Destination::Image), Served::NotFound));
        let missing = url("axidps-plugin://p.on/missing.svg");
        assert!(matches!(s.serve(&missing, Destination::IFrame), Served::NotFound));
    }
}
