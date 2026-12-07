//! The store index: `index.json`, signed by an index key over `"axidps-index-v1\n" + bytes`.
//! The index key vouches for the listing only; approvals inside it are checked separately
//! (`trust::Signed::from_index` over `Index::raw`) and alone can grant more than basic.

use crate::keys::Keys;
use crate::logline::clean;
use crate::manifest::valid_id;
use crate::sign::verify_bytes;
use crate::manifest::{Level, level};
use crate::trust::{Signed, Trust};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

/// The prefix the index signature covers.
pub const INDEX_PREFIX: &str = "axidps-index-v1\n";

/// One published version of a listed plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub version: String,
    /// Where the package zip downloads from (`https://` only).
    pub url: String,
    /// SHA-256 of the zip, lowercase hex.
    pub sha256: String,
    /// Tree hash of the unpacked files, lowercase hex.
    pub tree: String,
    pub permissions: Vec<String>,
    pub network: Vec<String>,
    pub api: u32,
    /// What this version brings, when the registry says (older indexes don't).
    pub contents: Option<Contents>,
    /// For testers only (the listing's `preview_versions`).
    pub preview: bool,
}

/// What a version contains, so the store can show it before install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contents {
    pub windows: u32,
    pub cursors: u32,
    pub fonts: u32,
    /// The pack's themes, each re-checked with [`crate::theme::check_theme`] and normalized;
    /// ones that fail are dropped.
    pub themes: Vec<Value>,
}

impl Signed {
    /// Fills `covered` with the versions in `plugins` that a standing approval clears.
    pub fn cover(&mut self, plugins: &[Listing]) {
        let mut covered = HashSet::new();
        for l in plugins {
            for v in &l.versions {
                if l.cleared(v, self) == Some(Trust::Approved) {
                    covered.insert((l.id.clone(), v.version.clone(), v.tree.clone()));
                }
            }
        }
        self.covered = covered;
    }
}

/// A plugin in the index, its versions oldest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub id: String,
    pub name: String,
    pub author: String,
    pub description: String,
    pub icon: String,
    pub repo: String,
    /// Free-form labels the registry gives the listing; missing means none.
    pub tags: Vec<String>,
    /// How many installs the registry counts; missing or unreadable means 0.
    pub popularity: u64,
    /// When the listing first appeared, exactly `YYYY-MM-DDTHH:MM:SSZ` (UTC).
    pub listed: Option<String>,
    /// The store row's picture, 16:9.
    pub thumbnail: Option<Media>,
    /// At most [`MAX_SCREENSHOTS`].
    pub screenshots: Vec<Media>,
    /// Thumbnails of the pack's cursors (the index's `cursor_media`), at most
    /// [`MAX_CURSOR_MEDIA`].
    pub cursor_media: Vec<Media>,
    /// The plugin repo's README.md at the newest version's tag, with its images.
    pub readme: Option<Readme>,
    pub versions: Vec<Version>,
    /// The whole listing is for testers only (the index's `preview` list).
    pub hidden: bool,
}

/// Images (thumbnail, screenshots, README images) are at most this many bytes.
pub const MAX_IMAGE: u64 = 2 * 1024 * 1024;
/// A README is at most this many bytes.
pub const MAX_README: u64 = 256 * 1024;
pub const MAX_SCREENSHOTS: usize = 6;
pub const MAX_CURSOR_MEDIA: usize = 6;
pub const MAX_README_IMAGES: usize = 12;
/// Media is served from here only, under the listing's own repo.
pub const MEDIA_HOST: &str = "https://raw.githubusercontent.com/";

/// A file the store page shows, pinned by the signed index: fetched from `url` (https on
/// [`MEDIA_HOST`], under the listing's repo), at most `size` bytes, with this SHA-256.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Media {
    pub url: String,
    /// Lowercase hex.
    pub sha256: String,
    pub size: u64,
}

/// The README and the images it shows, keyed by the image's src exactly as the README writes
/// it, in the index's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Readme {
    pub media: Media,
    pub images: Vec<(String, Media)>,
}

/// The image types the store shows.
pub const IMAGE_TYPES: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];

/// The lowercase extension of `url`'s last path segment.
pub fn extension(url: &str) -> Option<String> {
    let last = url.rsplit('/').next()?;
    let (_, ext) = last.rsplit_once('.')?;
    Some(ext.to_ascii_lowercase())
}

