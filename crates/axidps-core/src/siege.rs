//! Who on your side placed each new piece of WvW siege.
//!
//! A siege build site is a gadget whose owner (`Event::AgentMaster`) is the player who placed it.
//! No cast shows it, so the site itself is followed: a site first seen at its starting health,
//! next to an owner who was already there, was just thrown. Sites come into view for other
//! reasons too (a map load, walking up to one, coming back to one), and those aren't throws.
//!
//! Only your own team's throws are reported: never an enemy's, and none while a team is unknown.

use std::collections::HashMap;

use axidps_protocol::v2::{AgentKind, Event};

use crate::processor::Processor;
use crate::registry::Registry;
use crate::replay::Step;

/// The share of its health a build site starts with (x100): 10%. Less is a new one already under
/// fire; more is one being built.
const FRESH_PCT: u16 = 1000;
/// The owner was near you at least this long before the site: a site and its owner coming into
/// range together were there already.
const PRESENT_MS: u64 = 5_000;
/// Sites seen this soon after entering a map are the map's own, not throws.
const SETTLE_MS: u64 = 15_000;
/// A new site's name, health, owner and team arrive within this of it, or it is given up.
const PENDING_MS: u64 = 3_000;
/// A site out of range this long is forgotten: its id may be another site's by then.
const FORGET_MS: u64 = 600_000;
/// The poll sends a new gadget's health up to about a second before the gadget (it reads health
/// four times a second, identities once). Older than this, it is from the id's previous life.
const HEALTH_LEAD_MS: u64 = 2_500;

/// One piece of siege just thrown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Throw {
    /// When the site appeared (core time).
    pub t: u64,
    /// The player who placed it: in your squad, or on your team.
    pub owner: u32,
    /// The build site.
    pub site: u32,
    /// `ram`, `catapult`, `arrow-cart`, `trebuchet`, `ballista`, `golem` or `shield`.
    pub siege: &'static str,
}

/// The siege a build site's name stands for. Cannons, mortars and oil are the objective's own.
fn siege_of(name: &str) -> Option<&'static str> {
    Some(match name.strip_suffix(" Build Site")? {
        "Flame Ram" => "ram",
        "Catapult" => "catapult",
        "Arrow Cart" => "arrow-cart",
        "Trebuchet" => "trebuchet",
        "Ballista" => "ballista",
        "Siege Golem" => "golem",
        "Shield Generator" => "shield",
        _ => return None,
    })
}

/// A gadget in range.
#[derive(Debug)]
struct Gadget {
    added: u64,
    species: u32,
    /// Its first health in this life (x100).
    health: Option<u16>,
    /// It came with the history, or while the map settled.
    old: bool,
}

