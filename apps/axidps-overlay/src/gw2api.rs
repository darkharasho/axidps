//! The player's GW2 API keys, and the subtokens plugins with the `gw2api` permission get instead
//! of them.
//!
//! Keys are pasted from the clipboard in the hub (the page never holds one), checked with
//! `/v2/tokeninfo` and `/v2/account` (a key needs the `account` permission) and kept, as a JSON
//! list with the player's names for them, in the private file `<config>/gw2-api-key` (an older
//! version's file holds one bare key; it becomes the list's first entry). A plugin asks for a
//! token; it gets a subtoken (`/v2/createsubtoken`) of the key for the account the player is
//! logged into (the live feed's), else of the first key, limited to the API permissions its
//! manifest lists that the key has, good for an hour, reused while it has 10 minutes left.
//! Network calls run on a worker thread; `Gw2Api::poll` hands back page calls.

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

/// The most keys the list keeps, and the longest name (in characters).
const MAX_KEYS: usize = 16;
const MAX_NAME: usize = 40;

/// What the page (or the main thread) asks.
pub enum Job {
    /// Tell the page which keys are saved (never the keys themselves).
    State,
    /// The account the player is logged into (the live feed's, `:Name.1234`), or unknown.
    Account(Option<String>),
    /// Add the key now on the clipboard (`text`, read by the main thread) after checking it, as
    /// `name` (empty: the account's name).
    Add { text: String, name: String },
    Remove(u32),
    /// A new name (empty: the account's name).
    Rename { id: u32, name: String },
    /// A subtoken for plugin `plugin`, limited to `scopes`; `n` comes back with it.
    Token { n: u64, plugin: String, scopes: Vec<String> },
}

/// A saved key: its list id, the key, the player's name for it, the account it belongs to (empty
/// when it couldn't be read) and its API permissions.
#[derive(Debug, Clone, PartialEq)]
struct Saved {
    id: u32,
    key: String,
    name: String,
    account: String,
    permissions: Vec<String>,
}

impl Saved {
    fn to_json(&self) -> Value {
        json!({"id": self.id, "key": self.key, "name": self.name, "account": self.account, "permissions": self.permissions})
    }
    fn from_json(v: &Value) -> Option<Saved> {
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_string();
        let key = s("key");
        if !looks_like_key(&key) {
            return None;
        }
        Some(Saved {
            id: v.get("id").and_then(|x| x.as_u64()).and_then(|x| u32::try_from(x).ok())?,
            key,
            name: s("name"),
            account: s("account"),
            permissions: strings(v.get("permissions")),
        })
    }
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(|p| p.as_array())
        .into_iter()
        .flatten()
        .filter_map(|p| p.as_str().map(str::to_string))
        .collect()
}

/// A key as the page sees it: the first and last four characters.
fn masked(key: &str) -> String {
    format!("{}…{}", &key[..4], &key[key.len() - 4..])
}

/// Whether two account names are the same account (the live feed's start with a colon).
fn same_account(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim_start_matches(':'), b.trim_start_matches(':'));
    !a.is_empty() && a.eq_ignore_ascii_case(b)
}

/// The account the player is logged into, from core's live feed: the `me` player's.
pub fn feed_account(feed: &Value) -> Option<String> {
    feed.get("players")?
        .as_array()?
        .iter()
        .find(|p| p.get("me").and_then(|m| m.as_bool()) == Some(true))
        .and_then(|p| p.get("account")?.as_str())
        .filter(|a| !a.trim_start_matches(':').is_empty())
        .map(str::to_string)
}

/// A name as typed: trimmed, no control characters, at most MAX_NAME characters.
fn clean_name(name: &str) -> String {
    let n: String = name.chars().filter(|c| !c.is_control()).collect();
    n.trim().chars().take(MAX_NAME).collect::<String>().trim().to_string()
}

/// A subtoken's (key, plugin, scopes asked), and the subtoken: (token, scopes it has, expires).
type TokenFor = (String, String, Vec<String>);
type Token = (String, Vec<String>, u64);

struct Worker {
    file: PathBuf,
    api: Box<dyn Api>,
    /// The saved keys, in the page's order.
    keys: Vec<Saved>,
    /// The account the player is logged into, if known.
    account: Option<String>,
    tokens: HashMap<TokenFor, Token>,
}