/// `url` is https on [`MEDIA_HOST`] under `repo` (`owner/name`), with a plain path after it:
/// nothing that could climb out of the repo or carry a query.
pub fn media_url_ok(url: &str, repo: &str) -> bool {
    let Some((owner, name)) = repo.split_once('/') else { return false };
    let part = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b));
    if !part(owner) || !part(name) || name.contains('/') || owner.starts_with('.') || name.starts_with('.') {
        return false;
    }
    let prefix = format!("{MEDIA_HOST}{owner}/{name}/");
    url.strip_prefix(&prefix).is_some_and(|rest| {
        let lower = rest.to_ascii_lowercase();
        // `<tag>/<path>`: at least two segments, none empty, `.` or `..`.
        rest.split('/').count() >= 2
            && rest.split('/').all(|seg| !seg.is_empty() && seg != "." && seg != "..")
            && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._/+@~%".contains(&b))
            && !["%2e", "%2f", "%5c", "%00"].iter().any(|e| lower.contains(e))
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Index {
    pub generated: String,
    pub plugins: Vec<Listing>,
    /// The whole parsed index, for `trust::Signed::from_index`.
    pub raw: Value,
    /// One line per listing or version that was skipped, and why.
    pub skipped: Vec<String>,
    /// The store's testers: GitHub login and dev key (public half).
    pub testers: Vec<(String, [u8; 32])>,
}

/// `index.json` checked against `sig_b64` (the contents of `index.json.sig`) and the index
/// keys, then parsed. The signature is checked before anything is read. Listings and versions
/// that don't parse are skipped with a line in `skipped`, as are `axidps.*` ids (reserved for
/// bundled plugins) and repeated ids or versions.
pub fn parse(bytes: &[u8], sig_b64: &str, keys: &Keys) -> Result<Index, String> {
    if !verify_bytes(INDEX_PREFIX, bytes, sig_b64.trim(), &keys.index) {
        return Err("index signature doesn't verify".into());
    }
    let raw: Value =
        serde_json::from_slice(bytes).map_err(|e| format!("index: not valid JSON ({e})"))?;
    let o = raw.as_object().ok_or("index: not a JSON object")?;
    let generated = o.get("generated").and_then(Value::as_str).unwrap_or("").to_owned();
    let list = match o.get("plugins") {
        None | Some(Value::Null) => &[][..],
        Some(Value::Array(a)) => a,
        Some(_) => return Err("index: plugins is not a list".into()),
    };
    let hidden_list = match o.get("preview") {
        None | Some(Value::Null) => &[][..],
        Some(Value::Array(a)) => a,
        Some(_) => return Err("index: preview is not a list".into()),
    };
    let mut plugins = Vec::new();
    let mut skipped = Vec::new();
    let mut seen = HashSet::new();
    // Public listings first, so an id in both lists keeps the public one.
    for (item, hidden) in list.iter().map(|i| (i, false)).chain(hidden_list.iter().map(|i| (i, true))) {
        let label = item.get("id").and_then(Value::as_str).unwrap_or("?");
        match listing(item, hidden, &mut skipped) {
            Err(e) => skipped.push(clean(&format!("listing {label} skipped: {e}"))),
            Ok(l) if !seen.insert(l.id.clone()) => {
                skipped.push(clean(&format!("listing {label} skipped: listed twice")))
            }
            Ok(l) => plugins.push(l),
        }
    }
    let testers = testers(o.get("testers"), &mut skipped);
    Ok(Index { generated, plugins, raw, skipped, testers })
}

/// The index's `testers`: `[{"login", "key"}]`, the key 32 bytes in base64. Bad items are
/// skipped with a line.
fn testers(v: Option<&Value>, skipped: &mut Vec<String>) -> Vec<(String, [u8; 32])> {
    use base64::Engine;
    let list = match v {
        None | Some(Value::Null) => return Vec::new(),
        Some(Value::Array(a)) => a,
        Some(_) => {
            skipped.push("testers skipped: not a list".into());
            return Vec::new();
        }
    };
    let mut out = Vec::new();
    for item in list {
        let login = item.get("login").and_then(Value::as_str);
        let key = item
            .get("key")
            .and_then(Value::as_str)
            .and_then(|k| base64::engine::general_purpose::STANDARD.decode(k).ok())
            .and_then(|k| <[u8; 32]>::try_from(k).ok());
        match (login, key) {
            (Some(l), Some(k)) => out.push((l.to_owned(), k)),
            _ => skipped.push(clean(&format!("tester {} skipped: needs a login and a 32-byte key", login.unwrap_or("?")))),
        }
    }
    out
}

impl Index {
    /// `key` (this machine's dev key, public half) is on the store's tester list.
    pub fn is_tester(&self, key: Option<[u8; 32]>) -> bool {
        key.is_some_and(|k| self.testers.iter().any(|(_, t)| *t == k))
    }

    /// The store as this player sees it. A tester sees everything. Anyone else loses hidden
    /// listings and preview versions, except that a plugin they have installed (`installed`:
    /// id → version) stays with its versions up to the installed one, so it can still be
    /// uninstalled and is offered nothing newer that is for testers only.
    pub fn restrict(&mut self, tester: bool, installed: &HashMap<String, String>) {
        if tester {
            return;
        }
        self.plugins.retain_mut(|l| {
            let public = l.versions.iter().any(|v| !v.preview);
            if !l.hidden && public {
                l.versions.retain(|v| !v.preview);
                return true;
            }
            let Some(have) = installed.get(&l.id).and_then(|h| semver::Version::parse(h).ok()) else {
                return false;
            };
            l.versions.retain(|v| semver::Version::parse(&v.version).is_ok_and(|v| v <= have));
            !l.versions.is_empty()
        });
    }
}

fn listing(v: &Value, hidden: bool, skipped: &mut Vec<String>) -> Result<Listing, String> {
    let o = v.as_object().ok_or("not an object")?;
    let id = str_of(o, "id")?;
    if !valid_id(&id) {
        return Err("id: must be 3-48 characters of a-z 0-9 . -".into());
    }
    if id.starts_with("axidps.") {
        return Err("axidps.* ids are reserved for bundled plugins".into());
    }
    let mut versions: Vec<(semver::Version, Version)> = Vec::new();
    let list = o.get("versions").and_then(Value::as_array).ok_or("versions: not a list")?;
    let previews = match o.get("preview_versions") {
        None | Some(Value::Null) => &[][..],
        Some(Value::Array(a)) => a,
        Some(_) => return Err("preview_versions: not a list".into()),
    };
    for (item, preview) in list.iter().map(|i| (i, false)).chain(previews.iter().map(|i| (i, true))) {
        let label = item.get("version").and_then(Value::as_str).unwrap_or("?");
        match version(item, preview) {
            Err(e) => skipped.push(clean(&format!("{id} {label} skipped: {e}"))),
            Ok((sv, _)) if versions.iter().any(|(s, _)| *s == sv) => {
                skipped.push(clean(&format!("{id} {label} skipped: listed twice")))
            }
            Ok(pair) => versions.push(pair),
        }
    }
    if versions.is_empty() {
        return Err("no usable versions".into());
    }
    versions.sort_by(|a, b| a.0.cmp(&b.0));
    let repo = opt_str(o, "repo")?.unwrap_or_default();
    let tags = list_of(o, "tags").unwrap_or_else(|e| {
        skipped.push(clean(&format!("{id} tags skipped: {e}")));
        Vec::new()
    });
    let mut bad = |what: &str, e: String| skipped.push(clean(&format!("{id} {what} skipped: {e}")));
    let popularity = match o.get("popularity") {
        None | Some(Value::Null) => 0,
        Some(p) => p.as_u64().unwrap_or_else(|| {
            bad("popularity", "not a whole number".into());
            0
        }),
    };
    let listed = match o.get("listed") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if is_listed_date(s) => Some(s.clone()),
        Some(_) => {
            bad("listed", "not a date like 2026-12-01T10:00:00Z".into());
            None
        }
    };
    let thumbnail = match o.get("thumbnail") {
        None | Some(Value::Null) => None,
        Some(m) => media(m, &repo, MAX_IMAGE, true, false).map_err(|e| bad("thumbnail", e)).ok(),
    };
    let mut screenshots = Vec::new();
    match o.get("screenshots") {
        None | Some(Value::Null) => {}
        Some(Value::Array(a)) => {
            for (i, m) in a.iter().enumerate() {
                if i >= MAX_SCREENSHOTS {
                    bad(&format!("screenshot {i}"), format!("more than {MAX_SCREENSHOTS}"));
                    continue;
                }
                match media(m, &repo, MAX_IMAGE, true, false) {
                    Ok(m) => screenshots.push(m),
                    Err(e) => bad(&format!("screenshot {i}"), e),
                }
            }
        }
        Some(_) => bad("screenshots", "not a list".into()),
    }
    let mut cursor_media = Vec::new();
    match o.get("cursor_media") {
        None | Some(Value::Null) => {}
        Some(Value::Array(a)) => {
            for (i, m) in a.iter().enumerate() {
                if i >= MAX_CURSOR_MEDIA {
                    bad(&format!("cursor image {i}"), format!("more than {MAX_CURSOR_MEDIA}"));
                    continue;
                }
                match media(m, &repo, MAX_IMAGE, true, true) {
                    Ok(m) => cursor_media.push(m),
                    Err(e) => bad(&format!("cursor image {i}"), e),
                }
            }
        }
        Some(_) => bad("cursor_media", "not a list".into()),
    }
    let readme = match o.get("readme") {
        None | Some(Value::Null) => None,
        Some(r) => match media(r, &repo, MAX_README, false, false) {
            Err(e) => {
                bad("readme", e);
                None
            }
            Ok(m) => {
                let mut images = Vec::new();
                match r.get("images") {
                    None | Some(Value::Null) => {}
                    Some(Value::Object(map)) => {
                        for (src, img) in map {
                            if images.len() >= MAX_README_IMAGES {
                                bad("readme image", format!("{src}: more than {MAX_README_IMAGES}"));
                                continue;
                            }
                            match media(img, &repo, MAX_IMAGE, true, false) {
                                Ok(i) => images.push((src.clone(), i)),
                                Err(e) => bad("readme image", format!("{src}: {e}")),
                            }
                        }
                    }
                    Some(_) => bad("readme images", "not an object".into()),
                }
                Some(Readme { media: m, images })
            }
        },
    };
    Ok(Listing {
        name: opt_str(o, "name")?.unwrap_or_else(|| id.clone()),
        author: opt_str(o, "author")?.unwrap_or_default(),
        description: opt_str(o, "description")?.unwrap_or_default(),
        icon: opt_str(o, "icon")?.unwrap_or_default(),
        repo,
        tags,
        popularity,
        listed,
        thumbnail,
        screenshots,
        cursor_media,
        readme,
        id,
        versions: versions.into_iter().map(|(_, v)| v).collect(),
        hidden,
    })
}

/// Exactly `YYYY-MM-DDTHH:MM:SSZ`, digits in the digit places.
fn is_listed_date(s: &str) -> bool {
    s.len() == 20
        && s.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            10 => b == b'T',
            13 | 16 => b == b':',
            19 => b == b'Z',
            _ => b.is_ascii_digit(),
        })
}

