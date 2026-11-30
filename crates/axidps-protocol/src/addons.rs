//! Switching arcdps and its plugins off and on from the hub, at the next game start.
//!
//! Everything lives in the game folder. What is on now is what the files say, as the game
//! started: arcdps is off while [`ARCDPS_OFF`] exists (the DLL then does not chain-load it),
//! and a plugin is off while it is named `<file>.axidps-off` ([`OFF_SUFFIX`]), so arcdps does
//! not load it. What the player asked for since is kept in [`LIST`], one `on <file>` or
//! `off <file>` line per switch that differs from now ([`ARCDPS`] for arcdps itself). As the
//! DLL loads, before it chain-loads arcdps, it [`apply`]s the list and drops it.
//!
//! Nothing is deleted or changed mid-session, and only files this module recognises are
//! renamed: a plain file name ending in `.dll` that is not the game's or axidps's own.

use std::io;
use std::path::Path;

use crate::paths::{CHAIN_DLL, LEGACY_CHAIN_DLL};

/// The pending switches, beside the game.
pub const LIST: &str = "axidps-addon-switches.txt";
/// While this file is beside the game, the DLL does not chain-load arcdps.
pub const ARCDPS_OFF: &str = "axidps-arcdps-off";
/// A plugin that is off is renamed to its file name plus this.
pub const OFF_SUFFIX: &str = ".axidps-off";
/// The [`LIST`] name for arcdps itself.
pub const ARCDPS: &str = "arcdps";
/// The export every arcdps plugin has: arcdps calls it to start the plugin.
pub const PLUGIN_EXPORT: &str = "get_init_addr";
/// Exports of arcdps itself (its API for plugins); no plugin exports them.
const ARCDPS_EXPORTS: [&str; 3] = ["freeextension2", "addextension2", "listextension"];

/// Whether `bytes` (a DLL file) is arcdps.
pub fn is_arcdps(bytes: &[u8]) -> bool {
    crate::ident::pe_export_names(bytes)
        .is_some_and(|n| n.iter().any(|e| ARCDPS_EXPORTS.contains(&e.as_str())))
}

/// Whether `bytes` (a DLL file) is an arcdps plugin.
pub fn is_plugin(bytes: &[u8]) -> bool {
    !crate::ident::is_axidps_dll(bytes)
        && crate::ident::pe_export_names(bytes).is_some_and(|n| n.iter().any(|e| e == PLUGIN_EXPORT))
}

/// A plugin file name this module may rename: a plain `*.dll` name in the game folder, not
/// the game's `d3d11.dll` or axidps's chain-loaded loader.
pub fn valid_name(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    !file.is_empty()
        && !file.contains(['/', '\\', ':'])
        && !file.starts_with('.')
        && lower.ends_with(".dll")
        && lower != "d3d11.dll"
        && lower != CHAIN_DLL
        && lower != LEGACY_CHAIN_DLL
}

fn valid_entry(file: &str) -> bool {
    file == ARCDPS || valid_name(file)
}

/// The list's switches, `(file, on)`; a later line for a file replaces an earlier one, and
/// anything else is dropped.
pub fn parse(text: &str) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    for line in text.lines() {
        let Some((state, file)) = line.trim().split_once(' ') else { continue };
        let on = match state {
            "on" => true,
            "off" => false,
            _ => continue,
        };
        let file = file.trim();
        if !valid_entry(file) {
            continue;
        }
        out.retain(|(f, _)| !f.eq_ignore_ascii_case(file));
        out.push((file.to_string(), on));
    }
    out
}

pub fn format(list: &[(String, bool)]) -> String {
    list.iter()
        .map(|(f, on)| format!("{} {f}\n", if *on { "on" } else { "off" }))
        .collect()
}

/// The list after the player switches `file` to `on`, where `now` is whether it is on now: a
/// switch back to how it is now drops the entry.
pub fn switch(list: &[(String, bool)], file: &str, on: bool, now: bool) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> =
        list.iter().filter(|(f, _)| !f.eq_ignore_ascii_case(file)).cloned().collect();
    if valid_entry(file) && on != now {
        out.push((file.to_string(), on));
    }
    out
}

/// One arcdps plugin in the game folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugin {
    /// Its file name when on (`arcdps_foo.dll`).
    pub file: String,
    /// On now: the file has its own name, not [`OFF_SUFFIX`].
    pub on: bool,
}

/// What is in the game folder now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// arcdps is the loader axidps chain-loads.
    pub arcdps: bool,
    /// arcdps is on now (no [`ARCDPS_OFF`]).
    pub arcdps_on: bool,
    /// Sorted by file name.
    pub plugins: Vec<Plugin>,
}

