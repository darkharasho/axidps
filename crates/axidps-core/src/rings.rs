//! Every game client's ring. Each game process writes its own ring in the shared folder
//! (`axidps_protocol::v2::process_ring_path`), so a second client no longer replaces the
//! first one's; core reads all of them, each into its own processor, and writes every
//! client's logs.
//!
//! The live feed, the heal relay and the recording (`App::live`, `relay`, `rec`) follow one
//! client at a time, the primary: the first live client. When it goes, the next live one takes
//! them over.
//!
//! A ring's game is gone when its producer clears the active flag, its file is replaced or
//! removed, or its heartbeat stays still (and the ring quiet) for [`STILL_FLUSH`] (a crashed
//! game never clears the flag). Then the fight in progress is flushed. A per-process ring is removed once its game is
//! gone for good (flag cleared, or still for [`STILL_REMOVE`]): the DLL never removes its own,
//! as it keeps the writer until the process ends.
//!
//! The legacy ring (`axidps_protocol::v2::legacy_ring_path`, from DLLs before per-process
//! rings) is still read, as before: kept while inactive, reopened when replaced.

use std::cell::RefCell;
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use axidps_core::replay::Step;
use axidps_core::rules::WvwRules;
use axidps_protocol::v2::{Event, RingHost, legacy_ring_path};
use axidps_ringbuf::v2::{EventReader, Liveness, list_rings};

use super::{App, Live, LogWriter, RecFile, RelayLink, err, out, waiting_line};

/// A heartbeat still this long (on core's clock, which stops while the machine sleeps) means
/// the game is gone: its fight is flushed. Far longer than any loading screen: the DLL beats
/// from its own thread.
pub const STILL_FLUSH: Duration = Duration::from_secs(60);
/// A per-process ring whose heartbeat stays still this long is removed.
pub const STILL_REMOVE: Duration = Duration::from_secs(600);

/// One game client's ring and what is built from it.
struct Source {
    reader: EventReader,
    app: App,
    liveness: Liveness,
    /// Its game is gone and the processor has been flushed for it.
    flushed: bool,
    /// A per-process ring in the shared folder: core removes it once its game is gone for good.
    owned: bool,
    /// Holds the live feed, relay and recording.
    primary: bool,
}

/// The live feed, relay and recording, moved between apps.
struct Extras(Option<Live>, Option<RelayLink>, Option<RecFile>);

fn take_extras(app: &mut App) -> Extras {
    Extras(app.live.take(), app.relay.take(), app.rec.take())
}

fn put_extras(app: &mut App, e: Extras) {
    (app.live, app.relay, app.rec) = (e.0, e.1, e.2);
}

/// Whether the wall-clock heartbeat `hb_ms` is older than `age`.
fn beat_older_than(hb_ms: u64, age: Duration) -> bool {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    now.saturating_sub(hb_ms) > u64::try_from(age.as_millis()).unwrap_or(u64::MAX)
}

pub struct Rings {
    /// `--ring`: only this ring is read (never removed).
    fixed: Option<PathBuf>,
    /// The shared folder (created and checked on each call) and the legacy ring's path.
    shared: fn() -> io::Result<PathBuf>,
    legacy: PathBuf,
    /// Holds the extras while no source does; its processor never sees an event.
    idle: App,
    rules: WvwRules,
    list: Vec<Source>,
    seen_any: bool,
    said_waiting: bool,
    /// Messages already printed (open and folder errors), so a poll does not repeat them.
    said: HashSet<String>,
    /// Dead games' rings that could not be deleted yet (see [`Rings::remove_ring`]).
    doomed: HashSet<PathBuf>,
}

impl Rings {
    /// `app` holds the live feed, relay and recording; per-client apps are its siblings.
    pub fn new(fixed: Option<PathBuf>, app: App, rules: WvwRules) -> Self {
        Rings {
            fixed,
            shared: || axidps_protocol::shared::dir(RingHost::current_build()),
            legacy: legacy_ring_path(RingHost::current_build()),
            idle: app,
            rules,
            list: Vec::new(),
            seen_any: false,
            said_waiting: false,
            said: HashSet::new(),
            doomed: HashSet::new(),
        }
    }

    fn say_once(&mut self, msg: String) {
        if self.said.insert(msg.clone()) {
            err(format_args!("{msg}"));
        }
    }

