//! Where logs go, and writing one fight.

use std::io;
use std::path::{Path, PathBuf};

use axidps_evtc::{
    Log, default_log_dir, encode, legacy_log_dir as legacy_default_log_dir, log_file_stem,
    write_log_atomic_with,
};

use axlog_format::Meta;
use axlog_format::squad::SquadRoster;

use crate::axlog_out::{axlog_home, write_axlog_file};
use crate::fight_facts::FightFacts;
use crate::log_view::LogView;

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

/// The folder older versions saved to (arcdps's own log folder), under the same Documents
/// folder as [`resolve_log_dir`]'s default. Past fights are also listed from here.
pub fn legacy_log_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        dirs::document_dir().map(|d| legacy_default_log_dir(&d))
    }
    #[cfg(not(windows))]
    {
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        proton_legacy_log_dir(&home)
    }
}

/// The arcdps folder beside a log folder in the default layout: for
/// `<docs>/Guild Wars 2/axidps/logs` this is `<docs>/Guild Wars 2/addons/arcdps/arcdps.cbtlogs`.
/// This finds old fights in the prefix the game actually runs in (Lutris, Bottles, a second
/// Steam library), which [`legacy_log_dir`] cannot. `None` for any other folder.
pub fn legacy_log_dir_beside(dir: &Path) -> Option<PathBuf> {
    let logs = dir.file_name()?;
    let axidps = dir.parent()?;
    let gw2 = axidps.parent()?;
    if logs != "logs" || axidps.file_name()? != "axidps" || gw2.file_name()? != "Guild Wars 2" {
        return None;
    }
    Some(legacy_default_log_dir(gw2.parent()?))
}

/// Whether `dir` is axidps's own folder in the default layout (`<docs>/Guild Wars 2/axidps/logs`).
pub fn is_own_log_dir(dir: &Path) -> bool {
    legacy_log_dir_beside(dir).is_some()
}

/// Where a fight in `mode` saves with folders per game mode on: the mode's folder in the log
/// folder `dir` (`logs/WvW`). In axidps's own folder that one again splits into `zevtc` and
/// `axlog` ([`zevtc_dir_of`]); a folder the player chose gets both side by side in it.
pub fn mode_dir(dir: &Path, mode: crate::rules::GameMode) -> PathBuf {
    dir.join(mode.folder())
}

/// Whether `dir` splits its logs into `zevtc` and `axlog` subfolders: axidps's own folder, or
/// a game mode's folder in it ([`mode_dir`]).
pub fn splits_by_kind(dir: &Path) -> bool {
    is_own_log_dir(dir)
        || dir.parent().is_some_and(is_own_log_dir)
            && crate::rules::GameMode::ALL
                .iter()
                .any(|m| dir.file_name().is_some_and(|n| n == m.folder()))
}

/// Where the `.zevtc` logs go for the log folder `dir`: its `zevtc` subfolder for axidps's
/// own folder (`Guild Wars 2/axidps/logs/zevtc`) and the game modes' folders in it
/// (`logs/WvW/zevtc`), else `dir` itself (a folder the player chose, or a mode folder in one).
pub fn zevtc_dir_of(dir: &Path) -> PathBuf {
    if splits_by_kind(dir) {
        dir.join(ZEVTC_SUBDIR)
    } else {
        dir.to_path_buf()
    }
}

/// The `.zevtc` subfolder of axidps's own log folder.
pub const ZEVTC_SUBDIR: &str = "zevtc";
/// The `.axlog` subfolder of axidps's own log folder.
pub const AXLOG_SUBDIR: &str = "axlog";

/// axidps's own folder beside arcdps's: for `<docs>/Guild Wars 2/addons/arcdps/arcdps.cbtlogs`
/// this is `<docs>/Guild Wars 2/axidps/logs` (the reverse of [`legacy_log_dir_beside`]).
/// `None` for any other folder.
pub fn own_log_dir_beside(dir: &Path) -> Option<PathBuf> {
    let cbtlogs = dir.file_name()?;
    let arcdps = dir.parent()?;
    let addons = arcdps.parent()?;
    let gw2 = addons.parent()?;
    if cbtlogs != "arcdps.cbtlogs"
        || arcdps.file_name()? != "arcdps"
        || addons.file_name()? != "addons"
        || gw2.file_name()? != "Guild Wars 2"
    {
        return None;
    }
    Some(default_log_dir(gw2.parent()?))
}

