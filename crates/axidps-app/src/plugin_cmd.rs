//! `axidps plugin check` and `axidps plugin preview`: tools for plugin authors that run and
//! exit without touching the launcher's supervisor, tray or single-instance lock.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use axidps_plugins::MANIFEST_FILE;
use axidps_plugins::manifest::problems;
use axidps_plugins::scan::read_manifest;
use axidps_plugins::serve;

#[derive(clap::Subcommand)]
pub enum Action {
    /// Check a plugin folder's manifest and list every problem.
    Check { folder: PathBuf },
    /// Serve the overlay page and a plugin in a normal browser, reloading on save (the plugin's
    /// windows when it changes; the whole page when the page or SDK folder changes).
    Preview {
        /// The plugin folder to preview.
        folder: Option<PathBuf>,
        #[arg(long, default_value_t = 8711)]
        port: u16,
        /// Do not open the browser.
        #[arg(long)]
        no_open: bool,
        /// The overlay page folder (default: the installed one). Point it at a checkout's
        /// `apps/axidps-overlay/page` to work on the overlay itself.
        #[arg(long)]
        page: Option<PathBuf>,
        /// The plugin SDK folder (default: the installed one).
        #[arg(long)]
        sdk: Option<PathBuf>,
        /// The bundled plugins folder (default: the installed one).
        #[arg(long)]
        plugins: Option<PathBuf>,
        /// Also render demo states through the real overlay host (Servo) at /_servo.png, for the
        /// workbench (/workbench.html). Needs a checkout: --page must be its
        /// apps/axidps-overlay/page, beside tools/overlay-fake-dll.py, and cage installed.
        #[arg(long)]
        servo: bool,
        /// The overlay host the Servo lane runs (default: the checkout's release build).
        #[arg(long, requires = "servo")]
        servo_host: Option<PathBuf>,
    },
    /// Show your developer key's public half (made on first run), to request a developer pass.
    DevKey {
        /// Replace the key with a new one. This cancels any developer pass you already have.
        #[arg(long)]
        new: bool,
    },
}

pub fn run(action: Action) -> ExitCode {
    match action {
        Action::Check { folder } => {
            let code = check(&folder, &mut std::io::stdout());
            ExitCode::from(code)
        }
        Action::Preview {
            folder,
            port,
            no_open,
            page,
            sdk,
            plugins,
            servo,
            servo_host,
        } => preview(
            folder,
            port,
            no_open,
            page,
            sdk,
            plugins,
            servo.then_some(servo_host),
        ),
        Action::DevKey { new } => {
            let Some(config) = axidps_protocol::paths::config_dir() else {
                eprintln!("axidps: cannot find the config folder");
                return ExitCode::FAILURE;
            };
            ExitCode::from(dev_key(&config, new, &mut std::io::stdout()))
        }
    }
}

/// Prints `ok: <id> <version>` (returning 0) or one `problem: <line>` per problem (returning 1):
/// the manifest's, each window entry that isn't a file in the folder, each listed cursor file
/// that is missing or doesn't decode, and each theme or font that fails. `warning: <line>`s come
/// first and don't change the result.
pub fn check(folder: &Path, out: &mut impl Write) -> u8 {
    let mut warnings = Vec::new();
    let result = match read_manifest(&folder.join(MANIFEST_FILE)) {
        Ok(bytes) => {
            let mut missing = missing_entries(&bytes, folder);
            missing.extend(bad_cursors(&bytes, folder));
            match problems(&bytes, folder) {
                Ok(m) => {
                    let (bad, warn) = bad_content(&m, folder);
                    missing.extend(bad);
                    warnings = warn;
                    if missing.is_empty() {
                        Ok(m)
                    } else {
                        Err(missing)
                    }
                }
                Err(mut list) => {
                    // Entries the manifest check already called invalid aren't looked up.
                    let extra: Vec<String> = missing
                        .into_iter()
                        .filter(|l| {
                            let field = l.split(':').next().unwrap_or("");
                            !list.iter().any(|p| p.starts_with(&format!("{field}:")))
                        })
                        .collect();
                    list.extend(extra);
                    Err(list)
                }
            }
        }
        Err(e) => Err(vec![format!(
            "cannot read {MANIFEST_FILE} in {}: {e}",
            folder.display()
        )]),
    };
    for w in warnings {
        let _ = writeln!(out, "warning: {w}");
    }
    match result {
        Ok(m) => {
            let _ = writeln!(out, "ok: {} {}", m.id, m.version);
            0
        }
        Err(list) => {
            for p in list {
                let _ = writeln!(out, "problem: {p}");
            }
            1
        }
    }
}

