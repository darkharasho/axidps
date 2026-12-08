//! Publishing a My themes theme: the resumable steps that sign the player in to GitHub, make the
//! theme's repo `<login>/axidps-<theme-id>-theme` with its three files, and release the pack zip,
//! all on the player's own account with their own token. Every step looks at what already
//! exists before it acts, so closing AxiDPS mid-way and pressing Publish again carries on.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use axidps_plugins::pack::theme_pack;
use base64::Engine;
use sha2::{Digest, Sha256};
use serde_json::{json, Value};

use crate::github::{self, with_retries, GitHub, Poll, Resp, Saved};

// The tests' GitHub, and the debug host's `AXIDPS_FAKE_GITHUB=1` one.
#[cfg(any(test, debug_assertions))]
#[cfg_attr(not(test), allow(dead_code))]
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
    /// The version being published, once the host has decided it (it may be past the asked one).
    pub version: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Listed { plugin_id: String, version: String },
    Waiting { plugin_id: String, version: String, pr: Option<u64> },
}

/// A registry pull request as `check_pr` sees it.
#[derive(Debug, PartialEq)]
pub enum PrState {
    /// `behind`: main moved on and the branch was asked to catch up. `checked`: the registry
    /// check has finished on the newest commit and left its comment (false: being checked).
    /// `problems`: the check comment's problems, in plain text.
    Open { behind: bool, checked: bool, problems: Vec<String> },
    Merged,
    Closed,
}

/// Looks at the registry pull request: merged, closed, or open with the registry check's
/// problems. An open one that main has moved past is brought up to date (main only takes
/// up-to-date branches). Err is the plain-words reason, or `SIGN_IN_AGAIN`.
pub fn check_pr(gh: &dyn GitHub, config: &Path, pr: u64) -> Result<PrState, String> {
    let Some(saved) = github::load(config) else { return Err(SIGN_IN_AGAIN.to_string()) };
    let cancel = AtomicBool::new(false);
    let api = Api { gh, token: saved.token, cancel: &cancel, sleep: &std::thread::sleep };
    match read_pr(&api, pr) {
        Ok(s) => Ok(s),
        Err(Stop::SignIn) => {
            github::forget(config);
            Err(SIGN_IN_AGAIN.to_string())
        }
        Err(Stop::Fail(e)) => Err(e),
        Err(Stop::Cancelled) => Err(CANCELLED.to_string()),
    }
}

fn read_pr(api: &Api, pr: u64) -> Result<PrState, Stop> {
    let r = api.api("GET", &format!("/repos/{REGISTRY}/pulls/{pr}"), None)?;
    if r.status != 200 {
        return Err(refused("show the Marketplace pull request", &r));
    }
    let v = parse(&r)?;
    if v.get("merged").and_then(Value::as_bool) == Some(true) {
        return Ok(PrState::Merged);
    }
    if v.get("state").and_then(Value::as_str) != Some("open") {
        return Ok(PrState::Closed);
    }
    let behind = v.get("mergeable_state").and_then(Value::as_str) == Some("behind");
    let head = v.pointer("/head/sha").and_then(Value::as_str).unwrap_or("").to_string();
    if behind {
        let u = api.api("PUT", &format!("/repos/{REGISTRY}/pulls/{pr}/update-branch"), None)?;
        // 422: it's being updated already, or is up to date by now.
        if u.status != 202 && u.status != 422 {
            return Err(refused("bring the Marketplace pull request up to date", &u));
        }
    }
    let c = api.api("GET", &format!("/repos/{REGISTRY}/issues/{pr}/comments?per_page=100"), None)?;
    if c.status != 200 {
        return Err(refused("show the Marketplace check", &c));
    }
    let comments = parse(&c)?;
    // Anyone can comment on a pull request: only the check's own comment counts.
    let check = comments.as_array().into_iter().flatten().rev().find_map(|c| {
        let body = c.get("body").and_then(Value::as_str)?;
        let by_bot = c.pointer("/user/login").and_then(Value::as_str) == Some(CHECK_BOT);
        (by_bot && body.starts_with(CHECK_MARKER)).then_some(body)
    });
    // The comment is kept up to date by the `check` job, so it speaks for the newest commit
    // once that commit's `check` run has finished. Catching up makes a new commit to check.
    let mut checked = check.is_some() && !behind && !head.is_empty();
    if checked {
        let r = api.api("GET", &format!("/repos/{REGISTRY}/commits/{head}/check-runs?check_name=check"), None)?;
        if r.status != 200 {
            return Err(refused("show the Marketplace check", &r));
        }
        checked = parse(&r)?.get("check_runs").and_then(Value::as_array).into_iter().flatten().any(|c| {
            c.get("name").and_then(Value::as_str) == Some("check") && c.get("status").and_then(Value::as_str) == Some("completed")
        });
    }
    Ok(PrState::Open { behind, checked, problems: check.map(check_problems).unwrap_or_default() })
}

/// The problems in a registry check comment (tools/registry/pr_check.py `comment()`): the
/// `- ` items under `**Problems:**` and the `  - ` items under each version's `- problems:`,
/// each one inline code span, given back without its backticks.
fn check_problems(body: &str) -> Vec<String> {
    let mut out = vec![];
    let mut item: Option<&str> = None;
    for line in body.lines() {
        if line == "**Problems:**" {
            item = Some("- ");
        } else if line == "- problems:" {
            item = Some("  - ");
        } else if line.is_empty() {
        } else if let Some(p) = item.and_then(|i| line.strip_prefix(i)) {
            let p = p.strip_prefix('`').and_then(|p| p.strip_suffix('`')).unwrap_or(p);
            out.push(p.to_string());
        } else {
            item = None;
        }
    }
    out
}

/// What `run` returns when it was cancelled.
pub const CANCELLED: &str = "Publishing stopped.";
pub const SIGN_IN_AGAIN: &str = "Sign in to GitHub again.";

const API: &str = "https://api.github.com";
const UPLOADS: &str = "https://uploads.github.com";
const MANIFEST: &str = "axidps-plugin.json";
/// The plugin registry ("the Marketplace list"), and how its pull request check signs its comment.
const REGISTRY: &str = "darkharasho/axidps-plugins";
const REGISTRY_OWNER: &str = "darkharasho";
/// The body of every release AxiDPS makes: how it tells its own releases from the player's.
const RELEASE_BODY: &str = "Made with the AxiDPS theme editor.";
const READ_LIST: &str = "AxiDPS couldn't read the Marketplace list.";
const UPDATE_REQUEST: &str = "AxiDPS couldn't update the Marketplace request. Publish again.";
const CHECK_MARKER: &str = "<!-- axidps-registry-check -->";
const CHECK_BOT: &str = "github-actions[bot]";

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
    if !axidps_plugins::manifest::valid_id(&id) || id.starts_with("axidps.") {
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
    let mut p = Progress { step: Step::SignIn, done: vec![], code: None, error: None, pr: None, version: None };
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
    let make_pack = |version: &str| {
        theme_pack(&job.theme, &plugin, version, &saved.login).map_err(|e| {
            let first = e.first().map(String::as_str).unwrap_or("it didn't pass the check");
            Stop::Fail(format!("This theme can't be published yet: {first}"))
        })
    };
    // Checked before GitHub is asked anything.
    let mut pack = make_pack(&job.version)?;
    let api = Api { gh, token: saved.token.clone(), cancel, sleep };
    let repo = format!("axidps-{theme_id}-theme");
    let base = format!("/repos/{}/{repo}", saved.login);

    // The version that goes out: never one the Marketplace lists or a release AxiDPS didn't make.
    let listed_entry = registry_entry(&api, &plugin)?;
    let version = decide_version(&api, &base, &saved.login, &repo, listed_entry.as_ref(), &job.version)?;
    if version != job.version {
        pack = make_pack(&version)?;
    }
    p.version = Some(version.clone());

    p.step = Step::Repo;
    report(p);
    let (branch, mut manifest) = make_repo(&api, &base, &repo, label, &plugin)?;
    let files = [(MANIFEST.to_string(), &pack.manifest), (format!("themes/{theme_id}.json"), &pack.theme), ("README.md".to_string(), &pack.readme)];
    for (path, bytes) in files {
        // The manifest was looked at already, to check the repo is this theme's.
        let now = match manifest.take() {
            Some(m) if path == MANIFEST => m,
            _ => get_file(&api, &base, &path, None)?,
        };
        put_file(&api, &base, &path, bytes, now, &format!("Version {version}"), None)?;
    }
    p.done.push(Step::Repo);

    p.step = Step::Upload;
    report(p);
    upload(&api, &saved.login, &repo, &version, &branch, &format!("{theme_id}-theme.zip"), &pack.zip)?;
    p.done.push(Step::Upload);

    let mut pr = None;
    if job.first {
        p.step = Step::Marketplace;
        report(p);
        let cut = plugin != format!("{}.{theme_id}-theme", saved.login.to_lowercase());
        let e = Entry { login: &saved.login, plugin: &plugin, repo: &repo, label, version: &version,
            asset: &format!("{theme_id}-theme.zip"), cut };
        let listing = marketplace(&api, &e)?;
        p.done.push(Step::Marketplace);
        match listing {
            Listing::Pr(n) => pr = Some(n),
            Listing::Entry => {}
            Listing::Listed => {
                p.step = Step::Live;
                p.done.push(Step::Waiting);
                report(p);
                return Ok(Outcome::Listed { plugin_id: plugin, version });
            }
        }
    }

    p.step = Step::Waiting;
    p.pr = pr;
    report(p);
    Ok(Outcome::Waiting { plugin_id: plugin, version, pr })
}

/// `plugins/<id>.json` on the registry's main, None when it isn't there.
fn registry_entry(api: &Api, plugin: &str) -> Result<Option<Value>, Stop> {
    let r = api.api("GET", &format!("/repos/{REGISTRY}/contents/plugins/{plugin}.json"), None)?;
    match r.status {
        404 => Ok(None),
        200 => {
            let b64: String = parse(&r)?.get("content").and_then(Value::as_str).unwrap_or("").split_whitespace().collect();
            let bytes = base64::engine::general_purpose::STANDARD.decode(b64).unwrap_or_default();
            Ok(Some(serde_json::from_slice(&bytes).unwrap_or(Value::Null)))
        }
        _ => Err(Stop::Fail(READ_LIST.into())),
    }
}

