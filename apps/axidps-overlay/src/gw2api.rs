//! The player's GW2 API key, and the subtokens plugins with the `gw2api` permission get instead
//! of it.
//!
//! The key is pasted from the clipboard in the hub (the page never holds it), checked with
//! `/v2/tokeninfo` and kept in `<config>/gw2-api-key`. A plugin asks for a token; it gets a
//! subtoken (`/v2/createsubtoken`) limited to the API permissions its manifest lists that the
//! key has, good for an hour, reused while it has 10 minutes left. Network calls run on a worker
//! thread; `Gw2Api::poll` hands back page calls.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

/// The GW2 API's permissions (`/v2/tokeninfo`), the ones a manifest may list.
pub const SCOPES: [&str; 11] = [
    "account", "builds", "characters", "guilds", "inventories", "progression", "pvp",
    "tradingpost", "unlocks", "wallet", "wvw",
];
const API: &str = "https://api.guildwars2.com";
const TOKEN_LIFE: u64 = 60 * 60;
const TOKEN_REUSE: u64 = 10 * 60;

/// A GET to the GW2 API with the key as bearer token: the JSON answer or why not.
pub trait Api: Send {
    fn get(&self, url: &str, key: &str) -> Result<Value, String>;
}

pub struct UreqApi(ureq::Agent);

impl UreqApi {
    pub fn new() -> UreqApi {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .user_agent("axidps")
            .http_status_as_error(false)
            .build()
            .into();
        UreqApi(agent)
    }
}

impl Api for UreqApi {
    fn get(&self, url: &str, key: &str) -> Result<Value, String> {
        let mut r = self
            .0
            .get(url)
            .header("Authorization", &format!("Bearer {key}"))
            .call()
            .map_err(|e| e.to_string())?;
        let status = r.status().as_u16();
        let bytes = r
            .body_mut()
            .with_config()
            .limit(64 * 1024)
            .read_to_vec()
            .map_err(|e| e.to_string())?;
        let body: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if status != 200 {
            let text = body.get("text").and_then(|t| t.as_str()).unwrap_or("no reason given");
            return Err(format!("the GW2 API said {status}: {text}"));
        }
        Ok(body)
    }
}

/// Whether `s` looks like a GW2 API key (two GUIDs run together, 72 characters).
pub fn looks_like_key(s: &str) -> bool {
    s.len() == 72
        && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
        && s.bytes().filter(|&b| b == b'-').count() == 8
}

