//! The browser preview server behind `axidps plugin preview`: a std-only HTTP/1.1 server on
//! 127.0.0.1, one thread per connection, GET only. It serves the overlay page, the SDK and
//! plugin folders the way the overlay host does, plus a change feed for reload on save.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axidps_plugins::manifest::Manifest;
use axidps_plugins::scan::{self, Plugin};
use axidps_plugins::serve::{csp, mime, resolve};
use axidps_plugins::watch::{PluginSnap, Snapshot, Watcher};

/// The longest request head accepted.
const MAX_HEAD: usize = 8 * 1024;
/// How long a client may take to send its request head.
const HEAD_TIMEOUT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(250);
const KEEPALIVE: Duration = Duration::from_secs(15);

pub struct Config {
    /// The overlay page folder (`index.html`, `fonts/`).
    pub page: PathBuf,
    pub sdk: PathBuf,
    /// The bundled plugins folder (a folder of plugin folders).
    pub bundled: PathBuf,
    /// The plugin folder being developed.
    pub folder: Option<PathBuf>,
    /// The Servo lane (`--servo`): renders a demo state through the real overlay host.
    pub servo: Option<Servo>,
    /// The hub's design mockup (a checkout's docs/design/hub-mock.html), served at /_mock.html for
    /// the workbench's Mock lane.
    pub mock: Option<PathBuf>,
}

/// How `/_servo.png` renders: `tools/overlay-fake-dll.py --shot` from a checkout, with the overlay
/// host it should run (its own default when None).
pub struct Servo {
    pub script: PathBuf,
    pub host: Option<PathBuf>,
}

pub struct Server {
    pub port: u16,
    /// What the plugin scan said at start (ignored duplicates and the like).
    pub log: Vec<String>,
}

type Subscribers = Arc<Mutex<Vec<Sender<String>>>>;

struct State {
    page: PathBuf,
    sdk: PathBuf,
    bundled: PathBuf,
    /// The canonical plugin folder, and its parent (the "player" folder the scan reads).
    mine: Option<(PathBuf, PathBuf)>,
    servo: Option<Servo>,
    mock: Option<PathBuf>,
    /// One Servo render at a time (each runs a whole overlay host).
    servo_lock: Mutex<()>,
    subscribers: Subscribers,
    port: u16,
}

impl State {
    /// The bundled plugins plus the plugin folder under development, and which one that is.
    fn plugins(&self) -> (Vec<Plugin>, Vec<String>) {
        let Some((dir, parent)) = &self.mine else {
            return scan::scan_logged(&self.bundled, Path::new(""));
        };
        let (mut all, log) = scan::scan_logged(&self.bundled, parent);
        all.retain(|p| p.bundled || p.dir == *dir);
        (all, log)
    }

    fn is_mine(&self, p: &Plugin) -> bool {
        !p.bundled && self.mine.as_ref().is_some_and(|(dir, _)| p.dir == *dir)
    }

    /// The plugin folder under development, plus the page and SDK folders (under the `@page`
    /// and `@sdk` keys, which no plugin folder can have: ids and folder names never start
    /// with `@` here). A change to those reloads the whole page instead of one plugin.
    fn snapshot(&self) -> Snapshot {
        let mut snap = match &self.mine {
            Some((dir, parent)) => {
                let mut snap = Snapshot::take(parent);
                let name = dir.file_name().map(|n| n.to_string_lossy().into_owned());
                snap.plugins
                    .retain(|folder, _| Some(folder) == name.as_ref());
                snap
            }
            None => Snapshot::default(),
        };
        for (key, dir) in [(PAGE_KEY, &self.page), (SDK_KEY, &self.sdk)] {
            snap.plugins
                .insert(key.to_owned(), PluginSnap::folder(dir, key));
        }
        snap
    }
}

/// The change feed's names for the page and SDK folders.
const PAGE_KEY: &str = "@page";
const SDK_KEY: &str = "@sdk";