/// `x.y.z` (a leading `v`, and any `-pre`/`+build`, left off) as numbers.
fn semver(s: &str) -> Option<(u64, u64, u64)> {
    let core = s.strip_prefix('v').unwrap_or(s).split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) { p.parse().ok() } else { None });
    let v = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(v)
}

/// The version this run publishes. `asked` goes out unless the Marketplace lists it, a release
/// `v<asked>` exists that AxiDPS didn't make, or something newer is out (listed or released):
/// then it's the patch after the newest. A release AxiDPS made that isn't listed is a resume.
fn decide_version(api: &Api, base: &str, login: &str, repo: &str, entry: Option<&Value>, asked: &str) -> Result<String, Stop> {
    // Only this repo's entry speaks for its versions.
    let ours = entry.filter(|e| {
        e.get("repo").and_then(Value::as_str).is_some_and(|r| r.eq_ignore_ascii_case(&format!("{login}/{repo}")))
    });
    let listed: Vec<(u64, u64, u64)> = ours.and_then(|e| e.get("versions")).and_then(Value::as_array).into_iter().flatten()
        .filter_map(|v| v.get("version").and_then(Value::as_str).and_then(semver)).collect();
    let r = api.api("GET", &format!("{base}/releases?per_page=100"), None)?;
    let releases = match r.status {
        404 => vec![],
        200 => parse(&r)?.as_array().cloned().unwrap_or_default(),
        _ => return Err(refused("show the theme's versions", &r)),
    };
    // (version, made by AxiDPS)
    let released: Vec<((u64, u64, u64), bool)> = releases.iter()
        .filter(|r| r.get("draft").and_then(Value::as_bool) != Some(true))
        .filter_map(|r| {
            let v = semver(r.get("tag_name").and_then(Value::as_str).filter(|t| t.starts_with('v'))?)?;
            Some((v, r.get("body").and_then(Value::as_str) == Some(RELEASE_BODY)))
        })
        .collect();
    let Some(want) = semver(asked) else { return Ok(asked.to_string()) };
    let newest = listed.iter().chain(released.iter().map(|(v, _)| v)).max().copied();
    let taken = listed.contains(&want) || released.iter().any(|(v, ours)| *v == want && !ours);
    match newest {
        Some(n) if taken || want < n => Ok(format!("{}.{}.{}", n.0, n.1, n.2 + 1)),
        _ => Ok(asked.to_string()),
    }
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
    let manifest = get_file(api, base, MANIFEST, None)?;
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

/// A file's bytes and blob sha (on `branch`, else the default branch), None when it isn't there.
fn get_file(api: &Api, base: &str, path: &str, branch: Option<&str>) -> Result<File, Stop> {
    let at = branch.map(|b| format!("?ref={b}")).unwrap_or_default();
    let r = api.api("GET", &format!("{base}/contents/{path}{at}"), None)?;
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

/// Commits `bytes` at `path` (on `branch`, else the default branch) unless they're there
/// already (`now`: what's there).
fn put_file(api: &Api, base: &str, path: &str, bytes: &[u8], now: File, message: &str, branch: Option<&str>) -> Result<(), Stop> {
    try_put(api, base, path, bytes, now, message, branch)?.map_err(|r| refused(&format!("save {path}"), &r))
}

/// `put_file`, with GitHub's refusal given back as the answer (Ok(Err)) for the caller to judge.
fn try_put(api: &Api, base: &str, path: &str, bytes: &[u8], now: File, message: &str, branch: Option<&str>) -> Result<Result<(), Resp>, Stop> {
    if now.as_ref().is_some_and(|(b, _)| b == bytes) {
        return Ok(Ok(()));
    }
    let mut now = now;
    for attempt in 0..2 {
        let mut body = json!({"message": message,
            "content": base64::engine::general_purpose::STANDARD.encode(bytes)});
        if let Some((_, sha)) = &now {
            body["sha"] = json!(sha);
        }
        if let Some(b) = branch {
            body["branch"] = json!(b);
        }
        let r = api.api("PUT", &format!("{base}/contents/{path}"), Some(&body))?;
        match r.status {
            200 | 201 => return Ok(Ok(())),
            // The file changed under us (or a retried PUT went through already): look again,
            // and if it still isn't right, try once more with its current sha.
            409 | 422 if attempt == 0 => {
                now = get_file(api, base, path, branch)?;
                if now.as_ref().is_some_and(|(b, _)| b == bytes) {
                    return Ok(Ok(()));
                }
            }
            _ => return Ok(Err(r)),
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
            "prerelease": false, "body": RELEASE_BODY});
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
    // Only a release AxiDPS made is ever changed (its zip replaced, its tag moved).
    if rel.get("body").and_then(Value::as_str) != Some(RELEASE_BODY) {
        return Err(Stop::Fail(format!(
            "Your theme's repository already has a version {version} that AxiDPS didn't make. Publish again to use a newer number."
        )));
    }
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

/// What a first version's registry entry is made of.
struct Entry<'a> {
    login: &'a str,
    plugin: &'a str,
    /// The theme repo's name (also the pull request's branch).
    repo: &'a str,
    label: &'a str,
    version: &'a str,
    asset: &'a str,
    /// The 48-character cut changed the plugin id.
    cut: bool,
}

enum Listing {
    /// Waiting on this pull request (open, or merged and not in the index yet).
    Pr(u64),
    /// The registry lists this repo already, at this version.
    Listed,
    /// The registry lists this repo already, at an older version: the hourly auto-list adds it.
    Entry,
}

/// `plugins/<id>.json`, laid out like the registry's own entries (two-space indent, newline
/// at the end, keys in its usual order).
fn entry_json(e: &Entry) -> String {
    let s = |v: &str| Value::from(v).to_string();
    let label: String = e.label.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| !c.is_control()).collect();
    let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
    let tail = ", a theme made with the AxiDPS theme editor.";
    // The registry takes at most 300 characters.
    let label: String = label.chars().take(300 - tail.len()).collect();
    format!(
        "{{\n  \"id\": {},\n  \"owner\": {},\n  \"maintainers\": [],\n  \"repo\": {},\n  \"description\": {},\n  \"icon\": \"palette\",\n  \"versions\": [\n    {{\n      \"version\": {},\n      \"tag\": {},\n      \"asset\": {}\n    }}\n  ],\n  \"elevated\": []\n}}\n",
        s(e.plugin),
        s(e.login),
        s(&format!("{}/{}", e.login, e.repo)),
        s(&format!("{label}{tail}")),
        s(e.version),
        s(&format!("v{}", e.version)),
        s(e.asset),
    )
}

/// The first version's way into the Marketplace: the player's fork of the registry, a branch
/// from upstream main with the entry on it, and the pull request (made once, then reused).
fn marketplace(api: &Api, e: &Entry) -> Result<Listing, Stop> {
    let path = format!("plugins/{}.json", e.plugin);
    let upstream = format!("/repos/{REGISTRY}");

    // Listed already (or the id is someone else's): no pull request.
    if let Some(have) = registry_entry(api, e.plugin)? {
        let ours = have.get("repo").and_then(Value::as_str).is_some_and(|r| r.eq_ignore_ascii_case(&format!("{}/{}", e.login, e.repo)));
        if !ours {
            return Err(Stop::Fail(if e.cut {
                "This theme's id is too long to tell it apart in the Marketplace. Give it a shorter id, then publish again.".to_string()
            } else {
                format!("The Marketplace already has a plugin called {} from another repository. Give this theme another id, then publish again.", e.plugin)
            }));
        }
        let listed = have.get("versions").and_then(Value::as_array).into_iter().flatten()
            .any(|v| v.get("version").and_then(Value::as_str) == Some(e.version));
        return Ok(if listed { Listing::Listed } else { Listing::Entry });
    }

    // Whoever can push to the registry makes the branch there; everyone else on their fork. A
    // new fork answers before its git data is ready: making the branch or the entry can fail
    // for a while. All the waiting shares one minute.
    let mut waited = 0;
    let fork = if can_push(api, e.login)? { REGISTRY.to_string() } else { fork(api, e.login, &mut waited)? };
    let same = fork.eq_ignore_ascii_case(REGISTRY);
    let owner = fork.split('/').next().unwrap_or(e.login).to_string();
    let fbase = format!("/repos/{fork}");
    let branch = e.repo;

    // Main only takes up-to-date branches: start from upstream main as it is now, never from
    // the fork's own main, which may be months old.
    let r = api.api("GET", &format!("{upstream}/git/ref/heads/main"), None)?;
    if r.status != 200 {
        return Err(refused("show the Marketplace list", &r));
    }
    let main = parse(&r)?.pointer("/object/sha").and_then(Value::as_str).unwrap_or("").to_string();

    let head = format!("{owner}:{branch}");
    let list = format!("{upstream}/pulls?head={head}&state=all");
    // (number, open): an open pull request first, else a merged one.
    let find = |r: &Resp| -> Result<Option<(u64, bool)>, Stop> {
        if r.status != 200 {
            return Err(refused("show the Marketplace pull requests", r));
        }
        let pulls = parse(r)?;
        let pulls = pulls.as_array().cloned().unwrap_or_default();
        let number = |p: &Value| p.get("number").and_then(Value::as_u64);
        let open = pulls.iter().find(|p| p.get("state").and_then(Value::as_str) == Some("open")).and_then(number);
        let merged = pulls.iter().find(|p| p.get("merged_at").is_some_and(|m| !m.is_null())).and_then(number);
        Ok(open.map(|n| (n, true)).or(merged.map(|n| (n, false))))
    };
    let found = find(&api.api("GET", &list, None)?)?;
    if let Some((n, false)) = found {
        return Ok(Listing::Pr(n));
    }

    let bytes = entry_json(e).into_bytes();
    let message = format!("Add {}", e.plugin);
    if found.is_none() {
        // No pull request yet: the branch starts at upstream main as it is now, whether it's
        // new or left by an earlier run that stopped before the pull request.
        let by_name = format!("{fbase}/git/ref/heads/{branch}");
        let r = api.api("GET", &by_name, None)?;
        if r.status == 200 {
            if parse(&r)?.pointer("/object/sha").and_then(Value::as_str) != Some(&main) {
                let body = json!({"sha": main, "force": true});
                let m = api.api("PATCH", &format!("{fbase}/git/refs/heads/{branch}"), Some(&body))?;
                if m.status != 200 {
                    return Err(refused("bring the Marketplace entry's branch up to date", &m));
                }
            }
        } else if r.status == 404 {
            // Catching the fork up isn't needed for the branch (it's made from upstream's
            // commit), so a refusal here (409: the fork's main has its own commits) is fine.
            if !same {
                api.api("POST", &format!("{fbase}/merge-upstream"), Some(&json!({"branch": "main"})))?;
            }
            loop {
                match make_branch(api, &fbase, branch, &main)? {
                    Ok(()) => break,
                    Err(r) if matches!(r.status, 404 | 409 | 422) => fork_not_ready(api, &mut waited)?,
                    Err(r) => return Err(refused("make a branch for the Marketplace entry", &r)),
                }
            }
        } else {
            return Err(refused("show your copy of the Marketplace list", &r));
        }
    }
    let mut remade = false;
    loop {
        let now = get_file(api, &fbase, &path, Some(branch))?;
        match try_put(api, &fbase, &path, &bytes, now, &message, Some(branch))? {
            Ok(()) => break,
            // The open pull request's branch is gone (deleted on GitHub): make it again from
            // main, once.
            Err(r) if found.is_some() && matches!(r.status, 404 | 422) => {
                if remade || make_branch(api, &fbase, branch, &main)?.is_err() {
                    return Err(Stop::Fail(UPDATE_REQUEST.into()));
                }
                remade = true;
            }
            Err(r) if matches!(r.status, 404 | 409 | 422) => fork_not_ready(api, &mut waited)?,
            Err(r) => return Err(refused(&format!("save {path}"), &r)),
        }
    }
    if let Some((n, _)) = found {
        return Ok(Listing::Pr(n));
    }

    // A same-repo pull request names only its branch.
    let body = json!({"title": message, "head": if same { branch.to_string() } else { head }, "base": "main",
        "body": "A theme made with the AxiDPS theme editor.", "maintainer_can_modify": true});
    let r = api.api("POST", &format!("{upstream}/pulls"), Some(&body))?;
    match r.status {
        201 => parse(&r)?.get("number").and_then(Value::as_u64).map(Listing::Pr)
            .ok_or_else(|| Stop::Fail("GitHub sent a pull request without a number.".into())),
        // Opened already by a try whose answer was lost.
        422 => find(&api.api("GET", &list, None)?)?.map(|(n, _)| Listing::Pr(n)).ok_or_else(|| refused("open the Marketplace pull request", &r)),
        _ => Err(refused("open the Marketplace pull request", &r)),
    }
}

/// Makes `branch` at `sha` on `base`; one made already by a try whose answer was lost counts.
/// Ok(Err) is GitHub's refusal, for the caller to judge.
fn make_branch(api: &Api, base: &str, branch: &str, sha: &str) -> Result<Result<(), Resp>, Stop> {
    let body = json!({"ref": format!("refs/heads/{branch}"), "sha": sha});
    let r = api.api("POST", &format!("{base}/git/refs"), Some(&body))?;
    if r.status == 201 || (r.status == 422 && api.api("GET", &format!("{base}/git/ref/heads/{branch}"), None)?.status == 200) {
        return Ok(Ok(()));
    }
    Ok(Err(r))
}

/// Whether the player can push to the registry itself (its owner, or a collaborator): then no
/// fork is made, and GitHub wouldn't fork it into the owner's own account anyway.
fn can_push(api: &Api, login: &str) -> Result<bool, Stop> {
    if login.eq_ignore_ascii_case(REGISTRY_OWNER) {
        return Ok(true);
    }
    let r = api.api("GET", &format!("/repos/{REGISTRY}"), None)?;
    if r.status != 200 {
        return Err(Stop::Fail(READ_LIST.into()));
    }
    Ok(parse(&r)?.pointer("/permissions/push").and_then(Value::as_bool) == Some(true))
}

/// Waits 2 s for a new fork to be ready, or stops once a minute has gone by in all.
fn fork_not_ready(api: &Api, waited: &mut u64) -> Result<(), Stop> {
    if *waited >= 60 {
        return Err(Stop::Fail("GitHub is still making your copy of the Marketplace list. Wait a minute, then try again.".into()));
    }
    (api.sleep)(Duration::from_secs(2));
    *waited += 2;
    if api.cancel.load(Ordering::Relaxed) {
        return Err(Stop::Cancelled);
    }
    Ok(())
}

/// The player's fork of the registry (`owner/name`), made if they have none. GitHub makes a
/// fork in the background, so this waits (2 s at a time, up to a minute) until it's there.
fn fork(api: &Api, login: &str, waited: &mut u64) -> Result<String, Stop> {
    let is_ours = |v: &Value| v.pointer("/parent/full_name").and_then(Value::as_str).is_some_and(|p| p.eq_ignore_ascii_case(REGISTRY));
    let name = |v: &Value| v.get("full_name").and_then(Value::as_str).unwrap_or("").to_string();
    let r = api.api("GET", &format!("/repos/{login}/axidps-plugins"), None)?;
    if r.status == 200 {
        let v = parse(&r)?;
        if is_ours(&v) || name(&v).eq_ignore_ascii_case(REGISTRY) {
            return Ok(name(&v));
        }
    } else if r.status != 404 {
        return Err(refused("show your copy of the Marketplace list", &r));
    }
    // GitHub answers with the player's fork, made now or earlier (it may have another name).
    let r = api.api("POST", &format!("/repos/{REGISTRY}/forks"), Some(&json!({"default_branch_only": true})))?;
    if r.status != 202 && r.status != 200 {
        return Err(refused("make your copy of the Marketplace list", &r));
    }
    let v = parse(&r)?;
    // The registry itself (its owner's "fork"): send from it.
    if name(&v).eq_ignore_ascii_case(REGISTRY) {
        return Ok(REGISTRY.to_string());
    }
    if !is_ours(&v) {
        return Err(Stop::Fail(
            "You already have a repository called axidps-plugins on GitHub that isn't a copy of the Marketplace list. Rename it on GitHub, then publish again.".into(),
        ));
    }
    let full = name(&v);
    loop {
        let r = api.api("GET", &format!("/repos/{full}"), None)?;
        match r.status {
            200 => return Ok(full),
            404 => fork_not_ready(api, waited)?,
            _ => return Err(refused("show your copy of the Marketplace list", &r)),
        }
    }
}

// ---- the host's worker ------------------------------------------------------------------------

enum Task {
    Publish(Job, Arc<AtomicBool>),
    Check { plugin: String, pr: u64 },
}

enum Out {
    Page(String),
    /// A publish run ended (the next may start).
    Done,
    /// A pull request look ended.
    Checked(u64),
}

/// The page's `{"publish": ...}` and `{"github": ...}` asks, answered off the main thread (each
/// GitHub request can take seconds): one run at a time, then pull request looks, in order.
/// Answers are page calls; the token never is one.
pub struct Worker {
    config: PathBuf,
    tx: mpsc::Sender<Task>,
    rx: mpsc::Receiver<Out>,
    cancel: RefCell<Arc<AtomicBool>>,
    /// Publish runs sent and not yet ended (a start after a cancel waits behind the cancelled one).
    runs: Cell<u32>,
    checking: RefCell<HashSet<u64>>,
    out: RefCell<Vec<String>>,
}

/// `window.axidps.github({login} | null)`: who is signed in, never the token.
fn github_call(config: &Path) -> String {
    let who = github::load(config).map_or(Value::Null, |s| json!({"login": s.login}));
    format!("window.axidps && window.axidps.github && window.axidps.github({who})")
}

fn step_name(s: Step) -> &'static str {
    match s {
        Step::SignIn => "signIn",
        Step::Repo => "repo",
        Step::Upload => "upload",
        Step::Marketplace => "marketplace",
        Step::Waiting => "waiting",
        Step::Live => "live",
    }
}

