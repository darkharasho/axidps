//! `axidps-core`: reads the shared-memory event ring, decides when fights start and end, and
//! writes `.zevtc` logs.

use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use axidps_core::around::Around;
use axidps_core::assemble::{CondiReport, build_log_report};
use axidps_core::combat_feed::{self, CombatFeed};
use axidps_core::condi::Verdict;
use axidps_core::live::{self, LiveStats, LiveWriter};
use axidps_core::meters::{Meters, Want};
use axidps_core::output::{resolve_log_dir, write_fight};
use axidps_core::past_fights::{self, PastFights};
use axidps_core::position::Positions;
use axidps_core::wvw_feed::WvwFeed;
use axidps_core::processor::{FightOutcome, Processor};
use axidps_core::relay::client::{Cmd, Relay};
use axidps_core::relay::sharing::{Link, Sharing};
use axidps_core::relay::wire::{WireCombat, room_id};
use axidps_core::relay::rpc_client::{HealingStats, Peers, SelfId};
use axidps_core::relay::{DEFAULT_RELAY_URL, evtc_rpc, link};
use axidps_core::replay::{Player, Recorder, Step, apply};
use axidps_core::rules::{self, Trigger, WvwRules};
use axidps_core::saved_logs::{Saved, SavedLogs};
use axidps_core::squad::Squad;
use axidps_protocol::v2::{Event, RingHost};
use axidps_ringbuf::v2::{EventReader, STUCK_TIMEOUT_MS};
use chrono::TimeZone;
use clap::{Parser, ValueEnum};

mod rings;

const POLL: Duration = Duration::from_millis(20);
const REOPEN: Duration = Duration::from_millis(500);
/// How often the `--stop-file` is looked for.
const STOP_CHECK: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, ValueEnum)]
enum TriggerArg {
    Squad,
    Any,
}

#[derive(Parser)]
#[command(name = "axidps-core", about = "axidps log capture")]
struct Args {
    /// Log folder (default: `Guild Wars 2/axidps/logs` in the Documents folder, which puts
    /// each `.zevtc` in its `zevtc` subfolder and the `.axlog` in `axlog`).
    #[arg(long)]
    log_dir: Option<PathBuf>,
    /// Read only this event ring. Default: every game client's ring in the shared folder
    /// (`/dev/shm/axidps-<uid>` on Linux), and the one older DLLs keep in the temp folder.
    #[arg(long)]
    ring: Option<PathBuf>,
    /// What starts a log.
    #[arg(long, value_enum, default_value = "squad")]
    trigger: TriggerArg,
    /// Minimum squad members seen for a log to be saved.
    #[arg(long)]
    min_squad: Option<usize>,
    /// Minimum log length, in seconds.
    #[arg(long)]
    min_duration_s: Option<u64>,
    /// Flush and exit 0 once the producer is gone and the ring is drained.
    #[arg(long)]
    exit_when_idle: bool,
    /// Also save everything read from the ring to a new `.axrec` file in this folder, so the
    /// session can be replayed offline with `--replay`. The oldest recordings are deleted once
    /// the folder holds more than 2 GiB.
    #[arg(long)]
    record: Option<PathBuf>,
    /// Write logs from a recording instead of reading the ring, then exit.
    #[arg(long, conflicts_with_all = ["ring", "record", "exit_when_idle"])]
    replay: Option<PathBuf>,
    /// Live stats feed for the overlay meter, rewritten atomically at most every 500 ms while
    /// it changes; `none` disables it. Not written with `--replay`. Default: `axidps-live.json`
    /// in the shared folder (`/dev/shm/axidps-<uid>` on Linux).
    #[arg(long)]
    live_out: Option<PathBuf>,
    /// Do not write the condition model's estimated ticks for other players: the model then only
    /// runs its self-check against your own exact ticks and reports it after each log.
    #[arg(long)]
    no_condi_write: bool,
    /// Heal relay base URL (`wss://host`), shared with the squad/party while reading the ring.
    #[arg(long, default_value = DEFAULT_RELAY_URL)]
    relay_url: String,
    /// Do not connect to the heal relay.
    #[arg(long)]
    no_relay: bool,
    /// The arcdps healing stats server (`https://host`), read alongside the relay so squadmates
    /// running that addon count too. Follows the relay's setting.
    #[arg(long, default_value = evtc_rpc::DEFAULT_URL)]
    healing_stats_url: String,
    /// Do not connect to the arcdps healing stats server.
    #[arg(long)]
    no_healing_stats: bool,
    /// Finish the fight in progress and exit once this file exists, as on Ctrl-C. The launcher
    /// uses it on Windows, where a console signal can't reach a process without a console.
    #[arg(long)]
    stop_file: Option<PathBuf>,
    /// When no log folder is found, say so once and wait for one (looking again every 10 s)
    /// instead of exiting 2, so a supervisor does not restart core in a loop. The wait ends
    /// with exit 0 on the `--stop-file` or a signal.
    #[arg(long, conflicts_with = "replay")]
    wait_for_log_dir: bool,
}

/// How often a waiting core looks for the log folder again.
const LOG_DIR_RETRY: Duration = Duration::from_secs(10);

/// Watches for the `--stop-file`, at most every [`STOP_CHECK`].
struct StopFile {
    path: Option<PathBuf>,
    next: Instant,
}

impl StopFile {
    fn new(path: Option<PathBuf>, now: Instant) -> Self {
        StopFile { path, next: now }
    }

    fn requested(&mut self, now: Instant) -> bool {
        let Some(path) = &self.path else {
            return false;
        };
        if now < self.next {
            return false;
        }
        self.next = now + STOP_CHECK;
        path.exists()
    }
}

