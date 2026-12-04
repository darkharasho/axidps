//! The `.axlog`'s `TRGT` and `STAT` sections: the recorder's target over a fight, and each
//! player's core stats and gear attributes over it.
//!
//! Both name agents by the addr the fight's EVTC rows use ([`AgentAddrs`]: a player's lives
//! merged by account GUID share one), never by name. An id the log's agent table has no row
//! for gets no row of its own. The first row (the target, or per agent and kind) states the
//! value at the fight's start; after that, one row per change.

use axidps_evtc::Log;
use axidps_protocol::v2::Event;
use axlog_format::stats::{STAT_KIND_CORE, STAT_KIND_GEAR, STAT_KIND_GEAR_ALT, StatRow};
use axlog_format::target::TargetRow;

use crate::assemble::AgentAddrs;
use crate::processor::Fight;
use crate::registry::Registry;

/// A fight's `TRGT` and `STAT` rows; an empty list writes no section.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FightFacts {
    pub targets: Vec<TargetRow>,
    pub stats: Vec<StatRow>,
}

impl FightFacts {
    /// `log` is [`crate::assemble::build_log`]'s for `f` and `reg`.
    pub fn new(f: &Fight, reg: &Registry, log: &Log) -> Self {
        let addrs = AgentAddrs::new(f, reg, log);
        FightFacts {
            targets: pov_targets(f, &addrs),
            stats: agent_stats(f, &addrs),
        }
    }
}

/// The fight's events at or after its start, in time order.
fn events(f: &Fight) -> impl Iterator<Item = (u64, &Event)> {
    let mut evs: Vec<_> = f
        .events
        .iter()
        .map(|(t, ev)| ((*t).max(f.start_ms), ev))
        .collect();
    evs.sort_by_key(|(t, _)| *t);
    evs.into_iter()
}

/// The recorder's target over `f`: a row at the start when it had one, then one per change
/// (agent 0 = none). A target the log has no agent for counts as none.
pub fn pov_targets(f: &Fight, addrs: &AgentAddrs) -> Vec<TargetRow> {
    let mut rows = Vec::new();
    let mut held = 0;
    let mut set = |time: u64, id: u32| {
        let agent = match id {
            0 => 0,
            id => addrs.at(time, id).unwrap_or(0),
        };
        if agent != held {
            held = agent;
            rows.push(TargetRow { time, agent });
        }
    };
    set(f.start_ms, f.start_target);
    for (t, ev) in events(f) {
        if let Event::Target { id } = *ev {
            set(t, id);
        }
    }
    rows
}

