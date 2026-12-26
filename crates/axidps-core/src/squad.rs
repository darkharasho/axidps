//! The "squad" feed: who is in your squad or party, at all times, not only in fights.
//!
//! One row per squad member core knows of: character and account names, profession, subgroup,
//! commander tag, and whether they are up, down or dead. Nothing here carries a position, and
//! nobody outside your squad or party is ever a row.

use std::collections::{BTreeMap, BTreeSet};

use axidps_protocol::v2::{AgentKind, AgentState, Event};
use serde_json::{Value, json};

use crate::names;
use crate::processor::Processor;
use crate::registry::{AgentInfo, Registry};
use crate::replay::Step;

/// A squad holds at most 50 players; anything past this is not a squad row.
const MAX_ROWS: usize = 100;

#[derive(Debug, Default)]
pub struct Squad {
    /// Agents wearing a commander tag now, by id.
    commanders: BTreeSet<u32>,
    /// Each member's squad role and ready answer by id (`SquadMember`; none from older DLLs).
    roles: BTreeMap<u32, (u8, bool)>,
    /// Whether a ready check runs (`ReadyCheck`); None until the DLL says (older DLLs never do).
    ready_check: Option<bool>,
    /// The `(map_id, shard)` of the last `Map`: the DLL re-sends the same one every 10 s, and
    /// only a different one makes tags and roles stale.
    map: Option<(u32, u32)>,
    /// `Processor::engaged` when last seen: the feed's `fight.active`.
    engaged: bool,
    generation: u64,
}

impl Squad {
    /// No members known and no tags seen.
    pub const EMPTY: Self = Self {
        commanders: BTreeSet::new(),
        roles: BTreeMap::new(),
        ready_check: None,
        map: None,
        engaged: false,
        generation: 0,
    };

    pub fn new() -> Self {
        Self::EMPTY
    }

    /// Bumped whenever [`Squad::value`] could differ.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// A new game run: forget everything.
    pub fn clear(&mut self) {
        self.commanders.clear();
        self.roles.clear();
        self.ready_check = None;
        self.map = None;
        self.generation += 1;
    }

    /// Call after `replay::apply(p, step)`.
    pub fn after_step(&mut self, p: &Processor, step: &Step) {
        if p.engaged() != self.engaged {
            self.engaged = !self.engaged;
            self.generation += 1;
        }
        let (Step::Prime(_, ev) | Step::Push(_, ev)) = step else {
            return;
        };
        match *ev {
            // The DLL sends a clear (tag 0), then each of the agent's markers: only the clear
            // takes a commander tag off, so another marker on the commander doesn't.
            Event::Tag { id, tag, commander } => {
                if commander && tag != 0 {
                    self.commanders.insert(id);
                } else if tag == 0 {
                    self.commanders.remove(&id);
                }
                self.generation += 1;
            }
            // Instance ids are per map: tags seen before belong to other agents now.
            Event::SquadMember { id, role, ready } => {
                if self.roles.insert(id, (role, ready)) != Some((role, ready)) {
                    self.generation += 1;
                }
            }
            Event::ReadyCheck { active } => {
                if self.ready_check.replace(active) != Some(active) {
                    self.generation += 1;
                }
            }
            Event::Map { map_id, shard, .. } => {
                if self.map.replace((map_id, shard)) != Some((map_id, shard)) {
                    self.commanders.clear();
                    self.roles.clear();
                }
                self.generation += 1;
            }
            Event::AgentAdd { .. }
            | Event::AgentRemove { .. }
            | Event::AgentName { .. }
            | Event::Team { .. }
            | Event::Pov { .. }
            | Event::SquadGroup { .. }
            | Event::State { .. } => self.generation += 1,
            _ => {}
        }
    }

    /// The squad's members: one per account, the live agent if there is one, else the latest.
    fn members(reg: &Registry) -> Vec<&AgentInfo> {
        let mut by_account: BTreeMap<&str, &AgentInfo> = BTreeMap::new();
        let mut out = Vec::new();
        for a in reg
            .agents()
            .filter(|a| a.kind == AgentKind::Player && reg.is_squad(a.id))
        {
            if a.account.is_empty() {
                // Only the POV can be squad without an account (before its name arrives).
                out.push(a);
                continue;
            }
            let e = by_account.entry(&a.account).or_insert(a);
            if !reg.is_live(e.id) && (reg.is_live(a.id) || a.id > e.id) {
                *e = a;
            }
        }
        out.extend(by_account.into_values());
        out
    }