/// One line per written log: the condition model's self-check and coverage.
fn condi_line(r: &CondiReport) -> String {
    let verdict = match r.verdict {
        Verdict::NotRun => "self-check not run".to_string(),
        Verdict::Incomplete => "self-check incomplete (formulas or stats missing)".to_string(),
        Verdict::Pass => "self-check pass".to_string(),
        Verdict::Fail { buff, gap_permille } => {
            format!(
                "self-check FAIL (buff {buff}, gap {}.{}%)",
                gap_permille / 10,
                gap_permille % 10
            )
        }
    };
    let sums: Vec<String> = r
        .check
        .sums
        .iter()
        .map(|(b, (m, e))| {
            let (mt, et) = r.check.ticks.get(b).copied().unwrap_or_default();
            format!("{b}: damage {m}/{e}, ticks {mt}/{et}")
        })
        .collect();
    // The gear model's calibration: POV attributes rebuilt from gear / the game's own.
    let stats = match r.check.pov_stats {
        Some((m, e)) => {
            let names = [
                (1, "power"),
                (2, "precision"),
                (3, "toughness"),
                (4, "vitality"),
                (5, "ferocity"),
                (6, "healing"),
                (7, "condi"),
                (8, "concentration"),
                (9, "expertise"),
            ];
            let parts: Vec<String> = names
                .iter()
                .map(|&(i, n)| format!("{n} {}/{}", m[i], e[i]))
                .collect();
            format!("; pov stats from gear/exact: {}", parts.join(", "))
        }
        None => "; pov stats from gear: none".to_string(),
    };
    // Enemy health vs what explains it (others' condition damage is the residual).
    let h = &r.health;
    let health = if h.targets.is_empty() {
        "; enemy health: no samples".to_string()
    } else {
        let res = h.residual();
        let ratio = if res > 0.0 {
            format!("{:.0}%", h.totals.model / res * 100.0)
        } else {
            "n/a".to_string()
        };
        format!(
            "; enemy health over {} players ({} samples): lost {:.0} (drops {:.0}), strikes {:.0}, pov condi {:.0}, residual {:.0}, model others {:.0} ({ratio} of residual)",
            h.targets.len(),
            h.intervals,
            h.lost,
            h.dropped,
            h.totals.strikes,
            h.totals.pov_exact,
            res,
            h.totals.model
        )
    };
    format!(
        "condi model: {verdict} [{}]; others: {} stack-ticks modelled, {} no formula, {} no stats; pov unmodelled {}; {} rows written{stats}{health}",
        sums.join(", "),
        r.coverage.modelled,
        r.coverage.no_formula,
        r.coverage.no_stats,
        r.check.unmodelled,
        r.written
    )
}

/// The live stats feed and where it goes.
struct Live {
    stats: LiveStats,
    /// Extra meters for windows that count something else in WvW.
    meters: Meters,
    around: Around,
    squad: Squad,
    /// Squad mates' positions, while a `position` plugin that may see the squad runs.
    positions: Positions,
    /// WvW objective owners and live flips, for `wvw` plugins.
    wvw: WvwFeed,
    writer: LiveWriter,
    /// Raw combat events for `combat` plugins, beside the live feed (on while ui.json asks).
    combat: CombatFeed,
    /// A write failed and was reported; cleared by the next good write.
    failing: bool,
    /// The same for the combat feed.
    combat_failing: bool,
    /// The overlay's ui.json (its `core` settings), when it was last checked and its mtime.
    settings: Option<PathBuf>,
    settings_checked: Option<Instant>,
    settings_mtime: Option<std::time::SystemTime>,
    /// Past fights from our saved logs, and the one the overlay shows.
    past: PastFights,
}

/// The heal relay thread and what core last told it.
struct RelayLink {
    relay: Relay,
    /// Last ring event time (game ms) and the unix ms when it was read.
    clock: Option<(u64, u64)>,
    /// Last pushed or ticked time (game ms): relayed heals are never placed before it.
    last_time: u64,
    /// ui.json `core.relay` (default on). Off sends no room, so no connection.
    enabled: bool,
    /// The group's room, as the last `GroupKey` gave it.
    room: Option<String>,
    account: Option<String>,
    active: bool,
    /// Recent agent positions: enemy players in relayed condition ticks are named by place.
    positions: link::Positions,
    /// Who is sharing, for the live feed's `relay`, and the generation last put there.
    sharing: Sharing,
    sharing_fed: Option<u64>,
    /// The arcdps healing stats server, who we last said we are there, and its peers' clocks.
    addon: Option<HealingStats>,
    addon_as: Option<SelfId>,
    addon_clocks: link::PeerClocks,
    /// Accounts heard on the relay in this room: their events from the healing stats server
    /// are copies, and the relay's are used.
    relay_seen: std::collections::BTreeSet<String>,
    /// Our side on the healing stats server (a holdover until the gw2-squad-share spec is
    /// agreed): our events in the addon's format, the peers last listed and when, and the
    /// client's session count last seen.
    addon_out: link::AddonOut,
    addon_peers: Peers,
    addon_peers_at: Option<Instant>,
    addon_sessions: u64,
}

impl RelayLink {
    /// `enabled`: false until ui.json has been read once (no setting file: on).
    fn new(relay: Relay, enabled: bool) -> Self {
        Self {
            relay,
            clock: None,
            last_time: 0,
            enabled,
            room: None,
            account: None,
            active: false,
            positions: link::Positions::default(),
            sharing: Sharing::default(),
            sharing_fed: None,
            addon: None,
            addon_as: None,
            addon_clocks: link::PeerClocks::default(),
            relay_seen: Default::default(),
            addon_out: link::AddonOut::default(),
            addon_peers: Peers::new(),
            addon_peers_at: None,
            addon_sessions: 0,
        }
    }

    /// Send addon users our side, while connected there: squadmates not on the relay as peers
    /// (checked at most once a second, and on a map or POV change), our events for step `s`,
    /// and our combat enter again when a peer or a new stream joins mid-fight.
    fn feed_addon(&mut self, reg: &axidps_core::registry::Registry, s: &Step) {
        let Some(hs) = &self.addon else {
            return;
        };
        if self.addon_as.is_none() {
            return;
        }
        let mut enter_again = false;
        let sessions = hs.sessions();
        if sessions != self.addon_sessions {
            self.addon_sessions = sessions;
            enter_again = true;
        }
        let now = Instant::now();
        let changed = matches!(s, Step::Push(_, Event::Pov { .. } | Event::Map { .. }));
        if changed
            || self
                .addon_peers_at
                .is_none_or(|a| now.duration_since(a) >= Duration::from_secs(1))
        {
            self.addon_peers_at = Some(now);
            let peers = link::addon_peers(reg, &self.relay_seen);
            if peers.iter().any(|(a, id)| self.addon_peers.get(a) != Some(id)) {
                enter_again = true;
            }
            hs.set_peers(peers.clone());
            self.addon_peers = peers;
        }
        if let Step::Push(t, ev) = s {
            for e in self.addon_out.events(reg, *t, ev) {
                hs.send(e);
            }
        }
        let in_combat = reg.pov().and_then(|p| reg.agent(p)).is_some_and(|a| a.in_combat);
        if enter_again
            && in_combat
            && let Some(e) = self.addon_out.enter(reg, self.last_time)
        {
            hs.send(e);
        }
    }

    /// Who to be on the healing stats server: with sharing on, in a squad or party, as the POV
    /// (account and instance id) once both are known.
    fn want_addon(&mut self, reg: &axidps_core::registry::Registry) {
        let Some(hs) = &self.addon else {
            return;
        };
        let want = (self.enabled && self.room.is_some())
            .then(|| {
                let id = u16::try_from(reg.pov()?).ok()?;
                Some(SelfId {
                    account: self.account.clone()?,
                    id,
                })
            })
            .flatten();
        if want != self.addon_as {
            match &want {
                Some(w) => err(format_args!("healing stats: as instance {}", w.id)),
                None => err(format_args!("healing stats: not wanted")),
            }
            hs.set(want.clone());
            self.addon_as = want;
        }
    }