/// `themes: "<path>": <problem>` and `fonts: "<path>": <problem>` lines for a theme pack's
/// files, and the warnings (unknown keys, clamped numbers). The scan's own checks, so the
/// game refuses exactly what this reports.
fn bad_content(m: &axidps_plugins::manifest::Manifest, folder: &Path) -> (Vec<String>, Vec<String>) {
    axidps_plugins::scan::check_content(folder, m)
}

/// `windows[i].entry: "x.html" not found` for each window entry (a string) that doesn't resolve
/// to a file inside `folder`, as the host would serve it.
fn missing_entries(bytes: &[u8], folder: &Path) -> Vec<String> {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return Vec::new();
    };
    let Some(windows) = v.get("windows").and_then(|w| w.as_array()) else {
        return Vec::new();
    };
    windows
        .iter()
        .enumerate()
        .filter_map(|(i, w)| {
            let entry = w.get("entry")?.as_str()?;
            serve::resolve(folder, entry)
                .is_none()
                .then(|| format!("windows[{i}].entry: {} not found", serde_json::json!(entry)))
        })
        .collect()
}

/// `cursors: "x.cur" not found` for each listed cursor file that isn't a file inside `folder`,
/// and a line for each one that doesn't decode as the Cursors page would read it.
fn bad_cursors(bytes: &[u8], folder: &Path) -> Vec<String> {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return Vec::new();
    };
    let Some(list) = v.get("cursors").and_then(|c| c.as_array()) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|c| {
            let rel = c.as_str()?;
            let ext = axidps_cursors::cursor_ext(rel)?;
            let name = serde_json::json!(rel);
            let Some(path) = serve::resolve(folder, rel) else {
                return Some(format!("cursors: {name} not found"));
            };
            let read = std::fs::read(&path).map_err(|e| e.to_string());
            match read.and_then(|b| axidps_cursors::image::decode(&b, ext)) {
                Ok(imgs) if !imgs.is_empty() => None,
                Ok(_) => Some(format!("cursors: {name} isn't a cursor the Cursors page can show: no images")),
                Err(e) => Some(format!("cursors: {name} isn't a cursor the Cursors page can show: {e}")),
            }
        })
        .collect()
}