fn version(v: &Value, preview: bool) -> Result<(semver::Version, Version), String> {
    let o = v.as_object().ok_or("not an object")?;
    let version = str_of(o, "version")?;
    let sv = semver::Version::parse(&version)
        .map_err(|_| format!("version: \"{version}\" is not a semantic version"))?;
    let url = str_of(o, "url")?;
    if !url.starts_with("https://") {
        return Err("url: must be https://".into());
    }
    let sha256 = str_of(o, "sha256")?;
    let tree = str_of(o, "tree")?;
    for (f, h) in [("sha256", &sha256), ("tree", &tree)] {
        if !is_hash(h) {
            return Err(format!("{f}: not 64 lowercase hex characters"));
        }
    }
    let api = o
        .get("api")
        .and_then(Value::as_u64)
        .and_then(|a| u32::try_from(a).ok())
        .ok_or("api: not a number")?;
    let ver = Version {
        version,
        url,
        sha256,
        tree,
        permissions: list_of(o, "permissions")?,
        network: list_of(o, "network")?,
        api,
        contents: contents(o.get("contents")),
        preview,
    };
    Ok((sv, ver))
}

/// A version's `contents`. Anything missing or malformed gives `None`, never a lost listing.
/// Each theme is re-checked (its own non-bundled fonts count as the pack's, since the
/// registry already verified the font files) and kept normalized; failures are dropped.
fn contents(v: Option<&Value>) -> Option<Contents> {
    let o = v?.as_object()?;
    let count = |f: &str| match o.get(f) {
        None | Some(Value::Null) => Some(0),
        Some(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
    };
    let themes = match o.get("themes") {
        None | Some(Value::Null) => &[][..],
        Some(Value::Array(a)) => a,
        Some(_) => return None,
    };
    let themes = themes
        .iter()
        .filter_map(|t| {
            let font = |k: &str| t.get(k).and_then(Value::as_str).map(str::to_owned);
            let pack_fonts: Vec<String> = [font("font"), font("titleFont")]
                .into_iter()
                .flatten()
                .filter(|f| !crate::theme::BUNDLED_FONTS.contains(&f.as_str()))
                .collect();
            let bytes = serde_json::to_vec(t).ok()?;
            crate::theme::check_theme(&bytes, &pack_fonts).ok().map(|c| c.theme)
        })
        .collect();
    Some(Contents { windows: count("windows")?, cursors: count("cursors")?, fonts: count("fonts")?, themes })
}

/// One `{"url", "sha256", "size"}` under `repo`, at most `cap` bytes; `image` when it must be
/// one of [`IMAGE_TYPES`] or, with `cur`, a `.cur` too.
fn media(v: &Value, repo: &str, cap: u64, image: bool, cur: bool) -> Result<Media, String> {
    let o = v.as_object().ok_or("not an object")?;
    let url = str_of(o, "url")?;
    if !media_url_ok(&url, repo) {
        return Err(format!("url: must be {MEDIA_HOST}<repo>/... for the listing's repo"));
    }
    if image && !extension(&url).is_some_and(|e| IMAGE_TYPES.contains(&e.as_str()) || (cur && e == "cur")) {
        return Err(if cur { "url: not a cur, png, jpg, webp or gif" } else { "url: not a png, jpg, webp or gif" }.into());
    }
    let sha256 = str_of(o, "sha256")?;
    if !is_hash(&sha256) {
        return Err("sha256: not 64 lowercase hex characters".into());
    }
    let size = o.get("size").and_then(Value::as_u64).ok_or("size: not a number")?;
    if size > cap {
        return Err(format!("size: {size} bytes is over the {cap} byte cap"));
    }
    Ok(Media { url, sha256, size })
}

fn is_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn str_of(o: &Map<String, Value>, f: &str) -> Result<String, String> {
    o.get(f)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("{f}: not a string"))
}

