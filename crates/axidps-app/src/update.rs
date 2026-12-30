//! Self-update from this repo's releases (public `darkharasho/axidps`, GitHub's unauthenticated
//! API; no token is ever used). The check and download run on a background thread; only the
//! apply step runs on the run loop.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use regex::Regex;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::game::gw2_running;
use crate::supervise::Supervisor;

pub const RELEASES_URL: &str =
    "https://api.github.com/repos/darkharasho/axidps/releases?per_page=20";
/// SHA-256 of the display name (CN) every Windows installer's signer must carry. Kept as a
/// hash so the name is not in the source; the signed installer itself carries it in the clear.
#[cfg_attr(any(not(windows), test), allow(dead_code))]
const PUBLISHER_SHA256: [u8; 32] =
    hex32("377dbaa704dddf7ba546359940e6e2680bd2a27a3589de531bf1b68cfbcc4524");
/// The Ed25519 public key `SHA256SUMS.sig` must verify under before Linux installs an update
/// (see [`verify_sums_signature`]). Its private half is kept offline in 1Password and never
/// reaches CI, so whoever can publish a release still can't make Linux clients install it.
/// Made by `tools/sign-release --keygen`; a new key would orphan every client built with this one.
pub const SUMS_PUBLIC_KEY: [u8; 32] =
    hex32("1a621a40edd3e915d4ed91a7f65a9456c5e60841cf1c4ee53d812f6e7781fff2"); // public-check:ok
/// The release asset holding the signature over `SHA256SUMS`'s exact bytes: the 64-byte
/// Ed25519 signature in standard base64 (padded) on one line; surrounding whitespace is ignored.
pub const SUMS_SIG: &str = "SHA256SUMS.sig";
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);
/// How soon a failed check is tried again while the installed files need a repair.
const REPAIR_RETRY: Duration = Duration::from_secs(10 * 60);
const WAIT_RECHECK: Duration = Duration::from_secs(60);
const STATUS_FILE: &str = "update-status.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    Linux,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Asset {
    pub name: String,
    #[serde(rename = "browser_download_url")]
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    #[serde(rename = "tag_name")]
    pub tag: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    #[allow(dead_code)]
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

#[derive(Debug)]
pub enum UpdateError {
    Http(u16),
    Network(String),
    Parse(String),
    VerifyFailed,
    /// SHA256SUMS.sig is missing or does not verify; the reason is logged.
    Unsigned(&'static str),
    Io(io::Error),
}

impl std::fmt::Display for UpdateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UpdateError::Http(code) => write!(f, "HTTP {code}"),
            UpdateError::Network(e) => write!(f, "network: {e}"),
            UpdateError::Parse(e) => write!(f, "bad response: {e}"),
            UpdateError::VerifyFailed => write!(f, "checksum or signature check failed"),
            UpdateError::Unsigned(why) => write!(f, "SHA256SUMS {why}"),
            UpdateError::Io(e) => write!(f, "{e}"),
        }
    }
}

impl From<io::Error> for UpdateError {
    fn from(e: io::Error) -> Self {
        UpdateError::Io(e)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    UpToDate,
    Available,
    WaitingForGame,
    ManagedByAxiom,
    CheckFailed,
    VerifyFailed,
    Applying,
}

/// What `update-status.json` holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    pub current: String,
    pub latest: Option<String>,
    pub state: State,
    /// While [`State::WaitingForGame`]: the update can install now, with the game running (the
    /// hub's **Update now**). Only when the release's in-game interfaces match the DLL the game
    /// has loaded (see [`crate::compat`]).
    pub update_now: bool,
    /// The game runs with the in-game part of another version than this launcher's (after
    /// **Update now**): AxiDPS finishes updating when the game restarts.
    pub restart_game: bool,
}

/// How a request's body is fetched: `fetch` returns it whole (API JSON, SHA256SUMS), `download`
/// streams it into a writer (the installer).
pub type Fetch<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>, UpdateError>;
pub type Download<'a> = &'a dyn Fn(&str, &mut dyn Write) -> Result<(), UpdateError>;
/// [`apply`], or a stand-in for it in tests.
type Apply<'a> = &'a dyn Fn(Os, &Path, Option<&Path>) -> io::Result<()>;

pub fn asset_for(r: &Release, os: Os) -> Option<&Asset> {
    static PATTERNS: OnceLock<[Regex; 2]> = OnceLock::new();
    let [win, linux] = PATTERNS.get_or_init(|| {
        [
            Regex::new(r"(?i)axidps.*Setup.*\.exe$").unwrap(),
            Regex::new(r"(?i)axidps.*\.AppImage$").unwrap(),
        ]
    });
    let re = if os == Os::Windows { win } else { linux };
    r.assets.iter().find(|a| re.is_match(&a.name))
}

fn parse_tag(tag: &str) -> Option<Version> {
    Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()
}

/// The newest non-draft release with an asset for `os` and a version above `current`.
/// Tags that are not semver are skipped. Pre-release versions (`1.1.0-rc.1`) are offered only
/// when `beta` is set or `current` is itself a pre-release, so a stable install stays stable.
/// On Linux a release without `SHA256SUMS.sig` is skipped: it could never be installed, and an
/// older signed one is better than retrying an unsigned one forever.
pub fn pick_latest<'a>(
    rs: &'a [Release],
    current: &str,
    os: Os,
    beta: bool,
) -> Option<&'a Release> {
    let current = Version::parse(current).ok()?;
    let beta = beta || !current.pre.is_empty();
    rs.iter()
        .filter(|r| !r.draft && asset_for(r, os).is_some())
        .filter(|r| os != Os::Linux || r.assets.iter().any(|a| a.name == SUMS_SIG))
        .filter_map(|r| Some((parse_tag(&r.tag)?, r)))
        .filter(|(v, _)| *v > current && (beta || v.pre.is_empty()))
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, r)| r)
}

/// The release that repairs a damaged install of `current`: a newer one when updates are on
/// (`auto`), else `current` itself.
fn pick_repair<'a>(
    rs: &'a [Release],
    current: &str,
    os: Os,
    beta: bool,
    auto: bool,
) -> Option<&'a Release> {
    if auto && let Some(newer) = pick_latest(rs, current, os, beta) {
        return Some(newer);
    }
    let current = Version::parse(current).ok()?;
    rs.iter()
        .filter(|r| !r.draft && asset_for(r, os).is_some())
        .find(|r| parse_tag(&r.tag).as_ref() == Some(&current))
}

/// `<hex>  <name>` or `<hex> *<name>` lines, hex lowercased.
pub fn parse_sha256sums(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let (hash, name) = line.trim().split_once(char::is_whitespace)?;
            let name = name.trim_start().trim_start_matches('*');
            (!name.is_empty()).then(|| (name.to_owned(), hash.to_ascii_lowercase()))
        })
        .collect()
}

pub fn verify_sha256(file: &Path, expected_hex: &str) -> io::Result<bool> {
    let mut f = fs::File::open(file)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let hex: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(hex.eq_ignore_ascii_case(expected_hex.trim()))
}

/// `app.autoUpdate` in `ui.json`: on unless it is `false`.
pub fn auto_update_enabled(ui: &serde_json::Value) -> bool {
    ui.pointer("/app/autoUpdate") != Some(&serde_json::Value::Bool(false))
}

/// Whether the player opted into test builds (`app.betaUpdates` in ui.json, off unless true).
pub fn beta_updates_enabled(ui: &serde_json::Value) -> bool {
    ui.pointer("/app/betaUpdates") == Some(&serde_json::Value::Bool(true))
}

/// Whether Gear Lever (which keeps AppImages in `~/AppImages`) manages `appimage`.
pub fn gear_lever_managed(appimage: &Path, home: &Path) -> bool {
    appimage.starts_with(home.join("AppImages"))
}

/// One check: the status, and the release to install when there is one.
pub fn check(current: &str, os: Os, beta: bool, fetch: Fetch) -> (Status, Option<Release>) {
    check_with(current, fetch, |rs| pick_latest(rs, current, os, beta))
}

fn check_with(
    current: &str,
    fetch: Fetch,
    pick: impl for<'a> Fn(&'a [Release]) -> Option<&'a Release>,
) -> (Status, Option<Release>) {
    let status = |latest, state| Status {
        current: current.to_owned(),
        latest,
        state,
        update_now: false,
        restart_game: false,
    };
    let releases = fetch(RELEASES_URL).and_then(|body| {
        serde_json::from_slice::<Vec<Release>>(&body).map_err(|e| UpdateError::Parse(e.to_string()))
    });
    match releases {
        Err(e) => {
            eprintln!("axidps: update check failed: {e}");
            (status(None, State::CheckFailed), None)
        }
        Ok(rs) => match pick(&rs) {
            None => (status(None, State::UpToDate), None),
            Some(r) => {
                let latest = r.tag.strip_prefix('v').unwrap_or(&r.tag).to_owned();
                (status(Some(latest), State::Available), Some(r.clone()))
            }
        },
    }
}

/// Checks `sig` (the contents of [`SUMS_SIG`], `None` when the release has none) over the exact
/// bytes of `sums` under `key`. Strict verification: weak keys and malleable signatures fail.
pub fn verify_sums_signature(
    sums: &[u8],
    sig: Option<&[u8]>,
    key: &[u8; 32],
) -> Result<(), UpdateError> {
    use base64::Engine;
    use ed25519_dalek::{Signature, VerifyingKey};
    let sig = sig.ok_or(UpdateError::Unsigned(
        "is not signed (the release has no SHA256SUMS.sig yet)",
    ))?;
    let raw = std::str::from_utf8(sig)
        .ok()
        .and_then(|t| {
            base64::engine::general_purpose::STANDARD
                .decode(t.trim())
                .ok()
        })
        .and_then(|b| <[u8; 64]>::try_from(b).ok())
        .ok_or(UpdateError::Unsigned(
            "signature is malformed (SHA256SUMS.sig is not a base64 Ed25519 signature)",
        ))?;
    let key = VerifyingKey::from_bytes(key)
        .map_err(|_| UpdateError::Unsigned("signature can't be checked: bad built-in key"))?;
    key.verify_strict(sums, &Signature::from_bytes(&raw))
        .map_err(|_| UpdateError::Unsigned("signature does not verify under the release key"))
}

/// Whether a signer's display name, trimmed, hashes to `sha256`.
#[cfg_attr(any(not(windows), test), allow(dead_code))]
pub(crate) fn publisher_matches(name: &str, sha256: &[u8; 32]) -> bool {
    <[u8; 32]>::from(Sha256::digest(name.trim().as_bytes())) == *sha256
}

