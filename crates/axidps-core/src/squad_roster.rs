//! The `.axlog`'s `SQAD` section: who was in the squad over a fight, their subgroup, role and
//! ready state over time, and the squad's ready checks.
//!
//! A member is keyed by account guid when one is known, else (the POV, players never given a
//! guid) by agent id; two ids with the same guid are one member. A member joins at the first
//! of: being squad in the start snapshot (at the fight's start), a `SquadMember` role that is
//! in the squad, or a `SquadGroup` subgroup above 0. They leave at `SquadGroup` 0 or role 0. An
//! invited role (3 or 7) is recorded but neither joins nor leaves. The reader clears a
//! member's subgroup, role and ready state on a leave, so a rejoin states again the ones still
//! held. Rows are written in time order and, within a time, in the order the reader applies.

use std::collections::HashMap;

use axidps_protocol::v2::{AgentKind, Event};
use axlog_format::squad::{
    KIND_JOIN, KIND_LEAVE, KIND_READY, KIND_READY_CHECK, KIND_ROLE, KIND_SUBGROUP, SQUAD_WIDE,
    SquadMember, SquadRoster, SquadRow,
};

use crate::processor::Fight;
use crate::registry::{AgentInfo, Registry, squad_fields};

/// `SquadMember` roles that are in the squad (applied, lieutenant, member, commander, and 6,
/// seen as member). 3 and 7 are invited; 0 is none.
fn joins(role: u8) -> bool {
    matches!(role, 1 | 2 | 4 | 5 | 6)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Guid([u8; 16]),
    Id(u32),
}

/// A member's last known state, as the DLL last sent it.
struct Member {
    key: Key,
    /// Agent ids seen for the member, first first (for names).
    ids: Vec<u32>,
    in_squad: bool,
    subgroup: Option<u8>,
    role: u8,
    ready: bool,
}

#[derive(Default)]
struct Builder {
    members: Vec<Member>,
    index: HashMap<Key, u16>,
    rows: Vec<SquadRow>,
}

impl Builder {
    /// The member under `key`; added when `add` (and there is room for one more index).
    fn member(&mut self, key: Key, id: Option<u32>, add: bool) -> Option<u16> {
        let m = match self.index.get(&key) {
            Some(&m) => m,
            None if add && self.members.len() < usize::from(SQUAD_WIDE) => {
                let m = self.members.len() as u16;
                self.members.push(Member {
                    key,
                    ids: Vec::new(),
                    in_squad: false,
                    subgroup: None,
                    role: 0,
                    ready: false,
                });
                self.index.insert(key, m);
                m
            }
            None => return None,
        };
        let ids = &mut self.members[usize::from(m)].ids;
        if let Some(id) = id.filter(|id| !ids.contains(id)) {
            ids.push(id);
        }
        Some(m)
    }

    fn push(&mut self, time: u64, member: u16, kind: u8, value: u8) {
        self.rows.push(SquadRow {
            time,
            member,
            kind,
            value,
        });
    }

    /// `m` joins at `time` (if not in already), with what it still holds.
    fn join(&mut self, time: u64, m: u16) {
        let s = &mut self.members[usize::from(m)];
        if s.in_squad {
            return;
        }
        s.in_squad = true;
        let (subgroup, role, ready) = (s.subgroup, s.role, s.ready);
        self.push(time, m, KIND_JOIN, 0);
        if let Some(g) = subgroup {
            self.push(time, m, KIND_SUBGROUP, g);
        }
        if role != 0 {
            self.push(time, m, KIND_ROLE, role);
        }
        if ready {
            self.push(time, m, KIND_READY, 1);
        }
    }

    fn leave(&mut self, time: u64, m: u16) {
        let s = &mut self.members[usize::from(m)];
        if s.in_squad {
            s.in_squad = false;
            self.push(time, m, KIND_LEAVE, 0);
        }
    }