/// `window.axidps.publish({theme, step, done, code, error, outcome})`.
fn progress_call(theme: &str, p: &Progress, outcome: Option<&Outcome>) -> String {
    let outcome = outcome.map_or(Value::Null, |o| match o {
        Outcome::Listed { plugin_id, version } => json!({"plugin": plugin_id, "version": version, "pr": null, "listed": true}),
        Outcome::Waiting { plugin_id, version, pr } => json!({"plugin": plugin_id, "version": version, "pr": pr, "listed": false}),
    });
    let v = json!({
        "theme": theme, "step": step_name(p.step), "done": p.done.iter().map(|s| step_name(*s)).collect::<Vec<_>>(),
        "code": p.code.as_ref().map(|(user, url)| json!({"user": user, "url": url})),
        "error": p.error, "outcome": outcome, "version": p.version,
    });
    format!("window.axidps && window.axidps.publish && window.axidps.publish({v})")
}

fn check_call(plugin: &str, s: &PrState) -> String {
    let v = match s {
        PrState::Open { checked, problems, .. } => json!({"plugin": plugin, "state": "open", "checked": checked, "problems": problems}),
        PrState::Merged => json!({"plugin": plugin, "state": "merged", "checked": true, "problems": []}),
        PrState::Closed => json!({"plugin": plugin, "state": "closed", "checked": true, "problems": []}),
    };
    format!("window.axidps && window.axidps.publishCheck && window.axidps.publishCheck({v})")
}