/// Looks through the game folder `game` for arcdps and its plugins. Reads each DLL there.
pub fn scan(game: &Path) -> Found {
    let chain = [CHAIN_DLL, LEGACY_CHAIN_DLL]
        .iter()
        .map(|n| game.join(n))
        .find(|p| p.exists());
    let arcdps = chain.and_then(|p| std::fs::read(p).ok()).is_some_and(|b| is_arcdps(&b));
    let mut plugins = Vec::new();
    if let Ok(dir) = std::fs::read_dir(game) {
        for entry in dir.flatten() {
            let Ok(name) = entry.file_name().into_string() else { continue };
            let (file, on) = match name.strip_suffix(OFF_SUFFIX) {
                Some(f) => (f.to_string(), false),
                None => (name.clone(), true),
            };
            if !valid_name(&file) || !entry.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            // Both names there: the one arcdps loads counts.
            if !on && game.join(&file).exists() {
                continue;
            }
            if std::fs::read(entry.path()).is_ok_and(|b| is_plugin(&b)) {
                plugins.push(Plugin { file, on });
            }
        }
    }
    plugins.sort_by_key(|p| p.file.to_ascii_lowercase());
    Found {
        arcdps,
        arcdps_on: !game.join(ARCDPS_OFF).exists(),
        plugins,
    }
}

/// The pending switches in `game`'s list (none when there is no list).
pub fn read_list(game: &Path) -> Vec<(String, bool)> {
    std::fs::read_to_string(game.join(LIST)).map(|t| parse(&t)).unwrap_or_default()
}

/// Writes `list` as `game`'s list, or removes the list when it is empty.
pub fn write_list(game: &Path, list: &[(String, bool)]) -> io::Result<()> {
    let path = game.join(LIST);
    if list.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let tmp = game.join(format!("{LIST}.new"));
    std::fs::write(&tmp, format(list))?;
    std::fs::rename(&tmp, &path)
}

/// Carries out `game`'s list and removes it; `log` gets a line per change. For the DLL as it
/// loads, before it chain-loads arcdps: plain file calls only.
pub fn apply(game: &Path, mut log: impl FnMut(String)) {
    let list = read_list(game);
    for (file, on) in &list {
        let res = if file == ARCDPS {
            let marker = game.join(ARCDPS_OFF);
            if *on {
                std::fs::remove_file(&marker).or_else(|e| match e.kind() {
                    io::ErrorKind::NotFound => Ok(()),
                    _ => Err(e),
                })
            } else {
                std::fs::write(&marker, b"")
            }
        } else {
            let plain = game.join(file);
            let off = game.join(format!("{file}{OFF_SUFFIX}"));
            let (from, to) = if *on { (off, plain) } else { (plain, off) };
            if !from.exists() || to.exists() {
                log(format!("not switching {file} {}: nothing to rename", if *on { "on" } else { "off" }));
                continue;
            }
            std::fs::rename(&from, &to)
        };
        log(match res {
            Ok(()) => format!("switched {file} {} as asked", if *on { "on" } else { "off" }),
            Err(e) => format!("could not switch {file} {}: {e}", if *on { "on" } else { "off" }),
        });
    }
    if let Err(e) = write_list(game, &[]) {
        log(format!("could not remove {LIST}: {e}"));
    }
}