fn opt_str(o: &Map<String, Value>, f: &str) -> Result<Option<String>, String> {
    match o.get(f) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(format!("{f}: not a string")),
    }
}

/// An optional list of strings; missing means empty.
fn list_of(o: &Map<String, Value>, f: &str) -> Result<Vec<String>, String> {
    match o.get(f) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| x.as_str().map(str::to_owned).ok_or_else(|| format!("{f}: not a list of strings")))
            .collect(),
        Some(_) => Err(format!("{f}: not a list")),
    }
}

impl Listing {
    /// Pulled by `revoked.json` (the whole id, or this exact version and tree): never offered.
    fn pulled(&self, v: &Version, signed: &Signed) -> bool {
        signed.revoked.as_ref().is_some_and(|r| {
            r.ids.iter().any(|(id, _)| *id == self.id)
                || r.versions
                    .iter()
                    .any(|(id, ver, t, _)| *id == self.id && *ver == v.version && *t == v.tree)
        })
    }

    /// Has a verified approval for this exact version and tree that hasn't been revoked.
    pub fn approved(&self, v: &Version, signed: &Signed) -> bool {
        let lost = signed.revoked.as_ref().is_some_and(|r| {
            r.verifications.iter().any(|(id, ver, _)| *id == self.id && *ver == v.version)
        });
        !lost
            && !self.pulled(v, signed)
            && signed.approvals.iter().any(|a| {
                a.verified && a.id == self.id && a.version == v.version && a.tree == v.tree
            })
    }

    /// How far `v` is cleared to load with its deeper permissions: Verified by its own
    /// approval, or Approved when a standing approval for this plugin (not revoked) grants every
    /// deeper permission it asks for, and it asks for at least one. None otherwise.
    pub fn cleared(&self, v: &Version, signed: &Signed) -> Option<Trust> {
        if self.approved(v, signed) {
            return Some(Trust::Verified);
        }
        // A revoked verification takes the version's grants away, standing or not.
        let lost = signed.revoked.as_ref().is_some_and(|r| {
            r.verifications.iter().any(|(id, ver, _)| *id == self.id && *ver == v.version)
        });
        let grant = &signed.live_standing(&self.id)?.grant;
        let deeper: Vec<&String> =
            v.permissions.iter().filter(|p| level(p) == Some(Level::Deeper)).collect();
        let covered = !deeper.is_empty() && deeper.iter().all(|p| grant.contains(p));
        (!lost && !self.pulled(v, signed) && covered).then_some(Trust::Approved)
    }

    /// The version the store offers: the newest cleared one (approved, or covered by a
    /// standing approval) when any is, else the newest. Revoked versions are never offered.
    pub fn offer(&self, signed: &Signed) -> Option<&Version> {
        let live = || self.versions.iter().rev().filter(|v| !self.pulled(v, signed));
        live().find(|v| self.cleared(v, signed).is_some()).or_else(|| live().next())
    }