/// The signer identity a release installer must carry, beyond a signature Windows trusts.
/// Azure Artifact Signing issues a new leaf certificate every few days, so nothing about the
/// leaf itself is pinned; these hold across renewals.
#[cfg_attr(any(not(windows), test), allow(dead_code))]
#[derive(Clone, Copy)]
pub(crate) struct SignerPins {
    /// SHA-256 of the leaf's display name (CN), trimmed.
    pub publisher_sha256: [u8; 32],
    /// EKU OIDs the leaf must all carry.
    pub ekus: &'static [&'static str],
    /// SHA-256 of a CA certificate's DER; one of them must be in the chain above the leaf.
    pub anchors: &'static [[u8; 32]],
}

/// Code signing.
const CODE_SIGNING_EKU: &str = "1.3.6.1.5.5.7.3.3";
/// Azure Artifact Signing's public-trust profile.
const PUBLIC_TRUST_EKU: &str = "1.3.6.1.4.1.311.97.1.0";
/// The identity-validation EKU Azure Artifact Signing puts in every leaf of this account's
/// identity; it stays the same across leaf renewals. A new identity validation changes it.
const IDENTITY_EKU: &str = "1.3.6.1.4.1.311.97.647815891.911403983.391829374.866065645";
/// "Microsoft ID Verified Code Signing PCA 2021" (valid to 2036): issues the rotating
/// "Microsoft ID Verified CS EOC CA nn" intermediates that issue the leaves.
const PCA_2021_SHA256: [u8; 32] =
    hex32("3d29798cc5d3f0644a7e0dc9cb1cade523ea5ec83b335109b605bfeaa7d5f5c1");
/// "Microsoft Identity Verification Root Certificate Authority 2020" (valid to 2045).
const ID_VERIFICATION_ROOT_2020_SHA256: [u8; 32] =
    hex32("5367f20c7ade0e2bca790915056d086b720c33c1fa2a2661acf787e3292e1270");

#[cfg_attr(any(not(windows), test), allow(dead_code))]
pub(crate) const SIGNER_PINS: SignerPins = SignerPins {
    publisher_sha256: PUBLISHER_SHA256,
    ekus: &[CODE_SIGNING_EKU, PUBLIC_TRUST_EKU, IDENTITY_EKU],
    anchors: &[PCA_2021_SHA256, ID_VERIFICATION_ROOT_2020_SHA256],
};

/// What the Windows check reads off a signature Windows has verified.
#[cfg_attr(any(not(windows), test), allow(dead_code))]
pub(crate) struct Signer {
    /// The leaf's display name (CN).
    pub name: String,
    /// The leaf's EKU OIDs.
    pub ekus: Vec<String>,
    /// SHA-256 of each certificate's DER in the chain Windows built, leaf first.
    pub chain_sha256: Vec<[u8; 32]>,
}

/// Whether `s` is the release signer: its name, every pinned EKU, and a pinned CA above the
/// leaf.
#[cfg_attr(any(not(windows), test), allow(dead_code))]
pub(crate) fn signer_trusted(s: &Signer, pins: &SignerPins) -> bool {
    publisher_matches(&s.name, &pins.publisher_sha256)
        && pins
            .ekus
            .iter()
            .all(|e| s.ekus.iter().any(|have| have == e))
        && s.chain_sha256
            .iter()
            .skip(1)
            .any(|c| pins.anchors.contains(c))
}

/// Parses 64 hex digits at compile time.
const fn hex32(s: &str) -> [u8; 32] {
    const fn nib(c: u8) -> u8 {
        match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            _ => panic!("bad hex"),
        }
    }
    let b = s.as_bytes();
    assert!(b.len() == 64);
    let mut out = [0u8; 32];
    let mut i = 0;
    while i < 32 {
        out[i] = nib(b[2 * i]) << 4 | nib(b[2 * i + 1]);
        i += 1;
    }
    out
}

/// Windows: `file` carries a valid Authenticode signature from the signer in
/// [`SIGNER_PINS`]. Linux has no signature
/// to check. Tests decide the answer with `tests::SIGNED`, since their files are not signed.
fn signature_ok(file: &Path) -> bool {
    #[cfg(test)]
    {
        let _ = file;
        tests::SIGNED.with(|s| s.get())
    }
    #[cfg(all(windows, not(test)))]
    {
        crate::sigcheck::authenticode_ok(file, &SIGNER_PINS)
    }
    #[cfg(all(not(windows), not(test)))]
    {
        let _ = file;
        true
    }
}

/// Downloads `asset` to `<dir>/<name>.axidps-part`, checks it against `sums` (and, on Windows, its
/// Authenticode signature) and returns the verified file. Anything unverified is deleted.
pub fn download_verified(
    asset: &Asset,
    sums: &HashMap<String, String>,
    dir: &Path,
    download: Download,
) -> Result<PathBuf, UpdateError> {
    let safe_name = Path::new(&asset.name).file_name().and_then(|n| n.to_str());
    let (Some(name), Some(expected)) = (safe_name, sums.get(&asset.name)) else {
        return Err(UpdateError::VerifyFailed);
    };
    if name != asset.name {
        return Err(UpdateError::VerifyFailed);
    }
    fs::create_dir_all(dir)?;
    let part = dir.join(format!("{name}.{PART}"));
    // A verified Linux file gets its own name so it never lands on the AppImage it replaces.
    let done = dir.join(if cfg!(windows) {
        name.to_owned()
    } else {
        format!("{name}.new")
    });
    let result = (|| {
        let mut f = fs::File::create(&part)?;
        download(&asset.url, &mut f)?;
        f.sync_all()?;
        drop(f);
        if !verify_sha256(&part, expected)? {
            return Err(UpdateError::VerifyFailed);
        }
        fs::rename(&part, &done)?;
        if !signature_ok(&done) {
            return Err(UpdateError::VerifyFailed);
        }
        Ok(())
    })();
    match result {
        Ok(()) => Ok(done),
        Err(e) => {
            let _ = fs::remove_file(&part);
            let _ = fs::remove_file(&done);
            Err(e)
        }
    }
}

/// The flag a Linux update starts the new launcher with: it waits for this one to let go of the
/// single-instance lock instead of exiting at once.
#[cfg_attr(windows, allow(dead_code))]
pub const AFTER_UPDATE_FLAG: &str = "--after-update";

/// Where the new AppImage goes. Release AppImages are named by version
/// (`axidps-<version>.AppImage`); one still under such a name gets the new asset's name, so the
/// file name says what it runs. Any other name (the user renamed it) is kept.
#[cfg_attr(windows, allow(dead_code))]
pub fn appimage_target(current: &Path, asset_name: &str) -> PathBuf {
    let versioned = Regex::new(r"(?i)^axidps-\d+\.\d+\.\d+[0-9A-Za-z.+-]*\.AppImage$").unwrap();
    let is_versioned = |n: &str| versioned.is_match(n);
    let current_name = current.file_name().and_then(|n| n.to_str());
    match (current.parent(), current_name) {
        (Some(dir), Some(name))
            if is_versioned(name)
                && is_versioned(asset_name)
                && Path::new(asset_name).file_name() == Some(asset_name.as_ref()) =>
        {
            dir.join(asset_name)
        }
        _ => current.to_owned(),
    }
}

/// Starts the new version and returns; the caller exits. Windows: runs the installer silently,
/// detached. Linux: puts the new AppImage in place of `appimage` (under the new version's name
/// when the old one had a versioned name; the old file is then removed) and starts it as a new
/// process. The old AppImage's runtime keeps its image mounted until every holder of its
/// keepalive pipe has closed it, and this launcher inherited that pipe (it is not close-on-exec).
/// So the new AppImage is not `exec`'d in this process, and every inherited descriptor is marked
/// close-on-exec before it starts: once this process exits, the old image unmounts.
pub fn apply(os: Os, file: &Path, appimage: Option<&Path>) -> io::Result<()> {
    apply_args(os, file, appimage, &["/S"])
}

/// The installer flag that skips its "close Guild Wars 2 first" check, for **Update now**. The
/// installer still leaves the game folder alone while the game runs (`--install-game` defers
/// the DLL), and the new launcher copies the DLL once the game has closed.
pub const INGAME_FLAG: &str = "/INGAME=1";

/// [`apply`] while the game runs (**Update now**): the Windows installer gets [`INGAME_FLAG`].
/// Linux is the same AppImage swap: the new launcher changes the game folder only while the
/// game is closed.
pub fn apply_in_game(os: Os, file: &Path, appimage: Option<&Path>) -> io::Result<()> {
    apply_args(os, file, appimage, &["/S", INGAME_FLAG])
}

/// [`apply`], with the Windows installer's arguments (each platform leaves the other's unused).
#[allow(unused_variables)]
fn apply_args(os: Os, file: &Path, appimage: Option<&Path>, win_args: &[&str]) -> io::Result<()> {
    match os {
        #[cfg(windows)]
        Os::Windows => {
            use std::os::windows::process::CommandExt;
            const DETACHED_PROCESS: u32 = 0x0000_0008; // public-check:ok
            const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000; // public-check:ok
            let spawn = |flags| {
                std::process::Command::new(file)
                    .args(win_args)
                    .creation_flags(flags)
                    .spawn()
            };
            // Breakaway is refused when the job we run in forbids it; then detach only.
            spawn(DETACHED_PROCESS | CREATE_BREAKAWAY_FROM_JOB)
                .or_else(|_| spawn(DETACHED_PROCESS))
                .map(drop)
        }
        #[cfg(unix)]
        Os::Linux => {
            let current = appimage
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no AppImage path"))?;
            let args: Vec<_> = std::env::args_os()
                .skip(1)
                .filter(|a| a != AFTER_UPDATE_FLAG)
                .collect();
            replace_appimage(file, current, &args)
        }
        #[allow(unreachable_patterns)]
        _ => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "not this platform's update",
        )),
    }
}

/// Marks every open descriptor from `first` up close-on-exec: `close_range` (Linux 5.11+),
/// else each entry of `/proc/self/fd`. This process keeps them; only children lose them.
#[cfg(unix)]
fn cloexec_from(first: i32) {
    #[cfg(target_os = "linux")]
    // SAFETY: close_range with CLOSE_RANGE_CLOEXEC only sets a flag; nothing is closed.
    if unsafe {
        libc::close_range(
            first as libc::c_uint,
            libc::c_uint::MAX,
            libc::CLOSE_RANGE_CLOEXEC as libc::c_int,
        )
    } == 0
    {
        return;
    }
    cloexec_from_proc(first);
}