    fn set_room(&mut self, room: Option<String>) {
        if room == self.room {
            return;
        }
        match &room {
            Some(r) => err(format_args!("relay: room {}", r.get(..8).unwrap_or(r))),
            None => err(format_args!("relay: no room")),
        }
        self.room = room;
        self.relay_seen.clear();
        self.sharing.set_room(self.room.as_deref());
        if self.enabled {
            self.relay.send(Cmd::Room(self.room.clone()));
        }
    }

    fn set_enabled(&mut self, on: bool) {
        if on == self.enabled {
            return;
        }
        self.enabled = on;
        err(format_args!("relay: {}", if on { "on" } else { "off" }));
        self.relay
            .send(Cmd::Room(if on { self.room.clone() } else { None }));
    }
}

/// `ui.json` in axidps's config folder (the overlay host's file): `%APPDATA%\axidps` on
/// Windows, else `$XDG_CONFIG_HOME/axidps` or `~/.config/axidps`.
fn ui_json_path() -> Option<PathBuf> {
    axidps_protocol::paths::config_dir().map(|d| d.join("ui.json"))
}

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Recordings kept in a `--record` folder, in bytes.
const RECORD_KEEP: u64 = 2 << 30;

/// Delete the oldest `.axrec` files in `dir` until the rest fit in `keep` bytes.
fn prune_recordings(dir: &std::path::Path, keep: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = rd
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "axrec"))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    files.sort();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    for (_, len, path) in files {
        if total <= keep {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= len;
        }
    }
}

type RecFile = Recorder<std::io::BufWriter<std::fs::File>>;

/// A new recording in `dir`, named after the local start time.
fn open_recording(dir: &std::path::Path) -> std::io::Result<(PathBuf, RecFile)> {
    std::fs::create_dir_all(dir)?;
    prune_recordings(dir, RECORD_KEEP);
    let stem = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let path = dir.join(format!("{stem}.axrec"));
    let f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    Ok((path.clone(), Recorder::new(std::io::BufWriter::new(f))?))
}

/// The `--live-out` path: given, `none` (no feed), or the shared folder's (none when that folder
/// is refused, said once).
fn live_out_of(arg: &Option<PathBuf>) -> Option<PathBuf> {
    match arg {
        Some(p) if p.as_os_str() == "none" => None,
        Some(p) => Some(p.clone()),
        None => axidps_protocol::paths::live_feed_path(RingHost::current_build())
            .inspect_err(|e| err(format_args!("no live feed: no shared folder: {e}")))
            .ok(),
    }
}

/// The one-time line printed while no ring can be opened yet.
/// `path` is the `--ring` given, else (`folder`) the shared folder the rings appear in.
fn waiting_line(path: &std::path::Path, folder: bool) -> String {
    let what = if folder {
        "an event ring in"
    } else {
        "the event ring at"
    };
    let mut s = format!(
        "waiting for {what} {} (start the game with axidps, or pass --ring <path>)",
        path.display()
    );
    if cfg!(windows) {
        s.push_str("; the game and axidps-core must see the same TEMP folder");
    }
    s
}

fn now_unix_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

fn to_local(s: i64) -> chrono::NaiveDateTime {
    chrono::Local
        .timestamp_opt(s, 0)
        .earliest()
        .map_or_else(chrono::NaiveDateTime::default, |d| d.naive_local())
}

/// Print a line to stdout; a closed or broken stdout is not fatal.
fn out(msg: std::fmt::Arguments) {
    let _ = writeln!(std::io::stdout(), "{msg}");
}

/// Print a line to stderr; a closed or broken stderr is not fatal.
fn err(msg: std::fmt::Arguments) {
    let _ = writeln!(std::io::stderr(), "{msg}");
}

/// A log to build and write; `false` when it could not be written.
type LogJob = Box<dyn FnOnce() -> bool + Send>;

/// Builds and writes finished fights' logs on one worker thread, in submission order, so the
/// ring keeps being drained while a long fight's log is assembled and compressed (the ring holds
/// only seconds of a busy fight).
struct LogWriter {
    tx: Option<std::sync::mpsc::SyncSender<LogJob>>,
    worker: Option<std::thread::JoinHandle<bool>>,
    /// A job that ran here because there is no worker (it could not be started).
    failed_inline: bool,
}

impl LogWriter {
    fn start() -> Self {
        // One log waiting beside the one being built: a reader that outpaces the writer (a
        // replay, or fights ending back to back) waits rather than queueing fights in memory.
        let (tx, rx) = std::sync::mpsc::sync_channel::<LogJob>(1);
        let worker = std::thread::Builder::new()
            .name("log-writer".into())
            .spawn(move || {
                // Every job runs, failed or not; a panicking one is a failed write and must not
                // take the log queued behind it down with the worker.
                let mut failed = false;
                for job in rx {
                    let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                    if !ok.unwrap_or(false) {
                        failed = true;
                    }
                }
                failed
            });
        match worker {
            Ok(w) => LogWriter {
                tx: Some(tx),
                worker: Some(w),
                failed_inline: false,
            },
            Err(e) => {
                err(format_args!(
                    "logs are written inline: no worker thread: {e}"
                ));
                LogWriter {
                    tx: None,
                    worker: None,
                    failed_inline: false,
                }
            }
        }
    }

    fn submit(&mut self, job: LogJob) {
        let job = match self.tx.as_ref() {
            Some(tx) => match tx.send(job) {
                Ok(()) => return,
                // The worker is gone (it panicked): write here instead.
                Err(std::sync::mpsc::SendError(job)) => job,
            },
            None => job,
        };
        self.failed_inline |= !job();
    }

    /// Waits for every submitted log; `true` if any could not be written. Later logs are
    /// written inline.
    fn finish(&mut self) -> bool {
        self.tx = None;
        let worker_failed = self.worker.take().is_some_and(|w| w.join().unwrap_or(true));
        worker_failed || self.failed_inline
    }
}

/// An exit that did not wait for the logs still waits: a finished fight is never lost.
impl Drop for LogWriter {
    fn drop(&mut self) {
        self.finish();
    }
}

struct App {
    processor: Processor,
    dir: PathBuf,
    /// The log folder without the hub's choice (`--log-dir`, else the game's), to go back to
    /// when the hub's is cleared; `None` if there is none.
    default_dir: Option<PathBuf>,
    /// The hub's "Folder per game mode": each fight saves in its mode's folder in `dir`.
    mode_folders: bool,
    /// Last event time seen (game ms) and when it was read, to estimate "now" for `tick`.
    clock: Option<(u64, Instant)>,
    /// Writes finished fights' logs off the reading thread; one for every game client's ring, so
    /// logs are written one at a time and never pick the same name.
    writer: Rc<RefCell<LogWriter>>,
    /// The logs written this session (all clients'), for the live feed's `logs`.
    saved: SavedLogs,
    /// Our saved logs listed as past fights (filled while live).
    fights: Option<past_fights::Index>,
    /// `--record`: where the steps go. Dropped (with one message) after a write error.
    rec: Option<RecFile>,
    /// The last header status applied, so an unchanged one is not recorded every read.
    header: Option<([u8; 16], u32)>,
    /// `--live-out`: the overlay's stats feed (live mode only).
    live: Option<Live>,
    /// The heal relay (live mode only, unless `--no-relay`).
    relay: Option<RelayLink>,
}