    /// A version newer than the offered (cleared) one is waiting for review.
    pub fn awaiting_review(&self, signed: &Signed) -> bool {
        let Some(offered) = self.offer(signed) else { return false };
        self.versions
            .iter()
            .rev()
            .filter(|v| !self.pulled(v, signed))
            .take_while(|v| !std::ptr::eq(*v, offered))
            .next()
            .is_some()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::sign::{canonical, key_id};
    use crate::trust::{Approval, Revoked};
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::json;

    pub(crate) fn key() -> SigningKey {
        SigningKey::from_bytes(&[7u8; 32])
    }

    pub(crate) fn keys() -> Keys {
        let pk = key().verifying_key().to_bytes();
        Keys { approvers: vec![pk], index: vec![pk] }
    }

    pub(crate) fn sign_index(bytes: &[u8]) -> String {
        let mut msg = INDEX_PREFIX.as_bytes().to_vec();
        msg.extend_from_slice(bytes);
        STANDARD.encode(key().sign(&msg).to_bytes())
    }

    fn approval(id: &str, version: &str, tree: &str) -> Value {
        let mut o = json!({
            "id": id, "version": version, "tree": tree, "verified": true, "grant": [],
            "approver": key_id(&key().verifying_key().to_bytes()),
        });
        let msg = format!("axidps-approval-v1\n{}", canonical(&o).unwrap());
        o["sig"] = json!(STANDARD.encode(key().sign(msg.as_bytes()).to_bytes()));
        o
    }

    fn h(c: char) -> String {
        c.to_string().repeat(64)
    }

    fn ver(v: &str, tree: char) -> Value {
        json!({
            "version": v, "url": format!("https://example.com/{v}.zip"), "sha256": h('a'),
            "tree": h(tree), "permissions": ["fight"], "network": [], "api": 1,
        })
    }

    fn sample() -> Vec<u8> {
        let v = json!({
            "generated": "2026-11-26T00:00:00Z",
            "plugins": [
                {"id": "someone.card", "name": "Card", "author": "someone",
                 "versions": [ver("1.0.0", 'b'), ver("1.2.0", 'c'), ver("1.10.0", 'd')]},
                {"id": "axidps.x", "name": "Fake", "versions": [ver("1.0.0", 'b')]},
                {"id": "Bad Id", "versions": [ver("1.0.0", 'b')]},
                {"id": "someone.half", "versions": [ver("1.0.0", 'b'), ver("one", 'b'),
                    {"version": "2.0.0", "url": "http://x/", "sha256": h('a'), "tree": h('b'), "api": 1}]},
            ],
            "approvals": [approval("someone.card", "1.2.0", &h('c'))],
        });
        serde_json::to_vec_pretty(&v).unwrap()
    }

    #[test]
    fn index_signature_required() {
        let bytes = sample();
        let sig = sign_index(&bytes);
        let idx = parse(&bytes, &sig, &keys()).unwrap();
        let ids: Vec<&str> = idx.plugins.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, ["someone.card", "someone.half"]);
        assert_eq!(idx.generated, "2026-11-26T00:00:00Z");
        assert!(idx.skipped.iter().any(|s| s.contains("axidps.x")), "{:?}", idx.skipped);
        assert_eq!(idx.plugins[1].versions.len(), 1, "bad versions skipped");
        // Semver order, not string order.
        let vs: Vec<&str> = idx.plugins[0].versions.iter().map(|v| v.version.as_str()).collect();
        assert_eq!(vs, ["1.0.0", "1.2.0", "1.10.0"]);
        assert!(idx.raw.get("approvals").is_some());

        // Any one changed byte fails.
        for i in [0, bytes.len() / 2, bytes.len() - 1] {
            let mut t = bytes.clone();
            t[i] ^= 1;
            assert!(parse(&t, &sig, &keys()).is_err(), "byte {i}");
        }
        // The approver-only keys can't sign the index.
        let k = Keys { approvers: keys().approvers, index: vec![] };
        assert!(parse(&bytes, &sig, &k).is_err());
        assert!(parse(&bytes, "", &keys()).is_err());
    }

    fn m(path: &str, size: u64) -> Value {
        json!({"url": format!("https://raw.githubusercontent.com/someone/card/v1/{path}"),
               "sha256": h('e'), "size": size})
    }

    #[test]
    fn media_read_and_bad_entries_dropped() {
        let mut shots: Vec<Value> = (0..7).map(|i| m(&format!("s{i}.png"), 10)).collect();
        shots[1] = m("s1.exe", 10);
        let mut images = Map::new();
        images.insert("docs/a.png".into(), m("docs/a.png", 5));
        images.insert("<b.gif>".into(), m("b.gif", 5));
        images.insert("big.png".into(), m("big.png", MAX_IMAGE + 1));
        images.insert("other.png".into(),
            json!({"url": "https://raw.githubusercontent.com/evil/card/v1/o.png", "sha256": h('e'), "size": 1}));
        for i in 0..12 {
            images.insert(format!("z{i:02}.webp"), m(&format!("z{i}.webp"), 1));
        }
        let mut readme = m("README.md", 300);
        readme["images"] = Value::Object(images);
        let v = json!({"generated": "", "plugins": [
            {"id": "someone.card", "repo": "someone/card", "tags": ["dps", "ui"],
             "thumbnail": m("thumb.jpg", MAX_IMAGE), "screenshots": shots, "readme": readme,
             "versions": [ver("1.0.0", 'b')]},
            {"id": "someone.bad", "repo": "someone/bad", "tags": "dps",
             "thumbnail": {"url": "http://raw.githubusercontent.com/someone/bad/v1/t.png", "sha256": h('e'), "size": 1},
             "screenshots": {"x": 1},
             "readme": {"url": "https://raw.githubusercontent.com/someone/bad/v1/README.md", "sha256": h('e'), "size": MAX_README + 1},
             "versions": [ver("1.0.0", 'b')]},
        ]});
        let bytes = serde_json::to_vec(&v).unwrap();
        let idx = parse(&bytes, &sign_index(&bytes), &keys()).unwrap();
        let [card, bad] = idx.plugins.as_slice() else { panic!("{:?}", idx.plugins) };
        assert_eq!(card.tags, ["dps", "ui"]);
        assert_eq!(card.thumbnail.as_ref().unwrap().size, MAX_IMAGE);
        let shots: Vec<&str> = card.screenshots.iter().map(|s| s.url.rsplit('/').next().unwrap()).collect();
        assert_eq!(shots, ["s0.png", "s2.png", "s3.png", "s4.png", "s5.png"], "s1 not an image, s6 past the cap");
        let r = card.readme.as_ref().unwrap();
        assert_eq!(r.media.size, 300);
        assert_eq!(r.images.len(), MAX_README_IMAGES);
        assert!(r.images.iter().any(|(k, _)| k == "docs/a.png"));
        assert!(!r.images.iter().any(|(k, _)| k == "big.png" || k == "other.png"));
        // The listing stays; each bad entry is a line.
        assert!(bad.tags.is_empty() && bad.thumbnail.is_none() && bad.screenshots.is_empty() && bad.readme.is_none());
        for want in ["someone.card screenshot 1", "someone.card screenshot 6", "big.png", "other.png",
                     "more than 12", "someone.bad tags", "someone.bad thumbnail", "someone.bad screenshots",
                     "someone.bad readme"] {
            assert!(idx.skipped.iter().any(|s| s.contains(want)), "{want}: {:?}", idx.skipped);
        }
    }

    #[test]
    fn popularity_and_listed_parse() {
        let v = json!({"plugins": [
            {"id": "someone.a", "popularity": 7, "listed": "2026-12-01T10:00:00Z", "versions": [ver("1.0.0", 'b')]},
            {"id": "someone.b", "versions": [ver("1.0.0", 'b')]},
        ]});
        let bytes = serde_json::to_vec(&v).unwrap();
        let idx = parse(&bytes, &sign_index(&bytes), &keys()).unwrap();
        let [a, b] = idx.plugins.as_slice() else { panic!("{:?}", idx.plugins) };
        assert_eq!((a.popularity, a.listed.as_deref()), (7, Some("2026-12-01T10:00:00Z")));
        assert_eq!((b.popularity, b.listed.clone()), (0, None));
        assert!(idx.skipped.is_empty(), "{:?}", idx.skipped);
    }