/// `secs` since 1970 as the API's ISO 8601 UTC time (`2026-11-30T05:00:00Z`).
pub fn iso_utc(secs: u64) -> String {
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    // Civil from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem / 60 % 60, rem % 60)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What the page asks.
pub enum Job {
    /// Tell the page whether a key is saved (and whose).
    State,
    /// Save the key now on the clipboard (`text`, read by the main thread), after checking it.
    SetKey(String),
    ClearKey,
    /// A subtoken for plugin `plugin`, limited to `scopes`; `n` comes back with it.
    Token { n: u64, plugin: String, scopes: Vec<String> },
}

struct Worker {
    file: PathBuf,
    api: Box<dyn Api>,
    /// The checked key: (key, account name, its permissions).
    key: Option<(String, String, Vec<String>)>,
    /// Subtokens by (plugin, scopes): (token, scopes it has, expires).
    tokens: HashMap<(String, Vec<String>), (String, Vec<String>, u64)>,
}

impl Worker {
    fn state(&self, error: Option<String>) -> String {
        let s = match &self.key {
            Some((_, name, perms)) => json!({"set": true, "name": name, "permissions": perms, "error": error}),
            None => json!({"set": false, "name": null, "permissions": [], "error": error}),
        };
        format!("window.axidps && window.axidps.gw2key && window.axidps.gw2key({s})")
    }

    /// The account name and permissions of `key`, from `/v2/tokeninfo` and `/v2/account`.
    fn check(&self, key: &str) -> Result<(String, Vec<String>), String> {
        let info = self.api.get(&format!("{API}/v2/tokeninfo"), key)?;
        if info.get("type").and_then(|t| t.as_str()) == Some("Subtoken") {
            return Err("That's a subtoken. Paste the API key itself.".into());
        }
        let perms: Vec<String> = info
            .get("permissions")
            .and_then(|p| p.as_array())
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_str().map(str::to_string))
            .collect();
        let name = self
            .api
            .get(&format!("{API}/v2/account"), key)
            .ok()
            .and_then(|a| a.get("name").and_then(|n| n.as_str()).map(str::to_string))
            .or_else(|| info.get("name").and_then(|n| n.as_str()).map(str::to_string))
            .unwrap_or_default();
        Ok((name, perms))
    }

    fn load(&mut self) {
        let Ok(text) = std::fs::read_to_string(&self.file) else { return };
        let key = text.trim().to_string();
        if !looks_like_key(&key) {
            return;
        }
        // Not checked again at start: the API may be down; a bad key fails at the first token.
        self.key = Some((key, String::new(), SCOPES.iter().map(|s| s.to_string()).collect()));
        if let Ok((name, perms)) = self.check(&self.key.as_ref().unwrap().0) {
            let k = self.key.take().unwrap().0;
            self.key = Some((k, name, perms));
        }
    }

    fn run(&mut self, job: Job) -> String {
        match job {
            Job::State => self.state(None),
            Job::ClearKey => {
                self.key = None;
                self.tokens.clear();
                let _ = std::fs::remove_file(&self.file);
                self.state(None)
            }
            Job::SetKey(text) => {
                let key = text.trim();
                if !looks_like_key(key) {
                    return self.state(Some("The clipboard doesn't hold a GW2 API key. Copy the key from the ArenaNet account page first.".into()));
                }
                match self.check(key) {
                    Ok((name, perms)) => {
                        if let Err(e) = save_private(&self.file, key) {
                            return self.state(Some(format!("Couldn't save the key: {e}")));
                        }
                        self.key = Some((key.to_string(), name, perms));
                        self.tokens.clear();
                        self.state(None)
                    }
                    Err(e) => self.state(Some(format!("The key didn't check out: {e}"))),
                }
            }
            Job::Token { n, plugin, scopes } => {
                let (token, error) = match self.token(&plugin, scopes) {
                    Ok(t) => (t, Value::Null),
                    Err(e) => (Value::Null, Value::String(e)),
                };
                format!("window.axidps && window.axidps.gw2token && window.axidps.gw2token({n}, {token}, {error})")
            }
        }
    }

    fn token(&mut self, plugin: &str, mut scopes: Vec<String>) -> Result<Value, String> {
        let Some((key, _, perms)) = &self.key else {
            return Err("no key".into());
        };
        scopes.retain(|s| perms.contains(s));
        scopes.sort();
        scopes.dedup();
        if scopes.is_empty() {
            return Err("the key has none of the permissions this plugin uses".into());
        }
        let t = now();
        let k = (plugin.to_string(), scopes.clone());
        if let Some((tok, have, exp)) = self.tokens.get(&k)
            && *exp > t + TOKEN_REUSE
        {
            return Ok(json!({"token": tok, "permissions": have, "expires": iso_utc(*exp)}));
        }
        let exp = t + TOKEN_LIFE;
        let url = format!(
            "{API}/v2/createsubtoken?permissions={}&expire={}",
            scopes.join(","),
            iso_utc(exp)
        );
        let r = self.api.get(&url, key)?;
        let tok = r
            .get("subtoken")
            .and_then(|s| s.as_str())
            .ok_or("the GW2 API sent no subtoken")?
            .to_string();
        self.tokens.insert(k, (tok.clone(), scopes.clone(), exp));
        Ok(json!({"token": tok, "permissions": scopes, "expires": iso_utc(exp)}))
    }
}

/// Write `text` to `file`, readable only by the player where the system allows.
fn save_private(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(d) = file.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = file.with_extension("tmp");
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(text.as_bytes())?;
    }
    #[cfg(not(unix))]
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, file)
}

/// The main thread's side.
pub struct Gw2Api {
    tx: mpsc::Sender<Job>,
    rx: mpsc::Receiver<String>,
}