impl Worker {
    fn new(file: PathBuf, api: Box<dyn Api>) -> Worker {
        Worker { file, api, keys: Vec::new(), account: None, tokens: HashMap::new() }
    }

    /// The key plugins get: the one for the account being played, else the first.
    fn used(&self) -> Option<usize> {
        if self.keys.is_empty() {
            return None;
        }
        let me = self.account.as_deref().unwrap_or_default();
        Some(self.keys.iter().position(|k| same_account(&k.account, me)).unwrap_or(0))
    }

    fn state(&self, error: Option<String>, added: Option<u32>) -> String {
        let used = self.used();
        let keys: Vec<Value> = self
            .keys
            .iter()
            .enumerate()
            .map(|(i, k)| json!({"id": k.id, "name": k.name, "account": k.account, "masked": masked(&k.key),
                "permissions": k.permissions, "used": used == Some(i)}))
            .collect();
        let s = json!({"keys": keys, "account": self.account.as_deref().map(|a| a.trim_start_matches(':')),
            "error": error, "added": added});
        format!("window.axidps && window.axidps.gw2key && window.axidps.gw2key({s})")
    }

    /// The key's API permissions (`/v2/tokeninfo`); a subtoken is refused.
    fn permissions(&self, key: &str) -> Result<Vec<String>, String> {
        let info = self.api.get(&format!("{API}/v2/tokeninfo"), key)?;
        if info.get("type").and_then(|t| t.as_str()) == Some("Subtoken") {
            return Err("That's a subtoken. Paste the API key itself.".into());
        }
        Ok(strings(info.get("permissions")))
    }

    /// The name of the account the key belongs to (`/v2/account`).
    fn account_of(&self, key: &str) -> Result<String, String> {
        let a = self.api.get(&format!("{API}/v2/account"), key)?;
        a.get("name")
            .and_then(|n| n.as_str())
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .ok_or_else(|| "the GW2 API sent no account name".into())
    }

    /// The default name of a key: its account's, else "Key <its place>".
    fn default_name(&self, account: &str, place: usize) -> String {
        if account.is_empty() { format!("Key {}", place + 1) } else { account.to_string() }
    }

