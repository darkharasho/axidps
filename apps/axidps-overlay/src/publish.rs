//! Publishing a My themes theme: the resumable steps that sign the player in to GitHub, make the
//! theme's repo `<login>/axidps-<theme-id>-theme` with its three files, and release the pack zip,
//! all on the player's own account with their own token. Every step looks at what already
//! exists before it acts, so closing AxiDPS mid-way and pressing Publish again carries on.
// Wired in by the host's worker (Task 5); until then only the tests call it.
#![allow(dead_code)]

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axidps_plugins::pack::theme_pack;
use base64::Engine;
use sha2::{Digest, Sha256};
use serde_json::{json, Value};

use crate::github::{self, with_retries, GitHub, Poll, Resp, Saved};

#[cfg(test)]
mod fake;

pub struct Job {
    pub theme: Value,
    pub version: String,
    pub first: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    SignIn,
    Repo,
    Upload,
    Marketplace,
    Waiting,
    Live,
}

/// One page update: which step is current, each step's state, and what to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    pub step: Step,
    pub done: Vec<Step>,
    /// The sign-in code and the address to type it at.
    pub code: Option<(String, String)>,
    pub error: Option<String>,
    pub pr: Option<u64>,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Listed { plugin_id: String, version: String },
    Waiting { plugin_id: String, version: String, pr: Option<u64> },
}

/// What `run` returns when it was cancelled.
pub const CANCELLED: &str = "Publishing stopped.";
pub const SIGN_IN_AGAIN: &str = "Sign in to GitHub again.";

const API: &str = "https://api.github.com";
const UPLOADS: &str = "https://uploads.github.com";
const MANIFEST: &str = "axidps-plugin.json";

/// Why a run stopped early.
enum Stop {
    Cancelled,
    /// GitHub answered 401: the token was revoked or is gone.
    SignIn,
    Fail(String),
}

impl From<String> for Stop {
    fn from(e: String) -> Stop {
        Stop::Fail(e)
    }
}

/// The player's GitHub session for one run: every request checks for cancel first, goes
/// through the retry policy and turns a 401 into "sign in again".
struct Api<'a> {
    gh: &'a dyn GitHub,
    token: String,
    cancel: &'a AtomicBool,
    sleep: &'a dyn Fn(Duration),
}

impl Api<'_> {
    fn send(&self, method: &str, url: &str, content_type: Option<&str>, body: Option<&[u8]>) -> Result<Resp, Stop> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(Stop::Cancelled);
        }
        let r = with_retries(self.gh, method, url, Some(&self.token), content_type, body, self.sleep)
            .map_err(|e| Stop::Fail(format!("Couldn't reach GitHub ({e}). Check you're online and try again.")))?;
        if r.status == 401 {
            return Err(Stop::SignIn);
        }
        Ok(r)
    }

    /// A JSON request to `https://api.github.com<path>`.
    fn api(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Resp, Stop> {
        let b = body.map(|v| v.to_string().into_bytes());
        let ct = b.as_ref().map(|_| "application/json");
        self.send(method, &format!("{API}{path}"), ct, b.as_deref())
    }
}

fn parse(r: &Resp) -> Result<Value, Stop> {
    serde_json::from_slice(&r.body).map_err(|_| Stop::Fail(format!("GitHub sent an answer AxiDPS can't read ({}).", r.status)))
}

fn refused(what: &str, r: &Resp) -> Stop {
    Stop::Fail(format!("GitHub wouldn't {what} ({}). Try again in a moment.", r.status))
}

/// `<login lowercased>.<theme-id>-theme`, cut to 48 characters; must pass the registry's id rule.
pub fn plugin_id(login: &str, theme_id: &str) -> Result<String, String> {
    let mut id = format!("{}.{theme_id}-theme", login.to_lowercase());
    id.truncate(48);
    let id = id.trim_end_matches(['-', '.']).to_string();
    if !axidps_plugins::manifest::valid_channel(&id) || id.starts_with("axidps.") {
        return Err(format!("This GitHub account's name can't be used for a theme in the Marketplace ({id})."));
    }
    Ok(id)
}

/// Runs the publish steps, reporting each one to the page. Err holds the plain-words reason
/// (also reported as the current step's error), or `CANCELLED` (reported nowhere).
pub fn run(
    gh: &dyn GitHub,
    config: &Path,
    job: &Job,
    report: &mut dyn FnMut(&Progress),
    cancel: &AtomicBool,
    sleep: &dyn Fn(Duration),
) -> Result<Outcome, String> {
    let mut p = Progress { step: Step::SignIn, done: vec![], code: None, error: None, pr: None };
    match steps(gh, config, job, report, cancel, sleep, &mut p) {
        Ok(o) => Ok(o),
        Err(Stop::Cancelled) => Err(CANCELLED.to_string()),
        Err(Stop::SignIn) => {
            // Everything made so far stays; signing in again carries on from it.
            github::forget(config);
            p.step = Step::SignIn;
            p.done.retain(|s| *s != Step::SignIn);
            p.code = None;
            p.error = Some(SIGN_IN_AGAIN.to_string());
            report(&p);
            Err(SIGN_IN_AGAIN.to_string())
        }
        Err(Stop::Fail(e)) => {
            p.code = None;
            p.error = Some(e.clone());
            report(&p);
            Err(e)
        }
    }
}