/// [`cloexec_from`]'s fallback for kernels without `close_range`.
#[cfg(unix)]
fn cloexec_from_proc(first: i32) {
    let Ok(entries) = fs::read_dir("/proc/self/fd") else {
        return;
    };
    let fds: Vec<i32> = entries
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .filter(|&fd| fd >= first)
        .collect();
    for fd in fds {
        // SAFETY: fcntl on a descriptor number; one that closed meanwhile just fails (EBADF).
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFD);
            if flags >= 0 {
                libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC);
            }
        }
    }
}

/// The Linux side of [`apply`]: moves `file` into place, starts it with `args` and
/// [`AFTER_UPDATE_FLAG`], and removes the old AppImage if the new one has another name. A
/// failed start removes the new file under a new name, leaving the old AppImage as it was.
#[cfg(unix)]
fn replace_appimage(file: &Path, current: &Path, args: &[std::ffi::OsString]) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::CommandExt;
    // `<asset name>.new`, as download_verified names it.
    let asset = file
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.strip_suffix(".new").unwrap_or(n))
        .unwrap_or_default();
    let target = appimage_target(current, asset);
    fs::set_permissions(file, fs::Permissions::from_mode(0o755))?;
    if fs::rename(file, &target).is_err() {
        // Another filesystem: copy beside the target, then rename.
        let part = PathBuf::from(format!("{}.{PART}", target.display()));
        let copied = fs::copy(file, &part)
            .and_then(|_| fs::set_permissions(&part, fs::Permissions::from_mode(0o755)))
            .and_then(|_| fs::rename(&part, &target));
        if let Err(e) = copied {
            let _ = fs::remove_file(&part);
            return Err(e);
        }
        let _ = fs::remove_file(file);
    }
    // The old runtime's keepalive pipe (and anything else inherited) must not reach the new
    // launcher, or the old image stays mounted for as long as it runs. Not in `pre_exec`: std's
    // own exec-error pipe lives there.
    cloexec_from(3);
    let started = std::process::Command::new(&target)
        .args(args)
        .arg(AFTER_UPDATE_FLAG)
        // Its own process group: not stopped with this one's terminal or session.
        .process_group(0)
        .spawn();
    match started {
        Ok(_) => {
            if target != current
                && let Err(e) = fs::remove_file(current)
            {
                eprintln!("axidps: cannot remove the old {}: {e}", current.display());
            }
            eprintln!("axidps: started {}", target.display());
            Ok(())
        }
        Err(e) => {
            if target != current {
                let _ = fs::remove_file(&target);
            }
            Err(e)
        }
    }
}

/// Writes `update-status.json` through a temp file and a rename.
pub fn write_status(dir: &Path, status: &Status) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{STATUS_FILE}.tmp"));
    fs::write(
        &tmp,
        serde_json::to_string(status).map_err(io::Error::other)?,
    )?;
    fs::rename(&tmp, dir.join(STATUS_FILE))
}

fn agent(total: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(total))
        .timeout_connect(Some(Duration::from_secs(15)))
        .user_agent(format!(
            "axidps/{}",
            axidps_protocol::ident::build_version()
        ))
        .build()
        .into()
}

fn get(url: &str, total: Duration) -> Result<ureq::http::Response<ureq::Body>, UpdateError> {
    agent(total)
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(code) => UpdateError::Http(code),
            other => UpdateError::Network(other.to_string()),
        })
}

fn http_fetch(url: &str) -> Result<Vec<u8>, UpdateError> {
    let mut resp = get(url, Duration::from_secs(30))?;
    resp.body_mut()
        .with_config()
        .limit(32 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| UpdateError::Network(e.to_string()))
}

fn http_download(url: &str, out: &mut dyn Write) -> Result<(), UpdateError> {
    let mut resp = get(url, Duration::from_secs(1800))?;
    io::copy(&mut resp.body_mut().as_reader(), out)?;
    Ok(())
}