impl App {
    /// An app for another game client's ring: its own processor and clock, the same log folder
    /// and log writer, and no live feed, relay or recording (those follow one client).
    fn sibling(&self, rules: WvwRules) -> App {
        App {
            processor: Processor::new(rules),
            dir: self.dir.clone(),
            default_dir: self.default_dir.clone(),
            mode_folders: self.mode_folders,
            clock: None,
            writer: Rc::clone(&self.writer),
            saved: self.saved.clone(),
            rec: None,
            header: None,
            live: None,
            relay: None,
            // Its logs land in the same folder, so the startup scan lists them anyway.
            fights: self.fights.clone(),
        }
    }

    /// Record a step, apply it, and report its outcome.
    fn step(&mut self, s: Step) {
        // Motion outside a fight changes nothing (no state, no log), and is most of the traffic:
        // keep it out of the recording. A replay gives the same logs without it.
        let idle_motion = matches!(
            s,
            Step::Push(_, Event::Motion { .. }) | Step::Prime(_, Event::Motion { .. })
        ) && !self.processor.recording();
        if !idle_motion
            && let Some(r) = self.rec.as_mut()
            && let Err(e) = r.write(&s)
        {
            err(format_args!("recording stopped: {e}"));
            self.rec = None;
        }
        let outcome = apply(&mut self.processor, &s);
        let mut frozen = None;
        if let Some(l) = self.live.as_mut() {
            l.stats.after_step(&self.processor, &s, outcome.as_ref());
            frozen = l.stats.take_frozen();
            l.meters.after_step(&s);
            // Who fought, by team: before `around` moves on to the next fight or map.
            if let (Some(v), Some(FightOutcome::Ended { registry, .. })) = (&mut frozen, &outcome) {
                v.set_around(l.around.fight_record(&self.processor, registry));
            }
            l.around.after_step(&self.processor, &s);
            l.squad.after_step(&self.processor, &s);
            l.positions.after_step(&self.processor, &s);
            l.wvw.after_step(&self.processor, &s, now_unix_ms());
            l.combat.after_step(&self.processor, &s);
        }
        self.relay_after_step(&s);
        if let Some(o) = outcome {
            self.report(o, frozen);
        }
    }

    /// Tell the relay what the step changed: room, POV account, fight on/off, a local heal.
    fn relay_after_step(&mut self, s: &Step) {
        let Some(link) = self.relay.as_mut() else {
            return;
        };
        let reg = self.processor.registry();
        if let Step::Push(t, _) | Step::Tick(t) = s {
            link.last_time = link.last_time.max(*t);
        }
        match s {
            Step::Push(_, Event::Map { .. }) | Step::Prime(_, Event::Map { .. }) => {
                link.positions.clear()
            }
            Step::Push(t, ev) | Step::Prime(t, ev) => link.positions.note(*t, ev),
            _ => {}
        }
        match s {
            Step::Push(_, Event::GroupKey { key }) | Step::Prime(_, Event::GroupKey { key }) => {
                link.set_room(room_id(*key));
            }
            Step::Push(_, Event::Combat { id, in_combat })
                if link.enabled && reg.pov() == Some(*id) =>
            {
                link.relay.send(Cmd::Combat(WireCombat {
                    t_unix_ms: now_unix_ms(),
                    in_combat: *in_combat,
                }));
            }
            Step::Push(_, ev @ Event::Heal { .. }) if link.enabled => {
                if let Some(h) = link::outgoing(reg, now_unix_ms(), ev) {
                    link.relay.send(Cmd::Heal(h));
                }
            }
            Step::Push(t, ev @ Event::BuffDamage { .. }) if link.enabled => {
                if let Some(c) = link::outgoing_condi(reg, &link.positions, *t, now_unix_ms(), ev) {
                    link.relay.send(Cmd::Condi(c));
                }
            }
            _ => {}
        }
        if let Some(acc) = link::pov_account(reg)
            && link.account.as_deref() != Some(acc)
        {
            link.account = Some(acc.to_string());
            link.relay.send(Cmd::Account(acc.to_string()));
        }
        let rec = self.processor.recording();
        if rec != link.active {
            link.active = rec;
            link.relay.send(Cmd::Active(rec));
        }
        link.want_addon(reg);
        link.feed_addon(reg, s);
    }

    /// Push the heals and condition ticks peers relayed since the last call, at the local times
    /// for their clocks.
    fn pump_relay(&mut self) {
        let Some(link) = self.relay.as_mut() else {
            return;
        };
        let batches = link.relay.try_recv();
        let arrived = Instant::now();
        for b in &batches {
            if link.account.as_deref() != Some(b.from.as_str()) {
                link.sharing.heard(&b.from, arrived);
                if !link.relay_seen.contains(&b.from) {
                    link.relay_seen.insert(b.from.clone());
                }
            }
        }
        let forwarded = link.addon.as_ref().map(HealingStats::try_recv).unwrap_or_default();
        // No live event yet to place them by: they are dropped.
        let Some(clock) = link.clock else {
            return;
        };
        // Not after "now" either, so ring events read next do not go backwards.
        let now = clock
            .0
            .saturating_add(now_unix_ms().saturating_sub(clock.1));
        for b in batches {
            // Combat changes and heals in time order: an enter must come before the heals in it.
            let floor = self.relay.as_ref().map_or(0, |l| l.last_time);
            let reg = self.processor.registry();
            let mut evs: Vec<(u64, Event)> = b
                .combat
                .iter()
                .filter_map(|c| link::incoming_combat(reg, &b.from, c, clock, floor))
                .chain(
                    b.heals
                        .iter()
                        .filter_map(|h| link::incoming(reg, &b.from, h, clock, floor)),
                )
                .chain(b.condi.iter().filter_map(|c| {
                    let pos = &self.relay.as_ref()?.positions;
                    link::incoming_condi(reg, pos, &b.from, c, clock, floor)
                }))
                .collect();
            evs.sort_by_key(|(t, _)| *t);
            for (t, ev) in evs {
                let floor = self.relay.as_ref().map_or(0, |l| l.last_time);
                self.step(Step::Push(t.max(floor).min(now.max(floor)), ev));
            }
        }
        // Then what arcdps healing stats users sent, in the order it came (each sender's
        // events are in its own time order).
        let arrived_unix = now_unix_ms();
        for f in forwarded {
            let Some(link) = self.relay.as_mut() else {
                return;
            };
            let reg = self.processor.registry();
            // Another axidps's: it reaches us over the relay.
            if f.ev.from_axidps {
                continue;
            }
            let Some((_, account)) = link::rpc_sender(reg, f.sender) else {
                continue;
            };
            // A peer on both: the relay's copy counts.
            if link.relay_seen.contains(account) {
                continue;
            }
            let account = account.to_owned();
            link.sharing.heard_addon(&account, arrived);
            let unix = link.addon_clocks.unix_ms(&account, f.ev.time, arrived_unix);
            let floor = link.last_time;
            if let Some((t, ev)) = link::incoming_rpc(reg, &f, unix, clock, floor) {
                self.step(Step::Push(t.max(floor).min(now.max(floor)), ev));
            }
        }
    }

