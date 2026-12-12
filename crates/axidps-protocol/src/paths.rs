//! Where axidps keeps its IPC files and its config folder, per host.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;

use crate::v2::RingHost;

/// The game-folder name of the `d3d11.dll` axidps moved aside (arcdps, Nexus or another
/// loader); the axidps DLL chain-loads it. Not `arcdps_*.dll`: arcdps loads every such file in
/// the game folder as an extension and warns that this one has no init export. Not
/// `d3d11_chainload.dll` either: arcdps chain-loads that name itself.
pub const CHAIN_DLL: &str = "axidps_chain_d3d11.dll";
/// What [`CHAIN_DLL`] was called before 0.2.0-rc.4. The launcher renames it; the DLL still
/// loads it when [`CHAIN_DLL`] is missing.
pub const LEGACY_CHAIN_DLL: &str = "arcdps_d3d11.dll";

/// The file in [`config_dir`] where the Windows launcher writes its own exe path, so the DLL
/// can start it when the game starts.
pub const LAUNCHER_PATH_FILE: &str = "launcher-path.txt";

/// The named mutex a running Windows launcher holds (per login session). The DLL checks it to
/// tell whether the launcher already runs.
pub const LAUNCHER_MUTEX: &str = "Local\\axidps-launcher";

/// The launcher exe named by the text of [`LAUNCHER_PATH_FILE`]: its first line, trimmed.
/// `None` when that is empty.
pub fn parse_launcher_path(text: &str) -> Option<PathBuf> {
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| PathBuf::from(line))
}

/// The overlay frame file (host-to-game shared frames) for `host`, in the shared folder
/// ([`crate::shared::dir`], created and checked by this call, as by the ones below).
pub fn overlay_frames_path(host: RingHost) -> io::Result<PathBuf> {
    crate::shared::file(host, OVERLAY_FILE)
}

/// The texture styling rules (host-to-game, `axidps_overlay_shm::texstyle`) for `host`.
pub fn texstyle_path(host: RingHost) -> io::Result<PathBuf> {
    crate::shared::file(host, TEXSTYLE_FILE)
}

/// The world markers (host-to-game, `axidps_overlay_shm::world`) for `host`.
pub fn world_path(host: RingHost) -> io::Result<PathBuf> {
    crate::shared::file(host, WORLD_FILE)
}

/// The world layers (host-to-game, `axidps_overlay_shm::layers`) for `host`.
pub fn layers_path(host: RingHost) -> io::Result<PathBuf> {
    crate::shared::file(host, LAYERS_FILE)
}

/// The world layers' texture atlas (host-to-game, `axidps_overlay_shm::atlas`) for `host`.
pub fn atlas_path(host: RingHost) -> io::Result<PathBuf> {
    crate::shared::file(host, ATLAS_FILE)
}

/// The character outline settings (host-to-game, `axidps_overlay_shm::outline`) for `host`.
pub fn outline_path(host: RingHost) -> io::Result<PathBuf> {
    crate::shared::file(host, OUTLINE_FILE)
}

/// The cursor replacements (host-to-game) and the game cursors seen (game-to-host),
/// `axidps_overlay_shm::cursors`, for `host`.
pub fn cursors_path(host: RingHost) -> io::Result<PathBuf> {
    crate::shared::file(host, CURSORS_FILE)
}

/// The live stats feed the overlay meter reads, for `host`.
pub fn live_feed_path(host: RingHost) -> io::Result<PathBuf> {
    crate::shared::file(host, LIVE_FILE)
}

/// The file the DLL keeps while it is loaded in the game, for `host`. Under Wine it is how the
/// Linux launcher's systemd path unit learns that the game started; a game that crashed leaves
/// it behind, so the launcher removes it when it quits after the game.
pub fn game_marker_path(host: RingHost) -> io::Result<PathBuf> {
    crate::shared::file(host, MARKER_FILE)
}

/// The names of the shared files in the shared folder (the names they had in `/dev/shm`).
pub const OVERLAY_FILE: &str = "axidps-overlay";
pub const TEXSTYLE_FILE: &str = "axidps-texstyle";
pub const WORLD_FILE: &str = "axidps-world";
pub const LAYERS_FILE: &str = "axidps-layers";
pub const ATLAS_FILE: &str = "axidps-atlas";
pub const OUTLINE_FILE: &str = "axidps-outline";
pub const CURSORS_FILE: &str = "axidps-cursors";
pub const LIVE_FILE: &str = "axidps-live.json";
/// Core's raw combat events for `combat` plugins, beside the live feed.
pub const COMBAT_FILE: &str = "axidps-combat.json";
pub const MARKER_FILE: &str = "axidps-game";