fn read_ui(dir: &Path) -> serde_json::Value {
    fs::read_to_string(dir.join("ui.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(serde_json::Value::Null)
}

/// `--check-update`: one check, printed and written; nothing is downloaded or applied.
pub fn check_once() -> std::process::ExitCode {
    let current = axidps_protocol::ident::build_version();
    let config = axidps_protocol::paths::config_dir();
    let beta = config
        .as_deref()
        .is_some_and(|d| beta_updates_enabled(&read_ui(d)));
    let (status, _) = check(current, Os::current(), beta, &http_fetch);
    if let Ok(text) = serde_json::to_string_pretty(&status) {
        println!("{text}");
    }
    if let Some(dir) = config
        && let Err(e) = write_status(&dir, &status)
    {
        eprintln!("axidps: cannot write {STATUS_FILE}: {e}");
    }
    std::process::ExitCode::SUCCESS
}

/// What the background thread reports.
enum Msg {
    Status(Status),
    /// A verified file for the release in the status.
    Ready(Status, Ready),
    /// Nothing new to say (the pending release is already downloaded).
    Idle,
}

/// A downloaded, verified installer waiting to be applied.
struct Ready {
    file: PathBuf,
    tag: String,
    /// Its SHA-256, checked again right before the apply.
    sha: String,
    /// The release's `compat.json` is in its verified `SHA256SUMS` and matches this build's
    /// in-game interfaces: it may install while the game runs.
    compat: bool,
}

struct Plan {
    os: Os,
    /// Whether an apply could happen (false on Linux outside an AppImage).
    can_apply: bool,
    current: String,
    auto: bool,
    /// Pre-releases are offered too (see [`pick_latest`]).
    beta: bool,
    managed: bool,
    /// The installed files are damaged: this version's own release is installed again too, also
    /// with automatic updates off (see [`pick_repair`]).
    repair: bool,
    /// The tag already downloaded and waiting.
    have: Option<String>,
    dir: PathBuf,
    sums_key: [u8; 32],
}

/// One background cycle: check, then (when allowed) download and verify.
fn cycle(plan: &Plan, fetch: Fetch, download: Download) -> Msg {
    let (mut status, release) = if plan.repair {
        check_with(&plan.current, fetch, |rs| {
            pick_repair(rs, &plan.current, plan.os, plan.beta, plan.auto)
        })
    } else {
        check(&plan.current, plan.os, plan.beta, fetch)
    };
    let Some(release) = release else {
        return Msg::Status(status);
    };
    if !plan.auto && !plan.repair {
        return Msg::Status(status);
    }
    if !plan.can_apply {
        return Msg::Status(status);
    }
    if plan.os == Os::Linux && plan.managed {
        status.state = State::ManagedByAxiom;
        return Msg::Status(status);
    }
    if plan.have.as_deref() == Some(release.tag.as_str()) {
        return Msg::Idle;
    }
    let verified: Result<(PathBuf, String, bool), UpdateError> = (|| {
        let asset = asset_for(&release, plan.os).ok_or(UpdateError::VerifyFailed)?;
        // Never apply an unverified file: no SHA256SUMS means no update.
        let sums = release
            .assets
            .iter()
            .find(|a| a.name == "SHA256SUMS")
            .ok_or(UpdateError::VerifyFailed)?;
        let sums = fetch(&sums.url)?;
        // Linux has nothing else to trust (no Authenticode), so SHA256SUMS must carry the offline
        // key's signature before any hash in it is used. Checked before the download.
        if plan.os == Os::Linux {
            let sig = match release.assets.iter().find(|a| a.name == SUMS_SIG) {
                Some(a) => Some(fetch(&a.url)?),
                None => None,
            };
            verify_sums_signature(&sums, sig.as_deref(), &plan.sums_key)?;
        }
        let sums = parse_sha256sums(&String::from_utf8_lossy(&sums));
        let file = download_verified(asset, &sums, &plan.dir, download)?;
        let sha = sums[&asset.name].clone();
        Ok((file, sha, compat_matches(&release, &sums, fetch)))
    })();
    match verified {
        Ok((file, sha, compat)) => Msg::Ready(
            status,
            Ready {
                file,
                tag: release.tag,
                sha,
                compat,
            },
        ),
        Err(e) => {
            eprintln!("axidps: update {} not installed: {e}", release.tag);
            status.state = match e {
                UpdateError::VerifyFailed | UpdateError::Unsigned(_) => State::VerifyFailed,
                _ => State::CheckFailed,
            };
            Msg::Status(status)
        }
    }
}

/// Whether `release` carries a [`crate::compat::ASSET`] that `sums` (already verified) vouches
/// for and that matches this build's in-game interfaces. Missing, unlisted, unreadable or
/// different: false, and the update waits for the game to close as before.
fn compat_matches(release: &Release, sums: &HashMap<String, String>, fetch: Fetch) -> bool {
    use crate::compat;
    let (Some(asset), Some(want)) = (
        release.assets.iter().find(|a| a.name == compat::ASSET),
        sums.get(compat::ASSET),
    ) else {
        return false;
    };
    let Ok(bytes) = fetch(&asset.url) else {
        return false;
    };
    let hex: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    hex.eq_ignore_ascii_case(want.trim()) && compat::matches(&bytes, &compat::current())
}

/// Where to download: beside the AppImage (same filesystem, so the swap is a rename) when that
/// folder is writable, else the config folder's `updates`.
fn download_dir(os: Os, appimage: Option<&Path>, config: &Path) -> PathBuf {
    if os == Os::Linux
        && let Some(parent) = appimage.and_then(Path::parent)
    {
        let probe = parent.join(format!(".axidps-write-test-{}", std::process::id()));
        if fs::File::create(&probe).is_ok() {
            let _ = fs::remove_file(&probe);
            eprintln!(
                "axidps: updates download beside the AppImage in {}",
                parent.display()
            );
            return parent.to_owned();
        }
        eprintln!(
            "axidps: {} is not writable; updates use the config folder",
            parent.display()
        );
    }
    config.join("updates")
}

/// The run loop's side of the updater: starts checks, receives results, applies.
pub struct Updater {
    config: Option<PathBuf>,
    appimage: Option<PathBuf>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    next_check: Instant,
    in_flight: bool,
    current: String,
    /// The last status reported; `None` until the first result, which is always written.
    status: Option<Status>,
    ready: Option<Ready>,
    next_wait: Instant,
    apply_blocked: bool,
    /// A check the user asked for; the next `tick` starts it.
    check_requested: bool,
    /// The installed files are damaged (see [`Updater::repair`]).
    repair: bool,
    /// The DLL in the game folder (the one a running game has loaded) is this build's.
    dll_current: bool,
    /// The running game has another version's DLL loaded (see [`Status::restart_game`]).
    restart_game: bool,
}

impl Updater {
    pub fn new(now: Instant) -> Updater {
        let config = axidps_protocol::paths::config_dir();
        let appimage = std::env::var_os("APPIMAGE").map(PathBuf::from);
        cleanup_stale(config.as_deref(), appimage.as_deref());
        Updater::with(config, appimage, now)
    }

    fn with(config: Option<PathBuf>, appimage: Option<PathBuf>, now: Instant) -> Updater {
        let (tx, rx) = channel();
        let current = axidps_protocol::ident::build_version().to_owned();
        Updater {
            config,
            appimage,
            tx,
            rx,
            next_check: now,
            in_flight: false,
            current,
            status: None,
            ready: None,
            next_wait: now,
            apply_blocked: false,
            check_requested: false,
            repair: false,
            dll_current: false,
            restart_game: false,
        }
    }

    /// Tells the updater whether the game folder's DLL is this build's (its version marker is
    /// [`axidps_protocol::ident::build_version`]). Only then do this build's interfaces describe
    /// the DLL a running game has loaded, so only then can **Update now** be offered.
    pub fn set_dll_current(&mut self, current: bool) {
        if self.dll_current == current {
            return;
        }
        self.dll_current = current;
        if let Some(s) = self.status.clone()
            && s.state == State::WaitingForGame
        {
            let update_now = self.can_update_now();
            self.set_status(Status { update_now, ..s });
        }
    }

    /// Tells the updater whether the running game has another version's DLL loaded, so the
    /// status can say a game restart finishes the update.
    pub fn set_restart_game(&mut self, restart: bool) {
        if self.restart_game == restart {
            return;
        }
        self.restart_game = restart;
        self.set_status(self.status_now());
    }

    /// Whether the waiting update may install while the game runs.
    fn can_update_now(&self) -> bool {
        self.dll_current && !self.apply_blocked && self.ready.as_ref().is_some_and(|r| r.compat)
    }

    /// **Update now** (the hub, through the `update-now` file): installs the waiting update
    /// although the game runs, when the status offers it. On success the process exits.
    pub fn apply_now(&mut self, now: Instant, supervisor: &mut Supervisor) {
        self.apply_now_with(now, supervisor, Os::current(), &apply_in_game);
    }

    /// `apply_now` with the platform and the apply step passed in.
    fn apply_now_with(&mut self, now: Instant, supervisor: &mut Supervisor, os: Os, apply: Apply) {
        self.receive(now);
        let offered = self
            .status
            .as_ref()
            .is_some_and(|s| s.state == State::WaitingForGame && s.update_now);
        if !offered || !self.can_update_now() {
            eprintln!("axidps: update now asked, but no update can install while the game runs");
            return;
        }
        eprintln!(
            "axidps: installing the update now, while the game runs; the game folder's DLL follows at the next game start"
        );
        self.try_apply_with(now, supervisor, os, false, apply);
    }

    /// Makes the next `tick` start a check now, as the timer would. Ignored while a check runs.
    #[cfg_attr(not(windows), allow(dead_code))] // only the Windows tray asks
    pub fn request_check(&mut self) {
        if !self.in_flight {
            self.check_requested = true;
        }
    }

    /// The installed files are damaged: fetches this version's release again (or a newer one)
    /// and installs it like an update, once the game is closed. Returns whether it will; not
    /// after several repairs of this version that didn't help.
    pub fn repair(&mut self) -> bool {
        let may = self
            .config
            .as_deref()
            .is_some_and(|c| crate::integrity::may_repair(c, &self.current));
        if may {
            self.repair = true;
            // Set directly, not through `request_check`: a check that is running doesn't know
            // about the repair, so another must follow it.
            self.check_requested = true;
        }
        may
    }

    /// The installed files are the ones the installer brought.
    pub fn intact(&self) {
        if let Some(c) = &self.config {
            crate::integrity::clear_repairs(c);
        }
    }

    fn set_status(&mut self, status: Status) {
        // Every status carries whether the game needs a restart, whatever made it.
        let status = Status {
            restart_game: self.restart_game,
            ..status
        };
        if self.status.as_ref() == Some(&status) {
            return;
        }
        if let Some(dir) = &self.config
            && let Err(e) = write_status(dir, &status)
        {
            eprintln!("axidps: cannot write {STATUS_FILE}: {e}");
        }
        self.status = Some(status);
    }

    /// Forgets the waiting file and deletes it.
    fn drop_ready(&mut self) {
        if let Some(r) = self.ready.take() {
            let _ = fs::remove_file(r.file);
        }
    }

    fn start_check(&mut self) {
        let Some(config) = self.config.clone() else {
            return;
        };
        self.in_flight = true;
        let os = Os::current();
        let ui = read_ui(&config);
        let plan = Plan {
            os,
            can_apply: os != Os::Linux || self.appimage.is_some(),
            current: self.current.clone(),
            auto: auto_update_enabled(&ui),
            beta: beta_updates_enabled(&ui),
            managed: self
                .appimage
                .as_deref()
                .is_some_and(|a| gear_lever_managed(a, &crate::run::home())),
            repair: self.repair,
            have: self.ready.as_ref().map(|r| r.tag.clone()),
            dir: download_dir(os, self.appimage.as_deref(), &config),
            sums_key: SUMS_PUBLIC_KEY,
        };
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(cycle(&plan, &http_fetch, &http_download));
        });
    }

    /// Called once per run-loop tick. Never blocks on the network.
    pub fn tick(&mut self, now: Instant, supervisor: &mut Supervisor) {
        self.receive(now);
        if !self.in_flight && (self.check_requested || now >= self.next_check) {
            self.check_requested = false;
            self.next_check = now + CHECK_EVERY;
            self.start_check();
        }
        if self.ready.is_some() && !self.apply_blocked && now >= self.next_wait {
            self.try_apply(now, supervisor);
        }
    }

    /// Applies an update that is waiting, now: the caller has seen the game close and is about
    /// to quit. On success the process exits; otherwise this returns.
    pub fn apply_pending(&mut self, now: Instant, supervisor: &mut Supervisor) {
        self.apply_pending_with(now, supervisor, Os::current(), &apply);
    }

    /// `apply_pending` with the platform and the apply step passed in.
    fn apply_pending_with(
        &mut self,
        now: Instant,
        supervisor: &mut Supervisor,
        os: Os,
        apply: Apply,
    ) {
        self.receive(now);
        if self.ready.is_some() && !self.apply_blocked {
            self.try_apply_with(now, supervisor, os, false, apply);
        }
    }

    /// Takes in the results of finished checks.
    fn receive(&mut self, now: Instant) {
        while let Ok(msg) = self.rx.try_recv() {
            self.in_flight = false;
            if self.repair
                && let Msg::Status(s) = &msg
                && matches!(s.state, State::CheckFailed | State::VerifyFailed)
            {
                self.next_check = now + REPAIR_RETRY;
            }
            match msg {
                Msg::Idle => {}
                // A failed check must not hide a file that is already waiting.
                Msg::Status(s) if self.ready.is_some() && s.state == State::CheckFailed => {}
                Msg::Status(s) => {
                    self.drop_ready();
                    self.set_status(s);
                }
                Msg::Ready(s, ready) => {
                    if let Some(old) = self.ready.replace(ready)
                        && Some(&old.file) != self.ready.as_ref().map(|r| &r.file)
                    {
                        let _ = fs::remove_file(old.file);
                    }
                    self.apply_blocked = false;
                    self.next_wait = now;
                    self.set_status(s);
                }
            }
        }
    }

    /// The status to report: the last one, or "up to date" before any result.
    fn status_now(&self) -> Status {
        self.status.clone().unwrap_or_else(|| Status {
            current: self.current.clone(),
            latest: None,
            state: State::UpToDate,
            update_now: false,
            restart_game: false,
        })
    }

    fn try_apply(&mut self, now: Instant, supervisor: &mut Supervisor) {
        self.try_apply_with(now, supervisor, Os::current(), gw2_running(), &apply);
    }

    /// `try_apply` with the platform, the game check and the apply step passed in.
    fn try_apply_with(
        &mut self,
        now: Instant,
        supervisor: &mut Supervisor,
        os: Os,
        game_running: bool,
        apply: Apply,
    ) {
        let Some(ready) = &self.ready else {
            return;
        };
        let (file, sha) = (ready.file.clone(), ready.sha.clone());
        let with = |s: Status, state| Status {
            state,
            update_now: false,
            restart_game: false,
            ..s
        };
        if os == Os::Linux && self.appimage.is_none() {
            eprintln!("axidps: not running from an AppImage; update downloaded but not applied");
            self.apply_blocked = true;
            self.set_status(with(self.status_now(), State::Available));
            return;
        }
        if game_running {
            self.next_wait = now + WAIT_RECHECK;
            let update_now = self.can_update_now();
            let waiting = with(self.status_now(), State::WaitingForGame);
            self.set_status(Status {
                update_now,
                ..waiting
            });
            return;
        }
        // The file sat in a user-writable folder: check it is still what was verified.
        let intact = verify_sha256(&file, &sha).unwrap_or(false) && signature_ok(&file);
        if !intact {
            eprintln!(
                "axidps: {} changed after it was verified; deleted",
                file.display()
            );
            self.drop_ready();
            self.set_status(with(self.status_now(), State::VerifyFailed));
            return;
        }
        if self.repair
            && let Some(c) = &self.config
            && let Err(e) = crate::integrity::count_repair(c, &self.current)
        {
            eprintln!("axidps: not repairing, the attempt can't be saved: {e}");
            self.apply_blocked = true;
            return;
        }
        self.set_status(with(self.status_now(), State::Applying));
        supervisor.shutdown();
        match apply(os, &file, self.appimage.as_deref()) {
            Ok(()) => std::process::exit(0),
            Err(e) => {
                // The children come back on the next tick.
                eprintln!("axidps: cannot apply the update: {e}");
                self.apply_blocked = true;
                self.set_status(with(self.status_now(), State::Available));
            }
        }
    }
}

/// The suffix of a file being written: our own, not `.part`, which browsers use for their
/// downloads (startup cleanup must not delete a download of the next AppImage).
const PART: &str = "axidps-part";