/// Prints `public key: <base64>` and how to ask for a pass, making the key if there is none.
/// With `new`, removes the old key first (after saying it cancels any pass). Returns the exit code.
pub fn dev_key(config: &Path, new: bool, out: &mut impl Write) -> u8 {
    use axidps_plugins::trust::{DEV_KEY_FILE, load_dev_key, make_dev_key};
    use base64::Engine;
    let path = config.join(DEV_KEY_FILE);
    if new && path.exists() {
        let _ = writeln!(out, "a new key cancels any developer pass you already have");
        if let Err(e) = std::fs::remove_file(&path) {
            eprintln!("axidps: cannot remove {}: {e}", path.display());
            return 1;
        }
    }
    let key = match load_dev_key(config) {
        Some(k) => k,
        None => {
            // A file that is there but unreadable as a key is replaced only with --new.
            if path.exists() {
                eprintln!(
                    "axidps: {} is not a valid key (use --new to replace it)",
                    path.display()
                );
                return 1;
            }
            match make_dev_key(config) {
                Ok(k) => k,
                Err(e) => {
                    eprintln!("axidps: {e}");
                    return 1;
                }
            }
        }
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(key);
    let _ = writeln!(out, "public key: {b64}");
    let _ = writeln!(
        out,
        "send this and your GitHub login to the axidps owner to request a developer pass"
    );
    if let Some(line) = tester_line(config, key, &axidps_plugins::keys::Keys::release()) {
        let _ = writeln!(out, "{line}");
    }
    0
}

/// Whether `key` is on the store's tester list, from the cached index (`<config>/store`). None
/// when there is no cached index that verifies.
fn tester_line(config: &Path, key: [u8; 32], keys: &axidps_plugins::keys::Keys) -> Option<String> {
    let dir = config.join("store");
    let bytes = std::fs::read(dir.join("index.json")).ok()?;
    let sig = std::fs::read_to_string(dir.join("index.json.sig")).ok()?;
    let idx = axidps_plugins::index::parse(&bytes, &sig, keys).ok()?;
    Some(match idx.testers.iter().find(|(_, k)| *k == key) {
        Some((login, _)) => format!("store tester: yes, as {login} (you see hidden plugins and previews)"),
        None => "store tester: no (send the same key to be added)".to_owned(),
    })
}

fn preview(
    folder: Option<PathBuf>,
    port: u16,
    no_open: bool,
    page: Option<PathBuf>,
    sdk: Option<PathBuf>,
    plugins: Option<PathBuf>,
    servo: Option<Option<PathBuf>>,
) -> ExitCode {
    let installed = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.join("overlay")))
        .unwrap_or_default();
    let page = page.unwrap_or_else(|| installed.join("page"));
    // A checkout's root: three folders up from apps/axidps-overlay/page.
    let checkout = page
        .canonicalize()
        .ok()
        .and_then(|p| p.ancestors().nth(3).map(Path::to_path_buf));
    let mock = checkout
        .as_ref()
        .map(|r| r.join("docs/design/hub-mock.html"))
        .filter(|m| m.is_file());
    // The checkout's tools/overlay-fake-dll.py, three folders up from apps/axidps-overlay/page.
    let servo = match servo {
        None => None,
        Some(host) => {
            let script = checkout
                .as_ref()
                .map(|r| r.join("tools/overlay-fake-dll.py"))
                .filter(|s| s.is_file());
            let Some(script) = script else {
                eprintln!(
                    "axidps: --servo needs --page <checkout>/apps/axidps-overlay/page (beside tools/overlay-fake-dll.py)"
                );
                return ExitCode::FAILURE;
            };
            Some(crate::preview::Servo { script, host })
        }
    };
    let servo_on = servo.is_some();
    let mock_on = mock.is_some();
    let config = crate::preview::Config {
        page,
        sdk: sdk.unwrap_or_else(|| installed.join("sdk")),
        bundled: plugins.unwrap_or_else(|| installed.join("plugins")),
        folder,
        servo,
        mock,
    };
    for (what, dir) in [("page", &config.page), ("sdk", &config.sdk)] {
        if !dir.is_dir() {
            eprintln!(
                "axidps: the {what} folder {} does not exist (pass --{what} <dir>)",
                dir.display()
            );
            return ExitCode::FAILURE;
        }
    }
    let server = match crate::preview::start(config, port) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("axidps: cannot serve on 127.0.0.1:{port}: {e}");
            return ExitCode::FAILURE;
        }
    };
    for line in &server.log {
        eprintln!("axidps: {line}");
    }
    let url = format!("http://127.0.0.1:{}/index.html?demo", server.port);
    println!("Previewing at {url}");
    println!("Saving a file in the page or SDK folder reloads the page.");
    println!("Workbench: http://127.0.0.1:{}/workbench.html", server.port);
    if mock_on {
        println!("Mock lane on: the workbench can show the hub's design mockup beside it.");
    }
    if servo_on {
        println!(
            "Servo lane on: the workbench can render each state through the real overlay host."
        );
    }
    println!("Press Ctrl-C to stop.");
    if !no_open && !open_browser(&url) {
        println!("Could not open a browser; open the address above yourself.");
    }
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    if ctrlc::set_handler(move || {
        let _ = tx.send(());
    })
    .is_err()
    {
        eprintln!("axidps: cannot watch for Ctrl-C; close this window to stop");
    }
    let _ = rx.recv();
    ExitCode::SUCCESS
}

