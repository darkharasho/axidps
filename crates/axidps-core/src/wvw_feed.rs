//! The "wvw" feed: who owns each WvW objective on your map, and when it flipped, for plugins
//! with the `wvw` permission.
//!
//! The data is the game's own objective messages (EVTC sc 75, `Event::WvwObjective`), read as
//! they arrive, so a flip shows here at once (the GW2 API lags by tens of seconds). Nothing here
//! is more than the world map already shows every player.
//!
//! An objective is listed once a message named it on the current map; the list starts over on a
//! map change. `flipped_at` (Unix ms) is set only for a flip seen live: an owner change of an
//! objective whose owner was already known, or a first owner message more than `SYNC_MS` after
//! entering the map (the messages right after a map load are the game catching up, not flips).
//!
//! It also names the matchup as the game's WvW panel shows it: your own team with its colour and
//! world, and each colour's world (the GW2 API's 11001.. ids), so a plugin needs no API key for
//! it. Nothing about other players: only your own team, never the deeper `enemies` feed's rows.
//!
//! Your own side, as the game's own UI shows it to you: the supply you carry
//! (`Event::WvwSupply`), and for the objectives your team owns, the upgrades slotted in them
//! (guild tactics and improvements) with each slot's cooldown (`Event::WvwSlot`). Other teams'
//! objectives list their slotted upgrades too (public in the GW2 API's matches), never their
//! cooldowns; the overlay passes those on only to plugins with the `enemies` permission.
//!
//! The DLL sends every objective's state again with its re-push (owner op 2, progress op 3,
//! slotted op 5), so an app that attached after the map load still gets every objective.

use std::collections::BTreeMap;

use axidps_protocol::v2::Event;
use serde_json::{Value, json};

use crate::processor::Processor;
use crate::replay::Step;

/// Owner messages this soon after entering a map are the map's state, not flips.
const SYNC_MS: u64 = 15_000;