    fn squad_member(&mut self, time: u64, key: Key, id: u32, role: u8, ready: bool) {
        let Some(m) = self.member(key, Some(id), role != 0) else {
            return;
        };
        let s = &mut self.members[usize::from(m)];
        let (role_changed, ready_changed) = (s.role != role, s.ready != ready);
        s.role = role;
        s.ready = ready;
        if joins(role) && !s.in_squad {
            // The join states the new role and ready state.
            self.join(time, m);
            return;
        }
        if role_changed {
            self.push(time, m, KIND_ROLE, role);
        }
        if ready_changed {
            self.push(time, m, KIND_READY, u8::from(ready));
        }
        if role == 0 {
            self.leave(time, m);
        }
    }

    fn squad_group(&mut self, time: u64, guid: [u8; 16], subgroup: u8) {
        let Some(m) = self.member(Key::Guid(guid), None, subgroup != 0) else {
            return;
        };
        let s = &mut self.members[usize::from(m)];
        let was = s.subgroup;
        s.subgroup = (subgroup != 0).then_some(subgroup);
        if subgroup == 0 {
            self.leave(time, m);
        } else if !s.in_squad {
            self.join(time, m);
        } else if was != Some(subgroup) {
            self.push(time, m, KIND_SUBGROUP, subgroup);
        }
    }
}

/// The first non-empty account and character among `agents`.
fn names<'a>(agents: impl Iterator<Item = &'a AgentInfo>) -> (String, String) {
    let (mut account, mut character) = (String::new(), String::new());
    for a in agents {
        if account.is_empty() {
            account.clone_from(&a.account);
        }
        if character.is_empty() {
            character.clone_from(&a.character);
        }
    }
    (account, character)
}