/// Opens `url` in the default browser; false when that failed.
fn open_browser(url: &str) -> bool {
    use std::process::{Command, Stdio};
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/c", "start", ""]).arg(url);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_check(dir: &Path) -> (u8, String) {
        let mut out = Vec::new();
        let code = check(dir, &mut out);
        (code, String::from_utf8(out).unwrap())
    }

    fn theme_pack(theme: &str) -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(
            t.path().join(MANIFEST_FILE),
            r#"{"id":"t.pack","name":"n","version":"1.0.0","api":2,"windows":[],"themes":["t.json"]}"#,
        )
        .unwrap();
        std::fs::write(t.path().join("t.json"), theme).unwrap();
        t
    }

    /// The sample pack's theme, edited by `f`.
    fn sample_theme(f: impl FnOnce(&mut serde_json::Value)) -> String {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/plugins/theme-example");
        let mut v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("themes/ash.json")).unwrap()).unwrap();
        f(&mut v);
        v.to_string()
    }

    #[test]
    fn check_sample_theme_pack_passes() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/plugins/theme-example");
        assert_eq!(run_check(&dir), (0, "ok: example.ash-themes 1.0.0\n".to_owned()));
    }

    #[test]
    fn check_reports_bad_theme_line() {
        let t = theme_pack(&sample_theme(|v| {
            v["colours"].as_object_mut().unwrap().remove("tip");
        }));
        let (code, out) = run_check(t.path());
        assert_eq!(code, 1, "{out}");
        assert!(
            out.lines().any(|l| l.starts_with("problem: themes: \"t.json\": ")
                && l.contains("missing \"tip\"")),
            "{out}"
        );
        assert!(!out.contains("ok:"), "{out}");
    }

    #[test]
    fn check_warns_unknown_key_exit_0() {
        let t = theme_pack(&sample_theme(|v| v["sparkle"] = true.into()));
        let (code, out) = run_check(t.path());
        assert_eq!(code, 0, "{out}");
        assert!(
            out.contains("warning: themes: \"t.json\": sparkle: not a theme key"),
            "{out}"
        );
        assert!(out.contains("ok: t.pack 1.0.0"), "{out}");
    }

    #[test]
    fn check_reports_bad_font_line() {
        let t = theme_pack(&sample_theme(|_| {}));
        std::fs::write(
            t.path().join(MANIFEST_FILE),
            r#"{"id":"t.pack","name":"n","version":"1.0.0","api":2,"windows":[],"themes":["t.json"],"fonts":["f.ttf"]}"#,
        )
        .unwrap();
        std::fs::write(t.path().join("f.ttf"), "not a font").unwrap();
        let (code, out) = run_check(t.path());
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("problem: fonts: \"f.ttf\""), "{out}");
    }

    #[test]
    fn dev_key_is_made_once_and_stable() {
        let t = tempfile::tempdir().unwrap();
        let run = |new| {
            let mut out = Vec::new();
            assert_eq!(dev_key(t.path(), new, &mut out), 0);
            String::from_utf8(out).unwrap()
        };
        let first = run(false);
        assert!(first.starts_with("public key: "));
        assert!(first.contains("GitHub login"));
        assert_eq!(run(false), first);
        let hex = std::fs::read_to_string(t.path().join("dev-key")).unwrap();
        assert_eq!(hex.len(), 64);
        assert!(hex.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(!first.contains("store tester"), "no cached index, no tester line");
        let renewed = run(true);
        assert!(renewed.contains("cancels any developer pass"));
        assert_ne!(renewed.lines().nth(1), first.lines().next());
    }

    #[test]
    fn check_reports_all_problems() {
        let t = tempfile::tempdir().unwrap();
        let wins: Vec<String> = (1..=5)
            .map(|i| format!(r#"{{"id":"w{i}","title":"t","entry":"a.html"}}"#))
            .collect();
        std::fs::write(
            t.path().join(MANIFEST_FILE),
            format!(
                r#"{{"id":"BAD ID","name":"n","version":"1.0.0","api":1,"windows":[{}]}}"#,
                wins.join(",")
            ),
        )
        .unwrap();
        std::fs::write(t.path().join("a.html"), "x").unwrap();
        let (code, out) = run_check(t.path());
        assert_eq!(code, 1, "{out}");
        assert_eq!(out.lines().count(), 2, "{out}");
        assert!(out.lines().all(|l| l.starts_with("problem: ")), "{out}");
    }

    #[test]
    fn check_ok_and_missing() {
        let t = tempfile::tempdir().unwrap();
        let (code, out) = run_check(t.path());
        assert_eq!(code, 1);
        assert!(out.starts_with("problem: "), "{out}");
        std::fs::write(
            t.path().join(MANIFEST_FILE),
            r#"{"id":"ok.one","name":"n","version":"1.2.3","api":1,"windows":[{"id":"w","title":"t","entry":"a.html"}]}"#,
        )
        .unwrap();
        std::fs::write(t.path().join("a.html"), "x").unwrap();
        assert_eq!(run_check(t.path()), (0, "ok: ok.one 1.2.3\n".to_owned()));
    }

    #[test]
    fn check_reports_cursor_files_missing_or_unreadable() {
        use base64::Engine;
        // A 1x1 PNG.
        let png = base64::engine::general_purpose::STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==")
            .unwrap();
        let t = tempfile::tempdir().unwrap();
        std::fs::write(
            t.path().join(MANIFEST_FILE),
            r#"{"id":"ok.pack","name":"n","version":"1.0.0","api":1,"windows":[],
                "cursors":["c/ok.png","c/gone.cur","c/bad.cur"]}"#,
        )
        .unwrap();
        std::fs::create_dir(t.path().join("c")).unwrap();
        std::fs::write(t.path().join("c/ok.png"), &png).unwrap();
        std::fs::write(t.path().join("c/bad.cur"), b"garbage").unwrap();
        let (code, out) = run_check(t.path());
        assert_eq!(code, 1, "{out}");
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2, "{out}");
        assert_eq!(lines[0], "problem: cursors: \"c/gone.cur\" not found");
        assert!(lines[1].starts_with("problem: cursors: \"c/bad.cur\" isn't a cursor the Cursors page can show"), "{out}");
        std::fs::write(t.path().join("c/gone.cur"), &png).unwrap();
        std::fs::write(t.path().join("c/bad.cur"), &png).unwrap();
        let (code, out) = run_check(t.path());
        assert_eq!(code, 1, "a PNG named .cur is still not a .cur: {out}");
        std::fs::remove_file(t.path().join("c/bad.cur")).unwrap();
        std::fs::write(
            t.path().join(MANIFEST_FILE),
            r#"{"id":"ok.pack","name":"n","version":"1.0.0","api":1,"windows":[],"cursors":["c/ok.png"]}"#,
        )
        .unwrap();
        assert_eq!(run_check(t.path()), (0, "ok: ok.pack 1.0.0\n".to_owned()));
    }

    #[test]
    fn check_reports_missing_entries() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(
            t.path().join(MANIFEST_FILE),
            r#"{"id":"ok.one","name":"n","version":"1.2.3","api":1,"windows":[
                {"id":"a","title":"t","entry":"a.html"},
                {"id":"b","title":"t","entry":"sub/b.html"},
                {"id":"c","title":"t","entry":"c.html"}]}"#,
        )
        .unwrap();
        std::fs::write(t.path().join("a.html"), "x").unwrap();
        std::fs::create_dir(t.path().join("c.html")).unwrap();
        let (code, out) = run_check(t.path());
        assert_eq!(code, 1, "{out}");
        assert_eq!(
            out,
            "problem: windows[1].entry: \"sub/b.html\" not found\n\
             problem: windows[2].entry: \"c.html\" not found\n",
            "a folder is not a file"
        );
    }

    #[test]
    fn check_reports_missing_entries_beside_other_problems_once() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(
            t.path().join(MANIFEST_FILE),
            r#"{"id":"BAD ID","name":"n","version":"1.2.3","api":1,"windows":[
                {"id":"a","title":"t","entry":"gone.html"},
                {"id":"b","title":"t","entry":"../x.html"}]}"#,
        )
        .unwrap();
        let (code, out) = run_check(t.path());
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("problem: id: "), "{out}");
        assert!(
            out.contains("problem: windows[0].entry: \"gone.html\" not found"),
            "{out}"
        );
        assert_eq!(out.matches("windows[1].entry").count(), 1, "{out}");
    }

    #[test]
    fn check_reads_a_capped_manifest() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join(MANIFEST_FILE), vec![b' '; 200 * 1024]).unwrap();
        let (code, out) = run_check(t.path());
        assert_eq!(code, 1);
        assert!(out.contains("at most"), "{out}");
    }
}