/// A recharge sent again within this of the end already known changes nothing (the DLL rounds
/// what is left up to whole seconds).
const READY_SLACK_MS: u64 = 2_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Slot {
    /// Something is slotted.
    filled: bool,
    /// Its GW2 API upgrade id, 0 = not known.
    upgrade: u32,
    /// When its cooldown ends, on the event clock (ring ms); `None` = ready.
    ready_t: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Entry {
    /// From the progress messages; 0 until one named it.
    map: u32,
    id: u32,
    /// Owner team id, 0 = not known yet.
    owner: u32,
    progress: Option<u32>,
    flipped_at: Option<u64>,
    /// Upgrade slots by slot number, whoever owns the objective.
    slots: BTreeMap<u8, Slot>,
    /// What is slotted is known: a slot or "every slot emptied" message came, or a flip
    /// emptied it.
    known: bool,
}

#[derive(Debug, Default)]
pub struct WvwFeed {
    /// By claimable GUID.
    entries: BTreeMap<[u8; 16], Entry>,
    /// The current map, and when (Unix ms) it was entered (0 = before the live events).
    map: Option<u32>,
    entered_at: u64,
    /// Your own team id when last seen, so a change bumps the generation.
    you: Option<u32>,
    /// The supply you carry, from the last `WvwSupply`.
    supply: Option<u8>,
    /// Any `WvwSlot` seen: the DLL sends them (an older one never does, and then `tactics`
    /// stays out of the feed rather than claiming nothing is slotted).
    slots_seen: bool,
    /// The event clock (ring ms) and Unix ms at the last live step, to turn a cooldown's end
    /// into Unix ms.
    clock: Option<(u64, u64)>,
    generation: u64,
}

impl WvwFeed {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.map = None;
        self.generation += 1;
    }

    /// Call after `replay::apply(p, step)`; `unix_ms` is now. Events replayed at start
    /// (`Prime`) fill in owners but never count as flips.
    pub fn after_step(&mut self, p: &Processor, step: &Step, unix_ms: u64) {
        let you = own_team(p);
        if you != self.you {
            self.you = you;
            self.generation += 1;
        }
        let (live, t, ev) = match *step {
            Step::Push(t, ref ev) => (true, t, ev),
            Step::Prime(t, ref ev) => (false, t, ev),
            Step::Tick(t) => {
                self.clock = Some((t, unix_ms));
                self.expire(t);
                return;
            }
            _ => return,
        };
        if live {
            self.clock = Some((t, unix_ms));
            self.expire(t);
        }
        match *ev {
            Event::Map { map_id, .. } => {
                // The DLL re-sends the same map every 10 s: only a different one starts over.
                if self.map != Some(map_id) {
                    self.entries.clear();
                    self.map = Some(map_id);
                    self.entered_at = if live { unix_ms } else { 0 };
                    self.generation += 1;
                }
            }
            Event::WvwObjective {
                op,
                guid,
                map_id,
                objective_id,
                value,
                ..
            } => {
                let e = self.entries.entry(guid).or_default();
                let before = e.clone();
                match op {
                    // 3: progress sent again with the DLL's re-push.
                    0 | 3 => {
                        if map_id != 0 {
                            e.map = map_id;
                        }
                        if objective_id != 0 {
                            e.id = objective_id;
                        }
                        e.progress = Some(value);
                    }
                    // 2: the owner sent again with the re-push, never a flip.
                    1 | 2 => {
                        let known = e.owner != 0
                            || (self.entered_at != 0
                                && unix_ms.saturating_sub(self.entered_at) > SYNC_MS);
                        if live && op == 1 && known && value != e.owner {
                            e.flipped_at = Some(unix_ms);
                        }
                        if map_id != 0 && e.map == 0 {
                            e.map = map_id;
                        }
                        if objective_id != 0 && e.id == 0 {
                            e.id = objective_id;
                        }
                        // A new owner starts with nothing slotted.
                        if e.owner != 0 && value != e.owner {
                            e.slots.clear();
                            e.known = true;
                        }
                        e.owner = value;
                    }
                    _ => {}
                }
                if *e != before {
                    self.generation += 1;
                }
            }
            Event::WvwSlot {
                op,
                guid,
                map_id,
                objective_id,
                slot,
                value,
                ..
            } => {
                if !self.slots_seen {
                    self.slots_seen = true;
                    self.generation += 1;
                }
                if op == 4 {
                    if self.entries.remove(&guid).is_some() {
                        self.generation += 1;
                    }
                    return;
                }
                let e = self.entries.entry(guid).or_default();
                let before = e.clone();
                if map_id != 0 && e.map == 0 {
                    e.map = map_id;
                }
                if objective_id != 0 && e.id == 0 {
                    e.id = objective_id;
                }
                match op {
                    // 5: by GW2 API id. 0: by the game's content id (an older DLL, or the API id
                    // was not found), named only when it is one of the known ones.
                    0 | 5 => {
                        e.known = true;
                        let s = e.slots.entry(slot).or_default();
                        s.filled = value != 0;
                        s.upgrade = if op == 5 { value } else { api_upgrade(value) };
                    }
                    1 => {
                        let s = e.slots.entry(slot).or_default();
                        let ready = (value != 0).then(|| t.saturating_add(u64::from(value) * 1000));
                        let same = matches!((s.ready_t, ready), (Some(a), Some(b)) if a.abs_diff(b) <= READY_SLACK_MS);
                        if !same {
                            s.ready_t = ready;
                        }
                    }
                    2 => e.slots.values_mut().for_each(|s| s.ready_t = None),
                    3 => {
                        e.known = true;
                        e.slots.values_mut().for_each(|s| {
                            *s = Slot {
                                ready_t: s.ready_t,
                                ..Slot::default()
                            }
                        });
                    }
                    _ => {}
                }
                e.slots.retain(|_, s| s.filled || s.ready_t.is_some());
                if *e != before {
                    self.generation += 1;
                }
            }
            Event::WvwSupply { supply } if self.supply != Some(supply) => {
                self.supply = Some(supply);
                self.generation += 1;
            }
            Event::WvwTeam { .. } | Event::WvwWorld { .. } => self.generation += 1,
            _ => {}
        }
    }

    /// Cooldowns that ended by event time `t` are ready now.
    fn expire(&mut self, t: u64) {
        let mut changed = false;
        for e in self.entries.values_mut() {
            for s in e.slots.values_mut() {
                if s.ready_t.is_some_and(|r| r <= t) {
                    s.ready_t = None;
                    changed = true;
                }
            }
            e.slots.retain(|_, s| s.filled || s.ready_t.is_some());
        }
        if changed {
            self.generation += 1;
        }
    }

    /// The `wvw` object: `{map, you, worlds, objectives: [{id, owner, team, progress,
    /// flipped_at, tactics?}]}`, where `id` is the GW2 API's (`"<map>-<objective>"`, as in
    /// `/v2/wvw/objectives`), `owner` the colour (`"red"`, `"blue"`, `"green"`, or null when not
    /// known) and `team` the owner's team id. `you` is `{team, colour, world, supply}` for your
    /// own team (null before the game named it; colour, world and supply null until known),
    /// `worlds` the world id per colour (`{red, blue, green}`, each null until known). `tactics`
    /// is there once your own team is known and the DLL has sent any slot data, on objectives
    /// with an owner: null while what is slotted there is not known yet, else `[{slot, kind,
    /// upgrade, ready_at}]` by slot (`[]` = nothing slotted). `kind` is `"tactic"` (slots 0, 3,
    /// 6) or `"improvement"` (15, 18, 21), as seen in game (null for any other slot); `upgrade`
    /// the GW2 API upgrade id (`/v2/guild/upgrades`; null when something is slotted but its id
    /// is not known, or the slot is only cooling down); `ready_at` Unix ms when its cooldown
    /// ends (null = ready). On other teams' objectives only slots with something in them, and no
    /// `ready_at`: their cooldowns never leave core. `null` off WvW maps or before a map.
    pub fn value(&self, p: &Processor) -> Value {
        let Some(map) = self.map else {
            return Value::Null;
        };
        let crate::wvw::Teams { teams, worlds } = p.wvw_teams();
        let slot = |team: u32| teams.iter().position(|&t| t != 0 && t == team);
        let world = |i: usize| (worlds[i] != 0).then_some(worlds[i]);
        let mine = own_team(p);
        let unix = |t: u64| self.clock.map(|(ct, cu)| (cu + t).saturating_sub(ct));
        let objectives: Vec<Value> = self
            .entries
            .values()
            .filter(|e| e.map == map && e.id != 0)
            .map(|e| {
                let mut o = json!({
                    "id": format!("{}-{}", e.map, e.id),
                    "owner": slot(e.owner).map(|i| COLOURS[i]),
                    "team": (e.owner != 0).then_some(e.owner),
                    "progress": e.progress,
                    "flipped_at": e.flipped_at,
                });
                // Other teams' objectives: what is slotted, never their cooldowns.
                if let Some(me) = mine.filter(|_| self.slots_seen && e.owner != 0) {
                    let own = me == e.owner;
                    o["tactics"] = if e.known {
                        e.slots
                            .iter()
                            .filter(|(_, s)| own || s.filled)
                            .map(|(&n, s)| {
                                let mut t = json!({
                                    "slot": n,
                                    "kind": slot_kind(n),
                                    "upgrade": (s.filled && s.upgrade != 0).then_some(s.upgrade),
                                });
                                if own {
                                    t["ready_at"] = json!(s.ready_t.and_then(unix));
                                }
                                t
                            })
                            .collect()
                    } else {
                        Value::Null
                    };
                }
                o
            })
            .collect();
        if objectives.is_empty() && !crate::fight_name::is_wvw_map(map) {
            return Value::Null;
        }
        let you = mine.map(|team| {
            let i = slot(team);
            json!({
                "team": team,
                "colour": i.map(|i| COLOURS[i]),
                "world": i.and_then(world),
                "supply": self.supply,
            })
        });
        json!({
            "map": map,
            "you": you,
            "worlds": {"red": world(0), "blue": world(1), "green": world(2)},
            "objectives": objectives,
        })
    }
}

