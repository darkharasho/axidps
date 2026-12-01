//! The "positions" feed: where your squad mates and the squad's ground markers are, for plugins
//! with both `squad` and `position`. Your own position and camera come to the page from the
//! DLL directly (MumbleLink, through the overlay's shared file), not from here.
//!
//! Only squad and party members are ever listed: no other player's position is kept, whatever
//! the feed is for. Kept only while the overlay asks for it (ui.json `position_feed`), since
//! positions change many times a second.
//!
//! Positions are in MumbleLink's metres and axes (x east, y up, z north), like the page's own
//! pose: game units (inches) are `(x, y, z) = (m.x, m.z, -m.y) * 39.3701`.

use std::collections::BTreeMap;

use axidps_protocol::v2::{AgentKind, Event, MotionKind};
use serde_json::{json, Value};

use crate::processor::Processor;
use crate::replay::Step;

const UNITS_PER_METRE: f32 = 39.3701;

/// Game units to Mumble metres and axes.
pub fn to_metres(xyz: [f32; 3]) -> [f32; 3] {
    let k = UNITS_PER_METRE;
    [xyz[0] / k, -xyz[2] / k, xyz[1] / k]
}

fn f(bits: [u32; 3]) -> [f32; 3] {
    bits.map(f32::from_bits)
}

/// Rounded to the centimetre, so a feed write doesn't carry float noise.
fn round(v: [f32; 3]) -> Value {
    // `+ 0.0` turns -0.0 into 0.0.
    json!(v.map(|x| (f64::from(x) * 100.0).round() / 100.0 + 0.0))
}

#[derive(Debug, Default)]
pub struct Positions {
    on: bool,
    /// Last position per squad member's agent id, game units.
    at: BTreeMap<u32, [f32; 3]>,
    /// The `(map_id, shard)` of the last `Map` (the DLL re-sends the same one every 10 s).
    map: Option<(u32, u32)>,
    generation: u64,
}