    /// The `squad` object.
    pub fn value(&self, p: &Processor) -> Value {
        let reg = p.registry();
        let pov = reg.pov();
        let mut members = Self::members(reg);
        members.sort_by(|a, b| {
            (a.subgroup.unwrap_or(0), &a.character, &a.account, a.id).cmp(&(
                b.subgroup.unwrap_or(0),
                &b.character,
                &b.account,
                b.id,
            ))
        });
        let truncated = members.len() > MAX_ROWS;
        members.truncate(MAX_ROWS);
        let mut commander = Value::Null;
        let rows: Vec<Value> = members
            .iter()
            .map(|a| {
                let tagged = self.commanders.contains(&a.id) && reg.is_live(a.id);
                if tagged && commander.is_null() && !a.account.is_empty() {
                    commander = json!(a.account);
                }
                let state = match a.state {
                    Some(AgentState::Down) => "down",
                    Some(AgentState::Dead) => "dead",
                    _ => "up",
                };
                json!({
                    "name": a.character,
                    "account": a.account,
                    "prof": a.prof,
                    "elite": a.elite,
                    "spec": names::spec_name(a.prof, a.elite),
                    "group": a.subgroup.unwrap_or(0),
                    "me": pov == Some(a.id),
                    "commander": tagged,
                    "here": reg.is_live(a.id),
                    "state": state,
                    "role": self.roles.get(&a.id).and_then(|r| role_name(r.0)),
                    "ready": match (self.ready_check, self.roles.get(&a.id)) {
                        (Some(true), Some(r)) => json!(r.1),
                        _ => Value::Null,
                    },
                })
            })
            .collect();
        let mut v = json!({
            "members": rows,
            "commander": commander,
            "fight": {"active": p.engaged()},
            "ready_check": self.ready_check,
        });
        if truncated {
            v["truncated"] = json!(true);
        }
        v
    }
}