    /// Write the live feed if it changed and the last write is old enough (`last`: on exit,
    /// write any change now). A failure is reported once (until a write succeeds again) and
    /// never affects logs.
    fn write_live(&mut self, last: bool) {
        let Some(l) = self.live.as_mut() else {
            return;
        };
        let now = Instant::now();
        // Follow the hub's settings: re-read ui.json when it changed (checked twice a second, so
        // stepping through past fights answers quickly).
        if let Some(path) = &l.settings
            && l.settings_checked
                .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(500))
        {
            l.settings_checked = Some(now);
            let mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();
            if mtime != l.settings_mtime {
                // Unreadable right now: keep the current settings and retry next check.
                if let Some(v) = read_ui_json(path) {
                    l.settings_mtime = mtime;
                    let counting = live::Counting::from_ui_json(&v);
                    l.stats.set_counting(counting);
                    // A WvW fight with only switched-off targets saves no log.
                    self.processor.set_counting(counting);
                    self.processor.set_regroup_ms(rules::regroup_ms_from_ui_json(&v));
                    self.processor
                        .set_min_enemies(rules::min_enemies_from_ui_json(&v));
                    self.processor
                        .set_enemy_gap_ms(rules::enemy_gap_ms_from_ui_json(&v));
                    l.meters.set_want(Want::from_ui_json(&v));
                    l.meters.set_rules(
                        rules::regroup_ms_from_ui_json(&v),
                        rules::enemy_gap_ms_from_ui_json(&v),
                    );
                    self.processor
                        .set_log_modes(rules::log_modes_from_ui_json(&v));
                    self.mode_folders = rules::mode_folders_from_ui_json(&v);
                    // The hub's log folder (cleared: back to the default one).
                    if let Some(want) = hub_log_dir(&v).or_else(|| self.default_dir.clone())
                        && want != self.dir
                    {
                        out(format_args!("log folder: {}", want.display()));
                        self.dir = want;
                        if let Some(index) = self.fights.clone() {
                            let dirs = scan_dirs(&self.dir);
                            let _ = std::thread::Builder::new()
                                .name("past-fights".into())
                                .spawn(move || index.scan(&dirs));
                        }
                    }
                    // The overlay's details window: whose breakdown the feed carries.
                    l.stats.set_detail(
                        v.get("detail")
                            .and_then(|d| d.as_str())
                            .filter(|a| !a.is_empty())
                            .map(str::to_owned),
                    );
                    l.stats.set_detail_skill(
                        v.get("detail_skill")
                            .and_then(serde_json::Value::as_u64)
                            .and_then(|k| u32::try_from(k).ok())
                            .filter(|&k| k != 0),
                    );
                    // Pinned Details windows: each one's account and picked skill.
                    l.stats.set_pins(ui_pins(&v));
                    // The past fight the overlay shows (none: the live one).
                    l.past
                        .set_asked(v.get("past").and_then(serde_json::Value::as_u64));
                    // A plugin reading squad positions is running in the overlay.
                    l.positions.set_on(
                        v.get("position_feed").and_then(serde_json::Value::as_bool) == Some(true),
                    );
                    // A `combat` plugin is running in the overlay.
                    l.combat.set_on(
                        v.get("combat_feed").and_then(serde_json::Value::as_bool) == Some(true),
                    );
                    if let Some(link) = self.relay.as_mut() {
                        link.set_enabled(relay_enabled(&v));
                    }
                }
            }
        }
        if let Some(link) = self.relay.as_mut() {
            let state = if link.enabled {
                link.relay.link()
            } else {
                Link::Off
            };
            link.sharing.set_link(state);
            let own = link.account.as_deref();
            let members = link
                .relay
                .members()
                .map(|m| m.into_iter().filter(|a| Some(a.as_str()) != own).collect());
            link.sharing.set_members(members);
            link.sharing.tick(now);
            if link.sharing_fed != Some(link.sharing.generation()) {
                link.sharing_fed = Some(link.sharing.generation());
                l.stats.set_relay(link.sharing.value());
            }
        }
        l.past.poll(l.stats.state() == live::LiveState::Fight);
        l.meters
            .sync(l.stats.counting(), &self.processor, &l.stats);
        let wrote = live::write_feed(
            &mut l.writer,
            &mut l.stats,
            &live::Extras {
                around: &l.around,
                squad: &l.squad,
                logs: &self.saved,
                positions: &l.positions,
                wvw: &l.wvw,
                // The log folder (its `zevtc` and `axlog` subfolders in the default layout), for the hub.
                log_dir: Some(&self.dir),
            },
            Some(&mut l.past),
            Some(&mut l.meters),
            &self.processor,
            now,
            now_unix_ms(),
            last,
        );
        if let Some(e) = note_write(&mut l.failing, wrote) {
            err(format_args!(
                "cannot write the live feed {}: {e}",
                l.writer.path().display()
            ));
        }
        let wrote = l.combat.write(&self.processor, now, now_unix_ms(), last);
        if let Some(e) = note_write(&mut l.combat_failing, wrote) {
            err(format_args!(
                "cannot write the combat feed {}: {e}",
                l.combat.path().display()
            ));
        }
    }

    /// Write buffered recording bytes out, so a killed core loses at most one read.
    fn flush_recording(&mut self) {
        if let Some(r) = self.rec.as_mut()
            && let Err(e) = r.flush()
        {
            err(format_args!("recording stopped: {e}"));
            self.rec = None;
        }
    }

    /// `frozen` is the live meter's record of an ended fight, saved in its `.axlog`.
    fn report(&mut self, outcome: FightOutcome, frozen: Option<axidps_core::log_view::LogView>) {
        match outcome {
            FightOutcome::Ended { fight, registry } => {
                let end_unix_s = match fight.unix_at {
                    Some((t0, u0)) => {
                        let delta = (i128::from(fight.end_ms) - i128::from(t0)) / 1000;
                        i64::try_from(i128::from(u0) + delta).unwrap_or_else(|_| now_unix_s())
                    }
                    None => now_unix_s(),
                };
                let dir = if self.mode_folders {
                    axidps_core::output::mode_dir(&self.dir, self.processor.fight_mode(&fight))
                } else {
                    self.dir.clone()
                };
                let saved = self.saved.clone();
                let map = match fight.map {
                    Some(Event::Map { map_id, .. }) => map_id,
                    _ => 0,
                };
                let duration_ms = fight.end_ms.saturating_sub(fight.start_ms);
                let (fights, start_ms) = (self.fights.clone(), fight.start_ms);
                self.writer.borrow_mut().submit(Box::new(move || {
                    let (log, condi) = build_log_report(&fight, &registry);
                    let record = frozen.map(|mut v| {
                        v.set_end_unix_ms(end_unix_s.max(0) as u64 * 1000);
                        v
                    });
                    // The `.axlog` goes first and the `.zevtc` appears last, so a folder
                    // watcher that sees the log finds its `.axlog` already there.
                    let meta = axidps_core::axlog_out::fight_meta(
                        &fight,
                        &registry,
                        end_unix_s.max(0) as u64 * 1000,
                        record.as_ref().and_then(|v| v.summary().name),
                    );
                    let squad = axidps_core::squad_roster::squad_roster(&fight, &registry);
                    let facts = axidps_core::fight_facts::FightFacts::new(&fight, &registry, &log);
                    let wrote = write_fight(
                        &dir,
                        &log,
                        end_unix_s,
                        to_local,
                        meta,
                        record.as_ref(),
                        squad.as_ref(),
                        &facts,
                        |a, e| err(format_args!("cannot write {}: {e}", a.display())),
                    );
                    match wrote {
                        Ok(p) => {
                            out(format_args!("wrote {}", p.display()));
                            saved.add(Saved {
                                size: std::fs::metadata(&p).map_or(0, |m| m.len()),
                                path: p.clone(),
                                end: end_unix_s,
                                duration_ms,
                                map,
                            });
                            out(format_args!("{}", condi_line(&condi)));
                            if let Some(f) = &fights {
                                f.add_written(&p, start_ms);
                            }
                            true
                        }
                        Err(e) => {
                            err(format_args!("write failed: {e}"));
                            false
                        }
                    }
                }));
            }
            FightOutcome::Discarded {
                reason,
                duration_ms,
            } => out(format_args!("discarded {reason:?} {duration_ms}")),
        }
    }

    /// One read: history is primed, live events are processed. Returns true if the read
    /// delivered or lost anything.
    fn pump(&mut self, r: &mut EventReader, buf: &mut Vec<(u64, Event)>) -> bool {
        buf.clear();
        let stats = r.read(buf);
        // A batch is either all history (primed) or all live (processed).
        let priming = stats.history;
        let header = (r.group_state(), r.dll_version());
        if self.header != Some(header) {
            self.header = Some(header);
            self.step(Step::Header {
                group_state: header.0,
                dll_version: header.1,
            });
        }
        // Losses precede the delivered events, so they belong to the fight recording now
        // (or the next one). In a history batch only the claims pushed after the open count.
        let lost = if priming {
            stats.dropped_live
        } else {
            stats.dropped.saturating_add(stats.unknown)
        };
        if lost > 0 {
            self.step(Step::Dropped(lost));
        }
        if !priming
            && let Some(&(t, _)) = buf.last()
            && let Some(link) = self.relay.as_mut()
        {
            link.clock = Some((t, now_unix_ms()));
        }
        for &(t, ev) in buf.iter() {
            self.clock = Some((t, Instant::now()));
            self.step(if priming {
                Step::Prime(t, ev)
            } else {
                Step::Push(t, ev)
            });
        }
        if let Some((t, at)) = self.clock {
            let now = t.saturating_add(u64::try_from(at.elapsed().as_millis()).unwrap_or(u64::MAX));
            self.step(Step::Tick(now));
        }
        self.flush_recording();
        !buf.is_empty() || stats.dropped > 0 || stats.unknown > 0
    }

    /// Read until the ring is drained (a read delivers nothing and no claim is outstanding),
    /// or until a stuck producer has had twice the reader's timeout to commit.
    fn drain(&mut self, r: &mut EventReader, buf: &mut Vec<(u64, Event)>) {
        let deadline = Instant::now() + Duration::from_millis(2 * STUCK_TIMEOUT_MS);
        loop {
            let got = self.pump(r, buf);
            if (!got && !r.has_pending()) || Instant::now() >= deadline {
                return;
            }
            if !got {
                std::thread::sleep(POLL);
            }
        }
    }
}

