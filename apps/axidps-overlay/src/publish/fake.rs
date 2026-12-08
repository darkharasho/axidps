//! An in-memory GitHub for the publish tests: users and their tokens, repos with branches over
//! commits, releases with assets, forks, refs and pull requests. It answers only the endpoints
//! publishing uses (anything else is a 404), records every call, and lets only a repo's owner
//! write to it, so "the release author is the player" is checked, not assumed.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;

use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::github::{GitHub, Resp};

pub type Files = BTreeMap<String, Vec<u8>>;

pub const SCRIPTED_LOGIN: &str = "PlayerOne";

#[derive(Clone, Debug)]
pub struct Call {
    pub method: String,
    /// Host-less path, with `?query` when there is one.
    pub path: String,
    pub host: String,
    pub token: Option<String>,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

pub struct Repo {
    pub owner: String,
    pub name: String,
    pub default_branch: String,
    pub refs: BTreeMap<String, String>,
    /// tag name → commit sha
    pub tags: BTreeMap<String, String>,
    /// `owner/name` (lowercased) of the repo this is a fork of.
    pub parent: Option<String>,
    /// Other logins that may push to it (collaborators), lowercased.
    pub push: Vec<String>,
}

pub struct Asset {
    pub id: u64,
    pub name: String,
    pub bytes: Vec<u8>,
    pub content_type: String,
}

pub struct Release {
    pub repo: String,
    pub id: u64,
    pub tag: String,
    pub name: String,
    pub author: String,
    pub draft: bool,
    pub prerelease: bool,
    pub target: String,
    pub body: String,
    pub assets: Vec<Asset>,
}

pub struct Pull {
    pub repo: String,
    pub number: u64,
    pub head: String,
    pub base: String,
    pub title: String,
    pub body: String,
    pub author: String,
    pub state: String,
    pub merged: bool,
    pub mergeable_state: String,
    /// (author login, body)
    pub comments: Vec<(String, String)>,
}

/// One scripted misbehaviour: the next `times` calls whose method matches and whose path
/// contains `path` answer `status` (None: a network error). With `apply`, the request is
/// carried out first and only its answer is lost.
pub struct Fault {
    pub method: &'static str,
    pub path: &'static str,
    pub status: Option<u16>,
    pub apply: bool,
    pub times: u32,
}

#[derive(Default)]
pub struct State {
    /// token → login
    pub users: BTreeMap<String, String>,
    /// The token the device flow hands out, after `device_pending` "not yet" answers.
    pub device: Option<String>,
    pub device_pending: u32,
    /// Keyed by lowercased `owner/name`.
    pub repos: BTreeMap<String, Repo>,
    pub commits: BTreeMap<String, Files>,
    pub releases: Vec<Release>,
    pub pulls: Vec<Pull>,
    pub calls: Vec<Call>,
    pub faults: Vec<Fault>,
    /// Answer release assets without their `digest` (as older releases do).
    pub no_digest: bool,
    /// Answer repos without `permissions` (as GitHub does for some tokens).
    pub no_permissions: bool,
    /// GitHub makes forks in the background: this many GETs of a fork answer 404 first.
    pub fork_pending: u32,
    /// commit sha → the registry `check` run's status ("queued", "in_progress", "completed").
    pub checks: BTreeMap<String, String>,
    next: u64,
}

#[derive(Default)]
pub struct FakeGitHub {
    pub s: Mutex<State>,
}

pub fn key(owner: &str, name: &str) -> String {
    format!("{owner}/{name}").to_lowercase()
}

pub fn blob_sha(b: &[u8]) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    b.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn resp(status: u16, v: Value) -> Resp {
    Resp { status, body: if v.is_null() { vec![] } else { v.to_string().into_bytes() }, retry_after: None }
}

fn not_found() -> Resp {
    resp(404, json!({"message": "Not Found"}))
}

impl FakeGitHub {
    pub fn new() -> FakeGitHub {
        FakeGitHub::default()
    }