/// Binds 127.0.0.1:`port` (0 picks one) and serves in background threads.
pub fn start(config: Config, port: u16) -> io::Result<Server> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let port = listener.local_addr()?.port();
    let mine = match &config.folder {
        Some(f) => {
            let dir = f.canonicalize()?;
            let parent = dir
                .parent()
                .map(Path::to_path_buf)
                .ok_or_else(|| io::Error::other("the plugin folder has no parent folder"))?;
            Some((dir, parent))
        }
        None => None,
    };
    let state = Arc::new(State {
        page: config.page,
        sdk: config.sdk,
        bundled: config.bundled,
        mine,
        servo: config.servo,
        mock: config.mock,
        servo_lock: Mutex::new(()),
        subscribers: Arc::default(),
        port,
    });
    let (_, log) = state.plugins();

    // The baseline is taken before any client can connect, so a save is never missed.
    let mut watcher = Watcher::new();
    watcher.tick(Instant::now(), state.snapshot());
    let poll_state = Arc::clone(&state);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(POLL);
            for id in watcher.tick(Instant::now(), poll_state.snapshot()) {
                poll_state
                    .subscribers
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .retain(|s| s.send(id.clone()).is_ok());
            }
        }
    });
    std::thread::spawn(move || {
        for stream in listener.incoming().filter_map(Result::ok) {
            let state = Arc::clone(&state);
            std::thread::spawn(move || {
                let _ = handle(stream, &state);
            });
        }
    });
    Ok(Server { port, log })
}

enum Reply {
    Status(u16, &'static str),
    File { path: PathBuf, csp: Option<String> },
    Json(String),
    Events,
    /// A Servo render of `index.html?<query>`.
    Servo(String),
}

fn handle(mut stream: TcpStream, state: &State) -> io::Result<()> {
    stream.set_read_timeout(Some(HEAD_TIMEOUT))?;
    stream.set_write_timeout(Some(HEAD_TIMEOUT))?;
    let Some(head) = read_head(&mut stream)? else {
        return respond(&mut stream, 400, "text/plain", &[], b"bad request");
    };
    let mut lines = head.split("\r\n");
    let mut request = lines.next().unwrap_or("").split(' ');
    let (method, target) = (request.next().unwrap_or(""), request.next().unwrap_or(""));
    if method != "GET" {
        return respond(
            &mut stream,
            405,
            "text/plain",
            &[("Allow", "GET")],
            b"GET only",
        );
    }
    // A page on another site must not read this server through a rebound name. Only this
    // server's own loopback address and port pass, and only the re-serialised value is used.
    let host = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.eq_ignore_ascii_case("host"))
        .and_then(|(_, v)| own_host(v.trim(), state.port));
    let Some(host) = host else {
        return respond(&mut stream, 400, "text/plain", &[], b"bad host");
    };
    let path = target.split(['?', '#']).next().unwrap_or("");
    let query = target
        .split('#')
        .next()
        .and_then(|t| t.split_once('?'))
        .map_or("", |(_, q)| q);
    let reply = if path == "/_servo.png" {
        Reply::Servo(query.to_owned())
    } else {
        route(state, path, &host)
    };
    match reply {
        Reply::Status(code, text) => respond(&mut stream, code, "text/plain", &[], text.as_bytes()),
        Reply::Json(body) => respond(&mut stream, 200, "application/json", &[], body.as_bytes()),
        Reply::File { path, csp } => match std::fs::read(&path) {
            Ok(body) => {
                let headers: Vec<(&str, &str)> = csp
                    .as_deref()
                    .map(|c| ("Content-Security-Policy", c))
                    .into_iter()
                    .collect();
                respond(&mut stream, 200, mime(&path), &headers, &body)
            }
            Err(_) => respond(&mut stream, 404, "text/plain", &[], b"not found"),
        },
        Reply::Events => events(stream, state),
        Reply::Servo(q) => match servo_shot(state, &q) {
            Ok(png) => respond(&mut stream, 200, "image/png", &[], &png),
            Err((code, why)) => respond(&mut stream, code, "text/plain", &[], why.as_bytes()),
        },
    }
}

/// The request head, or None when it is too long or not UTF-8.
fn read_head(stream: &mut TcpStream) -> io::Result<Option<String>> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        if buf.len() > MAX_HEAD {
            return Ok(None);
        }
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Ok(String::from_utf8(buf).ok())
}