    /// The app holding the live feed, relay and recording.
    pub fn holder(&mut self) -> &mut App {
        match self.list.iter_mut().find(|s| s.primary) {
            Some(s) => &mut s.app,
            None => &mut self.idle,
        }
    }

    /// The rings to read, with whether core owns (may remove) each.
    fn candidates(&mut self) -> Vec<(PathBuf, bool)> {
        if let Some(r) = &self.fixed {
            return vec![(r.clone(), false)];
        }
        let mut out = Vec::new();
        match (self.shared)() {
            Ok(d) => match list_rings(&d) {
                Ok(v) => out.extend(v.into_iter().map(|p| (p, true))),
                Err(e) => self.say_once(format!("cannot list the rings in {}: {e}", d.display())),
            },
            Err(e) => self.say_once(format!("no shared folder for the event rings: {e}")),
        }
        out.push((self.legacy.clone(), false));
        out
    }

    /// Open the rings not read yet.
    pub fn scan(&mut self) {
        for path in self.doomed.clone() {
            self.remove_ring(path);
        }
        let candidates = self.candidates();
        for (path, owned) in candidates {
            self.open(&path, owned);
        }
        if self.list.is_empty() && !self.said_waiting {
            self.said_waiting = true;
            let shown = match &self.fixed {
                Some(r) => r.clone(),
                None => (self.shared)().unwrap_or_else(|_| self.legacy.clone()),
            };
            out(format_args!(
                "{}",
                waiting_line(&shown, self.fixed.is_none())
            ));
        }
    }

    /// Open the ring at `path` unless it is read already. Returns whether it was opened.
    fn open(&mut self, path: &Path, owned: bool) -> bool {
        if self.doomed.contains(path) || self.list.iter().any(|s| s.reader.path() == path) {
            return false;
        }
        let r = match EventReader::open_at(path) {
            Ok(r) => r,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return false,
            // A file that exists but is not a usable ring is reported once per kind.
            Err(e) => {
                self.say_once(format!("cannot open the ring at {}: {e}", path.display()));
                return false;
            }
        };
        let active = r.is_producer_active();
        // A crashed game's ring left from before is not a live client to show.
        let fresh =
            active && (r.heartbeat_ms() == 0 || !beat_older_than(r.heartbeat_ms(), STILL_FLUSH));
        out(format_args!(
            "reading ring {} (producer {})",
            path.display(),
            if active { "active" } else { "inactive" }
        ));
        self.said_waiting = false;
        self.seen_any = true;
        self.list.push(Source {
            reader: r,
            app: self.idle.sibling(self.rules),
            liveness: Liveness::new(),
            flushed: false,
            owned,
            primary: false,
        });
        // A legacy (or `--ring`) primary yields to a per-process ring: an old DLL's crashed game
        // leaves the legacy ring marked active with no heartbeat, so it never looks gone.
        let held = self
            .list
            .iter()
            .any(|s| s.primary && !s.flushed && (s.owned || !owned));
        if fresh && !held {
            self.make_primary(self.list.len() - 1);
        }
        true
    }

    /// Give source `i` the live feed, relay and recording. It is a new game run: the meter must
    /// not show the previous run's last fight, and game time restarts.
    fn make_primary(&mut self, i: usize) {
        let extras = match self.list.iter().position(|s| s.primary) {
            Some(j) => {
                self.list[j].primary = false;
                take_extras(&mut self.list[j].app)
            }
            None => take_extras(&mut self.idle),
        };
        let s = &mut self.list[i];
        put_extras(&mut s.app, extras);
        s.primary = true;
        // The run started when its ring was made (a per-process ring is new with each run; the
        // legacy ring is reused, so its run is taken to start now).
        let made = s
            .owned
            .then(|| std::fs::metadata(s.reader.path()).and_then(|m| m.created()).ok())
            .flatten();
        let now = std::time::SystemTime::now();
        let since = made.filter(|t| *t <= now).unwrap_or(now);
        let since_ms = since
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        if let Some(l) = s.app.live.as_mut() {
            l.past.set_session_start(since_ms);
            l.stats.clear();
            l.meters.clear();
            l.around.clear();
            l.squad.clear();
            l.positions.clear();
            l.wvw.clear();
        }
        if let Some(link) = s.app.relay.as_mut() {
            link.clock = None;
            link.last_time = 0;
        }
    }

