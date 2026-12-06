//! Core's side of the relay: local heals and condition ticks to wire ones, and peers' back to
//! local events.

use std::collections::{BTreeMap, VecDeque};

use axidps_protocol::v2::{AgentKind, AgentState, Event, MotionKind};

use super::evtc_rpc::{self, Forwarded, Meaning};
use super::wire::{Endpoint, WireCombat, WireCondi, WireHeal, agent_by_id, agent_of, endpoint_of, resolve};
use crate::registry::Registry;

/// How long agent positions are kept: enough for a peer's tick to arrive and be matched.
const POSITION_KEEP_MS: u64 = 5_000;
/// A peer's enemy target is the nearest enemy of its build and team within this many game units
/// of where the peer saw it (at the same moment, so mostly a few units off; see `foe`).
const FOE_RADIUS: f32 = 600.0;

/// Recent positions per agent, by game time: names enemy players (who have no name) by where
/// they are.
#[derive(Debug, Default)]
pub struct Positions {
    at: BTreeMap<u32, VecDeque<(u64, [f32; 3])>>,
}

impl Positions {
    /// Note a position change (or forget a despawned agent).
    pub fn note(&mut self, t: u64, ev: &Event) {
        match *ev {
            Event::Motion {
                id,
                kind: MotionKind::Position,
                xyz,
            } => {
                let h = self.at.entry(id).or_default();
                h.push_back((t, xyz.map(f32::from_bits)));
                // Keep the newest sample before the window too: the position over all of it.
                while h.len() > 1 && h[1].0.saturating_add(POSITION_KEEP_MS) < t {
                    h.pop_front();
                }
            }
            Event::AgentRemove { id } => {
                self.at.remove(&id);
            }
            _ => {}
        }
    }

    /// Forget everything (a map change: ids are reused).
    pub fn clear(&mut self) {
        self.at.clear();
    }

    /// Where `id` was at game time `t`: the last sample at or before it (else the first after).
    pub fn at(&self, id: u32, t: u64) -> Option<[f32; 3]> {
        let h = self.at.get(&id)?;
        h.iter()
            .rev()
            .find(|(at, _)| *at <= t)
            .or_else(|| h.front())
            .map(|&(_, p)| p)
    }