impl Gw2Api {
    /// The key lives in `<config>/gw2-api-key`.
    pub fn new(config: &Path, api: Box<dyn Api>) -> Gw2Api {
        let (tx, jobs) = mpsc::channel::<Job>();
        let (replies, rx) = mpsc::channel::<String>();
        let file = config.join("gw2-api-key");
        std::thread::spawn(move || {
            let mut w = Worker { file, api, key: None, tokens: HashMap::new() };
            w.load();
            for job in jobs {
                if replies.send(w.run(job)).is_err() {
                    break;
                }
            }
        });
        Gw2Api { tx, rx }
    }
    pub fn ask(&self, job: Job) {
        let _ = self.tx.send(job);
    }
    /// The page calls answered since the last poll.
    pub fn poll(&self) -> Vec<String> {
        self.rx.try_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    const KEY: &str = "ABCDEF01-2345-6789-ABCD-EF0123456789ABCDEF01-2345-6789-ABCD-EF0123456789";

    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<Vec<String>>>);
    impl Api for Fake {
        fn get(&self, url: &str, key: &str) -> Result<Value, String> {
            self.0.lock().unwrap().push(url.to_string());
            assert_eq!(key, KEY);
            if url.ends_with("/v2/tokeninfo") {
                Ok(json!({"name": "my key", "type": "APIKey", "permissions": ["account", "wallet", "inventories"]}))
            } else if url.ends_with("/v2/account") {
                Ok(json!({"name": "Someone.1234"}))
            } else if url.contains("/v2/createsubtoken?") {
                Ok(json!({"subtoken": "SUB"}))
            } else {
                Err("404".into())
            }
        }
    }

    fn worker(api: Fake) -> (tempfile::TempDir, Worker) {
        let d = tempfile::tempdir().unwrap();
        let w = Worker { file: d.path().join("gw2-api-key"), api: Box::new(api), key: None, tokens: HashMap::new() };
        (d, w)
    }

    #[test]
    fn keys_are_checked_saved_and_never_sent_to_the_page() {
        assert!(looks_like_key(KEY));
        assert!(!looks_like_key("nope"));
        let (_d, mut w) = worker(Fake::default());
        let bad = w.run(Job::SetKey("hello".into()));
        assert!(bad.contains(r#""set":false"#) && bad.contains("doesn't hold"), "{bad}");
        let ok = w.run(Job::SetKey(format!("  {KEY}\n")));
        assert!(ok.contains(r#""set":true"#) && ok.contains("Someone.1234"), "{ok}");
        assert!(!ok.contains(KEY), "the page never gets the key");
        assert_eq!(std::fs::read_to_string(&w.file).unwrap(), KEY);
        w.run(Job::ClearKey);
        assert!(!w.file.exists());
    }

    #[test]
    fn tokens_are_limited_to_the_keys_permissions_and_reused() {
        let api = Fake::default();
        let (_d, mut w) = worker(api.clone());
        let none = w.run(Job::Token { n: 1, plugin: "a.a".into(), scopes: vec!["wallet".into()] });
        assert!(none.contains("gw2token(1, null, \"no key\")"), "{none}");
        w.run(Job::SetKey(KEY.into()));
        let t = w.run(Job::Token { n: 2, plugin: "a.a".into(), scopes: vec!["wallet".into(), "wvw".into(), "account".into()] });
        assert!(t.contains(r#""token":"SUB""#) && t.contains(r#""permissions":["account","wallet"]"#), "{t}");
        let calls = api.0.lock().unwrap().clone();
        let create = calls.iter().find(|u| u.contains("createsubtoken")).unwrap();
        assert!(create.contains("permissions=account,wallet&expire="), "{create}");
        w.run(Job::Token { n: 3, plugin: "a.a".into(), scopes: vec!["account".into(), "wallet".into()] });
        assert_eq!(api.0.lock().unwrap().iter().filter(|u| u.contains("createsubtoken")).count(), 1, "reused");
        let missing = w.run(Job::Token { n: 4, plugin: "b.b".into(), scopes: vec!["wvw".into()] });
        assert!(missing.contains("none of the permissions"), "{missing}");
    }

    #[test]
    fn iso_times() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(iso_utc(1_795_930_000), "2026-11-29T05:26:40Z");
    }
}