fn route(state: &State, path: &str, host: &str) -> Reply {
    let file = |root: &Path, rel: &str, csp: Option<String>| match resolve(root, rel) {
        Some(path) => Reply::File { path, csp },
        None => Reply::Status(404, "not found"),
    };
    match path {
        "/plugins.json" => {
            let (plugins, _) = state.plugins();
            let mut json = scan::to_page_json(&plugins);
            if let Some(list) = json.as_array_mut() {
                for (entry, plugin) in list.iter_mut().zip(&plugins) {
                    if state.is_mine(plugin) {
                        entry["preview"] = true.into();
                    }
                }
            }
            Reply::Json(json.to_string())
        }
        "/_fonts.json" => {
            let (plugins, _) = state.plugins();
            Reply::Json(serde_json::Value::Array(scan::pack_fonts(&plugins)).to_string())
        }
        "/_events" => Reply::Events,
        "/_servo.json" => Reply::Json(serde_json::json!({"on": state.servo.is_some()}).to_string()),
        "/_mock.html" => match &state.mock {
            Some(path) => Reply::File {
                path: path.clone(),
                csp: None,
            },
            None => Reply::Status(404, "no mockup: run the preview from a checkout"),
        },
        "/" => file(&state.page, "index.html", None),
        _ => {
            let Some(rest) = path.strip_prefix('/') else {
                return Reply::Status(404, "not found");
            };
            if let Some(f) = rest.strip_prefix("_sdk/fonts/") {
                file(&state.page.join("fonts"), f, None)
            } else if let Some(f) = rest
                .strip_prefix("_sdk/")
                .or_else(|| rest.strip_prefix("sdk/"))
            {
                // `/sdk/`: the demo page's own `../sdk/axidps.js` (sdk/ beside page/ when installed).
                file(&state.sdk, f, None)
            } else if let Some(rest) = rest.strip_prefix("plugins/") {
                let Some((id, rel)) = rest.split_once('/') else {
                    return Reply::Status(404, "not found");
                };
                let (plugins, _) = state.plugins();
                let found = plugins
                    .iter()
                    .find(|p| scan::loadable(p) && p.manifest.as_ref().is_some_and(|m| m.id == id));
                let Some((plugin, manifest)) =
                    found.and_then(|p| p.manifest.as_ref().map(|m| (p, m)))
                else {
                    return Reply::Status(404, "not found");
                };
                if let Some(f) = rel.strip_prefix("_sdk/") {
                    file(&state.sdk, f, None)
                } else {
                    file(&plugin.dir, rel, Some(preview_csp(manifest, host)))
                }
            } else {
                file(&state.page, rest, None)
            }
        }
    }
}

/// The overlay's policy for `m` with each `axidps-plugin://<id>` source replaced by where the
/// browser reaches the plugin and the SDK (`http://<host>/plugins/<id>/ http://<host>/_sdk/`); nothing else changes, so an
/// author sees the same allow/deny as in the overlay.
fn preview_csp(m: &Manifest, host: &str) -> String {
    csp(m).replace(
        &format!("axidps-plugin://{}", m.id),
        &format!("http://{host}/plugins/{}/ http://{host}/_sdk/", m.id),
    )
}

/// `host:port` for a Host header that is exactly 127.0.0.1, localhost or [::1] with `port`.
fn own_host(value: &str, port: u16) -> Option<String> {
    let (name, p) = value.rsplit_once(':')?;
    let name = name.to_ascii_lowercase();
    if !matches!(name.as_str(), "127.0.0.1" | "localhost" | "[::1]") || p != port.to_string() {
        return None;
    }
    Some(format!("{name}:{port}"))
}