/// `--replay`: apply every step of a recording, then finish any fight still open.
fn replay(app: &mut App, path: &std::path::Path) -> ExitCode {
    let mut player =
        match std::fs::File::open(path).and_then(|f| Player::new(std::io::BufReader::new(f))) {
            Ok(p) => p,
            Err(e) => {
                err(format_args!("cannot replay {}: {e}", path.display()));
                return ExitCode::from(2);
            }
        };
    let mut failed = false;
    loop {
        match player.next_step() {
            Ok(Some(s)) => app.step(s),
            Ok(None) => break,
            Err(e) => {
                err(format_args!("replay stopped: {e}"));
                failed = true;
                break;
            }
        }
    }
    // A recording cut off by a killed core has no final flush.
    app.step(Step::Flush);
    if app.writer.borrow_mut().finish() || failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Set by SIGINT/SIGTERM (Ctrl+Break on Windows). The handler is installed on first use: ctrlc
/// takes only one per process, and the log-folder wait and the main loop share it.
fn stop_flag() -> Arc<AtomicBool> {
    static STOP: std::sync::OnceLock<Arc<AtomicBool>> = std::sync::OnceLock::new();
    Arc::clone(STOP.get_or_init(|| {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        if let Err(e) = ctrlc::set_handler(move || flag.store(true, Ordering::SeqCst)) {
            err(format_args!("cannot install the signal handler: {e}"));
        }
        stop
    }))
}

/// Looks for the log folder every [`LOG_DIR_RETRY`] until it is found, or `None` once the stop
/// file appears or a signal arrives (nothing is recorded yet, so there is nothing to finish).
fn wait_for_log_dir(args: &Args) -> Option<PathBuf> {
    let stop = stop_flag();
    let mut stop_file = StopFile::new(args.stop_file.clone(), Instant::now());
    let mut next = Instant::now() + LOG_DIR_RETRY;
    loop {
        std::thread::sleep(STOP_CHECK);
        let now = Instant::now();
        if stop.load(Ordering::SeqCst) || stop_file.requested(now) {
            return None;
        }
        if now >= next {
            next = now + LOG_DIR_RETRY;
            if let Some(dir) = hub_log_dir_now(args).or_else(|| resolve_log_dir(None)) {
                return Some(dir);
            }
        }
    }
}

fn main() -> ExitCode {
    let args = Args::parse();
    // The hub's folder wins over `--log-dir` (the launcher passes the game's folder there).
    let default_dir = resolve_log_dir(args.log_dir.clone());
    let hub_dir = hub_log_dir_now(&args);
    if let Some(d) = &hub_dir {
        out(format_args!("log folder (set in the hub): {}", d.display()));
    }
    let dir = match hub_dir.or_else(|| default_dir.clone()) {
        Some(dir) => dir,
        None if args.wait_for_log_dir => {
            err(format_args!(
                "no log folder: pass --log-dir or install GW2 under Steam/Proton; waiting for one"
            ));
            match wait_for_log_dir(&args) {
                Some(dir) => {
                    out(format_args!("log folder found: {}", dir.display()));
                    dir
                }
                None => return ExitCode::SUCCESS,
            }
        }
        None => {
            err(format_args!(
                "no log folder: pass --log-dir or install GW2 under Steam/Proton"
            ));
            return ExitCode::from(2);
        }
    };
    let mut rules = WvwRules {
        trigger: match args.trigger {
            TriggerArg::Squad => Trigger::Squad,
            TriggerArg::Any => Trigger::Any,
        },
        ..WvwRules::default()
    };
    if let Some(n) = args.min_squad {
        rules.min_squad = n;
    }
    if let Some(s) = args.min_duration_s {
        rules.min_duration_ms = s.saturating_mul(1000);
    }
    rules.condi_write = !args.no_condi_write;

    let mut app = App {
        processor: Processor::new(rules),
        dir,
        default_dir,
        mode_folders: false,
        clock: None,
        writer: Rc::new(RefCell::new(LogWriter::start())),
        saved: SavedLogs::new(),
        fights: None,
        rec: None,
        header: None,
        live: None,
        relay: None,
    };

    if let Some(path) = &args.replay {
        return replay(&mut app, path);
    }
    if let Some(live_out) = live_out_of(&args.live_out) {
        let index = past_fights::Index::new(
            axidps_protocol::paths::config_dir().map(|d| d.join("fights.json")),
        );
        {
            let (index, dirs) = (index.clone(), scan_dirs(&app.dir));
            let _ = std::thread::Builder::new()
                .name("past-fights".into())
                .spawn(move || index.scan(&dirs));
        }
        app.fights = Some(index.clone());
        // The hub's defaults until ui.json is read (it may not exist yet).
        let mut stats = LiveStats::new();
        stats.set_counting(live::Counting::SETTINGS_DEFAULT);
        app.processor.set_counting(live::Counting::SETTINGS_DEFAULT);
        app.live = Some(Live {
            stats,
            meters: Meters::new(),
            around: Around::new(),
            squad: Squad::new(),
            positions: Positions::new(),
            wvw: WvwFeed::new(),
            combat: CombatFeed::new(combat_feed::path_beside(&live_out)),
            writer: LiveWriter::new(live_out),
            failing: false,
            combat_failing: false,
            settings: ui_json_path(),
            settings_checked: None,
            settings_mtime: None,
            past: PastFights::new(index),
        });
    }
    // The relay shares heals only in live mode: reading the ring with the live feed on (its
    // ui.json `core.relay` setting can turn it off).
    if app.live.is_some() && !args.no_relay {
        let read_first = app.live.as_ref().is_some_and(|l| l.settings.is_some());
        let mut link = RelayLink::new(Relay::start(args.relay_url.clone()), !read_first);
        if !args.no_healing_stats {
            link.addon = Some(HealingStats::start(args.healing_stats_url.clone()));
        }
        app.relay = Some(link);
    }
    if let Some(dir) = &args.record {
        match open_recording(dir) {
            Ok((path, r)) => {
                out(format_args!("recording to {}", path.display()));
                app.rec = Some(r);
            }
            Err(e) => err(format_args!("cannot record to {}: {e}", dir.display())),
        }
    }
    let mut rings = rings::Rings::new(args.ring.clone(), app, rules);
    let mut last_scan = Instant::now()
        .checked_sub(REOPEN)
        .unwrap_or_else(Instant::now);
    let mut buf = Vec::new();

    // SIGINT/SIGTERM (and Ctrl+Break on Windows): finish the fight in progress, then exit.
    let stop = stop_flag();

    let mut stop_file = StopFile::new(args.stop_file.clone(), Instant::now());

    loop {
        rings.holder().write_live(false);
        std::thread::sleep(POLL);
        if stop.load(Ordering::SeqCst) || stop_file.requested(Instant::now()) {
            return finish(rings.finish(&mut buf));
        }
        if last_scan.elapsed() >= REOPEN {
            last_scan = Instant::now();
            rings.scan();
        }
        rings.poll(Instant::now(), &mut buf);
        if args.exit_when_idle && rings.all_gone() {
            rings.holder().write_live(true);
            return finish(rings.into_writer());
        }
    }
}

/// The exit code once every log has been written (`writer` is the only one left).
fn finish(writer: Rc<RefCell<LogWriter>>) -> ExitCode {
    if writer.borrow_mut().finish() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// The folders past fights are listed from: where the `.zevtc` logs go now (the `zevtc`
/// subfolder of the default folder), the log folder itself (older versions saved there), the
/// game modes' folders in it (the hub's "Folder per game mode"), then
/// the arcdps folder beside it (the prefix the game runs in), then the default arcdps folder
/// older versions saved to, so fights saved there still show. The scan skips a folder it
/// already read.
fn scan_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![axidps_core::output::zevtc_dir_of(dir), dir.to_path_buf()];
    // The game modes' folders, whether or not they're on now: logs saved there stay listed.
    for mode in axidps_core::rules::GameMode::ALL {
        let at = axidps_core::output::mode_dir(dir, mode);
        dirs.push(axidps_core::output::zevtc_dir_of(&at));
    }
    dirs.extend(axidps_core::output::legacy_log_dir_beside(dir));
    dirs.extend(axidps_core::output::legacy_log_dir());
    dirs
}

/// The log folder chosen in the hub (`core.log_dir` in ui.json), if one is set: a non-empty
/// absolute path. Anything else means the default folder.
/// ui.json's pinned Details (`pins`: `{account, skill}` each), at most [`live::MAX_PINS`].
fn ui_pins(v: &serde_json::Value) -> Vec<(String, Option<u32>)> {
    v.get("pins")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let account = p.get("account")?.as_str().filter(|a| !a.is_empty())?;
            let skill = p
                .get("skill")
                .and_then(serde_json::Value::as_u64)
                .and_then(|k| u32::try_from(k).ok())
                .filter(|&k| k != 0);
            Some((account.to_owned(), skill))
        })
        .take(live::MAX_PINS)
        .collect()
}

