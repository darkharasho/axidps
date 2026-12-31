//! Extra live meters, for windows that count something else in WvW than Combat & logs does (a
//! window's Counts setting). Each is its own fight tracker and stats, with its own counting: a
//! meter counting siege keeps one fight going at a tower with no enemy players, where the ordinary
//! one ends and restarts. They only feed windows: they save no logs and drive nothing else.

use crate::live::{Counting, LiveState, LiveStats, counts_as_wvw};
use crate::processor::Processor;
use crate::replay::{Step, apply};
use serde_json::Value;

/// The meters the open windows ask for, besides the ordinary one.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Want {
    /// Enemy players only.
    pub players: bool,
    /// Siege, gates, walls, guards and NPCs too.
    pub all: bool,
}

impl Want {
    /// From the overlay's ui.json (`{"meters": ["players", "all"]}`); unknown names are ignored.
    pub fn from_ui_json(v: &Value) -> Want {
        let has = |k: &str| {
            v["meters"]
                .as_array()
                .is_some_and(|m| m.iter().any(|x| x == k))
        };
        Want {
            players: has("players"),
            all: has("all"),
        }
    }
}

struct Meter {
    processor: Processor,
    stats: LiveStats,
}

/// One meter's place: its name in the feed, what it counts, and the meter while it runs.
struct Slot {
    name: &'static str,
    counting: Counting,
    wanted: bool,
    meter: Option<Meter>,
}

pub struct Meters {
    slots: [Slot; 2],
    /// Grows with every start and drop, so [`Meters::generation`] never repeats.
    base: u64,
}

impl Default for Meters {
    fn default() -> Self {
        Self::new()
    }
}

impl Meters {
    pub fn new() -> Meters {
        let slot = |name, on| Slot {
            name,
            counting: Counting {
                wvw_gadgets: on,
                wvw_npcs: on,
            },
            wanted: false,
            meter: None,
        };
        Meters {
            slots: [slot("players", false), slot("all", true)],
            base: 0,
        }
    }

    /// Which meters the open windows ask for; [`Meters::sync`] starts and drops them.
    pub fn set_want(&mut self, w: Want) {
        self.slots[0].wanted = w.players;
        self.slots[1].wanted = w.all;
    }

    /// Drop every meter: a new game run (its agent ids mean nothing to the old numbers). The ones
    /// still wanted start again at the next [`Meters::sync`].
    pub fn clear(&mut self) {
        for i in 0..self.slots.len() {
            self.drop_meter(i);
        }
    }

    fn drop_meter(&mut self, i: usize) {
        if let Some(m) = self.slots[i].meter.take() {
            self.base = self.base.wrapping_add(m.stats.generation()).wrapping_add(1);
        }
    }

    /// Follow the hub's regroup wait and "End when enemies stop" in the running meters (a new one
    /// takes them from the ordinary tracker).
    pub fn set_rules(&mut self, regroup_ms: u64, enemy_gap_ms: u64) {
        for m in self.slots.iter_mut().filter_map(|s| s.meter.as_mut()) {
            m.processor.set_regroup_ms(regroup_ms);
            m.processor.set_enemy_gap_ms(enemy_gap_ms);
        }
    }

    /// Start and drop meters. One runs while it is wanted, on a WvW map, and counts something
    /// else than `global` (the hub's settings, which `p` and `stats` follow). When `global`
    /// changes to match a running one, it stays until its fight ends: the ordinary meter doesn't
    /// have what that fight counted before.
    pub fn sync(&mut self, global: Counting, p: &Processor, stats: &LiveStats) {
        let wvw = p.map_type().is_some_and(counts_as_wvw);
        for i in 0..self.slots.len() {
            let s = &mut self.slots[i];
            let wanted = s.wanted && wvw;
            let same = s.counting == global;
            match &s.meter {
                Some(m) if !wanted || (same && m.stats.state() != LiveState::Fight) => {
                    self.drop_meter(i);
                }
                None if wanted && !same => {
                    self.base = self.base.wrapping_add(1);
                    s.meter = Some(Meter {
                        processor: p.fork(s.counting),
                        stats: stats.fork(s.counting),
                    });
                }
                _ => {}
            }
        }
    }

    /// Give the running meters a step, after the ordinary tracker and meter had it.
    pub fn after_step(&mut self, s: &Step) {
        for m in self.slots.iter_mut().filter_map(|x| x.meter.as_mut()) {
            let outcome = apply(&mut m.processor, s);
            m.stats.after_step(&m.processor, s, outcome.as_ref());
            // No log is saved, so nobody takes its record of the fight.
            m.stats.take_frozen();
        }
    }