pub const STILL_RUNNING: &str = "A publish is still running. Try again in a moment.";
pub const PRESS_AGAIN: &str = "Press Publish again to start.";
pub const NO_SETTINGS: &str = "AxiDPS can't publish here: it has no settings folder.";
const UNREADABLE: &str = "AxiDPS couldn't read this theme to publish it.";
const STOPPED: &str = "Publishing isn't working right now. Restart AxiDPS and try again.";

/// The answer to a start that won't run: the sheet shows `why` with Try again.
pub fn start_refused(start: &Value, why: &str) -> String {
    let theme = start.pointer("/file/id").and_then(Value::as_str).unwrap_or("");
    let p = Progress { step: Step::SignIn, done: vec![], code: None, error: Some(why.to_string()), pr: None, version: None };
    progress_call(theme, &p, None)
}

/// A page's start ask: `{"file": <theme>, "version": "1.0.1", "first": bool}`.
fn job_of(v: &Value) -> Option<Job> {
    let theme = v.get("file").filter(|f| f.get("id").and_then(Value::as_str).is_some_and(|id| !id.is_empty()))?;
    let version = v.get("version").and_then(Value::as_str)?;
    let mut parts = version.split('.');
    let ok = (0..3).all(|_| parts.next().is_some_and(|p| !p.is_empty() && p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit())))
        && parts.next().is_none();
    ok.then(|| Job { theme: theme.clone(), version: version.to_string(), first: v.get("first").and_then(Value::as_bool) == Some(true) })
}

impl Worker {
    /// The real GitHub, or (debug builds, `AXIDPS_FAKE_GITHUB=1`) the scripted fake, signed in
    /// apart from the player's own sign-in (`<config>/github-fake/`).
    pub fn open(config: &Path) -> Worker {
        #[cfg(debug_assertions)]
        if std::env::var_os("AXIDPS_FAKE_GITHUB").is_some_and(|v| v == "1") {
            println!("publish: using the fake GitHub (AXIDPS_FAKE_GITHUB=1)");
            return Worker::with(&config.join("github-fake"), Box::new(fake::FakeGitHub::scripted()), std::thread::sleep);
        }
        Worker::with(config, Box::new(github::UreqGitHub::new()), std::thread::sleep)
    }

    pub fn with(config: &Path, gh: Box<dyn GitHub>, sleep: fn(Duration)) -> Worker {
        let (tx, tasks) = mpsc::channel::<Task>();
        let (out, rx) = mpsc::channel::<Out>();
        let dir = config.to_path_buf();
        std::thread::Builder::new()
            .name("publish".into())
            .spawn(move || {
                let page = |s: String| out.send(Out::Page(s)).is_ok();
                for task in tasks {
                    match task {
                        Task::Publish(job, cancel) => {
                            let theme = job.theme.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                            let mut last = None;
                            let r = run(&*gh, &dir, &job, &mut |p| {
                                last = Some(p.clone());
                                page(progress_call(&theme, p, None));
                            }, &cancel, &sleep);
                            match (&r, &last) {
                                (Ok(o), Some(p)) => {
                                    page(progress_call(&theme, p, Some(o)));
                                }
                                (Err(e), _) => println!("publish: {} stopped: {}", crate::log_id(&theme), axidps_plugins::logline::clean(e)),
                                _ => {}
                            }
                            page(github_call(&dir));
                            if out.send(Out::Done).is_err() {
                                break;
                            }
                        }
                        Task::Check { plugin, pr } => {
                            match check_pr(&*gh, &dir, pr) {
                                Ok(s) => {
                                    page(check_call(&plugin, &s));
                                }
                                Err(e) => {
                                    println!("publish: pull request {pr}: {}", axidps_plugins::logline::clean(&e));
                                    if e == SIGN_IN_AGAIN {
                                        page(github_call(&dir));
                                    }
                                }
                            }
                            if out.send(Out::Checked(pr)).is_err() {
                                break;
                            }
                        }
                    }
                }
            })
            .expect("publish worker thread");
        Worker {
            config: config.to_path_buf(),
            tx,
            rx,
            cancel: RefCell::new(Arc::new(AtomicBool::new(false))),
            runs: Cell::new(0),
            checking: RefCell::default(),
            out: RefCell::default(),
        }
    }

    /// `{"github": "status" | "signout"}`. Signing out deletes the token file (GitHub still
    /// lists the app until the player revokes it there; the page says so).
    pub fn github(&self, msg: &Value) {
        match msg.as_str() {
            Some("status") => {}
            Some("signout") => {
                github::forget(&self.config);
                println!("publish: signed out of GitHub");
            }
            _ => return,
        }
        self.out.borrow_mut().push(github_call(&self.config));
    }

    /// `{"publish": {"start": {...}} | "cancel" | {"check": {"plugin", "pr"}}}`. A start while a
    /// run is going is dropped (the page shows that run).
    pub fn publish(&self, msg: &Value) {
        if msg.as_str() == Some("cancel") {
            self.cancel.borrow().store(true, Ordering::Relaxed);
            return;
        }
        if let Some(start) = msg.get("start") {
            let Some(job) = job_of(start) else {
                self.out.borrow_mut().push(start_refused(start, UNREADABLE));
                return;
            };
            // A run still going that wasn't stopped: this start is answered, not queued. One that
            // was stopped is still winding down (a sign-in wait, a request): this start runs next.
            if self.runs.get() > 0 && !self.cancel.borrow().load(Ordering::Relaxed) {
                self.out.borrow_mut().push(start_refused(start, STILL_RUNNING));
                return;
            }
            let cancel = Arc::new(AtomicBool::new(false));
            *self.cancel.borrow_mut() = cancel.clone();
            if self.tx.send(Task::Publish(job, cancel)).is_ok() {
                self.runs.set(self.runs.get() + 1);
            } else {
                self.out.borrow_mut().push(start_refused(start, STOPPED));
            }
            return;
        }
        let c = msg.get("check");
        let plugin = c.and_then(|c| c.get("plugin")).and_then(Value::as_str);
        let pr = c.and_then(|c| c.get("pr")).and_then(Value::as_u64);
        if let (Some(plugin), Some(pr)) = (plugin, pr)
            && crate::log_id(plugin) != "?"
            && self.checking.borrow_mut().insert(pr)
            && self.tx.send(Task::Check { plugin: plugin.to_string(), pr }).is_err()
        {
            self.checking.borrow_mut().remove(&pr);
        }
    }