    /// Read every ring once, flush the fights of games that are gone, and drop their rings.
    pub fn poll(&mut self, now: Instant, buf: &mut Vec<(u64, Event)>) {
        let mut remove = Vec::new();
        for (i, s) in self.list.iter_mut().enumerate() {
            // Sample the flags before reading: the producer clears its flag after its last
            // push, so a read after seeing the flag clear drains the ring.
            let replaced = s.reader.is_replaced();
            let inactive = !s.reader.is_producer_active();
            let hb = s.reader.heartbeat_ms();
            if s.app.pump(&mut s.reader, buf) {
                s.liveness.still_for(hb, now);
                s.liveness.busy(now);
                s.flushed = false;
            }
            let still = s.liveness.still_for(hb, now).unwrap_or_default();
            s.app.pump_relay();
            if (replaced || inactive || still >= STILL_FLUSH) && !s.flushed {
                s.app.drain(&mut s.reader, buf);
                s.app.step(Step::Flush);
                s.app.flush_recording();
                s.flushed = true;
                // The game stopped: leave the room and stop placing peer heals (the clock no
                // longer advances). The next run's GroupKey joins again.
                if let Some(link) = s.app.relay.as_mut() {
                    link.set_room(None);
                    link.clock = None;
                }
            }
            // A replaced ring (new game run, new inode) is reopened by the next scan. An
            // inactive legacy ring that still exists is kept: reopening it would replay it.
            if replaced || (s.owned && s.flushed && (inactive || still >= STILL_REMOVE)) {
                remove.push(i);
            }
        }
        for &i in remove.iter().rev() {
            let mut s = self.list.remove(i);
            let ours = s.owned && !s.reader.is_replaced();
            let path = s.reader.path().to_path_buf();
            if s.primary {
                put_extras(&mut self.idle, take_extras(&mut s.app));
            }
            // Unmapped first: Windows refuses to delete a file that is still mapped.
            drop(s);
            if ours {
                self.remove_ring(path);
            }
        }
        // The primary's game is gone: the next live client takes the feed over.
        if !self.list.iter().any(|s| s.primary && !s.flushed)
            && let Some(i) = self.list.iter().position(|s| !s.flushed)
        {
            self.make_primary(i);
        }
    }

