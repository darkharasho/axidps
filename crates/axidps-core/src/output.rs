//! Where logs go, and writing one fight.

use std::io;
use std::path::{Path, PathBuf};

use axidps_evtc::{Log, default_log_dir, encode, log_file_stem, write_log_atomic_with};

use crate::log_view::{LogView, axilog_path, write_axilog};

/// Guild Wars 2's Steam app id.
const GW2_APP_ID: &str = "1284210";

/// `~/.local/share/Steam` and `~/.steam/steam`.
pub fn default_steam_roots() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    steam_roots_in(&home)
}

fn steam_roots_in(home: &Path) -> Vec<PathBuf> {
    vec![
        home.join(".local").join("share").join("Steam"),
        home.join(".steam").join("steam"),
    ]
}

/// Library paths from a `libraryfolders.vdf` (`"path"  "..."` lines).
fn vdf_paths(text: &str) -> Vec<PathBuf> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split('"').skip(1).step_by(2);
            if parts.next()? != "path" {
                return None;
            }
            Some(PathBuf::from(parts.next()?.replace("\\\\", "\\")))
        })
        .collect()
}

/// The Proton prefix's `Documents` folder for GW2, searching each root and the libraries its
/// `libraryfolders.vdf` lists. The first that exists wins.
pub fn find_proton_documents(steam_roots: &[PathBuf]) -> Option<PathBuf> {
    for root in steam_roots {
        let mut libs = vec![root.clone()];
        if let Ok(text) = std::fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf"))
        {
            libs.extend(vdf_paths(&text));
        }
        for lib in libs {
            let docs = lib
                .join("steamapps")
                .join("compatdata")
                .join(GW2_APP_ID)
                .join("pfx")
                .join("drive_c")
                .join("users")
                .join("steamuser")
                .join("Documents");
            if docs.is_dir() {
                return Some(docs);
            }
        }
    }
    None
}

/// The log folder: an explicit one wins; otherwise the platform's Documents folder
/// (Proton prefix on Linux, never `~/Documents`).
pub fn resolve_log_dir(explicit: Option<PathBuf>) -> Option<PathBuf> {
    if explicit.is_some() {
        return explicit;
    }
    #[cfg(windows)]
    {
        dirs::document_dir().map(|d| default_log_dir(&d))
    }
    #[cfg(not(windows))]
    {
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        proton_log_dir(&home)
    }
}

/// The log folder under the Proton prefix found from `home`'s Steam roots. A prefix whose
/// Documents folder resolves (through symlinks) into `home/Documents` counts as not found:
/// logs never go to the user's own Documents folder.
#[cfg_attr(windows, allow(dead_code))]
fn proton_log_dir(home: &Path) -> Option<PathBuf> {
    let docs = find_proton_documents(&steam_roots_in(home))?;
    let real = std::fs::canonicalize(&docs).ok()?;
    let home_docs = home.join("Documents");
    let home_docs = std::fs::canonicalize(&home_docs).unwrap_or(home_docs);
    if real.starts_with(&home_docs) {
        return None;
    }
    Some(default_log_dir(&docs))
}

