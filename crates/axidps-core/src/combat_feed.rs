//! The "combat" feed: raw combat events as they happen, for plugins with the `combat`
//! permission.
//!
//! Core keeps the last second or so of events, numbered, and writes them to their own file
//! (`axidps-combat.json` beside the live feed) at most twice a second, only while the overlay
//! asks for it (ui.json `combat_feed`). Each write repeats the events still in the window, so a
//! reader that misses one write loses nothing; readers drop what they have seen by `seq`.
//!
//! Privacy: an event is kept only if it involves your squad or party (as source or target,
//! pets and minions counting as their master), or involves no player outside it. Two players
//! outside your squad hitting, healing or buffing each other are never in the feed. One
//! exception: WvW siege placed by an ally outside the squad ([`crate::siege`]), never an enemy's.
//! Nothing here carries a position, and players outside your squad carry no name or account.

use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use axidps_protocol::v2::{AgentKind, AgentState, Event};
use serde_json::{json, Value};

use crate::assemble::skill_name;
use crate::live::write_atomic;
use crate::names;
use crate::processor::Processor;
use crate::registry::Registry;
use crate::replay::Step;
use crate::siege::SiegeWatch;

/// Events older than this (core time) leave the window.
const WINDOW_MS: u64 = 1500;
/// At most this many events are kept; older ones are dropped and counted in `dropped`.
const MAX_EVENTS: usize = 4000;
const MIN_INTERVAL: Duration = Duration::from_millis(500);

pub const FILE: &str = axidps_protocol::paths::COMBAT_FILE;

/// The combat file beside the live feed.
pub fn path_beside(live: &Path) -> PathBuf {
    live.with_file_name(FILE)
}

/// One kept event: what the wire carries, with the agents it names.
#[derive(Debug, Clone, PartialEq)]
struct Kept {
    seq: u64,
    /// When it joined the window (core time).
    t: u64,
    row: Value,
    agents: [u32; 2],
    skill: u32,
}

#[derive(Debug)]
pub struct CombatFeed {
    path: PathBuf,
    on: bool,
    events: VecDeque<Kept>,
    next_seq: u64,
    dropped: u64,
    /// When the last write was, and the newest `seq` it held (0 = none).
    last: Option<(Instant, u64)>,
    /// The file holds a feed (removed when switched off).
    written: bool,
    /// Tells this core's numbering from an earlier one's: readers start over when it changes.
    run: u64,
    siege: SiegeWatch,
}

/// The player an agent counts as: its master if it has one.
fn owner(reg: &Registry, id: u32) -> u32 {
    reg.agent(id).and_then(|a| a.master).unwrap_or(id)
}

/// Who an agent is for the privacy rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    /// No agent (id 0) or one core doesn't know.
    None,
    Squad,
    /// A player outside the squad.
    Other,
    /// An NPC, gadget or the like with no player master.
    World,
}

fn side(reg: &Registry, id: u32) -> Side {
    if id == 0 {
        return Side::None;
    }
    let o = owner(reg, id);
    let Some(a) = reg.agent(o) else {
        return Side::None;
    };
    if reg.is_squad(o) {
        Side::Squad
    } else if a.kind == AgentKind::Player {
        Side::Other
    } else {
        Side::World
    }
}

/// Whether an event between `a` and `b` may be shown.
fn visible(reg: &Registry, a: u32, b: u32) -> bool {
    let (x, y) = (side(reg, a), side(reg, b));
    x == Side::Squad || y == Side::Squad || (x != Side::Other && y != Side::Other)
}

fn result_name(r: u8) -> &'static str {
    match r {
        0 => "normal",
        1 => "crit",
        2 => "glance",
        3 => "block",
        4 => "evade",
        5 => "interrupt",
        6 => "absorb",
        7 => "miss",
        8 => "kill",
        9 => "down",
        10 => "breakbar",
        12 => "cc",
        _ => "other",
    }
}