const COLOURS: [&str; 3] = ["red", "blue", "green"];

/// What a slot holds, by its number, as seen in game: 0, 3 and 6 guild tactics, 15, 18 and 21
/// improvements.
fn slot_kind(slot: u8) -> Option<&'static str> {
    match slot {
        0 | 3 | 6 => Some("tactic"),
        15 | 18 | 21 => Some("improvement"),
        _ => None,
    }
}

/// The GW2 API upgrade id of a game content id (`WvwSlot` op 0, which DLLs before op 5 sent for
/// every slot), for the upgrades seen in game; 0 for any other.
fn api_upgrade(content: u32) -> u32 {
    const KNOWN: [(u32, u32); 16] = [
        (74, 147),   // Iron Guards
        (177, 178),  // Emergency Waypoint
        (315, 222),  // Dune Roller
        (548, 306),  // Sabotage Depot
        (642, 329),  // Hardened Siege
        (694, 345),  // Centaur Banner
        (738, 365),  // Packed Dolyaks
        (806, 383),  // Invulnerable Dolyaks
        (821, 389),  // Hardened Gates
        (906, 418),  // Presence of the Keep
        (1124, 483), // Minor Supply Drop
        (1225, 513), // Siege Dampener
        (1362, 559), // Healing Mist
        (1377, 562), // Speedy Dolyaks
        (1437, 583), // Watchtower
        (1459, 590), // Dragon Banner
    ];
    KNOWN
        .iter()
        .find(|&&(c, _)| c == content)
        .map_or(0, |&(_, api)| api)
}