/// The squad roster over `f`, from its start snapshot and its squad events; names come from
/// the snapshot and `reg`, and only from an agent with the member's own guid (or, for a member
/// keyed by id, that id), so only squad members are ever named. `None` when there was no squad
/// at all.
pub fn squad_roster(f: &Fight, reg: &Registry) -> Option<SquadRoster> {
    // Each id's account guid: the snapshot's, then the fight's first `AgentGuid` for it, then
    // the registry's. A later `AgentGuid` moves the id to its new guid.
    let mut guids: HashMap<u32, [u8; 16]> = HashMap::new();
    for (_, ev) in &f.events {
        if let Event::AgentGuid { id, guid } = *ev
            && guid != [0; 16]
        {
            guids.entry(id).or_insert(guid);
        }
    }
    for a in &f.start_snapshot {
        if let Some(g) = a.account_guid {
            guids.insert(a.id, g);
        }
    }
    let key_of = |guids: &HashMap<u32, [u8; 16]>, id: u32| {
        guids
            .get(&id)
            .copied()
            .or_else(|| reg.agent(id).and_then(|a| a.account_guid))
            .map_or(Key::Id(id), Key::Guid)
    };

    let mut b = Builder::default();
    let pov_team = f
        .pov
        .and_then(|p| f.start_snapshot.iter().find(|a| a.id == p))
        .and_then(|a| a.team);
    for a in f
        .start_snapshot
        .iter()
        .filter(|a| squad_fields(a, pov_team))
    {
        let Some(m) = b.member(key_of(&guids, a.id), Some(a.id), true) else {
            continue;
        };
        let s = &mut b.members[usize::from(m)];
        s.subgroup = a.subgroup;
        s.role = a.squad_role;
        b.join(f.start_ms, m);
    }

    let mut events: Vec<(u64, Event)> = f
        .events
        .iter()
        .map(|&(t, ev)| (t.max(f.start_ms), ev))
        .collect();
    events.sort_by_key(|(t, _)| *t);
    for (t, ev) in events {
        match ev {
            Event::AgentGuid { id, guid } if guid != [0; 16] => {
                guids.insert(id, guid);
            }
            Event::SquadMember { id, role, ready } => {
                let key = key_of(&guids, id);
                b.squad_member(t, key, id, role, ready);
            }
            Event::SquadGroup { guid, subgroup } => b.squad_group(t, guid, subgroup),
            Event::ReadyCheck { active } => {
                b.push(t, SQUAD_WIDE, KIND_READY_CHECK, u8::from(active))
            }
            _ => {}
        }
    }
    if b.members.is_empty() {
        return None;
    }

    let members = b
        .members
        .iter()
        .map(|m| {
            let (account, character) = match m.key {
                Key::Guid(g) => {
                    let own = |a: &&AgentInfo| a.account_guid == Some(g);
                    names(
                        f.start_snapshot
                            .iter()
                            .filter(own)
                            .chain(m.ids.iter().filter_map(|&id| reg.agent(id)).filter(own))
                            .chain(
                                reg.agents()
                                    .filter(|a| a.kind == AgentKind::Player)
                                    .filter(own),
                            ),
                    )
                }
                Key::Id(id) => names(
                    f.start_snapshot
                        .iter()
                        .filter(|a| a.id == id)
                        .chain(reg.agent(id).filter(|a| a.account_guid.is_none())),
                ),
            };
            SquadMember {
                account,
                character,
                guid: match m.key {
                    Key::Guid(g) => Some(g),
                    Key::Id(_) => None,
                },
            }
        })
        .collect();
    Some(SquadRoster {
        members,
        rows: b.rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assemble::tests::{fight, world};
    use crate::registry::tests::{add, name_events};
    use axidps_protocol::v2::NameField;

    const G4: [u8; 16] = [4; 16];
    const G5: [u8; 16] = [5; 16];
    const G2: [u8; 16] = [2; 16];
    const G9: [u8; 16] = [9; 16];

    fn feed(r: &mut Registry, evs: &[Event]) {
        evs.iter().for_each(|e| r.apply(0, e));
    }

    /// `world()` plus squad player 4 ("Friend Char"/"friend.5678", subgroup 2, guid `G4`) in
    /// range, squad player 5 ("Far Char"/"far.9012", guid `G5`) out of range, and the enemy
    /// player 2 given guid `G2`.
    fn squad_world() -> Registry {
        let mut r = world();
        feed(&mut r, &[add(4, 2), add(5, 1)]);
        feed(&mut r, &name_events(4, NameField::Character, "Friend Char"));
        feed(&mut r, &name_events(4, NameField::Account, "friend.5678"));
        feed(&mut r, &name_events(5, NameField::Character, "Far Char"));
        feed(&mut r, &name_events(5, NameField::Account, "far.9012"));
        feed(
            &mut r,
            &[
                Event::AgentGuid { id: 4, guid: G4 },
                Event::AgentGuid { id: 5, guid: G5 },
                Event::AgentGuid { id: 2, guid: G2 },
                Event::AgentRemove { id: 5 },
            ],
        );
        r
    }

    /// A fight over `squad_world()` whose snapshot is its live agents.
    fn squad_fight(events: Vec<(u64, Event)>) -> (Fight, Registry) {
        let r = squad_world();
        let mut f = fight(events);
        f.start_snapshot = r.live_agents().cloned().collect();
        (f, r)
    }

    fn row(time: u64, member: u16, kind: u8, value: u8) -> SquadRow {
        SquadRow {
            time,
            member,
            kind,
            value,
        }
    }

    fn member(account: &str, character: &str, guid: Option<[u8; 16]>) -> SquadMember {
        SquadMember {
            account: account.into(),
            character: character.into(),
            guid,
        }
    }

    /// The rows from the snapshot: POV (member 0, subgroup 3) and player 4 (member 1,
    /// subgroup 2) join at the fight's start.
    fn start_rows() -> Vec<SquadRow> {
        vec![
            row(1000, 0, KIND_JOIN, 0),
            row(1000, 0, KIND_SUBGROUP, 3),
            row(1000, 1, KIND_JOIN, 0),
            row(1000, 1, KIND_SUBGROUP, 2),
        ]
    }

    fn with(mut rows: Vec<SquadRow>, more: &[SquadRow]) -> Vec<SquadRow> {
        rows.extend_from_slice(more);
        rows
    }

    #[test]
    fn snapshot_members_join_at_the_start_with_their_subgroup() {
        let (f, r) = squad_fight(vec![]);
        let s = squad_roster(&f, &r).expect("a squad");
        assert_eq!(
            s.members,
            vec![
                // The POV has no account guid: keyed by its id, stored without one.
                member("test.1234", "Test Char", None),
                member("friend.5678", "Friend Char", Some(G4)),
            ]
        );
        // The enemy player 2 and the NPC are not squad.
        assert_eq!(s.rows, start_rows());
    }

    #[test]
    fn a_regroup_is_a_subgroup_row() {
        let (f, r) = squad_fight(vec![(
            2000,
            Event::SquadGroup {
                guid: G4,
                subgroup: 5,
            },
        )]);
        let s = squad_roster(&f, &r).unwrap();
        assert_eq!(
            s.rows,
            with(start_rows(), &[row(2000, 1, KIND_SUBGROUP, 5)])
        );
    }

    #[test]
    fn leaving_and_rejoining_by_subgroup_re_sends_subgroup_and_role() {
        let (f, r) = squad_fight(vec![
            (
                1500,
                Event::SquadMember {
                    id: 4,
                    role: 4,
                    ready: false,
                },
            ),
            (
                2000,
                Event::SquadGroup {
                    guid: G4,
                    subgroup: 0,
                },
            ),
            (
                3000,
                Event::SquadGroup {
                    guid: G4,
                    subgroup: 6,
                },
            ),
        ]);
        let s = squad_roster(&f, &r).unwrap();
        assert_eq!(s.members.len(), 2);
        assert_eq!(
            s.rows,
            with(
                start_rows(),
                &[
                    row(1500, 1, KIND_ROLE, 4),
                    row(2000, 1, KIND_LEAVE, 0),
                    // A leave clears the role in the reader: the rejoin states it again.
                    row(3000, 1, KIND_JOIN, 0),
                    row(3000, 1, KIND_SUBGROUP, 6),
                    row(3000, 1, KIND_ROLE, 4),
                ]
            )
        );
    }

    #[test]
    fn leaving_by_role_0_and_rejoining_by_role() {
        let (f, r) = squad_fight(vec![
            (
                1500,
                Event::SquadMember {
                    id: 4,
                    role: 0,
                    ready: false,
                },
            ),
            (
                3000,
                Event::SquadMember {
                    id: 4,
                    role: 6,
                    ready: false,
                },
            ),
        ]);
        let s = squad_roster(&f, &r).unwrap();
        assert_eq!(
            s.rows,
            with(
                start_rows(),
                &[
                    row(1500, 1, KIND_LEAVE, 0),
                    row(3000, 1, KIND_JOIN, 0),
                    row(3000, 1, KIND_SUBGROUP, 2),
                    row(3000, 1, KIND_ROLE, 6),
                ]
            )
        );
    }

    #[test]
    fn a_role_is_a_role_row_and_ready_answers_are_ready_rows() {
        let (f, r) = squad_fight(vec![
            (
                2000,
                Event::SquadMember {
                    id: 1,
                    role: 5,
                    ready: false,
                },
            ),
            (
                2500,
                Event::SquadMember {
                    id: 1,
                    role: 5,
                    ready: true,
                },
            ),
            (
                2600,
                Event::SquadMember {
                    id: 4,
                    role: 4,
                    ready: true,
                },
            ),
            (
                3000,
                Event::SquadMember {
                    id: 1,
                    role: 5,
                    ready: false,
                },
            ),
        ]);
        let s = squad_roster(&f, &r).unwrap();
        assert_eq!(
            s.rows,
            with(
                start_rows(),
                &[
                    row(2000, 0, KIND_ROLE, 5),
                    row(2500, 0, KIND_READY, 1),
                    row(2600, 1, KIND_ROLE, 4),
                    row(2600, 1, KIND_READY, 1),
                    row(3000, 0, KIND_READY, 0),
                ]
            )
        );
    }

    #[test]
    fn ready_checks_are_squad_wide_rows() {
        let (f, r) = squad_fight(vec![
            (2000, Event::ReadyCheck { active: true }),
            (2700, Event::ReadyCheck { active: false }),
        ]);
        let s = squad_roster(&f, &r).unwrap();
        assert_eq!(
            s.rows,
            with(
                start_rows(),
                &[
                    row(2000, SQUAD_WIDE, KIND_READY_CHECK, 1),
                    row(2700, SQUAD_WIDE, KIND_READY_CHECK, 0),
                ]
            )
        );
    }

    #[test]
    fn invited_roles_are_rows_that_neither_join_nor_leave() {
        let mut r = squad_world();
        feed(&mut r, &[add(6, 0)]);
        feed(&mut r, &name_events(6, NameField::Account, "new.3456"));
        let mut f = fight(vec![
            (
                2000,
                Event::SquadMember {
                    id: 6,
                    role: 3,
                    ready: false,
                },
            ),
            (
                2100,
                Event::SquadMember {
                    id: 4,
                    role: 7,
                    ready: false,
                },
            ),
        ]);
        f.start_snapshot = r.live_agents().cloned().collect();
        let s = squad_roster(&f, &r).unwrap();
        assert_eq!(s.members[2], member("new.3456", "", None));
        assert_eq!(
            s.rows,
            with(
                start_rows(),
                &[row(2000, 2, KIND_ROLE, 3), row(2100, 1, KIND_ROLE, 7)]
            )
        );
    }

    #[test]
    fn a_non_squad_player_never_becomes_a_member() {
        let mut f = fight(vec![
            (
                2000,
                Event::SquadMember {
                    id: 2,
                    role: 0,
                    ready: false,
                },
            ),
            (
                2100,
                Event::SquadGroup {
                    guid: G2,
                    subgroup: 0,
                },
            ),
        ]);
        f.start_snapshot = vec![];
        assert_eq!(squad_roster(&f, &squad_world()), None);
        // Nor alongside a squad.
        let (f, r) = squad_fight(vec![(
            2000,
            Event::SquadMember {
                id: 2,
                role: 0,
                ready: false,
            },
        )]);
        let s = squad_roster(&f, &r).unwrap();
        assert_eq!(s.members.len(), 2);
        assert_eq!(s.rows, start_rows());
    }

    #[test]
    fn no_squad_is_none() {
        let mut f = fight(vec![(2000, Event::ReadyCheck { active: false })]);
        f.start_snapshot = vec![];
        assert_eq!(squad_roster(&f, &world()), None);
    }

    #[test]
    fn out_of_range_members_are_named_only_from_their_own_guid() {
        let (f, r) = squad_fight(vec![
            (
                2000,
                Event::SquadGroup {
                    guid: G5,
                    subgroup: 1,
                },
            ),
            (
                2100,
                Event::SquadGroup {
                    guid: G9,
                    subgroup: 4,
                },
            ),
        ]);
        let s = squad_roster(&f, &r).unwrap();
        assert_eq!(
            s.members[2..],
            [
                // Despawned before the fight, but the registry still names its guid.
                member("far.9012", "Far Char", Some(G5)),
                // A guid the DLL never named: no name, and never another agent's.
                member("", "", Some(G9)),
            ]
        );
        assert_eq!(
            s.rows,
            with(
                start_rows(),
                &[
                    row(2000, 2, KIND_JOIN, 0),
                    row(2000, 2, KIND_SUBGROUP, 1),
                    row(2100, 3, KIND_JOIN, 0),
                    row(2100, 3, KIND_SUBGROUP, 4),
                ]
            )
        );
    }

    #[test]
    fn two_ids_with_one_guid_are_one_member() {
        let (f, r) = squad_fight(vec![
            (2000, Event::AgentGuid { id: 7, guid: G4 }),
            (
                2100,
                Event::SquadMember {
                    id: 7,
                    role: 5,
                    ready: false,
                },
            ),
        ]);
        let s = squad_roster(&f, &r).unwrap();
        assert_eq!(s.members.len(), 2);
        assert_eq!(s.rows, with(start_rows(), &[row(2100, 1, KIND_ROLE, 5)]));
    }
}