    /// The debug host's `AXIDPS_FAKE_GITHUB=1` world: one player, PlayerOne, who signs in after
    /// two "not yet" answers, and the Marketplace list with one theme in it.
    pub fn scripted() -> FakeGitHub {
        let gh = FakeGitHub::new();
        gh.user(SCRIPTED_LOGIN, "gho_fake_player");
        gh.user("darkharasho", "gho_fake_registry");
        gh.add_repo("darkharasho", "axidps-plugins", &[("README.md", b"# Plugins\n"), ("plugins/darkharasho.dusk-theme.json", b"{}\n")]);
        let mut s = gh.s.lock().unwrap();
        s.device = Some("gho_fake_player".into());
        s.device_pending = 2;
        drop(s);
        gh
    }

    pub fn user(&self, login: &str, token: &str) {
        self.s.lock().unwrap().users.insert(token.into(), login.into());
    }

    pub fn revoke(&self, token: &str) {
        self.s.lock().unwrap().users.remove(token);
    }

    /// A repo whose default branch holds `files` (no files: an empty repo, no branch yet).
    pub fn add_repo(&self, owner: &str, name: &str, files: &[(&str, &[u8])]) {
        let mut s = self.s.lock().unwrap();
        let mut refs = BTreeMap::new();
        if !files.is_empty() {
            let f: Files = files.iter().map(|(p, b)| (p.to_string(), b.to_vec())).collect();
            let sha = s.commit(f);
            refs.insert("main".to_string(), sha);
        }
        let r = Repo { owner: owner.into(), name: name.into(), default_branch: "main".into(), refs, tags: BTreeMap::new(), parent: None, push: vec![] };
        s.repos.insert(key(owner, name), r);
    }

    /// A published release `tag` at the default branch's head, by `author`, with `body` and
    /// (when given) one asset.
    pub fn add_release(&self, owner: &str, name: &str, tag: &str, author: &str, body: &str, asset: Option<(&str, &[u8])>) {
        let mut s = self.s.lock().unwrap();
        let k = key(owner, name);
        let head = s.repos[&k].refs.get("main").cloned().unwrap_or_default();
        s.repos.get_mut(&k).unwrap().tags.insert(tag.into(), head);
        let id = s.id();
        let assets = asset.map(|(n, b)| {
            let aid = s.id();
            vec![Asset { id: aid, name: n.into(), bytes: b.to_vec(), content_type: "application/zip".into() }]
        }).unwrap_or_default();
        s.releases.push(Release { repo: k, id, tag: tag.into(), name: tag.into(), author: author.into(), draft: false,
            prerelease: false, target: "main".into(), body: body.into(), assets });
    }

    /// A new commit on a repo's default branch: its files plus `files`.
    pub fn push(&self, owner: &str, name: &str, files: &[(&str, &[u8])]) -> String {
        let mut s = self.s.lock().unwrap();
        let k = key(owner, name);
        let mut f = s.files(&k, None);
        f.extend(files.iter().map(|(p, b)| (p.to_string(), b.to_vec())));
        let sha = s.commit(f);
        let b = s.repos[&k].default_branch.clone();
        s.repos.get_mut(&k).unwrap().refs.insert(b, sha.clone());
        sha
    }

    /// The head commit of pull request `i` (its branch on the author's fork).
    pub fn pull_head(&self, i: usize) -> String {
        self.s.lock().unwrap().pull_head(i).unwrap_or_default()
    }

    /// The registry check finished on pull request `i`'s head commit.
    pub fn check_done(&self, i: usize) {
        let sha = self.pull_head(i);
        self.s.lock().unwrap().checks.insert(sha, "completed".into());
    }

    pub fn fault(&self, f: Fault) {
        self.s.lock().unwrap().faults.push(f);
    }

    pub fn calls(&self) -> Vec<Call> {
        self.s.lock().unwrap().calls.clone()
    }

    /// Every call as `METHOD path`.
    pub fn lines(&self) -> Vec<String> {
        self.calls().iter().map(|c| format!("{} {}", c.method, c.path)).collect()
    }

    /// Calls that change something (anything but GET), as `METHOD path`.
    pub fn writes(&self) -> Vec<String> {
        self.calls().iter().filter(|c| c.method != "GET").map(|c| format!("{} {}", c.method, c.path)).collect()
    }

    pub fn clear_calls(&self) {
        self.s.lock().unwrap().calls.clear();
    }