/// Where DLLs from before the shared folder keep their game marker (Linux view). The
/// launcher's path unit still watches it, so a game running such a DLL still starts it.
pub const LEGACY_GAME_MARKER: &str = "/dev/shm/axidps-game";

/// Where axidps saves fight logs, under the Documents folder:
/// `<documents>/Guild Wars 2/axidps/logs`. The one definition; core, the tray and the
/// launcher's prefix lookup all use it.
pub fn log_dir_in(documents: &std::path::Path) -> PathBuf {
    documents.join("Guild Wars 2").join("axidps").join("logs")
}

/// Where older versions saved fight logs (arcdps's own folder), under the Documents folder:
/// `<documents>/Guild Wars 2/addons/arcdps/arcdps.cbtlogs`. Past fights are still listed from it.
pub fn legacy_log_dir_in(documents: &std::path::Path) -> PathBuf {
    documents
        .join("Guild Wars 2")
        .join("addons")
        .join("arcdps")
        .join("arcdps.cbtlogs")
}

/// axidps's config folder: `%APPDATA%\axidps` on Windows, else `$XDG_CONFIG_HOME/axidps` or
/// `$HOME/.config/axidps`.
///
/// On Windows the user's real Roaming folder comes from the shell ([`known_folder`]), not the
/// `APPDATA` variable: multi-account launchers such as Gw2Launcher point that variable at a
/// per-account copy, so the DLL in their game would miss the launcher path file and the
/// settings. The variable is the fallback.
pub fn config_dir() -> Option<PathBuf> {
    config_dir_from(
        windows_folder(known_folder::Folder::Roaming, "APPDATA"),
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
        cfg!(windows),
    )
}

/// [`config_dir`] with its inputs passed in.
pub fn config_dir_from(
    appdata: Option<OsString>,
    xdg: Option<OsString>,
    home: Option<OsString>,
    windows: bool,
) -> Option<PathBuf> {
    let base = if windows {
        PathBuf::from(appdata.filter(|v| !v.is_empty())?)
    } else {
        match xdg.filter(|v| !v.is_empty()) {
            Some(x) => PathBuf::from(x),
            None => PathBuf::from(home.filter(|v| !v.is_empty())?).join(".config"),
        }
    };
    Some(base.join("axidps"))
}

/// axidps's data folder (plugin file storage): `%LOCALAPPDATA%\axidps` on Windows, else
/// `$XDG_DATA_HOME/axidps` or `$HOME/.local/share/axidps`.
pub fn data_dir() -> Option<PathBuf> {
    data_dir_from(
        cfg!(windows),
        windows_folder(known_folder::Folder::Local, "LOCALAPPDATA"),
        std::env::var_os("XDG_DATA_HOME"),
        std::env::var_os("HOME").map(PathBuf::from),
    )
}

/// The real `folder` on Windows, else (or when the shell gives none) the variable `var`.
fn windows_folder(folder: known_folder::Folder, var: &str) -> Option<OsString> {
    known_folder::path(folder)
        .map(OsString::from)
        .or_else(|| std::env::var_os(var))
}

/// The user's own AppData folders as the shell knows them.
mod known_folder {
    use std::path::PathBuf;

    #[derive(Clone, Copy)]
    pub enum Folder {
        Roaming,
        Local,
    }

    /// `folder` for the user this process runs as. Asked with the process token first: the
    /// shell then expands the folder's `%USERPROFILE%` from the user's profile, where without
    /// a token it would use this process's (possibly redirected) variables. Wine has no
    /// token form, so it falls back to the plain call. `None` when both fail.
    #[cfg(windows)]
    pub fn path(folder: Folder) -> Option<PathBuf> {
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::Security::{TOKEN_IMPERSONATE, TOKEN_QUERY};
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
        use windows::Win32::UI::Shell::{
            FOLDERID_LocalAppData, FOLDERID_RoamingAppData, KF_FLAG_DONT_VERIFY,
            SHGetKnownFolderPath,
        };

        let id = match folder {
            Folder::Roaming => FOLDERID_RoamingAppData,
            Folder::Local => FOLDERID_LocalAppData,
        };
        let ask = |token: HANDLE| -> Option<PathBuf> {
            // SAFETY: the returned string is read once and then freed with CoTaskMemFree, as
            // the API requires (it is set even when the call fails).
            unsafe {
                let p = SHGetKnownFolderPath(&id, KF_FLAG_DONT_VERIFY, token).ok()?;
                let path = p
                    .to_string()
                    .ok()
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from);
                CoTaskMemFree(Some(p.0 as *const _));
                path
            }
        };
        let mut token = HANDLE::default();
        // SAFETY: plain Win32 calls; the token handle is closed once.
        let with_token = unsafe {
            OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_QUERY | TOKEN_IMPERSONATE,
                &mut token,
            )
            .ok()
            .and_then(|()| {
                let path = ask(token);
                let _ = CloseHandle(token);
                path
            })
        };
        with_token.or_else(|| ask(HANDLE::default()))
    }

    #[cfg(not(windows))]
    pub fn path(_: Folder) -> Option<PathBuf> {
        None
    }
}