/// Undoes every switch in `game`, for uninstalling axidps: arcdps and every plugin that is off
/// is on again, and the list goes.
pub fn restore(game: &Path) -> io::Result<()> {
    write_list(game, &[])?;
    match std::fs::remove_file(game.join(ARCDPS_OFF)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    for p in scan(game).plugins.into_iter().filter(|p| !p.on) {
        std::fs::rename(game.join(format!("{}{OFF_SUFFIX}", p.file)), game.join(&p.file))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ident::tests::pe_with_exports;
    use std::fs;

    fn dir() -> tempdir::Dir {
        tempdir::Dir::new()
    }

    mod tempdir {
        pub struct Dir(pub std::path::PathBuf);
        impl Dir {
            pub fn new() -> Self {
                use std::sync::atomic::{AtomicU32, Ordering};
                static N: AtomicU32 = AtomicU32::new(0);
                let p = std::env::temp_dir().join(format!(
                    "axidps-addons-{}-{}",
                    std::process::id(),
                    N.fetch_add(1, Ordering::Relaxed)
                ));
                let _ = std::fs::remove_dir_all(&p);
                std::fs::create_dir_all(&p).unwrap();
                Dir(p)
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    fn plugin() -> Vec<u8> {
        pe_with_exports(&["get_init_addr", "get_release_addr"])
    }

    #[test]
    fn tells_arcdps_and_plugins_apart() {
        let arc = pe_with_exports(&["e0", "freeextension2", "listextension"]);
        assert!(is_arcdps(&arc) && !is_plugin(&arc));
        assert!(is_plugin(&plugin()) && !is_arcdps(&plugin()));
        assert!(!is_plugin(&pe_with_exports(&["get_init_addr", "AXIDPS_DLL_ID"])));
        assert!(!is_plugin(b"not a dll"));
    }

    #[test]
    fn only_plain_plugin_names_are_valid() {
        assert!(valid_name("arcdps_healing_stats.dll"));
        assert!(valid_name("d3d9_arcdps_sct.DLL"));
        for bad in ["", "d3d11.dll", "D3D11.dll", CHAIN_DLL, LEGACY_CHAIN_DLL, "..\\x.dll",
            "a/b.dll", "C:x.dll", "x.exe", ".dll", "arcdps"] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    #[test]
    fn the_list_keeps_the_last_switch_per_file() {
        let list = parse("off arcdps\noff a.dll\nmaybe b.dll\non ..\\c.dll\non A.dll\n\noff d3d11.dll\n");
        assert_eq!(list, vec![("arcdps".into(), false), ("A.dll".into(), true)]);
        assert_eq!(parse(&format(&list)), list);
    }

    #[test]
    fn switching_back_to_how_it_is_drops_the_entry() {
        let one = switch(&[], "a.dll", false, true);
        assert_eq!(one, vec![("a.dll".into(), false)]);
        assert!(switch(&one, "a.dll", true, true).is_empty());
        let two = switch(&one, ARCDPS, false, true);
        assert_eq!(two.len(), 2);
        assert_eq!(switch(&two, "x/y.dll", false, true), two);
    }

    #[test]
    fn scan_finds_arcdps_and_its_plugins_on_and_off() {
        let d = dir();
        let g = &d.0;
        fs::write(g.join(CHAIN_DLL), pe_with_exports(&["freeextension2"])).unwrap();
        fs::write(g.join("d3d11.dll"), pe_with_exports(&["AXIDPS_DLL_ID"])).unwrap();
        fs::write(g.join("arcdps_b.dll"), plugin()).unwrap();
        fs::write(g.join("arcdps_a.dll.axidps-off"), plugin()).unwrap();
        fs::write(g.join("arcdps_notaplugin.dll"), b"MZ").unwrap();
        fs::write(g.join("Gw2-64.exe"), plugin()).unwrap();
        let f = scan(g);
        assert!(f.arcdps && f.arcdps_on);
        assert_eq!(f.plugins, vec![
            Plugin { file: "arcdps_a.dll".into(), on: false },
            Plugin { file: "arcdps_b.dll".into(), on: true },
        ]);
        fs::write(g.join(CHAIN_DLL), b"MZ nexus").unwrap();
        fs::write(g.join(ARCDPS_OFF), b"").unwrap();
        let f = scan(g);
        assert!(!f.arcdps && !f.arcdps_on);
    }

    #[test]
    fn apply_carries_out_the_list_once() {
        let d = dir();
        let g = &d.0;
        fs::write(g.join("arcdps_a.dll"), plugin()).unwrap();
        fs::write(g.join("arcdps_b.dll.axidps-off"), plugin()).unwrap();
        write_list(g, &[("arcdps".into(), false), ("arcdps_a.dll".into(), false),
            ("arcdps_b.dll".into(), true), ("arcdps_gone.dll".into(), false)]).unwrap();
        let mut lines = vec![];
        apply(g, |l| lines.push(l));
        assert!(g.join(ARCDPS_OFF).exists());
        assert!(g.join("arcdps_a.dll.axidps-off").exists() && !g.join("arcdps_a.dll").exists());
        assert!(g.join("arcdps_b.dll").exists() && !g.join("arcdps_b.dll.axidps-off").exists());
        assert!(!g.join(LIST).exists());
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert!(lines[3].contains("nothing to rename"));

        write_list(g, &[("arcdps".into(), true)]).unwrap();
        apply(g, |_| {});
        assert!(!g.join(ARCDPS_OFF).exists());
    }

    #[test]
    fn restore_turns_everything_on_again() {
        let d = dir();
        let g = &d.0;
        fs::write(g.join("arcdps_a.dll.axidps-off"), plugin()).unwrap();
        fs::write(g.join("other.txt.axidps-off"), b"x").unwrap();
        fs::write(g.join(ARCDPS_OFF), b"").unwrap();
        write_list(g, &[("arcdps_c.dll".into(), false)]).unwrap();
        restore(g).unwrap();
        assert!(g.join("arcdps_a.dll").exists());
        assert!(g.join("other.txt.axidps-off").exists(), "not ours to touch");
        assert!(!g.join(ARCDPS_OFF).exists() && !g.join(LIST).exists());
    }
}