    /// The files on a repo's branch (its default branch when `branch` is None).
    pub fn files(&self, owner: &str, name: &str, branch: Option<&str>) -> Files {
        let s = self.s.lock().unwrap();
        s.files(&key(owner, name), branch)
    }
}

impl State {
    fn commit(&mut self, f: Files) -> String {
        self.next += 1;
        let sha = format!("c{:039}", self.next);
        self.commits.insert(sha.clone(), f);
        sha
    }

    fn id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    fn files(&self, repo: &str, branch: Option<&str>) -> Files {
        let Some(r) = self.repos.get(repo) else { return Files::new() };
        let b = branch.unwrap_or(&r.default_branch);
        r.refs.get(b).and_then(|sha| self.commits.get(sha)).cloned().unwrap_or_default()
    }

    fn can_push(&self, k: &str, who: Option<&str>) -> bool {
        let r = &self.repos[k];
        who.is_some_and(|w| w.eq_ignore_ascii_case(&r.owner) || r.push.contains(&w.to_lowercase()))
    }

    fn repo_json(&self, k: &str, who: Option<&str>) -> Value {
        let r = &self.repos[k];
        let mut v = json!({"name": r.name, "full_name": format!("{}/{}", r.owner, r.name),
            "owner": {"login": r.owner}, "default_branch": r.default_branch, "private": false,
            "fork": r.parent.is_some()});
        if let Some(p) = &r.parent {
            let p = &self.repos[p];
            v["parent"] = json!({"full_name": format!("{}/{}", p.owner, p.name)});
        }
        if let Some(w) = who.filter(|_| !self.no_permissions) {
            let admin = w.eq_ignore_ascii_case(&r.owner);
            v["permissions"] = json!({"admin": admin, "push": self.can_push(k, who), "pull": true});
        }
        v
    }

    fn release_json(&self, i: usize) -> Value {
        let r = &self.releases[i];
        let assets: Vec<Value> = r.assets.iter().map(|a| {
            let mut v = json!({"id": a.id, "name": a.name, "size": a.bytes.len()});
            if !self.no_digest {
                v["digest"] = json!(format!("sha256:{:x}", Sha256::digest(&a.bytes)));
            }
            v
        }).collect();
        json!({"id": r.id, "tag_name": r.tag, "name": r.name, "draft": r.draft, "prerelease": r.prerelease,
            "target_commitish": r.target, "body": r.body, "author": {"login": r.author}, "assets": assets,
            "upload_url": format!("https://uploads.github.com/repos/{}/releases/{}/assets{{?name,label}}", r.repo, r.id)})
    }

    /// (fork key, branch) of a pull request's head `owner:branch`.
    fn pull_branch(&self, i: usize) -> (String, String) {
        let p = &self.pulls[i];
        let (owner, branch) = p.head.split_once(':').unwrap_or(("", ""));
        let name = &self.repos[&p.repo].name;
        (key(owner, name), branch.to_string())
    }

    fn pull_head(&self, i: usize) -> Option<String> {
        let (fk, b) = self.pull_branch(i);
        self.repos.get(&fk)?.refs.get(&b).cloned()
    }

    fn pull_json(&self, i: usize) -> Value {
        let p = &self.pulls[i];
        json!({"number": p.number, "state": p.state, "merged": p.merged,
            "merged_at": if p.merged { json!("2026-12-08T00:00:00Z") } else { Value::Null },
            "mergeable_state": p.mergeable_state, "title": p.title, "body": p.body,
            "user": {"login": p.author}, "head": {"label": p.head, "sha": self.pull_head(i)}, "base": {"ref": p.base}})
    }

