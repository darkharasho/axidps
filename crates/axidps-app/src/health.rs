//! Whether axidps works in the running game, so the player hears about it when it doesn't
//! instead of finding no overlay: the DLL should be loaded (its game marker exists) within
//! [`LOAD_GRACE`] of the game starting, and once loaded, the DLL and the overlay host should
//! keep their heartbeats in the overlay file moving. The DLL's moves only while the game draws
//! with the overlay on, so once it has moved, its silence is no problem: the game is closing, or
//! the overlay is turned off. Each problem is told once per game run.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use axidps_overlay_shm as fmt;
use axidps_protocol::paths;
use axidps_protocol::v2::RingHost;

use crate::gamedir::{self, DllKind};

/// How long the game may run before a DLL that isn't loaded counts as a problem: it loads with
/// the game's renderer, well before the login screen.
pub const LOAD_GRACE: Duration = Duration::from_secs(90);
/// How long a loaded DLL may go without reaching the overlay: the launcher starts the overlay
/// host at once and the host starts drawing on the DLL's first heartbeat.
pub const CONNECT_GRACE: Duration = Duration::from_secs(60);
/// A heartbeat that hasn't moved for this long is still.
const STILL: Duration = Duration::from_secs(10);

/// What is wrong, with the game running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// The game runs but axidps's DLL isn't loaded in it; why, as far as the game folder says.
    NotLoaded(Cause),
    /// The DLL is loaded but it and the overlay host don't both keep their heartbeats moving.
    NotConnected,
}

/// What the game folder's `d3d11.dll` says about a DLL that isn't loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// Ours is there; the game didn't load it.
    NotLoadedByGame,
    /// Another program's `d3d11.dll` is there.
    Replaced,
    /// No `d3d11.dll`.
    Missing,
    /// The game folder isn't known, or the file can't be read.
    Unknown,
}

impl Cause {
    pub fn of(game: Option<&Path>) -> Cause {
        let Some(game) = game else {
            return Cause::Unknown;
        };
        match gamedir::classify(&game.join("d3d11.dll")) {
            Ok(DllKind::Ours(_)) => Cause::NotLoadedByGame,
            Ok(DllKind::Foreign) => Cause::Replaced,
            Ok(DllKind::Missing) => Cause::Missing,
            Err(_) => Cause::Unknown,
        }
    }
}

impl Problem {
    pub fn title(&self) -> &'static str {
        match self {
            Problem::NotLoaded(_) => "AxiDPS isn't loaded in Guild Wars 2",
            Problem::NotConnected => "The AxiDPS overlay can't reach the game",
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))] // the tray notification
    pub fn text(&self) -> &'static str {
        match self {
            Problem::NotLoaded(Cause::NotLoadedByGame) => {
                "Its d3d11.dll is in the game folder, but the game didn't load it. Restart the game; if it keeps happening, open the app log from the AxiDPS tray menu."
            }
            Problem::NotLoaded(Cause::Replaced) => {
                "Another program's d3d11.dll is in the game folder. AxiDPS puts its own back when the game closes; restart the game then."
            }
            Problem::NotLoaded(Cause::Missing) => {
                "Its d3d11.dll isn't in the game folder. AxiDPS installs it when the game closes; restart the game then."
            }
            Problem::NotLoaded(Cause::Unknown) => {
                "Restart the game. If it keeps happening, open the app log from the AxiDPS tray menu."
            }
            Problem::NotConnected => {
                "The game loaded AxiDPS, but the overlay isn't connected, so nothing shows in game. Open the app log from the AxiDPS tray menu to see why."
            }
        }
    }

    /// One line for the app log.
    pub fn log_line(&self) -> String {
        match self {
            Problem::NotLoaded(c) => format!("{} ({c:?})", self.title()),
            Problem::NotConnected => self.title().to_string(),
        }
    }
}

/// What one look saw.
#[derive(Debug, Clone, Copy, Default)]
pub struct Seen {
    pub game_running: bool,
    /// The DLL's game marker exists.
    pub marker: bool,
    /// The heartbeats in the overlay file, if it can be read.
    pub dll_hb: Option<u64>,
    pub host_hb: Option<u64>,
}

/// A heartbeat and when it last moved. The first value seen is no move: the overlay file
/// outlives the game, so it may be from the last run.
#[derive(Debug, Default)]
struct Beat(Option<(u64, Option<Instant>)>);

impl Beat {
    fn see(&mut self, value: Option<u64>, now: Instant) {
        match (value, self.0) {
            (Some(v), Some((old, _))) if v == old => {}
            (Some(v), Some(_)) => self.0 = Some((v, Some(now))),
            (Some(v), None) => self.0 = Some((v, None)),
            (None, _) => {}
        }
    }

    /// Moved within [`STILL`], and not just zero.
    fn live(&self, now: Instant) -> bool {
        self.0
            .is_some_and(|(v, at)| v != 0 && at.is_some_and(|at| now.duration_since(at) < STILL))
    }
}