/// Players' core stats (kind core) and gear attributes (gear, gear_alt) over `f`: per agent
/// and kind, a row at the start when known then, then one per change.
pub fn agent_stats(f: &Fight, addrs: &AgentAddrs) -> Vec<StatRow> {
    let mut rows: Vec<StatRow> = Vec::new();
    let mut last: std::collections::HashMap<(u64, u8), (u16, [i16; 12])> = Default::default();
    let mut set = |time: u64, id: u32, kind: u8, level: u16, attrs: [i16; 12]| {
        let Some(agent) = addrs.at(time, id) else {
            return;
        };
        if last.insert((agent, kind), (level, attrs)) != Some((level, attrs)) {
            rows.push(StatRow {
                time,
                agent,
                kind,
                level,
                attrs,
            });
        }
    };
    let gear_kind = |alt: u8| match alt {
        0 => Some(STAT_KIND_GEAR),
        1 => Some(STAT_KIND_GEAR_ALT),
        _ => None,
    };
    for (id, s) in f.condi.all_stats() {
        set(f.start_ms, id, STAT_KIND_CORE, s.level, s.attrs);
    }
    for (id, g) in f.condi.all_gear() {
        for (alt, attrs) in [(0, g.normal), (1, g.alt)] {
            if let (Some(kind), Some(attrs)) = (gear_kind(alt), attrs) {
                set(f.start_ms, id, kind, 0, attrs);
            }
        }
    }
    for (t, ev) in events(f) {
        match *ev {
            Event::CoreStats { id, level, attrs } => set(t, id, STAT_KIND_CORE, level, attrs),
            Event::GearAttrs { id, alt, attrs } => {
                if let Some(kind) = gear_kind(alt) {
                    set(t, id, kind, 0, attrs);
                }
            }
            _ => {}
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assemble::build_log;
    use crate::assemble::tests::{GUID_A, fight, guid, life, lived, strike, world};

    /// Squad player 1, enemy player 2 and NPC 3 of `world()`, all in the log.
    fn base(events: Vec<(u64, Event)>) -> (Fight, Registry) {
        let reg = world();
        let mut evs = vec![(1000, strike(1, 2, 10)), (1000, strike(1, 3, 10))];
        evs.extend(events);
        let mut f = fight(evs);
        f.start_snapshot = reg.live_agents().cloned().collect();
        (f, reg)
    }

    /// Player 50 joins the registry after the snapshot and appears only in `Target` and stats
    /// events: the registry has an addr for it, the log no agent.
    fn with_unlogged(mut reg: Registry) -> Registry {
        reg.apply(1500, &crate::registry::tests::add(50, 2));
        reg
    }

    fn facts(f: &Fight, reg: &Registry) -> (FightFacts, Log) {
        let log = build_log(f, reg);
        (FightFacts::new(f, reg, &log), log)
    }

    fn addr(log: &Log, reg: &Registry, id: u32) -> u64 {
        let a = reg.addr(id).unwrap();
        assert!(log.agents.iter().any(|x| x.addr == a), "{id} in the log");
        a
    }

    fn t(time: u64, agent: u64) -> TargetRow {
        TargetRow { time, agent }
    }

    fn attrs(power: i16) -> [i16; 12] {
        let mut a = [0; 12];
        a[1] = power;
        a
    }

    fn stat(time: u64, agent: u64, kind: u8, level: u16, power: i16) -> StatRow {
        StatRow {
            time,
            agent,
            kind,
            level,
            attrs: attrs(power),
        }
    }

    #[test]
    fn a_target_held_at_the_start_is_the_first_row() {
        let (mut f, reg) = base(vec![]);
        f.start_target = 2;
        let (x, log) = facts(&f, &reg);
        assert_eq!(x.targets, vec![t(f.start_ms, addr(&log, &reg, 2))]);
    }

    #[test]
    fn no_target_no_rows() {
        let (f, reg) = base(vec![(2000, Event::Target { id: 0 })]);
        assert_eq!(facts(&f, &reg).0, FightFacts::default());
    }

    /// A change and a clear each make a row; the same target again does not.
    #[test]
    fn target_changes_and_clears_make_rows() {
        let (mut f, reg) = base(vec![
            (2000, Event::Target { id: 3 }),
            (2500, Event::Target { id: 3 }),
            (3000, Event::Target { id: 0 }),
            (3500, Event::Target { id: 0 }),
            (4000, Event::Target { id: 2 }),
        ]);
        f.start_target = 2;
        let (x, log) = facts(&f, &reg);
        let (a2, a3) = (addr(&log, &reg, 2), addr(&log, &reg, 3));
        assert_eq!(
            x.targets,
            vec![t(1000, a2), t(2000, a3), t(3000, 0), t(4000, a2)]
        );
    }

    /// Review focus 4: a target with no agent in the log names nobody: it ends the held
    /// target, and makes no row when there was none.
    #[test]
    fn a_target_with_no_agent_row_is_none() {
        let (mut f, reg) = base(vec![
            (2000, Event::Target { id: 50 }),
            (3000, Event::Target { id: 2 }),
            (3500, Event::Target { id: 50 }),
            (4000, Event::Target { id: 2 }),
            (4500, Event::Target { id: 999 }),
        ]);
        f.start_target = 998;
        let reg = with_unlogged(reg);
        let (x, log) = facts(&f, &reg);
        let a2 = addr(&log, &reg, 2);
        assert!(reg.addr(50).is_some_and(|a| !log.agents.iter().any(|x| x.addr == a)));
        assert_eq!(
            x.targets,
            vec![t(3000, a2), t(3500, 0), t(4000, a2), t(4500, 0)]
        );
    }

    /// Stats known before the fight make one row at its start; the same values again make
    /// none, a change one more.
    #[test]
    fn core_stats_before_the_fight_then_a_change() {
        let (mut f, reg) = base(vec![
            (
                2000,
                Event::CoreStats {
                    id: 1,
                    level: 80,
                    attrs: attrs(1000),
                },
            ),
            (
                3000,
                Event::CoreStats {
                    id: 1,
                    level: 80,
                    attrs: attrs(1200),
                },
            ),
        ]);
        f.condi.apply(&Event::CoreStats {
            id: 1,
            level: 80,
            attrs: attrs(1000),
        });
        let (x, log) = facts(&f, &reg);
        let a1 = addr(&log, &reg, 1);
        assert_eq!(
            x.stats,
            vec![
                stat(1000, a1, STAT_KIND_CORE, 80, 1000),
                stat(3000, a1, STAT_KIND_CORE, 80, 1200),
            ]
        );
        assert!(x.targets.is_empty());
    }

    /// `GearAttrs` alt 0 and 1 are kinds gear and gear_alt (level 0); another alt is skipped.
    #[test]
    fn gear_attrs_are_gear_and_gear_alt() {
        let gear = |alt, power| Event::GearAttrs {
            id: 2,
            alt,
            attrs: attrs(power),
        };
        let (mut f, reg) = base(vec![
            (2000, gear(1, 300)),
            (2000, gear(2, 400)),
            (2500, gear(0, 100)),
        ]);
        f.condi.apply(&gear(0, 100));
        let (x, log) = facts(&f, &reg);
        let a2 = addr(&log, &reg, 2);
        assert_eq!(
            x.stats,
            vec![
                stat(1000, a2, STAT_KIND_GEAR, 0, 100),
                stat(2000, a2, STAT_KIND_GEAR_ALT, 0, 300),
            ]
        );
    }

    /// Review focus 4: stats of an id the log has no agent for are dropped.
    #[test]
    fn stats_with_no_agent_row_are_dropped() {
        let (mut f, reg) = base(vec![
            (
                2000,
                Event::CoreStats {
                    id: 50,
                    level: 80,
                    attrs: attrs(1),
                },
            ),
            (
                2000,
                Event::GearAttrs {
                    id: 999,
                    alt: 0,
                    attrs: attrs(1),
                },
            ),
        ]);
        f.condi.apply(&Event::CoreStats {
            id: 998,
            level: 80,
            attrs: attrs(1),
        });
        let reg = with_unlogged(reg);
        assert!(facts(&f, &reg).0.stats.is_empty());
    }

    /// Review focus 3: a player whose stats came under two instance ids (two lives, one
    /// account GUID) gets them on the one addr the log gives both lives; the same values
    /// under the new id make no row.
    #[test]
    fn lives_merged_by_guid_share_one_agent() {
        let mut reg = world();
        let core = |id, power| Event::CoreStats {
            id,
            level: 80,
            attrs: attrs(power),
        };
        let f = lived(
            &mut reg,
            vec![
                (1500, life(3913, 7, 66, 708, 0)),
                (1500, guid(3913, GUID_A)),
                (1550, core(3913, 900)),
                (1600, strike(3913, 1, 71)),
                (1700, Event::Target { id: 3913 }),
                (2000, Event::AgentRemove { id: 3913 }),
                (2500, life(3944, 8, 34, 708, 0)),
                (2500, guid(3944, GUID_A)),
                (2550, core(3944, 900)),
                (2600, strike(3944, 1, 72)),
                (2700, Event::Target { id: 3944 }),
                (3000, core(3944, 950)),
            ],
        );
        let (x, log) = facts(&f, &reg);
        let agent = x.stats[0].agent;
        assert_eq!(log.agents.iter().filter(|a| a.addr == agent).count(), 1);
        for old in [reg.addr(3913).unwrap(), reg.addr(3944).unwrap()] {
            assert_ne!(agent, old);
        }
        assert_eq!(
            x.stats,
            vec![
                stat(1550, agent, STAT_KIND_CORE, 80, 900),
                stat(3000, agent, STAT_KIND_CORE, 80, 950),
            ]
        );
        assert_eq!(x.targets, vec![t(1700, agent)]);
    }

    /// Review focus 4, over every row: each agent named is in the log's agent table.
    #[test]
    fn every_row_names_an_agent_of_the_log() {
        let (mut f, reg) = base(vec![
            (2000, Event::Target { id: 3 }),
            (2100, Event::Target { id: 50 }),
            (
                2200,
                Event::CoreStats {
                    id: 50,
                    level: 1,
                    attrs: attrs(1),
                },
            ),
            (
                2300,
                Event::GearAttrs {
                    id: 1,
                    alt: 0,
                    attrs: attrs(5),
                },
            ),
        ]);
        f.start_target = 2;
        let reg = with_unlogged(reg);
        let (x, log) = facts(&f, &reg);
        let known = |a: u64| log.agents.iter().any(|x| x.addr == a);
        assert_eq!(x.targets.len(), 3);
        assert!(x.targets.iter().all(|r| r.agent == 0 || known(r.agent)));
        assert_eq!(x.stats.len(), 1);
        assert!(x.stats.iter().all(|r| known(r.agent)));
    }
}