    /// The page calls to make since the last poll.
    pub fn poll(&self) -> Vec<String> {
        let mut calls = std::mem::take(&mut *self.out.borrow_mut());
        while let Ok(o) = self.rx.try_recv() {
            match o {
                Out::Page(c) => calls.push(c),
                Out::Done => self.runs.set(self.runs.get().saturating_sub(1)),
                Out::Checked(pr) => {
                    self.checking.borrow_mut().remove(&pr);
                }
            }
        }
        calls
    }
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
        world_as(LOGIN)
    }

    fn world_as(login: &str) -> World {
        let gh = FakeGitHub::new();
        gh.user(login, TOKEN);
        gh.user(UP, "gho_registry_owner");
        gh.add_repo(UP, REG, &[("README.md", b"# Plugins\n"), ("plugins/darkharasho.dusk-theme.json", b"{}\n")]);
        let dir = tempfile::tempdir().unwrap();
        store(dir.path(), &Saved { token: TOKEN.into(), login: login.into() }).unwrap();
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

    /// Waiting on the (only) registry pull request.
    fn opened(w: &World, v: &str) -> Outcome {
        let s = w.gh.s.lock().unwrap();
        assert_eq!(s.pulls.len(), 1);
        Outcome::Waiting { plugin_id: PLUGIN.into(), version: v.into(), pr: Some(s.pulls[0].number) }
    }

    #[test]
    fn first_publish_makes_repo_files_release() {
        let w = world();
        let (r, seen) = go(&w, &job(night(), "1.0.0", true));
        assert_eq!(r.unwrap(), opened(&w, "1.0.0"));
        let base = format!("/repos/{LOGIN}/{REPO}");
        assert_eq!(
            w.gh.lines()[..14],
            vec![
                // Which versions are out already: the Marketplace list, then the theme's releases.
                format!("GET /repos/{UP}/{REG}/contents/plugins/{PLUGIN}.json"),
                format!("GET {base}/releases?per_page=100"),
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
        let up = calls.iter().find(|c| c.host == "uploads.github.com").unwrap();
        assert_eq!((up.host.as_str(), up.content_type.as_deref()), ("uploads.github.com", Some("application/zip")));
        let made: Value = serde_json::from_slice(&calls[3].body).unwrap();
        assert_eq!(
            made,
            json!({"name": REPO, "description": "Midnight, a theme for AxiDPS", "has_issues": false, "has_wiki": false, "auto_init": false})
        );
        let put: Value = serde_json::from_slice(&calls[6].body).unwrap();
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
        assert_eq!(go(&w, &j).0.unwrap(), opened(&w, "1.0.0"));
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
        assert_eq!(go(&w, &j).0.unwrap(), opened(&w, "1.0.0"));
        let writes: Vec<String> = w.gh.writes().into_iter().filter(|l| l.contains(REPO) && !l.contains(REG)).collect();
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
        assert_eq!(go(&w, &job(night(), "1.0.0", true)).0.unwrap(), opened(&w, "1.0.0"));
        let s = w.gh.s.lock().unwrap();
        assert!(s.repos.contains_key(&super::fake::key(LOGIN, REPO)));
        assert_eq!((s.releases.len(), s.releases[0].assets.len()), (1, 1));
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
        assert_eq!(go(&w, &job(night(), "1.0.0", true)).0.unwrap(), opened(&w, "1.0.0"));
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
        assert_eq!(r.unwrap(), opened(&w, "1.0.0"));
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
        assert!(!w.gh.writes().iter().any(|l| l.contains("/releases")));
        // And it carries on from there.
        assert_eq!(go(&w, &job(night(), "1.0.0", true)).0.unwrap(), opened(&w, "1.0.0"));

        let w = world();
        let (r, seen) = go_with(&w, &job(night(), "1.0.0", true), &AtomicBool::new(true), &mut |_| {});
        assert_eq!(r.unwrap_err(), CANCELLED);
        assert!(seen.is_empty() && w.gh.calls().is_empty());
    }

    // ------------------------------------------------------------ the registry pull request

    const UP: &str = "darkharasho";
    const REG: &str = "axidps-plugins";
    const BRANCH: &str = "axidps-night-theme";
    const ENTRY: &str = "plugins/larvy42.night-theme.json";
    const BOT: &str = "github-actions[bot]";

    fn entry(version: &str) -> String {
        format!(
            r#"{{
  "id": "larvy42.night-theme",
  "owner": "Larvy42",
  "maintainers": [],
  "repo": "Larvy42/axidps-night-theme",
  "description": "Midnight, a theme made with the AxiDPS theme editor.",
  "icon": "palette",
  "versions": [
    {{
      "version": "{version}",
      "tag": "v{version}",
      "asset": "night-theme.zip"
    }}
  ],
  "elevated": []
}}
"#
        )
    }

    fn upstream_head(w: &World) -> String {
        w.gh.s.lock().unwrap().repos[&super::fake::key(UP, REG)].refs["main"].clone()
    }

    fn body_of(w: &World, line: &str) -> Value {
        let c = w.gh.calls().into_iter().find(|c| format!("{} {}", c.method, c.path) == line).unwrap_or_else(|| panic!("no {line}"));
        serde_json::from_slice(&c.body).unwrap()
    }

    #[test]
    fn first_publish_opens_pr() {
        let w = world();
        let up_main = upstream_head(&w);
        let (r, seen) = go(&w, &job(night(), "1.0.0", true));
        let pr = w.gh.s.lock().unwrap().pulls.first().map(|p| p.number);
        assert_eq!(r.unwrap(), Outcome::Waiting { plugin_id: PLUGIN.into(), version: "1.0.0".into(), pr });

        let fork = format!("/repos/{LOGIN}/{REG}");
        let upstream = format!("/repos/{UP}/{REG}");
        let writes: Vec<String> = w.gh.writes().into_iter().filter(|l| l.contains(REG)).collect();
        assert_eq!(writes, vec![
            format!("POST {upstream}/forks"),
            format!("POST {fork}/merge-upstream"),
            format!("POST {fork}/git/refs"),
            format!("PUT {fork}/contents/{ENTRY}"),
            format!("POST {upstream}/pulls"),
        ]);
        assert_eq!(body_of(&w, &format!("POST {upstream}/forks")), json!({"default_branch_only": true}));
        assert_eq!(body_of(&w, &format!("POST {fork}/git/refs")), json!({"ref": format!("refs/heads/{BRANCH}"), "sha": up_main}));
        let put = body_of(&w, &format!("PUT {fork}/contents/{ENTRY}"));
        assert_eq!((put["message"].as_str(), put["branch"].as_str()), (Some("Add larvy42.night-theme"), Some(BRANCH)));
        assert_eq!(body_of(&w, &format!("POST {upstream}/pulls")), json!({"title": "Add larvy42.night-theme",
            "head": format!("{LOGIN}:{BRANCH}"), "base": "main", "body": "A theme made with the AxiDPS theme editor.",
            "maintainer_can_modify": true}));

        let s = w.gh.s.lock().unwrap();
        let f = &s.repos[&super::fake::key(LOGIN, REG)];
        assert_eq!(f.parent.as_deref(), Some("darkharasho/axidps-plugins"));
        drop(s);
        let files = w.gh.files(LOGIN, REG, Some(BRANCH));
        assert_eq!(String::from_utf8(files[ENTRY].clone()).unwrap(), entry("1.0.0"));
        assert!(files.contains_key("plugins/darkharasho.dusk-theme.json"));
        // Nothing lands on upstream itself.
        assert!(!w.gh.files(UP, REG, None).contains_key(ENTRY));
        let s = w.gh.s.lock().unwrap();
        let p = &s.pulls[0];
        assert_eq!((p.head.as_str(), p.base.as_str(), p.author.as_str(), p.state.as_str()), (&*format!("{LOGIN}:{BRANCH}"), "main", LOGIN, "open"));
        drop(s);
        assert_eq!(seen.last().unwrap().pr, pr);
        assert!(seen.iter().any(|p| p.step == Step::Marketplace));
    }

    #[test]
    fn fork_is_waited_for() {
        for (pending, ok) in [(3, true), (100, false)] {
            let w = world();
            w.gh.s.lock().unwrap().fork_pending = pending;
            let slept = RefCell::new(vec![]);
            let r = run(&w.gh, w.dir.path(), &job(night(), "1.0.0", true), &mut |_| {}, &AtomicBool::new(false),
                &|d| slept.borrow_mut().push(d.as_secs()));
            if ok {
                assert_eq!(r.unwrap(), opened(&w, "1.0.0"));
                assert_eq!(*slept.borrow(), vec![2, 2, 2]);
            } else {
                let e = r.unwrap_err();
                assert!(e.contains("try again"), "{e}");
                assert_eq!(slept.borrow().iter().sum::<u64>(), 60);
                assert!(w.gh.s.lock().unwrap().pulls.is_empty());
            }
        }
    }

    #[test]
    fn cancel_while_waiting_for_fork() {
        let w = world();
        w.gh.s.lock().unwrap().fork_pending = 100;
        let cancel = AtomicBool::new(false);
        let slept = RefCell::new(0);
        let r = run(&w.gh, w.dir.path(), &job(night(), "1.0.0", true), &mut |_| {}, &cancel, &|_| {
            *slept.borrow_mut() += 1;
            if *slept.borrow() == 2 {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        assert_eq!(r.unwrap_err(), CANCELLED);
        assert_eq!(*slept.borrow(), 2);
    }

    #[test]
    fn old_fork_branches_from_upstream() {
        let w = world();
        // The player forked long ago; upstream main has moved on and catching up fails.
        w.gh.add_repo(LOGIN, REG, &[("README.md", b"# Plugins\n")]);
        w.gh.s.lock().unwrap().repos.get_mut(&super::fake::key(LOGIN, REG)).unwrap().parent = Some(super::fake::key(UP, REG));
        let new = w.gh.push(UP, REG, &[("plugins/someone.new.json", b"{}\n")]);
        w.gh.fault(Fault { method: "POST", path: "/merge-upstream", status: Some(409), apply: false, times: 1 });
        go(&w, &job(night(), "1.0.0", true)).0.unwrap();
        assert!(!w.gh.writes().iter().any(|l| l.ends_with("/forks")));
        let r = body_of(&w, &format!("POST /repos/{LOGIN}/{REG}/git/refs"));
        assert_eq!(r["sha"], new);
        let files = w.gh.files(LOGIN, REG, Some(BRANCH));
        assert!(files.contains_key("plugins/someone.new.json") && files.contains_key(ENTRY));
    }

    #[test]
    fn existing_open_pr_reused() {
        let w = world();
        let j = job(night(), "1.0.0", true);
        go(&w, &j).0.unwrap();
        w.gh.clear_calls();
        assert_eq!(go(&w, &j).0.unwrap(), opened(&w, "1.0.0"));
        assert!(!w.gh.writes().iter().any(|l| l.ends_with("/pulls")));
        // An open pull request's branch is never moved.
        assert!(!w.gh.writes().iter().any(|l| l.starts_with("PATCH ")));

        // A closed, unmerged one doesn't count: a new one is opened.
        w.gh.s.lock().unwrap().pulls[0].state = "closed".into();
        w.gh.clear_calls();
        let r = go(&w, &j).0.unwrap();
        let s = w.gh.s.lock().unwrap();
        assert_eq!(s.pulls.len(), 2);
        assert_eq!(r, Outcome::Waiting { plugin_id: PLUGIN.into(), version: "1.0.0".into(), pr: Some(s.pulls[1].number) });
    }

    #[test]
    fn pr_made_by_a_lost_answer_is_looked_up() {
        let w = world();
        w.gh.fault(Fault { method: "POST", path: "/pulls", status: Some(422), apply: true, times: 1 });
        w.gh.fault(Fault { method: "POST", path: "/git/refs", status: Some(422), apply: true, times: 1 });
        assert_eq!(go(&w, &job(night(), "1.0.0", true)).0.unwrap(), opened(&w, "1.0.0"));
    }

    #[test]
    fn listed_entry_skips_pr() {
        // Listed at the asked version: that one is out, so this run publishes the next, and
        // never says Live for the old one.
        let listed = entry("1.0.0");
        let w = world();
        w.gh.push(UP, REG, &[(ENTRY, listed.as_bytes())]);
        let r = go(&w, &job(night(), "1.0.0", true)).0.unwrap();
        assert_eq!(r, waiting("1.0.1"));
        assert!(!w.gh.lines().iter().any(|l| l.contains("/forks") || l.contains("/pulls")));

        // Listed earlier at another version: the hourly auto-list adds this one.
        let older = entry("0.9.0");
        let w = world();
        w.gh.push(UP, REG, &[(ENTRY, older.as_bytes())]);
        assert_eq!(go(&w, &job(night(), "1.0.0", true)).0.unwrap(), waiting("1.0.0"));
        assert!(!w.gh.lines().iter().any(|l| l.contains("/forks") || l.contains("/pulls")));
    }

    #[test]
    fn cut_id_taken_by_another_repo_stops() {
        let login = "abcdefghijabcdefghijabcdefghijabcdefghij";
        let id = "abcdefghijabcdefghijabcdefghijabcdefghij.night-t";
        let w = world_as(login);
        let other = format!(r#"{{"id": "{id}", "owner": "{login}", "repo": "{login}/axidps-night-tide-theme"}}"#);
        w.gh.push(UP, REG, &[(&format!("plugins/{id}.json"), other.as_bytes())]);
        let (r, seen) = go(&w, &job(night(), "1.0.0", true));
        let e = r.unwrap_err();
        assert!(e.contains("shorter id"), "{e}");
        assert_eq!(seen.last().unwrap().step, Step::Marketplace);
        assert!(!w.gh.lines().iter().any(|l| l.contains("/forks") || l.contains("/pulls")));
    }

    // ---- whoever can push to the registry: a branch on it, no fork

    const OWNER_PLUGIN: &str = "darkharasho.night-theme";

    #[test]
    fn owner_publish_opens_same_repo_pr() {
        let w = world_as(UP);
        let up_main = upstream_head(&w);
        let (r, _) = go(&w, &job(night(), "1.0.0", true));
        let pr = w.gh.s.lock().unwrap().pulls.first().map(|p| p.number);
        assert!(pr.is_some());
        assert_eq!(r.unwrap(), Outcome::Waiting { plugin_id: OWNER_PLUGIN.into(), version: "1.0.0".into(), pr });

        let upstream = format!("/repos/{UP}/{REG}");
        let entry = format!("plugins/{OWNER_PLUGIN}.json");
        let writes: Vec<String> = w.gh.writes().into_iter().filter(|l| l.contains(REG)).collect();
        assert_eq!(writes, vec![
            format!("POST {upstream}/git/refs"),
            format!("PUT {upstream}/contents/{entry}"),
            format!("POST {upstream}/pulls"),
        ]);
        assert!(!w.gh.lines().iter().any(|l| l.contains("/forks") || l.contains("merge-upstream")));
        assert_eq!(body_of(&w, &format!("POST {upstream}/git/refs")), json!({"ref": format!("refs/heads/{BRANCH}"), "sha": up_main}));
        // A same-repo pull request names only its branch.
        assert_eq!(body_of(&w, &format!("POST {upstream}/pulls"))["head"], BRANCH);
        assert!(w.gh.files(UP, REG, Some(BRANCH)).contains_key(&entry));
        assert!(!w.gh.files(UP, REG, None).contains_key(&entry), "nothing lands on main itself");
        let e: Value = serde_json::from_slice(&w.gh.files(UP, REG, Some(BRANCH))[&entry]).unwrap();
        assert_eq!((e["owner"].as_str(), e["repo"].as_str()), (Some(UP), Some(&*format!("{UP}/{REPO}"))));
        assert_eq!(w.gh.s.lock().unwrap().pulls[0].head, format!("{UP}:{BRANCH}"));

        // Pressing Publish again reuses it.
        w.gh.clear_calls();
        let (r, _) = go(&w, &job(night(), "1.0.0", true));
        assert_eq!(r.unwrap(), Outcome::Waiting { plugin_id: OWNER_PLUGIN.into(), version: "1.0.0".into(), pr });
        assert_eq!(w.gh.s.lock().unwrap().pulls.len(), 1);
        assert!(!w.gh.writes().iter().any(|l| l.ends_with("/pulls") || l.contains("/forks") || l.starts_with("PATCH ")), "{:?}", w.gh.writes());
        assert!(w.gh.lines().contains(&format!("GET {upstream}/pulls?head={UP}:{BRANCH}&state=all")), "{:?}", w.gh.lines());
    }

    #[test]
    fn collaborator_with_push_uses_the_registry() {
        let w = world();
        w.gh.s.lock().unwrap().repos.get_mut(&super::fake::key(UP, REG)).unwrap().push.push(LOGIN.to_lowercase());
        let (r, _) = go(&w, &job(night(), "1.0.0", true));
        assert_eq!(r.unwrap(), opened(&w, "1.0.0"));
        assert!(!w.gh.lines().iter().any(|l| l.contains("/forks")));
        assert!(!w.gh.s.lock().unwrap().repos.contains_key(&super::fake::key(LOGIN, REG)));
        assert_eq!(w.gh.s.lock().unwrap().pulls[0].head, format!("{UP}:{BRANCH}"));
        assert_eq!(String::from_utf8(w.gh.files(UP, REG, Some(BRANCH))[ENTRY].clone()).unwrap(), entry("1.0.0"));
    }

    #[test]
    fn registry_itself_is_never_called_a_foreign_repo() {
        // GitHub didn't say the owner can push (no `permissions`), but the login is the registry's.
        let w = world_as(UP);
        w.gh.s.lock().unwrap().no_permissions = true;
        let e = go(&w, &job(night(), "1.0.0", true)).0;
        assert!(e.is_ok(), "{e:?}");
        assert!(!w.gh.lines().iter().any(|l| l.contains("/forks")));
    }

    #[test]
    fn branch_gone_under_open_pr_is_made_again() {
        let w = world();
        let j = job(night(), "1.0.0", true);
        go(&w, &j).0.unwrap();
        // The pull request's branch was deleted on the fork; the pull request is still open.
        w.gh.s.lock().unwrap().repos.get_mut(&super::fake::key(LOGIN, REG)).unwrap().refs.remove(BRANCH);
        let mut t = night();
        t["label"] = json!("Midnight blue");
        w.gh.clear_calls();
        assert_eq!(go(&w, &job(t.clone(), "1.0.0", true)).0.unwrap(), opened(&w, "1.0.0"));
        let fork = format!("/repos/{LOGIN}/{REG}");
        assert!(w.gh.writes().contains(&format!("POST {fork}/git/refs")), "{:?}", w.gh.writes());
        assert!(w.gh.files(LOGIN, REG, Some(BRANCH)).contains_key(ENTRY));

        // It can't be made again: plain words, not a GitHub status.
        w.gh.s.lock().unwrap().repos.get_mut(&super::fake::key(LOGIN, REG)).unwrap().refs.remove(BRANCH);
        w.gh.fault(Fault { method: "POST", path: "/git/refs", status: Some(403), apply: false, times: 5 });
        t["label"] = json!("Midnight green");
        let e = go(&w, &job(t, "1.0.0", true)).0.unwrap_err();
        assert_eq!(e, "AxiDPS couldn't update the Marketplace request. Publish again.");
    }

    #[test]
    fn upstream_entry_unreadable_in_plain_words() {
        let w = world();
        w.gh.fault(Fault { method: "GET", path: "/contents/plugins/", status: Some(403), apply: false, times: 1 });
        let e = go(&w, &job(night(), "1.0.0", true)).0.unwrap_err();
        assert_eq!(e, "AxiDPS couldn't read the Marketplace list.");
    }

    // ---- the host decides the version: never one that's out already

    const MADE: &str = "Made with the AxiDPS theme editor.";

    fn upload_label(seen: &[Progress]) -> Option<String> {
        seen.iter().find(|p| p.step == Step::Upload).and_then(|p| p.version.clone())
    }

    #[test]
    fn imported_official_theme_gets_the_next_version() {
        // The registry owner imports their own listed theme and publishes it: v1.0.0 is listed,
        // with other bytes.
        for body in ["The first version.", MADE] {
            let w = world_as(UP);
            let manifest = format!(r#"{{"id": "{OWNER_PLUGIN}", "version": "1.0.0"}}"#);
            w.gh.add_repo(UP, REPO, &[("axidps-plugin.json", manifest.as_bytes()), ("themes/night.json", b"{}")]);
            w.gh.add_release(UP, REPO, "v1.0.0", UP, body, Some(("night-theme.zip", b"official zip")));
            let listed = format!(r#"{{"id": "{OWNER_PLUGIN}", "owner": "{UP}", "repo": "{UP}/{REPO}", "versions": [{{"version": "1.0.0", "tag": "v1.0.0", "asset": "night-theme.zip"}}]}}"#);
            w.gh.push(UP, REG, &[(&format!("plugins/{OWNER_PLUGIN}.json"), listed.as_bytes())]);
            let old_tag = w.gh.s.lock().unwrap().repos[&super::fake::key(UP, REPO)].tags["v1.0.0"].clone();

            let (r, seen) = go(&w, &job(night(), "1.0.0", true));
            // Listed at 1.0.0 already: the hourly auto-list adds 1.0.1. Never "Live" for the old one.
            assert_eq!(r.unwrap(), Outcome::Waiting { plugin_id: OWNER_PLUGIN.into(), version: "1.0.1".into(), pr: None });
            assert_eq!(upload_label(&seen).as_deref(), Some("1.0.1"));
            let writes = w.gh.writes();
            assert!(!writes.iter().any(|l| l.starts_with("DELETE ") || l.starts_with("PATCH ")), "{writes:?}");
            let s = w.gh.s.lock().unwrap();
            let old = s.releases.iter().find(|r| r.tag == "v1.0.0").unwrap();
            assert_eq!(old.assets[0].bytes, b"official zip");
            assert_eq!(s.repos[&super::fake::key(UP, REPO)].tags["v1.0.0"], old_tag);
            let new = s.releases.iter().find(|r| r.tag == "v1.0.1").unwrap();
            assert_eq!(new.assets.len(), 1);
            drop(s);
            let m: Value = serde_json::from_slice(&w.gh.files(UP, REPO, None)["axidps-plugin.json"]).unwrap();
            assert_eq!(m["version"], "1.0.1");
        }
    }

    fn with_releases(tags: &[(&str, &str)]) -> World {
        let w = world();
        let manifest = format!(r#"{{"id": "{PLUGIN}", "version": "1.0.0"}}"#);
        w.gh.add_repo(LOGIN, REPO, &[("axidps-plugin.json", manifest.as_bytes())]);
        for (tag, body) in tags {
            w.gh.add_release(LOGIN, REPO, tag, LOGIN, body, Some(("night-theme.zip", b"old zip")));
        }
        w
    }

    #[test]
    fn a_lower_version_is_bumped_past_the_newest() {
        let w = with_releases(&[("v1.0.0", MADE), ("v1.0.3", MADE)]);
        let (r, seen) = go(&w, &job(night(), "1.0.0", false));
        assert_eq!(r.unwrap(), waiting("1.0.4"));
        assert_eq!(upload_label(&seen).as_deref(), Some("1.0.4"));
        assert!(!w.gh.writes().iter().any(|l| l.starts_with("DELETE ") || l.starts_with("PATCH ")));

        // Numbers, not text: 1.0.10 is newer than 1.0.9.
        let w = with_releases(&[("v1.0.9", MADE), ("v1.0.10", MADE), ("notes", MADE)]);
        assert_eq!(go(&w, &job(night(), "1.0.2", false)).0.unwrap(), waiting("1.0.11"));

        // A higher version than any is kept.
        let w = with_releases(&[("v1.0.3", MADE)]);
        assert_eq!(go(&w, &job(night(), "2.0.0", false)).0.unwrap(), waiting("2.0.0"));
    }

    #[test]
    fn a_release_axidps_didnt_make_is_never_touched() {
        let w = with_releases(&[("v1.0.0", "Hand made.")]);
        let (r, _) = go(&w, &job(night(), "1.0.0", true));
        assert_eq!(r.unwrap(), opened(&w, "1.0.1"));
        assert!(!w.gh.writes().iter().any(|l| l.starts_with("DELETE ") || l.starts_with("PATCH ")), "{:?}", w.gh.writes());
        let s = w.gh.s.lock().unwrap();
        assert_eq!(s.releases.iter().find(|r| r.tag == "v1.0.0").unwrap().assets[0].bytes, b"old zip");
    }

    #[test]
    fn an_unlisted_axidps_release_is_resumed() {
        // Made by an earlier run, with a stale zip: the same number, its asset fixed.
        let w = with_releases(&[("v1.0.0", MADE)]);
        let (r, seen) = go(&w, &job(night(), "1.0.0", true));
        assert_eq!(r.unwrap(), opened(&w, "1.0.0"));
        assert_eq!(upload_label(&seen).as_deref(), Some("1.0.0"));
        let s = w.gh.s.lock().unwrap();
        assert_eq!(s.releases.len(), 1);
        assert_eq!(s.releases[0].assets[0].bytes, pack(&night(), "1.0.0").zip);
    }

    /// A registry check comment, as tools/registry/pr_check.py `comment()` writes it.
    fn check_comment(problems: &[&str], version_problems: &[&str]) -> String {
        let code = |s: &str| format!("`{}`", s.replace('`', "'"));
        let mut l = vec!["<!-- axidps-registry-check -->".to_string(), "## Registry check".into(), String::new()];
        if !problems.is_empty() {
            l.extend(["**Problems:**".to_string(), String::new()]);
            l.extend(problems.iter().map(|p| format!("- {}", code(p))));
            l.push(String::new());
        }
        l.push(format!("### {} {}", code(PLUGIN), code("1.0.0")));
        l.push(String::new());
        l.push(format!("- tree: {}", code("ab12")));
        l.push(format!("- sha256: {}", code("cd34")));
        l.extend(["- permissions: none".to_string(), "- network: none".into(), "- elevated: none".into()]);
        if !version_problems.is_empty() {
            l.push("- problems:".into());
            l.extend(version_problems.iter().map(|p| format!("  - {}", code(p))));
        }
        l.push(String::new());
        l.join("\n") + "\n"
    }

    fn opened_pr(w: &World) -> u64 {
        go(w, &job(night(), "1.0.0", true)).0.unwrap();
        w.gh.clear_calls();
        w.gh.s.lock().unwrap().pulls[0].number
    }

    #[test]
    fn check_pr_reads_problems() {
        let w = world();
        let n = opened_pr(&w);
        // Not checked yet: no comment and no finished check.
        assert_eq!(check_pr(&w.gh, w.dir.path(), n).unwrap(), PrState::Open { behind: false, checked: false, problems: vec![] });

        let body = check_comment(&["plugins/larvy42.night-theme.json: description: must be text of at most 300 characters"],
            &["release v1.0.0 wasn't published by the owner or a maintainer", "the zip has `backticks`"]);
        let forged = check_comment(&["forged"], &[]);
        {
            let mut s = w.gh.s.lock().unwrap();
            s.pulls[0].comments.push((BOT.into(), body));
            // Anyone can comment on a pull request; only the check's own comment counts.
            s.pulls[0].comments.push(("mallory".into(), forged));
        }
        w.gh.check_done(0);
        assert_eq!(check_pr(&w.gh, w.dir.path(), n).unwrap(), PrState::Open { behind: false, checked: true, problems: vec![
            "plugins/larvy42.night-theme.json: description: must be text of at most 300 characters".into(),
            "release v1.0.0 wasn't published by the owner or a maintainer".into(),
            "the zip has 'backticks'".into(),
        ] });
        assert_eq!(w.gh.writes(), Vec::<String>::new());

        // A passing check.
        w.gh.s.lock().unwrap().pulls[0].comments = vec![(BOT.into(), check_comment(&[], &[]))];
        assert_eq!(check_pr(&w.gh, w.dir.path(), n).unwrap(), PrState::Open { behind: false, checked: true, problems: vec![] });

        // The check finished but its comment is only someone else's: not checked.
        w.gh.s.lock().unwrap().pulls[0].comments = vec![("mallory".into(), check_comment(&[], &[]))];
        assert_eq!(check_pr(&w.gh, w.dir.path(), n).unwrap(), PrState::Open { behind: false, checked: false, problems: vec![] });

        // A new head commit (the comment is the old one's) is being checked again.
        w.gh.s.lock().unwrap().pulls[0].comments = vec![(BOT.into(), check_comment(&["old"], &[]))];
        w.gh.push(LOGIN, REG, &[]);
        let fork = super::fake::key(LOGIN, REG);
        {
            let mut s = w.gh.s.lock().unwrap();
            let c = s.repos[&fork].refs["main"].clone();
            s.repos.get_mut(&fork).unwrap().refs.insert(BRANCH.into(), c);
        }
        assert_eq!(check_pr(&w.gh, w.dir.path(), n).unwrap(), PrState::Open { behind: false, checked: false, problems: vec!["old".into()] });

        w.gh.s.lock().unwrap().pulls[0].merged = true;
        w.gh.s.lock().unwrap().pulls[0].state = "closed".into();
        assert_eq!(check_pr(&w.gh, w.dir.path(), n).unwrap(), PrState::Merged);
        w.gh.s.lock().unwrap().pulls[0].merged = false;
        assert_eq!(check_pr(&w.gh, w.dir.path(), n).unwrap(), PrState::Closed);
    }

    #[test]
    fn new_fork_not_ready_is_retried() {
        let w = world();
        // The fork answers 200 before its git data is there.
        w.gh.fault(Fault { method: "POST", path: "/git/refs", status: Some(409), apply: false, times: 1 });
        w.gh.fault(Fault { method: "POST", path: "/git/refs", status: Some(422), apply: false, times: 1 });
        w.gh.fault(Fault { method: "PUT", path: "/contents/plugins/", status: Some(404), apply: false, times: 1 });
        let slept = RefCell::new(vec![]);
        let r = run(&w.gh, w.dir.path(), &job(night(), "1.0.0", true), &mut |_| {}, &AtomicBool::new(false),
            &|d| slept.borrow_mut().push(d.as_secs()));
        assert_eq!(r.unwrap(), opened(&w, "1.0.0"));
        assert_eq!(*slept.borrow(), vec![2, 2, 2]);
        assert_eq!(String::from_utf8(w.gh.files(LOGIN, REG, Some(BRANCH))[ENTRY].clone()).unwrap(), entry("1.0.0"));

        // One minute in all, shared with waiting for the fork itself.
        let w = world();
        w.gh.s.lock().unwrap().fork_pending = 20;
        w.gh.fault(Fault { method: "POST", path: "/git/refs", status: Some(409), apply: false, times: 100 });
        let slept = RefCell::new(vec![]);
        let cancel = AtomicBool::new(false);
        let r = run(&w.gh, w.dir.path(), &job(night(), "1.0.0", true), &mut |_| {}, &cancel,
            &|d| slept.borrow_mut().push(d.as_secs()));
        assert!(r.unwrap_err().contains("try again"));
        assert_eq!(slept.borrow().iter().sum::<u64>(), 60);

        // Cancel is looked at between tries.
        let w = world();
        w.gh.fault(Fault { method: "POST", path: "/git/refs", status: Some(409), apply: false, times: 100 });
        let r = run(&w.gh, w.dir.path(), &job(night(), "1.0.0", true), &mut |_| {}, &cancel,
            &|_| cancel.store(true, Ordering::Relaxed));
        assert_eq!(r.unwrap_err(), CANCELLED);
    }

    #[test]
    fn stale_branch_moved_to_upstream_main() {
        // A run made the branch and the entry, then stopped before the pull request.
        let w = world();
        w.gh.fault(Fault { method: "POST", path: "/pulls", status: Some(403), apply: false, times: 1 });
        assert!(go(&w, &job(night(), "1.0.0", true)).0.is_err());
        let new = w.gh.push(UP, REG, &[("plugins/someone.new.json", b"{}\n")]);
        w.gh.clear_calls();
        assert_eq!(go(&w, &job(night(), "1.0.0", true)).0.unwrap(), opened(&w, "1.0.0"));
        let fork = format!("/repos/{LOGIN}/{REG}");
        let writes: Vec<String> = w.gh.writes().into_iter().filter(|l| l.contains(REG)).collect();
        assert_eq!(writes, vec![
            format!("PATCH {fork}/git/refs/heads/{BRANCH}"),
            format!("PUT {fork}/contents/{ENTRY}"),
            format!("POST /repos/{UP}/{REG}/pulls"),
        ]);
        assert_eq!(body_of(&w, &format!("PATCH {fork}/git/refs/heads/{BRANCH}")), json!({"sha": new, "force": true}));
        let files = w.gh.files(LOGIN, REG, Some(BRANCH));
        assert!(files.contains_key("plugins/someone.new.json") && files.contains_key(ENTRY));
    }

    #[test]
    fn description_drops_control_characters() {
        let e = Entry { login: LOGIN, plugin: PLUGIN, repo: REPO, label: "Mid\u{7}night\n\tBlue\u{1b}", version: "1.0.0",
            asset: "night-theme.zip", cut: false };
        let v: Value = serde_json::from_str(&entry_json(&e)).unwrap();
        assert_eq!(v["description"], "Midnight Blue, a theme made with the AxiDPS theme editor.");
        let long = "x".repeat(400);
        let v: Value = serde_json::from_str(&entry_json(&Entry { label: &long, ..e })).unwrap();
        assert_eq!(v["description"].as_str().unwrap().chars().count(), 300);
    }

    #[test]
    fn behind_pr_updated() {
        let w = world();
        let n = opened_pr(&w);
        w.gh.s.lock().unwrap().pulls[0].mergeable_state = "behind".into();
        w.gh.check_done(0);
        w.gh.s.lock().unwrap().pulls[0].comments.push((BOT.into(), check_comment(&[], &[])));
        let old = w.gh.pull_head(0);
        // Brought up to date: a new head commit that the check hasn't seen.
        assert_eq!(check_pr(&w.gh, w.dir.path(), n).unwrap(), PrState::Open { behind: true, checked: false, problems: vec![] });
        assert_ne!(w.gh.pull_head(0), old);
        assert_eq!(w.gh.writes(), vec![format!("PUT /repos/{UP}/{REG}/pulls/{n}/update-branch")]);
        assert!(w.gh.calls().iter().all(|c| c.token.as_deref() == Some(TOKEN)));
    }

    #[test]
    fn check_pr_signed_out() {
        let w = world();
        let n = opened_pr(&w);
        w.gh.revoke(TOKEN);
        assert_eq!(check_pr(&w.gh, w.dir.path(), n).unwrap_err(), SIGN_IN_AGAIN);
        assert!(load(w.dir.path()).is_none());
        assert_eq!(check_pr(&w.gh, w.dir.path(), n).unwrap_err(), SIGN_IN_AGAIN);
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

#[cfg(test)]
mod worker_tests {
    use super::fake::{FakeGitHub, Fault, SCRIPTED_LOGIN};
    use super::*;
    use crate::github::Resp;

    type Gate = Arc<std::sync::Mutex<Option<mpsc::Receiver<()>>>>;

    /// The worker owns its GitHub; the test keeps a handle to script faults, and a gate: the next
    /// call waits until the test lets it go.
    struct Shared(Arc<FakeGitHub>, Gate);
    impl GitHub for Shared {
        fn call(&self, m: &str, u: &str, t: Option<&str>, c: Option<&str>, b: Option<&[u8]>) -> Result<Resp, String> {
            let gate = self.1.lock().unwrap().take();
            if let Some(g) = gate {
                let _ = g.recv();
            }
            self.0.call(m, u, t, c, b)
        }
    }

    fn worker(gh: &Arc<FakeGitHub>, dir: &Path) -> (Worker, Gate) {
        let gate = Gate::default();
        (Worker::with(dir, Box::new(Shared(gh.clone(), gate.clone())), |_| {}), gate)
    }

    /// Polls until a publish call carries an outcome, at most 20 s.
    fn until_outcome(w: &Worker) -> Vec<String> {
        let mut all = vec![];
        for _ in 0..4000 {
            all.extend(w.poll());
            if args(&all, "publish").iter().any(|p| !p["outcome"].is_null()) {
                return all;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("no outcome; got {all:?}");
    }

    fn theme() -> Value {
        let mut v: Value =
            serde_json::from_str(include_str!("../../../crates/axidps-plugins/src/pack_fixture.json")).unwrap();
        v["id"] = json!("night");
        v["label"] = json!("Midnight");
        v
    }

    /// The calls' arguments for `window.axidps.<name>(...)`.
    fn args(calls: &[String], name: &str) -> Vec<Value> {
        let pre = format!("window.axidps.{name}(");
        calls.iter().filter_map(|c| c.rsplit_once(&pre)).map(|(_, a)| serde_json::from_str(&a[..a.len() - 1]).unwrap()).collect()
    }

    /// Polls until a call to `name` comes (a run ends with `github`), at most 20 s.
    fn until(w: &Worker, name: &str) -> Vec<String> {
        let mut all = vec![];
        for _ in 0..4000 {
            all.extend(w.poll());
            if !args(&all, name).is_empty() {
                return all;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("no {name} call; got {all:?}");
    }

    fn start(w: &Worker, version: &str, first: bool) {
        w.publish(&json!({"start": {"file": theme(), "version": version, "first": first}}));
    }

    #[test]
    fn fake_github_mode_first_publish_resume_and_update() {
        let gh = Arc::new(FakeGitHub::scripted());
        let dir = tempfile::tempdir().unwrap();
        let (w, _) = worker(&gh, dir.path());
        w.github(&json!("status"));
        assert_eq!(args(&w.poll(), "github"), vec![Value::Null]);

        // First publish: sign in with the code, the four steps, waiting on the pull request.
        start(&w, "1.0.0", true);
        let calls = until(&w, "github");
        let p = args(&calls, "publish");
        assert_eq!(p[0]["step"], "signIn");
        assert_eq!(p[0]["code"], json!({"user": "WDJB-MJHT", "url": "https://github.com/login/device"}));
        let steps: Vec<_> = p.iter().map(|x| x["step"].as_str().unwrap().to_string()).collect();
        assert_eq!(steps, ["signIn", "repo", "upload", "marketplace", "waiting", "waiting"]);
        let last = p.last().unwrap();
        assert_eq!(last["done"], json!(["signIn", "repo", "upload", "marketplace"]));
        let pr = gh.s.lock().unwrap().pulls[0].number;
        assert_eq!(last["outcome"], json!({"plugin": "playerone.night-theme", "version": "1.0.0", "pr": pr, "listed": false}));
        assert_eq!(args(&calls, "github"), vec![json!({"login": SCRIPTED_LOGIN})]);
        assert!(calls.iter().all(|c| !c.contains("gho_")), "a token reached the page");

        // The Marketplace looks at its pull request.
        w.publish(&json!({"check": {"plugin": "playerone.night-theme", "pr": pr}}));
        let c = args(&until(&w, "publishCheck"), "publishCheck");
        assert_eq!(c[0], json!({"plugin": "playerone.night-theme", "state": "open", "checked": false, "problems": []}));

        // An update that fails on the upload says why; trying again carries on.
        gh.fault(Fault { method: "POST", path: "/assets", status: Some(500), apply: false, times: 3 });
        start(&w, "1.0.1", false);
        let p = args(&until(&w, "github"), "publish");
        let last = p.last().unwrap();
        assert_eq!((last["step"].as_str(), last["outcome"].is_null()), (Some("upload"), true));
        assert!(last["error"].as_str().unwrap().contains("GitHub"), "{last}");
        start(&w, "1.0.1", false);
        let p = args(&until(&w, "github"), "publish");
        assert_eq!(p.last().unwrap()["outcome"], json!({"plugin": "playerone.night-theme", "version": "1.0.1", "pr": null, "listed": false}));
        assert_eq!(p.last().unwrap()["done"], json!(["signIn", "repo", "upload"]));

        // Sign out deletes the token file.
        w.github(&json!("signout"));
        assert_eq!(args(&w.poll(), "github"), vec![Value::Null]);
        assert!(!dir.path().join("github.json").exists());
    }

    #[test]
    fn bad_starts_and_checks_are_dropped() {
        assert!(job_of(&json!({"file": theme(), "version": "1.0"})).is_none());
        assert!(job_of(&json!({"file": theme(), "version": "1.0.0-rc.1"})).is_none());
        assert!(job_of(&json!({"file": {"label": "x"}, "version": "1.0.0"})).is_none());
        let j = job_of(&json!({"file": theme(), "version": "1.2.3"})).unwrap();
        assert_eq!((j.version.as_str(), j.first), ("1.2.3", false));
        let gh = Arc::new(FakeGitHub::scripted());
        let dir = tempfile::tempdir().unwrap();
        let (w, _) = worker(&gh, dir.path());
        w.publish(&json!({"check": {"plugin": "bad id!", "pr": 1}}));
        std::thread::sleep(Duration::from_millis(50));
        assert!(w.poll().is_empty());
        // A start that can't run is still answered.
        w.publish(&json!({"start": {"file": theme(), "version": "x"}}));
        let p = args(&w.poll(), "publish");
        assert_eq!(p, vec![json!({"theme": "night", "step": "signIn", "done": [], "code": null, "error": UNREADABLE, "outcome": null, "version": null})]);
        assert!(gh.calls().is_empty());
        assert_eq!(args(&[start_refused(&json!({"file": theme()}), NO_SETTINGS)], "publish")[0]["error"], NO_SETTINGS);
    }

    #[test]
    fn a_start_after_cancel_runs_next_and_one_while_running_is_answered() {
        let gh = Arc::new(FakeGitHub::scripted());
        let dir = tempfile::tempdir().unwrap();
        github::store(&dir.path().join(""), &github::Saved { token: "gho_fake_player".into(), login: SCRIPTED_LOGIN.into() }).unwrap();
        let (w, gate) = worker(&gh, dir.path());
        let (open, wait) = mpsc::channel();
        *gate.lock().unwrap() = Some(wait);

        // The first run is held on its first request; Cancel, then Publish again at once.
        start(&w, "1.0.0", true);
        w.publish(&json!("cancel"));
        start(&w, "1.0.0", true);
        // (The held run may have said "repo" already; it can't have said more.)
        let errors = |calls: &[String]| args(calls, "publish").into_iter().filter(|p| !p["error"].is_null()).collect::<Vec<_>>();
        assert!(errors(&w.poll()).is_empty(), "the start after a cancel waits its turn");
        // A third press while that one goes is told, not dropped.
        start(&w, "1.0.0", true);
        let e = errors(&w.poll());
        assert_eq!(e.len(), 1);
        assert_eq!(e[0]["error"], STILL_RUNNING);

        // Let the held request go: the stopped run ends quietly, then the queued one finishes.
        open.send(()).unwrap();
        let calls = until_outcome(&w);
        let p = args(&calls, "publish");
        assert!(p.iter().all(|x| x["error"].is_null()), "{p:?}");
        assert_eq!(p.iter().filter(|x| !x["outcome"].is_null()).count(), 1);
        assert_eq!(p.last().unwrap()["outcome"]["version"], "1.0.0");
        // The stopped run wrote nothing: one repo, one release.
        assert_eq!(gh.s.lock().unwrap().releases.len(), 1);
    }
}