    #[test]
    fn popularity_and_listed_bad_values() {
        let pops = [json!(-5), json!(1.5), json!("9"), json!(1e30)];
        let dates = [json!("<script>"), json!("2026-12-01"), json!(5)];
        let mut list = Vec::new();
        for (i, p) in pops.iter().enumerate() {
            list.push(json!({"id": format!("someone.p{i}"), "popularity": p, "versions": [ver("1.0.0", 'b')]}));
        }
        for (i, d) in dates.iter().enumerate() {
            list.push(json!({"id": format!("someone.d{i}"), "listed": d, "versions": [ver("1.0.0", 'b')]}));
        }
        let bytes = serde_json::to_vec(&json!({"plugins": list})).unwrap();
        let idx = parse(&bytes, &sign_index(&bytes), &keys()).unwrap();
        assert_eq!(idx.plugins.len(), 7);
        for l in &idx.plugins {
            assert_eq!((l.popularity, l.listed.clone()), (0, None), "{}", l.id);
        }
        for i in 0..pops.len() {
            let want = format!("someone.p{i} popularity");
            assert!(idx.skipped.iter().any(|s| s.contains(&want)), "{want}: {:?}", idx.skipped);
        }
        for i in 0..dates.len() {
            let want = format!("someone.d{i} listed");
            assert!(idx.skipped.iter().any(|s| s.contains(&want)), "{want}: {:?}", idx.skipped);
        }
    }

    fn good_theme() -> Value {
        let all: Vec<Value> = serde_json::from_str(include_str!("../tests/theme-fixtures.json")).unwrap();
        let f = all.iter().find(|f| f["ok"] == true && f["packFonts"] == json!([])).unwrap();
        f["theme"].clone()
    }

    fn parsed(version: Value) -> Version {
        let v = json!({"plugins": [{"id": "someone.card", "versions": [version]}]});
        let bytes = serde_json::to_vec(&v).unwrap();
        let idx = parse(&bytes, &sign_index(&bytes), &keys()).unwrap();
        idx.plugins[0].versions[0].clone()
    }

    #[test]
    fn parses_contents() {
        let mut bad = good_theme();
        bad["colours"]["bg"] = json!("url(x)");
        let mut own_font = good_theme();
        own_font["id"] = json!("grenze");
        own_font["font"] = json!("Grenze-Bold");
        let mut v = ver("1.0.0", 'b');
        v["contents"] = json!({"windows": 0, "cursors": 2, "fonts": 1, "themes": [good_theme(), bad, own_font]});
        let c = parsed(v).contents.unwrap();
        assert_eq!((c.windows, c.cursors, c.fonts), (0, 2, 1));
        let ids: Vec<&str> = c.themes.iter().map(|t| t["id"].as_str().unwrap()).collect();
        assert_eq!(ids.len(), 2, "the bad theme is dropped: {ids:?}");
        assert!(ids.contains(&"grenze"), "a theme's own font counts as the pack's");
    }

    #[test]
    fn old_index_without_contents_is_none() {
        assert_eq!(parsed(ver("1.0.0", 'b')).contents, None);
        for junk in [json!("x"), json!(5), json!([1]), json!({"windows": "a"}), json!({"themes": 3})] {
            let mut v = ver("1.0.0", 'b');
            v["contents"] = junk;
            assert_eq!(parsed(v).contents, None);
        }
    }

    #[test]
    fn cursor_media_capped() {
        let a: Vec<Value> = (0..8)
            .map(|i| json!({"url": format!("https://raw.githubusercontent.com/someone/card/v1/c{i}.png"),
                            "sha256": h('e'), "size": 3}))
            .collect();
        let v = json!({"plugins": [{"id": "someone.card", "repo": "someone/card",
                                    "cursor_media": a, "versions": [ver("1.0.0", 'b')]}]});
        let bytes = serde_json::to_vec(&v).unwrap();
        let idx = parse(&bytes, &sign_index(&bytes), &keys()).unwrap();
        assert_eq!(idx.plugins[0].cursor_media.len(), MAX_CURSOR_MEDIA);
    }

    #[test]
    fn cursor_media_accepts_cur() {
        let url = |p: &str| format!("https://raw.githubusercontent.com/someone/card/v1/{p}");
        let e = |p: &str| json!({"url": url(p), "sha256": h('e'), "size": 3});
        let v = json!({"plugins": [{"id": "someone.card", "repo": "someone/card",
                                    "cursor_media": [e("a.cur"), e("b.png")],
                                    "screenshots": [e("s.cur"), e("t.png")],
                                    "thumbnail": e("th.cur"),
                                    "versions": [ver("1.0.0", 'b')]}]});
        let bytes = serde_json::to_vec(&v).unwrap();
        let idx = parse(&bytes, &sign_index(&bytes), &keys()).unwrap();
        let p = &idx.plugins[0];
        assert_eq!(p.cursor_media.len(), 2);
        assert!(p.cursor_media[0].url.ends_with("a.cur"));
        assert_eq!(p.screenshots.len(), 1, "a .cur screenshot is dropped");
        assert!(p.thumbnail.is_none(), "a .cur thumbnail is dropped");
        assert!(idx.skipped.iter().any(|s| s.contains("screenshot 0")), "{:?}", idx.skipped);
    }