fn hub_log_dir(v: &serde_json::Value) -> Option<PathBuf> {
    let s = v["core"]["log_dir"].as_str()?.trim();
    Some(PathBuf::from(s)).filter(|p| !s.is_empty() && p.is_absolute())
}

/// The hub's log folder, read from ui.json now (live mode only: tools and replays ignore it).
fn hub_log_dir_now(args: &Args) -> Option<PathBuf> {
    live_out_of(&args.live_out)?;
    hub_log_dir(&read_ui_json(&ui_json_path()?)?)
}

/// ui.json as a value: a missing file is the defaults (`Null`); an existing file that cannot
/// be read or parsed is `None`.
fn read_ui_json(path: &std::path::Path) -> Option<serde_json::Value> {
    match std::fs::read_to_string(path) {
        Ok(s) => serde_json::from_str(&s).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(serde_json::Value::Null),
        Err(_) => None,
    }
}

/// Whether the relay is on in ui.json (on unless switched off).
fn relay_enabled(v: &serde_json::Value) -> bool {
    v["core"]["relay"].as_bool().unwrap_or(true)
}

/// Track a feed write's result in `failing`; returns the error when it is a new failure that
/// should be reported (once, until a write succeeds again).
fn note_write(failing: &mut bool, wrote: std::io::Result<bool>) -> Option<std::io::Error> {
    match wrote {
        Ok(true) => {
            *failing = false;
            None
        }
        Ok(false) => None,
        Err(e) => {
            if *failing {
                None
            } else {
                *failing = true;
                Some(e)
            }
        }
    }
}

