//! Whether the installed files are the ones the installer brought. An install cut short (the PC
//! shut down, an antivirus stepped in) can leave files that are missing or damaged, and the
//! updater alone never notices: the version already matches. The installer writes [`MANIFEST`]
//! before any other file, so whatever it didn't get to no longer matches it.

use std::io;
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use crate::update::{parse_sha256sums, verify_sha256};

/// Beside `axidps.exe`: `sha256sum` lines for every installed file, `/`-separated. Written by
/// release.yml; local builds have none.
pub const MANIFEST: &str = "files.sha256";
/// How long damage must last before it is reported: an install may still be copying files.
const RECHECK_AFTER: Duration = Duration::from_secs(60);
/// Repairs of one version before giving up: something keeps breaking the files.
const MAX_REPAIRS: u32 = 3;
/// In the config folder: `<version> <repairs started>`.
const REPAIRS_FILE: &str = "repairs.txt";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    /// No manifest: a local build, or an install from before there was one.
    Unknown,
    Intact,
    /// The files that are missing or differ, sorted.
    Damaged(Vec<String>),
}

pub fn check(dir: &Path) -> Check {
    let bytes = match std::fs::read(dir.join(MANIFEST)) {
        Ok(b) => b,
        Err(_) => return Check::Unknown,
    };
    let sums = parse_sha256sums(&String::from_utf8_lossy(&bytes));
    let is_hash = |h: &String| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit());
    if sums.is_empty() || !sums.values().all(is_hash) {
        // The manifest itself was cut short.
        return Check::Damaged(vec![MANIFEST.to_owned()]);
    }
    let mut bad: Vec<String> = sums
        .into_iter()
        .filter(|(name, hash)| match verify_sha256(&dir.join(name), hash) {
            Ok(same) => !same,
            Err(e) => !in_use(&e),
        })
        .map(|(name, _)| name)
        .collect();
    if bad.is_empty() {
        return Check::Intact;
    }
    bad.sort();
    Check::Damaged(bad)
}

/// Another program has the file open or keeps us out: that says nothing about its contents.
fn in_use(e: &io::Error) -> bool {
    const SHARING_VIOLATION: i32 = 32;
    e.kind() == io::ErrorKind::PermissionDenied
        || (cfg!(windows) && e.raw_os_error() == Some(SHARING_VIOLATION))
}

/// Checks `dir` on its own thread and sends one result; damage only once a second look a minute
/// later still finds some.
pub fn check_in_background(dir: &Path) -> Receiver<Check> {
    let (tx, rx) = channel();
    let dir = dir.to_owned();
    std::thread::spawn(move || {
        let mut found = check(&dir);
        if matches!(found, Check::Damaged(_)) {
            std::thread::sleep(RECHECK_AFTER);
            found = check(&dir);
        }
        let _ = tx.send(found);
    });
    rx
}

fn repairs(config: &Path, version: &str) -> u32 {
    std::fs::read_to_string(config.join(REPAIRS_FILE))
        .ok()
        .and_then(|t| {
            let (v, n) = t.trim().split_once(' ')?;
            (v == version).then(|| n.parse().ok())?
        })
        .unwrap_or(0)
}

/// Whether `version` may be installed over itself once more.
pub fn may_repair(config: &Path, version: &str) -> bool {
    repairs(config, version) < MAX_REPAIRS
}

/// Counts a repair of `version` that is about to start. An error means it can't be counted, so
/// it must not start: it could repeat forever.
pub fn count_repair(config: &Path, version: &str) -> io::Result<()> {
    let n = repairs(config, version) + 1;
    std::fs::write(config.join(REPAIRS_FILE), format!("{version} {n}\n"))
}

/// The files are fine: later damage gets all its repairs again.
pub fn clear_repairs(config: &Path) {
    let _ = std::fs::remove_file(config.join(REPAIRS_FILE));
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::fs;

    fn install(files: &[(&str, &[u8])]) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let mut manifest = String::new();
        for (name, body) in files {
            let path = tmp.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, body).unwrap();
            let hex: String = Sha256::digest(body)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            // Git Bash's sha256sum writes the `*` form.
            manifest.push_str(&format!("{hex} *{name}\n"));
        }
        fs::write(tmp.path().join(MANIFEST), manifest).unwrap();
        tmp
    }

    #[test]
    fn finds_missing_and_changed_files() {
        let tmp = install(&[
            ("axidps.exe", b"app"),
            ("overlay/axidps-overlay.exe", b"host"),
            ("overlay/page/a b.js", b"page"),
        ]);
        assert_eq!(check(tmp.path()), Check::Intact);
        // The right size but zeroed, as a power cut leaves it.
        fs::write(tmp.path().join("overlay/axidps-overlay.exe"), [0; 4]).unwrap();
        fs::remove_file(tmp.path().join("overlay/page/a b.js")).unwrap();
        assert_eq!(
            check(tmp.path()),
            Check::Damaged(vec![
                "overlay/axidps-overlay.exe".into(),
                "overlay/page/a b.js".into()
            ])
        );
    }

    #[test]
    fn no_manifest_is_unknown_and_a_broken_one_is_damage() {
        let tmp = install(&[("axidps.exe", b"app")]);
        let manifest = tmp.path().join(MANIFEST);
        let text = fs::read(&manifest).unwrap();
        let broken = Check::Damaged(vec![MANIFEST.into()]);
        for bad in [&b""[..], &[0; 80], &text[10..]] {
            fs::write(&manifest, bad).unwrap();
            assert_eq!(check(tmp.path()), broken);
        }
        fs::remove_file(&manifest).unwrap();
        assert_eq!(check(tmp.path()), Check::Unknown);
    }

    #[test]
    fn repairs_of_one_version_are_limited() {
        let tmp = tempfile::tempdir().unwrap();
        for _ in 0..MAX_REPAIRS {
            assert!(may_repair(tmp.path(), "1.0.0"));
            count_repair(tmp.path(), "1.0.0").unwrap();
        }
        assert!(!may_repair(tmp.path(), "1.0.0"));
        assert!(may_repair(tmp.path(), "1.0.1"));
        clear_repairs(tmp.path());
        assert!(may_repair(tmp.path(), "1.0.0"));
    }
}