/// A site already judged, whether or not it was a throw.
type Seen = (u32, u32, &'static str);

#[derive(Debug, Default)]
pub struct SiegeWatch {
    /// The current map and its instance (shard), and when throws count from.
    map: Option<((u32, u32), u64)>,
    gadgets: HashMap<u32, Gadget>,
    /// Ids in `gadgets` still to be judged.
    pending: Vec<u32>,
    /// Players in range, and since when.
    players: HashMap<u32, u64>,
    /// The first health sent for an id in the last `HEALTH_LEAD_MS` or so: `(time, pct_x100)`.
    health: HashMap<u32, (u64, u16)>,
    /// Sites judged on this map, and when each left range (`None` = still here).
    seen: HashMap<Seen, Option<u64>>,
}

impl SiegeWatch {
    /// Call after `replay::apply(p, step)`, for every step: sites missed here would look new
    /// later.
    pub fn after_step(&mut self, p: &Processor, step: &Step) -> Vec<Throw> {
        let t = match *step {
            Step::Push(t, ref ev) => {
                self.event(t, ev, true);
                t
            }
            Step::Prime(t, ref ev) => {
                self.event(t, ev, false);
                t
            }
            Step::Tick(t) => t,
            _ => return Vec::new(),
        };
        if self.pending.is_empty() {
            return Vec::new();
        }
        self.judge(p.registry(), t)
    }

    fn event(&mut self, t: u64, ev: &Event, live: bool) {
        match *ev {
            // The DLL re-sends the same map every 10 s: only a different one starts over.
            Event::Map { map_id, shard, .. }
                if self.map.is_none_or(|(m, _)| m != (map_id, shard)) =>
            {
                *self = Self {
                    map: Some(((map_id, shard), if live { t + SETTLE_MS } else { 0 })),
                    ..Self::default()
                };
            }
            Event::AgentAdd {
                id,
                kind: AgentKind::Player,
                ..
            } => {
                self.players.entry(id).or_insert(t);
            }
            Event::AgentAdd {
                id,
                kind: AgentKind::Gadget,
                species,
                ..
            } => {
                match self.gadgets.get(&id) {
                    Some(g) if g.species == species => return,
                    // Another gadget took the id over.
                    Some(_) => self.remove(id, t),
                    None => {}
                }
                self.gadgets.insert(
                    id,
                    Gadget {
                        added: t,
                        species,
                        health: self
                            .health
                            .get(&id)
                            .filter(|h| h.0 + HEALTH_LEAD_MS >= t)
                            .map(|h| h.1),
                        old: !live || self.map.is_none_or(|(_, from)| t < from),
                    },
                );
                self.pending.push(id);
            }
            Event::Health { id, pct_x100, .. } => {
                let first = self.health.entry(id).or_insert((t, pct_x100));
                if first.0 + HEALTH_LEAD_MS < t {
                    *first = (t, pct_x100);
                }
                if let Some(g) = self.gadgets.get_mut(&id) {
                    g.health.get_or_insert(pct_x100);
                }
            }
            Event::AgentRemove { id } => {
                self.players.remove(&id);
                self.remove(id, t);
            }
            _ => {}
        }
    }

    /// The gadget left range, or its id went to another.
    fn remove(&mut self, id: u32, t: u64) {
        if self.gadgets.remove(&id).is_none() {
            return;
        }
        self.pending.retain(|&p| p != id);
        for (seen, left) in &mut self.seen {
            if seen.0 == id {
                left.get_or_insert(t);
            }
        }
    }

    /// Settle the pending sites that can be: each one is judged once.
    fn judge(&mut self, reg: &Registry, t: u64) -> Vec<Throw> {
        let mut out = Vec::new();
        for id in std::mem::take(&mut self.pending) {
            let Some(g) = self.gadgets.get(&id) else {
                continue;
            };
            let late = t.saturating_sub(g.added) > PENDING_MS;
            match self.judge_one(reg, id, g, late) {
                Judged::Wait if late => {}
                Judged::Wait => self.pending.push(id),
                Judged::NotSiege => {}
                Judged::Site { seen, throw } => {
                    let added = g.added;
                    let known = self
                        .seen
                        .insert(seen, None)
                        .is_some_and(|left| left.is_none_or(|l| added < l + FORGET_MS));
                    if throw && !known {
                        out.push(Throw {
                            t: added,
                            owner: seen.1,
                            site: id,
                            siege: seen.2,
                        });
                    }
                }
            }
        }
        out
    }

    fn judge_one(&self, reg: &Registry, id: u32, g: &Gadget, late: bool) -> Judged {
        let Some(site) = reg.agent(id).filter(|a| !a.character.is_empty()) else {
            return Judged::Wait;
        };
        let Some(siege) = siege_of(&site.character) else {
            return Judged::NotSiege;
        };
        let Some(owner) = site.master else {
            return Judged::Wait;
        };
        let team = |id: Option<u32>| {
            id.and_then(|id| reg.agent(id))
                .and_then(|a| a.team)
                .filter(|&t| t != 0)
        };
        let teams = team(reg.pov()).zip(team(Some(owner)));
        // Late, it is no throw, but it is remembered: it was already here.
        if (teams.is_none() || g.health.is_none()) && !late {
            return Judged::Wait;
        }
        let present = self
            .players
            .get(&owner)
            .is_some_and(|since| since + PRESENT_MS <= g.added);
        Judged::Site {
            seen: (id, owner, siege),
            throw: !late
                && !g.old
                && g.health.is_some_and(|h| h <= FRESH_PCT)
                && present
                && teams.is_some_and(|(mine, theirs)| mine == theirs),
        }
    }
}

enum Judged {
    /// Something about it isn't known yet.
    Wait,
    NotSiege,
    Site {
        seen: Seen,
        throw: bool,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::tests::{add, name_events};
    use crate::rules::WvwRules;
    use axidps_protocol::v2::NameField;

    const SITE: u32 = 50;
    const BALLISTA: &str = "Ballista Build Site";

    struct World {
        p: Processor,
        w: SiegeWatch,
    }

    impl World {
        fn step(&mut self, step: Step) -> Vec<Throw> {
            crate::replay::apply(&mut self.p, &step);
            self.w.after_step(&self.p, &step)
        }

        fn push(&mut self, t: u64, evs: &[Event]) -> Vec<Throw> {
            evs.iter()
                .flat_map(|e| self.step(Step::Push(t, *e)))
                .collect()
        }

        /// The site appears whole at `t`, in the order the DLL's poll sends it.
        fn throw(&mut self, id: u32, name: &str, owner: u32, t: u64) -> Vec<Throw> {
            self.push(t, &site(id, name, owner))
        }

        /// POV 1 and squad mate 4, ally 5 and enemy 20.
        fn people(&mut self, t: u64) {
            for id in [1, 4] {
                self.push(t, &[add(id, 1)]);
                let account = format!(":Alpha.{id:04}");
                self.push(t, &name_events(id, NameField::Account, &account));
            }
            self.push(t, &[Event::Pov { id: 1 }, player(5, 1), player(20, 2)]);
        }
    }

    fn world() -> World {
        let mut w = World {
            p: Processor::new(WvwRules::default()),
            w: SiegeWatch::default(),
        };
        w.push(0, &[map(38)]);
        w.people(0);
        w
    }

    fn map(map_id: u32) -> Event {
        Event::Map {
            map_id,
            map_type: 10,
            shard: 1,
            gw2_build: 1,
        }
    }

    fn agent(id: u32, kind: AgentKind, team: u32, species: u32) -> Event {
        Event::AgentAdd {
            id,
            kind,
            prof: if kind == AgentKind::Player { 2 } else { 0 },
            elite: 0,
            species,
            team,
            subgroup: 0,
            wvw_rank: 0,
            wvw_rank_def: 0,
        }
    }

    fn player(id: u32, team: u32) -> Event {
        agent(id, AgentKind::Player, team, 0)
    }

    fn health(id: u32, pct_x100: u16) -> Event {
        Event::Health {
            id,
            pct_x100,
            max: 149_400,
        }
    }

    fn name(id: u32, name: &str) -> Event {
        let evs = name_events(id, NameField::Character, name);
        assert_eq!(evs.len(), 1, "one chunk");
        evs[0]
    }

    fn gadget(id: u32, site_name: &str) -> Event {
        agent(id, AgentKind::Gadget, 0, site_name.len() as u32)
    }

    fn site(id: u32, site_name: &str, owner: u32) -> [Event; 4] {
        [
            health(id, 1000),
            Event::AgentMaster { id, master: owner },
            gadget(id, site_name),
            name(id, site_name),
        ]
    }

    #[test]
    fn a_squad_mates_throw_is_reported_once() {
        let mut w = world();
        assert_eq!(
            w.throw(SITE, BALLISTA, 4, 20_000),
            vec![Throw {
                t: 20_000,
                owner: 4,
                site: SITE,
                siege: "ballista"
            }]
        );
        let again = [health(SITE, 3000), gadget(SITE, BALLISTA)];
        assert!(w.push(25_000, &again).is_empty());
        assert!(w.throw(SITE, BALLISTA, 4, 30_000).is_empty());
    }

    #[test]
    fn every_kind_of_siege_is_named() {
        let kinds = [
            ("Flame Ram", "ram"),
            ("Catapult", "catapult"),
            ("Arrow Cart", "arrow-cart"),
            ("Trebuchet", "trebuchet"),
            ("Ballista", "ballista"),
            ("Siege Golem", "golem"),
            ("Shield Generator", "shield"),
        ];
        let mut w = world();
        for (i, (label, siege)) in (0u32..).zip(kinds) {
            let got = w.throw(SITE + i, &format!("{label} Build Site"), 4, 20_000);
            assert_eq!(got.iter().map(|t| t.siege).collect::<Vec<_>>(), [siege]);
        }
    }

    #[test]
    fn every_arrival_order_reports_once() {
        let s = site(SITE, BALLISTA, 4);
        let mut orders = 0;
        for a in 0..4 {
            for b in 0..4 {
                for c in 0..4 {
                    let d = 6usize.wrapping_sub(a + b + c);
                    let order = [a, b, c, d];
                    let mut sorted = order;
                    sorted.sort_unstable();
                    // A name never comes before its agent's add (2, then 3).
                    let at = |x| order.iter().position(|&o| o == x);
                    if sorted != [0, 1, 2, 3] || at(3) < at(2) {
                        continue;
                    }
                    orders += 1;
                    let mut w = world();
                    let mut got = vec![];
                    for (i, k) in (0u64..).zip(order) {
                        got.extend(w.push(20_000 + i * 100, &[s[k]]));
                    }
                    assert_eq!(got.len(), 1, "order {order:?}");
                }
            }
        }
        assert_eq!(orders, 12);
    }

    #[test]
    fn an_ally_counts_and_an_enemy_does_not() {
        let mut w = world();
        assert_eq!(w.throw(SITE, BALLISTA, 5, 20_000).len(), 1);
        assert!(w.throw(51, BALLISTA, 20, 20_000).is_empty());
    }

    #[test]
    fn a_late_team_is_waited_for() {
        for (late, n) in [(500, 1), (4_000, 0)] {
            let mut w = world();
            w.push(10_000, &[player(6, 0)]);
            let mut got = w.throw(SITE, BALLISTA, 6, 20_000);
            assert!(got.is_empty(), "team unknown");
            got.extend(w.push(20_000 + late, &[Event::Team { id: 6, team: 1 }]));
            got.extend(w.step(Step::Tick(30_000)));
            assert_eq!(got.len(), n, "team {late} ms late");
        }
    }

    #[test]
    fn nothing_while_your_own_team_is_unknown() {
        let mut w = world();
        w.push(10_000, &[Event::Team { id: 1, team: 0 }]);
        assert!(w.throw(SITE, BALLISTA, 4, 20_000).is_empty());
    }

    #[test]
    fn one_player_throwing_three_is_three() {
        let mut w = world();
        let got: Vec<_> = (0..3)
            .flat_map(|i| w.throw(SITE + i, BALLISTA, 4, 20_000 + u64::from(i) * 500))
            .collect();
        assert_eq!(got.len(), 3);
    }

    #[test]
    fn partly_built_or_primed_sites_are_old() {
        let mut w = world();
        let mut s = site(SITE, BALLISTA, 4);
        s[0] = health(SITE, 3000);
        assert!(w.push(20_000, &s).is_empty());
        for e in site(51, BALLISTA, 4) {
            assert!(w.step(Step::Prime(20_000, e)).is_empty());
        }
        // The DLL's re-push of a site core first saw in the history.
        assert!(w.throw(51, BALLISTA, 4, 25_000).is_empty());
    }

    #[test]
    fn nothing_while_the_map_settles() {
        let mut w = world();
        assert!(w.throw(SITE, BALLISTA, 4, 10_000).is_empty());
        assert_eq!(w.throw(51, BALLISTA, 4, 15_000).len(), 1);
    }

    #[test]
    fn a_map_known_from_the_history_is_settled() {
        let mut w = World {
            p: Processor::new(WvwRules::default()),
            w: SiegeWatch::default(),
        };
        w.step(Step::Prime(0, map(38)));
        w.people(0);
        assert_eq!(w.throw(SITE, BALLISTA, 4, 5_000).len(), 1);
    }

    #[test]
    fn walking_up_to_a_site_is_not_a_throw() {
        let mut w = world();
        w.push(19_500, &[player(7, 1)]);
        assert!(w.throw(SITE, BALLISTA, 7, 20_000).is_empty());
        // Nor is it one when you come back to it with its owner beside you.
        w.push(30_000, &[Event::AgentRemove { id: SITE }]);
        assert!(w.throw(SITE, BALLISTA, 7, 60_000).is_empty());
    }

    #[test]
    fn an_owner_out_of_range_did_not_just_throw() {
        let mut w = world();
        w.push(10_000, &[Event::AgentRemove { id: 4 }]);
        assert!(w.throw(SITE, BALLISTA, 4, 20_000).is_empty());
    }

    #[test]
    fn a_site_back_in_range_is_not_new() {
        for (away, n) in [(60_000, 0), (601_000, 1)] {
            let mut w = world();
            assert_eq!(w.throw(SITE, BALLISTA, 4, 20_000).len(), 1);
            w.push(30_000, &[Event::AgentRemove { id: SITE }]);
            assert_eq!(w.throw(SITE, BALLISTA, 4, 30_000 + away).len(), n);
        }
    }

    #[test]
    fn a_reused_id_is_a_new_throw() {
        // Removed first, and taken over without a removal.
        for removed in [true, false] {
            let mut w = world();
            w.throw(SITE, BALLISTA, 4, 20_000);
            if removed {
                w.push(30_000, &[Event::AgentRemove { id: SITE }]);
            }
            let got = w.throw(SITE, "Flame Ram Build Site", 4, 40_000);
            assert_eq!(got.iter().map(|t| t.siege).collect::<Vec<_>>(), ["ram"]);
        }
    }

    #[test]
    fn the_same_map_again_forgets_nothing() {
        let mut w = world();
        w.throw(SITE, BALLISTA, 4, 20_000);
        w.push(30_000, &[Event::AgentRemove { id: SITE }, map(38)]);
        assert!(w.throw(SITE, BALLISTA, 4, 50_000).is_empty());
        w.push(60_000, &[map(96)]);
        w.people(60_000);
        assert_eq!(w.throw(SITE, BALLISTA, 4, 76_000).len(), 1);
    }

    #[test]
    fn emplacements_are_ignored() {
        let mut w = world();
        for (i, n) in (0u32..).zip(["Cannon", "Master Cannon", "Mortar", "Burning Oil"]) {
            let got = w.throw(SITE + i, &format!("{n} Build Site"), 4, 20_000);
            assert!(got.is_empty(), "{n}");
        }
    }

    /// The poll reads health four times a second and names agents once a second, so a site's
    /// health comes a second or so before the site (seen in recordings: 1003 to 1009 ms), and
    /// building may have begun in between.
    #[test]
    fn health_sent_well_before_the_site_counts() {
        let mut w = world();
        let s = site(SITE, BALLISTA, 4);
        w.push(20_000, &s[..2]);
        w.push(20_750, &[health(SITE, 1400)]);
        assert_eq!(w.push(21_009, &s[2..]).len(), 1);
        // Another life's health, long before, says nothing about this one.
        w.push(30_000, &[health(51, 1000)]);
        assert!(w.push(40_000, &site(51, BALLISTA, 4)[1..]).is_empty());
    }

    #[test]
    fn another_instance_of_the_map_starts_over() {
        let mut w = world();
        w.throw(SITE, BALLISTA, 4, 20_000);
        let mut other = map(38);
        if let Event::Map { shard, .. } = &mut other {
            *shard = 2;
        }
        w.push(60_000, &[other]);
        w.people(60_000);
        assert!(w.throw(51, BALLISTA, 4, 70_000).is_empty(), "settling");
        assert_eq!(w.throw(SITE, BALLISTA, 4, 76_000).len(), 1);
    }

    /// Recorded: a ram placed under fire was first read at 9.19% to 9.95%.
    #[test]
    fn a_site_hit_before_it_was_read_is_still_a_throw() {
        let mut w = world();
        let mut s = site(SITE, BALLISTA, 4);
        s[0] = health(SITE, 919);
        assert_eq!(w.push(20_000, &s).len(), 1);
    }

    /// Recorded: standing sites came into view 2 to 4 s after their owners.
    #[test]
    fn an_owner_seen_a_few_seconds_before_the_site_did_not_just_throw() {
        for (lead, n) in [(2_011, 0), (4_022, 0), (6_046, 1)] {
            let mut w = world();
            w.push(30_000 - lead, &[player(7, 1)]);
            assert_eq!(w.throw(SITE, BALLISTA, 7, 30_000).len(), n, "{lead} ms");
        }
    }

    /// The DLL's re-send of what stands on the map leaves out health.
    #[test]
    fn a_site_whose_health_never_came_is_remembered() {
        let mut w = world();
        assert!(w.push(20_000, &site(SITE, BALLISTA, 4)[1..]).is_empty());
        w.step(Step::Tick(24_000));
        w.push(30_000, &[Event::AgentRemove { id: SITE }]);
        assert!(w.throw(SITE, BALLISTA, 4, 60_000).is_empty());
    }
}
