//! Past fights read back from saved logs, as the feed pieces the live meter writes (`players`,
//! `timeline`, `healing`, `detail`), so every overlay window can show them unchanged.
//!
//! Core saves two files per fight: the `.zevtc` (EVTC, for uploads and other tools) and beside
//! it a `.axilog`, our own record: the live meter's numbers frozen at the fight's end, so a past
//! fight shows exactly what live did, unbounded by what EVTC can carry. A log without one (older
//! ones, other builds) is parsed and analyzed with axilog instead.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, Read};
use std::path::Path;

use axilog_core::analysis::buffs::{BOON_IDS, BoonTimeline};
use axilog_core::analysis::condition_catalog::{CONDITION_SKILL_IDS, is_condition_damage_based};
use axilog_core::analysis::damage::{
    InstidRegistry, is_health_damage_result, pet_credit_events_with_skill,
};
use axilog_core::analysis::{Metrics, analyze, dist_outcomes, healing, support};
use axilog_core::evtc::{
    AGENT_SIZE, EVENT_SIZE_REV1, HEADER_SIZE, RawAgent, RawEvent, RawLog, SKILL_SIZE, buff_remove,
    decode_agents, decode_events, decode_header, decode_raw, sc,
};
use axilog_core::model::resolve;
use serde_json::{Value, json};

use crate::boons::SQUAD_BOONS;
use crate::live::BUCKET_MS;

/// Longest timeline kept (buckets): an hour, as live.
const MAX_BUCKETS: usize = 3600;
/// Skills listed per direction in `detail`, as live.
const DETAIL_SKILLS: usize = 60;
/// Casts listed in `detail`, as live.
const MAX_CASTS: usize = 4000;

/// What the past-fights list shows about a log.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Summary {
    /// The fight's end, wall time (unix ms).
    pub end_unix_ms: u64,
    pub duration_ms: u64,
    pub map: u32,
    pub name: Option<String>,
    /// A boss log's result: "kill" or "fail" (`None` when it isn't a boss log, or its end
    /// says neither).
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "de_result")]
    pub result: FightResult,
}

/// [`Summary::result`]'s type. An alias, so serde doesn't take the `'static` for a borrow.
pub type FightResult = Option<&'static str>;

/// One of the `result` strings back as itself; anything else as `None`.
pub(crate) fn result_str(s: &str) -> Option<&'static str> {
    ["kill", "fail"].into_iter().find(|r| *r == s)
}

fn de_result<'de, D: serde::Deserializer<'de>>(d: D) -> Result<FightResult, D::Error> {
    let s: Option<String> = serde::Deserialize::deserialize(d)?;
    Ok(s.as_deref().and_then(result_str))
}

/// One log, analyzed: the feed pieces, ready to send.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct LogView {
    pub(crate) summary: Summary,
    pub(crate) rows: Vec<Value>,
    pub(crate) timeline: Value,
    pub(crate) healing: Value,
    pub(crate) details: HashMap<String, Detail>,
    /// Who fought, by team (`Around::fight_record`), for the plugins' players feed; null in a log
    /// saved before 1.7.16 or read from its events.
    #[serde(default)]
    pub(crate) around: Value,
}

/// One player's Details window, apart from the selected skill or boon.
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Detail {
    pub(crate) base: Value,
    pub(crate) buckets: usize,
    /// Per skill, (bucket, amount) in bucket order: damage dealt and healing given.
    pub(crate) skill_out: HashMap<u32, Vec<(u32, u64)>>,
    pub(crate) skill_heal: HashMap<u32, Vec<(u32, u64)>>,
    /// Per boon, its stack count steps (ms into the fight, count).
    #[serde(default)]
    pub(crate) boons: BTreeMap<u32, Vec<(u64, u32)>>,
    /// Per boon, its uptime per bucket (ms; stack-ms for Might and Stability), when known
    /// outright (the live meter's own); it wins over `boons`.
    #[serde(default)]
    pub(crate) boon_up: BTreeMap<u32, Vec<u64>>,
    /// Skills shown under another skill's row (same name, see skill_merge): skill -> row ID.
    #[serde(default)]
    pub(crate) merged: BTreeMap<u32, u32>,
}

/// The first line of a `.axilog`: our own record of a fight, saved beside its `.zevtc`.
const AXILOG_MAGIC: &[u8] = b"AXILOG 1\n";

/// The `.axilog` beside a `.zevtc`: its time, without the `_axidps` the `.zevtc` needs beside
/// other loggers (`20261129-201500_axidps.zevtc` -> `20261129-201500.axilog`).
pub fn axilog_path(zevtc: &Path) -> std::path::PathBuf {
    let stem = zevtc.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let stem = stem.strip_suffix("_axidps").unwrap_or(stem);
    zevtc.with_file_name(format!("{stem}.axilog"))
}