/// Follows one game run at a time.
#[derive(Debug, Default)]
pub struct Health {
    game_since: Option<Instant>,
    loaded_since: Option<Instant>,
    /// Since when the DLL and host haven't both beaten (cleared while they do).
    apart_since: Option<Instant>,
    dll: Beat,
    host: Beat,
    /// The DLL's heartbeat has moved in this game run, so the game did load it.
    dll_beat: bool,
    current: Option<Problem>,
    told_not_loaded: bool,
    told_not_connected: bool,
}

impl Health {
    /// Takes in one look; returns a problem to tell the player about, once per kind per game
    /// run. `cause` is asked only when the DLL isn't loaded.
    pub fn observe(
        &mut self,
        now: Instant,
        seen: Seen,
        cause: impl FnOnce() -> Cause,
    ) -> Option<Problem> {
        if !seen.game_running {
            *self = Health::default();
            return None;
        }
        let game_since = *self.game_since.get_or_insert(now);
        self.dll.see(seen.dll_hb, now);
        self.host.see(seen.host_hb, now);
        let dll_live = self.dll.live(now);
        self.dll_beat |= dll_live;
        let loaded = seen.marker || self.dll_beat;
        if !loaded {
            self.loaded_since = None;
        } else if self.loaded_since.is_none() {
            self.loaded_since = Some(now);
        }
        let problem = if !loaded {
            (now.duration_since(game_since) >= LOAD_GRACE).then(|| Problem::NotLoaded(cause()))
        } else if self.dll_beat && !dll_live {
            // Not drawing, so the host has nothing to do either.
            self.apart_since = None;
            None
        } else {
            // From whichever is later: loading, or losing the connection (an overlay host that
            // crashed is restarted in a few seconds).
            let connected = dll_live && self.host.live(now);
            if connected {
                self.apart_since = None;
                None
            } else {
                let apart = *self.apart_since.get_or_insert(now);
                let since = apart.max(self.loaded_since.unwrap_or(now));
                (now.duration_since(since) >= CONNECT_GRACE).then_some(Problem::NotConnected)
            }
        };
        self.current = problem.clone();
        let told = match &problem {
            Some(Problem::NotLoaded(_)) => &mut self.told_not_loaded,
            Some(Problem::NotConnected) => &mut self.told_not_connected,
            None => return None,
        };
        if *told {
            return None;
        }
        *told = true;
        problem
    }

    /// The problem right now, for the tray's status line.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn current(&self) -> Option<&Problem> {
        self.current.as_ref()
    }
}

/// Where to look: the DLL's game marker and the overlay file, in this system's shared folder.
#[derive(Debug, Default)]
pub struct Paths {
    marker: Option<PathBuf>,
    overlay: Option<PathBuf>,
}

impl Paths {
    pub fn find() -> Paths {
        let host = if cfg!(windows) {
            RingHost::Windows
        } else {
            RingHost::Unix
        };
        Paths {
            marker: paths::game_marker_path(host).ok(),
            overlay: paths::overlay_frames_path(host).ok(),
        }
    }

    /// One look, with whether the game runs.
    pub fn look(&self, game_running: bool) -> Seen {
        if !game_running {
            return Seen::default();
        }
        let (dll_hb, host_hb) = self
            .overlay
            .as_deref()
            .map_or((None, None), read_heartbeats);
        Seen {
            game_running,
            marker: self.marker.as_deref().is_some_and(Path::exists)
                // Under Wine, DLLs from before the shared folder keep it here.
                || (cfg!(unix) && Path::new(paths::LEGACY_GAME_MARKER).exists()),
            dll_hb,
            host_hb,
        }
    }
}