    /// The local enemy player a peer's [`Endpoint::Foe`] names at game time `t`: an unnamed
    /// player of that profession, elite and team, the nearest to the peer's position within
    /// [`FOE_RADIUS`]. Same-build enemies stacked together can swap; their totals do not change.
    pub fn foe(&self, reg: &Registry, e: &Endpoint, t: u64) -> Option<u32> {
        let &Endpoint::Foe {
            prof,
            elite,
            team,
            xyz,
        } = e
        else {
            return None;
        };
        let want = xyz.map(|c| c as f32);
        reg.live_agents()
            .filter(|a| {
                a.kind == AgentKind::Player
                    && a.account.is_empty()
                    && a.prof == prof
                    && a.elite == elite
                    && a.team == Some(team)
            })
            .filter_map(|a| {
                let p = self.at(a.id, t)?;
                let d = (0..3).map(|i| (p[i] - want[i]).powi(2)).sum::<f32>().sqrt();
                (d <= FOE_RADIUS).then_some((d, a.id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }
}

/// `id` is the POV or one of its pets or minions.
fn povs(reg: &Registry, id: u32) -> bool {
    let pov = reg.pov();
    pov.is_some() && (pov == Some(id) || reg.agent(id).and_then(|a| a.master) == pov)
}

/// The POV's account name, once known.
pub fn pov_account(reg: &Registry) -> Option<&str> {
    reg.pov()
        .and_then(|id| reg.agent(id))
        .map(|a| a.account.as_str())
        .filter(|a| !a.is_empty())
}

/// The wire heal to share for a local event: only `Heal`, both endpoints known. `unix_ms` is the
/// wall clock time of the event; `downed` is the target's state in the registry.
pub fn outgoing(reg: &Registry, unix_ms: u64, ev: &Event) -> Option<WireHeal> {
    let &Event::Heal {
        src,
        dst,
        skill,
        value,
        barrier,
        buff,
    } = ev
    else {
        return None;
    };
    let value = u32::try_from(value).ok().filter(|&v| v > 0)?;
    let barrier = barrier.min(value);
    Some(WireHeal {
        t_unix_ms: unix_ms,
        src: endpoint_of(reg, src)?,
        dst: endpoint_of(reg, dst)?,
        skill,
        heal: value - barrier,
        barrier,
        buff,
        downed: reg.agent(dst).and_then(|a| a.state) == Some(AgentState::Down),
        ids: [src, dst],
    })
}

/// The wire tick to share for a local event at game time `t`: only a damaging `BuffDamage` the
/// POV (or its minion) dealt to a known target. An enemy player is named by build, team and
/// position when its position is known.
pub fn outgoing_condi(
    reg: &Registry,
    pos: &Positions,
    t: u64,
    unix_ms: u64,
    ev: &Event,
) -> Option<WireCondi> {
    let &Event::BuffDamage {
        src,
        dst,
        buff,
        value,
        barrier,
        ..
    } = ev
    else {
        return None;
    };
    let damage = u32::try_from(value).ok().filter(|&v| v > 0)?;
    if src == 0 || src == dst || !povs(reg, src) {
        return None;
    }
    // An attack target (a gate's or wall's hit box) is named by its gadget: attack targets all
    // have species 0, so the receiver could only match one by id.
    let dst = reg
        .agent(dst)
        .and_then(|a| a.attack_parent)
        .filter(|&p| reg.agent(p).is_some())
        .unwrap_or(dst);
    let target = reg.agent(dst)?;
    let foe =
        (target.kind == AgentKind::Player && target.account.is_empty() && target.master.is_none())
            .then(|| {
                Some(Endpoint::Foe {
                    prof: target.prof,
                    elite: target.elite,
                    team: target.team?,
                    xyz: pos.at(dst, t)?.map(|c| c.round() as i32),
                })
            })
            .flatten();
    Some(WireCondi {
        t_unix_ms: unix_ms,
        src: endpoint_of(reg, src)?,
        dst: match foe {
            Some(f) => f,
            None => endpoint_of(reg, dst)?,
        },
        buff,
        damage,
        barrier: barrier.min(damage),
        ids: [src, dst],
    })
}

/// The local event for a peer's condition tick, like [`incoming`]. `None` for the POV's own
/// batches, an unknown sender, a source that is not the sender or its minion, or a zero tick.
/// A target that does not resolve is `dst` 0: the tick still counts for its source.
pub fn incoming_condi(
    reg: &Registry,
    pos: &Positions,
    from: &str,
    c: &WireCondi,
    clock: (u64, u64),
    floor: u64,
) -> Option<(u64, Event)> {
    if pov_account(reg) == Some(from) {
        return None;
    }
    let sender = agent_of(reg, &Endpoint::Player(from.to_string()))?;
    let src = resolve(reg, &c.src, c.ids[0])?;
    if src != sender && reg.agent(src).and_then(|a| a.master) != Some(sender) {
        return None;
    }
    let value = i32::try_from(c.damage).ok().filter(|&v| v > 0)?;
    // Where the target was when the tick landed, not when it arrived (the floor only orders).
    let at = local_time(c.t_unix_ms, clock, 0);
    let dst = agent_by_id(reg, &c.dst, c.ids[1])
        .or_else(|| match c.dst {
            Endpoint::Foe { .. } => pos.foe(reg, &c.dst, at),
            ref e => agent_of(reg, e).or_else(|| any_of_species(reg, e)),
        })
        .unwrap_or(0);
    Some((
        at.max(floor),
        Event::RelayBuffDamage {
            sender,
            src,
            dst,
            buff: c.buff,
            value,
            barrier: c.barrier.min(c.damage),
        },
    ))
}

/// For a tick only: one of several live agents of `e`'s species, the lowest id. Siege of one
/// kind looks alike, and in siege fights peers' ticks on gadgets matched nothing (2026-12-02).
/// Which one takes the tick does not change its source's damage. Never for species 0 (attack
/// targets and agents not read yet all have it).
fn any_of_species(reg: &Registry, e: &Endpoint) -> Option<u32> {
    let &Endpoint::Other { species } = e else {
        return None;
    };
    (species != 0)
        .then(|| {
            reg.live_agents()
                .filter(|a| a.species == species && a.account.is_empty() && a.master.is_none())
                .map(|a| a.id)
                .min()
        })
        .flatten()
}

/// The local event for a peer's heal, at the local time for its `t_unix_ms`: `clock` is
/// `(event time ms, unix ms at it)`, `floor` the last time pushed (times never go backwards).
/// `None` for the POV's own batches, an unknown sender, an unresolved endpoint, a heal that
/// neither comes from nor goes to the sender (or its minions), or a zero heal.
pub fn incoming(
    reg: &Registry,
    from: &str,
    h: &WireHeal,
    clock: (u64, u64),
    floor: u64,
) -> Option<(u64, Event)> {
    if pov_account(reg) == Some(from) {
        return None;
    }
    let sender = agent_of(reg, &Endpoint::Player(from.to_string()))?;
    let src = resolve(reg, &h.src, h.ids[0])?;
    let dst = resolve(reg, &h.dst, h.ids[1])?;
    // The game reports only heals its own player (or that player's minions) gives or gets.
    let own = |id: u32| id == sender || reg.agent(id).and_then(|a| a.master) == Some(sender);
    if !own(src) && !own(dst) {
        return None;
    }
    let total = h.heal.saturating_add(h.barrier);
    let value = i32::try_from(total).unwrap_or(i32::MAX);
    if value <= 0 {
        return None;
    }
    let barrier = h.barrier.min(value.unsigned_abs());
    let t = local_time(h.t_unix_ms, clock, floor);
    Some((
        t,
        Event::RelayHeal {
            sender,
            src,
            dst,
            skill: h.skill,
            value,
            barrier,
            buff: h.buff,
            downed: h.downed,
        },
    ))
}

/// The local time for a peer's `t_unix_ms` (see [`incoming`]).
fn local_time(t_unix_ms: u64, clock: (u64, u64), floor: u64) -> u64 {
    let mapped = i128::from(clock.0) + i128::from(t_unix_ms) - i128::from(clock.1);
    u64::try_from(mapped.max(0)).unwrap_or(u64::MAX).max(floor)
}

/// The local event for a peer's own combat change, like [`incoming`]. `None` for the POV's
/// own batches or an unknown sender.
pub fn incoming_combat(
    reg: &Registry,
    from: &str,
    c: &WireCombat,
    clock: (u64, u64),
    floor: u64,
) -> Option<(u64, Event)> {
    if pov_account(reg) == Some(from) {
        return None;
    }
    let sender = agent_of(reg, &Endpoint::Player(from.to_string()))?;
    Some((
        local_time(c.t_unix_ms, clock, floor),
        Event::RelayCombat {
            sender,
            in_combat: c.in_combat,
        },
    ))
}

/// A healing stats peer's clock is its `timeGetTime()`, not wall time. Each reporter's offset to
/// our wall clock is the smallest `arrival - time` seen (the least delayed event), so its events
/// keep their exact spacing. A jump of more than [`CLOCK_RESET_MS`] (its machine restarted) starts
/// over.
#[derive(Debug, Default)]
pub struct PeerClocks {
    offset: BTreeMap<String, i128>,
}

const CLOCK_RESET_MS: i128 = 10 * 60 * 1000;

impl PeerClocks {
    /// Our wall time (unix ms) for `account`'s event at its `time`, which arrived at `arrived`.
    pub fn unix_ms(&mut self, account: &str, time: u64, arrived: u64) -> u64 {
        let seen = i128::from(arrived) - i128::from(time);
        let off = match self.offset.get_mut(account) {
            Some(o) => {
                if seen < *o || seen - *o > CLOCK_RESET_MS {
                    *o = seen;
                }
                *o
            }
            None => {
                self.offset.insert(account.to_owned(), seen);
                seen
            }
        };
        u64::try_from((i128::from(time) + off).max(0)).unwrap_or(u64::MAX)
    }
}

/// The account of the healing stats peer whose instance id is `sender`, if it is a live player
/// here other than the POV: the server forwards only from peers on our map instance.
pub fn rpc_sender(reg: &Registry, sender: u16) -> Option<(u32, &str)> {
    let id = u32::from(sender);
    if id == 0 || !reg.is_live(id) || reg.pov() == Some(id) {
        return None;
    }
    let acc = reg.agent(id).map(|a| a.account.as_str()).filter(|a| !a.is_empty())?;
    Some((id, acc))
}

/// The local event for an event a healing stats peer forwarded, like [`incoming`]: its heals
/// and barrier where it (or its minion) is the source or the target, and its own combat
/// changes. `unix_ms` is our wall time for it (see [`PeerClocks`]). Endpoints are instance ids,
/// which the server only forwards between players on one map instance; one that is not live
/// here drops the heal.
pub fn incoming_rpc(
    reg: &Registry,
    f: &Forwarded,
    unix_ms: u64,
    clock: (u64, u64),
    floor: u64,
) -> Option<(u64, Event)> {
    let (sender, _) = rpc_sender(reg, f.sender)?;
    let t = local_time(unix_ms, clock, floor);
    match evtc_rpc::meaning(f)? {
        Meaning::Combat { in_combat, .. } => Some((t, Event::RelayCombat { sender, in_combat })),
        Meaning::Heal {
            src,
            src_master,
            dst,
            skill,
            amount,
            barrier,
            buff,
            downed,
            ..
        } => {
            let (src, dst) = (u32::from(src), u32::from(dst));
            if !reg.is_live(src) || !reg.is_live(dst) {
                return None;
            }
            let own = |id: u32| id == sender || reg.agent(id).and_then(|a| a.master) == Some(sender);
            if !own(src) && !own(dst) && u32::from(src_master) != sender {
                return None;
            }
            let value = i32::try_from(amount).ok().filter(|&v| v > 0)?;
            Some((
                t,
                Event::RelayHeal {
                    sender,
                    src,
                    dst,
                    skill,
                    value,
                    barrier: if barrier { amount } else { 0 },
                    buff,
                    downed,
                },
            ))
        }
    }
}

/// The squad members to list as peers on the healing stats server, by account: live players in
/// the squad or party other than the POV, whose instance id fits, and who are not in `skip`
/// (axidps users heard on the relay, who get our heals there).
pub fn addon_peers(
    reg: &Registry,
    skip: &std::collections::BTreeSet<String>,
) -> BTreeMap<String, u16> {
    reg.live_agents()
        .filter(|a| {
            a.kind == AgentKind::Player
                && reg.pov() != Some(a.id)
                && !a.account.is_empty()
                && reg.is_squad(a.id)
                && !skip.contains(&a.account)
        })
        .filter_map(|a| Some((a.account.clone(), u16::try_from(a.id).ok()?)))
        .collect()
}

/// At most one damage event per this many ms goes to addon users: they only need the time of
/// the last one (their default fight end).
const ADDON_DAMAGE_EVERY_MS: u64 = 1_000;

/// Our own events as the addon would send them (a holdover until the gw2-squad-share spec is
/// agreed): heals and barrier where the POV or its minion is the source, its combat enter and
/// exit, and a damage event now and then. Times are the game's (ms), one clock throughout, as
/// the addon's `timeGetTime` is.
#[derive(Debug, Default)]
pub struct AddonOut {
    /// When the POV (or its minion) last dealt or took damage.
    last_damage: u64,
    damage_sent: Option<u64>,
}

impl AddonOut {
    /// The events to send for local event `ev` at game time `t`.
    pub fn events(&mut self, reg: &Registry, t: u64, ev: &Event) -> Vec<evtc_rpc::CbtEvent> {
        use evtc_rpc::CbtEvent;
        let Some(pov) = reg.pov().and_then(|p| u16::try_from(p).ok()) else {
            return Vec::new();
        };
        let id16 = |id: u32| u16::try_from(id).ok();
        let base = CbtEvent {
            time: t,
            from_axidps: true,
            ..Default::default()
        };
        match *ev {
            Event::Combat { id, in_combat } if id == u32::from(pov) => {
                if in_combat {
                    self.last_damage = 0;
                    self.damage_sent = None;
                    self.enter(reg, t).into_iter().collect()
                } else {
                    vec![CbtEvent {
                        src_instid: pov,
                        is_statechange: evtc_rpc::CBTS_EXITCOMBAT,
                        last_damage: self.last_damage,
                        ..base
                    }]
                }
            }
            Event::Heal {
                src,
                dst,
                skill,
                value,
                barrier,
                buff,
            } if povs(reg, src) => {
                let (Some(src16), Some(dst16)) = (id16(src), id16(dst)) else {
                    return Vec::new();
                };
                let Ok(value) = u32::try_from(value) else {
                    return Vec::new();
                };
                let barrier = barrier.min(value);
                let downed = reg.agent(dst).and_then(|a| a.state) == Some(AgentState::Down);
                let heal = CbtEvent {
                    src_instid: src16,
                    dst_instid: dst16,
                    src_master_instid: if src == u32::from(pov) { 0 } else { pov },
                    skillid: skill,
                    buff: u8::from(buff),
                    is_offcycle: u8::from(downed),
                    ..base
                };
                // The addon keeps healing and barrier apart: one event for each part.
                [(value - barrier, 0u8), (barrier, 1)]
                    .into_iter()
                    .filter(|&(amount, _)| amount > 0)
                    .filter_map(|(amount, shields)| {
                        let amount = i32::try_from(amount).ok()?;
                        Some(CbtEvent {
                            value: if buff { 0 } else { amount },
                            buff_dmg: if buff { amount } else { 0 },
                            is_shields: shields,
                            ..heal
                        })
                    })
                    .collect()
            }
            Event::Strike { src, dst, value, .. } | Event::BuffDamage { src, dst, value, .. }
                if value > 0 && fighting(reg, src, dst) =>
            {
                self.last_damage = t;
                if self
                    .damage_sent
                    .is_some_and(|s| t < s.saturating_add(ADDON_DAMAGE_EVERY_MS))
                {
                    return Vec::new();
                }
                self.damage_sent = Some(t);
                // Damage in the local stream is negative; only its time matters to the addon.
                vec![CbtEvent {
                    src_instid: id16(src).unwrap_or(0),
                    dst_instid: id16(dst).unwrap_or(0),
                    value: -1,
                    iff: evtc_rpc::IFF_FOE,
                    ..base
                }]
            }
            _ => Vec::new(),
        }
    }

    /// A combat enter for the POV at `t`. Also sent again mid-fight when an addon user starts
    /// listening, so our heals count for them (the addon ignores an enter while in combat).
    pub fn enter(&self, reg: &Registry, t: u64) -> Option<evtc_rpc::CbtEvent> {
        let pov = reg.pov()?;
        let a = reg.agent(pov)?;
        Some(evtc_rpc::CbtEvent {
            time: t,
            src_instid: u16::try_from(pov).ok()?,
            dst_agent: u64::from(a.subgroup.unwrap_or(0)),
            is_statechange: evtc_rpc::CBTS_ENTERCOMBAT,
            from_axidps: true,
            ..Default::default()
        })
    }
}

/// Damage between the POV's side (it or its minion) and someone outside the squad.
fn fighting(reg: &Registry, src: u32, dst: u32) -> bool {
    let ours = |id: u32| povs(reg, id);
    let other = |id: u32| !ours(id) && !reg.is_squad(id);
    (ours(src) && other(dst)) || (ours(dst) && other(src))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::tests::{add, name_events};
    use axidps_protocol::v2::NameField;

    /// POV `:a.1` (id 1) and player `:b.2` (id 2).
    fn reg() -> Registry {
        let mut r = Registry::new();
        for (id, acc) in [(1, ":a.1"), (2, ":b.2")] {
            r.apply(0, &add(id, 1));
            for e in name_events(id, NameField::Account, acc) {
                r.apply(0, &e);
            }
        }
        r.apply(0, &Event::Pov { id: 1 });
        r
    }

    fn wire(src: &str, dst: &str, t_unix_ms: u64) -> WireHeal {
        WireHeal {
            ids: [0, 0],
            t_unix_ms,
            src: Endpoint::Player(src.into()),
            dst: Endpoint::Player(dst.into()),
            skill: 9,
            heal: 300,
            barrier: 40,
            buff: true,
            downed: false,
        }
    }

    fn rpc(sender: u16, ev: evtc_rpc::CbtEvent) -> Forwarded {
        Forwarded { sender, ev }
    }

    fn rpc_heal(src: u16, dst: u16) -> evtc_rpc::CbtEvent {
        evtc_rpc::CbtEvent {
            time: 500,
            value: 300,
            skillid: 9,
            src_instid: src,
            dst_instid: dst,
            ..Default::default()
        }
    }

    /// [`reg`] plus a foe NPC (id 50) and the POV's minion (id 60), POV in subgroup 1.
    fn fight_reg() -> Registry {
        let mut r = reg();
        let npc = |id| Event::AgentAdd {
            id,
            kind: AgentKind::Npc,
            prof: 0,
            elite: 0,
            species: 9,
            team: 2,
            subgroup: 0,
            wvw_rank: 0,
            wvw_rank_def: 0,
        };
        r.apply(0, &npc(50));
        r.apply(0, &npc(60));
        r.apply(0, &Event::AgentMaster { id: 60, master: 1 });
        r
    }

    fn heal(src: u32, dst: u32, value: i32, barrier: u32, buff: bool) -> Event {
        Event::Heal {
            src,
            dst,
            skill: 9,
            value,
            barrier,
            buff,
        }
    }

    #[test]
    fn addon_out_heals_like_the_addon() {
        let r = fight_reg();
        let mut out = AddonOut::default();
        // A direct heal from the POV: one event, marked as ours.
        let got = out.events(&r, 1_000, &heal(1, 2, 300, 0, false));
        assert_eq!(got.len(), 1);
        let e = got[0];
        assert_eq!((e.time, e.src_instid, e.dst_instid, e.src_master_instid), (1_000, 1, 2, 0));
        assert_eq!((e.value, e.buff_dmg, e.buff, e.is_shields, e.skillid), (300, 0, 0, 0, 9));
        assert!(e.from_axidps);
        // Heal and barrier over time from the minion: two events, the master named.
        let got = out.events(&r, 1_100, &heal(60, 2, 500, 200, true));
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].buff_dmg, got[0].value, got[0].buff, got[0].is_shields), (300, 0, 1, 0));
        assert_eq!((got[1].buff_dmg, got[1].is_shields), (200, 1));
        assert!(got.iter().all(|e| e.src_master_instid == 1));
        // The addon reads them back as heals from the POV's side.
        for e in &got {
            let f = Forwarded { sender: 1, ev: *e };
            assert!(matches!(evtc_rpc::meaning(&f), Some(Meaning::Heal { buff: true, .. })));
        }
        // Barrier only: one event.
        assert_eq!(out.events(&r, 1_200, &heal(1, 2, 80, 80, false)).len(), 1);
        // Heals we received are not ours to send.
        assert!(out.events(&r, 1_300, &heal(2, 1, 300, 0, false)).is_empty());
    }

    #[test]
    fn addon_out_heal_on_a_downed_target() {
        let mut r = fight_reg();
        r.apply(0, &Event::State { id: 2, state: AgentState::Down });
        let got = AddonOut::default().events(&r, 1_000, &heal(1, 2, 300, 0, true));
        assert_eq!(got[0].is_offcycle, 1);
    }

    #[test]
    fn addon_out_combat_and_damage() {
        let r = fight_reg();
        let mut out = AddonOut::default();
        let enter = out.events(&r, 1_000, &Event::Combat { id: 1, in_combat: true });
        assert_eq!(enter.len(), 1);
        assert_eq!(
            (enter[0].is_statechange, enter[0].src_instid, enter[0].dst_agent),
            (evtc_rpc::CBTS_ENTERCOMBAT, 1, 1)
        );
        // Someone else's combat change is not ours.
        assert!(out.events(&r, 1_000, &Event::Combat { id: 2, in_combat: true }).is_empty());
        let strike = |src, dst| Event::Strike { src, dst, skill: 5, value: 900, overstack: 0, result: 0 };
        // Damage: at most one event a second, negative, toward a foe.
        let d = out.events(&r, 2_000, &strike(1, 50));
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].value, d[0].iff, d[0].src_instid, d[0].dst_instid), (-1, evtc_rpc::IFF_FOE, 1, 50));
        assert!(out.events(&r, 2_500, &strike(60, 50)).is_empty());
        // Taking damage counts too; a squadmate hitting a foe does not.
        assert_eq!(out.events(&r, 3_100, &strike(50, 1)).len(), 1);
        assert!(out.events(&r, 3_900, &strike(2, 50)).is_empty());
        // The exit carries the last damage time, the throttled one included.
        assert!(out.events(&r, 3_950, &strike(1, 50)).is_empty());
        let exit = out.events(&r, 5_000, &Event::Combat { id: 1, in_combat: false });
        assert_eq!(
            (exit[0].is_statechange, exit[0].time, exit[0].last_damage),
            (evtc_rpc::CBTS_EXITCOMBAT, 5_000, 3_950)
        );
    }

    #[test]
    fn addon_peers_are_squadmates_not_on_the_relay() {
        let mut r = fight_reg();
        r.apply(0, &add(3, 2));
        for e in name_events(3, NameField::Account, ":c.3") {
            r.apply(0, &e);
        }
        let none = Default::default();
        let got = addon_peers(&r, &none);
        assert_eq!(got, BTreeMap::from([(":b.2".to_string(), 2), (":c.3".to_string(), 3)]));
        let relay = [":c.3".to_string()].into();
        assert_eq!(addon_peers(&r, &relay), BTreeMap::from([(":b.2".to_string(), 2)]));
    }

    #[test]
    fn healing_stats_heals_map_to_relay_heals() {
        let r = reg();
        // :b.2 (id 2) heals the POV.
        let got = incoming_rpc(&r, &rpc(2, rpc_heal(2, 1)), 1_000_100, (10_000, 1_000_000), 0);
        assert_eq!(
            got,
            Some((
                10_100,
                Event::RelayHeal {
                    sender: 2,
                    src: 2,
                    dst: 1,
                    skill: 9,
                    value: 300,
                    barrier: 0,
                    buff: false,
                    downed: false,
                }
            ))
        );
        // Barrier over time it received.
        let barrier = evtc_rpc::CbtEvent {
            value: 0,
            buff: 1,
            buff_dmg: 80,
            is_shields: 1,
            ..rpc_heal(1, 2)
        };
        let (_, ev) = incoming_rpc(&r, &rpc(2, barrier), 1_000_000, (10_000, 1_000_000), 0).unwrap();
        assert!(
            matches!(ev, Event::RelayHeal { src: 1, dst: 2, value: 80, barrier: 80, buff: true, .. }),
            "{ev:?}"
        );
        // From the POV's own id, an unknown sender, or an unknown target: nothing.
        assert_eq!(incoming_rpc(&r, &rpc(1, rpc_heal(1, 2)), 0, (0, 0), 0), None);
        assert_eq!(incoming_rpc(&r, &rpc(7, rpc_heal(7, 1)), 0, (0, 0), 0), None);
        assert_eq!(incoming_rpc(&r, &rpc(2, rpc_heal(2, 99)), 0, (0, 0), 0), None);
        // Damage is not shared as a heal.
        let hit = evtc_rpc::CbtEvent { value: -300, ..rpc_heal(2, 1) };
        assert_eq!(incoming_rpc(&r, &rpc(2, hit), 0, (0, 0), 0), None);
    }

    #[test]
    fn healing_stats_heal_must_involve_the_sender() {
        let mut r = reg();
        r.apply(0, &add(3, 1));
        for e in name_events(3, NameField::Account, ":c.3") {
            r.apply(0, &e);
        }
        // :b.2 reports a heal between :c.3 and the POV: not its own.
        assert_eq!(incoming_rpc(&r, &rpc(2, rpc_heal(3, 1)), 0, (0, 0), 0), None);
        assert!(incoming_rpc(&r, &rpc(3, rpc_heal(3, 1)), 0, (0, 0), 0).is_some());
    }

    #[test]
    fn healing_stats_combat_changes() {
        let r = reg();
        let enter = evtc_rpc::CbtEvent { is_statechange: 1, src_instid: 2, ..Default::default() };
        let got = incoming_rpc(&r, &rpc(2, enter), 1_000_000, (10_000, 1_000_000), 0);
        assert_eq!(got, Some((10_000, Event::RelayCombat { sender: 2, in_combat: true })));
    }

    #[test]
    fn peer_clocks_keep_spacing_and_follow_restarts() {
        let mut c = PeerClocks::default();
        // First event 50 ms late, the second only 10: the offset settles on the smaller.
        assert_eq!(c.unix_ms(":b.2", 1_000, 1_000_050), 1_000_050);
        assert_eq!(c.unix_ms(":b.2", 2_000, 1_001_010), 1_001_010);
        // A late arrival keeps its own time on the sender's clock.
        assert_eq!(c.unix_ms(":b.2", 3_000, 1_002_900), 1_002_010);
        // Each sender has its own clock.
        assert_eq!(c.unix_ms(":c.3", 5, 1_000_000), 1_000_000);
        // The sender restarted an hour later (its clock starts near 0 again): start over.
        assert_eq!(c.unix_ms(":b.2", 100, 4_600_000), 4_600_000);
    }

    #[test]
    fn pov_account_known() {
        assert_eq!(pov_account(&reg()), Some(":a.1"));
        assert_eq!(pov_account(&Registry::new()), None);
    }

    #[test]
    fn outgoing_heal_from_event() {
        let mut r = reg();
        let heal = Event::Heal {
            src: 1,
            dst: 2,
            skill: 9,
            value: 340,
            barrier: 40,
            buff: true,
        };
        // With both sides' instance ids, which every client on the map shares.
        assert_eq!(
            outgoing(&r, 5_000, &heal),
            Some(WireHeal {
                ids: [1, 2],
                ..wire(":a.1", ":b.2", 5_000)
            })
        );
        r.apply(
            0,
            &Event::State {
                id: 2,
                state: AgentState::Down,
            },
        );
        let got = outgoing(&r, 5_000, &heal).unwrap();
        assert!(got.downed);
        // Not a heal, or an unknown endpoint: nothing.
        assert_eq!(outgoing(&r, 5_000, &Event::Pov { id: 1 }), None);
        let unknown = Event::Heal {
            src: 1,
            dst: 99,
            skill: 9,
            value: 1,
            barrier: 0,
            buff: false,
        };
        assert_eq!(outgoing(&r, 5_000, &unknown), None);
    }

    #[test]
    fn incoming_maps_to_relay_heal() {
        let r = reg();
        let h = WireHeal {
            downed: true,
            ..wire(":b.2", ":a.1", 1_000_100)
        };
        let got = incoming(&r, ":b.2", &h, (10_000, 1_000_000), 10_000);
        assert_eq!(
            got,
            Some((
                10_100,
                Event::RelayHeal {
                    sender: 2,
                    src: 2,
                    dst: 1,
                    skill: 9,
                    value: 340,
                    barrier: 40,
                    buff: true,
                    downed: true,
                }
            ))
        );
    }

    #[test]
    fn unknown_accounts_drop() {
        let r = reg();
        let clock = (10_000, 1_000_000);
        let h = wire(":zz.9", ":a.1", 1_000_000);
        assert_eq!(incoming(&r, ":b.2", &h, clock, 0), None);
        // An unknown sender drops too.
        let h = wire(":b.2", ":a.1", 1_000_000);
        assert_eq!(incoming(&r, ":zz.9", &h, clock, 0), None);
        // A zero heal is no heal.
        let h = WireHeal {
            heal: 0,
            barrier: 0,
            ..wire(":b.2", ":a.1", 1_000_000)
        };
        assert_eq!(incoming(&r, ":b.2", &h, clock, 0), None);
    }

    /// The game reports only heals its own player gives or gets, so a peer's heal involves the
    /// peer (or its minion): a heal between two others is someone speaking for them.
    #[test]
    fn incoming_heal_must_involve_the_sender() {
        let mut r = reg();
        r.apply(0, &add(3, 1));
        for e in name_events(3, NameField::Account, ":c.3") {
            r.apply(0, &e);
        }
        let clock = (10_000, 1_000_000);
        let others = wire(":c.3", ":a.1", 1_000_000);
        assert_eq!(incoming(&r, ":b.2", &others, clock, 0), None);
        assert!(incoming(&r, ":c.3", &others, clock, 0).is_some());
        assert!(incoming(&r, ":a.1", &wire(":b.2", ":c.3", 1_000_000), clock, 0).is_none());
        assert!(incoming(&r, ":c.3", &wire(":b.2", ":c.3", 1_000_000), clock, 0).is_some());
    }

    #[test]
    fn relay_times_never_go_backwards() {
        let r = reg();
        let h = wire(":b.2", ":a.1", 999_500);
        let (t, _) = incoming(&r, ":b.2", &h, (10_000, 1_000_000), 10_200).unwrap();
        assert_eq!(t, 10_200);
        // Before game time 0 clamps at the floor too.
        let h = wire(":b.2", ":a.1", 1);
        let (t, _) = incoming(&r, ":b.2", &h, (10, 1_000_000), 0).unwrap();
        assert_eq!(t, 0);
    }

    /// `reg()` plus an enemy player (id 7, prof 2, elite 18, team 9) and another of the same
    /// build (id 8), at x = 1000 and x = 3000.
    fn foes() -> (Registry, Positions) {
        let mut r = reg();
        let mut pos = Positions::default();
        for (id, x) in [(7, 1000.0f32), (8, 3000.0)] {
            r.apply(
                0,
                &Event::AgentAdd {
                    id,
                    kind: AgentKind::Player,
                    prof: 2,
                    elite: 18,
                    species: 0,
                    team: 9,
                    subgroup: 0,
                    wvw_rank: 0,
                    wvw_rank_def: 0,
                },
            );
            let at = |x: f32| Event::Motion {
                id,
                kind: MotionKind::Position,
                xyz: [x.to_bits(), 0f32.to_bits(), 0f32.to_bits()],
            };
            pos.note(10_000, &at(x));
            // Both move on later: the match is by where they were at the tick.
            pos.note(12_000, &at(x + 2000.0));
        }
        (r, pos)
    }

    fn tick(dst: Endpoint) -> WireCondi {
        WireCondi {
            ids: [0, 0],
            t_unix_ms: 1_000_500,
            src: Endpoint::Player(":b.2".into()),
            dst,
            buff: 736,
            damage: 200,
            barrier: 20,
        }
    }

    #[test]
    fn outgoing_condi_names_enemies_by_build_and_place() {
        let (r, pos) = foes();
        let ev = |src, dst, value| Event::BuffDamage {
            src,
            dst,
            buff: 736,
            value,
            barrier: 20,
            stacks: 1,
        };
        assert_eq!(
            outgoing_condi(&r, &pos, 11_000, 5, &ev(1, 7, 200)),
            Some(WireCondi {
                ids: [1, 7],
                t_unix_ms: 5,
                src: Endpoint::Player(":a.1".into()),
                dst: Endpoint::Foe {
                    prof: 2,
                    elite: 18,
                    team: 9,
                    xyz: [1000, 0, 0]
                },
                buff: 736,
                damage: 200,
                barrier: 20,
            })
        );
        // A named target is named.
        assert_eq!(
            outgoing_condi(&r, &pos, 11_000, 5, &ev(1, 2, 200))
                .unwrap()
                .dst,
            Endpoint::Player(":b.2".into())
        );
        // Ticks taken, by others, zero or on oneself are not shared.
        assert_eq!(outgoing_condi(&r, &pos, 11_000, 5, &ev(7, 1, 200)), None);
        assert_eq!(outgoing_condi(&r, &pos, 11_000, 5, &ev(2, 7, 200)), None);
        assert_eq!(outgoing_condi(&r, &pos, 11_000, 5, &ev(1, 7, 0)), None);
        assert_eq!(outgoing_condi(&r, &pos, 11_000, 5, &ev(1, 1, 50)), None);
    }

    /// A tick on a gate's attack target is shared as a tick on the gate, so the receiver can
    /// match it by species.
    #[test]
    fn outgoing_condi_names_an_attack_target_by_its_gadget() {
        let (mut r, pos) = foes();
        r.apply(0, &gadget(50, 35209));
        r.apply(0, &gadget(51, 0));
        r.apply(0, &Event::AttackTarget { id: 51, parent: 50 });
        let ev = Event::BuffDamage {
            src: 1,
            dst: 51,
            buff: 737,
            value: 300,
            barrier: 0,
            stacks: 1,
        };
        let c = outgoing_condi(&r, &pos, 11_000, 5, &ev).unwrap();
        assert_eq!(
            (c.ids, c.dst),
            ([1, 50], Endpoint::Other { species: 35209 })
        );
    }

    #[test]
    fn incoming_condi_matches_the_nearest_foe_when_it_landed() {
        let (r, pos) = foes();
        let clock = (10_000, 1_000_000);
        let foe = |x| Endpoint::Foe {
            prof: 2,
            elite: 18,
            team: 9,
            xyz: [x, 0, 0],
        };
        // At 10_500 id 8 is at 3000: a peer seeing it near there names it.
        let got = incoming_condi(&r, &pos, ":b.2", &tick(foe(2900)), clock, 0);
        assert_eq!(
            got,
            Some((
                10_500,
                Event::RelayBuffDamage {
                    sender: 2,
                    src: 2,
                    dst: 8,
                    buff: 736,
                    value: 200,
                    barrier: 20,
                }
            ))
        );
        let dst = |x, floor| match incoming_condi(&r, &pos, ":b.2", &tick(foe(x)), clock, floor) {
            Some((_, Event::RelayBuffDamage { dst, .. })) => dst,
            other => panic!("{other:?}"),
        };
        assert_eq!(dst(1100, 0), 7);
        // Arriving late (floor 12_500) still matches where they were at 10_500.
        assert_eq!(dst(1100, 12_500), 7);
        // Nobody near, or another build: the tick still counts, with no target.
        assert_eq!(dst(2000, 0), 0);
        let other = Endpoint::Foe {
            prof: 3,
            elite: 18,
            team: 9,
            xyz: [1000, 0, 0],
        };
        assert!(matches!(
            incoming_condi(&r, &pos, ":b.2", &tick(other), clock, 0),
            Some((_, Event::RelayBuffDamage { dst: 0, .. }))
        ));
    }

    fn gadget(id: u32, species: u32) -> Event {
        Event::AgentAdd {
            id,
            kind: AgentKind::Gadget,
            prof: 0,
            elite: 0,
            species,
            team: 0,
            subgroup: 0,
            wvw_rank: 0,
            wvw_rank_def: 0,
        }
    }

    /// Siege of one kind: a tick on one of several catapults lands on one of them (the lowest
    /// id) rather than on no target; species 0 (attack targets) is never guessed.
    #[test]
    fn incoming_condi_on_one_of_several_alike() {
        let (mut r, pos) = foes();
        for (id, species) in [(31, 52579), (30, 52579), (40, 0), (41, 0)] {
            r.apply(0, &gadget(id, species));
        }
        let clock = (10_000, 1_000_000);
        let dst = |e| match incoming_condi(&r, &pos, ":b.2", &tick(e), clock, 0) {
            Some((_, Event::RelayBuffDamage { dst, .. })) => dst,
            other => panic!("{other:?}"),
        };
        assert_eq!(dst(Endpoint::Other { species: 52579 }), 30);
        assert_eq!(dst(Endpoint::Other { species: 0 }), 0);
        assert_eq!(dst(Endpoint::Other { species: 777 }), 0);
    }

    #[test]
    fn incoming_condi_only_from_the_senders_own() {
        let (r, pos) = foes();
        let clock = (10_000, 1_000_000);
        let foe = Endpoint::Foe {
            prof: 2,
            elite: 18,
            team: 9,
            xyz: [1000, 0, 0],
        };
        // :b.2 cannot report :a.1's ticks, nor :a.1 (the POV) its own.
        let theirs = WireCondi {
            src: Endpoint::Player(":a.1".into()),
            ..tick(foe.clone())
        };
        assert_eq!(incoming_condi(&r, &pos, ":b.2", &theirs, clock, 0), None);
        assert_eq!(
            incoming_condi(&r, &pos, ":a.1", &tick(foe.clone()), clock, 0),
            None
        );
        let zero = WireCondi {
            damage: 0,
            ..tick(foe)
        };
        assert_eq!(incoming_condi(&r, &pos, ":b.2", &zero, clock, 0), None);
    }

    #[test]
    fn positions_keep_a_short_history() {
        let mut pos = Positions::default();
        let at = |x: f32| Event::Motion {
            id: 1,
            kind: MotionKind::Position,
            xyz: [x.to_bits(), 0, 0],
        };
        for (t, x) in [(0, 0.0), (1_000, 1.0), (10_000, 10.0), (11_000, 11.0)] {
            pos.note(t, &at(x));
        }
        // Samples older than the window go, but the last one before it stays.
        assert_eq!(pos.at(1, 9_000).map(|p| p[0]), Some(1.0));
        assert_eq!(pos.at(1, 10_500).map(|p| p[0]), Some(10.0));
        assert_eq!(pos.at(1, 0).map(|p| p[0]), Some(1.0));
        pos.note(12_000, &Event::AgentRemove { id: 1 });
        assert_eq!(pos.at(1, 12_000), None);
    }

    #[test]
    fn pov_sender_ignored() {
        let r = reg();
        let h = wire(":b.2", ":a.1", 1_000_000);
        assert_eq!(incoming(&r, ":a.1", &h, (10_000, 1_000_000), 0), None);
    }

    /// `reg()` plus two NPCs of one species (ids 20 and 21).
    fn twins() -> Registry {
        let mut r = reg();
        for id in [20, 21] {
            r.apply(
                0,
                &Event::AgentAdd {
                    id,
                    kind: AgentKind::Npc,
                    prof: 0,
                    elite: 0,
                    species: 4242,
                    team: 0,
                    subgroup: 0,
                    wvw_rank: 0,
                    wvw_rank_def: 0,
                },
            );
        }
        r
    }

    // Two of a kind: by description alone the heal is ambiguous and dropped; the instance id
    // names the one.
    #[test]
    fn instance_id_picks_one_of_two_alike() {
        let r = twins();
        let h = WireHeal {
            dst: Endpoint::Other { species: 4242 },
            ..wire(":b.2", ":a.1", 1_000_000)
        };
        assert_eq!(incoming(&r, ":b.2", &h, (10_000, 1_000_000), 0), None);
        let h = WireHeal { ids: [2, 21], ..h };
        let (_, ev) = incoming(&r, ":b.2", &h, (10_000, 1_000_000), 0).unwrap();
        assert!(matches!(ev, Event::RelayHeal { src: 2, dst: 21, .. }), "{ev:?}");
    }

    // An id naming an agent that does not fit the description (a peer on another map, where
    // the ids mean other agents) is ignored: the description decides, as without ids.
    #[test]
    fn instance_id_that_does_not_fit_is_ignored() {
        let r = twins();
        let h = WireHeal {
            ids: [20, 21],
            ..wire(":b.2", ":a.1", 1_000_000)
        };
        let (_, ev) = incoming(&r, ":b.2", &h, (10_000, 1_000_000), 0).unwrap();
        assert!(matches!(ev, Event::RelayHeal { src: 2, dst: 1, .. }), "{ev:?}");
    }

    #[test]
    fn instance_id_names_an_enemy_player() {
        let (r, pos) = foes();
        // Far from both foes of that build: by place, nobody.
        let far = Endpoint::Foe {
            prof: 2,
            elite: 18,
            team: 9,
            xyz: [90_000, 0, 0],
        };
        let c = tick(far.clone());
        let (_, ev) = incoming_condi(&r, &pos, ":b.2", &c, (10_000, 1_000_000), 0).unwrap();
        assert!(matches!(ev, Event::RelayBuffDamage { dst: 0, .. }), "{ev:?}");
        let c = WireCondi { ids: [2, 8], ..tick(far) };
        let (_, ev) = incoming_condi(&r, &pos, ":b.2", &c, (10_000, 1_000_000), 0).unwrap();
        assert!(matches!(ev, Event::RelayBuffDamage { src: 2, dst: 8, .. }), "{ev:?}");
        // An id that is not a foe of that build: by place again.
        let near = Endpoint::Foe {
            prof: 2,
            elite: 18,
            team: 9,
            xyz: [1000, 0, 0],
        };
        let c = WireCondi { ids: [2, 1], ..tick(near) };
        let (_, ev) = incoming_condi(&r, &pos, ":b.2", &c, (10_000, 1_000_000), 0).unwrap();
        assert!(matches!(ev, Event::RelayBuffDamage { dst: 7, .. }), "{ev:?}");
    }
}