fn invalid(e: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

impl LogView {
    /// Read, decode and analyze the log at `path`.
    pub fn open(path: &Path) -> io::Result<LogView> {
        // Each source that fails, for any reason, hands over to the next.
        let axlog = crate::axlog_out::find_axlog(path);
        if let Ok(v) = read_axlog_view(&axlog) {
            return Ok(v);
        }
        // Our own record, when the fight was saved with one: the live meter's numbers.
        if let Ok(v) = read_axilog(&axilog_path(path)) {
            return Ok(v);
        }
        // An `.axlog` without a (readable) `VIEW` is still a log: analyze it, else the `.zevtc`.
        let mut v = match std::fs::read(&axlog).map(|b| Self::from_bytes(&b)) {
            Ok(Ok(v)) => v,
            _ => Self::from_bytes(&std::fs::read(path)?)?,
        };
        if v.summary.end_unix_ms == 0 {
            v.summary.end_unix_ms = name_time(path).unwrap_or(0);
        }
        Ok(v)
    }

    /// [`LogView::open`] for a log already in memory.
    pub fn from_bytes(bytes: &[u8]) -> io::Result<LogView> {
        let raw = decode_raw(bytes).map_err(invalid)?;
        Ok(build(&raw))
    }

    pub fn set_end_unix_ms(&mut self, t: u64) {
        self.summary.end_unix_ms = t;
    }

    pub fn set_around(&mut self, v: Value) {
        self.around = v;
    }

    pub fn summary(&self) -> Summary {
        self.summary.clone()
    }

    /// The feed's fight pieces: `fight`, `players`, `timeline`, `healing` and `detail` (the
    /// account's breakdown, with `detail_skill`'s damage and healing per bucket, or a boon's
    /// uptime; null when the account isn't in the log).
    pub fn feed(&self, detail: Option<&str>, detail_skill: Option<u32>) -> Value {
        let d = detail.map_or(Value::Null, |a| self.detail(a, detail_skill));
        json!({
            "fight": {"duration_ms": self.summary.duration_ms, "map": self.summary.map,
                "name": self.summary.name},
            "players": self.rows,
            "timeline": self.timeline,
            "healing": self.healing,
            "detail": d,
        })
    }

    /// `account`'s breakdown with `skill`'s chart line; null when the account isn't in the log.
    pub fn detail(&self, account: &str, skill: Option<u32>) -> Value {
        self.details.get(account).map_or(Value::Null, |d| d.value(skill))
    }
}

impl Detail {
    pub(crate) fn value(&self, skill: Option<u32>) -> Value {
        let mut v = self.base.clone();
        let dense = |m: &HashMap<u32, Vec<(u32, u64)>>, id: u32| {
            let mut out = vec![0u64; self.buckets];
            let linked = self
                .merged
                .iter()
                .filter(|&(_, &r)| r == id)
                .map(|(&k, _)| k);
            for k in std::iter::once(id).chain(linked) {
                for &(i, n) in m.get(&k).into_iter().flatten() {
                    out[i as usize] += n;
                }
            }
            out
        };
        v["skill"] = skill.map_or(Value::Null, |id| {
            json!({"id": id, "out": dense(&self.skill_out, id), "heal": dense(&self.skill_heal, id)})
        });
        v["boon"] = skill
            .filter(|b| SQUAD_BOONS.contains(b))
            .map_or(Value::Null, |b| {
                if let Some(up) = self.boon_up.get(&b) {
                    return json!({"id": b, "up": up});
                }
                let intensity = BOON_IDS.iter().any(|&(id, _, i)| id == b && i);
                let end = self.buckets as u64 * BUCKET_MS;
                let mut up = vec![0u64; self.buckets];
                let steps = self.boons.get(&b).map_or(&[][..], Vec::as_slice);
                for (k, &(t, c)) in steps.iter().enumerate() {
                    let until = steps.get(k + 1).map_or(end, |s| s.0).min(end);
                    let weight = if intensity {
                        u64::from(c)
                    } else {
                        u64::from(c > 0)
                    };
                    let mut at = t;
                    while weight > 0 && at < until {
                        let i = (at / BUCKET_MS) as usize;
                        let edge = ((i as u64 + 1) * BUCKET_MS).min(until);
                        up[i] += (edge - at) * weight;
                        at = edge;
                    }
                }
                json!({"id": b, "up": up})
            });
        v
    }
}

/// Who a player row is.
struct Who {
    rep: u64,
    name: String,
    account: String,
    prof: u32,
    elite: u32,
    group: u8,
    me: bool,
}

/// Damage per bucket, one player, one way.
#[derive(Default)]
struct Series {
    out: Vec<u64>,
    inc: Vec<u64>,
    out_condi: Vec<u64>,
    strips: Vec<u64>,
    cleanses: Vec<u64>,
    heal_out: Vec<u64>,
    heal_in: Vec<u64>,
}

/// Healing one way: by skill (healing, barrier, hits), and by the other player.
#[derive(Default)]
struct Heals {
    healing: u64,
    barrier: u64,
    skills: BTreeMap<u32, (u64, u64, u32)>,
    peers: BTreeMap<u64, (u64, u64)>,
}

/// Who a condition remove-all row counts as a cleanse OF OTHERS for, by
/// axilog's rule (`support::apply`), or `None` when it isn't one. Since
/// axilog 1.28 (Elite Insights 3.32+) a minion's removal is its master's,
/// so the remover is the minion's master when its `dst_master_instid`
/// resolves, else the remover itself. Self-cleanses (owner is the credited
/// player) and recipients outside the real squad (`real_players`) don't
/// count, matching `support.cleanses`.
fn cleanse_credit(
    e: &RawEvent,
    registry: &InstidRegistry,
    rep: &impl Fn(u64) -> u64,
    real_players: &BTreeSet<u64>,
) -> Option<u64> {
    let remover = match e.dst_master_instid {
        0 => rep(e.dst_agent),
        m => registry.resolve_at(m, e.time).map_or_else(|| rep(e.dst_agent), rep),
    };
    (rep(e.src_agent) != remover && real_players.contains(&e.src_agent)).then_some(remover)
}

fn build(raw: &RawLog) -> LogView {
    let enc = resolve(raw);
    let m = analyze(&enc, raw);
    let summary = {
        let mut s = Scan::new(&raw.agents, raw.header.boss_id);
        for e in &raw.events {
            s.event(e);
        }
        s.finish()
    };
    let t0 = raw.log_start_ms();
    let duration_ms = enc.duration_ms;
    let n = (duration_ms.div_ceil(BUCKET_MS) as usize).min(MAX_BUCKETS);
    let bucket = |t: u64| -> Option<usize> {
        let i = (t.saturating_sub(t0) / BUCKET_MS) as usize;
        (i < MAX_BUCKETS && n > 0).then(|| i.min(n - 1))
    };

    let registry = InstidRegistry::build(raw);
    let squad: BTreeSet<u64> = enc
        .players
        .iter()
        .flat_map(|p| p.agent_addrs.iter().copied())
        .collect();
    let enemies: BTreeSet<u64> = enc
        .enemies
        .iter()
        .flat_map(|e| e.agent_addrs.iter().copied())
        .collect();
    let addr_to_rep: BTreeMap<u64, u64> = enc
        .players
        .iter()
        .flat_map(|p| p.agent_addrs.iter().map(move |&a| (a, p.agent_addr)))
        .collect();
    let rep = |a: u64| addr_to_rep.get(&a).copied().unwrap_or(a);
    let (agent_team, pov) = axilog_core::wvw::resolve_teams(raw);
    let friendly_team = pov.and_then(|a| agent_team.get(&a).copied());
    let pov_rep = pov.map(rep);
    let agents: HashMap<u64, &RawAgent> = raw.agents.iter().map(|a| (a.addr, a)).collect();
    let log_names: HashMap<u32, &str> =
        raw.skills.iter().map(|s| (s.id, s.name.as_str())).collect();
    let skill_name = |id: u32| -> String {
        let n = crate::assemble::skill_name(id);
        if n.is_empty() {
            log_names
                .get(&id)
                .map_or_else(String::new, |s| s.trim_end_matches('\0').to_owned())
        } else {
            n.to_owned()
        }
    };

    // The squad's rows: squad players and the POV, one per account.
    let mut whos: Vec<(usize, Who)> = Vec::new();
    for (i, p) in enc.players.iter().enumerate() {
        let me = pov.is_some_and(|a| p.agent_addrs.contains(&a));
        if !p.in_squad && !me {
            continue;
        }
        let a = agents.get(&p.agent_addr);
        let (character, account, _) = a.map(|a| a.name_parts()).unwrap_or_default();
        whos.push((
            i,
            Who {
                rep: p.agent_addr,
                name: character,
                account,
                prof: a.map_or(0, |a| a.prof),
                elite: a.map_or(0, |a| a.is_elite),
                group: p.subgroup,
                me,
            },
        ));
    }
    let shown: HashMap<u64, usize> = whos
        .iter()
        .enumerate()
        .map(|(k, (_, w))| (w.rep, k))
        .collect();

    // Damage per bucket and per skill per bucket, by axilog's damage predicate (direct strikes
    // and ticks on enemies, plus pets' and minions' credited to their master).
    let mut series: Vec<Series> = (0..whos.len())
        .map(|_| Series {
            out: vec![0; n],
            inc: vec![0; n],
            out_condi: vec![0; n],
            strips: vec![0; n],
            cleanses: vec![0; n],
            heal_out: vec![0; n],
            heal_in: vec![0; n],
        })
        .collect();
    let mut skill_out: Vec<HashMap<u32, BTreeMap<u32, u64>>> =
        (0..whos.len()).map(|_| HashMap::new()).collect();
    let mut credit = |series: &mut Vec<Series>, owner: u64, t: u64, skill: u32, dmg: u64| {
        let (Some(&k), Some(i)) = (shown.get(&rep(owner)), bucket(t)) else {
            return;
        };
        series[k].out[i] += dmg;
        if is_condition_damage_based(skill) {
            series[k].out_condi[i] += dmg;
        }
        *skill_out[k]
            .entry(skill)
            .or_default()
            .entry(i as u32)
            .or_default() += dmg;
    };
    for e in &raw.events {
        if e.is_statechange != 0
            || e.is_activation != 0
            || e.is_buffremove != 0
            || !is_health_damage_result(e.result)
        {
            continue;
        }
        let dmg = if e.buff == 1 {
            e.buff_dmg.max(0) as u64
        } else {
            e.value.max(0) as u64
        };
        if dmg == 0 {
            continue;
        }
        if squad.contains(&e.src_agent) && enemies.contains(&e.dst_agent) {
            credit(&mut series, e.src_agent, e.time, e.skillid, dmg);
        }
        if squad.contains(&e.dst_agent)
            && let (Some(&k), Some(i)) = (shown.get(&rep(e.dst_agent)), bucket(e.time))
        {
            series[k].inc[i] += dmg;
        }
    }
    for (t, owner, _, dmg, skill) in
        pet_credit_events_with_skill(raw, &registry, &squad, friendly_team, &agent_team)
    {
        credit(&mut series, owner, t, skill, dmg);
    }

    // Healing, from axilog's attributed heal rows (one copy per heal, sharers reconciled).
    let mut given: Vec<Heals> = (0..whos.len()).map(|_| Heals::default()).collect();
    let mut received: Vec<Heals> = (0..whos.len()).map(|_| Heals::default()).collect();
    let mut skill_heal: Vec<HashMap<u32, BTreeMap<u32, u64>>> =
        (0..whos.len()).map(|_| HashMap::new()).collect();
    let mut pov_out: BTreeMap<u64, (u64, u64)> = BTreeMap::new();
    let mut pov_in: BTreeMap<u64, (u64, u64)> = BTreeMap::new();
    for h in healing::attributed_events(raw, &registry, &squad, &addr_to_rep) {
        let (heal, bar) = if h.is_barrier {
            (0, h.amount)
        } else {
            (h.amount, 0)
        };
        let add = |e: &mut (u64, u64)| {
            e.0 += heal;
            e.1 += bar;
        };
        let i = bucket(h.time);
        for (giver, who, peer, list) in [
            (true, h.healer_rep, h.target_rep, &mut given),
            (false, h.target_rep, h.healer_rep, &mut received),
        ] {
            let Some(&k) = shown.get(&who) else { continue };
            let x = &mut list[k];
            x.healing += heal;
            x.barrier += bar;
            let s = x.skills.entry(h.skill_id).or_default();
            s.0 += heal;
            s.1 += bar;
            s.2 += 1;
            add(x.peers.entry(peer).or_default());
            if let Some(i) = i {
                let s = &mut series[k];
                let v = if giver {
                    &mut s.heal_out
                } else {
                    &mut s.heal_in
                };
                v[i] += h.amount;
                if giver {
                    *skill_heal[k]
                        .entry(h.skill_id)
                        .or_default()
                        .entry(i as u32)
                        .or_default() += h.amount;
                }
            }
        }
        if Some(h.healer_rep) == pov_rep {
            add(pov_out.entry(h.target_rep).or_default());
        }
        if Some(h.target_rep) == pov_rep {
            add(pov_in.entry(h.healer_rep).or_default());
        }
    }

    // Strips (axilog's list) and cleanses of others (axilog's rule), per buff and bucket.
    let mut strips: Vec<BTreeMap<u32, u64>> = (0..whos.len()).map(|_| BTreeMap::new()).collect();
    let mut cleanses: Vec<BTreeMap<u32, u64>> = (0..whos.len()).map(|_| BTreeMap::new()).collect();
    for (who, list) in support::outgoing_boon_strips(raw, &enemies, &addr_to_rep, &registry) {
        let Some(&k) = shown.get(&who) else { continue };
        for (t, buff, _) in list {
            *strips[k].entry(buff).or_default() += 1;
            if let Some(i) = bucket(t) {
                series[k].strips[i] += 1;
            }
        }
    }
    let real_players: BTreeSet<u64> = enc
        .players
        .iter()
        .filter(|p| p.subgroup != 0)
        .flat_map(|p| p.agent_addrs.iter().copied())
        .collect();
    let post_era = raw.header.is_post_buff_rework();
    // Downs, deaths and rallies of the shown players.
    let mut states: Vec<Vec<(u64, &'static str)>> = (0..whos.len()).map(|_| Vec::new()).collect();
    let mut last_state: HashMap<u64, u8> = HashMap::new();
    for e in &raw.events {
        let remove_all = if post_era {
            e.is_statechange == sc::BUFF_REMOVE_ALL
        } else {
            e.is_statechange == 0 && e.is_activation == 0 && e.is_buffremove == buff_remove::ALL
        };
        if remove_all && CONDITION_SKILL_IDS.contains(&e.skillid) {
            if let Some(who) = cleanse_credit(e, &registry, &rep, &real_players)
                && let Some(&k) = shown.get(&who)
            {
                *cleanses[k].entry(e.skillid).or_default() += 1;
                if let Some(i) = bucket(e.time) {
                    series[k].cleanses[i] += 1;
                }
            }
            continue;
        }
        let s = match e.is_statechange {
            sc::CHANGE_UP => "up",
            sc::CHANGE_DEAD => "dead",
            sc::CHANGE_DOWN => "down",
            _ => continue,
        };
        let Some(&k) = shown.get(&rep(e.src_agent)) else {
            continue;
        };
        if last_state.insert(e.src_agent, e.is_statechange) == Some(e.is_statechange) {
            continue;
        }
        states[k].push((e.time.saturating_sub(t0), s));
    }

    let outcomes = dist_outcomes::build_with_registry(
        raw,
        &registry,
        &squad,
        &enemies,
        &addr_to_rep,
        friendly_team,
        &agent_team,
    );
    let log_end = raw.events.last().map_or(0, |e| e.time);
    let window_ms = log_end.saturating_sub(t0) as f64;

    let per_s = |n: u64| {
        if duration_ms == 0 {
            0.0
        } else {
            (n as f64 * 10_000.0 / duration_ms as f64).round() / 10.0
        }
    };
    let who_of = |addr: u64| -> (String, String, u32, u32) {
        if let Some(&k) = shown.get(&addr) {
            let w = &whos[k].1;
            return (w.name.clone(), w.account.clone(), w.prof, w.elite);
        }
        match agents.get(&addr) {
            Some(a) if a.is_player() => {
                let (c, acc, _) = a.name_parts();
                (c, acc, a.prof, a.is_elite)
            }
            Some(a) => (a.name_parts().0, String::new(), 0, 0),
            None => Default::default(),
        }
    };

    let mut rows: Vec<(u64, Value)> = Vec::new();
    let mut details = HashMap::new();
    for (k, (i, w)) in whos.iter().enumerate() {
        let p = &m.players[*i];
        let power: u64 = p
            .skill_damage
            .outgoing
            .iter()
            .filter(|s| !is_condition_damage_based(s.skill_id))
            .map(|s| s.total)
            .sum();
        let damage = p.damage_total;
        let (g, r) = (&given[k], &received[k]);
        let heal_full = w.me || p.healing.runs_extension;
        let boons = boon_totals(&m, w.rep, window_ms);
        let mut row = json!({
            "name": w.name,
            "account": w.account,
            "prof": w.prof,
            "elite": w.elite,
            "spec": crate::names::spec_name(w.prof, w.elite),
            "group": w.group,
            "me": w.me,
            "damage": damage,
            "power": power,
            "condi": damage.saturating_sub(power),
            "condi_est": 0,
            "dps": per_s(damage),
            "downs": p.downs_dealt,
            "kills": p.kills_dealt,
            "deaths": p.deaths,
            "downed": p.downs_taken,
            "taken": p.damage_taken,
            "strips": p.support.strips,
            "cleanses": p.support.cleanses,
            "cleanses_self": p.support.cleanses_self,
            "strips_npc": p.support.strips_arcdps_by_minion,
            "cleanses_npc": p.support.cleanses_arcdps_by_minion,
            "down_contrib": p.downs_contribution.damage,
            "cc": p.cc_applied,
            "breakbar": p.defenses.breakbar_damage_dealt as f64 / 10.0,
            "blocked": p.defenses.blocked_count,
            "evaded": p.defenses.evaded_count,
            "missed": p.defenses.missed_count,
            "invulned": p.defenses.invulned_count,
            "mitigated": p.defenses.blocked_count + p.defenses.evaded_count + p.defenses.invulned_count,
            "interrupted": p.defenses.interrupted_count,
            "healing": g.healing,
            "barrier": g.barrier,
            "hps": per_s(g.healing + g.barrier),
            "bps": per_s(g.barrier),
            "healing_in": r.healing,
            "barrier_in": r.barrier,
            "heal_full": heal_full,
        });
        if !boons.is_empty() {
            row["boons"] = Value::Object(boons);
        }
        rows.push((damage, row));

        // The Details window.
        let empty = dist_outcomes::DistOutcomes::default();
        let oc = outcomes.get(&w.rep).unwrap_or(&empty);
        let mut casts: Vec<(u64, u32)> = p
            .rotation
            .iter()
            .flat_map(|r| {
                r.casts
                    .iter()
                    .map(move |c| (c.cast_time_ms.max(0) as u64, r.skill_id))
            })
            .filter(|c| c.1 != 0)
            .collect();
        casts.sort_by_key(|c| c.0);
        casts.truncate(MAX_CASTS);
        let mut amounts: BTreeMap<u32, u64> = BTreeMap::new();
        for s in p.skill_damage.outgoing.iter().chain(&p.skill_damage.taken) {
            *amounts.entry(s.skill_id).or_default() += s.total;
        }
        for o in oc.outgoing.iter().chain(&oc.taken) {
            amounts.entry(o.skill_id).or_default();
        }
        for (&id, &(h, b, _)) in g.skills.iter().chain(&r.skills) {
            *amounts.entry(id).or_default() += h + b;
        }
        let alias = &crate::skill_merge::aliases(&amounts, &casts, skill_name);
        crate::skill_merge::alias_casts(&mut casts, alias);
        let list = |dmg: &[axilog_core::analysis::skill_damage::SkillEntry],
                    oc: &[dist_outcomes::SkillOutcomes]| {
            let mut by: BTreeMap<
                u32,
                (
                    Option<&axilog_core::analysis::skill_damage::SkillEntry>,
                    Option<&dist_outcomes::SkillOutcomes>,
                ),
            > = BTreeMap::new();
            for s in dmg {
                by.entry(s.skill_id).or_default().0 = Some(s);
            }
            for o in oc {
                by.entry(o.skill_id).or_default().1 = Some(o);
            }
            let rows: Vec<Value> = by
                .into_iter()
                .filter(|(_, (d, o))| {
                    d.is_some_and(|d| d.total > 0)
                        || o.is_some_and(|o| {
                            o.blocked + o.evaded + o.interrupted + o.invulned + o.missed > 0
                        })
                })
                .map(|(id, (d, o))| {
                    let total = d.map_or(0, |d| d.total);
                    let condi = is_condition_damage_based(id) || o.is_some_and(|o| o.indirect);
                    let mut row = json!({"id": id, "name": skill_name(id), "damage": total,
                        "hits": d.map_or(0, |d| d.hits), "condi": condi});
                    for (key, n) in [
                        ("min", d.map_or(0, |d| d.min)),
                        ("max", d.map_or(0, |d| d.max)),
                        ("crit", d.map_or(0, |d| u64::from(d.crit_hits))),
                        ("glance", o.map_or(0, |o| u64::from(o.glance))),
                        ("block", o.map_or(0, |o| u64::from(o.blocked))),
                        ("evade", o.map_or(0, |o| u64::from(o.evaded))),
                        ("interrupt", o.map_or(0, |o| u64::from(o.interrupted))),
                        ("absorb", o.map_or(0, |o| u64::from(o.invulned))),
                        ("miss", o.map_or(0, |o| u64::from(o.missed))),
                    ] {
                        if n > 0 {
                            row[key] = json!(n);
                        }
                    }
                    row
                })
                .collect();
            let mut v = crate::skill_merge::merge_rows(rows, alias);
            v.sort_by_key(|r| std::cmp::Reverse(r["damage"].as_u64().unwrap_or(0)));
            v.truncate(DETAIL_SKILLS);
            v
        };
        let heal_list = |h: &Heals| {
            let rows: Vec<Value> = h
                .skills
                .iter()
                .map(|(&id, &(healing, barrier, hits))| {
                    json!({"id": id, "name": skill_name(id), "healing": healing, "barrier": barrier, "hits": hits})
                })
                .collect();
            let mut v = crate::skill_merge::merge_rows(rows, alias);
            let amount =
                |r: &Value| r["healing"].as_u64().unwrap_or(0) + r["barrier"].as_u64().unwrap_or(0);
            v.sort_by_key(|r| std::cmp::Reverse(amount(r)));
            v.truncate(DETAIL_SKILLS);
            v
        };
        let peer_list = |h: &Heals| {
            let mut v: Vec<(&u64, &(u64, u64))> = h.peers.iter().collect();
            v.sort_by_key(|(_, (h, b))| std::cmp::Reverse(h + b));
            v.truncate(DETAIL_SKILLS);
            v.into_iter()
                .map(|(&addr, &(healing, barrier))| {
                    let (name, account, prof, elite) = who_of(addr);
                    json!({"name": name, "account": account, "prof": prof,
                        "spec": crate::names::spec_name(prof, elite), "healing": healing, "barrier": barrier})
                })
                .collect::<Vec<_>>()
        };
        let removed_list = |m: &BTreeMap<u32, u64>| {
            let mut v: Vec<(&u32, &u64)> = m.iter().collect();
            v.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
            v.into_iter()
                .map(|(&id, &n)| json!({"id": id, "name": crate::assemble::skill_name(id), "count": n}))
                .collect::<Vec<_>>()
        };
        let s = &series[k];
        let base = json!({
            "account": w.account,
            "name": w.name,
            "prof": w.prof,
            "spec": crate::names::spec_name(w.prof, w.elite),
            "bucket_ms": BUCKET_MS,
            "out": s.out,
            "in": s.inc,
            "skills_out": list(&p.skill_damage.outgoing, &oc.outgoing),
            "skills_in": list(&p.skill_damage.taken, &oc.taken),
            "states": states[k].iter().map(|&(at, s)| json!([at, s])).collect::<Vec<_>>(),
            "casts": casts.iter().map(|&(at, id)| json!([at, id])).collect::<Vec<_>>(),
            "skill": null,
            "boon": null,
            "out_condi": s.out_condi,
            "heal_full": heal_full,
            "heal_out": s.heal_out,
            "heal_in": s.heal_in,
            "heals": heal_list(g),
            "heals_in": heal_list(r),
            "heal_targets": peer_list(g),
            "heal_sources": peer_list(r),
            "strip_series": s.strips,
            "cleanse_series": s.cleanses,
            "strips": removed_list(&strips[k]),
            "cleanses": removed_list(&cleanses[k]),
        });
        let sparse = |m: &mut HashMap<u32, BTreeMap<u32, u64>>| {
            std::mem::take(m)
                .into_iter()
                .map(|(id, b)| (id, b.into_iter().collect::<Vec<_>>()))
                .collect::<HashMap<_, _>>()
        };
        let boons: BTreeMap<u32, Vec<(u64, u32)>> = SQUAD_BOONS
            .iter()
            .filter_map(|&b| {
                let tl: &BoonTimeline = m.boons.get(&(w.rep, b))?;
                Some((
                    b,
                    tl.states
                        .iter()
                        .map(|&(t, c)| (t.saturating_sub(t0), c))
                        .collect(),
                ))
            })
            .collect();
        let merged = crate::skill_merge::row_links(
            &base,
            skill_out[k]
                .keys()
                .chain(skill_heal[k].keys())
                .copied()
                .collect::<Vec<_>>(),
            skill_name,
        );
        details.entry(w.account.clone()).or_insert(Detail {
            base,
            buckets: n,
            skill_out: sparse(&mut skill_out[k]),
            skill_heal: sparse(&mut skill_heal[k]),
            merged,
            boons,
            boon_up: BTreeMap::new(),
        });
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.0));
    let rows: Vec<Value> = rows.into_iter().map(|r| r.1).collect();

    let (mut out, mut inc) = (vec![0u64; n], vec![0u64; n]);
    for s in &series {
        for (o, v) in out.iter_mut().zip(&s.out) {
            *o += v;
        }
        for (o, v) in inc.iter_mut().zip(&s.inc) {
            *o += v;
        }
    }
    let timeline = json!({"bucket_ms": BUCKET_MS, "out": out, "in": inc});

    let pov_list = |m: &BTreeMap<u64, (u64, u64)>| {
        let mut v: Vec<(&u64, &(u64, u64))> = m.iter().collect();
        v.sort_by_key(|(_, (h, b))| std::cmp::Reverse(h + b));
        v.into_iter()
            .map(|(&addr, &(healing, barrier))| {
                let (name, _, prof, elite) = who_of(addr);
                json!({"name": name, "prof": prof, "elite": elite, "me": Some(addr) == pov_rep,
                    "healing": healing, "barrier": barrier})
            })
            .collect::<Vec<_>>()
    };
    let healing = json!({"out": pov_list(&pov_out), "in": pov_list(&pov_in)});

    LogView {
        summary,
        rows,
        timeline,
        healing,
        details,
        around: Value::Null,
    }
}

/// A player's boons as the feed carries them: `{"<id>": [up, self, group, squad]}` in ms
/// (stack-ms for intensity boons), from axilog's uptime and generation over the log's span.
fn boon_totals(m: &Metrics, rep: u64, window_ms: f64) -> serde_json::Map<String, Value> {
    let mut out = serde_json::Map::new();
    for &(id, _, intensity) in BOON_IDS.iter() {
        let ms = |pct: f64| -> u64 {
            let v = if intensity {
                pct * window_ms
            } else {
                pct / 100.0 * window_ms
            };
            v.round().max(0.0) as u64
        };
        let up = m.boon_uptime.get(&(rep, id)).map_or(0, |u| {
            ms(if intensity {
                u.avg_stacks
            } else {
                u.presence_pct
            })
        });
        let g = m
            .boon_generation
            .get(&(rep, id))
            .copied()
            .unwrap_or_default();
        let v = [up, ms(g.self_pct), ms(g.group_pct), ms(g.squad_pct)];
        if v.iter().any(|&n| n > 0) {
            out.insert(id.to_string(), json!(v));
        }
    }
    out
}

/// What the summary needs from a log, gathered one event at a time (so [`summary_of`] can
/// stream the file).
struct Scan {
    /// Squad players (a subgroup in the agent table): addr -> account.
    squad: HashMap<u64, String>,
    first: Option<u64>,
    last: u64,
    pov: Option<u64>,
    map: Option<u32>,
    start_unix: Option<u64>,
    end_unix: Option<u64>,
    /// The first squad player to show a commander tag.
    commander: Option<u64>,
    /// Positions of the squad and the POV.
    pos: HashMap<u64, Vec<[f32; 2]>>,
    /// The header boss id.
    boss_id: u16,
}

impl Scan {
    fn new(agents: &[RawAgent], boss_id: u16) -> Scan {
        let squad = agents
            .iter()
            .filter(|a| a.is_player())
            .filter_map(|a| {
                let (_, account, sub) = a.name_parts();
                (sub.unwrap_or(0) != 0).then_some((a.addr, account))
            })
            .collect();
        Scan {
            squad,
            first: None,
            last: 0,
            pov: None,
            map: None,
            start_unix: None,
            end_unix: None,
            commander: None,
            pos: HashMap::new(),
            boss_id,
        }
    }

    fn event(&mut self, e: &RawEvent) {
        self.first.get_or_insert(e.time);
        self.last = e.time;
        match e.is_statechange {
            sc::POINT_OF_VIEW => self.pov = Some(e.src_agent),
            sc::MAP_ID => {
                self.map.get_or_insert(e.src_agent as u32);
            }
            sc::LOG_START => {
                self.start_unix.get_or_insert(u64::from(e.value as u32));
            }
            sc::LOG_END => self.end_unix = Some(u64::from(e.value as u32)),
            // A commander tag going up.
            sc::MARKER
                if e.buff == 1
                    && e.value != 0
                    && self.commander.is_none()
                    && self.squad.contains_key(&e.src_agent) =>
            {
                self.commander = Some(e.src_agent);
            }
            sc::POSITION
                if self.squad.contains_key(&e.src_agent) || self.pov == Some(e.src_agent) =>
            {
                let b = e.dst_agent.to_le_bytes();
                let x = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                let y = f32::from_le_bytes([b[4], b[5], b[6], b[7]]);
                self.pos.entry(e.src_agent).or_default().push([x, y]);
            }
            _ => {}
        }
    }

    /// The summary; `end_unix_ms` 0 when the log carries no wall time.
    fn finish(self) -> Summary {
        let duration_ms = self.last.saturating_sub(self.first.unwrap_or(0));
        let map = self.map.unwrap_or(0);
        let gather = |f: &dyn Fn(u64) -> bool| -> Vec<[f32; 2]> {
            let mut keys: Vec<&u64> = self.pos.keys().filter(|&&a| f(a)).collect();
            keys.sort();
            keys.into_iter()
                .flat_map(|a| self.pos[a].iter().copied())
                .collect()
        };
        let mut pts = Vec::new();
        if let Some(account) = self.commander.and_then(|c| self.squad.get(&c)) {
            pts = gather(&|a| self.squad.get(&a) == Some(account));
        }
        if pts.is_empty() {
            pts = gather(&|a| self.squad.contains_key(&a));
        }
        if pts.is_empty() {
            pts = gather(&|a| self.pov == Some(a));
        }
        // A boss log is named after its encounter; a WvW or map log after where it was.
        let name = match crate::encounters::by_id(self.boss_id) {
            Some(e) => Some(e.name.to_string()),
            None => crate::fight_name::name(map, crate::fight_name::median(&mut pts)),
        };
        let end_unix_ms = match (self.end_unix, self.start_unix) {
            (Some(s), _) if s > 0 => s * 1000,
            (_, Some(s)) if s > 0 => s * 1000 + duration_ms,
            _ => 0,
        };
        Summary {
            end_unix_ms,
            duration_ms,
            map,
            name,
            result: None,
        }
    }
}

/// The local time in a log's file name (`YYYYMMDD-HHMMSS...`), as unix ms.
fn name_time(path: &Path) -> Option<u64> {
    use chrono::TimeZone;
    let stem = path.file_name()?.to_str()?;
    let t = chrono::NaiveDateTime::parse_from_str(stem.get(..15)?, "%Y%m%d-%H%M%S").ok()?;
    let local = chrono::Local.from_local_datetime(&t).earliest()?;
    u64::try_from(local.timestamp_millis()).ok()
}

/// Save `v` as a `.axilog` at `path`: the magic line, the summary as one JSON line (so the
/// list reads it alone), then the whole view as gzipped JSON. Written atomically.
#[cfg(test)]
pub fn write_axilog(path: &Path, v: &LogView) -> io::Result<()> {
    use std::io::Write;
    let mut out = AXILOG_MAGIC.to_vec();
    serde_json::to_writer(&mut out, &v.summary).map_err(invalid)?;
    out.push(b'\n');
    let mut gz = flate2::write::GzEncoder::new(out, flate2::Compression::default());
    serde_json::to_writer(&mut gz, v).map_err(invalid)?;
    let out = gz.finish()?;
    let tmp = path.with_extension("axilog.tmp");
    let res = std::fs::File::create(&tmp)
        .and_then(|mut f| {
            f.write_all(&out)?;
            f.sync_all()
        })
        .and_then(|()| std::fs::rename(&tmp, path));
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

fn axilog_head(r: &mut impl io::BufRead) -> io::Result<Summary> {
    let mut magic = vec![0u8; AXILOG_MAGIC.len()];
    r.read_exact(&mut magic)?;
    if magic != AXILOG_MAGIC {
        return Err(invalid("not an axilog"));
    }
    let mut line = String::new();
    r.read_line(&mut line)?;
    serde_json::from_str(&line).map_err(invalid)
}

/// The view saved in the `.axilog` at `path`.
pub fn read_axilog(path: &Path) -> io::Result<LogView> {
    let mut r = io::BufReader::new(std::fs::File::open(path)?);
    let summary = axilog_head(&mut r)?;
    let mut v: LogView =
        serde_json::from_reader(flate2::read::GzDecoder::new(r)).map_err(invalid)?;
    v.summary = summary;
    Ok(v)
}

/// The list's summary from an `.axlog`'s `META`; `None` unless it has both wall times.
/// `boss_id` is the log's header boss id, when known.
fn meta_summary(m: &axlog_format::Meta, boss_id: Option<u16>) -> Option<Summary> {
    let (start, end) = (m.start_unix_ms?, m.end_unix_ms?);
    Some(Summary {
        end_unix_ms: end,
        duration_ms: end.saturating_sub(start),
        map: m.map_id.unwrap_or(0),
        name: m.fight_name.clone(),
        result: fight_result(m.end_reason.as_deref(), boss_id),
    })
}

/// A boss log's result from its end reason (a processor `EndReason` string) and header boss
/// id: "kill" for a success, "fail" for a wipe or reset. A WvW or map log has none, nor does
/// a reward-ended encounter that wasn't won (its reward only comes once a week or day, so a
/// repeat kill can end as a reset).
fn fight_result(end_reason: Option<&str>, boss_id: Option<u16>) -> FightResult {
    if boss_id.is_some_and(is_map_log) {
        return None;
    }
    let reward = boss_id
        .and_then(crate::encounters::by_id)
        .is_some_and(|e| e.end == crate::encounters::End::Reward);
    match end_reason? {
        "success" => Some("kill"),
        "wipe" | "reset" if !reward => Some("fail"),
        _ => None,
    }
}

/// A WvW or map log's header boss id (not an encounter's).
fn is_map_log(boss_id: u16) -> bool {
    boss_id == axidps_evtc::BOSS_ID_WVW || boss_id == axidps_evtc::BOSS_ID_INSTANCE
}

/// The header boss id in an `.axlog`'s `HEAD`.
fn axlog_boss_id(r: &mut io::BufReader<std::fs::File>) -> Option<u16> {
    let head = axlog_format::read_section_from(r, axlog_format::file::HEAD_ID).ok()??;
    axlog_format::tables::decode_head(&head).ok().map(|(h, _)| h.boss_id)
}

/// The summary in an `.axlog`'s `META` (and its result from `HEAD`'s boss id).
fn axlog_summary(r: &mut io::BufReader<std::fs::File>) -> io::Result<Summary> {
    let meta = axlog_format::read_meta_from(r).map_err(invalid)?;
    meta_summary(&meta, axlog_boss_id(r)).ok_or_else(|| invalid("no wall times in META"))
}

/// The view saved in the `.axlog` at `path` (its `VIEW`), with the summary from its `META` when
/// that has one, so the list and the feed agree.
fn read_axlog_view(path: &Path) -> io::Result<LogView> {
    let mut r = io::BufReader::new(std::fs::File::open(path)?);
    let bytes = axlog_format::read_section_from(&mut r, crate::axlog_out::VIEW_ID)
        .map_err(invalid)?
        .ok_or_else(|| invalid("no VIEW"))?;
    let mut v: LogView = serde_json::from_slice(&bytes).map_err(invalid)?;
    if let Ok(s) = axlog_summary(&mut r) {
        v.summary = s;
    }
    Ok(v)
}

/// [`LogView::summary`] for the log at `path` without analyzing it: from its `.axlog` `META` or
/// `.axilog` when it has one, else the file is streamed and only the agent table and a few kinds
/// of rows are kept. A `META` without a `fight_name` (the fight had no frozen view) doesn't
/// answer: the later sources can still work a name out.
pub fn summary_of(path: &Path) -> io::Result<Summary> {
    if let Ok(f) = std::fs::File::open(crate::axlog_out::find_axlog(path))
        && let Ok(s) = axlog_summary(&mut io::BufReader::new(f))
        && s.name.is_some()
    {
        return Ok(s);
    }
    if let Ok(f) = std::fs::File::open(axilog_path(path))
        && let Ok(s) = axilog_head(&mut io::BufReader::new(f))
    {
        return Ok(s);
    }
    let f = io::BufReader::with_capacity(1 << 16, std::fs::File::open(path)?);
    let mut s = scan_zevtc(f)?.finish();
    if s.end_unix_ms == 0 {
        s.end_unix_ms = name_time(path).unwrap_or(0);
    }
    Ok(s)
}

/// Unwrap a `.zevtc` (a zip with one entry, a bare deflate stream, or a raw EVTC) and scan it.
fn scan_zevtc(mut r: impl Read) -> io::Result<Scan> {
    let mut head = [0u8; 4];
    r.read_exact(&mut head)?;
    if &head == b"EVTC" {
        return scan_evtc(io::Cursor::new(head).chain(r));
    }
    if &head == b"PK\x03\x04" {
        let mut h = [0u8; 26];
        r.read_exact(&mut h)?;
        let method = u16::from_le_bytes([h[4], h[5]]);
        let csize = u64::from(u32::from_le_bytes([h[14], h[15], h[16], h[17]]));
        let skip = u64::from(u16::from_le_bytes([h[22], h[23]]))
            + u64::from(u16::from_le_bytes([h[24], h[25]]));
        io::copy(&mut (&mut r).take(skip), &mut io::sink())?;
        let data: Box<dyn Read> = if csize > 0 {
            Box::new(r.take(csize))
        } else {
            Box::new(r)
        };
        return match method {
            0 => scan_evtc(data),
            8 => scan_evtc(flate2::read::DeflateDecoder::new(data)),
            m => Err(invalid(format!("unsupported zip method {m}"))),
        };
    }
    scan_evtc(flate2::read::DeflateDecoder::new(
        io::Cursor::new(head).chain(r),
    ))
}

fn scan_evtc(mut r: impl Read) -> io::Result<Scan> {
    let mut header = [0u8; HEADER_SIZE];
    r.read_exact(&mut header)?;
    let h = decode_header(&header).map_err(invalid)?;
    if h.revision != 1 {
        return Err(invalid(format!("unsupported evtc revision {}", h.revision)));
    }
    let mut count = [0u8; 4];
    r.read_exact(&mut count)?;
    let n = u32::from_le_bytes(count) as usize;
    let mut buf = vec![0u8; n * AGENT_SIZE];
    r.read_exact(&mut buf)?;
    let agents = decode_agents(&buf, n).map_err(invalid)?;
    r.read_exact(&mut count)?;
    let skills = u64::from(u32::from_le_bytes(count)) * SKILL_SIZE as u64;
    io::copy(&mut (&mut r).take(skills), &mut io::sink())?;
    let mut scan = Scan::new(&agents, h.boss_id);
    drop(agents);
    const BATCH: usize = 4096;
    buf.resize(BATCH * EVENT_SIZE_REV1, 0);
    let mut filled = 0;
    loop {
        let got = r.read(&mut buf[filled..])?;
        filled += got;
        let whole = filled / EVENT_SIZE_REV1;
        if whole > 0 && (filled == buf.len() || got == 0) {
            for e in decode_events(&buf, whole).map_err(invalid)? {
                scan.event(&e);
            }
            buf.copy_within(whole * EVENT_SIZE_REV1..filled, 0);
            filled -= whole * EVENT_SIZE_REV1;
        }
        if got == 0 {
            break;
        }
    }
    Ok(scan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assemble::build_log;
    use crate::live::LiveStats;
    use crate::processor::{FightOutcome, Processor};
    use crate::registry::tests::{add, name_events};
    use crate::replay::{Step, apply};
    use crate::rules::WvwRules;
    use axidps_protocol::v2::{AgentKind, AgentState, Event, MotionKind, NameField};

    /// A remove-all row: `remover` took `skill` off `owner`, with the
    /// remover's master instid set when it's a minion. Era-agnostic: only
    /// the credit rule is under test.
    fn raw_event() -> RawEvent {
        RawEvent {
            time: 0, src_agent: 0, dst_agent: 0, value: 0, buff_dmg: 0, overstack: 0,
            skillid: 0, src_instid: 0, dst_instid: 0, src_master_instid: 0,
            dst_master_instid: 0, iff: 0, buff: 0, result: 0, is_activation: 0,
            is_buffremove: 0, is_ninety: 0, is_fifty: 0, is_moving: 0, is_statechange: 0,
            is_flanking: 0, is_shields: 0, is_offcycle: 0, pad: 0,
        }
    }

    fn removal(owner: u64, remover: u64, master_instid: u16) -> RawEvent {
        RawEvent {
            time: 100,
            src_agent: owner,
            dst_agent: remover,
            dst_master_instid: master_instid,
            skillid: CONDITION_SKILL_IDS[0],
            ..raw_event()
        }
    }

    /// Player 1 registered at instid 11, so a minion with master 11 is theirs.
    fn registry_with_player_1() -> InstidRegistry {
        let seed = RawEvent { src_agent: 1, src_instid: 11, dst_agent: 9, ..raw_event() };
        InstidRegistry::build(&RawLog {
            header: axilog_core::evtc::RawHeader { build: "20260114".into(), revision: 1, boss_id: 1 },
            agents: vec![],
            skills: vec![],
            events: vec![seed],
            guid_map: vec![],
        })
    }

    /// axilog 1.28 (EI 3.32+): a minion's cleanse is its master's. The log
    /// view's own cleanse list must credit the same player axilog's
    /// `support.cleanses` does, or the two disagree on screen.
    #[test]
    fn a_minion_cleanse_credits_its_master() {
        let reg = registry_with_player_1();
        let real: BTreeSet<u64> = [1, 2].into_iter().collect();
        let rep = |a: u64| a;
        // Pet (300) of player 1 cleanses player 2: player 1's cleanse.
        assert_eq!(cleanse_credit(&removal(2, 300, 11), &reg, &rep, &real), Some(1));
        // Pet of player 1 cleanses player 1: a self-cleanse, not "of others".
        assert_eq!(cleanse_credit(&removal(1, 300, 11), &reg, &rep, &real), None);
        // A player cleansing another player, unchanged.
        assert_eq!(cleanse_credit(&removal(2, 1, 0), &reg, &rep, &real), Some(1));
        // Recipient isn't a real squad player: not counted.
        assert_eq!(cleanse_credit(&removal(5, 1, 0), &reg, &rep, &real), None);
    }

    const ENEMY: u32 = 2;
    const NPC: u32 = 3;

    fn named(id: u32, group: u8) -> Vec<Event> {
        let mut v = vec![add(id, group)];
        v.extend(name_events(id, NameField::Character, &format!("Char {id}")));
        v.extend(name_events(
            id,
            NameField::Account,
            &format!(":Alpha.{id:04}"),
        ));
        v
    }

    fn strike(src: u32, dst: u32, skill: u32, value: i32, result: u8) -> Event {
        Event::Strike {
            src,
            dst,
            skill,
            value,
            overstack: 0,
            result,
        }
    }

    fn pos(id: u32, x: f32, y: f32) -> Event {
        Event::Motion {
            id,
            kind: MotionKind::Position,
            xyz: [x.to_bits(), y.to_bits(), 0],
        }
    }

    /// A short WvW fight on EBG: squad players 1 (POV) and 4 hit enemy player 2 and an NPC;
    /// 1 downs and kills 2, 2 downs 4. Returns the live feed at its end and its log.
    fn fight() -> (Value, Vec<u8>) {
        let (live, log, _) = fight_with(None);
        (live, log)
    }

    /// [`fight`] with `skill` picked in the Details window, and the live meter's own record.
    fn fight_with(skill: Option<u32>) -> (Value, Vec<u8>, LogView) {
        let mut steps = Vec::new();
        let mut push = |t: u64, e: Event| steps.push(Step::Push(t, e));
        for e in named(1, 3).into_iter().chain(named(4, 2)) {
            push(0, e);
        }
        let foe = |id, kind, team| Event::AgentAdd {
            id,
            kind,
            prof: 2,
            elite: 0,
            species: if kind == AgentKind::Npc { 77 } else { 0 },
            team,
            subgroup: 0,
            wvw_rank: 0,
            wvw_rank_def: 0,
        };
        push(0, foe(ENEMY, AgentKind::Player, 2));
        push(0, foe(NPC, AgentKind::Npc, 9));
        push(0, Event::Pov { id: 1 });
        push(
            0,
            Event::Map {
                map_id: 38,
                map_type: 11,
                shard: 0,
                gw2_build: 1,
            },
        );
        push(
            1000,
            Event::Combat {
                id: 1,
                in_combat: true,
            },
        );
        // Stonemist Castle, on the EBG canvas.
        let (x, y) = (
            -35914.0 + 370.0 / 716.0 * 73728.0,
            39114.0 - 435.0 / 750.0 * 73728.0,
        );
        for t in 0..20u64 {
            let at = 1000 + t * 500;
            push(
                at,
                strike(1, ENEMY, 5, 100 + t as i32, if t % 3 == 0 { 1 } else { 0 }),
            );
            push(at + 10, strike(4, ENEMY, 6, 50, 0));
            push(at + 20, strike(4, NPC, 6, 30, 0));
            push(at + 30, strike(ENEMY, 4, 7, 40, 0));
            push(at + 40, pos(1, x, y));
            push(at + 40, pos(4, x + 10.0, y));
            push(
                at + 50,
                Event::CastStart {
                    agent: 1,
                    target: ENEMY,
                    skill: 5,
                    kind: 1,
                    x: 0,
                },
            );
        }
        push(6000, strike(ENEMY, 4, 7, 0, 9));
        push(
            6000,
            Event::State {
                id: 4,
                state: AgentState::Down,
            },
        );
        push(
            7000,
            Event::State {
                id: 4,
                state: AgentState::Up,
            },
        );
        push(10_600, strike(1, ENEMY, 5, 0, 9));
        push(
            10_600,
            Event::State {
                id: ENEMY,
                state: AgentState::Down,
            },
        );
        push(11_000, strike(1, ENEMY, 5, 0, 8));
        push(
            11_000,
            Event::State {
                id: ENEMY,
                state: AgentState::Dead,
            },
        );
        steps.push(Step::Tick(60_000));
        steps.push(Step::Flush);

        let mut p = Processor::new(WvwRules {
            min_squad: 1,
            min_duration_ms: 0,
            ..WvwRules::default()
        });
        let mut l = LiveStats::new();
        l.set_detail(Some(":Alpha.0001".into()));
        l.set_detail_skill(skill);
        let (mut log, mut frozen) = (None, None);
        for s in &steps {
            let o = apply(&mut p, s);
            l.after_step(&p, s, o.as_ref());
            if let Some(FightOutcome::Ended { fight, registry }) = &o {
                log = Some(axidps_evtc::encode(&build_log(fight, registry)));
                frozen = l.take_frozen();
            }
        }
        (
            l.snapshot(p.registry(), 0),
            log.expect("the fight ended"),
            frozen.expect("the live meter froze it"),
        )
    }

    #[test]
    fn the_record_is_named_by_its_time_alone() {
        assert_eq!(
            axilog_path(Path::new("/l/20261129-201500_axidps.zevtc")),
            Path::new("/l/20261129-201500.axilog")
        );
        assert_eq!(axilog_path(Path::new("x.zevtc")), Path::new("x.axilog"));
    }

    #[test]
    fn our_own_record_reads_back_exactly_as_live_showed_it() {
        for pick in [None, Some(5), Some(6), Some(crate::boons::SQUAD_BOONS[0])] {
            let (live, _, frozen) = fight_with(pick);
            let dir = std::env::temp_dir().join(format!(
                "axidps-axilog-{}-{}",
                std::process::id(),
                pick.unwrap_or(0)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            let zevtc = dir.join("20261118-200601_axidps.zevtc");
            let mut frozen = frozen;
            frozen.set_end_unix_ms(1_700_000_000_000);
            write_axilog(&axilog_path(&zevtc), &frozen).unwrap();
            // The `.zevtc` itself isn't there: the `.axilog` alone answers.
            let v = LogView::open(&zevtc).unwrap();
            let s = summary_of(&zevtc).unwrap();
            assert_eq!(s, v.summary());
            assert_eq!(s.end_unix_ms, 1_700_000_000_000);
            assert_eq!(s.name.as_deref(), Some("EBG: Stonemist Castle"));
            let f = v.feed(Some(":Alpha.0001"), pick);
            for k in ["players", "timeline", "healing", "detail"] {
                assert_eq!(f[k], live[k], "{k} with {pick:?} picked");
            }
            assert_eq!(f["fight"]["duration_ms"], live["fight"]["duration_ms"]);
            assert_eq!(f["fight"]["map"], live["fight"]["map"]);
            assert_eq!(f["fight"]["name"], live["fight"]["name"]);
            assert!(v.feed(Some(":Alpha.0004"), None)["detail"].is_object());
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    fn row<'a>(v: &'a Value, name: &str) -> &'a Value {
        v["players"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == name)
            .unwrap()
    }

    #[test]
    fn a_saved_fight_reads_back_as_the_live_feed_showed_it() {
        let (live, bytes) = fight();
        assert_eq!(live["state"], "last");
        let view = LogView::from_bytes(&bytes).unwrap();
        let v = view.feed(Some(":Alpha.0001"), Some(5));
        let names = |v: &Value| {
            v["players"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["name"].clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&v), names(&live), "same rows, same order");
        for name in ["Char 1", "Char 4"] {
            let (a, b) = (row(&v, name), row(&live, name));
            for k in [
                "account", "prof", "elite", "spec", "group", "me", "damage", "power", "condi",
                "downs", "kills", "deaths", "downed", "taken",
            ] {
                assert_eq!(a[k], b[k], "{name}: {k}");
            }
        }
        assert_eq!(row(&v, "Char 1")["me"], true);
        assert_eq!(row(&v, "Char 1")["downs"], 1);
        assert_eq!(row(&v, "Char 1")["kills"], 1);
        assert_eq!(row(&v, "Char 4")["downed"], 1);

        // Same timeline totals, and the same fight.
        let sum = |v: &Value| {
            v.as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_u64().unwrap())
                .sum::<u64>()
        };
        for k in ["out", "in"] {
            assert_eq!(
                sum(&v["timeline"][k]),
                sum(&live["timeline"][k]),
                "timeline {k}"
            );
        }
        assert_eq!(v["timeline"]["bucket_ms"], BUCKET_MS);
        assert_eq!(v["fight"]["duration_ms"], live["fight"]["duration_ms"]);
        assert_eq!(v["fight"]["map"], 38);
        assert_eq!(v["fight"]["name"], "EBG: Stonemist Castle");

        // The Details window.
        let (d, l) = (&v["detail"], &live["detail"]);
        assert_eq!(d["account"], ":Alpha.0001");
        assert_eq!(d["name"], l["name"]);
        assert_eq!(sum(&d["out"]), sum(&l["out"]));
        assert_eq!(sum(&d["in"]), sum(&l["in"]));
        assert_eq!(
            d["out"].as_array().unwrap().len(),
            l["out"].as_array().unwrap().len()
        );
        let s = &d["skills_out"][0];
        let ls = &l["skills_out"][0];
        for k in ["id", "damage", "hits", "min", "max", "crit"] {
            assert_eq!(s[k], ls[k], "skills_out {k}");
        }
        assert_eq!(sum(&d["skill"]["out"]), s["damage"].as_u64().unwrap());
        assert_eq!(d["skill"]["id"], 5);
        assert_eq!(d["boon"], Value::Null);
        assert!(!d["casts"].as_array().unwrap().is_empty());
        let d4 = view.feed(Some(":Alpha.0004"), None)["detail"].clone();
        assert_eq!(d4["states"], json!([[5000, "down"], [6000, "up"]]));
        assert_eq!(d4["skill"], Value::Null);
        assert_eq!(view.feed(Some(":Nobody.0001"), None)["detail"], Value::Null);
        assert_eq!(view.feed(None, None)["detail"], Value::Null);
    }

    #[test]
    fn summary_of_agrees_with_the_full_read() {
        let (_, raw) = fight();
        let bytes = axidps_evtc::zevtc("x", &raw);
        let dir = std::env::temp_dir().join(format!("axidps-log-view-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("20261118-200601_axidps.zevtc");
        std::fs::write(&path, &bytes).unwrap();
        let full = LogView::open(&path).unwrap().summary();
        assert_eq!(summary_of(&path).unwrap(), full);
        assert_eq!(full.name.as_deref(), Some("EBG: Stonemist Castle"));
        assert!(full.end_unix_ms > 0);
        // The test fight has no wall time: the file name dates it.
        assert_eq!(full.end_unix_ms, name_time(&path).unwrap());
        // The raw EVTC inside reads the same.
        std::fs::create_dir_all(dir.join("raw")).unwrap();
        let path2 = dir.join("raw").join("20261118-200601_axidps.zevtc");
        std::fs::write(&path2, &raw).unwrap();
        assert_eq!(summary_of(&path2).unwrap(), full);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A log with an encounter's id in its header and no META is named after the encounter.
    #[test]
    fn header_boss_id_names_a_nameless_log() {
        let (_, mut raw) = fight();
        raw[13..15].copy_from_slice(&16199u16.to_le_bytes());
        assert_eq!(decode_header(&raw).unwrap().boss_id, 16199);
        let dir = scratch("boss-name");
        let path = dir.join("20261118-200601_axidps.zevtc");
        std::fs::write(&path, axidps_evtc::zevtc("x", &raw)).unwrap();
        let s = summary_of(&path).unwrap();
        assert_eq!(s.name.as_deref(), Some("Standard Kitty Golem"));
        assert_eq!(LogView::open(&path).unwrap().summary(), s);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn ended(reason: &str) -> axlog_format::Meta {
        axlog_format::Meta {
            end_reason: Some(reason.into()),
            ..meta_at(Some(1_000), Some(2_000))
        }
    }

    #[test]
    fn meta_end_reason_gives_the_result() {
        let result = |r: &str| meta_summary(&ended(r), None).unwrap().result;
        assert_eq!(result("success"), Some("kill"));
        assert_eq!(result("wipe"), Some("fail"));
        assert_eq!(result("reset"), Some("fail"));
        assert_eq!(result("inactive"), None);
        assert_eq!(meta_summary(&meta_at(Some(1), Some(2)), None).unwrap().result, None);
        // A boss log's header id is its encounter's; a WvW or map log has no result.
        let with = |r: &str, id| meta_summary(&ended(r), Some(id)).unwrap().result;
        assert_eq!(with("success", 16199), Some("kill"));
        assert_eq!(with("wipe", 16199), Some("fail"));
        assert_eq!(with("wipe", 1), None);
        assert_eq!(with("success", 2), None);
    }

    /// An encounter that ends by its reward only has one for the week's (or day's) first
    /// kill: a repeat that ends otherwise isn't called a fail.
    #[test]
    fn reward_encounter_without_success_has_no_result() {
        for id in [17154, 21333] {
            assert_eq!(
                crate::encounters::by_id(id).map(|e| e.end),
                Some(crate::encounters::End::Reward)
            );
            let with = |r: &str| meta_summary(&ended(r), Some(id)).unwrap().result;
            assert_eq!(with("reset"), None);
            assert_eq!(with("wipe"), None);
            assert_eq!(with("success"), Some("kill"));
        }
    }

    /// The `.axlog`'s HEAD gives META's end reason its encounter.
    #[test]
    fn axlog_head_boss_id_reaches_the_result() {
        let (_, mut raw, _) = fight_with(None);
        raw[13..15].copy_from_slice(&17154u16.to_le_bytes());
        let dir = scratch("head-result");
        let zevtc = dir.join("20261118-200601_axidps.zevtc");
        let write = |reason: &str| {
            crate::axlog_out::write_axlog_file(
                &crate::axlog_out::axlog_path(&zevtc),
                &raw,
                ended(reason),
                None,
                None,
                &Default::default(),
            )
            .unwrap();
        };
        write("reset");
        assert_eq!(summary_of(&zevtc).unwrap().result, None);
        write("success");
        assert_eq!(summary_of(&zevtc).unwrap().result, Some("kill"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A scratch folder for one test.
    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("axidps-axlog-read-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn meta_at(start: Option<u64>, end: Option<u64>) -> axlog_format::Meta {
        axlog_format::Meta {
            start_unix_ms: start,
            end_unix_ms: end,
            map_id: Some(38),
            fight_name: Some("From META".into()),
            ..Default::default()
        }
    }

    #[test]
    fn summary_comes_from_axlog_meta() {
        let (_, raw, _) = fight_with(None);
        let dir = scratch("meta");
        let zevtc = dir.join("20261118-200601_axidps.zevtc");
        let meta = meta_at(Some(1_700_000_000_000), Some(1_700_000_061_500));
        crate::axlog_out::write_axlog_file(
            &crate::axlog_out::axlog_path(&zevtc),
            &raw,
            meta,
            None,
            None,
            &Default::default(),
        )
        .unwrap();
        // No `.zevtc` on disk: META alone answers.
        assert_eq!(
            summary_of(&zevtc).unwrap(),
            Summary {
                end_unix_ms: 1_700_000_061_500,
                duration_ms: 61_500,
                map: 38,
                name: Some("From META".into()),
                result: None,
            }
        );
        // Without both times META can't answer; the next source (none here) does.
        let half = dir.join("20261118-200602_axidps.zevtc");
        let meta = meta_at(None, Some(1_700_000_061_500));
        crate::axlog_out::write_axlog_file(
            &crate::axlog_out::axlog_path(&half),
            &raw,
            meta,
            None,
            None,
            &Default::default(),
        )
        .unwrap();
        assert!(summary_of(&half).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nameless_meta_falls_through_to_the_scan() {
        let (_, raw, _) = fight_with(None);
        let zbytes = axidps_evtc::zevtc("x", &raw);
        let name = "20261118-200601_axidps.zevtc";
        // What the scan alone gives for this log.
        let plain = scratch("nameless-plain");
        std::fs::write(plain.join(name), &zbytes).unwrap();
        let scanned = summary_of(&plain.join(name)).unwrap();
        assert!(scanned.name.is_some());
        // The same log with an `.axlog` whose META has times but no name.
        let dir = scratch("nameless");
        let zevtc = dir.join(name);
        std::fs::write(&zevtc, &zbytes).unwrap();
        let mut meta = meta_at(Some(1_700_000_000_000), Some(1_700_000_061_500));
        meta.fight_name = None;
        crate::axlog_out::write_axlog_file(
            &crate::axlog_out::axlog_path(&zevtc),
            &raw,
            meta,
            None,
            None,
            &Default::default(),
        )
        .unwrap();
        assert_eq!(summary_of(&zevtc).unwrap(), scanned);
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&plain).unwrap();
    }

    #[test]
    fn open_reads_the_view_section() {
        let (_, raw, mut frozen) = fight_with(None);
        frozen.set_end_unix_ms(1_700_000_000_000);
        frozen.set_around(json!({"players": [{"team": 5}]}));
        let dir = scratch("view");
        let zevtc = dir.join("20261118-200601_axidps.zevtc");
        let meta = meta_at(Some(1_700_000_000_000), Some(1_700_000_061_500));
        crate::axlog_out::write_axlog_file(
            &crate::axlog_out::axlog_path(&zevtc),
            &raw,
            meta,
            Some(&frozen),
            None,
            &Default::default(),
        )
        .unwrap();
        let v = LogView::open(&zevtc).unwrap();
        assert_eq!(v.rows, frozen.rows);
        assert_eq!(v.timeline, frozen.timeline);
        assert_eq!(v.healing, frozen.healing);
        assert_eq!(v.around, frozen.around);
        // The summary is META's, so it matches the list.
        assert_eq!(v.summary(), summary_of(&zevtc).unwrap());
        assert_eq!(v.summary().end_unix_ms, 1_700_000_061_500);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_fight_with_axilog_still_opens() {
        let (_, raw, mut frozen) = fight_with(None);
        frozen.set_end_unix_ms(1_700_000_000_000);
        let dir = scratch("old");
        let zevtc = dir.join("20261118-200601_axidps.zevtc");
        std::fs::write(&zevtc, axidps_evtc::zevtc("x", &raw)).unwrap();
        write_axilog(&axilog_path(&zevtc), &frozen).unwrap();
        let v = LogView::open(&zevtc).unwrap();
        assert_eq!(v.rows, frozen.rows);
        assert_eq!(v.summary(), frozen.summary());
        assert_eq!(summary_of(&zevtc).unwrap(), frozen.summary());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn broken_axlog_falls_back() {
        let (_, raw, mut frozen) = fight_with(None);
        frozen.set_end_unix_ms(1_700_000_000_000);
        // The META agrees with the `.axilog`, as one fight's two records do: a bad-CRC `VIEW`
        // leaves META readable, and the list's summary is still right.
        let fs = frozen.summary();
        let meta = axlog_format::Meta {
            start_unix_ms: Some(fs.end_unix_ms - fs.duration_ms),
            end_unix_ms: Some(fs.end_unix_ms),
            map_id: Some(fs.map),
            fight_name: fs.name.clone(),
            ..Default::default()
        };
        let meta_for_crc = meta.clone();
        let good = {
            let dir = scratch("good");
            let p = dir.join("g.axlog");
            crate::axlog_out::write_axlog_file(
                &p,
                &raw,
                meta,
                Some(&frozen),
                None,
                &Default::default(),
            )
            .unwrap();
            let b = std::fs::read(&p).unwrap();
            std::fs::remove_dir_all(&dir).unwrap();
            b
        };
        let mut truncated = good.clone();
        truncated.truncate(40);
        // VIEW is the last section of a file without `RSLT` (which `write_axlog_file` appends
        // after it): its last payload byte breaks its crc32c.
        let mut bad_crc = {
            let mut f = axlog_format::from_evtc_bytes(&raw, meta_for_crc).unwrap();
            f.extra.push(axlog_format::Section {
                id: crate::axlog_out::VIEW_ID,
                codec: axlog_format::Codec::Zstd,
                data: serde_json::to_vec(&frozen).unwrap(),
            });
            axlog_format::write_axlog(&f).unwrap()
        };
        *bad_crc.last_mut().unwrap() ^= 0xff;
        assert!(
            axlog_format::read_section_from(
                &mut io::Cursor::new(&bad_crc),
                crate::axlog_out::VIEW_ID
            )
            .is_err()
        );
        let mut major2 = good;
        major2[8..10].copy_from_slice(&2u16.to_le_bytes());
        for (tag, broken) in [("trunc", truncated), ("crc", bad_crc), ("major", major2)] {
            // Beside a valid `.axilog`: its data.
            let dir = scratch(tag);
            let zevtc = dir.join("20261118-200601_axidps.zevtc");
            std::fs::write(crate::axlog_out::axlog_path(&zevtc), &broken).unwrap();
            write_axilog(&axilog_path(&zevtc), &frozen).unwrap();
            let v = LogView::open(&zevtc).unwrap_or_else(|e| panic!("{tag}: {e}"));
            assert_eq!(v.summary(), frozen.summary(), "{tag}");
            assert_eq!(summary_of(&zevtc).unwrap(), frozen.summary(), "{tag}");
            std::fs::remove_dir_all(&dir).unwrap();
            // Without one: the `.zevtc`'s.
            let dir = scratch(tag);
            let zevtc = dir.join("20261118-200601_axidps.zevtc");
            std::fs::write(crate::axlog_out::axlog_path(&zevtc), &broken).unwrap();
            std::fs::write(&zevtc, axidps_evtc::zevtc("x", &raw)).unwrap();
            let from_log = LogView::from_bytes(&raw).unwrap().summary();
            let v = LogView::open(&zevtc).unwrap_or_else(|e| panic!("{tag}: {e}"));
            assert_eq!(v.summary().duration_ms, from_log.duration_ms, "{tag}");
            assert_eq!(v.summary().end_unix_ms, name_time(&zevtc).unwrap(), "{tag}");
            let s = summary_of(&zevtc).unwrap_or_else(|e| panic!("{tag}: {e}"));
            // A bad-CRC `VIEW` leaves META readable: the list still gets its summary.
            let want = if tag == "crc" { frozen.summary() } else { v.summary() };
            assert_eq!(s, want, "{tag}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn axlog_without_view_is_parsed() {
        let (_, raw, _) = fight_with(None);
        let dir = scratch("noview");
        let zevtc = dir.join("20261118-200601_axidps.zevtc");
        crate::axlog_out::write_axlog_file(
            &crate::axlog_out::axlog_path(&zevtc),
            &raw,
            axlog_format::Meta::default(),
            None,
            None,
            &Default::default(),
        )
        .unwrap();
        let v = LogView::open(&zevtc).unwrap();
        let want = LogView::from_bytes(&raw).unwrap();
        assert_eq!(v.rows, want.rows);
        assert_eq!(v.summary().duration_ms, want.summary().duration_ms);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_view_can_be_shared_across_threads() {
        fn shared<T: Send + Sync>() {}
        shared::<LogView>();
    }

    #[test]
    fn the_file_name_dates_a_log_without_wall_time() {
        let t = name_time(Path::new("/x/20261118-200601_axidps.zevtc")).unwrap();
        let back = chrono::DateTime::from_timestamp_millis(t as i64)
            .unwrap()
            .with_timezone(&chrono::Local);
        assert_eq!(back.format("%Y%m%d-%H%M%S").to_string(), "20261118-200601");
        assert_eq!(name_time(Path::new("fight.zevtc")), None);
    }

    fn peak_rss_kb() -> u64 {
        std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("VmHWM:"))
                    .map(str::to_owned)
            })
            .and_then(|l| l.split_whitespace().nth(1).and_then(|n| n.parse().ok()))
            .unwrap_or(0)
    }

    /// Every `*_axidps.zevtc` in `AXIDPS_LOG_DIR` (sampled with `AXIDPS_LOG_SAMPLE`, every Nth,
    /// plus the biggest): `feed` doesn't panic and the cheap summary agrees with the full one.
    #[test]
    #[ignore]
    fn real_logs() {
        let dir = std::env::var("AXIDPS_LOG_DIR").expect("AXIDPS_LOG_DIR");
        let every: usize = std::env::var("AXIDPS_LOG_SAMPLE")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);
        let mut logs: Vec<(u64, std::path::PathBuf)> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.to_str().is_some_and(|s| s.ends_with("_axidps.zevtc")))
            .map(|p| (std::fs::metadata(&p).map_or(0, |m| m.len()), p))
            .collect();
        logs.sort();
        let biggest = logs.last().cloned();
        let mut picked: Vec<_> = logs.iter().step_by(every.max(1)).cloned().collect();
        picked.extend(biggest);
        let only_summary = std::env::var("AXIDPS_SUMMARY_ONLY").is_ok();
        let mut mismatches = 0;
        for (size, path) in &picked {
            let t = std::time::Instant::now();
            let quick = summary_of(path).unwrap();
            let t_sum = t.elapsed();
            let rss_sum = peak_rss_kb();
            if only_summary {
                println!(
                    "{:>9} B  summary {:>6.1} ms  peak {} kB  {:?}",
                    size,
                    t_sum.as_secs_f64() * 1e3,
                    rss_sum,
                    quick
                );
                continue;
            }
            let t = std::time::Instant::now();
            let view = LogView::open(path).unwrap();
            let t_open = t.elapsed();
            let players = view.feed(None, None)["players"].as_array().unwrap().len();
            let t = std::time::Instant::now();
            let accounts: Vec<String> = view.details.keys().cloned().collect();
            let mut n = 0;
            for a in &accounts {
                n += view.feed(Some(a), Some(740)).to_string().len();
            }
            let t_feed = t.elapsed() / accounts.len().max(1) as u32;
            if view.summary() != quick {
                mismatches += 1;
                println!(
                    "MISMATCH {}: {:?} vs {:?}",
                    path.display(),
                    view.summary(),
                    quick
                );
            }
            println!(
                "{:>9} B  summary {:>6.1} ms  open {:>7.1} ms  feed {:>5.1} ms  {:>3} players  {:>6} B/feed  {:?}",
                size,
                t_sum.as_secs_f64() * 1e3,
                t_open.as_secs_f64() * 1e3,
                t_feed.as_secs_f64() * 1e3,
                players,
                n / accounts.len().max(1),
                view.summary(),
            );
        }
        println!("peak RSS {} kB", peak_rss_kb());
        assert_eq!(mismatches, 0);
    }
}
