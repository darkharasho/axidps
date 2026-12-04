//! Log file naming and atomic writing.

use std::io;
use std::path::{Path, PathBuf};

/// `YYYYMMDD-HHMMSS` from the local fight-end time.
pub fn log_file_stem(end_local: chrono::NaiveDateTime) -> String {
    end_local.format("%Y%m%d-%H%M%S").to_string()
}

/// `<documents>/Guild Wars 2/axidps/logs`, axidps's own log folder.
pub fn default_log_dir(documents: &Path) -> PathBuf {
    axidps_protocol::paths::log_dir_in(documents)
}

/// `<documents>/Guild Wars 2/addons/arcdps/arcdps.cbtlogs`, where older versions saved logs.
pub fn legacy_log_dir(documents: &Path) -> PathBuf {
    axidps_protocol::paths::legacy_log_dir_in(documents)
}

/// Write `<stem>.zevtc` into `dir` atomically (temp file, sync, rename),
/// never overwriting: a taken name gets `_2`, `_3`, ... Returns the final path.
pub fn write_log_atomic(dir: &Path, stem: &str, evtc: &[u8]) -> io::Result<PathBuf> {
    write_log_atomic_with(dir, stem, evtc, |_| None)
}

/// [`write_log_atomic`], with `beside` run on the log's final path once its bytes are on disk
/// under the temp name, just before the rename that makes the `.zevtc` appear. That rename is
/// the very last step, so a file `beside` writes next to the log is complete before any
/// watcher can see the log. `beside` returns the file it wrote, if any: when the log then
/// can't be renamed into place, that file is removed too, so it never outlives its log.
pub fn write_log_atomic_with(
    dir: &Path,
    stem: &str,
    evtc: &[u8],
    beside: impl FnOnce(&Path) -> Option<PathBuf>,
) -> io::Result<PathBuf> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let mut final_stem = stem.to_string();
    let mut n = 1u32;
    while dir.join(format!("{final_stem}.zevtc")).exists() {
        n += 1;
        final_stem = format!("{stem}_{n}");
    }
    let dest = dir.join(format!("{final_stem}.zevtc"));
    // Watchers only react to files created or renamed into place, and must
    // never see a partial file: write under a non-.zevtc name, then rename.
    let tmp = dir.join(format!("{final_stem}.zevtc.tmp"));
    let written = std::fs::File::create(&tmp).and_then(|mut f| {
        f.write_all(&crate::zevtc(&final_stem, evtc))?;
        f.sync_all()
    });
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    let companion = beside(&dest);
    match std::fs::rename(&tmp, &dest) {
        Ok(()) => Ok(dest),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            if let Some(c) = companion {
                let _ = std::fs::remove_file(c);
            }
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unzevtc;

    #[test]
    fn stem_format() {
        let t = chrono::NaiveDate::from_ymd_opt(2026, 11, 18)
            .unwrap()
            .and_hms_opt(20, 6, 1)
            .unwrap();
        assert_eq!(log_file_stem(t), "20261118-200601");
    }

    #[test]
    fn default_dir() {
        assert_eq!(
            default_log_dir(Path::new("/d")),
            Path::new("/d/Guild Wars 2/axidps/logs")
        );
        assert_eq!(
            legacy_log_dir(Path::new("/d")),
            Path::new("/d/Guild Wars 2/addons/arcdps/arcdps.cbtlogs")
        );
    }

    #[test]
    fn atomic_write_creates_dir_and_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("a/b");
        let p = write_log_atomic(&dir, "20261118-200601", b"EVTC").unwrap();
        assert_eq!(p, dir.join("20261118-200601.zevtc"));
        assert!(p.exists());
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, vec!["20261118-200601.zevtc"]);
        assert_eq!(unzevtc(&std::fs::read(&p).unwrap()).unwrap(), b"EVTC");
    }

    #[test]
    fn atomic_write_never_overwrites() {
        let tmp = tempfile::tempdir().unwrap();
        let p1 = write_log_atomic(tmp.path(), "20261118-200601", b"EVTC1").unwrap();
        let p2 = write_log_atomic(tmp.path(), "20261118-200601", b"EVTC2").unwrap();
        assert_eq!(p1, tmp.path().join("20261118-200601.zevtc"));
        assert_eq!(p2, tmp.path().join("20261118-200601_2.zevtc"));
        assert_eq!(unzevtc(&std::fs::read(&p1).unwrap()).unwrap(), b"EVTC1");
        assert_eq!(unzevtc(&std::fs::read(&p2).unwrap()).unwrap(), b"EVTC2");
    }

    #[test]
    fn beside_runs_before_the_log_appears_with_its_final_name() {
        let tmp = tempfile::tempdir().unwrap();
        write_log_atomic(tmp.path(), "20261118-200601", b"EVTC1").unwrap();
        let mut seen = None;
        let p = write_log_atomic_with(tmp.path(), "20261118-200601", b"EVTC2", |dest| {
            // The final name, `_2` and all, while only the temp file holds the log.
            assert!(!dest.exists());
            assert!(tmp.path().join("20261118-200601_2.zevtc.tmp").exists());
            seen = Some(dest.to_owned());
            let side = dest.with_extension("side");
            std::fs::write(&side, b"x").unwrap();
            Some(side)
        })
        .unwrap();
        assert_eq!(p, tmp.path().join("20261118-200601_2.zevtc"));
        assert_eq!(seen.as_deref(), Some(p.as_path()));
        assert!(tmp.path().join("20261118-200601_2.side").exists());
        assert!(!tmp.path().join("20261118-200601_2.zevtc.tmp").exists());
    }

    #[test]
    fn a_log_that_cannot_appear_takes_its_companion_with_it() {
        let tmp = tempfile::tempdir().unwrap();
        let side = tmp.path().join("20261118-200601.side");
        let r = write_log_atomic_with(tmp.path(), "20261118-200601", b"EVTC", |dest| {
            std::fs::write(&side, b"x").unwrap();
            // Something takes the log's name before the rename: a folder can't be replaced.
            std::fs::create_dir(dest).unwrap();
            std::fs::write(dest.join("keep"), b"x").unwrap();
            Some(side.clone())
        });
        assert!(r.is_err());
        assert!(!side.exists());
        assert!(!tmp.path().join("20261118-200601.zevtc.tmp").exists());
    }
}