impl Positions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// On while a plugin that may read squad positions runs (ui.json `position_feed`).
    pub fn set_on(&mut self, on: bool) {
        if on != self.on {
            self.on = on;
            self.at.clear();
            self.generation += 1;
        }
    }

    pub fn clear(&mut self) {
        self.at.clear();
        self.generation += 1;
    }

    /// Call after `replay::apply(p, step)`.
    pub fn after_step(&mut self, p: &Processor, step: &Step) {
        if !self.on {
            return;
        }
        let (Step::Prime(_, ev) | Step::Push(_, ev)) = step else {
            return;
        };
        let reg = p.registry();
        match *ev {
            Event::Motion {
                id,
                kind: MotionKind::Position,
                xyz,
            } => {
                let squad = reg
                    .agent(id)
                    .is_some_and(|a| a.kind == AgentKind::Player && reg.is_squad(id));
                if squad {
                    self.at.insert(id, f(xyz));
                    self.generation += 1;
                } else if self.at.remove(&id).is_some() {
                    // Left the squad.
                    self.generation += 1;
                }
            }
            Event::AgentRemove { id } if self.at.remove(&id).is_some() => self.generation += 1,
            // Only a different map: movement is sent on change, so a re-sent map clearing
            // positions would drop every squad mate standing still.
            Event::Map { map_id, shard, .. } => {
                if self.map.replace((map_id, shard)) != Some((map_id, shard)) {
                    self.clear();
                }
            }
            Event::SquadMarker { .. } => self.generation += 1,
            _ => {}
        }
    }

    /// The `positions` object: `{squad: [{account, pos}], markers: [{slot, pos}]}`, or `null`
    /// while off.
    pub fn value(&self, p: &Processor) -> Value {
        if !self.on {
            return Value::Null;
        }
        let reg = p.registry();
        let squad: Vec<Value> = self
            .at
            .iter()
            .filter_map(|(&id, &xyz)| {
                let a = reg.agent(id)?;
                // Checked again: membership can change after the last position.
                (reg.is_live(id) && reg.is_squad(id) && !a.account.is_empty()).then(|| {
                    json!({
                        "account": a.account,
                        "me": reg.pov() == Some(id),
                        "pos": round(to_metres(xyz)),
                    })
                })
            })
            .collect();
        let markers: Vec<Value> = p
            .squad_markers()
            .slots
            .iter()
            .flatten()
            .enumerate()
            .filter_map(|(slot, &bits)| {
                let xyz = f(bits);
                xyz.iter()
                    .all(|v| v.is_finite())
                    .then(|| json!({"slot": slot, "pos": round(to_metres(xyz))}))
            })
            .collect();
        json!({"squad": squad, "markers": markers})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::tests::{add, name_events};
    use crate::rules::WvwRules;
    use axidps_protocol::v2::NameField;

    fn processor() -> Processor {
        Processor::new(WvwRules {
            min_squad: 1,
            min_duration_ms: 0,
            ..WvwRules::default()
        })
    }

    fn push(p: &mut Processor, s: &mut Positions, ev: Event) {
        let step = Step::Push(0, ev);
        crate::replay::apply(p, &step);
        s.after_step(p, &step);
    }

    fn motion(id: u32, xyz: [f32; 3]) -> Event {
        Event::Motion {
            id,
            kind: MotionKind::Position,
            xyz: xyz.map(f32::to_bits),
        }
    }

    fn world() -> (Processor, Positions) {
        let (mut p, mut s) = (processor(), Positions::new());
        s.set_on(true);
        for (id, g) in [(1, 1), (4, 2), (7, 0)] {
            push(&mut p, &mut s, add(id, g));
            for e in name_events(id, NameField::Account, &format!(":Alpha.{id:04}")) {
                push(&mut p, &mut s, e);
            }
        }
        push(&mut p, &mut s, Event::Pov { id: 1 });
        (p, s)
    }

    #[test]
    fn converts_game_units_to_mumble_metres() {
        let k = UNITS_PER_METRE;
        // 10 m east, 2 m up, 30 m north.
        let m = to_metres([10.0 * k, 30.0 * k, -2.0 * k]);
        assert!((m[0] - 10.0).abs() < 1e-4 && (m[1] - 2.0).abs() < 1e-4 && (m[2] - 30.0).abs() < 1e-4);
    }

    #[test]
    fn squad_positions_only_never_anyone_else() {
        let (mut p, mut s) = world();
        let k = UNITS_PER_METRE;
        push(&mut p, &mut s, motion(4, [k, 2.0 * k, -3.0 * k]));
        push(&mut p, &mut s, motion(7, [k, k, k])); // not squad
        push(&mut p, &mut s, motion(99, [k, k, k])); // unknown
        let v = s.value(&p);
        let squad = v["squad"].as_array().unwrap();
        assert_eq!(squad.len(), 1);
        assert_eq!(squad[0]["account"], ":Alpha.0004");
        assert_eq!(squad[0]["pos"], json!([1.0, 3.0, 2.0]));
        assert!(!s.at.contains_key(&7), "never kept");
        push(&mut p, &mut s, Event::AgentRemove { id: 4 });
        assert!(s.value(&p)["squad"].as_array().unwrap().is_empty());
    }

    #[test]
    fn a_re_sent_map_keeps_positions_and_a_new_one_drops_them() {
        let (mut p, mut s) = world();
        let map = |map_id| Event::Map {
            map_id,
            map_type: 9,
            shard: 1,
            gw2_build: 0,
        };
        push(&mut p, &mut s, map(38));
        push(&mut p, &mut s, motion(4, [1.0, 1.0, 1.0]));
        // The DLL re-sends the same map every 10 s; a squad mate standing still stays.
        push(&mut p, &mut s, map(38));
        assert_eq!(s.at.len(), 1);
        push(&mut p, &mut s, map(95));
        assert!(s.at.is_empty());
    }

    #[test]
    fn off_keeps_nothing() {
        let (mut p, mut s) = world();
        s.set_on(false);
        push(&mut p, &mut s, motion(4, [1.0, 1.0, 1.0]));
        assert!(s.at.is_empty());
        assert_eq!(s.value(&p), Value::Null);
    }

    #[test]
    fn markers_in_metres_and_empty_slots_left_out() {
        let (mut p, mut s) = world();
        let k = UNITS_PER_METRE;
        push(
            &mut p,
            &mut s,
            Event::SquadMarker {
                slot: 2,
                x: (5.0 * k).to_bits(),
                y: 0f32.to_bits(),
                z: 0f32.to_bits(),
            },
        );
        let v = s.value(&p);
        assert_eq!(v["markers"], json!([{"slot": 2, "pos": [5.0, 0.0, 0.0]}]));
    }
}