    #[test]
    fn media_urls_stay_in_the_repo() {
        let repo = "someone/card";
        for (url, ok) in [
            ("https://raw.githubusercontent.com/someone/card/v1.0.0/shots/a.png", true),
            ("https://raw.githubusercontent.com/someone/card/v1/README.md", true),
            ("https://raw.githubusercontent.com/someone/card/v1/a%20b.png", true),
            ("http://raw.githubusercontent.com/someone/card/v1/a.png", false),
            ("https://raw.githubusercontent.com.evil/someone/card/v1/a.png", false),
            ("https://raw.githubusercontent.com/someone/cardx/v1/a.png", false),
            ("https://raw.githubusercontent.com/someone/card/a.png", false),
            ("https://raw.githubusercontent.com/someone/card/v1/../../other/x/a.png", false),
            ("https://raw.githubusercontent.com/someone/card/v1/%2e%2e/a.png", false),
            ("https://raw.githubusercontent.com/someone/card/v1//a.png", false),
            ("https://raw.githubusercontent.com/someone/card/v1/a.png?x=1", false),
            ("https://raw.githubusercontent.com/someone/card/v1/a.png#x", false),
            ("https://github.com/someone/card/raw/v1/a.png", false),
        ] {
            assert_eq!(media_url_ok(url, repo), ok, "{url}");
        }
        assert!(!media_url_ok("https://raw.githubusercontent.com/someone/card/v1/a.png", ""));
        assert!(!media_url_ok("https://raw.githubusercontent.com/../card/v1/a.png", "../card"));
        assert_eq!(extension("https://x/a/b.PNG").as_deref(), Some("png"));
        assert_eq!(extension("https://x/a.b/c"), None);
    }

    fn version_of(v: &str, perms: &[&str]) -> Version {
        Version {
            version: v.into(),
            url: format!("https://example.com/{v}.zip"),
            sha256: "0".repeat(64),
            tree: h('a'),
            permissions: perms.iter().map(|p| p.to_string()).collect(),
            network: vec![],
            api: 1,
            contents: None,
            preview: false,
        }
    }

    fn textures_listing() -> Listing {
        Listing {
            id: "someone.tags".into(),
            name: "Tags".into(),
            author: "someone".into(),
            description: String::new(),
            icon: "plug".into(),
            repo: "someone/tags".into(),
            tags: vec![],
            popularity: 0,
            listed: None,
            thumbnail: None,
            screenshots: vec![],
            cursor_media: vec![],
            readme: None,
            versions: vec![version_of("1.0.0", &["textures"]), version_of("1.1.0", &["textures"]),
                           version_of("1.2.0", &["textures", "world"])],
            hidden: false,
        }
    }

    fn standing_for(id: &str, grant: &[&str]) -> Signed {
        Signed {
            standing: vec![crate::trust::Standing {
                id: id.into(),
                grant: grant.iter().map(|g| g.to_string()).collect(),
                sig: "c2ln".into(),
            }],
            ..Signed::default()
        }
    }

    #[test]
    fn offer_takes_standing_covered_version() {
        let l = textures_listing();
        let s = standing_for("someone.tags", &["textures"]);
        assert_eq!(l.offer(&s).unwrap().version, "1.1.0");
        assert_eq!(l.cleared(&l.versions[1], &s), Some(Trust::Approved));
        assert_eq!(l.cleared(&l.versions[1], &standing_for("other.id", &["textures"])), None);
    }

    #[test]
    fn standing_doesnt_clear_extra_permission() {
        let l = textures_listing();
        let s = standing_for("someone.tags", &["textures"]);
        assert_eq!(l.cleared(&l.versions[2], &s), None, "world isn't in the grant");
        assert!(l.awaiting_review(&s), "1.2.0 waits for review");
        let mut gone = s.clone();
        gone.revoked = Some(Revoked {
            seq: 1,
            standing: vec![("someone.tags".into(), "c2ln".into(), "why".into())],
            ..Revoked::default()
        });
        assert_eq!(l.cleared(&l.versions[1], &gone), None, "a revoked standing approval clears nothing");
    }

    #[test]
    fn revoking_another_standing_object_doesnt_matter() {
        let l = textures_listing();
        let mut s = standing_for("someone.tags", &["textures"]);
        s.revoked = Some(Revoked {
            seq: 1,
            standing: vec![("someone.tags".into(), "b2xk".into(), "replaced".into())],
            ..Revoked::default()
        });
        assert_eq!(l.cleared(&l.versions[1], &s), Some(Trust::Approved));
    }

    #[test]
    fn verification_revoked_isnt_cleared_by_standing() {
        let l = textures_listing();
        let mut s = standing_for("someone.tags", &["textures"]);
        s.revoked = Some(Revoked {
            seq: 1,
            verifications: vec![("someone.tags".into(), "1.1.0".into(), "bad".into())],
            ..Revoked::default()
        });
        assert_eq!(l.cleared(&l.versions[1], &s), None);
        assert_eq!(l.offer(&s).unwrap().version, "1.0.0");
    }

    #[test]
    fn cover_lists_the_versions_standing_clears() {
        let l = textures_listing();
        let mut s = standing_for("someone.tags", &["textures"]);
        s.cover(std::slice::from_ref(&l));
        let want: HashSet<(String, String, String)> = ["1.0.0", "1.1.0"]
            .iter()
            .map(|v| ("someone.tags".to_string(), v.to_string(), h('a')))
            .collect();
        assert_eq!(s.covered, want, "1.2.0 asks for world");
    }

    #[test]
    fn awaiting_review_false_when_standing_covers() {
        let mut l = textures_listing();
        l.versions.pop();
        let s = standing_for("someone.tags", &["textures", "world"]);
        assert_eq!(l.offer(&s).unwrap().version, "1.1.0");
        assert!(!l.awaiting_review(&s));
        // A version asking for no deeper permission isn't "approved" by a standing approval.
        l.versions.push(version_of("1.3.0", &["fight"]));
        assert_eq!(l.cleared(&l.versions[2], &s), None);
    }