fn steps(
    gh: &dyn GitHub,
    config: &Path,
    job: &Job,
    report: &mut dyn FnMut(&Progress),
    cancel: &AtomicBool,
    sleep: &dyn Fn(Duration),
    p: &mut Progress,
) -> Result<Outcome, Stop> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Stop::Cancelled);
    }
    let saved = match github::load(config) {
        Some(s) => s,
        None => sign_in(gh, config, report, cancel, sleep, p)?,
    };
    p.done.push(Step::SignIn);
    p.code = None;

    let theme_id = job.theme.get("id").and_then(Value::as_str).unwrap_or("");
    let label = job.theme.get("label").and_then(Value::as_str).unwrap_or(theme_id);
    if theme_id.is_empty() || !theme_id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
        return Err(Stop::Fail(
            "This theme can't be published yet: its id must be lowercase letters, digits and dashes.".into(),
        ));
    }
    let plugin = plugin_id(&saved.login, theme_id)?;
    let pack = theme_pack(&job.theme, &plugin, &job.version, &saved.login).map_err(|e| {
        let first = e.first().map(String::as_str).unwrap_or("it didn't pass the check");
        Stop::Fail(format!("This theme can't be published yet: {first}"))
    })?;
    let api = Api { gh, token: saved.token, cancel, sleep };
    let repo = format!("axidps-{theme_id}-theme");
    let base = format!("/repos/{}/{repo}", saved.login);

    p.step = Step::Repo;
    report(p);
    let (branch, mut manifest) = make_repo(&api, &base, &repo, label, &plugin)?;
    let files = [(MANIFEST.to_string(), &pack.manifest), (format!("themes/{theme_id}.json"), &pack.theme), ("README.md".to_string(), &pack.readme)];
    for (path, bytes) in files {
        // The manifest was looked at already, to check the repo is this theme's.
        let now = match manifest.take() {
            Some(m) if path == MANIFEST => m,
            _ => get_file(&api, &base, &path)?,
        };
        put_file(&api, &base, &path, bytes, now, &job.version)?;
    }
    p.done.push(Step::Repo);

    p.step = Step::Upload;
    report(p);
    upload(&api, &saved.login, &repo, &job.version, &branch, &format!("{theme_id}-theme.zip"), &pack.zip)?;
    p.done.push(Step::Upload);

    let mut pr = None;
    if job.first {
        p.step = Step::Marketplace;
        report(p);
        pr = marketplace(&api, &saved.login, &plugin, &repo, &job.version)?;
        p.done.push(Step::Marketplace);
    }

    p.step = Step::Waiting;
    p.pr = pr;
    report(p);
    Ok(Outcome::Waiting { plugin_id: plugin, version: job.version.clone(), pr })
}

/// The device flow: shows the code, waits for the player to enter it on GitHub, keeps the token.
fn sign_in(
    gh: &dyn GitHub,
    config: &Path,
    report: &mut dyn FnMut(&Progress),
    cancel: &AtomicBool,
    sleep: &dyn Fn(Duration),
    p: &mut Progress,
) -> Result<Saved, Stop> {
    let d = github::start_device(gh)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(Stop::Cancelled);
    }
    p.step = Step::SignIn;
    p.code = Some((d.user_code.clone(), d.verification_uri.clone()));
    report(p);
    let mut interval = d.interval.max(1);
    let mut waited = 0;
    loop {
        sleep(Duration::from_secs(interval));
        waited += interval;
        if cancel.load(Ordering::Relaxed) {
            return Err(Stop::Cancelled);
        }
        let expired = || Stop::Fail("The sign-in code ran out. Try again to get a new one.".to_string());
        if waited > d.expires_in {
            return Err(expired());
        }
        match github::poll_device(gh, &d.device_code)? {
            Poll::Pending => {}
            Poll::SlowDown => interval += 5,
            Poll::Expired => return Err(expired()),
            Poll::Denied => return Err(Stop::Fail("Sign-in was turned down on GitHub.".to_string())),
            Poll::Token(token) => {
                let login = github::login(gh, &token)?;
                let s = Saved { token, login };
                github::store(config, &s)?;
                return Ok(s);
            }
        }
    }
}

type File = Option<(Vec<u8>, String)>;