    /// Delete a dead game's ring. While its game process still has it open (it may be ending
    /// yet), Windows refuses, or only marks it for deletion and keeps listing it: so it is tried
    /// again on each scan, and not read meanwhile, until it is gone.
    fn remove_ring(&mut self, path: PathBuf) {
        match std::fs::remove_file(&path) {
            Ok(()) => {
                if self.doomed.insert(path.clone()) {
                    out(format_args!("removed the ring {}", path.display()));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                self.doomed.remove(&path);
            }
            Err(e) => {
                if self.doomed.insert(path.clone()) {
                    err(format_args!(
                        "cannot remove the ring {} yet: {e}",
                        path.display()
                    ));
                }
            }
        }
    }

    /// `--exit-when-idle`: a ring was read and every game is gone.
    pub fn all_gone(&self) -> bool {
        self.seen_any && self.list.iter().all(|s| s.flushed)
    }

    /// Drain every ring, flush every fight, and return the log writer to wait on.
    pub fn finish(mut self, buf: &mut Vec<(u64, Event)>) -> Rc<RefCell<LogWriter>> {
        for s in &mut self.list {
            s.app.drain(&mut s.reader, buf);
            s.app.step(Step::Flush);
            s.app.flush_recording();
        }
        self.holder().write_live(true);
        self.into_writer()
    }

    /// The log writer, once every app holding it is dropped.
    pub fn into_writer(self) -> Rc<RefCell<LogWriter>> {
        let writer = Rc::clone(&self.idle.writer);
        drop(self);
        writer
    }

    #[cfg(test)]
    fn sources(&self) -> Vec<(&Path, bool, bool)> {
        self.list
            .iter()
            .map(|s| (s.reader.path(), s.flushed, s.primary))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axidps_core::processor::Processor;
    use axidps_protocol::v2::ring_file_name;
    use axidps_ringbuf::v2::EventWriter;

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("axidps-rings-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn app(dir: &Path) -> App {
        App {
            processor: Processor::new(WvwRules::default()),
            dir: dir.to_path_buf(),
            default_dir: None,
            mode_folders: false,
            clock: None,
            writer: Rc::new(RefCell::new(LogWriter::start())),
            saved: crate::SavedLogs::new(),
            rec: None,
            header: None,
            live: None,
            relay: None,
            fights: None,
        }
    }

    fn pov(id: u32) -> Event {
        Event::Pov { id }
    }

    thread_local!(static SHARED: RefCell<PathBuf> = const { RefCell::new(PathBuf::new()) });

    /// Rings read from the test folder `d` as the shared folder, with no legacy ring.
    fn rings_in(d: &Path) -> Rings {
        let mut r = Rings::new(None, app(d), WvwRules::default());
        SHARED.with(|s| *s.borrow_mut() = d.to_path_buf());
        // A fn pointer: no captures, so the folder comes from the thread's slot.
        r.shared = || Ok(SHARED.with(|s| s.borrow().clone()));
        r.legacy = d.join("no-legacy-ring");
        r
    }

    /// Rings in a folder, opened as `scan` does for the shared folder.
    fn open_all(r: &mut Rings, dir: &Path) {
        for p in list_rings(dir).unwrap() {
            r.open(&p, true);
        }
    }

    /// Two clients: both rings are read, each into its own processor; the first client
    /// quitting (its writer gone, file removed) leaves the second one read.
    #[test]
    fn every_clients_ring_is_read_into_its_own_processor() {
        let d = scratch("two");
        let a = d.join(ring_file_name(10, 1));
        let b = d.join(ring_file_name(10, 2));
        let wa = EventWriter::create_at(&a).unwrap();
        let wb = EventWriter::create_at(&b).unwrap();
        let mut r = rings_in(&d);
        open_all(&mut r, &d);
        assert_eq!(
            r.sources(),
            vec![(a.as_path(), false, true), (b.as_path(), false, false)]
        );
        // Opening again changes nothing.
        open_all(&mut r, &d);
        assert_eq!(r.sources().len(), 2);
        wa.push(5, &pov(7));
        wb.push(6, &pov(8));
        let mut buf = Vec::new();
        let now = Instant::now();
        r.poll(now, &mut buf);
        assert_eq!(r.list[0].app.processor.registry().pov(), Some(7));
        assert_eq!(r.list[1].app.processor.registry().pov(), Some(8));
        drop(wa); // a clean exit removes its file
        r.poll(now, &mut buf);
        assert_eq!(r.sources(), vec![(b.as_path(), false, true)], "b took over");
        assert!(!r.all_gone());
        drop(wb);
        r.poll(now, &mut buf);
        assert!(r.sources().is_empty());
        assert!(r.all_gone());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// The DLL keeps its writer to the end, so a quitting game only clears its flag: core
    /// flushes it and removes the file itself.
    #[test]
    fn an_inactive_ring_is_flushed_and_removed() {
        let d = scratch("inactive");
        let a = d.join(ring_file_name(11, 1));
        let w = EventWriter::create_at(&a).unwrap();
        let mut r = rings_in(&d);
        open_all(&mut r, &d);
        w.mark_inactive();
        r.poll(Instant::now(), &mut Vec::new());
        assert!(r.sources().is_empty());
        // The game process still maps it here (as the DLL, its writer is never dropped):
        // Windows keeps it until that process ends; it is not read again meanwhile.
        assert!(!a.exists() || r.doomed.contains(&a), "removed, or to be");
        r.scan();
        open_all(&mut r, &d);
        assert!(r.sources().is_empty(), "not read again");
        // The game process ended: the file is gone, and so is the retry.
        #[cfg(windows)]
        drop(w);
        #[cfg(unix)]
        std::mem::forget(w); // as the DLL: its Drop never runs
        r.scan();
        assert!(!a.exists());
        assert!(r.doomed.is_empty());
        drop(r);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A crashed game never clears its flag: its heartbeat going still flushes its fight, and
    /// after longer removes the ring. A heartbeat that moves again keeps it.
    #[test]
    fn a_still_heartbeat_flushes_then_removes() {
        let d = scratch("still");
        let a = d.join(ring_file_name(12, 1));
        let w = EventWriter::create_at(&a).unwrap();
        let mut r = rings_in(&d);
        open_all(&mut r, &d);
        let t0 = Instant::now();
        let mut buf = Vec::new();
        r.poll(t0, &mut buf);
        r.poll(t0 + STILL_FLUSH - Duration::from_secs(1), &mut buf);
        assert_eq!(r.sources(), vec![(a.as_path(), false, true)]);
        r.poll(t0 + STILL_FLUSH, &mut buf);
        assert_eq!(r.sources(), vec![(a.as_path(), true, true)], "flushed");
        assert!(r.all_gone());
        r.poll(t0 + STILL_REMOVE, &mut buf);
        assert!(r.sources().is_empty());
        #[cfg(unix)]
        assert!(!a.exists());
        drop(w); // a crashed game: gone with its process
        r.scan();
        assert!(!a.exists());

        // Alive again before the removal: kept, and read on.
        let b = d.join(ring_file_name(12, 2));
        let w = EventWriter::create_at(&b).unwrap();
        open_all(&mut r, &d);
        let t1 = Instant::now();
        r.poll(t1, &mut buf);
        r.poll(t1 + STILL_FLUSH, &mut buf);
        assert_eq!(r.sources(), vec![(b.as_path(), true, true)]);
        std::thread::sleep(Duration::from_millis(5));
        w.heartbeat();
        w.push(9, &pov(3));
        r.poll(t1 + STILL_FLUSH + Duration::from_secs(1), &mut buf);
        assert_eq!(r.sources(), vec![(b.as_path(), false, true)], "alive again");
        assert_eq!(r.list[0].app.processor.registry().pov(), Some(3));
        drop(r);
        drop(w);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A legacy ring (or `--ring`) is never removed by core; an inactive one stays open, as
    /// before, so it is not replayed.
    #[test]
    fn a_ring_core_does_not_own_is_kept() {
        let d = scratch("fixed");
        let a = d.join("axidps_ring_v2");
        let w = EventWriter::create_at(&a).unwrap();
        let mut r = Rings::new(Some(a.clone()), app(&d), WvwRules::default());
        r.scan();
        assert_eq!(r.sources(), vec![(a.as_path(), false, true)]);
        w.mark_inactive();
        r.poll(Instant::now() + STILL_REMOVE, &mut Vec::new());
        assert_eq!(r.sources(), vec![(a.as_path(), true, true)]);
        assert!(a.exists());
        drop(r);
        drop(w);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A game still running a DLL from before per-process rings writes the legacy ring: it is
    /// read beside the new rings (mixed versions record), and never removed by core.
    #[test]
    fn the_legacy_ring_is_read_beside_the_new_ones() {
        let d = scratch("legacy");
        let shared = d.join("shared");
        std::fs::create_dir_all(&shared).unwrap();
        let old = d.join("axidps_ring_v2");
        let new = shared.join(ring_file_name(13, 1));
        let w_old = EventWriter::create_at(&old).unwrap();
        let w_new = EventWriter::create_at(&new).unwrap();
        let mut r = rings_in(&shared);
        r.legacy = old.clone();
        r.scan();
        assert_eq!(
            r.sources(),
            vec![(new.as_path(), false, true), (old.as_path(), false, false)]
        );
        w_old.push(1, &pov(21));
        w_new.push(1, &pov(22));
        let mut buf = Vec::new();
        r.poll(Instant::now(), &mut buf);
        assert_eq!(r.list[0].app.processor.registry().pov(), Some(22));
        assert_eq!(r.list[1].app.processor.registry().pov(), Some(21));
        w_old.mark_inactive();
        r.poll(Instant::now(), &mut buf);
        assert_eq!(r.sources()[1], (old.as_path(), true, false));
        assert!(old.exists());
        drop(r);
        drop((w_old, w_new));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A legacy ring an old DLL's crashed game left marked active has no heartbeat, so it looks
    /// live for ever. Read first (core started before the game), it took the meter: the game
    /// now running, with its own ring, must take it over.
    #[test]
    fn a_new_games_ring_takes_the_meter_from_the_legacy_one() {
        let d = scratch("legacy-first");
        let shared = d.join("shared");
        std::fs::create_dir_all(&shared).unwrap();
        let old = d.join("axidps_ring_v2");
        let w_old = EventWriter::create_at(&old).unwrap();
        let mut r = rings_in(&shared);
        r.legacy = old.clone();
        r.scan();
        assert_eq!(r.sources(), vec![(old.as_path(), false, true)]);
        let new = shared.join(ring_file_name(14, 1));
        let w_new = EventWriter::create_at(&new).unwrap();
        r.scan();
        assert_eq!(
            r.sources(),
            vec![(old.as_path(), false, false), (new.as_path(), false, true)]
        );
        drop(r);
        drop((w_old, w_new));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