/// Your own WvW team id (the POV's team), when the game has said.
fn own_team(p: &Processor) -> Option<u32> {
    let reg = p.registry();
    reg.pov()
        .and_then(|id| reg.agent(id))
        .and_then(|a| a.team)
        .filter(|&t| t != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::WvwRules;

    fn processor() -> Processor {
        Processor::new(WvwRules::default())
    }

    fn obj(op: u8, g: u8, map_id: u32, objective_id: u32, value: u32) -> Event {
        Event::WvwObjective {
            op,
            guid: [g; 16],
            map_id,
            objective_id,
            objective_type: 4,
            value,
        }
    }

    fn map(map_id: u32) -> Event {
        Event::Map {
            map_id,
            map_type: 0,
            shard: 1,
            gw2_build: 0,
        }
    }

    fn push(p: &mut Processor, f: &mut WvwFeed, ev: Event, unix_ms: u64) {
        let step = Step::Push(0, ev);
        crate::replay::apply(p, &step);
        f.after_step(p, &step, unix_ms);
    }

    #[test]
    fn flips_seen_live_are_stamped() {
        let (mut p, mut f) = (processor(), WvwFeed::new());
        push(
            &mut p,
            &mut f,
            Event::WvwTeam {
                team: 708,
                colour: 1,
            },
            0,
        );
        push(
            &mut p,
            &mut f,
            Event::WvwTeam {
                team: 2780,
                colour: 3,
            },
            0,
        );
        push(&mut p, &mut f, map(38), 1_000);
        // The map's state right after loading: no flip.
        push(&mut p, &mut f, obj(0, 1, 38, 16, 70), 1_100);
        push(&mut p, &mut f, obj(1, 1, 38, 16, 708), 1_200);
        let v = f.value(&p);
        assert_eq!(v["map"], 38);
        assert_eq!(v["objectives"][0]["id"], "38-16");
        assert_eq!(v["objectives"][0]["owner"], "red");
        assert_eq!(v["objectives"][0]["team"], 708);
        assert_eq!(v["objectives"][0]["progress"], 70);
        assert!(v["objectives"][0]["flipped_at"].is_null());
        // Green takes it.
        let g = f.generation();
        push(&mut p, &mut f, obj(1, 1, 38, 16, 2780), 60_000);
        assert!(f.generation() > g);
        let v = f.value(&p);
        assert_eq!(v["objectives"][0]["owner"], "green");
        assert_eq!(v["objectives"][0]["flipped_at"], 60_000);
        // The same owner again changes nothing.
        let g = f.generation();
        push(&mut p, &mut f, obj(1, 1, 38, 16, 2780), 61_000);
        assert_eq!(f.generation(), g);
        assert_eq!(f.value(&p)["objectives"][0]["flipped_at"], 60_000);
    }

    #[test]
    fn first_owner_after_the_sync_is_a_flip() {
        let (mut p, mut f) = (processor(), WvwFeed::new());
        push(&mut p, &mut f, map(95), 1_000);
        push(&mut p, &mut f, obj(0, 2, 95, 33, 0), 1_100);
        push(&mut p, &mut f, obj(1, 2, 95, 33, 9), 1_000 + SYNC_MS + 1);
        let v = f.value(&p);
        assert_eq!(v["objectives"][0]["flipped_at"], 1_000 + SYNC_MS + 1);
        assert!(
            v["objectives"][0]["owner"].is_null(),
            "team 9 has no colour yet"
        );
    }

    #[test]
    fn primed_events_are_never_flips_and_a_new_map_starts_over() {
        let (mut p, mut f) = (processor(), WvwFeed::new());
        for (ev, t) in [
            (map(38), 0),
            (obj(0, 1, 38, 16, 0), 0),
            (obj(1, 1, 38, 16, 708), 0),
        ] {
            let step = Step::Prime(0, ev);
            crate::replay::apply(&mut p, &step);
            f.after_step(&p, &step, 99_000 + t);
        }
        let step = Step::Prime(0, obj(1, 1, 38, 16, 2780));
        f.after_step(&p, &step, 200_000);
        assert!(f.value(&p)["objectives"][0]["flipped_at"].is_null());
        // The 10 s re-send of the same map keeps the list.
        push(&mut p, &mut f, map(38), 300_000);
        assert_eq!(f.value(&p)["objectives"].as_array().unwrap().len(), 1);
        push(&mut p, &mut f, map(95), 301_000);
        assert_eq!(f.value(&p)["objectives"].as_array().unwrap().len(), 0);
        push(&mut p, &mut f, map(15), 302_000);
        assert!(f.value(&p).is_null(), "off WvW");
    }

    #[test]
    fn the_matchup_shows_your_team_colour_and_world() {
        let (mut p, mut f) = (processor(), WvwFeed::new());
        push(&mut p, &mut f, map(38), 1_000);
        // Nothing known yet: the fields are there, all null.
        let v = f.value(&p);
        assert!(v["you"].is_null());
        assert_eq!(
            v["worlds"],
            json!({"red": null, "blue": null, "green": null})
        );

        // Your own team comes first, its colour later.
        let g = f.generation();
        push(&mut p, &mut f, Event::Pov { id: 10 }, 1_100);
        push(&mut p, &mut f, Event::Team { id: 10, team: 2780 }, 1_100);
        assert!(f.generation() > g, "your team changed");
        assert_eq!(
            f.value(&p)["you"],
            json!({"team": 2780, "colour": null, "world": null, "supply": null})
        );

        push(
            &mut p,
            &mut f,
            Event::WvwTeam {
                team: 708,
                colour: 1,
            },
            1_200,
        );
        push(
            &mut p,
            &mut f,
            Event::WvwTeam {
                team: 2780,
                colour: 3,
            },
            1_200,
        );
        let g = f.generation();
        for (colour, world) in [(1, 11005), (2, 11001), (3, 11006)] {
            push(&mut p, &mut f, Event::WvwWorld { colour, world }, 1_300);
        }
        assert!(f.generation() > g, "worlds changed");
        let v = f.value(&p);
        assert_eq!(
            v["you"],
            json!({"team": 2780, "colour": "green", "world": 11006, "supply": null})
        );
        assert_eq!(
            v["worlds"],
            json!({"red": 11005, "blue": 11001, "green": 11006})
        );

        // Other players' teams never show: only the POV's.
        push(&mut p, &mut f, Event::Team { id: 11, team: 708 }, 1_400);
        assert_eq!(f.value(&p)["you"]["team"], 2780);

        // A step that changes nothing leaves the generation alone.
        let g = f.generation();
        push(&mut p, &mut f, map(38), 1_500);
        assert_eq!(f.generation(), g);
    }

    fn slot(op: u8, g: u8, slot: u8, value: u32) -> Event {
        Event::WvwSlot {
            op,
            guid: [g; 16],
            map_id: 38,
            objective_id: u32::from(g) + 10,
            slot,
            value,
            extra: 0,
        }
    }

    /// `ev` at event time `t` (ring ms), with the Unix clock 1_000_000 ms ahead of it.
    fn at(p: &mut Processor, f: &mut WvwFeed, ev: Event, t: u64) {
        let step = Step::Push(t, ev);
        crate::replay::apply(p, &step);
        f.after_step(p, &step, t + 1_000_000);
    }

    fn tick(p: &Processor, f: &mut WvwFeed, t: u64) {
        f.after_step(p, &Step::Tick(t), t + 1_000_000);
    }

    /// You (agent 10) are on team 2780 (green); 708 is red. Objective 1 is yours, 2 is red's.
    fn matchup() -> (Processor, WvwFeed) {
        let (mut p, mut f) = (processor(), WvwFeed::new());
        at(&mut p, &mut f, Event::Pov { id: 10 }, 0);
        at(&mut p, &mut f, Event::Team { id: 10, team: 2780 }, 0);
        at(
            &mut p,
            &mut f,
            Event::WvwTeam {
                team: 708,
                colour: 1,
            },
            0,
        );
        at(
            &mut p,
            &mut f,
            Event::WvwTeam {
                team: 2780,
                colour: 3,
            },
            0,
        );
        at(&mut p, &mut f, map(38), 1_000);
        at(&mut p, &mut f, obj(1, 1, 38, 11, 2780), 1_100);
        at(&mut p, &mut f, obj(1, 2, 38, 12, 708), 1_100);
        (p, f)
    }

    fn find<'a>(v: &'a Value, id: &str) -> &'a Value {
        v["objectives"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["id"] == id)
            .unwrap()
    }

    #[test]
    fn tactics_by_api_id_and_enemy_upgrades_without_cooldowns() {
        let (mut p, mut f) = matchup();
        // The map's slots arrive for both teams.
        for ev in [
            slot(5, 1, 0, 329),
            slot(5, 1, 15, 583),
            slot(5, 2, 0, 178),
            slot(1, 2, 0, 600),
            slot(1, 2, 3, 600),
        ] {
            at(&mut p, &mut f, ev, 1_200);
        }
        let v = f.value(&p);
        assert_eq!(
            find(&v, "38-11")["tactics"],
            json!([
                {"slot": 0, "kind": "tactic", "upgrade": 329, "ready_at": null},
                {"slot": 15, "kind": "improvement", "upgrade": 583, "ready_at": null},
            ])
        );
        // Red's: what is slotted, never a cooldown (nor a slot only cooling down).
        assert_eq!(
            find(&v, "38-12")["tactics"],
            json!([{"slot": 0, "kind": "tactic", "upgrade": 178}])
        );

        // A tactic used: its cooldown ends 10 minutes on, in Unix ms.
        let g = f.generation();
        at(&mut p, &mut f, slot(1, 1, 15, 600), 5_000);
        assert!(f.generation() > g);
        let v = f.value(&p);
        assert_eq!(
            find(&v, "38-11")["tactics"][1]["ready_at"],
            5_000 + 600_000 + 1_000_000
        );
        // The re-push says the same, rounded to whole seconds: no change.
        let g = f.generation();
        at(&mut p, &mut f, slot(1, 1, 15, 571), 35_000);
        assert_eq!(f.generation(), g);

        // It is ready again once the time passes, with no message.
        tick(&p, &mut f, 600_000);
        assert!(!find(&f.value(&p), "38-11")["tactics"][1]["ready_at"].is_null());
        let g = f.generation();
        tick(&p, &mut f, 605_000);
        assert!(f.generation() > g, "the cooldown's end is a change");
        assert!(find(&f.value(&p), "38-11")["tactics"][1]["ready_at"].is_null());

        // The server says a cooldown ended (0), or all of them.
        at(&mut p, &mut f, slot(1, 1, 0, 300), 700_000);
        at(&mut p, &mut f, slot(1, 1, 15, 300), 700_000);
        at(&mut p, &mut f, slot(1, 1, 0, 0), 701_000);
        let v = f.value(&p);
        assert!(find(&v, "38-11")["tactics"][0]["ready_at"].is_null());
        assert!(!find(&v, "38-11")["tactics"][1]["ready_at"].is_null());
        at(&mut p, &mut f, slot(2, 1, 0, 0), 702_000);
        let v = f.value(&p);
        assert!(find(&v, "38-11")["tactics"][1]["ready_at"].is_null());

        // A slot emptied, then every slot.
        at(&mut p, &mut f, slot(5, 1, 0, 0), 703_000);
        assert_eq!(
            find(&f.value(&p), "38-11")["tactics"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        at(&mut p, &mut f, slot(3, 1, 0, 0), 704_000);
        assert_eq!(find(&f.value(&p), "38-11")["tactics"], json!([]));
    }

    #[test]
    fn unknown_until_the_game_says_then_empty() {
        let (mut p, mut f) = matchup();
        at(&mut p, &mut f, slot(5, 2, 0, 178), 1_200);
        let v = f.value(&p);
        assert!(find(&v, "38-11")["tactics"].is_null(), "not known yet");
        // A cooldown alone doesn't say what is slotted.
        at(&mut p, &mut f, slot(1, 1, 3, 90), 2_000);
        assert!(find(&f.value(&p), "38-11")["tactics"].is_null());
        at(&mut p, &mut f, slot(3, 1, 0, 0), 2_100);
        assert_eq!(
            find(&f.value(&p), "38-11")["tactics"],
            json!([{"slot": 3, "kind": "tactic", "upgrade": null, "ready_at": 2_000 + 90_000 + 1_000_000}])
        );
    }

    #[test]
    fn content_ids_from_an_older_dll_map_to_api_ids() {
        let (mut p, mut f) = matchup();
        at(&mut p, &mut f, slot(0, 1, 6, 177), 1_200);
        at(&mut p, &mut f, slot(0, 1, 9, 4242), 1_200);
        assert_eq!(
            find(&f.value(&p), "38-11")["tactics"],
            json!([
                {"slot": 6, "kind": "tactic", "upgrade": 178, "ready_at": null},
                {"slot": 9, "kind": null, "upgrade": null, "ready_at": null},
            ])
        );
    }

    #[test]
    fn resent_state_is_never_a_flip() {
        let (mut p, mut f) = matchup();
        // An objective the app never heard of, long after the map load: the DLL's re-push.
        at(&mut p, &mut f, obj(3, 3, 38, 17, 40), 90_000);
        at(&mut p, &mut f, obj(2, 3, 38, 17, 2780), 90_000);
        let v = f.value(&p);
        let o = find(&v, "38-17");
        assert_eq!(
            (o["team"].clone(), o["progress"].clone()),
            (json!(2780), json!(40))
        );
        assert!(o["flipped_at"].is_null());
        // Re-sent state changes nothing.
        let g = f.generation();
        at(&mut p, &mut f, obj(2, 3, 38, 17, 2780), 120_000);
        assert_eq!(f.generation(), g);
        // A different owner in the re-push (a flip missed): no stamp either.
        at(&mut p, &mut f, obj(2, 3, 38, 17, 708), 150_000);
        let v = f.value(&p);
        assert_eq!(find(&v, "38-17")["owner"], "red");
        assert!(find(&v, "38-17")["flipped_at"].is_null());
    }

    #[test]
    fn tactics_follow_ownership() {
        let (mut p, mut f) = matchup();
        // Red's objective has a tactic slotted and cooling down; you take it.
        at(&mut p, &mut f, slot(5, 2, 0, 178), 1_200);
        at(&mut p, &mut f, slot(1, 2, 0, 600), 1_300);
        at(&mut p, &mut f, obj(1, 2, 38, 12, 2780), 60_000);
        // Red's slots don't carry over to the new owner.
        assert_eq!(find(&f.value(&p), "38-12")["tactics"], json!([]));
        // Then red takes yours: it starts empty too.
        at(&mut p, &mut f, slot(5, 1, 0, 329), 61_000);
        at(&mut p, &mut f, obj(1, 1, 38, 11, 708), 62_000);
        assert_eq!(find(&f.value(&p), "38-11")["tactics"], json!([]));
        // Removed objectives leave the list.
        at(&mut p, &mut f, slot(4, 1, 0, 0), 63_000);
        assert!(
            f.value(&p)["objectives"]
                .as_array()
                .unwrap()
                .iter()
                .all(|o| o["id"] != "38-11")
        );
    }

    #[test]
    fn tactics_need_your_team_known() {
        let (mut p, mut f) = (processor(), WvwFeed::new());
        at(&mut p, &mut f, map(38), 1_000);
        at(&mut p, &mut f, obj(1, 1, 38, 11, 2780), 1_100);
        at(&mut p, &mut f, slot(5, 1, 0, 329), 1_200);
        assert!(find(&f.value(&p), "38-11").get("tactics").is_none());
        // Once the game names your team, they show.
        at(&mut p, &mut f, Event::Pov { id: 10 }, 1_300);
        at(&mut p, &mut f, Event::Team { id: 10, team: 2780 }, 1_300);
        assert_eq!(find(&f.value(&p), "38-11")["tactics"][0]["upgrade"], 329);
    }

    #[test]
    fn your_supply() {
        let (mut p, mut f) = matchup();
        assert!(f.value(&p)["you"]["supply"].is_null(), "not known yet");
        let g = f.generation();
        at(&mut p, &mut f, Event::WvwSupply { supply: 10 }, 2_000);
        assert!(f.generation() > g);
        assert_eq!(f.value(&p)["you"]["supply"], 10);
        // The DLL's re-push of the same number changes nothing.
        let g = f.generation();
        at(&mut p, &mut f, Event::WvwSupply { supply: 10 }, 32_000);
        assert_eq!(f.generation(), g);
        at(&mut p, &mut f, Event::WvwSupply { supply: 3 }, 33_000);
        assert_eq!(f.value(&p)["you"]["supply"], 3);
        // Off WvW the whole feed is null.
        at(&mut p, &mut f, map(15), 40_000);
        assert!(f.value(&p).is_null());
    }

    #[test]
    fn an_old_dll_leaves_the_new_fields_empty() {
        // No WvwSupply or WvwSlot events at all: supply null, no tactics field anywhere.
        let (p, f) = matchup();
        let v = f.value(&p);
        assert!(v["you"]["supply"].is_null());
        assert!(find(&v, "38-11").get("tactics").is_none());
    }

    #[test]
    fn primed_cooldowns_use_the_event_clock() {
        let (mut p, mut f) = matchup();
        at(&mut p, &mut f, slot(5, 1, 0, 178), 40_000);
        // Replayed at start: a cooldown sent at ring time 50_000 with 600 s left.
        let step = Step::Prime(50_000, slot(1, 1, 0, 600));
        crate::replay::apply(&mut p, &step);
        f.after_step(&p, &step, 9_999_999_999);
        tick(&p, &mut f, 60_000);
        assert_eq!(
            find(&f.value(&p), "38-11")["tactics"][0]["ready_at"],
            50_000 + 600_000 + 1_000_000
        );
    }

    #[test]
    fn the_matchup_is_null_off_wvw() {
        let (mut p, mut f) = (processor(), WvwFeed::new());
        push(&mut p, &mut f, Event::Pov { id: 10 }, 0);
        push(&mut p, &mut f, Event::Team { id: 10, team: 2780 }, 0);
        push(
            &mut p,
            &mut f,
            Event::WvwTeam {
                team: 2780,
                colour: 3,
            },
            0,
        );
        push(&mut p, &mut f, map(15), 1_000);
        assert!(f.value(&p).is_null());
    }
}