/// Makes the repo if it's missing, or checks an existing one is this theme's. Returns its
/// default branch and its manifest as it is now.
fn make_repo(api: &Api, base: &str, repo: &str, label: &str, plugin: &str) -> Result<(String, Option<File>), Stop> {
    let mut r = api.api("GET", base, None)?;
    if r.status == 404 {
        let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
        let body = json!({"name": repo, "description": format!("{label}, a theme for AxiDPS"),
            "has_issues": false, "has_wiki": false, "auto_init": false});
        r = api.api("POST", "/user/repos", Some(&body))?;
        if r.status == 422 {
            // Made already by an earlier try whose answer was lost.
            r = api.api("GET", base, None)?;
        }
    }
    if r.status != 200 && r.status != 201 {
        return Err(refused("make the theme's page", &r));
    }
    let branch = parse(&r)?.get("default_branch").and_then(Value::as_str).unwrap_or("main").to_string();

    // Never touch a repo that isn't this theme: its manifest must name this plugin, or the
    // repo must be empty (made by an earlier run that stopped before the first file).
    let foreign = || {
        Stop::Fail(format!(
            "You already have a repository called {repo} on GitHub that isn't this theme. Rename or delete it on GitHub, then publish again."
        ))
    };
    let manifest = get_file(api, base, MANIFEST)?;
    match &manifest {
        Some((bytes, _)) => {
            let m: Value = serde_json::from_slice(bytes).unwrap_or(Value::Null);
            if m.get("id").and_then(Value::as_str) != Some(plugin) {
                return Err(foreign());
            }
        }
        None => {
            let r = api.api("GET", &format!("{base}/contents/"), None)?;
            let empty = r.status == 404 || (r.status == 200 && parse(&r)?.as_array().is_some_and(|a| a.is_empty()));
            if !empty {
                return Err(foreign());
            }
        }
    }
    Ok((branch, Some(manifest)))
}

/// A file's bytes and blob sha, None when it isn't there.
fn get_file(api: &Api, base: &str, path: &str) -> Result<File, Stop> {
    let r = api.api("GET", &format!("{base}/contents/{path}"), None)?;
    match r.status {
        404 => Ok(None),
        200 => {
            let v = parse(&r)?;
            let sha = v.get("sha").and_then(Value::as_str).unwrap_or("").to_string();
            // GitHub wraps the base64 in lines.
            let b64: String = v.get("content").and_then(Value::as_str).unwrap_or("").split_whitespace().collect();
            let bytes = base64::engine::general_purpose::STANDARD.decode(b64).unwrap_or_default();
            Ok(Some((bytes, sha)))
        }
        _ => Err(refused("show the theme's files", &r)),
    }
}

/// Commits `bytes` at `path` unless they're there already (`now`: what's there).
fn put_file(api: &Api, base: &str, path: &str, bytes: &[u8], now: File, version: &str) -> Result<(), Stop> {
    if now.as_ref().is_some_and(|(b, _)| b == bytes) {
        return Ok(());
    }
    let mut now = now;
    for attempt in 0..2 {
        let mut body = json!({"message": format!("Version {version}"),
            "content": base64::engine::general_purpose::STANDARD.encode(bytes)});
        if let Some((_, sha)) = &now {
            body["sha"] = json!(sha);
        }
        let r = api.api("PUT", &format!("{base}/contents/{path}"), Some(&body))?;
        match r.status {
            200 | 201 => return Ok(()),
            // The file changed under us (or a retried PUT went through already): look again,
            // and if it still isn't right, try once more with its current sha.
            409 | 422 if attempt == 0 => {
                now = get_file(api, base, path)?;
                if now.as_ref().is_some_and(|(b, _)| b == bytes) {
                    return Ok(());
                }
            }
            _ => return Err(refused(&format!("save {path}"), &r)),
        }
    }
    unreachable!("the second try returns")
}

