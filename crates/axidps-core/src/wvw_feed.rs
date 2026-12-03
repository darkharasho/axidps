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

use std::collections::BTreeMap;

use axidps_protocol::v2::Event;
use serde_json::{Value, json};

use crate::processor::Processor;
use crate::replay::Step;

/// Owner messages this soon after entering a map are the map's state, not flips.
const SYNC_MS: u64 = 15_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Entry {
    /// From the progress messages; 0 until one named it.
    map: u32,
    id: u32,
    /// Owner team id, 0 = not known yet.
    owner: u32,
    progress: Option<u32>,
    flipped_at: Option<u64>,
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
        let (live, ev) = match step {
            Step::Push(_, ev) => (true, ev),
            Step::Prime(_, ev) => (false, ev),
            _ => return,
        };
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
                let before = *e;
                match op {
                    0 => {
                        if map_id != 0 {
                            e.map = map_id;
                        }
                        if objective_id != 0 {
                            e.id = objective_id;
                        }
                        e.progress = Some(value);
                    }
                    1 => {
                        let known = e.owner != 0
                            || (self.entered_at != 0
                                && unix_ms.saturating_sub(self.entered_at) > SYNC_MS);
                        if live && known && value != e.owner {
                            e.flipped_at = Some(unix_ms);
                        }
                        if map_id != 0 && e.map == 0 {
                            e.map = map_id;
                        }
                        if objective_id != 0 && e.id == 0 {
                            e.id = objective_id;
                        }
                        e.owner = value;
                    }
                    _ => {}
                }
                if *e != before {
                    self.generation += 1;
                }
            }
            Event::WvwTeam { .. } | Event::WvwWorld { .. } => self.generation += 1,
            _ => {}
        }
    }

    /// The `wvw` object: `{map, you, worlds, objectives: [{id, owner, team, progress,
    /// flipped_at}]}`, where `id` is the GW2 API's (`"<map>-<objective>"`, as in
    /// `/v2/wvw/objectives`), `owner` the colour (`"red"`, `"blue"`, `"green"`, or null when not
    /// known) and `team` the owner's team id. `you` is `{team, colour, world}` for your own team
    /// (null before the game named it; colour and world null until known), `worlds` the world id
    /// per colour (`{red, blue, green}`, each null until known). `null` off WvW maps or before a
    /// map.
    pub fn value(&self, p: &Processor) -> Value {
        let Some(map) = self.map else {
            return Value::Null;
        };
        let crate::wvw::Teams { teams, worlds } = p.wvw_teams();
        let slot = |team: u32| teams.iter().position(|&t| t != 0 && t == team);
        let world = |i: usize| (worlds[i] != 0).then_some(worlds[i]);
        let objectives: Vec<Value> = self
            .entries
            .values()
            .filter(|e| e.map == map && e.id != 0)
            .map(|e| {
                json!({
                    "id": format!("{}-{}", e.map, e.id),
                    "owner": slot(e.owner).map(|i| COLOURS[i]),
                    "team": (e.owner != 0).then_some(e.owner),
                    "progress": e.progress,
                    "flipped_at": e.flipped_at,
                })
            })
            .collect();
        if objectives.is_empty() && !crate::fight_name::is_wvw_map(map) {
            return Value::Null;
        }
        let you = own_team(p).map(|team| {
            let i = slot(team);
            json!({
                "team": team,
                "colour": i.map(|i| COLOURS[i]),
                "world": i.and_then(world),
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
        push(&mut p, &mut f, Event::WvwTeam { team: 708, colour: 1 }, 0);
        push(&mut p, &mut f, Event::WvwTeam { team: 2780, colour: 3 }, 0);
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
        assert!(v["objectives"][0]["owner"].is_null(), "team 9 has no colour yet");
    }

    #[test]
    fn primed_events_are_never_flips_and_a_new_map_starts_over() {
        let (mut p, mut f) = (processor(), WvwFeed::new());
        for (ev, t) in [(map(38), 0), (obj(0, 1, 38, 16, 0), 0), (obj(1, 1, 38, 16, 708), 0)] {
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
        assert_eq!(v["worlds"], json!({"red": null, "blue": null, "green": null}));

        // Your own team comes first, its colour later.
        let g = f.generation();
        push(&mut p, &mut f, Event::Pov { id: 10 }, 1_100);
        push(&mut p, &mut f, Event::Team { id: 10, team: 2780 }, 1_100);
        assert!(f.generation() > g, "your team changed");
        assert_eq!(
            f.value(&p)["you"],
            json!({"team": 2780, "colour": null, "world": null})
        );

        push(&mut p, &mut f, Event::WvwTeam { team: 708, colour: 1 }, 1_200);
        push(&mut p, &mut f, Event::WvwTeam { team: 2780, colour: 3 }, 1_200);
        let g = f.generation();
        for (colour, world) in [(1, 11005), (2, 11001), (3, 11006)] {
            push(&mut p, &mut f, Event::WvwWorld { colour, world }, 1_300);
        }
        assert!(f.generation() > g, "worlds changed");
        let v = f.value(&p);
        assert_eq!(
            v["you"],
            json!({"team": 2780, "colour": "green", "world": 11006})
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

    #[test]
    fn the_matchup_is_null_off_wvw() {
        let (mut p, mut f) = (processor(), WvwFeed::new());
        push(&mut p, &mut f, Event::Pov { id: 10 }, 0);
        push(&mut p, &mut f, Event::Team { id: 10, team: 2780 }, 0);
        push(&mut p, &mut f, Event::WvwTeam { team: 2780, colour: 3 }, 0);
        push(&mut p, &mut f, map(15), 1_000);
        assert!(f.value(&p).is_null());
    }
}
