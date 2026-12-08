//! GitHub, host side: one HTTP trait (so publish steps run against an in-memory fake), the retry
//! policy, the OAuth device flow (public client id, no secret) and the player's token file
//! `<config>/github.json`, readable only by the player where the system allows. The token is
//! never logged and never sent to the page; error strings carry statuses, never bodies.
// Wired in by the publish steps; until then nothing outside the tests calls it.
#![allow(dead_code)]

use std::path::Path;
use std::time::Duration;

use axidps_plugins::logline::clean;
use serde_json::Value;

pub const CLIENT_ID: &str = "Ov23liRNa1e7p1BExUXB";
const SCOPE: &str = "public_repo";
const RESP_CAP: u64 = 8 * 1024 * 1024;
const TOKEN_FILE: &str = "github.json";

pub struct Resp {
    pub status: u16,
    pub body: Vec<u8>,
    pub retry_after: Option<u64>,
}

pub trait GitHub: Send + Sync {
    /// `url` is absolute (api.github.com, uploads.github.com or github.com/login/...).
    fn call(
        &self,
        method: &str,
        url: &str,
        token: Option<&str>,
        content_type: Option<&str>,
        body: Option<&[u8]>,
    ) -> Result<Resp, String>;
}

/// A token goes only to GitHub's API hosts, over https.
fn token_ok(url: &str, token: Option<&str>) -> Result<(), String> {
    if token.is_some()
        && !(url.starts_with("https://api.github.com/") || url.starts_with("https://uploads.github.com/"))
    {
        return Err("refusing to send the GitHub token to that address".to_string());
    }
    Ok(())
}

/// The real network: one agent, 20 s per request, user agent `axidps`.
pub struct UreqGitHub(ureq::Agent);

impl UreqGitHub {
    pub fn new() -> UreqGitHub {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .user_agent("axidps")
            .http_status_as_error(false)
            .build()
            .into();
        UreqGitHub(agent)
    }
}

impl GitHub for UreqGitHub {
    fn call(
        &self,
        method: &str,
        url: &str,
        token: Option<&str>,
        content_type: Option<&str>,
        body: Option<&[u8]>,
    ) -> Result<Resp, String> {
        token_ok(url, token)?;
        let device = url.starts_with("https://github.com/login/");
        let mut b = ureq::http::Request::builder()
            .method(method)
            .uri(url)
            .header("Accept", if device { "application/json" } else { "application/vnd.github+json" })
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(t) = token {
            b = b.header("Authorization", format!("Bearer {t}"));
        }
        if let Some(c) = content_type {
            b = b.header("Content-Type", c);
        }
        let req = b.body(body.unwrap_or(&[])).map_err(|e| clean(&e.to_string()))?;
        // ureq's error text can quote the URL but never headers or bodies.
        let mut r = self.0.run(req).map_err(|e| clean(&e.to_string()))?;
        let status = r.status().as_u16();
        let retry_after = r
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok());
        let body = r
            .body_mut()
            .with_config()
            .limit(RESP_CAP)
            .read_to_vec()
            .map_err(|e| clean(&e.to_string()))?;
        Ok(Resp { status, body, retry_after })
    }
}

/// Three tries; network errors, 5xx, 429 and a 403 with `Retry-After` (GitHub's secondary rate
/// limit) are tried again after 1 s then 3 s (`Retry-After` wins, up to 60 s). Any other status
/// is an answer for the caller.
pub fn with_retries(
    gh: &dyn GitHub,
    method: &str,
    url: &str,
    token: Option<&str>,
    content_type: Option<&str>,
    body: Option<&[u8]>,
    sleep: &dyn Fn(Duration),
) -> Result<Resp, String> {
    const BACKOFF: [u64; 2] = [1, 3];
    token_ok(url, token)?;
    let mut last = String::new();
    for attempt in 0..3 {
        let mut wait = BACKOFF.get(attempt).copied();
        match gh.call(method, url, token, content_type, body) {
            Ok(r) if r.status < 500 && r.status != 429 && !(r.status == 403 && r.retry_after.is_some()) => {
                return Ok(r);
            }
            Ok(r) => {
                last = format!("GitHub answered {}", r.status);
                if let Some(s) = r.retry_after {
                    wait = wait.map(|_| s.min(60));
                }
            }
            Err(e) => last = clean(&e),
        }
        if let Some(w) = wait {
            sleep(Duration::from_secs(w));
        }
    }
    Err(last)
}