/// Deletes what an earlier run left behind: the config folder's `updates`, and half-finished
/// or unapplied downloads beside the AppImage.
fn cleanup_stale(config: Option<&Path>, appimage: Option<&Path>) {
    if let Some(config) = config {
        let _ = fs::remove_dir_all(config.join("updates"));
    }
    let Some(dir) = appimage.and_then(Path::parent) else {
        return;
    };
    let stale = Regex::new(r"(?i)^axidps.*\.AppImage\.(new|axidps-part)$").unwrap();
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    // Versions before `PART` wrote `.part`, which a browser downloading the next AppImage may
    // be writing right now: only one untouched for a day is ours.
    let legacy = Regex::new(r"(?i)^axidps.*\.AppImage\.part$").unwrap();
    let day = std::time::Duration::from_secs(24 * 3600);
    let old = |e: &fs::DirEntry| {
        e.metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > day))
    };
    for e in entries.flatten() {
        let Some(n) = e.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if stale.is_match(&n) || (legacy.is_match(&n) && old(&e)) {
            let _ = fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn publisher_matches_trimmed_name_by_hash() {
        let h: [u8; 32] = sha2::Sha256::digest(b"darkharasho").into();
        assert!(super::publisher_matches(" darkharasho ", &h));
        assert!(!super::publisher_matches("someone", &h));
        assert_eq!(super::hex32(&"ab".repeat(32)), [0xab; 32]);
    }

    fn test_pins() -> SignerPins {
        SignerPins {
            publisher_sha256: sha2::Sha256::digest(b"darkharasho").into(),
            ..SIGNER_PINS
        }
    }

    /// What the Windows check reads off a release installer's signature (rc.23), with a
    /// stand-in name.
    fn release_like() -> Signer {
        Signer {
            name: "darkharasho".into(),
            ekus: vec![
                "1.3.6.1.4.1.311.97.1.0".into(),
                "1.3.6.1.5.5.7.3.3".into(),
                IDENTITY_EKU.into(),
            ],
            chain_sha256: vec![
                [7; 32], // the short-lived leaf
                [8; 32], // "Microsoft ID Verified CS EOC CA 04": rotates, not pinned
                PCA_2021_SHA256,
                ID_VERIFICATION_ROOT_2020_SHA256,
            ],
        }
    }

    #[test]
    fn release_signer_is_trusted() {
        assert!(super::signer_trusted(&release_like(), &test_pins()));
    }

    #[test]
    fn signer_name_alone_is_not_enough() {
        let pins = test_pins();
        let mut other_ca = release_like();
        other_ca.chain_sha256 = vec![[7; 32], [8; 32], [9; 32]];
        assert!(!super::signer_trusted(&other_ca, &pins));

        let mut no_identity = release_like();
        no_identity.ekus.retain(|e| e != IDENTITY_EKU);
        assert!(!super::signer_trusted(&no_identity, &pins));

        let mut no_code_signing = release_like();
        no_code_signing.ekus.retain(|e| e != "1.3.6.1.5.5.7.3.3");
        assert!(!super::signer_trusted(&no_code_signing, &pins));

        let mut wrong_name = release_like();
        wrong_name.name = "someone".into();
        assert!(!super::signer_trusted(&wrong_name, &pins));
    }

    #[test]
    fn chain_anchor_must_be_above_the_leaf() {
        // A leaf whose own hash is a pinned CA is not a chain to that CA.
        let mut s = release_like();
        s.chain_sha256 = vec![PCA_2021_SHA256];
        assert!(!super::signer_trusted(&s, &test_pins()));
        s.chain_sha256.clear();
        assert!(!super::signer_trusted(&s, &test_pins()));
    }

    #[test]
    fn cross_signed_root_still_passes_through_the_pca() {
        let mut s = release_like();
        s.chain_sha256.truncate(3); // chain ends in some other root holding the same key
        s.chain_sha256.push([5; 32]);
        assert!(super::signer_trusted(&s, &test_pins()));
    }

    use super::*;
    use std::fs;
    use std::path::Path;

    thread_local! {
        /// What [`signature_ok`] answers on this test's thread.
        pub(super) static SIGNED: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    }

    fn rel(tag: &str, draft: bool, assets: &[&str]) -> String {
        let assets: Vec<String> = assets
            .iter()
            .map(|n| format!(r#"{{"name":"{n}","browser_download_url":"https://x/{tag}/{n}"}}"#))
            .collect();
        format!(
            r#"{{"tag_name":"{tag}","draft":{draft},"prerelease":false,"assets":[{}]}}"#,
            assets.join(",")
        )
    }

    fn releases() -> Vec<Release> {
        let both = [
            "axidps-Setup.exe",
            "axidps-x86_64.AppImage",
            "SHA256SUMS",
            "SHA256SUMS.sig",
        ];
        let json = format!(
            "[{},{},{},{}]",
            rel("v0.1.9", false, &both),
            rel("v0.2.0-rc.1", false, &both[..1]),
            rel("v0.2.0", false, &both[1..]),
            rel("v9.9.9", true, &both),
        );
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn pick_latest_orders_semver_and_skips_missing_asset() {
        let rs = releases();
        // Windows: only the rc has an installer, and a stable install takes rcs only when asked.
        assert!(pick_latest(&rs, "0.1.9", Os::Windows, false).is_none());
        assert_eq!(
            pick_latest(&rs, "0.1.9", Os::Windows, true).unwrap().tag,
            "v0.2.0-rc.1"
        );
        assert_eq!(
            pick_latest(&rs, "0.1.9", Os::Linux, false).unwrap().tag,
            "v0.2.0"
        );
    }

    #[test]
    fn pick_latest_channels_and_signatures() {
        let all = [
            "axidps-Setup.exe",
            "axidps.AppImage",
            "SHA256SUMS",
            "SHA256SUMS.sig",
        ];
        let unsigned = &all[..3];
        let rs: Vec<Release> = serde_json::from_str(&format!(
            "[{},{},{}]",
            rel("v1.0.0", false, &all),
            rel("v1.1.0-rc.1", false, &all),
            rel("v1.0.1", false, unsigned),
        ))
        .unwrap();
        // Stable stays stable; Linux skips the unsigned 1.0.1, Windows takes it.
        assert!(pick_latest(&rs, "1.0.0", Os::Linux, false).is_none());
        assert_eq!(
            pick_latest(&rs, "1.0.0", Os::Windows, false).unwrap().tag,
            "v1.0.1"
        );
        // Opted in, or already on a pre-release: test builds too.
        assert_eq!(
            pick_latest(&rs, "1.0.0", Os::Linux, true).unwrap().tag,
            "v1.1.0-rc.1"
        );
        assert_eq!(
            pick_latest(&rs, "0.2.0-rc.51", Os::Linux, false)
                .unwrap()
                .tag,
            "v1.1.0-rc.1"
        );
        // An rc tester reaches the stable release that follows.
        assert_eq!(
            pick_latest(&rs[..1], "0.2.0-rc.51", Os::Linux, false)
                .unwrap()
                .tag,
            "v1.0.0"
        );
    }

    #[test]
    fn beta_updates_setting() {
        assert!(!beta_updates_enabled(&serde_json::json!({})));
        assert!(!beta_updates_enabled(&serde_json::Value::Null));
        assert!(beta_updates_enabled(
            &serde_json::json!({"app":{"betaUpdates":true}})
        ));
    }

    #[test]
    fn nothing_newer_is_none() {
        let rs = releases();
        assert!(pick_latest(&rs, "0.2.0", Os::Linux, false).is_none());
        assert!(pick_latest(&[], "0.1.0", Os::Linux, false).is_none());
        let junk: Vec<Release> = serde_json::from_str(&format!(
            "[{}]",
            rel("nightly", false, &["axidps.AppImage"])
        ))
        .unwrap();
        assert!(pick_latest(&junk, "0.1.0", Os::Linux, false).is_none());
    }

    #[test]
    fn sha256sums_parse() {
        let m = parse_sha256sums("AB12  axidps-Setup.exe\ncd34 *axidps.AppImage\n\n");
        assert_eq!(m["axidps-Setup.exe"], "ab12");
        assert_eq!(m["axidps.AppImage"], "cd34");
        assert_eq!(m.len(), 2);
    }

    fn sha_hex(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn apply_rejects_bad_checksum_and_leaves_target() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("axidps.AppImage");
        fs::write(&target, b"old").unwrap();
        let asset = Asset {
            name: "axidps-new.AppImage".into(),
            url: "u".into(),
        };
        let write =
            |_: &str, w: &mut dyn std::io::Write| w.write_all(b"tampered").map_err(UpdateError::Io);
        let bad: HashMap<_, _> = [(asset.name.clone(), sha_hex(b"genuine"))].into();
        let r = download_verified(&asset, &bad, tmp.path(), &write);
        assert!(matches!(r, Err(UpdateError::VerifyFailed)));
        let missing = HashMap::new();
        let r = download_verified(&asset, &missing, tmp.path(), &write);
        assert!(matches!(r, Err(UpdateError::VerifyFailed)));
        assert_eq!(fs::read(&target).unwrap(), b"old");
        let left: Vec<_> = fs::read_dir(tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, vec![std::ffi::OsString::from("axidps.AppImage")]);
    }

    #[test]
    fn good_checksum_downloads() {
        let tmp = tempfile::tempdir().unwrap();
        let asset = Asset {
            name: "axidps-new.AppImage".into(),
            url: "u".into(),
        };
        let sums: HashMap<_, _> = [(asset.name.clone(), sha_hex(b"genuine"))].into();
        let write =
            |_: &str, w: &mut dyn std::io::Write| w.write_all(b"genuine").map_err(UpdateError::Io);
        let path = download_verified(&asset, &sums, tmp.path(), &write).unwrap();
        assert_eq!(fs::read(path).unwrap(), b"genuine");
    }

    #[test]
    fn bad_signature_is_rejected_and_deleted() {
        SIGNED.with(|s| s.set(false));
        let tmp = tempfile::tempdir().unwrap();
        let asset = Asset {
            name: "axidps-Setup.exe".into(),
            url: "u".into(),
        };
        let sums: HashMap<_, _> = [(asset.name.clone(), sha_hex(b"genuine"))].into();
        let write =
            |_: &str, w: &mut dyn std::io::Write| w.write_all(b"genuine").map_err(UpdateError::Io);
        let r = download_verified(&asset, &sums, tmp.path(), &write);
        assert!(matches!(r, Err(UpdateError::VerifyFailed)));
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
    }

    #[test]
    fn check_failure_is_status_not_panic() {
        let fetch = |_: &str| Err(UpdateError::Http(403));
        let (status, release) = check("0.1.9", Os::Linux, false, &fetch);
        assert_eq!(status.state, State::CheckFailed);
        assert_eq!(status.current, "0.1.9");
        assert!(release.is_none());
        let garbage = |_: &str| Ok(b"not json".to_vec());
        assert_eq!(
            check("0.1.9", Os::Linux, false, &garbage).0.state,
            State::CheckFailed
        );
    }

    #[test]
    fn check_reports_available_and_up_to_date() {
        let body = format!(
            "[{}]",
            rel("v0.2.0", false, &["axidps.AppImage", "SHA256SUMS.sig"])
        )
        .into_bytes();
        let fetch = |_: &str| Ok(body.clone());
        let (s, r) = check("0.1.9", Os::Linux, false, &fetch);
        assert_eq!(
            (s.state, s.latest.as_deref()),
            (State::Available, Some("0.2.0"))
        );
        assert_eq!(r.unwrap().tag, "v0.2.0");
        let (s, r) = check("0.2.0", Os::Linux, false, &fetch);
        assert_eq!(s.state, State::UpToDate);
        assert!(r.is_none());
    }

    #[test]
    fn auto_update_setting() {
        assert!(auto_update_enabled(&serde_json::json!({})));
        assert!(auto_update_enabled(&serde_json::Value::Null));
        assert!(!auto_update_enabled(
            &serde_json::json!({"app":{"autoUpdate":false}})
        ));
        assert!(auto_update_enabled(
            &serde_json::json!({"app":{"autoUpdate":true}})
        ));
    }

    #[test]
    fn gear_lever_path_rule() {
        let home = Path::new("/home/u");
        assert!(gear_lever_managed(
            Path::new("/home/u/AppImages/axidps-0.2.0.AppImage"),
            home
        ));
        assert!(!gear_lever_managed(
            Path::new("/home/u/Downloads/x.AppImage"),
            home
        ));
    }

    #[test]
    fn status_json_shape() {
        let s = Status {
            current: "0.1.9".into(),
            latest: Some("0.2.0".into()),
            state: State::WaitingForGame,
            update_now: true,
            restart_game: false,
        };
        assert_eq!(
            serde_json::to_string(&s).unwrap(),
            r#"{"current":"0.1.9","latest":"0.2.0","state":"waiting_for_game","update_now":true,"restart_game":false}"#
        );
    }

    #[test]
    fn status_file_is_written_atomically() {
        let tmp = tempfile::tempdir().unwrap();
        let s = Status {
            current: "1.0.0".into(),
            latest: None,
            state: State::UpToDate,
            update_now: false,
            restart_game: false,
        };
        write_status(tmp.path(), &s).unwrap();
        let text = fs::read_to_string(tmp.path().join("update-status.json")).unwrap();
        assert_eq!(
            text,
            r#"{"current":"1.0.0","latest":null,"state":"up_to_date","update_now":false,"restart_game":false}"#
        );
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    fn plan(dir: &Path, auto: bool, managed: bool) -> Plan {
        Plan {
            os: Os::Linux,
            can_apply: true,
            current: "0.1.9".into(),
            auto,
            beta: false,
            managed,
            repair: false,
            have: None,
            dir: dir.into(),
            sums_key: test_key().verifying_key().to_bytes(),
        }
    }

    /// A keypair made for the tests; the release key is never in the repo.
    fn test_key() -> ed25519_dalek::SigningKey {
        ed25519_dalek::SigningKey::from_bytes(&[7; 32])
    }

    /// `SHA256SUMS.sig` as `tools/sign-release` writes it: the signature in base64, one line.
    fn sign_sums(key: &ed25519_dalek::SigningKey, sums: &[u8]) -> Vec<u8> {
        use base64::Engine;
        use ed25519_dalek::Signer;
        let b64 = base64::engine::general_purpose::STANDARD.encode(key.sign(sums).to_bytes());
        format!("{b64}\n").into_bytes()
    }

    #[test]
    fn sums_signature_valid_is_accepted() {
        let key = test_key();
        let sums = b"ab12  axidps.AppImage\n";
        let pk = key.verifying_key().to_bytes();
        let sig = sign_sums(&key, sums);
        assert!(verify_sums_signature(sums, Some(&sig), &pk).is_ok());
    }

    #[test]
    fn sums_signature_tampered_sums_is_rejected() {
        let key = test_key();
        let pk = key.verifying_key().to_bytes();
        let sig = sign_sums(&key, b"ab12  axidps.AppImage\n");
        let tampered = b"cd34  axidps.AppImage\n";
        assert!(matches!(
            verify_sums_signature(tampered, Some(&sig), &pk),
            Err(UpdateError::Unsigned(_))
        ));
        // Even a byte the parser ignores counts: the signature covers the exact file.
        let extra = b"ab12  axidps.AppImage\n\n";
        assert!(verify_sums_signature(extra, Some(&sig), &pk).is_err());
    }

    #[test]
    fn sums_signature_missing_or_malformed_is_rejected() {
        let pk = test_key().verifying_key().to_bytes();
        let sums = b"ab12  axidps.AppImage\n";
        assert!(matches!(
            verify_sums_signature(sums, None, &pk),
            Err(UpdateError::Unsigned(_))
        ));
        for bad in [&b""[..], b"not base64!", b"AAAA"] {
            assert!(verify_sums_signature(sums, Some(bad), &pk).is_err());
        }
    }

    #[test]
    fn sums_signature_wrong_key_is_rejected() {
        let sums = b"ab12  axidps.AppImage\n";
        let sig = sign_sums(&test_key(), sums);
        let other = ed25519_dalek::SigningKey::from_bytes(&[9; 32]);
        let other_pk = other.verifying_key().to_bytes();
        assert!(verify_sums_signature(sums, Some(&sig), &other_pk).is_err());
        // The shipped key is not the test key, so a test-signed file never passes it.
        assert!(verify_sums_signature(sums, Some(&sig), &SUMS_PUBLIC_KEY).is_err());
    }

    /// What `tools/sign-release` (openssl) made from this SHA256SUMS with the test key's seed, so
    /// the tool and the client agree on the format.
    #[test]
    fn sign_release_output_verifies() {
        let sums = concat!(
            "9095bdb859308b62acf04036ffd4adfe366d7f737d276eb6c46ae434f3816c9b  axidps-0.2.0-Setup.exe\n",
            "e5e59d10f196504b6e08ac7785f84430a61e1558fd6246075a9566edaab2e814  axidps-0.2.0.AppImage\n",
        );
        let sig = concat!(
            "UH74JNDwHysRXf31N5wXiD8dWmPOVwvQbQCdfkGe5rbNLwxYsYS5XxFy84GqbFPDk6HOy3SbiPbSn3EGUNw6DA==", // public-check:ok
            "\n",
        );
        let pk = test_key().verifying_key().to_bytes();
        assert!(verify_sums_signature(sums.as_bytes(), Some(sig.as_bytes()), &pk).is_ok());
        assert_eq!(sign_sums(&test_key(), sums.as_bytes()), sig.as_bytes());
    }

    /// The release list, SHA256SUMS for `bits`, and (when given) that file's .sig.
    fn signed_fetch(sig: Option<Vec<u8>>) -> impl Fn(&str) -> Result<Vec<u8>, UpdateError> {
        let sums = format!("{}  axidps.AppImage\n", sha_hex(b"bits"));
        let mut assets = vec!["axidps.AppImage", "SHA256SUMS"];
        if sig.is_some() {
            assets.push("SHA256SUMS.sig");
        }
        let list = format!("[{}]", rel("v0.2.0", false, &assets));
        move |url: &str| {
            Ok(if url.ends_with("SHA256SUMS") {
                sums.clone().into_bytes()
            } else if url.ends_with("SHA256SUMS.sig") {
                sig.clone().expect("no .sig asset to fetch")
            } else {
                list.clone().into_bytes()
            })
        }
    }

    #[test]
    fn cycle_refuses_unsigned_or_badly_signed_sums_before_downloading() {
        let tmp = tempfile::tempdir().unwrap();
        let p = plan(tmp.path(), true, false);
        let state = |m: Msg| match m {
            Msg::Status(s) => s.state,
            _ => panic!("expected a status"),
        };
        // An unsigned release is not offered at all (see pick_latest_channels_and_signatures).
        let missing = signed_fetch(None);
        assert_eq!(state(cycle(&p, &missing, &never)), State::UpToDate);
        let wrong = ed25519_dalek::SigningKey::from_bytes(&[9; 32]);
        let sums = format!("{}  axidps.AppImage\n", sha_hex(b"bits"));
        let forged = signed_fetch(Some(sign_sums(&wrong, sums.as_bytes())));
        assert_eq!(state(cycle(&p, &forged, &never)), State::VerifyFailed);
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
    }

    fn never(_: &str, _: &mut dyn Write) -> Result<(), UpdateError> {
        panic!("must not download");
    }

    #[test]
    fn cycle_never_downloads_when_off_or_managed_or_unsummed() {
        let tmp = tempfile::tempdir().unwrap();
        let with_sums = format!(
            "[{}]",
            rel(
                "v0.2.0",
                false,
                &["axidps.AppImage", "SHA256SUMS", "SHA256SUMS.sig"]
            )
        );
        let no_sums = format!(
            "[{}]",
            rel("v0.2.0", false, &["axidps.AppImage", "SHA256SUMS.sig"])
        );
        let f1 = |_: &str| Ok(with_sums.clone().into_bytes());
        let f2 = |_: &str| Ok(no_sums.clone().into_bytes());
        let state = |m: Msg| match m {
            Msg::Status(s) => s.state,
            _ => panic!("expected a status"),
        };
        assert_eq!(
            state(cycle(&plan(tmp.path(), false, false), &f1, &never)),
            State::Available
        );
        assert_eq!(
            state(cycle(&plan(tmp.path(), true, true), &f1, &never)),
            State::ManagedByAxiom
        );
        assert_eq!(
            state(cycle(&plan(tmp.path(), true, false), &f2, &never)),
            State::VerifyFailed
        );
    }

    #[test]
    fn cycle_downloads_verified_file() {
        let tmp = tempfile::tempdir().unwrap();
        let sums = format!("{}  axidps.AppImage\n", sha_hex(b"bits"));
        let fetch = signed_fetch(Some(sign_sums(&test_key(), sums.as_bytes())));
        let dl = |_: &str, w: &mut dyn Write| w.write_all(b"bits").map_err(UpdateError::Io);
        let mut p = plan(tmp.path(), true, false);
        let Msg::Ready(s, ready) = cycle(&p, &fetch, &dl) else {
            panic!("expected Ready")
        };
        assert_eq!((s.state, ready.tag.as_str()), (State::Available, "v0.2.0"));
        assert_eq!(fs::read(&ready.file).unwrap(), b"bits");
        assert_eq!(ready.sha, sha_hex(b"bits"));
        p.have = Some("v0.2.0".into());
        assert!(matches!(cycle(&p, &fetch, &never), Msg::Idle));
    }

    #[test]
    fn repair_fetches_the_installed_version_again() {
        let tmp = tempfile::tempdir().unwrap();
        let sums = format!("{}  axidps.AppImage\n", sha_hex(b"bits"));
        let fetch = signed_fetch(Some(sign_sums(&test_key(), sums.as_bytes())));
        let dl = |_: &str, w: &mut dyn Write| w.write_all(b"bits").map_err(UpdateError::Io);
        let mut p = plan(tmp.path(), true, false);
        p.current = "0.2.0".into();
        // Up to date and intact: nothing to do.
        assert!(matches!(cycle(&p, &fetch, &never), Msg::Status(s) if s.state == State::UpToDate));
        // Damaged: the same version again, also with automatic updates off.
        p.repair = true;
        for auto in [true, false] {
            p.auto = auto;
            let Msg::Ready(_, ready) = cycle(&p, &fetch, &dl) else {
                panic!("expected Ready")
            };
            assert_eq!(ready.tag, "v0.2.0");
        }
        // A newer release repairs it too, but only when updates are on.
        p.current = "0.1.9".into();
        assert!(matches!(cycle(&p, &fetch, &never), Msg::Status(s) if s.state == State::UpToDate));
        p.auto = true;
        assert!(matches!(cycle(&p, &fetch, &dl), Msg::Ready(..)));
    }

    #[test]
    fn repair_waits_for_the_game_counts_and_gives_up() {
        let tmp = tempfile::tempdir().unwrap();
        let mut sup = Supervisor::new(vec![]);
        let now = Instant::now();
        let applied = std::cell::Cell::new(0);
        let apply = |_: Os, _: &Path, _: Option<&Path>| -> io::Result<()> {
            applied.set(applied.get() + 1);
            Err(io::Error::other("test: no exit"))
        };
        for n in 1..=3 {
            let mut u = ready_updater(tmp.path(), b"genuine");
            u.in_flight = true;
            assert!(u.repair() && u.check_requested);
            u.try_apply_with(now, &mut sup, Os::Linux, true, &no_apply);
            u.try_apply_with(now, &mut sup, Os::Linux, false, &apply);
            assert_eq!(applied.get(), n);
        }
        let mut u = ready_updater(tmp.path(), b"genuine");
        assert!(!u.repair());
        u.intact();
        assert!(u.repair());
        // A failed download is tried again soon, not in six hours.
        u.drop_ready();
        u.tx.send(Msg::Status(status(State::CheckFailed))).unwrap();
        u.receive(now);
        assert_eq!(u.next_check, now + REPAIR_RETRY);
    }

    #[test]
    fn cycle_skips_download_without_appimage() {
        let tmp = tempfile::tempdir().unwrap();
        let list = format!(
            "[{}]",
            rel(
                "v0.2.0",
                false,
                &["axidps.AppImage", "SHA256SUMS", "SHA256SUMS.sig"]
            )
        );
        let fetch = |_: &str| Ok(list.clone().into_bytes());
        let mut p = plan(tmp.path(), true, false);
        p.can_apply = false;
        let Msg::Status(s) = cycle(&p, &fetch, &never) else {
            panic!("expected a status")
        };
        assert_eq!(s.state, State::Available);
    }

    fn status(state: State) -> Status {
        Status {
            current: "0.1.9".into(),
            latest: Some("0.2.0".into()),
            state,
            update_now: false,
            restart_game: false,
        }
    }

    #[test]
    fn first_result_is_written_even_if_up_to_date() {
        let tmp = tempfile::tempdir().unwrap();
        let mut u = Updater::with(Some(tmp.path().into()), None, Instant::now());
        let s = Status {
            current: "0.2.0".into(),
            latest: None,
            state: State::UpToDate,
            update_now: false,
            restart_game: false,
        };
        u.set_status(s.clone());
        let text = fs::read_to_string(tmp.path().join(STATUS_FILE)).unwrap();
        assert!(text.contains(r#""state":"up_to_date""#));
        // A stale file from before the restart is replaced too.
        fs::write(tmp.path().join(STATUS_FILE), "old").unwrap();
        let mut u = Updater::with(Some(tmp.path().into()), None, Instant::now());
        u.set_status(s);
        assert!(
            fs::read_to_string(tmp.path().join(STATUS_FILE))
                .unwrap()
                .contains("up_to_date")
        );
    }

    #[test]
    fn request_check_starts_a_check_now_unless_one_is_running() {
        let t0 = Instant::now();
        let mut sup = Supervisor::new(Vec::new());
        // No config folder: a "check" starts nothing, but still restarts the 6 h timer.
        let mut u = Updater::with(None, None, t0);
        u.tick(t0, &mut sup);
        assert_eq!(u.next_check, t0 + CHECK_EVERY);
        let t1 = t0 + Duration::from_secs(1);
        u.tick(t1, &mut sup);
        assert_eq!(u.next_check, t0 + CHECK_EVERY);
        u.request_check();
        u.tick(t1, &mut sup);
        assert_eq!(u.next_check, t1 + CHECK_EVERY);
        // A request while a check runs is dropped, not queued.
        u.in_flight = true;
        u.request_check();
        u.in_flight = false;
        let t2 = t1 + Duration::from_secs(1);
        u.tick(t2, &mut sup);
        assert_eq!(u.next_check, t1 + CHECK_EVERY);
    }

    fn ready_updater(tmp: &Path, content: &[u8]) -> Updater {
        let file = tmp.join("axidps.AppImage.new");
        fs::write(&file, content).unwrap();
        let mut u = Updater::with(
            Some(tmp.into()),
            Some(tmp.join("axidps.AppImage")),
            Instant::now(),
        );
        u.ready = Some(Ready {
            file,
            tag: "v0.2.0".into(),
            sha: sha_hex(b"genuine"),
            compat: true,
        });
        u.set_status(status(State::Available));
        u
    }

    /// The apply step of a test that must not apply.
    fn no_apply(_: Os, _: &Path, _: Option<&Path>) -> io::Result<()> {
        panic!("must not apply")
    }

    #[test]
    fn update_now_is_offered_only_when_the_release_and_the_dll_match() {
        let tmp = tempfile::tempdir().unwrap();
        let mut sup = Supervisor::new(vec![]);
        let now = Instant::now();
        let offered = |u: &Updater| {
            let s = u.status.as_ref().unwrap();
            (s.state, s.update_now)
        };
        // A matching release, but the game folder's DLL is not this build's: not offered.
        let mut u = ready_updater(tmp.path(), b"genuine");
        u.try_apply_with(now, &mut sup, Os::Linux, true, &no_apply);
        assert_eq!(offered(&u), (State::WaitingForGame, false));
        // The DLL turns out to be this build's: offered at once, and written for the hub.
        u.set_dll_current(true);
        assert_eq!(offered(&u), (State::WaitingForGame, true));
        let text = fs::read_to_string(tmp.path().join(STATUS_FILE)).unwrap();
        assert!(text.contains(r#""update_now":true"#), "{text}");
        u.set_dll_current(false);
        assert_eq!(offered(&u), (State::WaitingForGame, false));
        // The release's compat record is missing or different: never offered.
        u.set_dll_current(true);
        u.ready.as_mut().unwrap().compat = false;
        u.try_apply_with(now, &mut sup, Os::Linux, true, &no_apply);
        assert_eq!(offered(&u), (State::WaitingForGame, false));
        // Not waiting for the game: nothing to offer.
        let mut idle = Updater::with(Some(tmp.path().into()), None, now);
        idle.set_dll_current(true);
        assert!(idle.status.is_none());
    }

    #[test]
    fn restart_game_is_written_and_kept_through_later_statuses() {
        let tmp = tempfile::tempdir().unwrap();
        let mut u = Updater::with(Some(tmp.path().into()), None, Instant::now());
        // After Update now the game still runs the older DLL: written for the hub at once.
        u.set_restart_game(true);
        let text = fs::read_to_string(tmp.path().join(STATUS_FILE)).unwrap();
        assert!(text.contains(r#""restart_game":true"#), "{text}");
        // A check's result keeps it.
        u.set_status(status(State::UpToDate));
        assert!(u.status.as_ref().unwrap().restart_game);
        // The game restarted with this build's DLL: cleared and written.
        u.set_restart_game(false);
        assert!(!u.status.as_ref().unwrap().restart_game);
        let text = fs::read_to_string(tmp.path().join(STATUS_FILE)).unwrap();
        assert!(text.contains(r#""restart_game":false"#), "{text}");
        // Never set: nothing written.
        let mut idle = Updater::with(Some(tmp.path().into()), None, Instant::now());
        idle.set_restart_game(false);
        assert!(idle.status.is_none());
    }

    #[test]
    fn update_now_applies_with_the_game_running_only_when_offered() {
        let tmp = tempfile::tempdir().unwrap();
        let mut sup = Supervisor::new(vec![]);
        let now = Instant::now();
        // Not offered (the DLL is not this build's): the request is ignored.
        let mut u = ready_updater(tmp.path(), b"genuine");
        u.try_apply_with(now, &mut sup, Os::Linux, true, &no_apply);
        u.apply_now_with(now, &mut sup, Os::Linux, &no_apply);
        assert_eq!(u.status.as_ref().unwrap().state, State::WaitingForGame);
        // Offered: applied although the game still runs.
        u.set_dll_current(true);
        let applied = std::cell::Cell::new(false);
        let apply = |_: Os, f: &Path, _: Option<&Path>| -> io::Result<()> {
            applied.set(f.exists());
            Err(io::Error::other("test: no exit"))
        };
        u.apply_now_with(now, &mut sup, Os::Linux, &apply);
        assert!(applied.get());
        // A failed apply is not offered again.
        let s = u.status.as_ref().unwrap();
        assert_eq!((s.state, s.update_now), (State::Available, false));
        u.apply_now_with(now, &mut sup, Os::Linux, &no_apply);
        // A tampered file is still refused.
        let tmp2 = tempfile::tempdir().unwrap();
        let mut t = ready_updater(tmp2.path(), b"tampered");
        t.set_dll_current(true);
        t.try_apply_with(now, &mut sup, Os::Linux, true, &no_apply);
        assert!(t.status.as_ref().unwrap().update_now);
        t.apply_now_with(now, &mut sup, Os::Linux, &no_apply);
        assert_eq!(t.status.unwrap().state, State::VerifyFailed);
    }

    /// The release list with a `compat.json`, its SHA256SUMS (signed) listing `listed` as the
    /// record's hash, and the record `served`.
    fn compat_fetch(
        served: Vec<u8>,
        listed: Option<String>,
    ) -> impl Fn(&str) -> Result<Vec<u8>, UpdateError> {
        let mut sums = format!("{}  axidps.AppImage\n", sha_hex(b"bits"));
        if let Some(h) = listed {
            sums.push_str(&format!("{h}  compat.json\n"));
        }
        let sig = sign_sums(&test_key(), sums.as_bytes());
        let list = format!(
            "[{}]",
            rel(
                "v0.2.0",
                false,
                &[
                    "axidps.AppImage",
                    "SHA256SUMS",
                    "SHA256SUMS.sig",
                    "compat.json"
                ]
            )
        );
        move |url: &str| {
            Ok(if url.ends_with("SHA256SUMS") {
                sums.clone().into_bytes()
            } else if url.ends_with("SHA256SUMS.sig") {
                sig.clone()
            } else if url.ends_with("compat.json") {
                served.clone()
            } else {
                list.clone().into_bytes()
            })
        }
    }

    #[test]
    fn cycle_reads_the_compat_record_through_sha256sums() {
        let dl = |_: &str, w: &mut dyn Write| w.write_all(b"bits").map_err(UpdateError::Io);
        let compat_of = |fetch: &dyn Fn(&str) -> Result<Vec<u8>, UpdateError>| {
            let tmp = tempfile::tempdir().unwrap();
            match cycle(&plan(tmp.path(), true, false), fetch, &dl) {
                Msg::Ready(_, r) => r.compat,
                _ => panic!("expected Ready"),
            }
        };
        let ours = serde_json::to_vec(&crate::compat::current()).unwrap();
        let mut other = crate::compat::current();
        *other.interfaces.get_mut("overlay").unwrap() += 1;
        let other = serde_json::to_vec(&other).unwrap();
        // Listed and the same interfaces.
        assert!(compat_of(&compat_fetch(ours.clone(), Some(sha_hex(&ours)))));
        // Not listed in SHA256SUMS, or not the listed bytes: not trusted.
        assert!(!compat_of(&compat_fetch(ours.clone(), None)));
        assert!(!compat_of(&compat_fetch(ours.clone(), Some(sha_hex(b"x")))));
        // Listed, but other interfaces.
        assert!(!compat_of(&compat_fetch(
            other.clone(),
            Some(sha_hex(&other))
        )));
        // A release without the asset at all (every release before this one).
        let sums = format!("{}  axidps.AppImage\n", sha_hex(b"bits"));
        let plain = signed_fetch(Some(sign_sums(&test_key(), sums.as_bytes())));
        assert!(!compat_of(&plain));
    }

    #[test]
    fn tampered_ready_file_is_not_applied() {
        let tmp = tempfile::tempdir().unwrap();
        let mut u = ready_updater(tmp.path(), b"tampered");
        let mut sup = Supervisor::new(vec![]);
        let apply = |_: Os, _: &Path, _: Option<&Path>| -> io::Result<()> {
            panic!("a tampered file must not be applied")
        };
        u.try_apply_with(Instant::now(), &mut sup, Os::Linux, false, &apply);
        assert!(u.ready.is_none());
        assert!(!tmp.path().join("axidps.AppImage.new").exists());
        assert_eq!(u.status.unwrap().state, State::VerifyFailed);
    }

    #[test]
    fn intact_ready_file_is_applied_and_waits_for_the_game() {
        let tmp = tempfile::tempdir().unwrap();
        let mut u = ready_updater(tmp.path(), b"genuine");
        let mut sup = Supervisor::new(vec![]);
        let never_apply =
            |_: Os, _: &Path, _: Option<&Path>| -> io::Result<()> { panic!("game runs") };
        u.try_apply_with(Instant::now(), &mut sup, Os::Linux, true, &never_apply);
        assert_eq!(u.status.as_ref().unwrap().state, State::WaitingForGame);
        let seen = std::cell::Cell::new(false);
        let fail = |_: Os, f: &Path, _: Option<&Path>| -> io::Result<()> {
            seen.set(f.exists());
            Err(io::Error::other("no"))
        };
        u.try_apply_with(Instant::now(), &mut sup, Os::Linux, false, &fail);
        assert!(seen.get());
        assert_eq!(u.status.unwrap().state, State::Available);
    }

    #[test]
    fn pending_update_is_applied_at_once_when_the_game_has_closed() {
        let tmp = tempfile::tempdir().unwrap();
        let mut u = ready_updater(tmp.path(), b"genuine");
        let mut sup = Supervisor::new(vec![]);
        let now = Instant::now();
        // Waiting for the game: the next try would only be after WAIT_RECHECK.
        u.try_apply_with(
            now,
            &mut sup,
            Os::Linux,
            true,
            &|_: Os, _: &Path, _: Option<&Path>| panic!("game runs"),
        );
        let applied = std::cell::Cell::new(false);
        let apply = |_: Os, _: &Path, _: Option<&Path>| -> io::Result<()> {
            applied.set(true);
            Err(io::Error::other("test: no exit"))
        };
        u.apply_pending_with(now, &mut sup, Os::Linux, &apply);
        assert!(applied.get());
        // Nothing waiting: nothing applied.
        let mut idle = Updater::with(Some(tmp.path().into()), None, now);
        idle.apply_pending_with(
            now,
            &mut sup,
            Os::Linux,
            &|_: Os, _: &Path, _: Option<&Path>| panic!("nothing to apply"),
        );
    }

    #[test]
    fn appimage_target_follows_the_version_name() {
        let dir = Path::new("/apps");
        assert_eq!(
            appimage_target(
                &dir.join("axidps-0.2.0.AppImage"),
                "axidps-0.3.0-rc.1.AppImage"
            ),
            dir.join("axidps-0.3.0-rc.1.AppImage")
        );
        // A name the user chose is kept.
        assert_eq!(
            appimage_target(&dir.join("axidps.AppImage"), "axidps-0.3.0.AppImage"),
            dir.join("axidps.AppImage")
        );
        // An asset name that is not a plain versioned file name is never used as a path.
        assert_eq!(
            appimage_target(
                &dir.join("axidps-0.2.0.AppImage"),
                "../axidps-0.3.0.AppImage"
            ),
            dir.join("axidps-0.2.0.AppImage")
        );
    }

    #[cfg(unix)]
    #[test]
    fn linux_update_starts_the_renamed_appimage_and_removes_the_old() {
        let tmp = tempfile::tempdir().unwrap();
        let seen = tmp.path().join("args");
        let old = tmp.path().join("axidps-0.2.0.AppImage");
        fs::write(&old, b"old").unwrap();
        // The "new AppImage" records how it was started.
        let new = tmp.path().join("axidps-0.3.0.AppImage.new");
        fs::write(
            &new,
            format!("#!/bin/sh\necho \"$0 $*\" > {}\n", seen.display()),
        )
        .unwrap();
        replace_appimage(&new, &old, &["--x".into()]).unwrap();
        let target = tmp.path().join("axidps-0.3.0.AppImage");
        assert!(target.exists());
        assert!(!old.exists());
        assert!(!new.exists());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !fs::read_to_string(&seen).is_ok_and(|t| t.ends_with('\n')) {
            assert!(Instant::now() < deadline, "the new AppImage never ran");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            fs::read_to_string(&seen).unwrap().trim(),
            format!("{} --x --after-update", target.display())
        );
    }

    /// A descriptor inherited without close-on-exec, as the AppImage runtime's keepalive pipe.
    #[cfg(unix)]
    fn inheritable_fd() -> i32 {
        let mut fds = [0; 2];
        // SAFETY: pipe(2) fills two descriptors; plain pipe() sets no close-on-exec.
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        unsafe { libc::close(fds[1]) };
        fds[0]
    }

    #[cfg(unix)]
    #[test]
    fn inherited_descriptors_are_marked_close_on_exec() {
        for mark in [cloexec_from as fn(i32), cloexec_from_proc] {
            let fd = inheritable_fd();
            mark(fd);
            // SAFETY: fcntl/close on the descriptor this test owns.
            unsafe {
                assert_ne!(libc::fcntl(fd, libc::F_GETFD) & libc::FD_CLOEXEC, 0);
                libc::close(fd);
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_new_appimage_does_not_inherit_the_old_runtime_pipe() {
        let tmp = tempfile::tempdir().unwrap();
        let seen = tmp.path().join("fds");
        let old = tmp.path().join("axidps-0.2.0.AppImage");
        fs::write(&old, b"old").unwrap();
        let fd = inheritable_fd();
        // Compare what the number points at, not whether it exists: dash keeps the script it
        // reads on fd 10 or above, so the same number can be open in the child for its own use.
        let pipe = fs::read_link(format!("/proc/self/fd/{fd}")).unwrap();
        let new = tmp.path().join("axidps-0.3.0.AppImage.new");
        fs::write(
            &new,
            format!(
                "#!/bin/sh\n[ \"$(readlink /proc/$$/fd/{fd})\" = '{1}' ] && echo has > {0} || echo none > {0}\n",
                seen.display(),
                pipe.display()
            ),
        )
        .unwrap();
        replace_appimage(&new, &old, &[]).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !fs::read_to_string(&seen).is_ok_and(|t| t.ends_with('\n')) {
            assert!(Instant::now() < deadline, "the new AppImage never ran");
            std::thread::sleep(Duration::from_millis(20));
        }
        // SAFETY: closing the descriptor this test owns.
        unsafe { libc::close(fd) };
        assert_eq!(fs::read_to_string(&seen).unwrap().trim(), "none");
    }

    #[cfg(unix)]
    #[test]
    fn linux_update_that_cannot_start_keeps_the_old_appimage() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join("axidps-0.2.0.AppImage");
        fs::write(&old, b"old").unwrap();
        // Not a runnable file: the start fails.
        let new = tmp.path().join("axidps-0.3.0.AppImage.new");
        fs::write(&new, b"\x7fELF broken").unwrap();
        assert!(replace_appimage(&new, &old, &[]).is_err());
        assert_eq!(fs::read(&old).unwrap(), b"old");
        assert!(!tmp.path().join("axidps-0.3.0.AppImage").exists());
    }

    #[test]
    fn startup_cleanup_removes_leftovers() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = tmp.path().join("cfg");
        fs::create_dir_all(cfg.join("updates")).unwrap();
        fs::write(cfg.join("updates/axidps-Setup.exe"), b"x").unwrap();
        let app = tmp.path().join("axidps.AppImage");
        for n in [
            "axidps.AppImage",
            "axidps-0.2.0.AppImage.new",
            "axidps.AppImage.axidps-part",
            // A browser's download in progress, not ours.
            "axidps-0.4.0.AppImage.part",
            "other.new",
        ] {
            fs::write(tmp.path().join(n), b"x").unwrap();
        }
        // An older version's own partial download: long untouched, so not a browser's.
        let legacy = tmp.path().join("axidps-0.3.0.AppImage.part");
        let two_days = std::time::Duration::from_secs(2 * 24 * 3600);
        fs::File::create(&legacy)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - two_days)
            .unwrap();
        cleanup_stale(Some(&cfg), Some(&app));
        assert!(!cfg.join("updates").exists());
        let mut left: Vec<_> = fs::read_dir(tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "axidps-0.4.0.AppImage.part",
                "axidps.AppImage",
                "cfg",
                "other.new"
            ]
        );
    }
}