/// [`data_dir`] with its inputs passed in.
pub fn data_dir_from(
    windows: bool,
    localappdata: Option<OsString>,
    xdg_data: Option<OsString>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    let base = if windows {
        PathBuf::from(localappdata.filter(|v| !v.is_empty())?)
    } else {
        match xdg_data.filter(|v| !v.is_empty()) {
            Some(x) => PathBuf::from(x),
            None => home
                .filter(|v| !v.as_os_str().is_empty())?
                .join(".local/share"),
        }
    };
    Some(base.join("axidps"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_folders_under_documents() {
        let d = std::path::Path::new("/d");
        assert_eq!(log_dir_in(d), PathBuf::from("/d/Guild Wars 2/axidps/logs"));
        assert_eq!(
            legacy_log_dir_in(d),
            PathBuf::from("/d/Guild Wars 2/addons/arcdps/arcdps.cbtlogs")
        );
        // A Windows Documents folder gets the same tail.
        let win = log_dir_in(std::path::Path::new(r"C:\Users\player\Documents"));
        assert!(win.ends_with("Guild Wars 2/axidps/logs"), "{win:?}");
    }

    /// A path function under test.
    type PathFn = fn(RingHost) -> io::Result<PathBuf>;

    #[test]
    fn shared_files_are_in_the_shared_folder() {
        let names: [(PathFn, &str); 8] = [
            (overlay_frames_path, "axidps-overlay"),
            (texstyle_path, "axidps-texstyle"),
            (layers_path, "axidps-layers"),
            (atlas_path, "axidps-atlas"),
            (outline_path, "axidps-outline"),
            (cursors_path, "axidps-cursors"),
            (live_feed_path, "axidps-live.json"),
            (game_marker_path, "axidps-game"),
        ];
        for (f, name) in names {
            let p = f(RingHost::Windows).unwrap();
            assert_eq!(p, std::env::temp_dir().join("axidps").join(name));
            #[cfg(target_os = "linux")]
            {
                let uid = crate::shared::uid_from_status(
                    &std::fs::read_to_string("/proc/self/status").unwrap(),
                )
                .unwrap();
                assert_eq!(
                    f(RingHost::Unix).unwrap(),
                    std::path::Path::new(&format!("/dev/shm/axidps-{uid}/{name}"))
                );
            }
        }
    }
    #[test]
    fn launcher_path_text() {
        assert_eq!(
            parse_launcher_path("C:\\P\\axidps\\axidps.exe\r\n"),
            Some(PathBuf::from("C:\\P\\axidps\\axidps.exe"))
        );
        assert_eq!(parse_launcher_path("  \n"), None);
        assert_eq!(parse_launcher_path(""), None);
    }
    #[test]
    fn config_dir_rules() {
        assert_eq!(
            config_dir_from(Some("C:\\U\\AppData\\Roaming".into()), None, None, true),
            Some(PathBuf::from("C:\\U\\AppData\\Roaming").join("axidps"))
        );
        assert_eq!(
            config_dir_from(None, Some("/x".into()), Some("/h".into()), false),
            Some("/x/axidps".into())
        );
        assert_eq!(
            config_dir_from(None, Some("".into()), Some("/h".into()), false),
            Some("/h/.config/axidps".into())
        );
        assert_eq!(config_dir_from(None, None, None, false), None);
    }
    #[test]
    fn data_dir_rules() {
        assert_eq!(
            data_dir_from(true, Some("C:\\U\\AppData\\Local".into()), None, None),
            Some(PathBuf::from("C:\\U\\AppData\\Local").join("axidps"))
        );
        assert_eq!(
            data_dir_from(false, None, Some("/x".into()), Some("/h".into())),
            Some("/x/axidps".into())
        );
        assert_eq!(
            data_dir_from(false, None, Some("".into()), Some("/h".into())),
            Some("/h/.local/share/axidps".into())
        );
        assert_eq!(data_dir_from(false, None, None, None), None);
    }
}