fn respond(
    stream: &mut TcpStream,
    code: u16,
    content_type: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> io::Result<()> {
    let reason = match code {
        200 => "OK",
        400 => "Bad Request",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Error",
    };
    let mut head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// The longest a Servo render may take (the host starts, the page settles, the shot is drawn).
const SERVO_TIMEOUT: Duration = Duration::from_secs(150);

/// A demo query the Servo lane passes on: what the workbench builds (`demo&hub&page=plugin:a.b`),
/// nothing that could reach a shell or another path.
fn servo_query_ok(q: &str) -> bool {
    !q.is_empty()
        && q.len() <= 512
        && q.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"=&:._%+-".contains(&b))
}

/// `screen=WxH` from a demo query, else 2560x1440.
fn servo_screen(q: &str) -> String {
    q.split('&')
        .find_map(|kv| kv.strip_prefix("screen="))
        .filter(|v| {
            v.split_once('x').is_some_and(|(w, h)| {
                !w.is_empty()
                    && !h.is_empty()
                    && (w.len() + h.len()) <= 10
                    && w.bytes().chain(h.bytes()).all(|b| b.is_ascii_digit())
            })
        })
        .unwrap_or("2560x1440")
        .to_owned()
}

/// Renders `index.html?<q>` through the real overlay host (`overlay-fake-dll.py --shot`) and
/// returns the PNG. `?sample` installs the page's sample plugin (`demo-plugin/`) first.
fn servo_shot(state: &State, q: &str) -> Result<Vec<u8>, (u16, String)> {
    let Some(servo) = &state.servo else {
        return Err((
            404,
            "the Servo lane is off: start the preview with --servo".into(),
        ));
    };
    if !servo_query_ok(q) {
        return Err((400, "bad demo query".into()));
    }
    let _one = state.servo_lock.lock().unwrap_or_else(|e| e.into_inner());
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let out = std::env::temp_dir().join(format!(
        "axidps-servo-{}-{}",
        std::process::id(),
        N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let page = state.page.join("index.html");
    let mut cmd = std::process::Command::new("python3");
    cmd.arg(&servo.script)
        .args([
            "--shot",
            "--headless",
            "--screen",
            &servo_screen(q),
            "--out",
        ])
        .arg(&out)
        .arg("--page")
        .arg(format!("{}?{q}", page.display()));
    if let Some(h) = &servo.host {
        cmd.arg("--host").arg(h);
    }
    if q.split('&').any(|kv| kv == "sample") {
        cmd.arg("--plugin").arg(state.page.join("demo-plugin"));
    }
    let mut child = cmd
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| (500, format!("cannot run {}: {e}", servo.script.display())))?;
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) if start.elapsed() > SERVO_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(_) => break None,
        }
    };
    let png = std::fs::read(out.join("shot.png"));
    let log = std::fs::read_to_string(out.join("host.log")).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&out);
    match (status, png) {
        (Some(st), Ok(png)) if st.success() => Ok(png),
        (None, _) => Err((503, "the Servo render took too long".into())),
        _ => {
            let tail: Vec<&str> = log.lines().rev().take(12).collect();
            Err((
                500,
                format!(
                    "the Servo render failed; host log:\n{}",
                    tail.into_iter().rev().collect::<Vec<_>>().join("\n")
                ),
            ))
        }
    }
}