    fn save(&self) -> std::io::Result<()> {
        if self.keys.is_empty() {
            return match std::fs::remove_file(&self.file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        let list: Vec<Value> = self.keys.iter().map(Saved::to_json).collect();
        save_private(&self.file, &Value::Array(list).to_string())
    }

    /// Read the saved keys. An older version's file holds one bare key: it becomes the first
    /// entry, named after its account (or "Key 1"), saved in the new form at once. Saved keys'
    /// accounts and permissions are read again where the API answers; otherwise they stay as saved.
    fn load(&mut self) {
        let Ok(text) = std::fs::read_to_string(&self.file) else { return };
        let bare = text.trim();
        let legacy = looks_like_key(bare);
        self.keys = if legacy {
            let all = SCOPES.iter().map(|s| s.to_string()).collect();
            vec![Saved { id: 1, key: bare.to_string(), name: String::new(), account: String::new(), permissions: all }]
        } else {
            match serde_json::from_str::<Value>(&text) {
                Ok(Value::Array(list)) => list.iter().filter_map(Saved::from_json).take(MAX_KEYS).collect(),
                _ => return,
            }
        };
        let mut changed = legacy;
        for i in 0..self.keys.len() {
            let key = self.keys[i].key.clone();
            if let Ok(p) = self.permissions(&key) {
                changed |= self.keys[i].permissions != p;
                self.keys[i].permissions = p;
            }
            if let Ok(a) = self.account_of(&key) {
                changed |= self.keys[i].account != a;
                self.keys[i].account = a;
            }
            if self.keys[i].name.is_empty() {
                self.keys[i].name = self.default_name(&self.keys[i].account.clone(), i);
            }
        }
        if changed {
            let _ = self.save();
        }
    }

    fn add(&mut self, text: &str, name: &str) -> Result<u32, String> {
        let key = text.trim();
        if !looks_like_key(key) {
            return Err("The clipboard doesn't hold a GW2 API key. Copy the key from the ArenaNet account page first.".into());
        }
        if self.keys.iter().any(|k| k.key == key) {
            return Err("That key is already in the list.".into());
        }
        if self.keys.len() >= MAX_KEYS {
            return Err(format!("The list holds {MAX_KEYS} keys. Remove one first."));
        }
        let refused = |e: String| format!("The GW2 API refused that key: {e}");
        let permissions = self.permissions(key).map_err(refused)?;
        if !permissions.iter().any(|p| p == "account") {
            return Err("That key lacks the account permission. Make a key with account ticked.".into());
        }
        let account = self.account_of(key).map_err(refused)?;
        let name = match clean_name(name) {
            n if n.is_empty() => self.default_name(&account, self.keys.len()),
            n => n,
        };
        let id = self.keys.iter().map(|k| k.id).max().unwrap_or(0) + 1;
        self.keys.push(Saved { id, key: key.to_string(), name, account, permissions });
        if let Err(e) = self.save() {
            self.keys.pop();
            return Err(format!("Couldn't save the key: {e}"));
        }
        Ok(id)
    }

    fn run(&mut self, job: Job) -> String {
        match job {
            Job::State => self.state(None, None),
            Job::Account(a) => {
                self.account = a.filter(|a| !a.trim_start_matches(':').is_empty());
                self.state(None, None)
            }
            Job::Add { text, name } => match self.add(&text, &name) {
                Ok(id) => self.state(None, Some(id)),
                Err(e) => self.state(Some(e), None),
            },
            Job::Remove(id) => {
                let Some(i) = self.keys.iter().position(|k| k.id == id) else { return self.state(None, None) };
                let gone = self.keys.remove(i);
                self.tokens.retain(|(k, _, _), _| *k != gone.key);
                let err = self.save().err().map(|e| format!("Couldn't save the list: {e}"));
                self.state(err, None)
            }
            Job::Rename { id, name } => {
                let Some(i) = self.keys.iter().position(|k| k.id == id) else { return self.state(None, None) };
                let name = match clean_name(&name) {
                    n if n.is_empty() => self.default_name(&self.keys[i].account, i),
                    n => n,
                };
                self.keys[i].name = name;
                let err = self.save().err().map(|e| format!("Couldn't save the list: {e}"));
                self.state(err, None)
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
        let Some(Saved { key, permissions, .. }) = self.used().map(|i| &self.keys[i]) else {
            return Err("no key".into());
        };
        let key = key.clone();
        scopes.retain(|s| permissions.contains(s));
        scopes.sort();
        scopes.dedup();
        if scopes.is_empty() {
            return Err("the key has none of the permissions this plugin uses".into());
        }
        let t = now();
        let k = (key.clone(), plugin.to_string(), scopes.clone());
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
        let r = self.api.get(&url, &key)?;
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
    /// The keys live in `<config>/gw2-api-key`.
    pub fn new(config: &Path, api: Box<dyn Api>) -> Gw2Api {
        let (tx, jobs) = mpsc::channel::<Job>();
        let (replies, rx) = mpsc::channel::<String>();
        let file = config.join("gw2-api-key");
        std::thread::spawn(move || {
            let mut w = Worker::new(file, api);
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
    const KEY2: &str = "11111111-2222-3333-4444-555555555555AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE";
    /// The API refuses it.
    const BAD: &str = "00000000-0000-0000-0000-00000000000000000000-0000-0000-0000-000000000000";
    /// Has no `account` permission.
    const NOACCT: &str = "99999999-9999-9999-9999-99999999999999999999-9999-9999-9999-999999999999";

    /// The fake API: KEY is Someone.1234's, KEY2 Other.5678's. With `down`, every call fails.
    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<Vec<String>>>, Arc<Mutex<bool>>);
    impl Api for Fake {
        fn get(&self, url: &str, key: &str) -> Result<Value, String> {
            self.0.lock().unwrap().push(format!("{url} {}", &key[..8]));
            if *self.1.lock().unwrap() || key == BAD {
                return Err("the GW2 API said 401: Invalid access token".into());
            }
            let (acct, perms) = match key {
                KEY => ("Someone.1234", json!(["account", "wallet", "inventories"])),
                KEY2 => ("Other.5678", json!(["account", "wallet"])),
                NOACCT => ("", json!(["wallet"])),
                _ => panic!("unknown key"),
            };
            if url.ends_with("/v2/tokeninfo") {
                Ok(json!({"name": "my key", "type": "APIKey", "permissions": perms}))
            } else if url.ends_with("/v2/account") {
                if acct.is_empty() { Err("the GW2 API said 403: requires scope account".into()) } else { Ok(json!({"name": acct})) }
            } else if url.contains("/v2/createsubtoken?") {
                Ok(json!({"subtoken": format!("SUB-{acct}")}))
            } else {
                Err("404".into())
            }
        }
    }

    fn worker(api: Fake) -> (tempfile::TempDir, Worker) {
        let d = tempfile::tempdir().unwrap();
        let w = Worker::new(d.path().join("gw2-api-key"), Box::new(api));
        (d, w)
    }

    /// The page call's JSON argument.
    fn arg(call: &str) -> Value {
        let a = call.find("gw2key(").unwrap() + 7;
        serde_json::from_str(&call[a..call.len() - 1]).unwrap()
    }
    fn names(call: &str) -> Vec<String> {
        arg(call)["keys"].as_array().unwrap().iter().map(|k| k["name"].as_str().unwrap().to_string()).collect()
    }
    fn add(w: &mut Worker, key: &str, name: &str) -> String {
        w.run(Job::Add { text: format!(" {key}\n"), name: name.into() })
    }

    #[test]
    fn an_old_single_key_becomes_the_first_entry_named_after_its_account() {
        let (_d, mut w) = worker(Fake::default());
        std::fs::write(&w.file, format!("{KEY}\n")).unwrap();
        w.load();
        let st = w.run(Job::State);
        assert_eq!(names(&st), ["Someone.1234"]);
        assert_eq!(arg(&st)["keys"][0]["account"], "Someone.1234");
        // Saved in the new form at once, still in the same private file.
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&w.file).unwrap()).unwrap();
        assert_eq!(saved[0]["key"], KEY);
        assert_eq!(saved[0]["name"], "Someone.1234");
    }

    #[test]
    fn an_old_key_whose_account_cant_be_read_is_named_key_1() {
        let api = Fake::default();
        *api.1.lock().unwrap() = true;
        let (_d, mut w) = worker(api);
        std::fs::write(&w.file, KEY).unwrap();
        w.load();
        let st = w.run(Job::State);
        assert_eq!(names(&st), ["Key 1"]);
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&w.file).unwrap()).unwrap();
        assert_eq!(saved[0]["key"], KEY, "the key is kept");
    }

    #[test]
    fn saved_keys_load_back_with_their_names() {
        let api = Fake::default();
        let (d, mut w) = worker(api.clone());
        add(&mut w, KEY, "Main");
        add(&mut w, KEY2, "");
        let mut again = Worker::new(d.path().join("gw2-api-key"), Box::new(api));
        again.load();
        assert_eq!(names(&again.run(Job::State)), ["Main", "Other.5678"]);
    }

    #[test]
    fn adding_names_dedupes_and_never_sends_the_key_to_the_page() {
        let (_d, mut w) = worker(Fake::default());
        let named = add(&mut w, KEY, "  My main  ");
        assert!(arg(&named)["error"].is_null(), "{named}");
        assert!(!named.contains(KEY), "the page never gets the key");
        let id = arg(&named)["keys"][0]["id"].as_u64().unwrap();
        assert_eq!(arg(&named)["added"], id);
        assert_eq!(arg(&named)["keys"][0]["masked"], "ABCD…6789");
        // Unnamed: the account's name. New keys go below the ones there.
        let unnamed = add(&mut w, KEY2, "   ");
        assert_eq!(names(&unnamed), ["My main", "Other.5678"]);
        let dup = add(&mut w, KEY, "again");
        assert!(arg(&dup)["error"].as_str().unwrap().contains("already"), "{dup}");
        assert!(arg(&dup)["added"].is_null());
        assert_eq!(names(&dup).len(), 2);
    }

    #[test]
    fn keys_the_api_refuses_or_without_account_are_refused() {
        let (_d, mut w) = worker(Fake::default());
        let junk = w.run(Job::Add { text: "hello".into(), name: String::new() });
        assert!(arg(&junk)["error"].as_str().unwrap().contains("doesn't hold"), "{junk}");
        let bad = add(&mut w, BAD, "");
        assert!(arg(&bad)["error"].as_str().unwrap().contains("Invalid access token"), "{bad}");
        let noacct = add(&mut w, NOACCT, "");
        assert!(arg(&noacct)["error"].as_str().unwrap().contains("account"), "{noacct}");
        assert!(names(&noacct).is_empty());
        assert!(!w.file.exists());
    }

    #[test]
    fn keys_are_removed_and_renamed_by_id() {
        let (_d, mut w) = worker(Fake::default());
        add(&mut w, KEY, "");
        let st = add(&mut w, KEY2, "");
        let ids: Vec<u64> = arg(&st)["keys"].as_array().unwrap().iter().map(|k| k["id"].as_u64().unwrap()).collect();
        let r = w.run(Job::Rename { id: ids[1] as u32, name: " Alt ".into() });
        assert_eq!(names(&r), ["Someone.1234", "Alt"]);
        // An empty name goes back to the account's.
        let r = w.run(Job::Rename { id: ids[1] as u32, name: "".into() });
        assert_eq!(names(&r), ["Someone.1234", "Other.5678"]);
        let r = w.run(Job::Remove(ids[0] as u32));
        assert_eq!(names(&r), ["Other.5678"]);
        assert!(!std::fs::read_to_string(&w.file).unwrap().contains(KEY));
        w.run(Job::Remove(ids[1] as u32));
        assert!(!w.file.exists(), "no keys, no file");
    }

    #[test]
    fn plugins_get_the_key_of_the_account_being_played() {
        let (_d, mut w) = worker(Fake::default());
        add(&mut w, KEY, "");
        add(&mut w, KEY2, "");
        // The live feed's account names start with a colon.
        let st = w.run(Job::Account(Some(":other.5678".into())));
        let used: Vec<bool> = arg(&st)["keys"].as_array().unwrap().iter().map(|k| k["used"].as_bool().unwrap()).collect();
        assert_eq!(used, [false, true]);
        let t = w.run(Job::Token { n: 1, plugin: "a.a".into(), scopes: vec!["wallet".into()] });
        assert!(t.contains("SUB-Other.5678"), "{t}");
    }

    #[test]
    fn plugins_get_the_first_key_when_no_account_matches() {
        let (_d, mut w) = worker(Fake::default());
        add(&mut w, KEY, "");
        add(&mut w, KEY2, "");
        let t = w.run(Job::Token { n: 1, plugin: "a.a".into(), scopes: vec!["wallet".into()] });
        assert!(t.contains("SUB-Someone.1234"), "unknown account: {t}");
        w.run(Job::Account(Some(":Nobody.0001".into())));
        let t = w.run(Job::Token { n: 2, plugin: "b.b".into(), scopes: vec!["wallet".into()] });
        assert!(t.contains("SUB-Someone.1234"), "no match: {t}");
    }

    #[test]
    fn the_feed_names_the_account_being_played() {
        let v = json!({"players": [{"account": ":A.1", "me": false}, {"account": ":Me.2", "me": true}]});
        assert_eq!(feed_account(&v).as_deref(), Some(":Me.2"));
        assert_eq!(feed_account(&json!({"players": []})), None);
        assert_eq!(feed_account(&json!({"players": [{"account": "", "me": true}]})), None);
        assert_eq!(feed_account(&Value::Null), None);
    }

    #[test]
    fn tokens_are_limited_to_the_keys_permissions_and_reused() {
        let api = Fake::default();
        let (_d, mut w) = worker(api.clone());
        let none = w.run(Job::Token { n: 1, plugin: "a.a".into(), scopes: vec!["wallet".into()] });
        assert!(none.contains("gw2token(1, null, \"no key\")"), "{none}");
        add(&mut w, KEY, "");
        let t = w.run(Job::Token { n: 2, plugin: "a.a".into(), scopes: vec!["wallet".into(), "wvw".into(), "account".into()] });
        assert!(t.contains(r#""permissions":["account","wallet"]"#), "{t}");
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