/// The squad feed's name for a game channel role (`SquadMember::role`), or None.
fn role_name(role: u8) -> Option<&'static str> {
    match role {
        5 => Some("commander"),
        2 => Some("lieutenant"),
        4 | 6 => Some("member"),
        3 | 7 => Some("invited"),
        1 => Some("applied"),
        _ => None,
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

    fn push(p: &mut Processor, s: &mut Squad, ev: Event) {
        let step = Step::Push(0, ev);
        crate::replay::apply(p, &step);
        s.after_step(p, &step);
    }

    fn named(p: &mut Processor, s: &mut Squad, id: u32, group: u8) {
        push(p, s, add(id, group));
        for e in name_events(id, NameField::Character, &format!("Char {id}")) {
            push(p, s, e);
        }
        for e in name_events(id, NameField::Account, &format!(":Alpha.{id:04}")) {
            push(p, s, e);
        }
    }

    fn world() -> (Processor, Squad) {
        let (mut p, mut s) = (processor(), Squad::new());
        named(&mut p, &mut s, 1, 2);
        named(&mut p, &mut s, 4, 1);
        // Not squad: no subgroup.
        named(&mut p, &mut s, 7, 0);
        push(&mut p, &mut s, Event::Pov { id: 1 });
        (p, s)
    }

    fn accounts(v: &Value) -> Vec<String> {
        v["members"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["account"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn lists_squad_members_only_by_group() {
        let (p, s) = world();
        let v = s.value(&p);
        assert_eq!(accounts(&v), [":Alpha.0004", ":Alpha.0001"]);
        let me = &v["members"][1];
        assert_eq!(me["me"], true);
        assert_eq!(me["name"], "Char 1");
        assert_eq!(me["group"], 2);
        assert_eq!(me["here"], true);
        assert_eq!(me["state"], "up");
        assert_eq!(me["commander"], false);
        assert_eq!(v["commander"], Value::Null);
        // Never a position.
        assert!(me.get("x").is_none() && me.get("pos").is_none());
    }

    /// The poll re-sends `AgentAdd` when someone moves subgroup: the feed follows.
    #[test]
    fn a_subgroup_move_shows() {
        let (mut p, mut s) = world();
        let g = s.generation();
        push(&mut p, &mut s, add(1, 3));
        assert!(s.generation() > g);
        let v = s.value(&p);
        let me = v["members"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["me"] == true)
            .unwrap()
            .clone();
        assert_eq!(me["group"], 3);
    }

    /// A squad mate out of range moves group (`SquadGroup`) or leaves the squad: the feed follows.
    #[test]
    fn an_away_squad_mate_moves_and_leaves() {
        let (mut p, mut s) = world();
        let guid = [4u8; 16];
        push(&mut p, &mut s, Event::AgentGuid { id: 4, guid });
        push(&mut p, &mut s, Event::AgentRemove { id: 4 });
        let row = |s: &Squad, p: &Processor| {
            s.value(p)["members"]
                .as_array()
                .unwrap()
                .iter()
                .find(|m| m["account"] == ":Alpha.0004")
                .cloned()
        };
        let g = s.generation();
        push(&mut p, &mut s, Event::SquadGroup { guid, subgroup: 5 });
        assert!(s.generation() > g);
        let r = row(&s, &p).unwrap();
        assert_eq!(
            (r["group"].clone(), r["here"].clone()),
            (json!(5), json!(false))
        );
        push(&mut p, &mut s, Event::SquadGroup { guid, subgroup: 0 });
        assert!(row(&s, &p).is_none(), "left the squad: no row");
    }

    #[test]
    fn commander_tag_follows_tag_events() {
        let (mut p, mut s) = world();
        let g = s.generation();
        push(
            &mut p,
            &mut s,
            Event::Tag {
                id: 4,
                tag: 9,
                commander: true,
            },
        );
        assert!(s.generation() > g);
        let v = s.value(&p);
        assert_eq!(v["commander"], ":Alpha.0004");
        assert_eq!(v["members"][0]["commander"], true);
        // Another marker on the commander keeps the tag; the clear takes it off.
        push(
            &mut p,
            &mut s,
            Event::Tag {
                id: 4,
                tag: 3,
                commander: false,
            },
        );
        assert_eq!(s.value(&p)["commander"], ":Alpha.0004");
        push(
            &mut p,
            &mut s,
            Event::Tag {
                id: 4,
                tag: 0,
                commander: false,
            },
        );
        assert_eq!(s.value(&p)["commander"], Value::Null);
        // A tag on someone outside the squad is never shown.
        push(
            &mut p,
            &mut s,
            Event::Tag {
                id: 7,
                tag: 9,
                commander: true,
            },
        );
        assert_eq!(s.value(&p)["commander"], Value::Null);
    }

    #[test]
    fn a_member_out_of_range_stays_with_here_false() {
        let (mut p, mut s) = world();
        push(
            &mut p,
            &mut s,
            Event::State {
                id: 4,
                state: AgentState::Down,
            },
        );
        assert_eq!(s.value(&p)["members"][0]["state"], "down");
        push(&mut p, &mut s, Event::AgentRemove { id: 4 });
        let v = s.value(&p);
        assert_eq!(accounts(&v), [":Alpha.0004", ":Alpha.0001"]);
        assert_eq!(v["members"][0]["here"], false);
        // Back under a new id: one row, here again.
        push(&mut p, &mut s, add(9, 1));
        for e in name_events(9, NameField::Account, ":Alpha.0004") {
            push(&mut p, &mut s, e);
        }
        let v = s.value(&p);
        assert_eq!(accounts(&v), [":Alpha.0004", ":Alpha.0001"]);
        assert_eq!(v["members"][0]["here"], true);
    }

    #[test]
    fn a_map_change_forgets_tags() {
        let (mut p, mut s) = world();
        let map = |map_id| Event::Map {
            map_id,
            map_type: 0,
            shard: 2,
            gw2_build: 0,
        };
        push(&mut p, &mut s, map(38));
        push(
            &mut p,
            &mut s,
            Event::Tag {
                id: 4,
                tag: 9,
                commander: true,
            },
        );
        // The DLL re-sends the same map every 10 s: the tag stays (tags are sent on change only).
        push(&mut p, &mut s, map(38));
        assert_eq!(s.value(&p)["commander"], ":Alpha.0004");
        push(&mut p, &mut s, map(39));
        assert_eq!(s.value(&p)["commander"], Value::Null);
    }

    #[test]
    fn a_new_map_forgets_tags() {
        let (mut p, mut s) = world();
        push(
            &mut p,
            &mut s,
            Event::Tag {
                id: 4,
                tag: 9,
                commander: true,
            },
        );
        push(
            &mut p,
            &mut s,
            Event::Map {
                map_id: 38,
                map_type: 0,
                shard: 2,
                gw2_build: 0,
            },
        );
        assert_eq!(s.value(&p)["commander"], Value::Null);
    }

    #[test]
    fn roles_and_the_ready_check() {
        let (mut p, mut s) = world();
        let v = s.value(&p);
        assert_eq!(v["ready_check"], Value::Null, "an older DLL says nothing");
        assert_eq!(v["members"][0]["role"], Value::Null);
        push(&mut p, &mut s, Event::SquadMember { id: 1, role: 5, ready: true });
        push(&mut p, &mut s, Event::SquadMember { id: 4, role: 2, ready: false });
        push(&mut p, &mut s, Event::ReadyCheck { active: false });
        let v = s.value(&p);
        let by = |acc: &str| v["members"].as_array().unwrap().iter().find(|r| r["account"] == acc).unwrap().clone();
        assert_eq!(by(":Alpha.0001")["role"], "commander");
        assert_eq!(by(":Alpha.0004")["role"], "lieutenant");
        assert_eq!(by(":Alpha.0001")["ready"], Value::Null, "no check running");
        assert_eq!(v["ready_check"], false);
        let g = s.generation();
        push(&mut p, &mut s, Event::ReadyCheck { active: true });
        assert!(s.generation() > g);
        let v = s.value(&p);
        let by = |acc: &str| v["members"].as_array().unwrap().iter().find(|r| r["account"] == acc).unwrap().clone();
        assert_eq!(by(":Alpha.0001")["ready"], true);
        assert_eq!(by(":Alpha.0004")["ready"], false);
        let g = s.generation();
        push(&mut p, &mut s, Event::SquadMember { id: 4, role: 2, ready: false });
        assert_eq!(s.generation(), g, "no change, no new feed");
        assert_eq!(role_name(0), None);
    }
}