    fn route(&mut self, method: &str, host: &str, segs: &[&str], query: &BTreeMap<String, String>, who: Option<&str>, body: &[u8]) -> Resp {
        let j: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        let s = |k: &str| j.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        if host == "github.com" {
            return match (method, segs) {
                ("POST", ["login", "device", "code"]) => resp(200, json!({"user_code": "WDJB-MJHT",
                    "verification_uri": "https://github.com/login/device", "device_code": "dev-1",
                    "interval": 5, "expires_in": 900})),
                ("POST", ["login", "oauth", "access_token"]) => {
                    if self.device_pending > 0 {
                        self.device_pending -= 1;
                        resp(200, json!({"error": "authorization_pending"}))
                    } else if let Some(t) = &self.device {
                        resp(200, json!({"access_token": t, "token_type": "bearer"}))
                    } else {
                        resp(200, json!({"error": "access_denied"}))
                    }
                }
                _ => not_found(),
            };
        }
        if host == "uploads.github.com" {
            // POST /repos/{o}/{r}/releases/{id}/assets?name=
            let ("POST", ["repos", o, r, "releases", id, "assets"]) = (method, segs) else { return not_found() };
            let k = key(o, r);
            if !self.repos.contains_key(&k) || !self.can_push(&k, who) {
                return resp(403, json!({"message": "Forbidden"}));
            }
            let Some(i) = self.releases.iter().position(|x| x.repo == k && x.id.to_string() == *id) else { return not_found() };
            let name = query.get("name").cloned().unwrap_or_default();
            if self.releases[i].assets.iter().any(|a| a.name == name) {
                return resp(422, json!({"message": "Validation Failed", "errors": [{"code": "already_exists"}]}));
            }
            let aid = self.id();
            let a = Asset { id: aid, name: name.clone(), bytes: body.to_vec(), content_type: String::new() };
            self.releases[i].assets.push(a);
            return resp(201, json!({"id": aid, "name": name, "size": body.len()}));
        }

        // api.github.com
        if let ("GET", ["user"]) = (method, segs) {
            return match who {
                Some(l) => resp(200, json!({"login": l})),
                None => resp(401, json!({"message": "Requires authentication"})),
            };
        }
        if let ("POST", ["user", "repos"]) = (method, segs) {
            let Some(l) = who else { return resp(401, json!({})) };
            let name = s("name");
            let k = key(l, &name);
            if self.repos.contains_key(&k) {
                return resp(422, json!({"message": "Repository creation failed.", "errors": [{"message": "name already exists on this account"}]}));
            }
            let r = Repo { owner: l.into(), name, default_branch: "main".into(), refs: BTreeMap::new(), tags: BTreeMap::new(), parent: None, push: vec![] };
            self.repos.insert(k.clone(), r);
            return resp(201, self.repo_json(&k, who));
        }
        let ["repos", o, r, rest @ ..] = segs else { return not_found() };
        let k = key(o, r);
        if !self.repos.contains_key(&k) {
            return not_found();
        }
        if method == "GET" && rest.is_empty() && self.repos[&k].parent.is_some() && self.fork_pending > 0 {
            self.fork_pending -= 1;
            return not_found();
        }
        let owner = self.can_push(&k, who);
        if method != "GET" && who.is_none() {
            return resp(401, json!({"message": "Requires authentication"}));
        }
        // Writes to someone else's repo: only forks and pull requests are open to everyone, and
        // a pull request's author may bring its branch up to date.
        let open = match (method, rest) {
            ("POST", ["forks"]) | ("POST", ["pulls"]) => true,
            ("PUT", ["pulls", n, "update-branch"]) => {
                self.pulls.iter().any(|p| p.repo == k && p.number.to_string() == *n && Some(p.author.as_str()) == who)
            }
            _ => false,
        };
        if method != "GET" && !owner && !open {
            return resp(403, json!({"message": "Resource not accessible by integration"}));
        }
        match (method, rest) {
            ("GET", []) => resp(200, self.repo_json(&k, who)),
            ("GET", ["contents", path @ ..]) => {
                let path = path.join("/");
                let files = self.files(&k, query.get("ref").map(String::as_str));
                if files.is_empty() {
                    return resp(404, json!({"message": "This repository is empty."}));
                }
                if let Some(b) = files.get(&path) {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(b);
                    // GitHub wraps the base64 at 60 characters.
                    let wrapped: Vec<String> = b64.as_bytes().chunks(60).map(|c| String::from_utf8_lossy(c).into_owned()).collect();
                    return resp(200, json!({"type": "file", "path": path, "sha": blob_sha(b),
                        "size": b.len(), "encoding": "base64", "content": wrapped.join("\n") + "\n"}));
                }
                let pre = if path.is_empty() { String::new() } else { format!("{path}/") };
                let mut names: Vec<String> = files.keys().filter_map(|f| f.strip_prefix(&pre))
                    .map(|f| f.split('/').next().unwrap_or("").to_string()).collect();
                names.dedup();
                if names.is_empty() {
                    return not_found();
                }
                resp(200, Value::Array(names.into_iter().map(|n| json!({"name": n})).collect()))
            }
            ("PUT", ["contents", path @ ..]) => {
                let path = path.join("/");
                let default = self.repos[&k].default_branch.clone();
                let branch = j.get("branch").and_then(Value::as_str).unwrap_or(&default).to_string();
                let had_branch = self.repos[&k].refs.contains_key(&branch);
                if !had_branch && !self.repos[&k].refs.is_empty() {
                    return resp(404, json!({"message": "Branch not found"}));
                }
                let mut files = self.files(&k, Some(&branch));
                let sent_sha = j.get("sha").and_then(Value::as_str);
                match (files.get(&path), sent_sha) {
                    (Some(_), None) => return resp(422, json!({"message": "\"sha\" wasn't supplied."})),
                    (Some(b), Some(x)) if blob_sha(b) != x => return resp(409, json!({"message": "does not match"})),
                    (None, Some(_)) => return resp(409, json!({"message": "does not match"})),
                    _ => {}
                }
                let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(s("content")) else {
                    return resp(422, json!({"message": "content is not valid Base64"}));
                };
                let created = !files.contains_key(&path);
                let sha = blob_sha(&bytes);
                files.insert(path.clone(), bytes);
                let c = self.commit(files);
                self.repos.get_mut(&k).unwrap().refs.insert(branch, c.clone());
                resp(if created { 201 } else { 200 }, json!({"content": {"path": path, "sha": sha}, "commit": {"sha": c}}))
            }
            ("GET", ["releases"]) => {
                // Newest first, as GitHub lists them; drafts are left out (only their author sees them).
                let list: Vec<Value> = (0..self.releases.len()).rev()
                    .filter(|&i| self.releases[i].repo == k && !self.releases[i].draft)
                    .map(|i| self.release_json(i)).collect();
                resp(200, Value::Array(list))
            }
            ("GET", ["releases", "tags", tag]) => match self.releases.iter().position(|x| x.repo == k && x.tag == *tag && !x.draft) {
                Some(i) => resp(200, self.release_json(i)),
                None => not_found(),
            },
            ("POST", ["releases"]) => {
                let tag = s("tag_name");
                if self.releases.iter().any(|x| x.repo == k && x.tag == tag) {
                    return resp(422, json!({"message": "Validation Failed", "errors": [{"resource": "Release", "code": "already_exists", "field": "tag_name"}]}));
                }
                if self.repos[&k].refs.is_empty() {
                    return resp(422, json!({"message": "Repository is empty."}));
                }
                // Publishing a release makes its tag at the target branch's head.
                let target = j.get("target_commitish").and_then(Value::as_str).unwrap_or("main").to_string();
                let Some(head) = self.repos[&k].refs.get(&target).cloned() else {
                    return resp(422, json!({"message": "target_commitish is invalid"}));
                };
                self.repos.get_mut(&k).unwrap().tags.entry(tag.clone()).or_insert(head);
                let id = self.id();
                self.releases.push(Release { repo: k.clone(), id, tag, name: s("name"), author: who.unwrap().into(),
                    draft: j["draft"].as_bool().unwrap_or(false), prerelease: j["prerelease"].as_bool().unwrap_or(false),
                    target: s("target_commitish"), body: s("body"), assets: vec![] });
                resp(201, self.release_json(self.releases.len() - 1))
            }
            ("GET", ["releases", id, "assets"]) => match self.releases.iter().position(|x| x.repo == k && x.id.to_string() == *id) {
                Some(i) => resp(200, self.release_json(i)["assets"].clone()),
                None => not_found(),
            },
            ("DELETE", ["releases", "assets", id]) => {
                for rel in self.releases.iter_mut().filter(|x| x.repo == k) {
                    if let Some(i) = rel.assets.iter().position(|a| a.id.to_string() == *id) {
                        rel.assets.remove(i);
                        return resp(204, Value::Null);
                    }
                }
                not_found()
            }
            ("POST", ["forks"]) => {
                let l = who.unwrap().to_string();
                let fk = key(&l, r);
                if !self.repos.contains_key(&fk) {
                    let up = &self.repos[&k];
                    let refs = up.refs.iter().filter(|(b, _)| **b == up.default_branch).map(|(b, s)| (b.clone(), s.clone())).collect();
                    let f = Repo { owner: l, name: up.name.clone(), default_branch: up.default_branch.clone(), refs, tags: BTreeMap::new(), parent: Some(k.clone()), push: vec![] };
                    self.repos.insert(fk.clone(), f);
                }
                resp(202, self.repo_json(&fk, who))
            }
            ("GET", ["git", "ref", kind @ ("heads" | "tags"), name @ ..]) => {
                let r = &self.repos[&k];
                let map = if *kind == "heads" { &r.refs } else { &r.tags };
                match map.get(&name.join("/")) {
                    Some(sha) => resp(200, json!({"ref": format!("refs/{kind}/{}", name.join("/")), "object": {"sha": sha, "type": "commit"}})),
                    None => not_found(),
                }
            }
            ("PATCH", ["git", "refs", kind @ ("heads" | "tags"), name @ ..]) => {
                let name = name.join("/");
                let heads = *kind == "heads";
                let sha = s("sha");
                if !self.commits.contains_key(&sha) {
                    return resp(422, json!({"message": "Object does not exist"}));
                }
                if !j["force"].as_bool().unwrap_or(false) {
                    return resp(422, json!({"message": "Update is not a fast forward"}));
                }
                let r = self.repos.get_mut(&k).unwrap();
                match if heads { r.refs.get_mut(&name) } else { r.tags.get_mut(&name) } {
                    Some(t) => {
                        *t = sha.clone();
                        resp(200, json!({"ref": format!("refs/{kind}/{name}"), "object": {"sha": sha}}))
                    }
                    None => resp(422, json!({"message": "Reference does not exist"})),
                }
            }
            ("POST", ["git", "refs"]) => {
                let name = s("ref");
                let Some(b) = name.strip_prefix("refs/heads/") else { return resp(422, json!({"message": "Reference name is invalid"})) };
                let sha = s("sha");
                if !self.commits.contains_key(&sha) {
                    return resp(422, json!({"message": "Object does not exist"}));
                }
                if self.repos[&k].refs.contains_key(b) {
                    return resp(422, json!({"message": "Reference already exists"}));
                }
                self.repos.get_mut(&k).unwrap().refs.insert(b.to_string(), sha.clone());
                resp(201, json!({"ref": name, "object": {"sha": sha}}))
            }
            ("POST", ["merge-upstream"]) => {
                let b = s("branch");
                let Some(p) = self.repos[&k].parent.clone() else { return resp(422, json!({"message": "not a fork"})) };
                let Some(up) = self.repos[&p].refs.get(&b).cloned() else { return resp(422, json!({"message": "no branch"})) };
                self.repos.get_mut(&k).unwrap().refs.insert(b.clone(), up);
                resp(200, json!({"message": "Successfully fetched and fast-forwarded from upstream", "merge_type": "fast-forward"}))
            }
            ("GET", ["pulls"]) => {
                let state = query.get("state").map(String::as_str).unwrap_or("open");
                let head = query.get("head");
                let list: Vec<Value> = (0..self.pulls.len())
                    .filter(|&i| {
                        let p = &self.pulls[i];
                        p.repo == k && (state == "all" || p.state == state) && head.is_none_or(|h| h.eq_ignore_ascii_case(&p.head))
                    })
                    .map(|i| self.pull_json(i))
                    .collect();
                resp(200, Value::Array(list))
            }
            ("POST", ["pulls"]) => {
                // A same-repo pull request names only the branch; GitHub labels it `owner:branch`.
                let head = s("head");
                let head = if head.contains(':') { head } else { format!("{}:{head}", self.repos[&k].owner) };
                if self.pulls.iter().any(|p| p.repo == k && p.state == "open" && p.head.eq_ignore_ascii_case(&head)) {
                    return resp(422, json!({"message": "Validation Failed", "errors": [{"message": format!("A pull request already exists for {head}.")}]}));
                }
                let number = self.id();
                self.pulls.push(Pull { repo: k.clone(), number, head, base: s("base"), title: s("title"), body: s("body"),
                    author: who.unwrap().into(), state: "open".into(), merged: false, mergeable_state: "clean".into(), comments: vec![] });
                resp(201, self.pull_json(self.pulls.len() - 1))
            }
            ("GET", ["pulls", n]) => match self.pulls.iter().position(|p| p.repo == k && p.number.to_string() == *n) {
                Some(i) => resp(200, self.pull_json(i)),
                None => not_found(),
            },
            ("PUT", ["pulls", n, "update-branch"]) => match self.pulls.iter().position(|p| p.repo == k && p.number.to_string() == *n) {
                Some(i) => {
                    // Merges main into the branch: a new head commit.
                    self.pulls[i].mergeable_state = "clean".into();
                    let (fk, b) = self.pull_branch(i);
                    let mut files = self.files(&k, None);
                    files.extend(self.files(&fk, Some(&b)));
                    let c = self.commit(files);
                    if let Some(f) = self.repos.get_mut(&fk) {
                        f.refs.insert(b, c);
                    }
                    resp(202, json!({"message": "Updating pull request branch."}))
                }
                None => not_found(),
            },
            ("GET", ["commits", sha, "check-runs"]) => {
                let runs: Vec<Value> = self.checks.get(*sha).filter(|_| query.get("check_name").is_none_or(|n| n == "check"))
                    .map(|st| json!({"name": "check", "head_sha": sha, "status": st})).into_iter().collect();
                resp(200, json!({"total_count": runs.len(), "check_runs": runs}))
            }
            ("GET", ["issues", n, "comments"]) => match self.pulls.iter().find(|p| p.repo == k && p.number.to_string() == *n) {
                Some(p) => resp(200, Value::Array(p.comments.iter().map(|(u, c)| json!({"body": c, "user": {"login": u}})).collect())),
                None => not_found(),
            },
            _ => not_found(),
        }
    }
}

impl GitHub for FakeGitHub {
    fn call(&self, method: &str, url: &str, token: Option<&str>, content_type: Option<&str>, body: Option<&[u8]>) -> Result<Resp, String> {
        let u = url::Url::parse(url).map_err(|e| e.to_string())?;
        let host = u.host_str().unwrap_or("").to_string();
        let path = u.path().to_string();
        let mut s = self.s.lock().unwrap();
        s.calls.push(Call {
            method: method.into(),
            path: match u.query() {
                Some(q) => format!("{path}?{q}"),
                None => path.clone(),
            },
            host: host.clone(),
            token: token.map(str::to_string),
            content_type: content_type.map(str::to_string),
            body: body.unwrap_or(&[]).to_vec(),
        });
        let fault = s.faults.iter().position(|f| f.times > 0 && f.method == method && path.contains(f.path));
        let fault = fault.map(|i| {
            s.faults[i].times -= 1;
            (s.faults[i].status, s.faults[i].apply)
        });
        if let Some((status, false)) = fault {
            return match status {
                Some(st) => Ok(resp(st, json!({"message": "scripted"}))),
                None => Err("connection reset".into()),
            };
        }
        let who = match token {
            Some(t) => match s.users.get(t) {
                Some(l) => Some(l.clone()),
                None if host != "github.com" => return Ok(resp(401, json!({"message": "Bad credentials"}))),
                None => None,
            },
            None => None,
        };
        let segs: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let query: BTreeMap<String, String> = u.query_pairs().map(|(a, b)| (a.into_owned(), b.into_owned())).collect();
        let r = s.route(method, &host, &segs, &query, who.as_deref(), body.unwrap_or(&[]));
        if host == "uploads.github.com" && r.status == 201 {
            let ct = content_type.unwrap_or("").to_string();
            if let Some(a) = s.releases.iter_mut().flat_map(|x| x.assets.iter_mut()).max_by_key(|a| a.id) {
                a.content_type = ct;
            }
        }
        match fault {
            Some((Some(st), true)) => Ok(resp(st, json!({"message": "scripted"}))),
            Some((None, true)) => Err("connection reset".into()),
            _ => Ok(r),
        }
    }
}