#[cfg(test)]
mod log_writer_tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Logs are built off the reading thread, one at a time in submission order; finishing
    /// waits for all of them and says whether any failed.
    #[test]
    fn jobs_run_in_order_off_thread_and_finish_waits() {
        let mut w = LogWriter::start();
        let order = Arc::new(Mutex::new(Vec::new()));
        let main = std::thread::current().id();
        // The first job holds the worker until released, so the second one is still queued.
        let (release, gate) = std::sync::mpsc::channel::<()>();
        let mut gate = Some(gate);
        for i in 0..3 {
            let seen = order.clone();
            let gate = gate.take();
            w.submit(Box::new(move || {
                if let Some(g) = gate {
                    let _ = g.recv();
                }
                assert_ne!(std::thread::current().id(), main);
                seen.lock().unwrap().push(i);
                true
            }));
            if i == 1 {
                // Submitting did not wait for the jobs.
                assert!(order.lock().unwrap().is_empty());
                release.send(()).unwrap();
            }
        }
        assert!(!w.finish());
        assert_eq!(*order.lock().unwrap(), [0, 1, 2]);
        let mut w = LogWriter::start();
        w.submit(Box::new(|| false));
        w.submit(Box::new(|| true));
        assert!(w.finish(), "a failed write is reported");
    }

    /// A log job that panics is a failed write; the log queued behind it is still written.
    #[test]
    fn a_panicking_job_does_not_lose_the_next() {
        let mut w = LogWriter::start();
        let ran = Arc::new(Mutex::new(Vec::new()));
        let (release, gate) = std::sync::mpsc::channel::<()>();
        w.submit(Box::new(move || {
            let _ = gate.recv();
            panic!("assembly failed");
        }));
        let r = ran.clone();
        w.submit(Box::new(move || {
            r.lock().unwrap().push(1);
            true
        }));
        release.send(()).unwrap();
        let r = ran.clone();
        w.submit(Box::new(move || {
            r.lock().unwrap().push(2);
            true
        }));
        assert!(w.finish(), "the panic is reported as a failed write");
        assert_eq!(*ran.lock().unwrap(), [1, 2]);
    }

    /// Dropping the writer without `finish` still waits for every log.
    #[test]
    fn drop_waits_for_every_job() {
        let ran = Arc::new(Mutex::new(0));
        let (release, gate) = std::sync::mpsc::channel::<()>();
        {
            let mut w = LogWriter::start();
            w.submit(Box::new(move || gate.recv().is_ok()));
            for i in 0..2 {
                let r = ran.clone();
                w.submit(Box::new(move || {
                    *r.lock().unwrap() += 1;
                    true
                }));
                if i == 0 {
                    release.send(()).unwrap();
                }
            }
        }
        assert_eq!(*ran.lock().unwrap(), 2);
    }
}

#[cfg(test)]
mod write_report_tests {
    use super::*;

    #[test]
    fn a_failed_write_is_reported_once_until_a_good_write() {
        let bad = || Err(std::io::Error::other("x"));
        let mut failing = false;
        assert!(note_write(&mut failing, bad()).is_some());
        // Not due (nothing written): still failing, so no second report.
        assert!(note_write(&mut failing, Ok(false)).is_none());
        assert!(failing);
        assert!(note_write(&mut failing, bad()).is_none());
        assert!(note_write(&mut failing, Ok(true)).is_none());
        assert!(!failing);
        assert!(note_write(&mut failing, bad()).is_some());
    }
}

#[cfg(test)]
mod stop_file_tests {
    use super::*;

    #[test]
    fn stop_file_is_seen_and_checked_at_most_every_250ms() {
        let dir = std::env::temp_dir().join(format!("axidps-stop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("core.stop");
        let _ = std::fs::remove_file(&path);
        let t0 = Instant::now();
        let mut stop = StopFile::new(Some(path.clone()), t0);
        assert!(!stop.requested(t0));
        std::fs::write(&path, b"").unwrap();
        // Too soon after the last look.
        assert!(!stop.requested(t0 + Duration::from_millis(100)));
        assert!(stop.requested(t0 + STOP_CHECK));
        assert!(!StopFile::new(None, t0).requested(t0));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod ui_json_tests {
    use super::*;

    #[test]
    fn hub_log_dir_reads() {
        let j = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
        let abs = if cfg!(windows) { r"D:\\Logs" } else { "/data/logs" };
        let v = j(&format!(r#"{{"core":{{"log_dir":" {abs} "}}}}"#));
        assert_eq!(hub_log_dir(&v), Some(PathBuf::from(abs.replace("\\\\", "\\"))));
        // Blank, relative, missing or not a string: the default folder.
        for s in [r#"{"core":{"log_dir":""}}"#, r#"{"core":{"log_dir":"logs"}}"#, r#"{"core":{}}"#,
            r#"{"core":{"log_dir":5}}"#, "null"] {
            assert_eq!(hub_log_dir(&j(s)), None, "{s}");
        }
    }

    #[test]
    fn relay_setting_reads() {
        let off: serde_json::Value = serde_json::from_str(r#"{"core":{"relay":false}}"#).unwrap();
        assert!(!relay_enabled(&off));
        let missing: serde_json::Value = serde_json::from_str(r#"{"core":{}}"#).unwrap();
        assert!(relay_enabled(&missing));
        assert!(relay_enabled(&serde_json::Value::Null));
    }

    #[test]
    fn relay_link_waits_for_the_first_read() {
        let mut link = RelayLink::new(Relay::start("ws://127.0.0.1:1".into()), false);
        assert!(!link.enabled);
        link.set_enabled(relay_enabled(&serde_json::Value::Null));
        assert!(link.enabled);
        assert!(RelayLink::new(Relay::start("ws://127.0.0.1:1".into()), true).enabled);
    }

    #[test]
    fn unreadable_ui_json_is_not_defaults() {
        let dir = std::env::temp_dir().join(format!("axidps-uij-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("bad.json");
        std::fs::write(&bad, "{ not json").unwrap();
        assert!(read_ui_json(&bad).is_none());
        assert_eq!(
            read_ui_json(&dir.join("missing.json")),
            Some(serde_json::Value::Null)
        );
        let good = dir.join("good.json");
        std::fs::write(&good, r#"{"core":{"relay":false}}"#).unwrap();
        assert!(!relay_enabled(&read_ui_json(&good).unwrap()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