/// A `changed` event per changed plugin id, or a `reload` event (data `page` or `sdk`) when the
/// overlay page or the SDK changed, until the client goes away.
fn events(mut stream: TcpStream, state: &State) -> io::Result<()> {
    let (tx, rx) = mpsc::channel();
    state
        .subscribers
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(tx);
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    stream.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\
          Connection: close\r\n\r\n: ready\r\n\r\n",
    )?;
    stream.flush()?;
    loop {
        let msg = match rx.recv_timeout(KEEPALIVE) {
            Ok(id) => match id.strip_prefix('@') {
                Some(what) => format!("event: reload\ndata: {what}\n\n"),
                None => format!("event: changed\ndata: {id}\n\n"),
            },
            Err(RecvTimeoutError::Timeout) => ": keepalive\n\n".to_owned(),
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        // A write that fails means the client left; the poller drops the sender next time.
        stream.write_all(msg.as_bytes())?;
        stream.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axidps_plugins::MANIFEST_FILE;
    use std::fs;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::time::{Duration, Instant};

    struct Fixture {
        _t: tempfile::TempDir,
        root: PathBuf,
        port: u16,
        _server: Server,
    }

    fn fixture() -> Fixture {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().to_path_buf();
        for d in ["page/fonts", "sdk", "bundled/b.one", "mine/x.y"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        fs::write(root.join("page/index.html"), "<p>page").unwrap();
        fs::write(root.join("page/fonts/f.woff2"), "font").unwrap();
        fs::write(root.join("sdk/axidps.js"), "var a;").unwrap();
        fs::write(root.join("root-secret"), "secret").unwrap();
        for (dir, id) in [("bundled/b.one", "b.one"), ("mine/x.y", "x.y")] {
            fs::write(
                root.join(dir).join(MANIFEST_FILE),
                format!(
                    r#"{{"id":"{id}","name":"n","version":"1.0.0","api":1,"windows":[{{"id":"w","title":"t","entry":"card.html"}}]}}"#
                ),
            )
            .unwrap();
            fs::write(root.join(dir).join("card.html"), "<p>card").unwrap();
        }
        let server = start(
            Config {
                page: root.join("page"),
                sdk: root.join("sdk"),
                bundled: root.join("bundled"),
                folder: Some(root.join("mine/x.y")),
                servo: None,
                mock: None,
            },
            0,
        )
        .unwrap();
        Fixture {
            port: server.port,
            _server: server,
            root,
            _t: t,
        }
    }

    /// (status, lowercased header block, body)
    fn get(port: u16, path: &str) -> (u16, String, Vec<u8>) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(
            s,
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut raw = Vec::new();
        s.read_to_end(&mut raw).unwrap();
        let at = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8(raw[..at].to_vec()).unwrap();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        (status, head.to_lowercase(), raw[at + 4..].to_vec())
    }

    #[test]
    fn preview_serves_pack_fonts() {
        let f = fixture();
        let dir = f.root.join("mine/x.y");
        fs::write(
            dir.join(MANIFEST_FILE),
            r#"{"id":"x.y","name":"n","version":"1.0.0","api":2,"windows":[],"themes":["t.json"],"fonts":["Grenze-Bold.woff2"]}"#,
        )
        .unwrap();
        fs::write(dir.join("Grenze-Bold.woff2"), b"wOF2abcd").unwrap();
        let theme = r##"{"format":1,"id":"t","label":"T","colours":{},"font":"x"}"##;
        fs::write(dir.join("t.json"), theme).unwrap();
        let (s, h, b) = get(f.port, "/_fonts.json");
        assert_eq!(s, 200);
        assert!(h.contains("application/json"), "{h}");
        let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
        let list = v.as_array().unwrap();
        assert!(list.iter().all(|e| e["plugin"] != "b.one"), "{v}");
        // The theme is invalid, so the pack doesn't load and sends no fonts.
        assert!(list.is_empty(), "{v}");
        fs::write(dir.join("t.json"), include_str!("../../../docs/plugins/theme-example/themes/ash.json")).unwrap();
        let (_, _, b) = get(f.port, "/_fonts.json");
        let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
        assert_eq!(v[0]["plugin"], "x.y", "{v}");
        assert_eq!(v[0]["family"], "axp-x.y-Grenze-Bold");
        assert!(v[0]["data"].as_str().unwrap().starts_with("data:font/woff2;base64,"));
    }

    #[test]
    fn serves_page_and_sdk() {
        let f = fixture();
        let (s, h, b) = get(f.port, "/index.html?demo");
        assert_eq!(s, 200);
        assert!(h.contains("content-type: text/html; charset=utf-8"), "{h}");
        assert_eq!(b, b"<p>page");
        assert_eq!(get(f.port, "/").0, 200);
        let (s, h, _) = get(f.port, "/_sdk/axidps.js");
        assert_eq!(s, 200);
        assert!(h.contains("content-type: text/javascript"), "{h}");
        assert_eq!(get(f.port, "/plugins/x.y/_sdk/axidps.js").0, 200);
        assert_eq!(
            get(f.port, "/sdk/axidps.js").0,
            200,
            "the demo page's ../sdk/axidps.js"
        );
        assert_eq!(get(f.port, "/_sdk/fonts/f.woff2").2, b"font");
        assert_eq!(get(f.port, "/nope.html").0, 404);
    }

    #[test]
    fn plugin_file_has_csp() {
        let f = fixture();
        let (s, h, b) = get(f.port, "/plugins/x.y/card.html");
        assert_eq!(s, 200);
        assert_eq!(b, b"<p>card");
        let m = axidps_plugins::manifest::parse(
            &fs::read(f.root.join("mine/x.y").join(MANIFEST_FILE)).unwrap(),
            &f.root.join("mine/x.y"),
        )
        .unwrap();
        let want = format!(
            "content-security-policy: {}",
            preview_csp(&m, &format!("127.0.0.1:{}", f.port)).to_lowercase()
        );
        assert!(!h.contains("axidps-plugin://"), "{h}");
        assert!(
            h.contains(&format!("http://127.0.0.1:{}/_sdk/", f.port)),
            "{h}"
        );
        assert!(h.contains(&want), "{h}");
        assert_eq!(get(f.port, "/plugins/b.one/card.html").0, 200);
        assert_eq!(get(f.port, "/plugins/unknown.id/card.html").0, 404);
    }

    #[test]
    fn blocks_escape() {
        let f = fixture();
        for p in [
            "/plugins/x.y/../../etc/passwd",
            "/plugins/x.y/..%2f..%2froot-secret",
            "/plugins/x.y/%2e%2e/%2e%2e/root-secret",
            "/_sdk/../root-secret",
            "/../root-secret",
            "/_sdk/fonts/..%2f..%2froot-secret",
        ] {
            assert_eq!(get(f.port, p).0, 404, "{p}");
        }
    }

    #[test]
    fn plugins_json_marks_preview() {
        let f = fixture();
        let (s, h, b) = get(f.port, "/plugins.json");
        assert_eq!(s, 200);
        assert!(h.contains("application/json"), "{h}");
        let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
        let by = |id: &str| {
            v.as_array()
                .unwrap()
                .iter()
                .find(|p| p["id"] == id)
                .unwrap()
        };
        assert_eq!(by("x.y")["preview"], true);
        assert!(by("b.one").get("preview").is_none());
        assert_eq!(v.as_array().unwrap().len(), 2);
    }

    #[test]
    fn rejects_other_methods() {
        let f = fixture();
        let mut s = TcpStream::connect(("127.0.0.1", f.port)).unwrap();
        write!(
            s,
            "POST /index.html HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n",
            f.port
        )
        .unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        assert!(out.starts_with("HTTP/1.1 405"), "{out}");
    }

    #[test]
    fn events_report_change() {
        let f = fixture();
        let s = TcpStream::connect(("127.0.0.1", f.port)).unwrap();
        let mut w = s.try_clone().unwrap();
        write!(
            w,
            "GET /_events HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n",
            f.port
        )
        .unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut r = BufReader::new(s);
        let mut line = String::new();
        r.read_line(&mut line).unwrap();
        assert!(line.starts_with("HTTP/1.1 200"), "{line}");
        loop {
            line.clear();
            r.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
        }
        // Registered once the head is out; the watcher baseline was taken at start.
        let t0 = Instant::now();
        fs::write(f.root.join("mine/x.y/card.html"), "<p>changed, longer").unwrap();
        let mut seen = String::new();
        while !seen.contains("data: x.y") {
            line.clear();
            r.read_line(&mut line).unwrap();
            seen.push_str(&line);
            assert!(t0.elapsed() < Duration::from_secs(1), "{seen:?}");
        }
        assert!(seen.contains("event: changed"), "{seen:?}");
    }

    /// Connects to `/_events` and reads past the response head.
    fn feed(port: u16) -> BufReader<TcpStream> {
        let s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut w = s.try_clone().unwrap();
        write!(w, "GET /_events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut r = BufReader::new(s);
        let mut line = String::new();
        loop {
            line.clear();
            r.read_line(&mut line).unwrap();
            if line == "\r\n" {
                return r;
            }
        }
    }

    /// Reads events until one has `data: <data>`; its text.
    fn until(r: &mut BufReader<TcpStream>, data: &str) -> String {
        let (t0, mut seen, mut line) = (Instant::now(), String::new(), String::new());
        while !seen.contains(&format!("data: {data}\n")) {
            line.clear();
            r.read_line(&mut line).unwrap();
            seen.push_str(&line);
            assert!(t0.elapsed() < Duration::from_secs(2), "{seen:?}");
        }
        seen
    }

    #[test]
    fn page_and_sdk_changes_reload() {
        let f = fixture();
        let mut r = feed(f.port);
        fs::write(f.root.join("page/ui.js"), "var changed;").unwrap();
        let seen = until(&mut r, "page");
        assert!(seen.contains("event: reload\ndata: page\n"), "{seen:?}");
        assert!(!seen.contains("event: changed"), "{seen:?}");
        fs::write(f.root.join("sdk/axidps.js"), "var a, b;").unwrap();
        assert!(until(&mut r, "sdk").contains("event: reload\ndata: sdk\n"));
    }

    #[test]
    fn page_reload_without_a_plugin_folder() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        for d in ["page", "sdk", "bundled"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        fs::write(root.join("page/index.html"), "<p>page").unwrap();
        let server = start(
            Config {
                page: root.join("page"),
                sdk: root.join("sdk"),
                bundled: root.join("bundled"),
                folder: None,
                servo: None,
                mock: None,
            },
            0,
        )
        .unwrap();
        let mut r = feed(server.port);
        fs::write(root.join("page/index.html"), "<p>page, changed").unwrap();
        assert!(until(&mut r, "page").contains("event: reload"));
    }

    #[test]
    fn servo_query_rules() {
        assert!(servo_query_ok(
            "demo&hub&sample&page=plugin:demo.squad-timer&screen=1920x1080&find=blur+x"
        ));
        for bad in [
            "",
            "demo;rm -rf",
            "demo&page=/etc/passwd",
            "demo&x=a b",
            "demo&x=$(id)",
            "demo&x=`id`",
            "a\\b",
        ] {
            assert!(!servo_query_ok(bad), "{bad}");
        }
        assert!(!servo_query_ok(&"a".repeat(513)));
        assert_eq!(servo_screen("demo&screen=1920x1080"), "1920x1080");
        assert_eq!(servo_screen("demo&screen=19x"), "2560x1440");
        assert_eq!(servo_screen("demo&screen=1920x10;80"), "2560x1440");
        assert_eq!(servo_screen("demo"), "2560x1440");
    }

    #[test]
    fn mock_served_when_given() {
        let f = fixture();
        let (s, _, _) = get(f.port, "/_mock.html");
        assert_eq!(s, 404);
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        for d in ["page", "sdk", "bundled"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        fs::write(root.join("mock.html"), "<p>mock").unwrap();
        let server = start(
            Config {
                page: root.join("page"),
                sdk: root.join("sdk"),
                bundled: root.join("bundled"),
                folder: None,
                servo: None,
                mock: Some(root.join("mock.html")),
            },
            0,
        )
        .unwrap();
        let (s, _, b) = get(server.port, "/_mock.html");
        assert_eq!(s, 200);
        assert_eq!(b, b"<p>mock");
    }

    #[test]
    fn servo_off_by_default() {
        let f = fixture();
        let (s, _, b) = get(f.port, "/_servo.json");
        assert_eq!(s, 200);
        assert_eq!(b, br#"{"on":false}"#);
        let (s, _, b) = get(f.port, "/_servo.png?demo&hub");
        assert_eq!(s, 404);
        assert!(String::from_utf8_lossy(&b).contains("--servo"));
    }

    #[test]
    fn preview_csp_keeps_other_directives() {
        let t = tempfile::tempdir().unwrap();
        let m = axidps_plugins::manifest::parse(
            br#"{"id":"x.y","name":"n","version":"1.0.0","api":1,"network":["api.example.com","*.cdn.example.org"],"windows":[{"id":"w","title":"t","entry":"card.html"}]}"#,
            t.path(),
        )
        .unwrap();
        let h = "127.0.0.1:8711";
        let p = preview_csp(&m, h);
        assert!(
            p.contains("script-src http://127.0.0.1:8711/plugins/x.y/ "),
            "{p}"
        );
        assert_eq!(
            p.replace(
                &format!("http://{h}/plugins/x.y/ http://{h}/_sdk/"),
                "axidps-plugin://x.y"
            ),
            csp(&m)
        );
    }

    fn get_with_host(port: u16, host: &str, path: &str) -> (u16, String) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(
            s,
            "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        let status = out.split(' ').nth(1).unwrap().parse().unwrap();
        (status, out.to_lowercase())
    }

    #[test]
    fn host_with_injection_rejected() {
        let f = fixture();
        let host = format!("127.0.0.1:{}; script-src *", f.port);
        let (s, out) = get_with_host(f.port, &host, "/plugins/x.y/card.html");
        assert_eq!(s, 400, "{out}");
        assert!(!out.contains("content-security-policy"), "{out}");
    }

    #[test]
    fn host_wrong_port_rejected() {
        let f = fixture();
        let other = if f.port == 1 { 2 } else { 1 };
        for host in [
            format!("127.0.0.1:{other}"),
            "127.0.0.1".to_owned(),
            format!("evil.example:{}", f.port),
            format!("127.0.0.1:+{}", f.port),
            format!("127.0.0.1:0{}", f.port),
        ] {
            assert_eq!(get_with_host(f.port, &host, "/index.html").0, 400, "{host}");
        }
    }

    #[test]
    fn host_ipv6_loopback_accepted() {
        let f = fixture();
        let (s, out) = get_with_host(
            f.port,
            &format!("[::1]:{}", f.port),
            "/plugins/x.y/card.html",
        );
        assert_eq!(s, 200, "{out}");
        assert!(
            out.contains(&format!("http://[::1]:{}/_sdk/", f.port)),
            "{out}"
        );
    }
}