fn send(
    gh: &dyn GitHub,
    method: &str,
    url: &str,
    token: Option<&str>,
    content_type: Option<&str>,
    body: Option<&[u8]>,
) -> Result<Resp, String> {
    with_retries(gh, method, url, token, content_type, body, &std::thread::sleep)
}

pub struct DeviceCode {
    pub user_code: String,
    pub verification_uri: String,
    pub device_code: String,
    pub interval: u64,
    pub expires_in: u64,
}

const FORM: &str = "application/x-www-form-urlencoded";

fn json(r: &Resp) -> Result<Value, String> {
    serde_json::from_slice(&r.body).map_err(|_| format!("GitHub sent an unreadable answer ({})", r.status))
}

pub fn start_device(gh: &dyn GitHub) -> Result<DeviceCode, String> {
    let form = format!("client_id={CLIENT_ID}&scope={SCOPE}");
    let r = send(gh, "POST", "https://github.com/login/device/code", None, Some(FORM), Some(form.as_bytes()))?;
    if r.status != 200 {
        return Err(format!("GitHub would not start sign-in ({})", r.status));
    }
    let v = json(&r)?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_string);
    let n = |k: &str, d: u64| v.get(k).and_then(|x| x.as_u64()).unwrap_or(d);
    Ok(DeviceCode {
        user_code: s("user_code").ok_or("GitHub sent no code")?,
        verification_uri: s("verification_uri").ok_or("GitHub sent no address")?,
        device_code: s("device_code").ok_or("GitHub sent no device code")?,
        interval: n("interval", 5),
        expires_in: n("expires_in", 900),
    })
}

#[derive(PartialEq)]
pub enum Poll {
    Pending,
    SlowDown,
    Token(String),
    Expired,
    Denied,
}

impl std::fmt::Debug for Poll {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Poll::Pending => f.write_str("Pending"),
            Poll::SlowDown => f.write_str("SlowDown"),
            Poll::Token(_) => f.write_str("Token(<redacted>)"),
            Poll::Expired => f.write_str("Expired"),
            Poll::Denied => f.write_str("Denied"),
        }
    }
}

pub fn poll_device(gh: &dyn GitHub, device_code: &str) -> Result<Poll, String> {
    let form = format!(
        "client_id={CLIENT_ID}&device_code={}&grant_type=urn:ietf:params:oauth:grant-type:device_code",
        url::form_urlencoded::byte_serialize(device_code.as_bytes()).collect::<String>()
    );
    let r = send(gh, "POST", "https://github.com/login/oauth/access_token", None, Some(FORM), Some(form.as_bytes()))?;
    if r.status != 200 {
        return Err(format!("GitHub would not answer sign-in ({})", r.status));
    }
    let v = json(&r)?;
    if let Some(t) = v.get("access_token").and_then(|x| x.as_str()) {
        return Ok(Poll::Token(t.to_string()));
    }
    match v.get("error").and_then(|x| x.as_str()) {
        Some("authorization_pending") => Ok(Poll::Pending),
        Some("slow_down") => Ok(Poll::SlowDown),
        Some("expired_token") => Ok(Poll::Expired),
        Some("access_denied") => Ok(Poll::Denied),
        Some(e) => Err(format!("GitHub sign-in failed: {}", clean(e))),
        None => Err("GitHub sign-in failed".to_string()),
    }
}

/// The login the token belongs to.
pub fn login(gh: &dyn GitHub, token: &str) -> Result<String, String> {
    let r = send(gh, "GET", "https://api.github.com/user", Some(token), None, None)?;
    if r.status != 200 {
        return Err(format!("GitHub would not say who this is ({})", r.status));
    }
    json(&r)?
        .get("login")
        .and_then(|x| x.as_str())
        .map(str::to_string)
        .ok_or_else(|| "GitHub sent no login".to_string())
}

pub struct Saved {
    pub token: String,
    pub login: String,
}

pub fn load(config: &Path) -> Option<Saved> {
    let v: Value = serde_json::from_slice(&std::fs::read(config.join(TOKEN_FILE)).ok()?).ok()?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).filter(|x| !x.is_empty()).map(str::to_string);
    Some(Saved { token: s("token")?, login: s("login")? })
}