impl CombatFeed {
    /// A feed writing to `path`. A file left there by an earlier core is removed.
    pub fn new(path: PathBuf) -> Self {
        let _ = std::fs::remove_file(&path);
        let run = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_millis() as u64);
        Self {
            path,
            on: false,
            events: VecDeque::new(),
            next_seq: 1,
            dropped: 0,
            last: None,
            written: false,
            run,
            siege: SiegeWatch::default(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Switch the feed on or off (ui.json `combat_feed`). Off forgets the window and removes
    /// the file, so nothing stale is read when it comes back on.
    pub fn set_on(&mut self, on: bool) {
        if on == self.on {
            return;
        }
        self.on = on;
        if !on {
            self.events.clear();
            self.last = None;
            if self.written {
                let _ = std::fs::remove_file(&self.path);
                self.written = false;
            }
        }
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// The row an event becomes, with the two agents it names and its skill, or `None` if the
    /// feed doesn't carry it or the privacy rule hides it.
    fn row(reg: &Registry, ev: &Event) -> Option<(Value, [u32; 2], u32)> {
        let (row, a, b, skill) = match *ev {
            Event::Strike {
                src,
                dst,
                skill,
                value,
                result,
                ..
            } => (
                json!({"type": "strike", "src": src, "dst": dst, "skill": skill,
                       "value": value, "result": result_name(result)}),
                src,
                dst,
                skill,
            ),
            Event::BuffDamage {
                src,
                dst,
                buff,
                value,
                barrier,
                ..
            } => (
                json!({"type": "condi", "src": src, "dst": dst, "skill": buff,
                       "value": value, "barrier": barrier}),
                src,
                dst,
                buff,
            ),
            Event::Heal {
                src,
                dst,
                skill,
                value,
                barrier,
                ..
            } => (
                json!({"type": "heal", "src": src, "dst": dst, "skill": skill,
                       "value": value, "barrier": barrier}),
                src,
                dst,
                skill,
            ),
            // What squad mates sharing over the relay send: their own condition damage and
            // healing, which your game doesn't report to you.
            Event::RelayBuffDamage {
                src,
                dst,
                buff,
                value,
                barrier,
                ..
            } => (
                json!({"type": "condi", "src": src, "dst": dst, "skill": buff,
                       "value": value, "barrier": barrier, "relayed": true}),
                src,
                dst,
                buff,
            ),
            // `sender`: the sharer who relayed this copy (each sharer relays the heals it gives
            // and receives, so one heal can come once per sharer); `downed`: the target as the
            // sender saw it.
            Event::RelayHeal {
                sender,
                src,
                dst,
                skill,
                value,
                barrier,
                downed,
                ..
            } => (
                json!({"type": "heal", "src": src, "dst": dst, "skill": skill,
                       "value": value, "barrier": barrier, "relayed": true,
                       "sender": sender, "downed": downed}),
                src,
                dst,
                skill,
            ),
            Event::BuffApply {
                dst,
                src,
                buff,
                duration,
                ..
            } => (
                json!({"type": "buff", "src": src, "dst": dst, "skill": buff,
                       "duration": (duration != i32::MAX as u32).then_some(duration)}),
                src,
                dst,
                buff,
            ),
            Event::BuffRemoveAll { dst, remover, buff } => (
                json!({"type": "buff_end", "src": remover, "dst": dst, "skill": buff}),
                remover,
                dst,
                buff,
            ),
            Event::CastStart {
                agent,
                target,
                skill,
                ..
            } => (
                json!({"type": "cast", "src": agent, "dst": target, "skill": skill}),
                agent,
                target,
                skill,
            ),
            Event::State { id, state } => (
                json!({"type": "state", "src": id, "dst": 0, "state": match state {
                    AgentState::Up => "up",
                    AgentState::Down => "down",
                    AgentState::Dead => "dead",
                }}),
                id,
                0,
                0,
            ),
            // Your current target changed (0: none): `src` is you.
            Event::Target { id } => {
                let me = reg.pov().unwrap_or(0);
                (json!({"type": "target", "src": me, "dst": id}), me, id, 0)
            }
            _ => return None,
        };
        visible(reg, a, b).then_some((row, [a, b], skill))
    }

    /// Call after `replay::apply(p, step)`. Only live events count (not the history replayed
    /// when core attaches).
    pub fn after_step(&mut self, p: &Processor, step: &Step) {
        // Followed while off too, or sites already standing would look new once it is on.
        let thrown = self.siege.after_step(p, step);
        if !self.on {
            return;
        }
        if let Step::Push(t, ev) = step
            && let Some((row, agents, skill)) = Self::row(p.registry(), ev)
        {
            self.keep(*t, *t, row, agents, skill);
        }
        for s in thrown {
            let row = json!({"type": "siege", "src": s.owner, "dst": s.site, "siege": s.siege});
            let (Step::Push(now, _) | Step::Tick(now)) = *step else {
                continue;
            };
            self.keep(now, s.t, row, [s.owner, s.site], 0);
        }
    }

    /// Number an event of time `t` and add it to the window as of `now`; what no longer fits
    /// leaves. A siege throw is known up to 3 s after it happened, and still gets its turn.
    fn keep(&mut self, now: u64, t: u64, mut row: Value, agents: [u32; 2], skill: u32) {
        let seq = self.next_seq;
        self.next_seq += 1;
        row["seq"] = json!(seq);
        row["t"] = json!(t);
        self.events.push_back(Kept {
            seq,
            t: now,
            row,
            agents,
            skill,
        });
        while self.events.len() > MAX_EVENTS {
            self.events.pop_front();
            self.dropped += 1;
        }
        while self
            .events
            .front()
            .is_some_and(|e| e.t.saturating_add(WINDOW_MS) < now)
        {
            self.events.pop_front();
        }
    }

    /// The agents a batch names: squad members with names, other players by team and spec
    /// only, NPCs by species and name.
    fn agent(reg: &Registry, id: u32) -> Value {
        let Some(a) = reg.agent(id) else {
            return json!({"kind": "unknown"});
        };
        let master = a.master.filter(|&m| m != id);
        let mut v = match a.kind {
            AgentKind::Player if reg.is_squad(id) => json!({
                "kind": "squad",
                "name": a.character,
                "account": a.account,
                "prof": a.prof,
                "elite": a.elite,
                "spec": names::spec_name(a.prof, a.elite),
                "group": a.subgroup.unwrap_or(0),
                "me": reg.pov() == Some(id),
            }),
            AgentKind::Player => json!({
                "kind": "player",
                "team": a.team,
                "prof": a.prof,
                "elite": a.elite,
                "spec": names::spec_name(a.prof, a.elite),
            }),
            AgentKind::Npc => json!({"kind": "npc", "species": a.species, "name": a.character}),
            _ => json!({"kind": "gadget", "name": a.character}),
        };
        if let Some(m) = master {
            v["master"] = json!(m);
        }
        v
    }

    /// The file's contents now.
    pub fn value(&self, p: &Processor, unix_ms: u64) -> Value {
        let reg = p.registry();
        let mut agents = BTreeMap::new();
        let mut skills = BTreeMap::new();
        for e in &self.events {
            for &id in &e.agents {
                if id != 0 {
                    agents.entry(id).or_insert_with(|| Self::agent(reg, id));
                    // A minion's master is named too, so `master` always resolves.
                    if let Some(m) = reg.agent(id).and_then(|a| a.master)
                        && m != 0
                    {
                        agents.entry(m).or_insert_with(|| Self::agent(reg, m));
                    }
                }
            }
            if e.skill != 0 {
                skills.entry(e.skill).or_insert_with(|| skill_name(e.skill));
            }
        }
        let events: Vec<&Value> = self.events.iter().map(|e| &e.row).collect();
        json!({
            "v": 1,
            "run": self.run,
            "t": unix_ms,
            "first": self.events.front().map(|e| e.seq),
            "last": self.events.back().map(|e| e.seq),
            "dropped": self.dropped,
            "events": events,
            "agents": agents.into_iter().map(|(k, v)| (k.to_string(), v)).collect::<serde_json::Map<_, _>>(),
            "skills": skills.into_iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<serde_json::Map<_, _>>(),
        })
    }

    /// Write the window if it holds events not written yet and a write is due (`last` ignores
    /// the interval). `Ok(true)` if it wrote.
    pub fn write(
        &mut self,
        p: &Processor,
        now: Instant,
        unix_ms: u64,
        last: bool,
    ) -> io::Result<bool> {
        if !self.on {
            return Ok(false);
        }
        let newest = self.events.back().map_or(0, |e| e.seq);
        let due = match self.last {
            None => newest != 0,
            Some((at, seen)) => {
                newest != seen && (last || now.duration_since(at) >= MIN_INTERVAL)
            }
        };
        if !due {
            return Ok(false);
        }
        self.last = Some((now, newest));
        let bytes = serde_json::to_vec(&self.value(p, unix_ms)).map_err(io::Error::other)?;
        write_atomic(&self.path, &bytes)?;
        self.written = true;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::tests::{add, name_events};
    use crate::rules::WvwRules;
    use axidps_protocol::v2::NameField;

    const ENEMY: u32 = 20;
    const ENEMY2: u32 = 21;
    const NPC: u32 = 30;
    const PET: u32 = 40;

    fn processor() -> Processor {
        Processor::new(WvwRules {
            min_squad: 1,
            min_duration_ms: 0,
            ..WvwRules::default()
        })
    }

    fn feed() -> CombatFeed {
        let dir = std::env::temp_dir().join(format!(
            "axidps-combat-test-{}-{}",
            std::process::id(),
            rand_suffix()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mut f = CombatFeed::new(dir.join(FILE));
        f.set_on(true);
        f
    }

    fn rand_suffix() -> u64 {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        N.fetch_add(1, Ordering::Relaxed)
    }

    fn push(p: &mut Processor, f: &mut CombatFeed, t: u64, ev: Event) {
        let step = Step::Push(t, ev);
        crate::replay::apply(p, &step);
        f.after_step(p, &step);
    }

    fn player(id: u32, kind: AgentKind, team: u32, subgroup: u8) -> Event {
        Event::AgentAdd {
            id,
            kind,
            prof: 2,
            elite: 0,
            species: if kind == AgentKind::Npc { 77 } else { 0 },
            team,
            subgroup,
            wvw_rank: 0,
            wvw_rank_def: 0,
        }
    }

    fn strike(src: u32, dst: u32) -> Event {
        Event::Strike {
            src,
            dst,
            skill: 5,
            value: 100,
            overstack: 0,
            result: 1,
        }
    }

    /// Squad 1 (POV) and 4, enemy players 20 and 21, NPC 30, a pet 40 of player 20.
    fn world(f: &mut CombatFeed) -> Processor {
        let mut p = processor();
        for (id, g) in [(1, 1), (4, 2)] {
            push(&mut p, f, 0, add(id, g));
            for e in name_events(id, NameField::Account, &format!(":Alpha.{id:04}")) {
                push(&mut p, f, 0, e);
            }
            for e in name_events(id, NameField::Character, &format!("Char {id}")) {
                push(&mut p, f, 0, e);
            }
        }
        push(&mut p, f, 0, Event::Pov { id: 1 });
        push(&mut p, f, 0, player(ENEMY, AgentKind::Player, 2, 0));
        push(&mut p, f, 0, player(ENEMY2, AgentKind::Player, 3, 0));
        push(&mut p, f, 0, player(NPC, AgentKind::Npc, 9, 0));
        push(&mut p, f, 0, player(PET, AgentKind::Npc, 2, 0));
        push(
            &mut p,
            f,
            0,
            Event::AgentMaster {
                id: PET,
                master: ENEMY,
            },
        );
        p
    }

    fn types_and_pairs(f: &CombatFeed) -> Vec<(String, [u32; 2])> {
        f.events
            .iter()
            .map(|e| (e.row["type"].as_str().unwrap().to_owned(), e.agents))
            .collect()
    }

    #[test]
    fn keeps_squad_and_npc_events_never_other_players_among_themselves() {
        let mut f = feed();
        let mut p = world(&mut f);
        push(&mut p, &mut f, 10, strike(1, ENEMY)); // squad -> enemy: kept
        push(&mut p, &mut f, 11, strike(ENEMY, 4)); // enemy -> squad: kept
        push(&mut p, &mut f, 12, strike(ENEMY, ENEMY2)); // enemy -> enemy: hidden
        push(&mut p, &mut f, 13, strike(PET, ENEMY2)); // enemy's pet -> enemy: hidden
        push(&mut p, &mut f, 14, strike(NPC, ENEMY)); // npc -> enemy: hidden
        push(&mut p, &mut f, 15, strike(NPC, NPC)); // npc only: kept
        push(&mut p, &mut f, 16, strike(PET, 1)); // enemy's pet -> squad: kept
        push(
            &mut p,
            &mut f,
            17,
            Event::State {
                id: ENEMY,
                state: AgentState::Down,
            },
        ); // an enemy's state alone: hidden
        push(
            &mut p,
            &mut f,
            18,
            Event::State {
                id: 4,
                state: AgentState::Down,
            },
        );
        assert_eq!(
            types_and_pairs(&f),
            [
                ("strike".into(), [1, ENEMY]),
                ("strike".into(), [ENEMY, 4]),
                ("strike".into(), [NPC, NPC]),
                ("strike".into(), [PET, 1]),
                ("state".into(), [4, 0]),
            ]
        );
    }

    #[test]
    fn relayed_heals_and_condi_are_marked() {
        let mut f = feed();
        let mut p = world(&mut f);
        push(
            &mut p,
            &mut f,
            10,
            Event::RelayHeal {
                sender: 4,
                src: 4,
                dst: 1,
                skill: 9,
                value: 300,
                barrier: 0,
                buff: false,
                downed: false,
            },
        );
        let e = &f.events[0].row;
        assert_eq!((e["type"].as_str(), e["relayed"].as_bool()), (Some("heal"), Some(true)));
        // Who relayed this copy, and whether they saw the target downed: every sharer relays the
        // heals it gives and receives, so a heal can come once per sharer.
        assert_eq!((e["sender"].as_u64(), e["downed"].as_bool()), (Some(4), Some(false)));
    }

    #[test]
    fn your_target_is_an_event() {
        let mut f = feed();
        let mut p = world(&mut f);
        push(&mut p, &mut f, 10, Event::Target { id: ENEMY });
        push(&mut p, &mut f, 11, Event::Target { id: 0 });
        let v = f.value(&p, 99);
        assert_eq!(v["events"][0]["type"], "target");
        assert_eq!((v["events"][0]["src"].as_u64(), v["events"][0]["dst"].as_u64()), (Some(1), Some(u64::from(ENEMY))));
        assert_eq!(v["events"][1]["dst"], 0, "no target");
        assert_eq!(v["agents"][ENEMY.to_string()]["kind"], "player");
    }

    #[test]
    fn only_live_events_and_only_while_on() {
        let mut f = feed();
        let mut p = world(&mut f);
        let step = Step::Prime(5, strike(1, ENEMY));
        crate::replay::apply(&mut p, &step);
        f.after_step(&p, &step);
        assert!(f.events.is_empty(), "history is not streamed");
        f.set_on(false);
        push(&mut p, &mut f, 6, strike(1, ENEMY));
        assert!(f.events.is_empty());
        f.set_on(true);
        push(&mut p, &mut f, 7, strike(1, ENEMY));
        assert_eq!(f.events.len(), 1);
        assert_eq!(f.events[0].seq, 1);
    }

    #[test]
    fn the_file_names_agents_without_naming_other_players() {
        let mut f = feed();
        let mut p = world(&mut f);
        push(&mut p, &mut f, 10, strike(1, ENEMY));
        push(&mut p, &mut f, 11, strike(PET, 4));
        let v = f.value(&p, 99);
        assert_eq!(v["first"], 1);
        assert_eq!(v["last"], 2);
        let e = &v["events"][0];
        assert_eq!(e["type"], "strike");
        assert_eq!(e["result"], "crit");
        assert_eq!(e["value"], 100);
        assert_eq!(e["seq"], 1);
        assert_eq!(e["t"], 10);
        let me = &v["agents"]["1"];
        assert_eq!(me["kind"], "squad");
        assert_eq!(me["account"], ":Alpha.0001");
        assert_eq!(me["me"], true);
        let enemy = &v["agents"][ENEMY.to_string()];
        assert_eq!(enemy["kind"], "player");
        assert_eq!(enemy["team"], 2);
        assert!(enemy.get("name").is_none() && enemy.get("account").is_none());
        // The pet's master is named too.
        assert_eq!(v["agents"][PET.to_string()]["master"], ENEMY);
        assert!(v["agents"].get(ENEMY.to_string()).is_some());
        assert!(v["skills"].get("5").is_some());
        assert!(v["events"][0].get("x").is_none(), "never a position");
    }

    #[test]
    fn the_window_keeps_recent_events_and_counts_drops() {
        let mut f = feed();
        let mut p = world(&mut f);
        push(&mut p, &mut f, 1000, strike(1, ENEMY));
        push(&mut p, &mut f, 2000, strike(1, ENEMY));
        push(&mut p, &mut f, 3000, strike(1, ENEMY));
        assert_eq!(f.events.iter().map(|e| e.seq).collect::<Vec<_>>(), [2, 3]);
        for i in 0..(MAX_EVENTS as u64 + 5) {
            push(&mut p, &mut f, 3000 + i / 1000, strike(1, ENEMY));
        }
        assert_eq!(f.events.len(), MAX_EVENTS);
        assert_eq!(f.dropped, 7);
    }

    #[test]
    fn writes_when_new_events_and_due_and_removes_the_file_when_off() {
        let mut f = feed();
        let mut p = world(&mut f);
        let t0 = Instant::now();
        assert!(!f.write(&p, t0, 0, false).unwrap(), "nothing yet");
        push(&mut p, &mut f, 10, strike(1, ENEMY));
        assert!(f.write(&p, t0, 0, false).unwrap());
        assert!(f.path().exists());
        push(&mut p, &mut f, 11, strike(1, ENEMY));
        assert!(!f.write(&p, t0, 0, false).unwrap(), "too soon");
        assert!(f.write(&p, t0, 0, true).unwrap(), "last ignores the interval");
        assert!(!f.write(&p, t0 + MIN_INTERVAL, 0, false).unwrap(), "nothing new");
        let v: Value = serde_json::from_slice(&std::fs::read(f.path()).unwrap()).unwrap();
        assert_eq!(v["last"], 2);
        f.set_on(false);
        assert!(!f.path().exists());
        let _ = std::fs::remove_dir(f.path().parent().unwrap());
    }

    /// A ballista `owner` places at `t`, as the DLL's poll sends it.
    fn ballista(p: &mut Processor, f: &mut CombatFeed, t: u64, site: u32, owner: u32) {
        let gadget = player(site, AgentKind::Gadget, 0, 0);
        push(
            p,
            f,
            t,
            Event::Health {
                id: site,
                pct_x100: 1000,
                max: 149_400,
            },
        );
        let master = Event::AgentMaster {
            id: site,
            master: owner,
        };
        push(p, f, t, master);
        push(p, f, t, gadget);
        for e in name_events(site, NameField::Character, "Ballista Build Site") {
            push(p, f, t, e);
        }
    }

    /// `world` on a WvW map, with ally 5 outside the squad.
    fn wvw_world(f: &mut CombatFeed) -> Processor {
        let mut p = world(f);
        let map = Event::Map {
            map_id: 38,
            map_type: 10,
            shard: 1,
            gw2_build: 1,
        };
        push(&mut p, f, 0, map);
        for id in [1, 4] {
            push(&mut p, f, 0, add(id, 1));
            for e in name_events(id, NameField::Account, &format!(":Alpha.{id:04}")) {
                push(&mut p, f, 0, e);
            }
            for e in name_events(id, NameField::Character, &format!("Char {id}")) {
                push(&mut p, f, 0, e);
            }
        }
        push(&mut p, f, 0, Event::Pov { id: 1 });
        push(&mut p, f, 0, player(5, AgentKind::Player, 1, 0));
        for e in name_events(5, NameField::Character, "Some Ally") {
            push(&mut p, f, 0, e);
        }
        push(&mut p, f, 0, player(ENEMY, AgentKind::Player, 2, 0));
        p
    }

    #[test]
    fn a_siege_throw_names_squad_mates_and_never_other_allies_or_enemies() {
        let mut f = feed();
        let mut p = wvw_world(&mut f);
        ballista(&mut p, &mut f, 20_000, 50, 4);
        ballista(&mut p, &mut f, 20_100, 51, 5);
        ballista(&mut p, &mut f, 20_200, 52, ENEMY);
        let v = f.value(&p, 0);
        let siege: Vec<&Value> = v["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["type"] == "siege")
            .collect();
        assert_eq!(siege.len(), 2, "{siege:?}");
        assert_eq!(
            (&siege[0]["src"], &siege[0]["dst"], &siege[0]["siege"]),
            (&json!(4), &json!(50), &json!("ballista"))
        );
        assert_eq!(siege[0]["t"], 20_000);
        assert_eq!(v["agents"]["4"]["name"], "Char 4");
        assert_eq!(siege[1]["src"], 5);
        let ally = &v["agents"]["5"];
        assert_eq!(ally["kind"], "player");
        assert!(ally.get("name").is_none() && ally.get("account").is_none());
        assert!(!v.to_string().contains("Some Ally"));
        assert!(v["agents"].get("20").is_none());
    }

    #[test]
    fn sites_seen_while_off_are_not_sent_when_switched_on() {
        let mut f = feed();
        let mut p = wvw_world(&mut f);
        f.set_on(false);
        ballista(&mut p, &mut f, 20_000, 50, 4);
        f.set_on(true);
        // The DLL sends everything again now and then.
        ballista(&mut p, &mut f, 30_000, 50, 4);
        assert!(types_and_pairs(&f).iter().all(|(t, _)| t != "siege"));
        ballista(&mut p, &mut f, 31_000, 51, 4);
        assert_eq!(types_and_pairs(&f), [("siege".to_owned(), [4, 51])]);
    }

    /// A throw waits for its owner's team, up to 3 s: longer than events stay in the window.
    #[test]
    fn a_throw_settled_late_stays_long_enough_to_be_written() {
        let mut f = feed();
        let mut p = wvw_world(&mut f);
        push(&mut p, &mut f, 10_000, player(6, AgentKind::Player, 0, 0));
        ballista(&mut p, &mut f, 20_000, 50, 6);
        push(&mut p, &mut f, 22_500, Event::Team { id: 6, team: 1 });
        push(&mut p, &mut f, 22_600, strike(1, NPC));
        let kinds: Vec<_> = types_and_pairs(&f).into_iter().map(|(t, _)| t).collect();
        assert_eq!(kinds, ["siege", "strike"]);
        assert_eq!(f.events[0].row["t"], 20_000);
    }
}