/// Encode `log` and write it as `<end local time>_axidps.zevtc` in `dir`. The suffix matters:
/// beside other loggers in the same log folder, which can name the same fight's log by the same time, and when
/// ours took that name first the other logger could not rename its finished `.tmp.zip` and its log was lost.
///
/// `record`, the live meter's own numbers, is saved as the log's `.axilog` before the `.zevtc`
/// is renamed into place, named from the log's final name (`_2` and all): whoever sees the
/// `.zevtc` (a folder watcher, the past-fights list) finds its record already complete. A
/// record that can't be saved goes to `record_failed` and the log is written all the same; a
/// log that can't be written takes its record with it.
pub fn write_fight(
    dir: &Path,
    log: &Log,
    end_unix_s: i64,
    to_local: impl Fn(i64) -> chrono::NaiveDateTime,
    record: Option<&LogView>,
    record_failed: impl FnOnce(&Path, io::Error),
) -> io::Result<PathBuf> {
    let stem = format!("{}_axidps", log_file_stem(to_local(end_unix_s)));
    write_log_atomic_with(dir, &stem, &encode(log), |zevtc| {
        let v = record?;
        let a = axilog_path(zevtc);
        match write_axilog(&a, v) {
            Ok(()) => Some(a),
            Err(e) => {
                record_failed(&a, e);
                None
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn tmp(tag: &str) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!(
            "axidps-output-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn prefix_found_in_second_library() {
        let root = tmp("root");
        let lib1 = tmp("lib1");
        let lib2 = tmp("lib2");
        std::fs::create_dir_all(root.join("steamapps")).unwrap();
        std::fs::create_dir_all(lib1.join("steamapps")).unwrap();
        let docs = lib2.join("steamapps/compatdata/1284210/pfx/drive_c/users/steamuser/Documents");
        std::fs::create_dir_all(&docs).unwrap();
        let vdf = format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
            lib1.display(),
            lib2.display()
        );
        std::fs::write(root.join("steamapps/libraryfolders.vdf"), vdf).unwrap();
        assert_eq!(find_proton_documents(&[root]), Some(docs));
    }

    #[test]
    fn no_prefix_found_is_none() {
        let root = tmp("none");
        std::fs::create_dir_all(root.join("steamapps")).unwrap();
        assert_eq!(find_proton_documents(&[root, tmp("absent")]), None);
    }

    fn prefix_docs(home: &Path) -> PathBuf {
        home.join(
            ".local/share/Steam/steamapps/compatdata/1284210/pfx/drive_c/users/steamuser/Documents",
        )
    }

    #[test]
    fn proton_prefix_is_the_log_root() {
        let home = tmp("home-real");
        let docs = prefix_docs(&home);
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        assert_eq!(proton_log_dir(&home), Some(default_log_dir(&docs)));
    }

    #[cfg(unix)]
    #[test]
    fn prefix_symlinked_into_home_documents_is_not_used() {
        let home = tmp("home-link");
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        // The whole prefix's `drive_c/users/steamuser` is a symlink into ~/Documents.
        let docs = prefix_docs(&home);
        let user = docs.parent().unwrap();
        std::fs::create_dir_all(user.parent().unwrap()).unwrap();
        std::fs::create_dir_all(home.join("Documents/steamuser/Documents")).unwrap();
        std::os::unix::fs::symlink(home.join("Documents/steamuser"), user).unwrap();
        assert!(docs.is_dir());
        assert_eq!(proton_log_dir(&home), None);
        // So is a Documents folder that is itself a link to ~/Documents.
        let home = tmp("home-link2");
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        let docs = prefix_docs(&home);
        std::fs::create_dir_all(docs.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(home.join("Documents"), &docs).unwrap();
        assert_eq!(proton_log_dir(&home), None);
    }

    #[test]
    fn explicit_dir_wins() {
        let d = PathBuf::from("/some/where");
        assert_eq!(resolve_log_dir(Some(d.clone())), Some(d));
    }

    #[test]
    fn write_fight_names_by_end_local_time() {
        let dir = tmp("write");
        let log = Log {
            header: axidps_evtc::Header::wvw(),
            agents: vec![],
            skills: vec![],
            events: vec![],
        };
        // 2026-11-18 20:06:01 UTC.
        let end = 1_795_032_361;
        let to_local = |s: i64| chrono::DateTime::from_timestamp(s, 0).unwrap().naive_utc();
        let p = write_fight(&dir, &log, end, to_local, None, |_, _| panic!()).unwrap();
        assert_eq!(p.file_name().unwrap(), "20261118-200601_axidps.zevtc");
        assert!(p.exists());
        // Another logger's log of the same fight keeps its own name free.
        assert!(!dir.join("20261118-200601.zevtc").exists());
    }

    fn empty_log() -> Log {
        Log {
            header: axidps_evtc::Header::wvw(),
            agents: vec![],
            skills: vec![],
            events: vec![],
        }
    }

    fn record(end_unix_ms: u64) -> LogView {
        LogView {
            summary: crate::log_view::Summary {
                end_unix_ms,
                duration_ms: 1000,
                map: 38,
                name: Some("EBG".into()),
            },
            rows: vec![],
            timeline: serde_json::Value::Null,
            healing: serde_json::Value::Null,
            details: Default::default(),
        }
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        v.sort();
        v
    }

    const END: i64 = 1_795_032_361; // 2026-11-18 20:06:01 UTC.

    fn utc(s: i64) -> chrono::NaiveDateTime {
        chrono::DateTime::from_timestamp(s, 0).unwrap().naive_utc()
    }

    #[test]
    fn the_record_is_saved_before_its_log_appears() {
        let dir = tmp("order");
        let rec = record(1);
        let p = write_fight(&dir, &empty_log(), END, utc, Some(&rec), |_, e| {
            panic!("{e}")
        })
        .unwrap();
        assert_eq!(p, dir.join("20261118-200601_axidps.zevtc"));
        assert_eq!(
            names(&dir),
            ["20261118-200601.axilog", "20261118-200601_axidps.zevtc"]
        );
        let a = crate::log_view::read_axilog(&dir.join("20261118-200601.axilog")).unwrap();
        assert_eq!(a.summary(), rec.summary());
        // The order itself: the `.axilog` is complete while the `.zevtc` is still the temp file.
        let dir = tmp("order2");
        let mut at_rename = None;
        axidps_evtc::write_log_atomic_with(&dir, "20261118-200601_axidps", b"EVTC", |z| {
            let a = axilog_path(z);
            write_axilog(&a, &rec).unwrap();
            at_rename = Some(names(&dir));
            Some(a)
        })
        .unwrap();
        assert_eq!(
            at_rename.unwrap(),
            ["20261118-200601.axilog", "20261118-200601_axidps.zevtc.tmp"]
        );
    }

    #[test]
    fn a_second_log_of_the_same_second_pairs_with_its_own_record() {
        let dir = tmp("pair");
        let (r1, r2) = (record(1), record(2));
        let p1 = write_fight(&dir, &empty_log(), END, utc, Some(&r1), |_, e| {
            panic!("{e}")
        })
        .unwrap();
        let p2 = write_fight(&dir, &empty_log(), END, utc, Some(&r2), |_, e| {
            panic!("{e}")
        })
        .unwrap();
        assert_eq!(p1, dir.join("20261118-200601_axidps.zevtc"));
        assert_eq!(p2, dir.join("20261118-200601_axidps_2.zevtc"));
        assert_eq!(
            names(&dir),
            [
                "20261118-200601.axilog",
                "20261118-200601_axidps.zevtc",
                "20261118-200601_axidps_2.axilog",
                "20261118-200601_axidps_2.zevtc",
            ]
        );
        // Each log reads back its own record, not the other's.
        let s = |p: &Path| crate::log_view::summary_of(p).unwrap().end_unix_ms;
        assert_eq!((s(&p1), s(&p2)), (1, 2));
    }

    #[test]
    fn a_record_that_cannot_be_saved_still_lets_the_log_through() {
        let dir = tmp("nosave");
        // A folder where the record goes: it can't be renamed over.
        std::fs::create_dir_all(dir.join("20261118-200601.axilog/x")).unwrap();
        let mut failed = None;
        let p = write_fight(&dir, &empty_log(), END, utc, Some(&record(1)), |a, _| {
            failed = Some(a.to_owned());
        })
        .unwrap();
        assert_eq!(failed, Some(dir.join("20261118-200601.axilog")));
        assert!(p.is_file());
        assert!(!dir.join("20261118-200601.axilog.tmp").exists());
    }
}