/// Written whole to a temp file the player alone can read, then renamed into place.
pub fn store(config: &Path, s: &Saved) -> Result<(), String> {
    let text = serde_json::json!({"token": s.token, "login": s.login}).to_string();
    let es = |e: std::io::Error| clean(&format!("could not save the GitHub sign-in: {}", e.kind()));
    std::fs::create_dir_all(config).map_err(es)?;
    let file = config.join(TOKEN_FILE);
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = config.join(format!("github.json.{}.{n}.tmp", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    {
        use std::io::Write;
        let mut o = std::fs::OpenOptions::new();
        // create_new is O_EXCL: never follows a link or reuses a file with other permissions.
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        let mut f = o.open(&tmp).map_err(es)?;
        let w = f.write_all(text.as_bytes()).and_then(|_| f.sync_all());
        if let Err(e) = w {
            let _ = std::fs::remove_file(&tmp);
            return Err(es(e));
        }
    }
    std::fs::rename(&tmp, &file).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        es(e)
    })?;
    #[cfg(unix)]
    if let Ok(d) = std::fs::File::open(config) {
        let _ = d.sync_all();
    }
    Ok(())
}

pub fn forget(config: &Path) {
    let _ = std::fs::remove_file(config.join(TOKEN_FILE));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::sync::Mutex;

    struct Fake {
        script: Mutex<Vec<Result<Resp, String>>>,
        seen: Mutex<Vec<(String, String, Option<String>)>>,
        sent: Mutex<Vec<(Option<String>, String)>>,
    }
    impl Fake {
        fn new(mut v: Vec<Result<Resp, String>>) -> Fake {
            v.reverse();
            Fake { script: Mutex::new(v), seen: Mutex::new(vec![]), sent: Mutex::new(vec![]) }
        }
    }
    impl GitHub for Fake {
        fn call(&self, m: &str, u: &str, t: Option<&str>, c: Option<&str>, b: Option<&[u8]>) -> Result<Resp, String> {
            self.seen.lock().unwrap().push((m.into(), u.into(), t.map(str::to_string)));
            self.sent.lock().unwrap().push((c.map(str::to_string), String::from_utf8_lossy(b.unwrap_or(&[])).into_owned()));
            self.script.lock().unwrap().pop().expect("script ran out")
        }
    }
    fn ok(status: u16, body: &str) -> Result<Resp, String> {
        Ok(Resp { status, body: body.as_bytes().to_vec(), retry_after: None })
    }
    fn sleeps<T>(f: impl FnOnce(&dyn Fn(Duration)) -> T) -> (T, Vec<u64>) {
        let log = RefCell::new(vec![]);
        let t = f(&|d| log.borrow_mut().push(d.as_secs()));
        (t, log.into_inner())
    }

    #[test]
    fn device_flow_happy() {
        let gh = Fake::new(vec![
            ok(200, r#"{"user_code":"AB-12","verification_uri":"https://github.com/login/device","device_code":"dc","interval":5,"expires_in":900}"#),
            ok(200, r#"{"error":"authorization_pending"}"#),
            ok(200, r#"{"error":"slow_down"}"#),
            ok(200, r#"{"access_token":"gho_x"}"#),
            ok(200, r#"{"login":"darkharasho"}"#),
        ]);
        let d = start_device(&gh).unwrap();
        assert_eq!((d.user_code.as_str(), d.interval, d.expires_in), ("AB-12", 5, 900));
        assert_eq!(poll_device(&gh, &d.device_code).unwrap(), Poll::Pending);
        assert_eq!(poll_device(&gh, &d.device_code).unwrap(), Poll::SlowDown);
        let Poll::Token(t) = poll_device(&gh, &d.device_code).unwrap() else { panic!() };
        assert_eq!(login(&gh, &t).unwrap(), "darkharasho");
        assert_eq!(gh.seen.lock().unwrap().last().unwrap().2.as_deref(), Some("gho_x"));
        let sent = gh.sent.lock().unwrap();
        assert_eq!(sent[0], (Some(FORM.to_string()), "client_id=Ov23liRNa1e7p1BExUXB&scope=public_repo".to_string()));
        assert_eq!(
            sent[1].1,
            "client_id=Ov23liRNa1e7p1BExUXB&device_code=dc&grant_type=urn:ietf:params:oauth:grant-type:device_code"
        );
    }

    #[test]
    fn poll_maps_errors() {
        let gh = Fake::new(vec![ok(200, r#"{"error":"expired_token"}"#), ok(200, r#"{"error":"access_denied"}"#)]);
        assert_eq!(poll_device(&gh, "d").unwrap(), Poll::Expired);
        assert_eq!(poll_device(&gh, "d").unwrap(), Poll::Denied);
    }

    #[test]
    fn retries_then_gives_up() {
        let gh = Fake::new(vec![ok(502, ""), ok(502, ""), ok(502, "")]);
        let (r, s) = sleeps(|sl| with_retries(&gh, "GET", "u", None, None, None, sl));
        assert!(r.is_err());
        assert_eq!(s, vec![1, 3]);
        assert_eq!(gh.seen.lock().unwrap().len(), 3);
    }

    #[test]
    fn network_error_then_success() {
        let gh = Fake::new(vec![Err("boom".into()), ok(200, "{}")]);
        let (r, s) = sleeps(|sl| with_retries(&gh, "GET", "u", None, None, None, sl));
        assert_eq!(r.unwrap().status, 200);
        assert_eq!(s, vec![1]);
    }

    #[test]
    fn retry_after_honoured() {
        let gh = Fake::new(vec![
            Ok(Resp { status: 429, body: vec![], retry_after: Some(7) }),
            ok(200, "{}"),
        ]);
        let (r, s) = sleeps(|sl| with_retries(&gh, "GET", "u", None, None, None, sl));
        assert!(r.is_ok());
        assert_eq!(s, vec![7]);
    }

    #[test]
    fn secondary_rate_limit_waits() {
        let gh = Fake::new(vec![
            Ok(Resp { status: 403, body: vec![], retry_after: Some(30) }),
            ok(200, "{}"),
        ]);
        let (r, s) = sleeps(|sl| with_retries(&gh, "POST", "u", None, None, None, sl));
        assert_eq!(r.unwrap().status, 200);
        assert_eq!(s, vec![30]);
        // A plain 403 is an answer.
        let gh = Fake::new(vec![ok(403, "{}")]);
        let (r, s) = sleeps(|sl| with_retries(&gh, "GET", "u", None, None, None, sl));
        assert_eq!(r.unwrap().status, 403);
        assert!(s.is_empty());
    }

    #[test]
    fn four_oh_one_is_an_answer() {
        let gh = Fake::new(vec![ok(401, "{}")]);
        let (r, s) = sleeps(|sl| with_retries(&gh, "GET", "u", None, None, None, sl));
        assert_eq!(r.unwrap().status, 401);
        assert!(s.is_empty());
    }

    #[test]
    fn token_only_to_github_api() {
        let gh = Fake::new(vec![]);
        for u in ["http://api.github.com/user", "https://example.com/user", "https://github.com/login/x"] {
            assert!(with_retries(&gh, "GET", u, Some("t"), None, None, &|_| {}).is_err());
            assert!(token_ok(u, Some("t")).is_err());
        }
        assert!(token_ok("https://uploads.github.com/x", Some("t")).is_ok());
        assert!(gh.seen.lock().unwrap().is_empty());
    }

    #[test]
    fn poll_debug_redacts() {
        assert_eq!(format!("{:?}", Poll::Token("secret".into())), "Token(<redacted>)");
    }

    #[test]
    fn token_file_private() {
        let dir = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let old = dir.path().join("github.json.tmp");
            std::fs::write(&old, "x").unwrap();
            std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        assert!(load(dir.path()).is_none());
        store(dir.path(), &Saved { token: "t".into(), login: "l".into() }).unwrap();
        let s = load(dir.path()).unwrap();
        assert_eq!((s.token.as_str(), s.login.as_str()), ("t", "l"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(dir.path().join("github.json")).unwrap().permissions().mode();
            assert_eq!(m & 0o777, 0o600);
        }
        let tmps = std::fs::read_dir(dir.path()).unwrap().filter(|e| {
            let n = e.as_ref().unwrap().file_name().to_string_lossy().into_owned();
            n.ends_with(".tmp") && n != "github.json.tmp"
        });
        assert_eq!(tmps.count(), 0);
        forget(dir.path());
        assert!(load(dir.path()).is_none());
    }
}