/// Makes release `v<version>` if it's missing and makes sure it carries the zip.
fn upload(api: &Api, login: &str, repo: &str, version: &str, branch: &str, asset: &str, zip: &[u8]) -> Result<(), Stop> {
    let base = format!("/repos/{login}/{repo}");
    let tag = format!("v{version}");
    let by_tag = format!("{base}/releases/tags/{tag}");
    let mut r = api.api("GET", &by_tag, None)?;
    if r.status == 404 {
        let body = json!({"tag_name": tag, "name": tag, "target_commitish": branch, "draft": false,
            "prerelease": false, "body": "Made with the AxiDPS theme editor."});
        r = api.api("POST", &format!("{base}/releases"), Some(&body))?;
        if r.status == 422 {
            r = api.api("GET", &by_tag, None)?;
        }
    }
    if r.status != 200 && r.status != 201 {
        return Err(refused(&format!("make version {version}"), &r));
    }
    let made_now = r.status == 201;
    let rel = parse(&r)?;
    let id = rel.get("id").and_then(Value::as_u64).ok_or_else(|| Stop::Fail("GitHub sent a version without an id.".into()))?;
    // An asset is this zip only when GitHub's digest says so; no digest counts as different.
    let want = format!("sha256:{:x}", Sha256::digest(zip));
    let find = |assets: &Value| {
        assets.as_array().into_iter().flatten().find(|a| a.get("name").and_then(Value::as_str) == Some(asset)).map(|a| {
            (a.get("id").and_then(Value::as_u64).unwrap_or(0), a.get("digest").and_then(Value::as_str) == Some(&want))
        })
    };
    match find(&rel["assets"]) {
        Some((_, true)) => return Ok(()),
        Some((aid, false)) => {
            let r = api.api("DELETE", &format!("{base}/releases/assets/{aid}"), None)?;
            if r.status != 204 && r.status != 404 {
                return Err(refused("replace the old zip", &r));
            }
        }
        None => {}
    }
    // A release made by an earlier run may tag older files (the theme was edited since). Move
    // the tag before uploading: once the new zip is up, a later run would skip this step.
    if !made_now {
        tag_at_head(api, &base, &tag, branch)?;
    }
    let url = format!("{UPLOADS}{base}/releases/{id}/assets?name={asset}");
    let r = api.send("POST", &url, Some("application/zip"), Some(zip))?;
    if r.status == 201 {
        return Ok(());
    }
    if r.status == 422 {
        // Uploaded already by a try whose answer was lost.
        let l = api.api("GET", &format!("{base}/releases/{id}/assets"), None)?;
        if l.status == 200 && find(&parse(&l)?).is_some_and(|(_, same)| same) {
            return Ok(());
        }
    }
    Err(refused("take the theme's zip", &r))
}

/// Points tag `tag` at the branch's newest commit, if it isn't there already.
fn tag_at_head(api: &Api, base: &str, tag: &str, branch: &str) -> Result<(), Stop> {
    let sha = |r: &Resp| -> Result<String, Stop> {
        Ok(parse(r)?.pointer("/object/sha").and_then(Value::as_str).unwrap_or("").to_string())
    };
    let h = api.api("GET", &format!("{base}/git/ref/heads/{branch}"), None)?;
    if h.status != 200 {
        return Err(refused("show the theme's newest files", &h));
    }
    let head = sha(&h)?;
    let t = api.api("GET", &format!("{base}/git/ref/tags/{tag}"), None)?;
    if t.status == 200 && sha(&t)? == head {
        return Ok(());
    }
    let r = api.api("PATCH", &format!("{base}/git/refs/tags/{tag}"), Some(&json!({"sha": head, "force": true})))?;
    if r.status != 200 {
        return Err(refused(&format!("move {tag} to the new files"), &r));
    }
    Ok(())
}