/// [`legacy_log_dir`] under the Proton prefix found from `home` (same guard as [`proton_log_dir`]).
#[cfg_attr(windows, allow(dead_code))]
fn proton_legacy_log_dir(home: &Path) -> Option<PathBuf> {
    proton_documents(home).map(|d| legacy_default_log_dir(&d))
}

/// The log folder under the Proton prefix found from `home`'s Steam roots. A prefix whose
/// Documents folder resolves (through symlinks) into `home/Documents` counts as not found:
/// logs never go to the user's own Documents folder.
#[cfg_attr(windows, allow(dead_code))]
fn proton_log_dir(home: &Path) -> Option<PathBuf> {
    proton_documents(home).map(|d| default_log_dir(&d))
}

/// The prefix's Documents folder, unless it resolves into `home/Documents`.
#[cfg_attr(windows, allow(dead_code))]
fn proton_documents(home: &Path) -> Option<PathBuf> {
    let docs = find_proton_documents(&steam_roots_in(home))?;
    let real = std::fs::canonicalize(&docs).ok()?;
    let home_docs = home.join("Documents");
    let home_docs = std::fs::canonicalize(&home_docs).unwrap_or(home_docs);
    if real.starts_with(&home_docs) {
        return None;
    }
    Some(docs)
}

/// Encode `log` and write it as `<end local time>_axidps.zevtc`. With `dir` axidps's default
/// folder (`<docs>/Guild Wars 2/axidps/logs`), the `.zevtc` goes to its `zevtc` subfolder and
/// the `.axlog` to its `axlog` subfolder ([`zevtc_dir_of`], [`axlog_home`]); any other `dir`
/// gets both. Nothing goes to arcdps's folder. The suffix matters:
/// beside other loggers in the same log folder, which can name the same fight's log by the same time, and when
/// ours took that name first the other logger could not rename its finished `.tmp.zip` and its log was lost.
///
/// An `.axlog` (the same EVTC bytes, `meta`, `view`, the live meter's own numbers, when
/// there is one, `squad`, the squad roster, when there was a squad, `facts`, the recorder's
/// target and players' stats over the fight, and `RSLT`, axilog's stored parse results) is
/// saved before the `.zevtc` is renamed into place, named from the log's final
/// name (`_2` and all): whoever sees the `.zevtc` (a folder watcher, the past-fights list) finds
/// it already complete. One that can't be saved goes to `companion_failed` and the log is
/// written all the same; a log that can't be written takes its `.axlog` with it.
#[allow(clippy::too_many_arguments)]
pub fn write_fight(
    dir: &Path,
    log: &Log,
    end_unix_s: i64,
    to_local: impl Fn(i64) -> chrono::NaiveDateTime,
    meta: Meta,
    view: Option<&LogView>,
    squad: Option<&SquadRoster>,
    facts: &FightFacts,
    companion_failed: impl FnOnce(&Path, io::Error),
) -> io::Result<PathBuf> {
    let stem = format!("{}_axidps", log_file_stem(to_local(end_unix_s)));
    let evtc = encode(log);
    let zevtc_dir = zevtc_dir_of(dir);
    write_log_atomic_with(&zevtc_dir, &stem, &evtc, |zevtc| {
        let a = axlog_home(zevtc);
        let wrote = match a.parent() {
            Some(p) => std::fs::create_dir_all(p),
            None => Ok(()),
        }
        .and_then(|()| write_axlog_file(&a, &evtc, meta, view, squad, facts));
        match wrote {
            Ok(no_results) => {
                if let Some(reason) = no_results {
                    // A closed stderr must not panic here: the .zevtc is not in place yet.
                    use std::io::Write;
                    let _ = writeln!(
                        std::io::stderr(),
                        "{}: saved without stored results: {reason}",
                        a.display()
                    );
                }
                Some(a)
            }
            Err(e) => {
                companion_failed(&a, e);
                None
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::axlog_out::axlog_path;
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
    fn proton_default_is_the_axidps_folder_and_legacy_is_arcdps() {
        let home = tmp("home-tails");
        let docs = prefix_docs(&home);
        std::fs::create_dir_all(&docs).unwrap();
        assert_eq!(
            proton_log_dir(&home),
            Some(docs.join("Guild Wars 2/axidps/logs"))
        );
        assert_eq!(
            proton_legacy_log_dir(&home),
            Some(docs.join("Guild Wars 2/addons/arcdps/arcdps.cbtlogs"))
        );
    }

    #[test]
    fn write_fight_creates_a_missing_folder() {
        let dir = tmp("missing").join("Guild Wars 2/axidps/logs");
        assert!(!dir.exists());
        let to_local = |s: i64| chrono::DateTime::from_timestamp(s, 0).unwrap().naive_utc();
        let p = write_fight(
            &dir,
            &empty_log(),
            1_795_032_361,
            to_local,
            no_meta(),
            None,
            None,
            &Default::default(),
            |_, _| panic!(),
        )
        .unwrap();
        assert!(p.exists());
    }

    #[test]
    fn default_folder_puts_each_file_in_its_own_subfolder() {
        let docs = tmp("split").join("Documents");
        let dir = default_log_dir(&docs);
        let arc = legacy_default_log_dir(&docs);
        let to_local = |s: i64| chrono::DateTime::from_timestamp(s, 0).unwrap().naive_utc();
        let write = || {
            write_fight(
                &dir,
                &empty_log(),
                1_795_032_361,
                to_local,
                no_meta(),
                None,
                None,
                &Default::default(),
                |_, e| panic!("{e}"),
            )
            .unwrap()
        };
        let p = write();
        assert_eq!(p.parent(), Some(dir.join("zevtc").as_path()));
        let name = p.file_name().unwrap().to_str().unwrap().to_owned();
        assert!(name.ends_with("_axidps.zevtc"), "{name}");
        let axlog = dir.join("axlog").join(format!("{}.axlog", name.trim_end_matches("_axidps.zevtc")));
        assert!(axlog.exists());
        assert!(!axlog_path(&p).exists());
        assert_eq!(crate::axlog_out::find_axlog(&p), axlog);
        assert!(!arc.exists(), "nothing goes to arcdps's folder");
        // Same second again: `_2` in `zevtc`, its `.axlog` in `axlog`.
        let p2 = write();
        assert!(p2.ends_with(format!("{}_2.zevtc", name.trim_end_matches(".zevtc"))));
        assert!(crate::axlog_out::axlog_home(&p2).starts_with(dir.join("axlog")));
        assert!(crate::axlog_out::find_axlog(&p2).exists());
    }

    #[test]
    fn a_chosen_folder_gets_both_files() {
        let dir = tmp("chosen");
        let to_local = |s: i64| chrono::DateTime::from_timestamp(s, 0).unwrap().naive_utc();
        let p = write_fight(
            &dir,
            &empty_log(),
            1_795_032_361,
            to_local,
            no_meta(),
            None,
            None,
            &Default::default(),
            |_, e| panic!("{e}"),
        )
        .unwrap();
        assert_eq!(p.parent(), Some(dir.as_path()));
        assert!(axlog_path(&p).exists());
        assert_eq!(crate::axlog_out::find_axlog(&p), axlog_path(&p));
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

    fn no_meta() -> Meta {
        Meta::default()
    }

    #[test]
    fn write_fight_names_by_end_local_time() {
        let dir = tmp("write");
        let log = empty_log();
        // 2026-11-18 20:06:01 UTC.
        let end = 1_795_032_361;
        let to_local = |s: i64| chrono::DateTime::from_timestamp(s, 0).unwrap().naive_utc();
        let p = write_fight(
            &dir,
            &log,
            end,
            to_local,
            no_meta(),
            None,
            None,
            &Default::default(),
            |_, _| panic!(),
        )
        .unwrap();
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
                result: None,
            },
            rows: vec![],
            timeline: serde_json::Value::Null,
            healing: serde_json::Value::Null,
            details: Default::default(),
            around: serde_json::Value::Null,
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

    fn meta_end(end_unix_ms: u64) -> Meta {
        Meta {
            end_unix_ms: Some(end_unix_ms),
            ..Meta::default()
        }
    }

    fn meta_of(p: &Path) -> Meta {
        axlog_format::read_axlog(&std::fs::read(p).unwrap())
            .unwrap()
            .meta
    }

    #[test]
    fn the_axlog_is_saved_before_its_log_appears() {
        let dir = tmp("order");
        let p = write_fight(
            &dir,
            &empty_log(),
            END,
            utc,
            meta_end(1),
            None,
            None,
            &Default::default(),
            |_, e| panic!("{e}"),
        )
        .unwrap();
        assert_eq!(p, dir.join("20261118-200601_axidps.zevtc"));
        assert_eq!(
            names(&dir),
            ["20261118-200601.axlog", "20261118-200601_axidps.zevtc"]
        );
        assert_eq!(
            meta_of(&dir.join("20261118-200601.axlog")).end_unix_ms,
            Some(1)
        );
        let bytes = std::fs::read(dir.join("20261118-200601.axlog")).unwrap();
        let container = axlog_format::read_container(&bytes).unwrap();
        assert!(container.ids().any(|id| id == axlog_format::RSLT_ID));
        let stored = axlog_format::decode_results(
            &container.section(axlog_format::RSLT_ID).unwrap().unwrap(),
        )
        .unwrap();
        assert_eq!(stored.generated_from, "20261118-200601.axlog");
        // The order itself: the `.axlog` is complete while the `.zevtc` is still the temp file.
        let dir = tmp("order2");
        let mut at_rename = None;
        axidps_evtc::write_log_atomic_with(&dir, "20261118-200601_axidps", b"EVTC", |z| {
            let a = axlog_path(z);
            let evtc = encode(&empty_log());
            write_axlog_file(&a, &evtc, no_meta(), None, None, &Default::default()).unwrap();
            at_rename = Some(names(&dir));
            Some(a)
        })
        .unwrap();
        assert_eq!(
            at_rename.unwrap(),
            ["20261118-200601.axlog", "20261118-200601_axidps.zevtc.tmp"]
        );
    }

    #[test]
    fn a_second_log_of_the_same_second_pairs_with_its_own_axlog() {
        let dir = tmp("pair");
        let p1 = write_fight(
            &dir,
            &empty_log(),
            END,
            utc,
            meta_end(1),
            None,
            None,
            &Default::default(),
            |_, e| panic!("{e}"),
        )
        .unwrap();
        let p2 = write_fight(
            &dir,
            &empty_log(),
            END,
            utc,
            meta_end(2),
            None,
            None,
            &Default::default(),
            |_, e| panic!("{e}"),
        )
        .unwrap();
        assert_eq!(p1, dir.join("20261118-200601_axidps.zevtc"));
        assert_eq!(p2, dir.join("20261118-200601_axidps_2.zevtc"));
        assert_eq!(
            names(&dir),
            [
                "20261118-200601.axlog",
                "20261118-200601_axidps.zevtc",
                "20261118-200601_axidps_2.axlog",
                "20261118-200601_axidps_2.zevtc",
            ]
        );
        // Each log pairs with its own `.axlog`, not the other's.
        let e = |p: &Path| meta_of(&axlog_path(p)).end_unix_ms;
        assert_eq!((e(&p1), e(&p2)), (Some(1), Some(2)));
    }

    #[test]
    fn an_axlog_that_cannot_be_saved_still_lets_the_log_through() {
        let dir = tmp("nosave");
        // A folder where the `.axlog` goes: it can't be renamed over.
        std::fs::create_dir_all(dir.join("20261118-200601.axlog/x")).unwrap();
        let mut failed = None;
        let p = write_fight(
            &dir,
            &empty_log(),
            END,
            utc,
            meta_end(1),
            None,
            None,
            &Default::default(),
            |a, _| {
                failed = Some(a.to_owned());
            },
        )
        .unwrap();
        assert_eq!(failed, Some(dir.join("20261118-200601.axlog")));
        assert!(p.is_file());
        assert!(!dir.join("20261118-200601.axlog.tmp").exists());
    }

    #[test]
    fn no_axilog_is_written() {
        let dir = tmp("noaxilog");
        write_fight(
            &dir,
            &empty_log(),
            END,
            utc,
            no_meta(),
            Some(&record(1)),
            None,
            &Default::default(),
            |_, e| panic!("{e}"),
        )
        .unwrap();
        assert!(names(&dir).iter().all(|n| !n.ends_with(".axilog")));
    }

    /// A fight with a squad player ("Squad.1234", id 1) and a non-squad one ("Stranger.5678",
    /// id 2) whose account the registry knows.
    fn mixed_log() -> Log {
        use crate::registry::tests::name_events;
        use axidps_protocol::v2::NameField;
        let mut reg = crate::assemble::tests::world();
        for ev in name_events(1, NameField::Account, "Squad.1234")
            .into_iter()
            .chain(name_events(2, NameField::Account, "Stranger.5678"))
        {
            reg.apply(0, &ev);
        }
        assert_eq!(reg.agent(2).unwrap().account, "Stranger.5678");
        crate::assemble::build_log(&crate::assemble::tests::fight(vec![(2000, crate::assemble::tests::strike(1, 2, 10))]), &reg)
    }

    fn written_pair(tag: &str) -> (Vec<u8>, Vec<u8>) {
        let dir = tmp(tag);
        let p = write_fight(
            &dir,
            &mixed_log(),
            END,
            utc,
            no_meta(),
            None,
            None,
            &Default::default(),
            |_, e| panic!("{e}"),
        )
        .unwrap();
        let zevtc = std::fs::read(&p).unwrap();
        let axlog = std::fs::read(axlog_path(&p)).unwrap();
        (zevtc, axlog)
    }

    fn contains(hay: &[u8], needle: &[u8]) -> bool {
        hay.windows(needle.len()).any(|w| w == needle)
    }

    #[test]
    fn axlog_mirrors_the_zevtc() {
        let (zevtc, axlog) = written_pair("mirror");
        let evtc = axidps_evtc::unzevtc(&zevtc).unwrap();
        let f = axlog_format::read_axlog(&axlog).unwrap();
        assert_eq!(axlog_format::to_evtc_bytes(&f), evtc);
        assert_eq!(
            axilog_core::evtc::decode_raw(&axlog).unwrap(),
            axilog_core::evtc::decode_raw(&zevtc).unwrap()
        );
    }

    #[test]
    fn axlog_keeps_non_squad_names_out() {
        let (zevtc, axlog) = written_pair("names");
        let evtc = axidps_evtc::unzevtc(&zevtc).unwrap();
        let from_zevtc = axlog_format::from_evtc_bytes(&evtc, no_meta()).unwrap();
        let from_axlog = axlog_format::read_axlog(&axlog).unwrap();
        let guardian = |f: &axlog_format::file::AxlogFile| {
            f.evtc
                .agents
                .iter()
                .filter(|a| a.name.starts_with(b"Guardian\0"))
                .map(|a| a.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(guardian(&from_axlog).len(), 1, "the non-squad player");
        assert_eq!(guardian(&from_axlog), guardian(&from_zevtc));
        // The squad player's account is there, the stranger's is in neither file.
        assert!(contains(&evtc, b"Squad.1234"));
        let stranger = b"Stranger.5678";
        assert!(!contains(&evtc, stranger));
        assert!(!contains(
            &axlog_format::to_evtc_bytes(&from_axlog),
            stranger
        ));
        let agnt = axlog_format::read_section_from(
            &mut std::io::Cursor::new(&axlog),
            axlog_format::file::AGNT_ID,
        )
        .unwrap()
        .unwrap();
        assert!(!contains(&agnt, stranger));
        assert!(!contains(&zevtc, stranger) && !contains(&axlog, stranger));
    }
}

#[cfg(test)]
mod legacy_beside_tests {
    use super::*;

    #[test]
    fn legacy_folder_beside_the_default_layout() {
        let docs = Path::new("/pfx/drive_c/users/steamuser/Documents");
        let dir = default_log_dir(docs);
        assert_eq!(legacy_log_dir_beside(&dir), Some(legacy_default_log_dir(docs)));
        assert_eq!(legacy_log_dir_beside(Path::new("/custom/logs")), None);
        assert_eq!(legacy_log_dir_beside(&legacy_default_log_dir(docs)), None);
        assert_eq!(own_log_dir_beside(&legacy_default_log_dir(docs)), Some(dir.clone()));
        assert_eq!(own_log_dir_beside(&dir), None);
        assert_eq!(own_log_dir_beside(Path::new("/custom/arcdps.cbtlogs")), None);
    }

    #[test]
    fn only_axidps_logs_in_arcdps_folder_look_in_ours() {
        let docs = Path::new("/d");
        let arc = legacy_default_log_dir(docs);
        let own = default_log_dir(docs);
        let home = crate::axlog_out::axlog_home;
        assert_eq!(home(&arc.join("1_axidps.zevtc")), own.join("1.axlog"));
        assert_eq!(home(&arc.join("1_axidps_2.zevtc")), own.join("1_axidps_2.axlog"));
        // arcdps's own log, and a log anywhere else, keep the `.axlog` beside it.
        assert_eq!(home(&arc.join("1.zevtc")), arc.join("1.axlog"));
        assert_eq!(home(Path::new("/c/1_axidps.zevtc")), Path::new("/c/1.axlog"));
        // A game mode's folder splits as the own folder does; in a chosen folder it doesn't.
        let wvw = own.join("WvW");
        assert_eq!(home(&wvw.join("zevtc/1_axidps.zevtc")), wvw.join("axlog/1.axlog"));
        assert_eq!(home(Path::new("/c/PvE/1_axidps.zevtc")), Path::new("/c/PvE/1.axlog"));
    }

    #[test]
    fn logs_in_our_zevtc_folder_keep_the_axlog_in_our_axlog_folder() {
        let own = default_log_dir(Path::new("/d"));
        let home = crate::axlog_out::axlog_home;
        assert_eq!(zevtc_dir_of(&own), own.join("zevtc"));
        assert_eq!(zevtc_dir_of(Path::new("/c")), Path::new("/c"));
        use crate::rules::GameMode;
        let wvw = mode_dir(&own, GameMode::Wvw);
        assert_eq!(wvw, own.join("WvW"));
        assert_eq!(zevtc_dir_of(&wvw), own.join("WvW/zevtc"));
        let chosen = mode_dir(Path::new("/c"), GameMode::Pve);
        assert_eq!(zevtc_dir_of(&chosen), Path::new("/c/PvE"));
        assert_eq!(zevtc_dir_of(&own.join("Other")), own.join("Other"));
        assert_eq!(home(&own.join("zevtc/1_axidps.zevtc")), own.join("axlog/1.axlog"));
        assert_eq!(home(&own.join("zevtc/1_axidps_2.zevtc")), own.join("axlog/1_axidps_2.axlog"));
        // A `zevtc` folder somewhere else is just a folder.
        assert_eq!(home(Path::new("/c/zevtc/1_axidps.zevtc")), Path::new("/c/zevtc/1.axlog"));
        // A log saved flat in our folder by an older version keeps its `.axlog` beside it.
        assert_eq!(home(&own.join("1_axidps.zevtc")), own.join("1.axlog"));
    }
}