    /// Changes whenever [`Meters::value`] may have.
    pub fn generation(&self) -> u64 {
        self.slots
            .iter()
            .filter_map(|s| s.meter.as_ref())
            .fold(self.base, |g, m| g.wrapping_add(m.stats.generation()))
    }

    /// The feed's `meters`: each running meter's state, fight and players by name; `None` with
    /// none running.
    pub fn value(&mut self) -> Option<Value> {
        let mut out = serde_json::Map::new();
        for s in &mut self.slots {
            if let Some(m) = s.meter.as_mut() {
                out.insert(
                    s.name.to_owned(),
                    m.stats.meter_value(m.processor.registry()),
                );
            }
        }
        (!out.is_empty()).then_some(Value::Object(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::around::Around;
    use crate::live::{Extras, LiveWriter, write_feed};
    use crate::position::Positions;
    use crate::registry::tests::{add, name_events};
    use crate::rules::WvwRules;
    use crate::saved_logs::SavedLogs;
    use crate::squad::Squad;
    use crate::wvw_feed::WvwFeed;
    use axidps_protocol::v2::{AgentKind, Event, NameField};
    use serde_json::json;
    use std::time::Instant;

    const SIEGE: u32 = 50;
    const GUARD: u32 = 51;
    const ENEMY: u32 = 100;
    const OFF: Counting = Counting::SETTINGS_DEFAULT;
    const ON: Counting = Counting {
        wvw_gadgets: true,
        wvw_npcs: true,
    };
    const ALL: Want = Want {
        players: false,
        all: true,
    };

    /// The main pair and the extra meters, stepped as core does.
    struct World {
        p: Processor,
        stats: LiveStats,
        m: Meters,
        global: Counting,
    }

    impl World {
        /// A WvW map (or `map_type`), a squad of 6 with POV 1, a gate, a guard and an enemy.
        fn new(map_type: u32, global: Counting, want: Want) -> World {
            let mut w = World {
                p: Processor::new(WvwRules::default()),
                stats: LiveStats::new(),
                m: Meters::new(),
                global,
            };
            w.p.set_counting(global);
            w.stats.set_counting(global);
            w.m.set_want(want);
            w.map(0, 38, map_type);
            w.arrive(0);
            w
        }

        fn map(&mut self, t: u64, map_id: u32, map_type: u32) {
            self.push(
                t,
                Event::Map {
                    map_id,
                    map_type,
                    shard: 1,
                    gw2_build: 1,
                },
            );
        }

        fn arrive(&mut self, t: u64) {
            for id in 1..=6 {
                self.push(t, add(id, 1));
                for e in name_events(id, NameField::Character, &format!("Char {id}")) {
                    self.push(t, e);
                }
                for e in name_events(id, NameField::Account, &format!(":Alpha.{id:04}")) {
                    self.push(t, e);
                }
            }
            self.push(t, Event::Pov { id: 1 });
            for (id, kind) in [
                (SIEGE, AgentKind::Gadget),
                (GUARD, AgentKind::Npc),
                (ENEMY, AgentKind::Player),
            ] {
                self.push(
                    t,
                    Event::AgentAdd {
                        id,
                        kind,
                        prof: 1,
                        elite: 0,
                        species: 0,
                        team: 2,
                        subgroup: 0,
                        wvw_rank: 0,
                        wvw_rank_def: 0,
                    },
                );
            }
        }

        fn push(&mut self, t: u64, ev: Event) {
            self.step(Step::Push(t, ev));
        }

        fn step(&mut self, s: Step) {
            let o = apply(&mut self.p, &s);
            self.stats.after_step(&self.p, &s, o.as_ref());
            self.m.after_step(&s);
            self.sync();
        }

        fn sync(&mut self) {
            self.m.sync(self.global, &self.p, &self.stats);
        }

        fn set_global(&mut self, c: Counting) {
            self.global = c;
            self.p.set_counting(c);
            self.stats.set_counting(c);
            self.sync();
        }

        fn combat(&mut self, t: u64, in_combat: bool) {
            self.push(t, Event::Combat { id: 1, in_combat });
        }

        fn hit(&mut self, t: u64, src: u32, dst: u32, value: i32, result: u8) {
            self.push(t, strike(src, dst, value, result));
        }

        /// The `all` meter's part of the feed.
        fn all(&mut self) -> Value {
            self.m.value().expect("a meter runs")["all"].clone()
        }
    }

    fn strike(src: u32, dst: u32, value: i32, result: u8) -> Event {
        Event::Strike {
            src,
            dst,
            skill: 1,
            value,
            overstack: 0,
            result,
        }
    }

    fn row<'a>(v: &'a Value, name: &str) -> &'a Value {
        v["players"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name)
            .unwrap()
    }

    #[test]
    fn want_reads_ui_json() {
        assert_eq!(Want::from_ui_json(&json!({"meters": ["all", "x", 3]})), ALL);
        let players = Want {
            players: true,
            all: false,
        };
        assert_eq!(Want::from_ui_json(&json!({"meters": ["players"]})), players);
        for v in [json!({}), json!({"meters": null}), json!({"meters": "all"})] {
            assert_eq!(Want::from_ui_json(&v), Want::default());
        }
    }

    #[test]
    fn everything_counts_an_empty_tower() {
        let mut w = World::new(9, OFF, ALL);
        w.combat(0, true);
        for i in 1..120 {
            w.hit(i * 1000, 1, SIEGE, 500, 0);
        }
        let v = w.all();
        assert_eq!(v["state"], "fight");
        assert_eq!(row(&v, "Char 1")["damage"], 59_500);
        assert!(v["fight"]["duration_ms"].as_u64().unwrap() >= 118_000, "{v}");
        let main = w.stats.snapshot(w.p.registry(), 0);
        assert_eq!(row(&main, "Char 1")["damage"], 0);
    }

    #[test]
    fn guard_blocks_reach_mitigation() {
        let mut w = World::new(9, OFF, ALL);
        w.combat(0, true);
        for i in 1..60 {
            w.hit(i * 1000, 1, SIEGE, 500, 0);
        }
        for (i, result) in [3, 4, 6].into_iter().enumerate() {
            w.hit(60_000 + i as u64, GUARD, 2, 0, result);
        }
        let v = w.all();
        assert_eq!(row(&v, "Char 2")["mitigated"], 3);
        assert!(v["fight"]["duration_ms"].as_u64().unwrap() >= 59_000, "{v}");
    }

    #[test]
    fn starting_mid_fight_lists_the_squad() {
        let mut w = World::new(9, OFF, Want::default());
        w.combat(0, true);
        w.hit(1000, 1, ENEMY, 5000, 0);
        assert!(w.m.value().is_none());
        w.m.set_want(ALL);
        w.sync();
        let v = w.all();
        let rows = v["players"].as_array().unwrap();
        assert_eq!(rows.len(), 6);
        assert!(rows.iter().all(|r| r["damage"] == 0), "{v}");
        w.hit(2000, 1, SIEGE, 500, 0);
        assert_eq!(row(&w.all(), "Char 1")["damage"], 500);
    }

    /// Pets known before the meter started are still their master's.
    #[test]
    fn starting_mid_fight_knows_pets() {
        let mut w = World::new(9, OFF, Want::default());
        w.push(0, Event::AgentMaster { id: 60, master: 1 });
        w.combat(0, true);
        w.m.set_want(ALL);
        w.sync();
        w.hit(1000, 1, SIEGE, 100, 0);
        w.hit(1100, 60, SIEGE, 500, 0);
        assert_eq!(row(&w.all(), "Char 1")["damage"], 600);
    }

    #[test]
    fn equal_to_combat_and_logs_starts_none() {
        let mut w = World::new(9, ON, ALL);
        assert!(w.m.value().is_none());
        w.set_global(Counting {
            wvw_gadgets: true,
            wvw_npcs: false,
        });
        assert!(w.m.value().is_some());
    }

    #[test]
    fn matching_mid_fight_waits_for_the_end() {
        let mut w = World::new(9, OFF, ALL);
        w.combat(0, true);
        for i in 1..20 {
            w.hit(i * 1000, 1, SIEGE, 500, 0);
        }
        w.set_global(ON);
        assert_eq!(row(&w.all(), "Char 1")["damage"], 9500);
        w.combat(20_000, false);
        w.step(Step::Tick(30_000));
        assert!(w.m.value().is_none(), "dropped once its fight ended");
    }

    #[test]
    fn not_wanted_is_dropped_at_once() {
        let mut w = World::new(9, OFF, ALL);
        w.combat(0, true);
        w.hit(1000, 1, SIEGE, 500, 0);
        let g = w.m.generation();
        w.m.set_want(Want::default());
        w.sync();
        assert!(w.m.value().is_none());
        assert_ne!(w.m.generation(), g);
    }

    #[test]
    fn only_in_wvw() {
        let mut w = World::new(5, OFF, ALL);
        assert!(w.m.value().is_none());
        w.map(1000, 38, 9);
        assert!(w.m.value().is_some());
        w.map(2000, 50, 5);
        assert!(w.m.value().is_none());
    }

    /// Waypointing to another WvW map ends the meter's fight; it carries on with the new agents.
    #[test]
    fn another_wvw_map_carries_on() {
        let mut w = World::new(9, OFF, ALL);
        w.combat(0, true);
        for i in 1..20 {
            w.hit(i * 1000, 1, SIEGE, 500, 0);
        }
        w.map(21_000, 95, 10);
        assert_eq!(w.all()["state"], "last");
        w.arrive(22_000);
        w.combat(23_000, true);
        w.hit(24_000, 2, SIEGE, 700, 0);
        let v = w.all();
        assert_eq!(v["state"], "fight");
        assert_eq!(row(&v, "Char 2")["damage"], 700);
        assert_eq!(row(&v, "Char 1")["damage"], 0);
    }

    /// "End when enemies stop" and the regroup wait follow the hub in a running meter too.
    #[test]
    fn set_rules_reaches_running_meters() {
        let mut w = World::new(9, OFF, ALL);
        w.m.set_rules(5000, 10_000);
        w.combat(0, true);
        for i in 1..=12 {
            w.hit(i * 1000, 1, SIEGE, 500, 0);
        }
        w.step(Step::Tick(21_000));
        assert_eq!(w.all()["state"], "fight");
        w.step(Step::Tick(23_000));
        assert_eq!(w.all()["state"], "last");
    }

    /// Another game client took over: its squad, not the old one's.
    #[test]
    fn clear_forgets_the_old_game_run() {
        let mut w = World::new(9, OFF, ALL);
        w.combat(0, true);
        w.hit(1000, 1, SIEGE, 500, 0);
        let g = w.m.generation();
        w.m.clear();
        assert!(w.m.value().is_none());
        assert_ne!(w.m.generation(), g);
        let mut other = World::new(9, OFF, Want::default());
        other.push(0, Event::AgentRemove { id: 6 });
        w.m.sync(OFF, &other.p, &other.stats);
        let v = w.all();
        assert_eq!(v["players"].as_array().unwrap().len(), 5, "still wanted, forked afresh");
        assert_eq!(row(&v, "Char 1")["damage"], 0);
    }

    #[test]
    fn at_most_two_and_both_by_name() {
        let both = Want {
            players: true,
            all: true,
        };
        let some = Counting {
            wvw_gadgets: true,
            wvw_npcs: false,
        };
        let mut w = World::new(9, some, both);
        let v = w.m.value().unwrap();
        assert_eq!(v.as_object().unwrap().len(), 2);
        w.combat(0, true);
        w.hit(1000, 1, GUARD, 500, 0);
        let v = w.m.value().unwrap();
        assert_eq!(row(&v["all"], "Char 1")["damage"], 500);
        assert_eq!(row(&v["players"], "Char 1")["damage"], 0);
        assert_eq!(w.stats.state(), LiveState::Fight);
    }

    /// Write the feed as core does, and read it back; `None` when no write was due.
    fn feed(w: &mut World, out: &mut LiveWriter, meters: bool, at: Instant) -> Option<Value> {
        let extras = Extras {
            around: &Around::new(),
            squad: &Squad::new(),
            logs: &SavedLogs::new(),
            positions: &Positions::new(),
            wvw: &WvwFeed::new(),
            log_dir: None,
        };
        let m = meters.then_some(&mut w.m);
        write_feed(out, &mut w.stats, &extras, None, m, &w.p, at, 7, false)
            .unwrap()
            .then(|| serde_json::from_slice(&std::fs::read(out.path()).unwrap()).unwrap())
    }

    fn writer(name: &str) -> LiveWriter {
        let dir = std::env::temp_dir().join(format!("axidps-meters-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        LiveWriter::new(dir.join(name))
    }

    #[test]
    fn extra_meters_only_add_their_own_key_to_the_feed() {
        let mut with = World::new(9, OFF, ALL);
        let mut without = World::new(9, OFF, Want::default());
        for w in [&mut with, &mut without] {
            w.combat(0, true);
            w.hit(1000, 1, ENEMY, 5000, 0);
            w.hit(2000, 1, SIEGE, 500, 0);
        }
        let now = Instant::now();
        let mut a = feed(&mut with, &mut writer("with.json"), true, now).unwrap();
        let b = feed(&mut without, &mut writer("without.json"), true, now).unwrap();
        assert!(b.get("meters").is_none());
        let m = a.as_object_mut().unwrap().remove("meters").unwrap();
        assert_eq!(row(&m["all"], "Char 1")["damage"], 5500);
        assert_eq!(row(&a, "Char 1")["damage"], 5000);
        assert_eq!(a, b);
    }

    #[test]
    fn a_meter_change_makes_the_feed_due() {
        let mut w = World::new(9, OFF, ALL);
        let (mut out, now) = (writer("due.json"), Instant::now());
        feed(&mut w, &mut out, true, now).unwrap();
        let later = now + std::time::Duration::from_secs(5);
        assert!(feed(&mut w, &mut out, true, later).is_none(), "no change");
        w.m.set_want(Want::default());
        w.sync();
        let v = feed(&mut w, &mut out, true, later).expect("a dropped meter is a change");
        assert!(v.get("meters").is_none());
    }
}