/// The DLL and host heartbeats in the overlay file at `path`, if it is there and long enough.
pub fn read_heartbeats(path: &Path) -> (Option<u64>, Option<u64>) {
    let Ok(mut f) = std::fs::File::open(path) else {
        return (None, None);
    };
    let mut at = |off: usize| -> Option<u64> {
        let mut b = [0u8; 8];
        f.seek(SeekFrom::Start(off as u64)).ok()?;
        f.read_exact(&mut b).ok()?;
        Some(u64::from_le_bytes(b))
    };
    let host = at(fmt::HOST_HB_OFF);
    let dll = at(fmt::DLL_HB_OFF);
    (dll, host)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(h: &mut Health, t0: Instant, secs: u64, seen: Seen) -> Option<Problem> {
        h.observe(t0 + Duration::from_secs(secs), seen, || Cause::Replaced)
    }

    fn running(marker: bool, dll: u64, host: u64) -> Seen {
        Seen {
            game_running: true,
            marker,
            dll_hb: Some(dll),
            host_hb: Some(host),
        }
    }

    #[test]
    fn a_working_game_has_no_problem() {
        let t0 = Instant::now();
        let mut h = Health::default();
        for s in (0..600).step_by(15) {
            assert_eq!(look(&mut h, t0, s, running(true, s + 1, s + 1)), None);
        }
        assert_eq!(h.current(), None);
    }

    #[test]
    fn a_dll_that_never_loads_is_told_once_after_the_grace() {
        let t0 = Instant::now();
        let mut h = Health::default();
        let none = Seen {
            game_running: true,
            ..Seen::default()
        };
        assert_eq!(look(&mut h, t0, 0, none), None);
        assert_eq!(look(&mut h, t0, 75, none), None);
        assert_eq!(
            look(&mut h, t0, 90, none),
            Some(Problem::NotLoaded(Cause::Replaced))
        );
        assert_eq!(look(&mut h, t0, 105, none), None, "once per game run");
        assert_eq!(h.current(), Some(&Problem::NotLoaded(Cause::Replaced)));
        // The game closes and starts again: a new run.
        assert_eq!(look(&mut h, t0, 120, Seen::default()), None);
        assert_eq!(h.current(), None);
        assert_eq!(look(&mut h, t0, 135, none), None);
        assert!(look(&mut h, t0, 225, none).is_some());
    }

    #[test]
    fn a_loaded_dll_without_an_overlay_is_not_connected() {
        let t0 = Instant::now();
        let mut h = Health::default();
        // Marker there, the overlay file never written (no host).
        let lone = Seen {
            game_running: true,
            marker: true,
            ..Seen::default()
        };
        assert_eq!(look(&mut h, t0, 0, lone), None);
        assert_eq!(look(&mut h, t0, 45, lone), None);
        assert_eq!(look(&mut h, t0, 60, lone), Some(Problem::NotConnected));
        // The host comes up and both beat: fixed, and the status line clears.
        assert_eq!(look(&mut h, t0, 75, running(true, 5, 5)), None);
        assert_eq!(look(&mut h, t0, 90, running(true, 6, 6)), None);
        assert_eq!(h.current(), None);
    }

    #[test]
    fn a_host_that_stops_beating_is_noticed() {
        let t0 = Instant::now();
        let mut h = Health::default();
        for s in (0..=60).step_by(15) {
            assert_eq!(look(&mut h, t0, s, running(true, s + 1, s + 1)), None);
        }
        // The host freezes at 61 while the DLL keeps going: told a grace after it was seen.
        for s in (75..135).step_by(15) {
            assert_eq!(look(&mut h, t0, s, running(true, s + 1, 61)), None);
        }
        assert_eq!(
            look(&mut h, t0, 135, running(true, 136, 61)),
            Some(Problem::NotConnected)
        );
    }

    #[test]
    fn a_game_that_stops_drawing_is_no_problem() {
        // On Windows there is no marker: closing the game stops the DLL's heartbeat while the
        // process is still there, and so does turning the overlay off. With the marker (Wine)
        // it is the same.
        for marker in [false, true] {
            let t0 = Instant::now();
            let mut h = Health::default();
            for s in (0..=300).step_by(15) {
                assert_eq!(look(&mut h, t0, s, running(marker, s + 1, s + 1)), None);
            }
            for s in (315..=600).step_by(15) {
                assert_eq!(look(&mut h, t0, s, running(marker, 301, 301)), None);
                assert_eq!(h.current(), None);
            }
            // Drawing again, but the host never comes back: told a grace after that.
            for s in (615..675).step_by(15) {
                assert_eq!(look(&mut h, t0, s, running(marker, s + 1, 301)), None);
            }
            assert_eq!(
                look(&mut h, t0, 675, running(marker, 676, 301)),
                Some(Problem::NotConnected)
            );
        }
    }

    #[test]
    fn a_heartbeat_left_from_the_last_run_is_not_a_loaded_dll() {
        let t0 = Instant::now();
        let mut h = Health::default();
        for s in (0..90).step_by(15) {
            assert_eq!(look(&mut h, t0, s, running(false, 500, 500)), None);
        }
        assert_eq!(
            look(&mut h, t0, 90, running(false, 500, 500)),
            Some(Problem::NotLoaded(Cause::Replaced))
        );
    }

    #[test]
    fn heartbeats_read_from_the_overlay_file() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("axidps-overlay");
        assert_eq!(read_heartbeats(&p), (None, None));
        let mut b = vec![0u8; fmt::DLL_HB_OFF + 8];
        b[fmt::HOST_HB_OFF..fmt::HOST_HB_OFF + 8].copy_from_slice(&7u64.to_le_bytes());
        b[fmt::DLL_HB_OFF..fmt::DLL_HB_OFF + 8].copy_from_slice(&9u64.to_le_bytes());
        std::fs::write(&p, &b).unwrap();
        assert_eq!(read_heartbeats(&p), (Some(9), Some(7)));
        std::fs::write(&p, &b[..100]).unwrap();
        assert_eq!(read_heartbeats(&p), (None, Some(7)));
    }

    #[test]
    fn cause_reads_the_game_folders_dll() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(Cause::of(None), Cause::Unknown);
        assert_eq!(Cause::of(Some(tmp.path())), Cause::Missing);
        std::fs::write(tmp.path().join("d3d11.dll"), b"arcdps").unwrap();
        assert_eq!(Cause::of(Some(tmp.path())), Cause::Replaced);
        std::fs::write(
            tmp.path().join("d3d11.dll"),
            b"MZ ours axidps-dll-version=0.2.0\0 tail",
        )
        .unwrap();
        assert_eq!(Cause::of(Some(tmp.path())), Cause::NotLoadedByGame);
    }
}