/// The registry pull request for a first version: Task 4 fills this in (fork, branch, entry,
/// pull request) and returns the pull request's number.
fn marketplace(_api: &Api, _login: &str, _plugin: &str, _repo: &str, _version: &str) -> Result<Option<u64>, Stop> {
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::fake::{blob_sha, FakeGitHub, Fault};
    use super::*;
    use crate::github::{load, store, Saved};
    use serde_json::json;
    use std::cell::RefCell;
    use std::sync::atomic::Ordering;

    const LOGIN: &str = "Larvy42";
    const TOKEN: &str = "gho_player";
    const REPO: &str = "axidps-night-theme";
    const PLUGIN: &str = "larvy42.night-theme";

    fn night() -> Value {
        let mut v: Value =
            serde_json::from_str(include_str!("../../../crates/axidps-plugins/src/pack_fixture.json")).unwrap();
        v["id"] = json!("night");
        v["label"] = json!("Midnight");
        v
    }

    struct World {
        gh: FakeGitHub,
        dir: tempfile::TempDir,
    }

    fn world() -> World {
        let gh = FakeGitHub::new();
        gh.user(LOGIN, TOKEN);
        let dir = tempfile::tempdir().unwrap();
        store(dir.path(), &Saved { token: TOKEN.into(), login: LOGIN.into() }).unwrap();
        World { gh, dir }
    }

    fn job(theme: Value, version: &str, first: bool) -> Job {
        Job { theme, version: version.into(), first }
    }

    /// Runs a job; returns the result and every progress report. Never sleeps.
    fn go(w: &World, j: &Job) -> (Result<Outcome, String>, Vec<Progress>) {
        go_with(w, j, &AtomicBool::new(false), &mut |_| {})
    }

    fn go_with(
        w: &World,
        j: &Job,
        cancel: &AtomicBool,
        hook: &mut dyn FnMut(&Progress),
    ) -> (Result<Outcome, String>, Vec<Progress>) {
        let seen = RefCell::new(vec![]);
        let r = run(&w.gh, w.dir.path(), j, &mut |p| {
            seen.borrow_mut().push(p.clone());
            hook(p)
        }, cancel, &|_| {});
        (r, seen.into_inner())
    }

    fn pack(theme: &Value, v: &str) -> axidps_plugins::pack::Pack {
        axidps_plugins::pack::theme_pack(theme, PLUGIN, v, LOGIN).unwrap()
    }

    fn waiting(v: &str) -> Outcome {
        Outcome::Waiting { plugin_id: PLUGIN.into(), version: v.into(), pr: None }
    }

    #[test]
    fn first_publish_makes_repo_files_release() {
        let w = world();
        let (r, seen) = go(&w, &job(night(), "1.0.0", true));
        assert_eq!(r.unwrap(), waiting("1.0.0"));
        let base = format!("/repos/{LOGIN}/{REPO}");
        assert_eq!(
            w.gh.lines(),
            vec![
                format!("GET {base}"),
                "POST /user/repos".to_string(),
                format!("GET {base}/contents/axidps-plugin.json"),
                format!("GET {base}/contents/"),
                format!("PUT {base}/contents/axidps-plugin.json"),
                format!("GET {base}/contents/themes/night.json"),
                format!("PUT {base}/contents/themes/night.json"),
                format!("GET {base}/contents/README.md"),
                format!("PUT {base}/contents/README.md"),
                format!("GET {base}/releases/tags/v1.0.0"),
                format!("POST {base}/releases"),
                format!("POST {base}/releases/1/assets?name=night-theme.zip"),
            ]
            .into_iter()
            .map(|l| l.replace("/releases/1/", &format!("/releases/{}/", w.gh.s.lock().unwrap().releases[0].id)))
            .collect::<Vec<_>>()
        );
        let calls = w.gh.calls();
        assert!(calls.iter().all(|c| c.token.as_deref() == Some(TOKEN)));
        let up = calls.last().unwrap();
        assert_eq!((up.host.as_str(), up.content_type.as_deref()), ("uploads.github.com", Some("application/zip")));
        let made: Value = serde_json::from_slice(&calls[1].body).unwrap();
        assert_eq!(
            made,
            json!({"name": REPO, "description": "Midnight, a theme for AxiDPS", "has_issues": false, "has_wiki": false, "auto_init": false})
        );
        let put: Value = serde_json::from_slice(&calls[4].body).unwrap();
        assert_eq!(put["message"], "Version 1.0.0");
        assert!(put.get("sha").is_none());

        let p = pack(&night(), "1.0.0");
        let files = w.gh.files(LOGIN, REPO, None);
        assert_eq!(files["axidps-plugin.json"], p.manifest);
        assert_eq!(files["themes/night.json"], p.theme);
        assert_eq!(files["README.md"], p.readme);

        let s = w.gh.s.lock().unwrap();
        assert_eq!(s.releases.len(), 1);
        let rel = &s.releases[0];
        assert_eq!((rel.tag.as_str(), rel.name.as_str(), rel.author.as_str()), ("v1.0.0", "v1.0.0", LOGIN));
        assert!(!rel.draft && !rel.prerelease);
        assert_eq!((rel.target.as_str(), rel.body.as_str()), ("main", "Made with the AxiDPS theme editor."));
        assert_eq!(rel.assets.len(), 1);
        assert_eq!(rel.assets[0].name, "night-theme.zip");
        assert_eq!(rel.assets[0].bytes, p.zip);
        assert_eq!(rel.assets[0].content_type, "application/zip");
        drop(s);

        let steps: Vec<Step> = seen.iter().map(|p| p.step).collect();
        assert_eq!(steps, vec![Step::Repo, Step::Upload, Step::Marketplace, Step::Waiting]);
        let last = seen.last().unwrap();
        assert_eq!(last.done, vec![Step::SignIn, Step::Repo, Step::Upload, Step::Marketplace]);
        assert!(seen.iter().all(|p| p.error.is_none() && p.code.is_none()));
    }

    #[test]
    fn second_run_is_a_no_op_for_done_steps() {
        let w = world();
        let j = job(night(), "1.0.0", true);
        go(&w, &j).0.unwrap();
        w.gh.clear_calls();
        assert_eq!(go(&w, &j).0.unwrap(), waiting("1.0.0"));
        assert_eq!(w.gh.writes(), Vec::<String>::new());
        assert_eq!(w.gh.s.lock().unwrap().releases.len(), 1);
    }

    #[test]
    fn resume_after_release_without_asset() {
        let w = world();
        let j = job(night(), "1.0.0", true);
        // AxiDPS closed after the release was made, before the asset went up.
        w.gh.fault(Fault { method: "POST", path: "/assets", status: None, apply: false, times: 3 });
        assert!(go(&w, &j).0.is_err());
        assert!(w.gh.s.lock().unwrap().releases[0].assets.is_empty());
        w.gh.clear_calls();
        assert_eq!(go(&w, &j).0.unwrap(), waiting("1.0.0"));
        let writes = w.gh.writes();
        assert_eq!(writes.len(), 1, "{writes:?}");
        assert!(writes[0].starts_with("POST ") && writes[0].ends_with("/assets?name=night-theme.zip"));
        let s = w.gh.s.lock().unwrap();
        assert_eq!(s.releases.len(), 1);
        assert_eq!(s.releases[0].tag, "v1.0.0");
        assert_eq!(s.releases[0].assets[0].bytes, pack(&night(), "1.0.0").zip);
    }

    fn tag(w: &World, t: &str) -> String {
        w.gh.s.lock().unwrap().repos[&super::fake::key(LOGIN, REPO)].tags[t].clone()
    }

    fn head(w: &World) -> String {
        w.gh.s.lock().unwrap().repos[&super::fake::key(LOGIN, REPO)].refs["main"].clone()
    }

    #[test]
    fn same_size_other_bytes_is_replaced() {
        let w = world();
        let j = job(night(), "1.0.0", true);
        go(&w, &j).0.unwrap();
        {
            let mut s = w.gh.s.lock().unwrap();
            let b = &mut s.releases[0].assets[0].bytes;
            b.reverse();
        }
        w.gh.clear_calls();
        go(&w, &j).0.unwrap();
        let writes = w.gh.writes();
        assert_eq!(writes.len(), 2, "{writes:?}");
        assert!(writes[0].starts_with("DELETE ") && writes[1].contains("/assets?name="));
        assert_eq!(w.gh.s.lock().unwrap().releases[0].assets[0].bytes, pack(&night(), "1.0.0").zip);
        assert_eq!(tag(&w, "v1.0.0"), head(&w));
    }

    #[test]
    fn edited_after_release_moves_tag_and_replaces_zip() {
        // Stopped after the release, the theme edited, Publish pressed again at the same version.
        let w = world();
        w.gh.fault(Fault { method: "POST", path: "/assets", status: None, apply: false, times: 3 });
        assert!(go(&w, &job(night(), "1.0.0", true)).0.is_err());
        let old_tag = tag(&w, "v1.0.0");
        let mut t = night();
        t["colours"]["accent"] = json!("#7aa2f8");
        w.gh.clear_calls();
        go(&w, &job(t.clone(), "1.0.0", true)).0.unwrap();
        let base = format!("/repos/{LOGIN}/{REPO}");
        assert!(w.gh.writes().contains(&format!("PATCH {base}/git/refs/tags/v1.0.0")), "{:?}", w.gh.writes());
        assert_ne!(tag(&w, "v1.0.0"), old_tag);
        assert_eq!(tag(&w, "v1.0.0"), head(&w));
        let s = w.gh.s.lock().unwrap();
        assert_eq!(s.releases.len(), 1);
        assert_eq!(s.releases[0].assets[0].bytes, pack(&t, "1.0.0").zip);
        drop(s);

        // With the asset there but stale, the same happens.
        let w = world();
        go(&w, &job(night(), "1.0.0", true)).0.unwrap();
        w.gh.clear_calls();
        go(&w, &job(t.clone(), "1.0.0", true)).0.unwrap();
        let writes = w.gh.writes();
        let at = |p: &str| writes.iter().position(|l| l.starts_with(p)).unwrap();
        assert!(at("DELETE ") < at("PATCH ") && at("PATCH ") < at("POST "), "{writes:?}");
        assert_eq!(tag(&w, "v1.0.0"), head(&w));
        assert_eq!(w.gh.s.lock().unwrap().releases[0].assets[0].bytes, pack(&t, "1.0.0").zip);
    }

    #[test]
    fn no_digest_counts_as_different() {
        let w = world();
        let j = job(night(), "1.0.0", true);
        go(&w, &j).0.unwrap();
        w.gh.s.lock().unwrap().no_digest = true;
        w.gh.clear_calls();
        go(&w, &j).0.unwrap();
        let writes = w.gh.writes();
        assert_eq!(writes.len(), 2, "{writes:?}");
        assert!(writes[0].starts_with("DELETE ") && writes[1].contains("/assets?name="));
    }

    #[test]
    fn file_changed_under_us_is_retried_once() {
        let w = world();
        w.gh.fault(Fault { method: "PUT", path: "/themes/night.json", status: Some(409), apply: false, times: 1 });
        go(&w, &job(night(), "1.0.0", true)).0.unwrap();
        let puts = w.gh.writes().iter().filter(|l| l.ends_with("/themes/night.json")).count();
        assert_eq!(puts, 2);
        assert_eq!(w.gh.files(LOGIN, REPO, None)["themes/night.json"], pack(&night(), "1.0.0").theme);

        let w = world();
        w.gh.fault(Fault { method: "PUT", path: "/themes/night.json", status: Some(409), apply: false, times: 2 });
        let e = go(&w, &job(night(), "1.0.0", true)).0.unwrap_err();
        assert!(e.contains("save themes/night.json"), "{e}");
    }

    #[test]
    fn bad_theme_id_named_as_the_theme() {
        let w = world();
        let mut t = night();
        t["id"] = json!("Night");
        let e = go(&w, &job(t, "1.0.0", true)).0.unwrap_err();
        assert!(e.starts_with("This theme can't be published yet: its id"), "{e}");
    }

    #[test]
    fn creates_that_already_happened_are_looked_up() {
        // The answer to each create is lost, so the retry finds it already made (422).
        let w = world();
        w.gh.fault(Fault { method: "POST", path: "/user/repos", status: None, apply: true, times: 1 });
        w.gh.fault(Fault { method: "POST", path: "/releases", status: Some(502), apply: true, times: 1 });
        w.gh.fault(Fault { method: "POST", path: "/assets", status: None, apply: true, times: 1 });
        assert_eq!(go(&w, &job(night(), "1.0.0", true)).0.unwrap(), waiting("1.0.0"));
        let s = w.gh.s.lock().unwrap();
        assert_eq!((s.repos.len(), s.releases.len(), s.releases[0].assets.len()), (1, 1, 1));
    }

    #[test]
    fn foreign_repo_stops() {
        let msg = format!(
            "You already have a repository called {REPO} on GitHub that isn't this theme. Rename or delete it on GitHub, then publish again."
        );
        let other = br#"{"id": "someone.else", "version": "1.0.0"}"#;
        for files in [vec![("axidps-plugin.json", &other[..])], vec![("README.md", &b"# mine\n"[..])]] {
            let w = world();
            w.gh.add_repo(LOGIN, REPO, &files);
            let before = w.gh.files(LOGIN, REPO, None);
            let (r, seen) = go(&w, &job(night(), "1.0.0", true));
            assert_eq!(r.unwrap_err(), msg);
            assert_eq!(w.gh.writes(), Vec::<String>::new());
            assert_eq!(w.gh.files(LOGIN, REPO, None), before);
            let last = seen.last().unwrap();
            assert_eq!((last.step, last.error.as_deref()), (Step::Repo, Some(msg.as_str())));
        }
    }

    #[test]
    fn empty_repo_of_the_same_name_is_filled() {
        // Made by an earlier run that stopped before the first file went up.
        let w = world();
        w.gh.add_repo(LOGIN, REPO, &[]);
        assert_eq!(go(&w, &job(night(), "1.0.0", true)).0.unwrap(), waiting("1.0.0"));
        assert!(!w.gh.writes().iter().any(|l| l.contains("/user/repos")));
        assert_eq!(w.gh.files(LOGIN, REPO, None).len(), 3);
    }

    #[test]
    fn update_commits_theme_and_releases() {
        let w = world();
        go(&w, &job(night(), "1.0.0", true)).0.unwrap();
        let old = w.gh.files(LOGIN, REPO, None);
        let mut t = night();
        t["colours"]["accent"] = json!("#ff9e64");
        w.gh.clear_calls();
        let (r, seen) = go(&w, &job(t.clone(), "1.0.1", false));
        assert_eq!(r.unwrap(), waiting("1.0.1"));
        let base = format!("/repos/{LOGIN}/{REPO}");
        let writes = w.gh.writes();
        assert_eq!(writes[..3], [
            format!("PUT {base}/contents/axidps-plugin.json"),
            format!("PUT {base}/contents/themes/night.json"),
            format!("POST {base}/releases"),
        ]);
        assert_eq!(writes.len(), 4);
        let calls = w.gh.calls();
        let puts: Vec<Value> = calls.iter().filter(|c| c.method == "PUT").map(|c| serde_json::from_slice(&c.body).unwrap()).collect();
        assert_eq!(puts[0]["sha"], blob_sha(&old["axidps-plugin.json"]));
        assert_eq!(puts[1]["sha"], blob_sha(&old["themes/night.json"]));
        assert_eq!(puts[0]["message"], "Version 1.0.1");
        let p = pack(&t, "1.0.1");
        assert_eq!(w.gh.files(LOGIN, REPO, None)["themes/night.json"], p.theme);
        let s = w.gh.s.lock().unwrap();
        assert_eq!(s.releases.len(), 2);
        assert_eq!(s.releases[1].tag, "v1.0.1");
        assert_eq!(s.releases[1].assets[0].bytes, p.zip);
        drop(s);
        assert!(!seen.iter().any(|p| p.step == Step::Marketplace || p.done.contains(&Step::Marketplace)));
        assert_eq!(seen.last().unwrap().step, Step::Waiting);
    }

    #[test]
    fn revoked_token() {
        let w = world();
        w.gh.fault(Fault { method: "POST", path: "/releases", status: Some(401), apply: false, times: 1 });
        let (r, seen) = go(&w, &job(night(), "1.0.0", true));
        assert_eq!(r.unwrap_err(), SIGN_IN_AGAIN);
        assert!(load(w.dir.path()).is_none());
        let last = seen.last().unwrap();
        assert_eq!((last.step, last.error.as_deref()), (Step::SignIn, Some(SIGN_IN_AGAIN)));
        assert_eq!(last.done, vec![Step::Repo]);
        // Nothing made is undone.
        assert_eq!(w.gh.files(LOGIN, REPO, None).len(), 3);

        // Revoked on GitHub before the run: the first call answers 401.
        let w = world();
        w.gh.revoke(TOKEN);
        assert_eq!(go(&w, &job(night(), "1.0.0", true)).0.unwrap_err(), SIGN_IN_AGAIN);
        assert!(load(w.dir.path()).is_none());
    }

    #[test]
    fn signs_in_when_no_token() {
        let w = world();
        crate::github::forget(w.dir.path());
        {
            let mut s = w.gh.s.lock().unwrap();
            s.device = Some(TOKEN.into());
            s.device_pending = 2;
        }
        let slept = RefCell::new(vec![]);
        let seen = RefCell::new(vec![]);
        let r = run(&w.gh, w.dir.path(), &job(night(), "1.0.0", true), &mut |p| seen.borrow_mut().push(p.clone()),
            &AtomicBool::new(false), &|d| slept.borrow_mut().push(d.as_secs()));
        assert_eq!(r.unwrap(), waiting("1.0.0"));
        assert_eq!(*slept.borrow(), vec![5, 5, 5]);
        let seen = seen.into_inner();
        assert_eq!(seen[0].step, Step::SignIn);
        assert_eq!(seen[0].code, Some(("WDJB-MJHT".to_string(), "https://github.com/login/device".to_string())));
        assert_eq!(seen[1].done, vec![Step::SignIn]);
        assert_eq!(seen[1].code, None);
        let saved = load(w.dir.path()).unwrap();
        assert_eq!((saved.token.as_str(), saved.login.as_str()), (TOKEN, LOGIN));
    }

    #[test]
    fn sign_in_turned_down() {
        let w = world();
        crate::github::forget(w.dir.path());
        let (r, seen) = go(&w, &job(night(), "1.0.0", true));
        let e = r.unwrap_err();
        assert_eq!(seen.last().unwrap().error.as_deref(), Some(e.as_str()));
        assert_eq!(seen.last().unwrap().step, Step::SignIn);
        assert!(w.gh.writes().iter().all(|l| l.contains("/login/")));
    }

    #[test]
    fn cancel_stops_between_requests() {
        let w = world();
        let cancel = AtomicBool::new(false);
        let (r, seen) = go_with(&w, &job(night(), "1.0.0", true), &cancel, &mut |p| {
            if p.step == Step::Upload {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        assert_eq!(r.unwrap_err(), CANCELLED);
        assert_eq!(seen.last().unwrap().step, Step::Upload);
        assert!(!w.gh.lines().iter().any(|l| l.contains("/releases")));
        // And it carries on from there.
        assert_eq!(go(&w, &job(night(), "1.0.0", true)).0.unwrap(), waiting("1.0.0"));

        let w = world();
        let (r, seen) = go_with(&w, &job(night(), "1.0.0", true), &AtomicBool::new(true), &mut |_| {});
        assert_eq!(r.unwrap_err(), CANCELLED);
        assert!(seen.is_empty() && w.gh.calls().is_empty());
    }

    #[test]
    fn bad_theme_stops_before_github() {
        let w = world();
        let mut t = night();
        t["colours"]["text"] = t["colours"]["bg"].clone();
        let (r, _) = go(&w, &job(t, "1.0.0", true));
        assert!(r.unwrap_err().starts_with("This theme can't be published yet: "));
        assert!(w.gh.calls().is_empty());
    }

    #[test]
    fn plugin_ids() {
        assert_eq!(plugin_id("Larvy42", "night").unwrap(), "larvy42.night-theme");
        let long = plugin_id("a-very-long-github-login-name-xx", "some-theme-name").unwrap();
        assert!(long.len() <= 48 && !long.ends_with('-') && !long.ends_with('.'), "{long}");
        assert_eq!(long, "a-very-long-github-login-name-xx.some-theme-name");
        assert_eq!(plugin_id("abcdefghijabcdefghijabcdefghijabcdefghij", "night").unwrap(), "abcdefghijabcdefghijabcdefghijabcdefghij.night-t");
        // Cut at the dot: the dot goes too.
        assert_eq!(plugin_id("abcdefghijabcdefghijabcdefghijabcdefghijabcdefg", "x").unwrap(), "abcdefghijabcdefghijabcdefghijabcdefghijabcdefg");
        assert!(plugin_id("AxiDPS", "night").is_err());
    }
}