    #[test]
    fn offer_prefers_last_approved() {
        let bytes = sample();
        let idx = parse(&bytes, &sign_index(&bytes), &keys()).unwrap();
        let card = &idx.plugins[0];
        let (signed, log) = Signed::from_index(&idx.raw, &keys(), 0);
        assert!(log.is_empty(), "{log:?}");

        // 1.2.0 is approved; the newer 1.10.0 waits for review.
        assert_eq!(card.offer(&signed).unwrap().version, "1.2.0");
        assert!(card.awaiting_review(&signed));

        // Nothing approved: newest, nothing awaiting.
        let none = Signed::default();
        assert_eq!(card.offer(&none).unwrap().version, "1.10.0");
        assert!(!card.awaiting_review(&none));

        // Newest approved, nothing newer: not awaiting.
        let mut s = signed.clone();
        s.approvals.push(Approval {
            id: "someone.card".into(),
            version: "1.10.0".into(),
            tree: h('d'),
            verified: true,
            grant: vec![],
        });
        assert_eq!(card.offer(&s).unwrap().version, "1.10.0");
        assert!(!card.awaiting_review(&s));

        // An approval for another tree, or unverified, doesn't count.
        let mut s = Signed::default();
        s.approvals.push(Approval {
            id: "someone.card".into(),
            version: "1.2.0".into(),
            tree: h('e'),
            verified: true,
            grant: vec![],
        });
        s.approvals.push(Approval {
            id: "someone.card".into(),
            version: "1.0.0".into(),
            tree: h('b'),
            verified: false,
            grant: vec![],
        });
        assert_eq!(card.offer(&s).unwrap().version, "1.10.0");

        // A revoked verification falls back to the previous approval... none here, so newest.
        let mut s = signed.clone();
        s.revoked = Some(Revoked {
            seq: 1,
            verifications: vec![("someone.card".into(), "1.2.0".into(), "why".into())],
            ..Revoked::default()
        });
        assert_eq!(card.offer(&s).unwrap().version, "1.10.0");

        // A pulled version is never offered; a pulled id offers nothing.
        let mut s = Signed {
            revoked: Some(Revoked {
                seq: 1,
                versions: vec![("someone.card".into(), "1.10.0".into(), h('d'), "bad".into())],
                ..Revoked::default()
            }),
            ..Signed::default()
        };
        assert_eq!(card.offer(&s).unwrap().version, "1.2.0");
        s.revoked.as_mut().unwrap().ids.push(("someone.card".into(), "bad".into()));
        assert!(card.offer(&s).is_none());
        assert!(!card.awaiting_review(&s));
    }

    fn testers_sample() -> Index {
        let pk = STANDARD.encode([9u8; 32]);
        let v = json!({
            "generated": "",
            "plugins": [
                {"id": "someone.card", "versions": [ver("1.0.0", 'b')],
                 "preview_versions": [ver("1.1.0-beta.1", 'c'), ver("1.1.0-beta.2", 'd')]},
                {"id": "someone.soon", "versions": [], "preview_versions": [ver("0.1.0-beta.1", 'e')]},
                {"id": "someone.empty", "versions": []},
            ],
            "preview": [
                {"id": "someone.secret", "versions": [ver("0.1.0", 'b'), ver("0.2.0", 'c')]},
                {"id": "someone.card", "versions": [ver("9.0.0", 'b')]},
            ],
            "testers": [{"login": "tester", "key": pk}, {"login": "bad", "key": "eA=="}, {"key": pk}],
        });
        let bytes = serde_json::to_vec(&v).unwrap();
        parse(&bytes, &sign_index(&bytes), &keys()).unwrap()
    }

    fn versions(idx: &Index, id: &str) -> Vec<String> {
        idx.plugins.iter().find(|l| l.id == id).map_or(vec![], |l| l.versions.iter().map(|v| v.version.clone()).collect())
    }

    #[test]
    fn hidden_listings_preview_versions_and_testers_parse() {
        let idx = testers_sample();
        let ids: Vec<&str> = idx.plugins.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, ["someone.card", "someone.soon", "someone.secret"]);
        assert!(idx.skipped.iter().any(|s| s.contains("someone.empty")), "{:?}", idx.skipped);
        assert!(idx.skipped.iter().any(|s| s.contains("someone.card skipped: listed twice")), "public one kept");
        let card = &idx.plugins[0];
        assert!(!card.hidden && idx.plugins[2].hidden);
        // Semver order across both lists: a release after its pre-releases.
        assert_eq!(versions(&idx, "someone.card"), ["1.0.0", "1.1.0-beta.1", "1.1.0-beta.2"]);
        assert_eq!(card.versions.iter().map(|v| v.preview).collect::<Vec<_>>(), [false, true, true]);
        assert_eq!(idx.testers, vec![("tester".to_string(), [9u8; 32])]);
        assert_eq!(idx.skipped.iter().filter(|s| s.starts_with("tester ")).count(), 2);
        assert!(idx.is_tester(Some([9; 32])));
        assert!(!idx.is_tester(Some([8; 32])) && !idx.is_tester(None));
    }

    #[test]
    fn restrict_for_testers_and_everyone_else() {
        let mut t = testers_sample();
        t.restrict(true, &HashMap::new());
        assert_eq!(t.plugins.len(), 3, "a tester sees everything");

        let mut idx = testers_sample();
        idx.restrict(false, &HashMap::new());
        let ids: Vec<&str> = idx.plugins.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, ["someone.card"]);
        assert_eq!(versions(&idx, "someone.card"), ["1.0.0"]);

        // Left the list: installed plugins stay, offered nothing past what they have.
        let installed: HashMap<String, String> = [("someone.secret", "0.1.0"), ("someone.soon", "0.1.0-beta.1"),
            ("someone.card", "1.1.0-beta.1")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let mut idx = testers_sample();
        idx.restrict(false, &installed);
        assert_eq!(versions(&idx, "someone.secret"), ["0.1.0"]);
        assert_eq!(versions(&idx, "someone.soon"), ["0.1.0-beta.1"]);
        assert_eq!(versions(&idx, "someone.card"), ["1.0.0"], "public listing: public versions only");
    }

    #[test]
    fn tester_offer_follows_prereleases_to_the_release() {
        let mut idx = testers_sample();
        idx.restrict(true, &HashMap::new());
        let card = idx.plugins[0].clone();
        assert_eq!(card.offer(&Signed::default()).unwrap().version, "1.1.0-beta.2");
        let mut l = card.clone();
        l.versions.push(Version { version: "1.1.0".into(), preview: false, ..l.versions[0].clone() });
        assert_eq!(l.offer(&Signed::default()).unwrap().version, "1.1.0");
    }
}
