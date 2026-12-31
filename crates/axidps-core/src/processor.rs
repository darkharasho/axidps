//! Turns the event stream into fights: WvW and PvP fights, PvE map logs and PvE boss logs.
//! Decides when a log starts and ends, and whether to keep it.

use std::collections::{BTreeMap, BTreeSet};

use axidps_protocol::v2::{AgentKind, AgentState, Event, LogAction};

use crate::buffs::Stacks;
use crate::casts::Casts;
use crate::condi::Known;
use crate::effects::Effects;
use crate::encounters::{BuffRule, Encounter, End, by_trigger};
use crate::live::{Counting, counts_as_wvw};
use crate::registry::{AgentInfo, Registry, squad_fields};
use crate::rules::{Trigger, WvwRules};
use crate::server::Server;
use crate::squad_markers::SquadMarkers;
use crate::wvw::{Objectives, Teams};

/// `Status.group_state[0]` is the Core group's state; 0 = Live (mirrors the DLL's
/// `GroupState::Live`; this crate deliberately does not depend on the DLL's crates).
const CORE_LIVE: u8 = 0;

/// On a PvP match map, a fight (the match) ends after this long without activity from the POV's
/// side. Dying, respawning and running back are part of a match, so leaving combat doesn't end
/// it; the minute covers a respawn and the walk back with room to spare.
pub const PVP_IDLE_MS: u64 = 60_000;

/// A won boss log goes on this long after the kill, so the reward and the last ticks land in it.
pub const BOSS_TAIL_MS: u64 = 3_000;
/// A boss log ends as a wipe after the squad stays out of combat this long.
pub const WIPE_GRACE_MS: u64 = 10_000;
/// A boss log ends as a reset after its targets stay out of combat, or despawned, this long.
pub const RESET_GRACE_MS: u64 = 5_000;
/// EI's server delay: events this close count as the same moment.
const SERVER_DELAY_MS: u64 = 10;
/// Weapon draw and stow: casts that aren't fighting.
const WEAPON_SWAP_SKILLS: [u32; 2] = [23284, 23285];

/// A buff removed at `t` that would have run out at `until` was cut short (more than
/// `buffs::EXPIRY_SLACK_MS` left), not running out.
fn cut_short(t: u64, until: u64) -> bool {
    t + u64::from(crate::buffs::EXPIRY_SLACK_MS) < until
}
/// A boss log's backstop, in place of `inactive_ms`: phases can leave the squad idle for long.
pub const BOSS_IDLE_MS: u64 = 180_000;
/// How long after the last hit between the squad and an enemy player a WvW fight still counts
/// as fighting now (`Processor::engaged`).
pub const ENGAGED_MS: u64 = 5_000;

/// Whether `map` (a `Map` event) is a PvP match map.
fn pvp_map(map: Option<Event>) -> bool {
    match map {
        Some(Event::Map {
            map_type, map_id, ..
        }) => crate::names::is_pvp_match(map_type, map_id),
        _ => false,
    }
}

/// Why a fight started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartReason {
    /// A squad member entered combat (or a strike involving one).
    Combat,
    /// `LogControl::Start`.
    LogControl,
}

impl StartReason {
    /// The text saved in the `.axlog` `META`. It is a stable on-disk contract: don't rename it.
    pub fn as_str(self) -> &'static str {
        match self {
            StartReason::Combat => "combat",
            StartReason::LogControl => "log_control",
        }
    }
}

/// What ended a fight (even when its end time moves back to the last squad exit).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    MapExit,
    LogControl,
    /// The core group tripped (`Status`).
    Status,
    /// The last squad member left combat and no regroup grace applies.
    SquadLeftCombat,
    /// The squad stayed out of combat past the regroup grace.
    RegroupTimeout,
    /// No squad activity for `inactive_ms` (`BOSS_IDLE_MS` in a boss log).
    Inactive,
    /// WvW: no counted hit (an enemy player; guards and siege when counted) for `enemy_gap_ms`.
    NoEnemies,
    /// The recording was flushed (shutdown).
    Shutdown,
    /// A map log closed because a boss log started.
    Encounter,
    /// A boss log's encounter was won (it ends `BOSS_TAIL_MS` after, or at the next boss pull).
    Success,
    /// A boss log's squad stayed out of combat for `WIPE_GRACE_MS`.
    Wipe,
    /// A boss log's targets left combat or despawned, unbeaten, for `RESET_GRACE_MS`.
    Reset,
}

impl EndReason {
    /// The text saved in the `.axlog` `META`. It is a stable on-disk contract: don't rename it.
    pub fn as_str(self) -> &'static str {
        match self {
            EndReason::MapExit => "map_exit",
            EndReason::LogControl => "log_control",
            EndReason::Status => "status",
            EndReason::SquadLeftCombat => "squad_out_of_combat",
            EndReason::RegroupTimeout => "regroup_timeout",
            EndReason::Inactive => "inactive",
            EndReason::NoEnemies => "no_enemies",
            EndReason::Shutdown => "shutdown",
            EndReason::Encounter => "encounter",
            EndReason::Success => "success",
            EndReason::Wipe => "wipe",
            EndReason::Reset => "reset",
        }
    }
}

/// A random non-zero id. If the OS has no randomness (it should), hash the start time and the
/// clock instead of panicking.
fn new_fight_id(start_ms: u64) -> [u8; 16] {
    let mut id = [0u8; 16];
    if getrandom::fill(&mut id).is_err() || id == [0; 16] {
        use std::hash::{BuildHasher, Hasher};
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        for (i, half) in id.chunks_mut(8).enumerate() {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u64(start_ms);
            h.write_u128(nanos);
            h.write_usize(i);
            half.copy_from_slice(&(h.finish() | 1).to_le_bytes());
        }
    }
    id
}

/// One recorded fight.
#[derive(Debug, Clone)]
pub struct Fight {
    /// Random per fight; the `.zevtc`'s AXID row and the `.axlog`'s `META.fight_id` carry it.
    pub fight_id: [u8; 16],
    pub start_ms: u64,
    pub end_ms: u64,
    /// Every event that arrived while recording, in order, starting with the triggering one. A
    /// squad `Combat` exit that ends the fight is included; a Map/Status/LogControl that ends it
    /// is not.
    pub events: Vec<(u64, Event)>,
    /// Every agent known just before the fight started.
    pub start_snapshot: Vec<AgentInfo>,
    pub map: Option<Event>,
    pub pov: Option<u32>,
    pub status: Option<Event>,
    /// `(time_ms, unix_s)` from the latest `Status`.
    pub unix_at: Option<(u64, i64)>,
    pub dropped: u64,
    /// Ids that counted as squad at any point while recording.
    pub squad_seen: BTreeSet<u32>,
    /// Each squad member's latest squad identity (account, subgroup) seen while recording, so
    /// one who leaves the squad before the log is written keeps their squad entry in it.
    pub squad_info: BTreeMap<u32, AgentInfo>,
    /// Buff stacks known just before the fight started (BUFFINITIAL, and removes of them).
    pub buffs: Stacks,
    /// Casts open just before the fight started (their ends are written inside it).
    pub casts: Casts,
    /// Missiles known just before the fight started (owner, skill, recorded target).
    pub effects: Effects,
    /// Server tick, ping, address and shard ids known just before the fight started.
    pub server: Server,
    /// Squad ground markers known just before the fight started (sc 53 start rows).
    pub squad_markers: SquadMarkers,
    /// WvW objectives known just before the fight started (sc 75 start rows).
    pub wvw: Objectives,
    /// WvW team per colour known just before the fight started (sc 74).
    pub wvw_teams: Teams,
    /// Buff formulas and core stats known just before the fight started (condition model).
    pub condi: Known,
    /// The recorder's target just before the fight started (0 = none).
    pub start_target: u32,
    /// Write the condition model's estimates for other players (else self-check only).
    pub condi_write: bool,
    /// The fight ended because the player left the map (EVTC logs set LOG_END's dst_agent to 1).
    pub map_exit: bool,
    pub start_reason: StartReason,
    /// The header boss id of the encounter this log records; `None` = a map log.
    pub encounter: Option<u16>,
    /// `None` while recording; always `Some` on `FightOutcome::Ended`.
    pub end_reason: Option<EndReason>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscardReason {
    TooShort,
    SmallSquad,
    /// In WvW, every hit was on (or from) NPCs or gadgets the counting settings switch off.
    OnlySkippedTargets,
    /// In WvW, the squad fought fewer enemy players than the hub's minimum.
    FewEnemies,
    /// Logs for the fight's game mode are switched off in the hub.
    ModeOff,
}

// Exact shape fixed by the plan (Task 6 destructures `Ended { fight, registry }`); one per fight.
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum FightOutcome {
    /// `registry` is a clone taken at the end, for identities.
    Ended { fight: Fight, registry: Registry },
    Discarded {
        reason: DiscardReason,
        duration_ms: u64,
    },
}

/// A boss target agent's state, for the encounter's end rule.
#[derive(Debug, Default)]
struct TargetState {
    dead: bool,
    /// Despawned while alive (a dead target that despawns stays `dead`, not `gone`).
    gone: bool,
    in_combat: bool,
    species: u32,
    /// Entered combat, or hit or was hit by the squad. Once one agent of a species is, idle
    /// agents of that species don't count for an all-dead win (an idle copy of the boss
    /// elsewhere on the map must not hold the kill back).
    engaged: bool,
    /// One of the encounter's extra targets: holds off a reset while in combat, isn't needed
    /// for a kill.
    extra: bool,
    /// Applies on it that count for a buff-judged end.
    buff_hits: u8,
    /// The instance the last of those applies added, and when it runs out: removing it before
    /// then drops a pending kill (running out doesn't).
    buff_inst: Option<(u32, u64)>,
}

impl TargetState {
    /// An extra target still fighting.
    fn extra_fighting(&self) -> bool {
        self.extra && self.in_combat && !self.dead && !self.gone
    }
}

/// The encounter a boss log records.
struct Boss {
    enc: &'static Encounter,
    /// Agent id -> state, for every agent of a target (or extra target) species seen while
    /// recording.
    targets: BTreeMap<u32, TargetState>,
    /// When the encounter's end rule was met.
    success_at: Option<u64>,
    /// Since when every target has despawned alive.
    gone_since: Option<u64>,
    /// Since when every target has been out of combat (or despawned) with none dead.
    exit_since: Option<u64>,
    /// A buff-judged end: when the rule was met (the last apply that met it), while waiting
    /// for the targets to stop fighting.
    pending: Option<u64>,
    /// A target's last strike or cast (not a weapon draw or stow): a pending kill waits for
    /// `quiet_ms` after it, and a confirmed one ends `BOSS_TAIL_MS` after it.
    last_act: Option<u64>,
    /// When a confirmed buff-judged kill's tail starts: the later of the kill and `last_act`.
    tail_from: Option<u64>,
    /// In CM: a target's max health reached `cm_max_hp`, or a `cm_species` agent appeared.
    cm: bool,
}

impl Boss {
    /// Follow the targets through `ev`, at `t`. `foe` is the agent (owner) on the other side
    /// of a strike or tick with the squad, if `ev` is one.
    fn apply(&mut self, t: u64, ev: &Event, foe: Option<u32>) {
        if let Some(s) = foe.and_then(|id| self.targets.get_mut(&id)) {
            s.engaged = true;
        }
        if let End::Buff(rule) = self.enc.end {
            self.apply_buff(rule, t, ev);
        }
        // A target leaving combat or despawning: the moment a reset wait can start.
        let mut exit = false;
        match *ev {
            Event::AgentAdd {
                id, kind, species, ..
            } if is_meter_target(self.enc, species, kind) => {
                let extra = !self.enc.is_target(species);
                let s = self.targets.entry(id).or_default();
                s.species = species;
                s.extra = extra;
                s.gone = false;
                // Spawning, respawning or coming back into view clears a reset wait (an extra
                // target holds one off only once it fights).
                if !extra {
                    self.exit_since = None;
                }
            }
            Event::Combat { id, in_combat } => {
                if let Some(s) = self.targets.get_mut(&id) {
                    s.in_combat = in_combat;
                    s.engaged |= in_combat;
                    exit = !in_combat;
                    if in_combat {
                        self.exit_since = None;
                    }
                }
            }
            Event::State {
                id,
                state: AgentState::Dead,
            } => {
                if let Some(s) = self.targets.get_mut(&id) {
                    s.dead = true;
                }
            }
            Event::AgentRemove { id } => {
                if let Some(s) = self.targets.get_mut(&id) {
                    s.gone = !s.dead;
                    // Despawning in combat counts as leaving it.
                    exit = s.in_combat;
                    s.in_combat = false;
                }
            }
            Event::Reward { .. } if self.enc.end == End::Reward => {
                self.success_at.get_or_insert(t);
            }
            _ => {}
        }
        let main = || self.targets.values().filter(|s| !s.extra);
        let all = |f: fn(&TargetState) -> bool| main().next().is_some() && main().all(f);
        let won = match self.enc.end {
            End::AllTargetsDead => self.all_fought(|s| s.dead),
            End::AnyTargetDead => main().any(|s| s.dead),
            End::Reward => false,
            End::TargetsGone => all(|s| s.gone || s.dead),
            End::Buff(_) => false,
        };
        if won {
            self.success_at.get_or_insert(t);
        }
        // An extra target still fighting holds off a reset.
        let extra_fighting = self.targets.values().any(TargetState::extra_fighting);
        if all(|s| s.gone) && !extra_fighting {
            self.gone_since.get_or_insert(t);
        } else {
            self.gone_since = None;
        }
        if !all(|s| !s.in_combat && !s.dead) || extra_fighting {
            self.exit_since = None;
        } else if exit {
            self.exit_since.get_or_insert(t);
        }
    }

    /// Follow a buff-judged end through `ev`, at `t` (before the targets' state takes it in).
    /// An apply that meets the rule marks a pending kill (a later one moves it). The boss
    /// striking or casting holds it off; removing the buff, a target spawning, or the boss
    /// despawning with the buff drops it.
    fn apply_buff(&mut self, rule: &BuffRule, t: u64, ev: &Event) {
        // The boss fighting (a condition tick or a weapon draw or stow isn't).
        let acting = match *ev {
            Event::Strike { src, .. } => self.is_main(src),
            Event::CastStart { agent, skill, .. } => {
                self.is_main(agent) && !WEAPON_SWAP_SKILLS.contains(&skill)
            }
            _ => false,
        };
        if acting {
            self.last_act = Some(t);
            // It hasn't reset either: a reset wait started during the pending kill is over.
            if self.pending.is_some() {
                self.exit_since = None;
            }
        }
        let drop = match *ev {
            Event::AgentAdd { kind, species, .. } => {
                let spawn = is_meter_target(self.enc, species, kind);
                if spawn && self.pending.is_some() {
                    self.exit_since = None;
                }
                spawn
            }
            // Despawning at the moment of the buff (EI's server delay): not a kill.
            Event::AgentRemove { id } => {
                self.is_main(id) && self.pending.is_some_and(|at| t < at + SERVER_DELAY_MS)
            }
            // A removal with time left (not the buff running out, as `buffs` tells them apart).
            Event::BuffRemove { dst, inst, .. } => self.targets.get_mut(&dst).is_some_and(|s| {
                s.buff_inst
                    .take_if(|&mut (i, _)| i == inst)
                    .is_some_and(|(_, until)| cut_short(t, until))
            }),
            Event::BuffRemoveAll { dst, buff, .. } if buff == rule.buff => {
                self.targets.get_mut(&dst).is_some_and(|s| {
                    s.buff_inst
                        .take()
                        .is_some_and(|(_, until)| cut_short(t, until))
                })
            }
            _ => false,
        };
        if drop {
            self.pending = None;
        }
        match *ev {
            Event::AgentAdd { species, .. } if rule.cm_species.contains(&species) => {
                self.cm = true;
            }
            Event::Health { id, max, .. } if max > 0 && self.is_main(id) => {
                self.cm |= self.enc.cm_max_hp.is_some_and(|cm| max >= cm);
            }
            Event::BuffApply {
                dst,
                buff,
                inst,
                duration,
                ..
            } if buff == rule.buff && duration >= rule.min_duration => {
                // A target already despawned doesn't take it, nor an idle copy of a boss that
                // is being fought (a Kanaxai spawning with it).
                if !self.counts(dst) {
                    return;
                }
                let Some(s) = self.targets.get_mut(&dst).filter(|s| !s.gone) else {
                    return;
                };
                s.buff_hits = s.buff_hits.saturating_add(1);
                s.buff_inst = Some((inst, t + u64::from(duration)));
                let needed = if self.cm { rule.cm_count } else { rule.count };
                let met = if rule.every_target {
                    self.all_fought(|s| s.buff_hits >= needed)
                } else {
                    self.targets
                        .values()
                        .any(|s| !s.extra && s.buff_hits >= needed)
                };
                if met {
                    self.pending = Some(t);
                }
            }
            _ => {}
        }
    }

    /// `id` is a target (not extra) that counts for `all_fought`: fought, or no other agent of
    /// its species was.
    fn counts(&self, id: u32) -> bool {
        let fought = |s: &TargetState| s.engaged || s.dead;
        let Some(s) = self.targets.get(&id).filter(|s| !s.extra) else {
            return false;
        };
        fought(s)
            || !self
                .targets
                .values()
                .any(|o| !o.extra && o.species == s.species && fought(o))
    }

    /// `id` is one of the encounter's targets (not an extra one).
    fn is_main(&self, id: u32) -> bool {
        self.targets.get(&id).is_some_and(|s| !s.extra)
    }

    /// A pending kill the boss stopped fighting after, by `now`: the win, at the apply.
    fn confirm(&mut self, now: u64) {
        let End::Buff(rule) = self.enc.end else {
            return;
        };
        let Some(at) = self.pending else {
            return;
        };
        let from = self.quiet_from(at);
        if now > from + rule.quiet_ms {
            self.success_at.get_or_insert(at);
            self.tail_from = Some(from);
            self.pending = None;
        }
    }

    /// The later of a pending kill at `at` and the boss's last strike or cast.
    fn quiet_from(&self, at: u64) -> u64 {
        self.last_act.map_or(at, |l| l.max(at))
    }

    /// `f` holds for every target (not extra) that counts, and there is one. A target counts
    /// unless it was never fought while another agent of its species was: an idle copy.
    fn all_fought(&self, f: impl Fn(&TargetState) -> bool) -> bool {
        let fought = |s: &TargetState| s.engaged || s.dead;
        let main = || self.targets.values().filter(|s| !s.extra);
        let fought_species: BTreeSet<u32> =
            main().filter(|s| fought(s)).map(|s| s.species).collect();
        let mut counted = main()
            .filter(|s| fought(s) || !fought_species.contains(&s.species))
            .peekable();
        counted.peek().is_some() && counted.all(f)
    }

    /// Every target fought is dead or gone: the encounter is over even with no win seen (a
    /// repeat kill of a Reward-judged boss gets no reward).
    fn finished(&self) -> bool {
        self.all_fought(|s| s.dead || s.gone)
    }

    /// When the log ends after a win: `BOSS_TAIL_MS` after it.
    /// A buff-judged kill's tail starts at the boss's last action, if that came later.
    fn success_end(&self) -> Option<u64> {
        self.success_at
            .map(|s| self.tail_from.map_or(s, |f| f.max(s)) + BOSS_TAIL_MS)
    }

    /// Once the reset wait is over by `now`: `(the reset moment, the log's end)`. Despawned
    /// targets of a Reward encounter keep `BOSS_TAIL_MS`, so a late reward still lands in it.
    fn reset_end(&self, now: u64) -> Option<(u64, u64)> {
        let at = self.gone_since.or(self.exit_since)?;
        let tail = if self.gone_since.is_some() && self.enc.end == End::Reward {
            BOSS_TAIL_MS
        } else {
            0
        };
        (now.saturating_sub(at) > RESET_GRACE_MS).then_some((at, at + tail))
    }
}

struct Active {
    fight: Fight,
    /// `Some` for a boss log, `None` for a map log.
    boss: Option<Boss>,
    last_activity_ms: u64,
    /// Squad members currently in combat.
    in_combat: BTreeSet<u32>,
    /// A hit between the squad and something the counting settings count was seen (or the
    /// settings skipped nothing when it landed).
    counted: bool,
    /// When the last squad member left combat, while the fight waits `regroup_ms` for the squad
    /// to come back. A squad combat enter or squad strike clears it.
    empty_since: Option<u64>,
    /// Enemy players the squad fought (hit, or was hit by; pets count as their owner): instance
    /// id -> (first hit, account GUID once known). One player is counted once by GUID, even
    /// with a new instance id after leaving and re-entering view.
    enemies: BTreeMap<u32, (u64, Option<[u8; 16]>)>,
    /// The last hit between the squad and something the counting settings count (an enemy
    /// player always; guards and siege when counted). The start until one comes.
    last_contact_ms: u64,
}

pub struct Processor {
    rules: WvwRules,
    registry: Registry,
    /// Buff stacks, kept in and out of fights.
    buffs: Stacks,
    /// Open casts and the EVTC per-agent cast flags, kept in and out of fights.
    casts: Casts,
    /// The missile table, kept in and out of fights.
    effects: Effects,
    /// Server tick and values, kept in and out of fights.
    server: Server,
    squad_markers: SquadMarkers,
    wvw: Objectives,
    wvw_teams: Teams,
    /// Buff formulas and core stats, kept in and out of fights.
    condi: Known,
    /// The recorder's current target (`Event::Target`; 0 = none), kept in and out of fights.
    target: u32,
    active: Option<Active>,
    /// Latest values, kept across idle time and used to seed each new fight.
    map: Option<Event>,
    pov: Option<u32>,
    /// The latest event or tick time seen (game ms).
    now_ms: u64,
    /// The last hit between the squad and an enemy player or a counted guard or siege.
    last_hit_ms: Option<u64>,
    status: Option<Event>,
    unix_at: Option<(u64, i64)>,
    /// Set when core turns off; cleared by a `Status` with core Live.
    blocked: bool,
    /// Drops reported while no fight was recording; charged to the next fight that starts.
    pending_dropped: u64,
    /// `(group_state, dll_version)` from the ring header, used when no `Status` was seen.
    header_status: Option<([u8; 16], u32)>,
    /// The hub's counting settings: a WvW fight with only switched-off targets saves no log.
    counting: Counting,
    /// The `Tag` and `SquadMember` events of the latest tick (all at its time). The DLL reads
    /// markers before MumbleLink in each poll, so a new map's first tags arrive in the same tick
    /// as its `Map`, ahead of it, and are not sent again while they stay up: a map change keeps
    /// them. Squad roles are sent on change too, so they are kept the same way.
    tick_tags: (u64, Vec<Event>),
    /// Keep each fight's events, for its log. Off for an extra meter's fork, which saves none.
    keep_events: bool,
}

fn nonzero(id: u32) -> Option<u32> {
    (id != 0).then_some(id)
}

fn named_ids(ev: &Event) -> [Option<u32>; 2] {
    match *ev {
        Event::AgentAdd { id, .. }
        | Event::AgentName { id, .. }
        | Event::AgentRemove { id }
        | Event::Combat { id, .. }
        | Event::Team { id, .. }
        | Event::Health { id, .. }
        | Event::State { id, .. }
        | Event::Motion { id, .. }
        | Event::BuffStack { dst: id, .. }
        | Event::Barrier { id, .. }
        | Event::Tag { id, .. }
        | Event::Breakbar { id, .. }
        | Event::CastEnd { agent: id, .. }
        | Event::WeaponSwap { id, .. }
        | Event::ActionSpeed { id, .. }
        | Event::Glider { id, .. }
        | Event::AgentFlags { id, .. }
        | Event::AgentInfo { id, .. }
        | Event::GadgetCapture { id, .. }
        | Event::GadgetModel { id, .. }
        | Event::GadgetShape { id, .. }
        | Event::Jump { id, .. }
        | Event::FlyTo { id, .. }
        | Event::Teleport { id, .. }
        | Event::GadgetAnimation { id, .. }
        | Event::Transform { id, .. }
        | Event::AgentMaster { id, .. }
        | Event::AgentGuild { id, .. }
        | Event::AgentGuid { id, .. }
        | Event::Pov { id } => [Some(id), None],
        Event::CastStart { agent, target, .. } => [Some(agent), (target != 0).then_some(target)],
        Event::AttackTarget { id, parent } => [Some(id), Some(parent)],
        Event::BuffApply { dst, src, .. } => [Some(dst), (src != 0).then_some(src)],
        Event::BuffRemove { dst, remover, .. } | Event::BuffRemoveAll { dst, remover, .. } => {
            [Some(dst), (remover != 0).then_some(remover)]
        }
        Event::Strike { src, dst, .. } => [Some(src), Some(dst)],
        Event::BuffDamage { src, dst, .. }
        | Event::Heal { src, dst, .. }
        | Event::RelayHeal { src, dst, .. } => [nonzero(src), Some(dst)],
        Event::RelayBuffDamage { src, dst, .. } => [nonzero(src), nonzero(dst)],
        Event::EffectAgent { host, src, .. } => [Some(host), nonzero(src)],
        Event::EffectAgentRemove { host, .. } => [Some(host), None],
        Event::EffectGround { owner, .. }
        | Event::MissileCreate { owner, .. }
        | Event::MissileRemove { owner, .. }
        | Event::MissileEffect { owner, .. } => [nonzero(owner), None],
        Event::MissileLaunch { owner, target, .. } => [nonzero(owner), nonzero(target)],
        Event::Status { .. }
        | Event::Map { .. }
        | Event::LogControl { .. }
        | Event::EffectGroundRemove { .. }
        | Event::ServerTick { .. }
        | Event::CoreStats { .. }
        | Event::GearAttrs { .. }
        | Event::GearSkill { .. }
        | Event::BuffFormula { .. }
        | Event::SquadMarker { .. }
        | Event::WvwObjective { .. }
        | Event::Reward { .. }
        | Event::WvwTeam { .. }
        | Event::GroupKey { .. }
        | Event::SquadMember { .. }
        | Event::ReadyCheck { .. }
        | Event::Target { .. }
        | Event::SquadGroup { .. }
        | Event::RelayCombat { .. }
        | Event::WvwWorld { .. }
        | Event::WvwSupply { .. }
        | Event::WvwSlot { .. } => [None, None],
    }
}

impl Processor {
    pub fn new(rules: WvwRules) -> Processor {
        Processor {
            rules,
            registry: Registry::new(),
            buffs: Stacks::default(),
            condi: Known::default(),
            target: 0,
            casts: Casts::default(),
            effects: Effects::default(),
            server: Server::default(),
            squad_markers: SquadMarkers::default(),
            wvw: Objectives::default(),
            wvw_teams: Teams::default(),
            active: None,
            map: None,
            pov: None,
            now_ms: 0,
            last_hit_ms: None,
            status: None,
            unix_at: None,
            blocked: false,
            pending_dropped: 0,
            header_status: None,
            counting: Counting::default(),
            tick_tags: (0, Vec::new()),
            keep_events: true,
        }
    }

    /// Another tracker that knows everything this one does (agents, squad, buffs, map) but counts
    /// by `counting`, for an extra meter ([`crate::meters`]). It has no fight yet: the squad's next
    /// hit starts one. It saves no logs, so it keeps no fight events and discards no fight for
    /// what only matters to a log (few enemies, a game mode switched off).
    pub fn fork(&self, counting: Counting) -> Processor {
        Processor {
            rules: WvwRules {
                min_enemies: 0,
                save: crate::rules::LogModes::default(),
                ..self.rules.clone()
            },
            registry: self.registry.clone(),
            buffs: self.buffs.clone(),
            casts: self.casts.clone(),
            effects: self.effects.clone(),
            server: self.server,
            squad_markers: self.squad_markers,
            wvw: self.wvw.clone(),
            wvw_teams: self.wvw_teams,
            condi: self.condi.clone(),
            target: self.target,
            active: None,
            map: self.map,
            pov: self.pov,
            now_ms: self.now_ms,
            last_hit_ms: None,
            status: self.status,
            unix_at: self.unix_at,
            blocked: self.blocked,
            pending_dropped: 0,
            header_status: self.header_status,
            counting,
            tick_tags: self.tick_tags.clone(),
            keep_events: false,
        }
    }

    /// Follow the hub's counting settings: in WvW, a fight whose every hit was on (or from) an
    /// NPC or gadget they switch off is discarded instead of saved.
    pub fn set_counting(&mut self, c: Counting) {
        self.counting = c;
    }

    /// How long a fight waits for the squad to come back into combat before it ends (0: it
    /// ends when the last member leaves combat, as arcdps does).
    pub fn set_regroup_ms(&mut self, ms: u64) {
        self.rules.regroup_ms = ms;
    }

    /// Fewest enemy players a WvW fight needs for its log to be saved (0: no minimum). A fight
    /// under it still shows in the live meter; only its log is discarded.
    pub fn set_min_enemies(&mut self, n: usize) {
        self.rules.min_enemies = n;
    }

    /// Which game modes save logs. A fight in a mode switched off still shows in the live
    /// meter; only its log is discarded.
    pub fn set_log_modes(&mut self, modes: crate::rules::LogModes) {
        self.rules.save = modes;
    }

    /// The game mode `fight` was played in, by its map (the current one if it saw none).
    pub fn fight_mode(&self, fight: &Fight) -> crate::rules::GameMode {
        crate::rules::GameMode::of_map(match fight.map.or(self.map) {
            Some(Event::Map {
                map_type, map_id, ..
            }) => Some((map_type, map_id)),
            _ => None,
        })
    }

    /// How long after the last counted hit (an enemy player; guards and siege when counted) a
    /// WvW fight ends (0: off).
    pub fn set_enemy_gap_ms(&mut self, ms: u64) {
        self.rules.enemy_gap_ms = ms;
    }

    /// The enemy-gap rule applies: it is on, the map is WvW, and the POV's team is known (no
    /// hit can be told to be on an enemy player without it).
    fn enemy_gap_applies(&self) -> bool {
        self.rules.enemy_gap_ms > 0 && self.enemy_players_known()
    }

    /// On a WvW map with the POV's team known: a hit can be told to be on an enemy player.
    fn enemy_players_known(&self) -> bool {
        self.map_type().is_some_and(counts_as_wvw)
            && self
                .registry
                .pov()
                .and_then(|p| self.registry.agent(p))
                .and_then(|a| a.team)
                .is_some()
    }

    /// Whether `id` is an enemy player: a player on a known team other than the POV's.
    fn enemy_player(&self, id: u32) -> bool {
        let pov_team = self
            .registry
            .pov()
            .and_then(|p| self.registry.agent(p))
            .and_then(|a| a.team);
        self.registry.agent(id).is_some_and(|a| {
            a.kind == AgentKind::Player
                && matches!((a.team, pov_team), (Some(t), Some(p)) if t != p)
        })
    }

    /// The enemy player the squad fights in a hit from `src` on `dst` (pets and minions count
    /// as their owner), if there is one.
    fn enemy_fought(&self, src: u32, dst: u32) -> Option<u32> {
        let (s, d) = (self.owner_of(src), self.owner_of(dst));
        let (ss, ds) = (self.squad(s), self.squad(d));
        if ss && !ds && self.enemy_player(d) {
            Some(d)
        } else if ds && !ss && self.enemy_player(s) {
            Some(s)
        } else {
            None
        }
    }

    /// The counting settings skip some targets on this map.
    fn skipping(&self) -> bool {
        let c = self.counting;
        !(c.wvw_gadgets && c.wvw_npcs) && self.map_type().is_some_and(counts_as_wvw)
    }

    /// The agent that owns `id` (a pet's or gadget's master), or `id`.
    fn owner_of(&self, id: u32) -> u32 {
        self.registry
            .agent(id)
            .and_then(|a| a.master)
            .filter(|&m| m != 0)
            .unwrap_or(id)
    }

    /// A hit from `src` on `dst` counts: it's between the squad and something the counting
    /// settings keep (a player, or an NPC or gadget whose setting is on; never a critter or an
    /// unknown agent).
    fn counts_hit(&self, src: u32, dst: u32) -> bool {
        let (s, d) = (self.owner_of(src), self.owner_of(dst));
        // An agent the game never introduced isn't anything we fight: its strikes (empty
        // defiance-bar hits on the squad, every 10-20 s) would hold a fight open for good.
        let kept = |id: u32| match self.registry.agent(id).map(|a| a.kind) {
            Some(AgentKind::Gadget) => self.counting.wvw_gadgets,
            Some(AgentKind::Npc) => self.counting.wvw_npcs && !self.registry.is_critter(id),
            Some(AgentKind::Player) => true,
            Some(AgentKind::Unknown) | None => false,
        };
        let (ss, ds) = (self.squad(s), self.squad(d));
        (ss && !ds && kept(d)) || (ds && !ss && kept(s))
    }

    /// True if `ev` is a `Map` for a different map or shard than the current one. The first
    /// `Map`, and a periodic re-push of the current one, are not changes.
    fn map_changed(&self, ev: &Event) -> bool {
        match (self.map, *ev) {
            (
                Some(Event::Map {
                    map_id: old_map,
                    shard: old_shard,
                    ..
                }),
                Event::Map { map_id, shard, .. },
            ) => (old_map, old_shard) != (map_id, shard),
            _ => false,
        }
    }

    /// Remember a `Tag` or `SquadMember` of the current tick (see `tick_tags`).
    fn note_tag(&mut self, time_ms: u64, ev: &Event) {
        if let Event::Tag { .. } | Event::SquadMember { .. } = ev {
            if self.tick_tags.0 != time_ms {
                self.tick_tags = (time_ms, Vec::new());
            }
            self.tick_tags.1.push(*ev);
        }
    }

    /// A new map at `time_ms`: instance ids are reused per map, so forget everything keyed by
    /// them, but the tags sent in the map change's own tick, which are the new map's.
    fn forget_instances(&mut self, time_ms: u64) {
        self.registry.reset_instances();
        let (at, tags) = std::mem::take(&mut self.tick_tags);
        if at == time_ms {
            for ev in &tags {
                self.registry.apply(time_ms, ev);
            }
        }
        self.buffs.clear();
        self.casts.clear();
        self.effects.clear();
        self.condi.forget_instances();
        self.target = 0;
        self.server.map_loaded();
        self.pov = None;
    }

    /// Keep the buff stacks current, in and out of fights.
    fn track_buffs(&mut self, time_ms: u64, ev: &Event) {
        match *ev {
            Event::BuffApply { .. }
            | Event::BuffRemove { .. }
            | Event::BuffRemoveAll { .. }
            | Event::BuffStack { .. } => {
                self.buffs.apply(time_ms, ev);
            }
            Event::AgentRemove { id } => self.buffs.forget_agent(id),
            _ => {}
        }
        self.casts.apply(time_ms, ev);
        self.effects.apply(ev);
        self.condi.apply(ev);
        if let Event::Target { id } = *ev {
            self.target = id;
        }
        self.server.apply(time_ms, ev);
        self.squad_markers.apply(ev);
        let map = match self.map {
            Some(Event::Map { map_id, .. }) => Some(map_id),
            _ => None,
        };
        self.wvw.apply(ev, map);
        self.wvw_teams.apply(ev);
    }

    /// The POV's side (the squad, and its team in a PvP match), or anyone with the dev trigger.
    fn squad(&self, id: u32) -> bool {
        self.rules.trigger == Trigger::Any || self.registry.is_side(id)
    }

    /// The map is a PvP match map: the fight is the match.
    fn pvp_match(&self) -> bool {
        self.registry.pvp_match()
    }

    /// Follow the map's kind after a `Map` (and after `forget_instances`, which keeps it).
    fn note_map(&mut self, ev: &Event) {
        self.registry.set_pvp_match(pvp_map(Some(*ev)));
    }

    /// The player left the map (a map change or a loading screen). In a PvP match the fight ends
    /// at its side's last activity, so the scoreboard wait after the match isn't counted.
    fn end_map_exit(&mut self, time_ms: u64) -> Option<FightOutcome> {
        let a = self.active.as_mut()?;
        a.fight.map_exit = true;
        let end = a.empty_since.unwrap_or(time_ms);
        if let Some(o) = self.end_pending_kill(end) {
            return o;
        }
        if self.registry.pvp_match() {
            let at = self.active.as_ref()?.last_activity_ms;
            self.end_waiting(at, EndReason::MapExit)
        } else {
            self.end_now(time_ms, EndReason::MapExit)
        }
    }

    pub fn push(&mut self, time_ms: u64, ev: &Event) -> Option<FightOutcome> {
        self.now_ms = self.now_ms.max(time_ms);
        let mut outcome = self.check_inactive(time_ms);
        self.note_tag(time_ms, ev);

        match *ev {
            Event::Status {
                unix_s,
                group_state,
                ..
            } => {
                self.status = Some(*ev);
                self.unix_at = Some((time_ms, unix_s));
                if group_state[0] != CORE_LIVE {
                    self.blocked = true;
                    if let Some(a) = self.active.as_mut() {
                        // The log records why it ended: the tripped state, not the start one.
                        a.fight.status = Some(*ev);
                        a.fight.unix_at = Some((time_ms, unix_s));
                        outcome = self.end_now(time_ms, EndReason::Status);
                    }
                } else {
                    self.blocked = false;
                    self.record(time_ms, ev);
                    if let Some(a) = self.active.as_mut() {
                        a.fight.status = Some(*ev);
                        a.fight.unix_at = Some((time_ms, unix_s));
                    }
                }
            }
            Event::Map { .. } => {
                if self.map_changed(ev) {
                    if self.active.is_some() {
                        outcome = self.end_map_exit(time_ms);
                    }
                    self.forget_instances(time_ms);
                } else if let Some(a) = self.active.as_mut() {
                    // First sight of the map while recording: it is this fight's map.
                    a.fight.map.get_or_insert(*ev);
                }
                self.map = Some(*ev);
                self.note_map(ev);
            }
            Event::LogControl { action, .. } => match action {
                LogAction::End => {
                    if self.active.is_some() {
                        outcome = self.end_now(time_ms, EndReason::LogControl);
                    }
                }
                LogAction::Start => {
                    if self.active.is_none() && !self.blocked {
                        self.start(time_ms, None, None);
                    }
                }
            },
            // The POV despawning is a loading screen (a map change or a logout): the game sends
            // the new map's agents, the POV under a new id and a passing team, seconds before the
            // `Map`. Kept, they would make the old fight's POV and team the new map's, and the
            // log would lose its squad. End the fight here, as the map exit it is.
            Event::AgentRemove { id }
                if self.active.is_some() && self.registry.pov() == Some(id) =>
            {
                outcome = self.end_map_exit(time_ms);
                self.registry.apply(time_ms, ev);
            }
            _ => {
                let boss = if self.blocked {
                    None
                } else {
                    self.boss_trigger(ev)
                };
                // A boss pull starts its log, ending the one recording where it starts: a map log
                // (trash before the boss), or a boss log already won (the next boss, back to back)
                // or whose targets are all dead or gone with no win seen (a repeat kill of a
                // Reward-judged boss, which gets no reward).
                let pull = boss.and_then(|enc| match self.active.as_ref().map(|a| &a.boss) {
                    None => Some((enc, None)),
                    Some(None) => Some((enc, Some(EndReason::Encounter))),
                    Some(Some(b)) if b.success_at.is_some() && b.enc.id != enc.id => {
                        Some((enc, Some(EndReason::Success)))
                    }
                    Some(Some(b)) if b.finished() && b.enc.id != enc.id => {
                        Some((enc, Some(EndReason::Reset)))
                    }
                    Some(Some(_)) => None,
                });
                if let Some((enc, end)) = pull {
                    match end {
                        // The win (or the finished encounter) keeps everything up to the pull.
                        Some(reason @ (EndReason::Success | EndReason::Reset)) => {
                            outcome = self.end_at(time_ms, reason);
                        }
                        Some(reason) => outcome = self.end_now(time_ms, reason),
                        None => {}
                    }
                    self.start(time_ms, Some(ev), Some(enc));
                } else if self.active.is_none() {
                    let triggers = self.triggers(ev);
                    if triggers && !self.blocked {
                        // The snapshot is taken before the trigger is applied (one ENTER row).
                        self.start(time_ms, Some(ev), None);
                    } else {
                        self.registry.apply(time_ms, ev);
                        if let Event::Pov { id } = *ev {
                            self.pov = Some(id);
                        }
                    }
                } else if let Some(o) = self.record_active(time_ms, ev) {
                    outcome = Some(o);
                }
            }
        }
        // After the event: a fight's snapshot (taken in `start`) holds the stacks before it, and
        // the assembler replays the fight's own buff events over it.
        self.track_buffs(time_ms, ev);
        outcome
    }

    /// Apply a historic event (pushed before the app attached to the ring) for state only:
    /// agents, names, teams, combat flags, health, POV, map and status. It never starts,
    /// extends or ends a fight, so replaying a ring cannot rewrite logs already written.
    /// Call it only while no fight is recording (the catch-up right after opening a ring).
    pub fn prime(&mut self, time_ms: u64, ev: &Event) {
        self.track_buffs(time_ms, ev);
        self.note_tag(time_ms, ev);
        match *ev {
            Event::Status {
                unix_s,
                group_state,
                ..
            } => {
                self.status = Some(*ev);
                self.unix_at = Some((time_ms, unix_s));
                self.blocked = group_state[0] != CORE_LIVE;
            }
            Event::Map { .. } => {
                if self.map_changed(ev) {
                    self.forget_instances(time_ms);
                }
                self.map = Some(*ev);
                self.note_map(ev);
            }
            Event::Pov { id } => {
                self.registry.apply(time_ms, ev);
                self.pov = Some(id);
            }
            Event::AgentAdd { .. }
            | Event::AgentName { .. }
            | Event::AgentRemove { .. }
            | Event::Team { .. }
            | Event::Combat { .. }
            | Event::Health { .. }
            | Event::State { .. } => self.registry.apply(time_ms, ev),
            Event::BuffApply { .. }
            | Event::BuffRemove { .. }
            | Event::BuffRemoveAll { .. }
            | Event::BuffStack { .. }
            | Event::CastStart { .. }
            | Event::CastEnd { .. }
            | Event::WeaponSwap { .. }
            | Event::ActionSpeed { .. }
            | Event::Glider { .. }
            | Event::AgentFlags { .. }
            | Event::AgentInfo { .. }
            | Event::GadgetCapture { .. }
            | Event::GadgetModel { .. }
            | Event::GadgetShape { .. }
            | Event::Jump { .. }
            | Event::FlyTo { .. }
            | Event::Teleport { .. }
            | Event::GadgetAnimation { .. }
            | Event::Transform { .. }
            | Event::AgentMaster { .. }
            | Event::AttackTarget { .. }
            | Event::AgentGuild { .. }
            | Event::AgentGuid { .. }
            | Event::Breakbar { .. }
            | Event::EffectGround { .. }
            | Event::EffectGroundRemove { .. }
            | Event::EffectAgent { .. }
            | Event::EffectAgentRemove { .. }
            | Event::MissileCreate { .. }
            | Event::MissileLaunch { .. }
            | Event::MissileRemove { .. }
            | Event::MissileEffect { .. }
            | Event::SquadGroup { .. }
            // Tags up and squad roles held when core attached: they seed the next fight's start
            // rows, and the poll sends them only on change.
            | Event::Tag { .. }
            | Event::SquadMember { .. } => self.registry.apply(time_ms, ev),
            Event::Strike { .. }
            | Event::ServerTick { .. }
            | Event::CoreStats { .. }
            | Event::GearAttrs { .. }
            | Event::GearSkill { .. }
            | Event::BuffFormula { .. }
            | Event::SquadMarker { .. }
            | Event::WvwObjective { .. }
            | Event::Reward { .. }
            | Event::WvwTeam { .. }
            | Event::WvwWorld { .. }
            | Event::WvwSupply { .. }
            | Event::WvwSlot { .. }
            | Event::BuffDamage { .. }
            | Event::Heal { .. }
            | Event::RelayHeal { .. }
            | Event::RelayBuffDamage { .. }
            | Event::GroupKey { .. }
            | Event::ReadyCheck { .. }
            | Event::Target { .. }
            | Event::RelayCombat { .. }
            | Event::LogControl { .. }
            | Event::Motion { .. }
            | Event::Barrier { .. } => {}
        }
    }

    /// A fight is recording.
    pub fn recording(&self) -> bool {
        self.active.is_some()
    }

    /// The encounter of the boss log recording, if one is (`None` for a map log).
    pub fn encounter(&self) -> Option<&'static Encounter> {
        self.active.as_ref()?.boss.as_ref().map(|b| b.enc)
    }

    /// Start time (game ms) of the fight recording, if any.
    pub fn fight_start_ms(&self) -> Option<u64> {
        self.active.as_ref().map(|a| a.fight.start_ms)
    }

    /// The squad is fighting right now: what holds back enemy details and plugin notices. A
    /// fight is recording and, in WvW, the squad hit or was hit by an enemy player, or by a
    /// guard or siege the counting settings keep, in the last `ENGAGED_MS`. The recording runs
    /// on through pauses (it ends `enemy_gap_ms` after the last such hit, or when the squad
    /// leaves combat); this doesn't.
    pub fn engaged(&self) -> bool {
        if self.active.is_none() {
            return false;
        }
        !self.enemy_players_known()
            || self
                .last_hit_ms
                .is_some_and(|t| self.now_ms.saturating_sub(t) <= ENGAGED_MS)
    }

    /// The current map id, if a `Map` was seen.
    pub fn map_id(&self) -> Option<u32> {
        match self.map {
            Some(Event::Map { map_id, .. }) => Some(map_id),
            _ => None,
        }
    }

    /// The current map type (MumbleLink's), if a `Map` was seen.
    pub fn map_type(&self) -> Option<u32> {
        match self.map {
            Some(Event::Map { map_type, .. }) => Some(map_type),
            _ => None,
        }
    }

    /// The agent registry as it is now.
    /// The buff stacks as of now (in and out of fights).
    pub fn buff_stacks(&self) -> &Stacks {
        &self.buffs
    }

    /// The condition model's formulas and stats as of now.
    pub fn condi_known(&self) -> &Known {
        &self.condi
    }

    /// The squad's ground markers, as the poll last sent them.
    pub fn squad_markers(&self) -> &SquadMarkers {
        &self.squad_markers
    }

    /// The WvW team ids by colour slot (red, blue, green), as the poll last sent them.
    pub fn wvw_teams(&self) -> Teams {
        self.wvw_teams
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// While the recording fight waits for the squad to come back (`regroup_ms`): when the last
    /// squad member left combat. `None` otherwise (always with no grace).
    pub fn waiting_since(&self) -> Option<u64> {
        self.active.as_ref()?.empty_since
    }

    pub fn tick(&mut self, now_ms: u64) -> Option<FightOutcome> {
        self.now_ms = self.now_ms.max(now_ms);
        self.check_inactive(now_ms)
    }

    /// Count events lost on the ring. They precede whatever the next read delivers, so call
    /// this before pushing that read's events. With no fight recording, they are charged to
    /// the next fight that starts.
    pub fn note_dropped(&mut self, n: u64) {
        match self.active.as_mut() {
            Some(a) => a.fight.dropped = a.fight.dropped.saturating_add(n),
            None => self.pending_dropped = self.pending_dropped.saturating_add(n),
        }
    }

    /// The ring header's group state and DLL version. A fight that starts before any `Status`
    /// event was seen (the app attached after the ring lapped past it) uses these instead.
    pub fn set_header_status(&mut self, group_state: [u8; 16], dll_version: u32) {
        self.header_status = Some((group_state, dll_version));
    }

    /// End a recording fight at its last activity (shutdown), or at the last exit if it is
    /// waiting for the squad to come back.
    pub fn flush(&mut self) -> Option<FightOutcome> {
        let a = self.active.as_ref()?;
        let end = a.empty_since.unwrap_or(a.last_activity_ms);
        if let Some(o) = self.end_pending_kill(end) {
            return o;
        }
        let a = self.active.as_ref()?;
        match a.empty_since {
            Some(at) => self.end_waiting(at, EndReason::Shutdown),
            None => {
                let at = a.last_activity_ms;
                self.end_at(at, EndReason::Shutdown)
            }
        }
    }

    fn check_inactive(&mut self, now_ms: u64) -> Option<FightOutcome> {
        let a = self.active.as_ref()?;
        if a.boss.is_some() {
            return self.check_boss(now_ms);
        }
        // WvW: the enemies stopped. Squad members still in combat, or fighting guards or siege
        // the counting settings leave out, don't hold the fight open; it ends at the last
        // counted hit and drops what came after, like a wait in vain.
        let last = a.last_contact_ms;
        if self.enemy_gap_applies() && now_ms.saturating_sub(last) > self.rules.enemy_gap_ms {
            return self.end_waiting(last, EndReason::NoEnemies);
        }
        // While waiting for the squad to come back, the wait governs (it may be longer than
        // `inactive_ms`).
        if let Some(at) = a.empty_since {
            return if now_ms.saturating_sub(at) > self.rules.regroup_ms {
                self.end_waiting(at, EndReason::RegroupTimeout)
            } else {
                None
            };
        }
        let last = a.last_activity_ms;
        let idle = if self.pvp_match() {
            PVP_IDLE_MS
        } else {
            self.rules.inactive_ms
        };
        if now_ms.saturating_sub(last) > idle {
            self.end_at(last, EndReason::Inactive)
        } else {
            None
        }
    }

    /// A boss log's end rules, in order: the win (after its tail), a wipe (the squad out of
    /// combat for `WIPE_GRACE_MS`, or when the boss resets after it), a reset (the targets out
    /// of combat or despawned while the squad still fights), and
    /// `BOSS_IDLE_MS` without squad activity. Each ends at its moment and drops what came after.
    /// A pending buff-judged kill is confirmed first, and holds off a wipe or a reset.
    fn check_boss(&mut self, now_ms: u64) -> Option<FightOutcome> {
        self.active.as_mut()?.boss.as_mut()?.confirm(now_ms);
        let a = self.active.as_ref()?;
        let b = a.boss.as_ref()?;
        if let Some(at) = b.success_end() {
            return (now_ms > at)
                .then(|| self.end_waiting(at, EndReason::Success))
                .flatten();
        }
        if b.pending.is_some() {
            return self.check_boss_idle(now_ms);
        }
        if let Some(at) = a
            .empty_since
            .filter(|&at| now_ms.saturating_sub(at) > WIPE_GRACE_MS)
        {
            return self.end_waiting(at, EndReason::Wipe);
        }
        if let Some((at, end)) = b.reset_end(now_ms) {
            // The squad already out of combat when the boss reset: that's a wipe, at its last exit.
            return match a.empty_since.filter(|&e| e <= at) {
                Some(e) => self.end_waiting(e, EndReason::Wipe),
                None => self.end_waiting(end, EndReason::Reset),
            };
        }
        self.check_boss_idle(now_ms)
    }

    /// A boss log's last end rule: `BOSS_IDLE_MS` without squad activity.
    fn check_boss_idle(&mut self, now_ms: u64) -> Option<FightOutcome> {
        let last = self.active.as_ref()?.last_activity_ms;
        if now_ms.saturating_sub(last) > BOSS_IDLE_MS {
            self.end_at(last, EndReason::Inactive)
        } else {
            None
        }
    }

    fn record(&mut self, time_ms: u64, ev: &Event) {
        if self.keep_events
            && let Some(a) = self.active.as_mut()
        {
            a.fight.events.push((time_ms, *ev));
        }
    }

    /// Whether `ev`, while no fight is recording, starts one: a squad member entering combat, or a
    /// strike or condition tick from or on a squad member who is still in combat. A fight ends
    /// after `inactive_ms` without squad activity even when nobody left combat; with no combat
    /// enter to come, hitting again must start the next fight (before, it was dropped until the
    /// squad left combat and entered it again).
    fn triggers(&self, ev: &Event) -> bool {
        let fighting = |id: u32| {
            self.squad(id) && self.registry.agent(id).is_some_and(|a| a.in_combat)
        };
        match *ev {
            Event::Combat { id, in_combat: true } => self.squad(id),
            Event::Strike { src, dst, .. } | Event::BuffDamage { src, dst, .. } => {
                fighting(src) || fighting(dst)
            }
            _ => false,
        }
    }

    /// The encounter `ev` starts, outside WvW and PvP matches: a trigger agent entering combat,
    /// or a strike or condition tick between a trigger agent and a squad member (pets and
    /// gadgets count as their owner).
    fn boss_trigger(&self, ev: &Event) -> Option<&'static Encounter> {
        if self.map_type().is_some_and(counts_as_wvw) || self.pvp_match() {
            return None;
        }
        // Before the first `Map`, the map's kind is unknown: it may be WvW.
        let map_id = self.map_id()?;
        let encounter = |id: u32| {
            let a = self.registry.agent(id)?;
            by_trigger(a.species, a.kind == AgentKind::Gadget, map_id)
        };
        match *ev {
            Event::Combat { id, in_combat: true } => encounter(id),
            _ => self.squad_foe(ev).and_then(encounter),
        }
    }

    /// For a strike or condition tick between the squad and something else, that something
    /// (its owner, for pets and gadgets).
    fn squad_foe(&self, ev: &Event) -> Option<u32> {
        match *ev {
            Event::Strike { src, dst, .. } | Event::BuffDamage { src, dst, .. } => {
                let (s, d) = (self.owner_of(src), self.owner_of(dst));
                if self.squad(s) && !self.squad(d) {
                    Some(d)
                } else if self.squad(d) && !self.squad(s) {
                    Some(s)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Start a fight. `trigger` is the event that starts it, applied after the snapshot; `enc`
    /// makes it a boss log.
    fn start(&mut self, time_ms: u64, trigger: Option<&Event>, enc: Option<&'static Encounter>) {
        // Earlier lives of reused ids that ended before now: this fight's rows cannot name them.
        self.registry.prune_lives(time_ms);
        let start_snapshot: Vec<AgentInfo> = self.registry.live_agents().cloned().collect();
        let mut squad_seen = BTreeSet::new();
        let mut squad_info = BTreeMap::new();
        let pov_team = self
            .pov
            .and_then(|p| self.registry.agent(p))
            .and_then(|x| x.team);
        let mut in_combat = BTreeSet::new();
        let status = self.status.or_else(|| {
            self.header_status
                .map(|(group_state, dll_version)| Event::Status {
                    unix_s: 0,
                    dll_version,
                    group_state,
                })
        });
        for a in &start_snapshot {
            if self.squad(a.id) {
                squad_seen.insert(a.id);
                if squad_fields(a, pov_team) {
                    squad_info.insert(a.id, a.clone());
                }
                if a.in_combat {
                    in_combat.insert(a.id);
                }
            }
        }
        let boss = enc.map(|enc| Boss {
            enc,
            targets: start_snapshot
                .iter()
                .filter(|a| is_meter_target(enc, a.species, a.kind))
                .map(|a| {
                    let state = TargetState {
                        species: a.species,
                        in_combat: a.in_combat,
                        engaged: a.in_combat,
                        extra: !enc.is_target(a.species),
                        ..TargetState::default()
                    };
                    (a.id, state)
                })
                .collect(),
            success_at: None,
            gone_since: None,
            exit_since: None,
            pending: None,
            last_act: None,
            tail_from: None,
            cm: start_snapshot.iter().any(|a| {
                let species = matches!(enc.end, End::Buff(r) if r.cm_species.contains(&a.species));
                let health = enc.is_target(a.species)
                    && a.health
                        .zip(enc.cm_max_hp)
                        .is_some_and(|((_, max), cm)| max >= cm);
                species || health
            }),
        });
        self.active = Some(Active {
            fight: Fight {
                fight_id: new_fight_id(time_ms),
                start_ms: time_ms,
                end_ms: time_ms,
                events: Vec::new(),
                start_snapshot,
                map: self.map,
                pov: self.pov,
                status,
                unix_at: self.unix_at,
                dropped: std::mem::take(&mut self.pending_dropped),
                squad_seen,
                squad_info,
                buffs: self.buffs.clone(),
                casts: self.casts.clone(),
                effects: self.effects.clone(),
                server: self.server,
                squad_markers: self.squad_markers,
                wvw: self.wvw.clone(),
                wvw_teams: self.wvw_teams,
                condi: self.condi.clone(),
                start_target: self.target,
                condi_write: self.rules.condi_write,
                map_exit: false,
                start_reason: if trigger.is_some() {
                    StartReason::Combat
                } else {
                    StartReason::LogControl
                },
                encounter: enc.map(|e| e.id),
                end_reason: None,
            },
            boss,
            last_activity_ms: time_ms,
            in_combat,
            counted: false,
            empty_since: None,
            enemies: BTreeMap::new(),
            last_contact_ms: time_ms,
        });
        if let Some(ev) = trigger {
            // Cannot end the fight: it only adds to the in-combat set.
            let _ = self.record_active(time_ms, ev);
        }
    }

    /// Apply and record an event while a fight is recording. Returns an outcome if it ends it.
    fn record_active(&mut self, time_ms: u64, ev: &Event) -> Option<FightOutcome> {
        self.registry.apply(time_ms, ev);
        if let Event::Pov { id } = *ev {
            self.pov = Some(id);
        }
        let seen: Vec<u32> = named_ids(ev)
            .into_iter()
            .flatten()
            .filter(|&id| self.squad(id))
            .collect();
        // A member identified while already in combat (the poll names squad members up to a
        // couple of seconds after they appear) counts as in combat from now on.
        let fighting: Vec<u32> = seen
            .iter()
            .copied()
            .filter(|&id| self.registry.agent(id).is_some_and(|x| x.in_combat))
            .collect();
        // `back`: the squad is fighting again (a combat enter or a squad hit; an exit is not).
        let (mut activity, mut empties, mut back) = (false, false, false);
        let counted = match *ev {
            Event::Strike { src, dst, value, .. } | Event::BuffDamage { src, dst, value, .. }
                if value != 0 =>
            {
                !self.skipping() || self.counts_hit(src, dst)
            }
            _ => false,
        };
        // Any strike or tick counts, a blocked or evaded one too: the enemy was in the fight.
        let enemy = match *ev {
            Event::Strike { src, dst, .. } | Event::BuffDamage { src, dst, .. } => self
                .enemy_fought(src, dst)
                .map(|id| (id, self.registry.agent(id).and_then(|a| a.account_guid))),
            _ => None,
        };
        // A hit between the squad and something counted: what keeps a WvW fight going.
        let contact = enemy.is_some()
            || match *ev {
                Event::Strike { src, dst, .. } | Event::BuffDamage { src, dst, .. } => {
                    self.counts_hit(src, dst)
                }
                _ => false,
            };
        // Members who despawned (out of view, logged out) or left the squad while in combat: no
        // exit we count will come for them, so they must not hold the fight open. Kept, the
        // fight could end only by inactivity, which a busy squad never reaches.
        let gone: Vec<u32> = match *ev {
            Event::AgentRemove { .. } | Event::AgentAdd { .. } | Event::SquadGroup { .. } => self
                .active
                .as_ref()
                .map(|a| {
                    a.in_combat
                        .iter()
                        .copied()
                        .filter(|&id| {
                            !self.squad(id) || !self.registry.agent(id).is_some_and(|x| x.in_combat)
                        })
                        .collect()
                })
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let pvp = self.pvp_match();
        let foe = self.squad_foe(ev);
        if contact {
            self.last_hit_ms = Some(time_ms);
        }
        let a = self.active.as_mut()?;
        if let Some(b) = a.boss.as_mut() {
            b.apply(time_ms, ev, foe);
        }
        a.counted |= counted;
        if contact {
            a.last_contact_ms = time_ms;
        }
        if let Some((id, guid)) = enemy {
            let e = a.enemies.entry(id).or_insert((time_ms, None));
            e.1 = guid.or(e.1);
        }
        // One of them while waiting: the squad is in combat again, so the wait is over.
        if !fighting.is_empty() {
            a.empty_since = None;
        }
        a.in_combat.extend(fighting);
        if self.keep_events {
            a.fight.events.push((time_ms, *ev));
        }
        if let Event::Pov { id } = *ev {
            a.fight.pov = Some(id);
        }
        a.fight.squad_seen.extend(seen.iter().copied());
        let pov_team = a
            .fight
            .pov
            .and_then(|p| self.registry.agent(p))
            .and_then(|x| x.team);
        for &id in &seen {
            let Some(x) = self.registry.agent(id).filter(|x| squad_fields(x, pov_team)) else {
                continue;
            };
            let same = a.fight.squad_info.get(&id).is_some_and(|k| {
                k.subgroup == x.subgroup && k.account == x.account && k.prof == x.prof
            });
            if !same {
                a.fight.squad_info.insert(id, x.clone());
            }
        }
        match *ev {
            Event::Strike { src, dst, .. } | Event::BuffDamage { src, dst, .. } => {
                activity = seen.contains(&src) || seen.contains(&dst);
                back = activity;
            }
            Event::Combat { id, in_combat } if seen.contains(&id) => {
                activity = true;
                if in_combat {
                    back = true;
                    a.in_combat.insert(id);
                } else {
                    empties = a.in_combat.remove(&id) && a.in_combat.is_empty();
                }
            }
            // Left the squad mid-fight, then left combat: the exit still counts.
            Event::Combat {
                id,
                in_combat: false,
            } => {
                empties = a.in_combat.remove(&id) && a.in_combat.is_empty();
            }
            _ => {}
        }
        for id in gone {
            empties |= a.in_combat.remove(&id) && a.in_combat.is_empty();
        }
        if activity {
            a.last_activity_ms = time_ms;
        }
        if back {
            a.empty_since = None;
        }
        // A PvP match goes on while its side is out of combat (dead, or running back).
        if !empties || pvp {
            None
        } else if self.rules.regroup_ms == 0 && a.boss.is_none() {
            self.end_at(time_ms, EndReason::SquadLeftCombat)
        } else {
            a.empty_since = Some(time_ms);
            None
        }
    }

    /// A boss log that has to end at `end` (a map exit, a shutdown) while a buff-judged kill is
    /// pending: it's the kill, ending `BOSS_TAIL_MS` after the later of it and the boss's last
    /// strike or cast, but not past `end` (and never before the kill). `None` with no kill
    /// pending.
    fn end_pending_kill(&mut self, end: u64) -> Option<Option<FightOutcome>> {
        let b = self.active.as_ref()?.boss.as_ref()?;
        let at = b.pending?;
        let end = (b.quiet_from(at) + BOSS_TAIL_MS).min(end).max(at);
        Some(self.end_waiting(end, EndReason::Success))
    }

    /// End the recording fight now (map change, core off, `LogControl::End`), or at the last
    /// exit if it is waiting for the squad to come back.
    fn end_now(&mut self, time_ms: u64, reason: EndReason) -> Option<FightOutcome> {
        match self.active.as_ref()?.empty_since {
            Some(at) => self.end_waiting(at, reason),
            None => self.end_at(time_ms, reason),
        }
    }

    /// End a fight that waited for the squad to come back and it didn't: it ends at the last
    /// exit, `at`, and everything recorded while waiting is dropped. None of it brought the squad
    /// back (a squad hit or combat enter would have cancelled the wait), but it can still be the
    /// squad's: heals, cleanses, boons and other non-strike events on or by squad members, as well
    /// as everything around them.
    fn end_waiting(&mut self, at: u64, reason: EndReason) -> Option<FightOutcome> {
        let a = self.active.as_mut()?;
        a.fight.events.retain(|&(t, _)| t <= at);
        self.end_at(at, reason)
    }

    fn end_at(&mut self, end_ms: u64, reason: EndReason) -> Option<FightOutcome> {
        let skipping = self.skipping();
        let active = self.active.take()?;
        let counted = active.counted;
        let mut fight = active.fight;
        fight.end_ms = end_ms.max(fight.start_ms);
        fight.end_reason = Some(reason);
        // Enemies fought up to the end (a fight that waited in vain ends at the last exit).
        let enemies = enemy_count(&active.enemies, fight.end_ms);
        let duration_ms = fight.end_ms - fight.start_ms;
        if duration_ms < self.rules.min_duration_ms {
            return Some(FightOutcome::Discarded {
                reason: DiscardReason::TooShort,
                duration_ms,
            });
        }
        // A PvP match is saved however few of its side were seen (solo queue: often just the POV).
        // So is a boss log: a solo kill is worth keeping.
        if fight.squad_seen.len() < self.rules.min_squad
            && !pvp_map(fight.map.or(self.map))
            && fight.encounter.is_none()
        {
            return Some(FightOutcome::Discarded {
                reason: DiscardReason::SmallSquad,
                duration_ms,
            });
        }
        if skipping && !counted {
            return Some(FightOutcome::Discarded {
                reason: DiscardReason::OnlySkippedTargets,
                duration_ms,
            });
        }
        let wvw = match fight.map.or(self.map) {
            Some(Event::Map { map_type, .. }) => crate::names::is_wvw_map(map_type),
            _ => false,
        };
        if wvw && enemies < self.rules.min_enemies {
            return Some(FightOutcome::Discarded {
                reason: DiscardReason::FewEnemies,
                duration_ms,
            });
        }
        if !self.rules.save.saves(self.fight_mode(&fight)) {
            return Some(FightOutcome::Discarded {
                reason: DiscardReason::ModeOff,
                duration_ms,
            });
        }
        Some(FightOutcome::Ended {
            fight,
            registry: self.registry.clone(),
        })
    }
}

/// An agent of `species` and `kind` is one of `enc`'s targets or extra targets.
fn is_meter_target(enc: &Encounter, species: u32, kind: AgentKind) -> bool {
    enc.is_meter_target(species) && (kind == AgentKind::Gadget) == enc.gadget
}

/// How many enemy players were fought by `end_ms`: one per account GUID, and one per instance
/// id whose GUID never came.
fn enemy_count(enemies: &BTreeMap<u32, (u64, Option<[u8; 16]>)>, end_ms: u64) -> usize {
    let mut guids = BTreeSet::new();
    let mut bare = 0;
    for &(_, guid) in enemies.values().filter(|(at, _)| *at <= end_ms) {
        match guid {
            Some(g) => {
                guids.insert(g);
            }
            None => bare += 1,
        }
    }
    guids.len() + bare
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assemble::build_log;
    use crate::extension;
    use crate::registry::tests::{add, name_events};
    use axidps_protocol::v2::{AgentKind, NameField};

    /// No regroup grace: a fight ends when the last squad member leaves combat, as arcdps does.
    fn p() -> Processor {
        Processor::new(WvwRules {
            regroup_ms: 0,
            ..WvwRules::default()
        })
    }

    /// The default rules: a fight waits 5 s for the squad to come back.
    fn p_grace() -> Processor {
        Processor::new(WvwRules::default())
    }

    /// Add `n` squad players (ids 1..=n) through AgentAdd + AgentName.
    fn squad(p: &mut Processor, n: u32) {
        for id in 1..=n {
            p.push(0, &add(id, 1));
            for e in name_events(id, NameField::Character, &format!("Char {id}")) {
                p.push(0, &e);
            }
            for e in name_events(id, NameField::Account, &format!(":Alpha.{id:04}")) {
                p.push(0, &e);
            }
        }
    }

    fn enemy(p: &mut Processor, id: u32) {
        p.push(
            0,
            &Event::AgentAdd {
                id,
                kind: AgentKind::Player,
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

    fn combat(id: u32, in_combat: bool) -> Event {
        Event::Combat { id, in_combat }
    }

    fn strike(src: u32, dst: u32) -> Event {
        Event::Strike {
            src,
            dst,
            skill: 1,
            value: 10,
            overstack: 0,
            result: 0,
        }
    }

    fn ended(o: Option<FightOutcome>) -> (Fight, Registry) {
        match o {
            Some(FightOutcome::Ended { fight, registry }) => (fight, registry),
            other => panic!("expected Ended, got {other:?}"),
        }
    }

    #[test]
    fn each_fight_gets_its_own_id() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.push(1000, &combat(2, true));
        p.push(12_000, &combat(1, false));
        let (a, _) = ended(p.push(15_000, &combat(2, false)));
        p.push(100_000, &combat(1, true));
        p.push(101_000, &combat(2, true));
        p.push(112_000, &combat(1, false));
        let (b, _) = ended(p.push(115_000, &combat(2, false)));
        assert_ne!(a.fight_id, [0; 16]);
        assert_ne!(b.fight_id, [0; 16]);
        assert_ne!(a.fight_id, b.fight_id);
    }

    /// The recorder's target before the fight seeds `start_target` (for `TRGT`'s first row); a
    /// map change forgets it, as it does the other instance ids.
    #[test]
    fn the_target_before_the_fight_seeds_the_fight() {
        let map = |map_id| Event::Map {
            map_id,
            map_type: 11,
            shard: 0,
            gw2_build: 1,
        };
        let mut p = p();
        p.push(0, &map(38));
        squad(&mut p, 6);
        enemy(&mut p, 100);
        p.push(500, &Event::Target { id: 100 });
        p.push(1000, &combat(1, true));
        assert_eq!(p.active.as_ref().unwrap().fight.start_target, 100);
        p.push(2000, &Event::Target { id: 0 });
        let (f, _) = ended(p.push(15_000, &combat(1, false)));
        assert_eq!(f.start_target, 100);

        p.push(20_000, &Event::Target { id: 100 });
        p.push(20_500, &map(39));
        squad(&mut p, 6);
        p.push(21_000, &combat(1, true));
        assert_eq!(p.active.as_ref().unwrap().fight.start_target, 0);
    }

    #[test]
    fn starts_on_squad_enter_not_on_enemy_enter() {
        let mut p = p();
        squad(&mut p, 6);
        enemy(&mut p, 100);
        p.push(500, &combat(100, true));
        p.push(600, &strike(100, 1));
        assert!(p.active.is_none());
        p.push(1000, &combat(1, true));
        let a = p.active.as_ref().unwrap();
        assert_eq!(a.fight.start_ms, 1000);
        // R1: snapshot before the trigger, trigger is the first event, exactly once.
        assert_eq!(a.fight.events, vec![(1000, combat(1, true))]);
        assert_eq!(a.fight.start_snapshot.len(), 7);
        assert!(
            !a.fight
                .start_snapshot
                .iter()
                .find(|x| x.id == 1)
                .unwrap()
                .in_combat
        );
        assert_eq!(a.fight.squad_seen.len(), 6);
    }

    #[test]
    fn ends_when_last_squad_member_exits() {
        let mut p = p();
        squad(&mut p, 6);
        assert!(p.push(0, &combat(1, true)).is_none());
        p.push(1000, &combat(2, true));
        assert!(p.push(12_000, &combat(1, false)).is_none());
        let (f, reg) = ended(p.push(15_000, &combat(2, false)));
        assert_eq!((f.start_ms, f.end_ms), (0, 15_000));
        assert_eq!(f.events.last().unwrap().1, combat(2, false));
        assert!(reg.agent(1).is_some());
        assert!(p.active.is_none());
    }

    /// A member who despawns in combat (out of view, logged out) sends no exit: the others
    /// leaving still ends the fight.
    #[test]
    fn despawned_member_does_not_hold_the_fight() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.push(1000, &combat(2, true));
        assert!(p.push(5000, &Event::AgentRemove { id: 2 }).is_none());
        let (f, _) = ended(p.push(12_000, &combat(1, false)));
        assert_eq!(f.end_ms, 12_000);
    }

    /// The last member in combat despawning empties the fight: it ends (here at once, no grace).
    #[test]
    fn last_in_combat_member_despawning_ends_the_fight() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.push(1000, &combat(2, true));
        assert!(p.push(10_000, &combat(1, false)).is_none());
        let (f, _) = ended(p.push(12_000, &Event::AgentRemove { id: 2 }));
        assert_eq!(f.end_ms, 12_000);
    }

    /// A member who leaves the squad in view (re-added with no subgroup) mid-fight no longer
    /// holds it open.
    #[test]
    fn member_leaving_the_squad_does_not_hold_the_fight() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.push(1000, &combat(2, true));
        assert!(p.push(5000, &add(2, 0)).is_none());
        let (f, _) = ended(p.push(12_000, &combat(1, false)));
        assert_eq!(f.end_ms, 12_000);
    }

    /// A member who joins mid-fight and leaves before it ends: the fight keeps their squad
    /// identity for the log.
    #[test]
    fn squad_info_keeps_a_member_who_left() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.push(1000, &add(9, 2));
        for e in name_events(9, NameField::Account, ":Alpha.0009") {
            p.push(1000, &e);
        }
        p.push(1500, &combat(9, true));
        p.push(3000, &add(9, 0));
        let (f, _) = ended(p.push(12_000, &combat(1, false)));
        let k = f.squad_info.get(&9).expect("joined mid-fight");
        assert_eq!((k.subgroup, k.account.as_str()), (Some(2), ":Alpha.0009"));
        assert!(f.squad_info.contains_key(&1), "in the squad at the start");
    }

    /// The squad leaves combat and is back within the grace: still one fight.
    #[test]
    fn regroup_within_grace_keeps_one_fight() {
        let mut p = p_grace();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        assert!(p.push(15_000, &combat(1, false)).is_none());
        assert!(p.active.is_some());
        assert!(p.push(19_900, &combat(2, true)).is_none());
        p.push(30_000, &combat(2, false));
        let (f, _) = ended(p.tick(35_001));
        assert_eq!((f.start_ms, f.end_ms), (0, 30_000));
    }

    /// A squad hit while waiting cancels the wait; the fight ends later by inactivity.
    #[test]
    fn squad_hit_after_empty_keeps_fight() {
        let mut p = p_grace();
        squad(&mut p, 6);
        enemy(&mut p, 100);
        p.push(0, &combat(1, true));
        assert!(p.push(15_000, &combat(1, false)).is_none());
        p.push(17_000, &strike(1, 100));
        assert!(p.tick(22_001).is_none());
        assert!(p.active.is_some());
        assert!(p.tick(37_000).is_none());
        let (f, _) = ended(p.tick(37_001));
        assert_eq!(f.end_ms, 17_000);
    }

    /// Nobody comes back: the fight ends at the last exit, and the next enter is a new fight.
    #[test]
    fn empty_past_grace_ends_at_last_exit() {
        let mut p = p_grace();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        assert!(p.push(15_000, &combat(1, false)).is_none());
        assert!(p.tick(20_000).is_none());
        let (f, _) = ended(p.tick(20_001));
        assert_eq!(f.end_ms, 15_000);
        assert!(p.active.is_none());
        p.push(21_000, &combat(1, true));
        assert_eq!(p.active.as_ref().map(|a| a.fight.start_ms), Some(21_000));
    }

    /// Non-squad events seen while waiting are not kept in the ended fight.
    #[test]
    fn noise_after_empty_is_not_kept() {
        let mut p = p_grace();
        squad(&mut p, 6);
        enemy(&mut p, 100);
        enemy(&mut p, 101);
        p.push(0, &combat(1, true));
        p.push(15_000, &combat(1, false));
        p.push(16_000, &strike(100, 101));
        assert!(p.active.is_some(), "noise does not end or cancel the wait");
        let (f, _) = ended(p.tick(20_001));
        assert_eq!(f.end_ms, 15_000);
        assert!(f.events.last().unwrap().0 <= 15_000);
        assert_eq!(f.events.last().unwrap().1, combat(1, false));
    }

    /// A map change while waiting ends the fight at the last exit, as a map exit.
    #[test]
    fn map_change_while_waiting_ends_at_exit() {
        let mut p = p_grace();
        p.push(0, &map(38));
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.push(15_000, &combat(1, false));
        let (f, _) = ended(p.push(16_000, &map(39)));
        assert_eq!(f.end_ms, 15_000);
        assert!(f.map_exit);
    }

    /// The POV despawning (a loading screen) ends the fight before the new map's events: the
    /// POV's new id and passing team never become the fight's (they lost the log its squad).
    #[test]
    fn pov_despawn_ends_the_fight_as_a_map_exit() {
        let mut p = p();
        p.push(0, &map(38));
        squad(&mut p, 6);
        p.push(0, &Event::Pov { id: 1 });
        enemy(&mut p, 100);
        p.push(0, &combat(1, true));
        p.push(1_000, &strike(1, 100));
        let (f, reg) = ended(p.push(20_000, &Event::AgentRemove { id: 1 }));
        assert!(f.map_exit);
        assert_eq!(f.end_reason, Some(EndReason::MapExit));
        assert_eq!(f.pov, Some(1));
        assert_eq!(reg.agent(1).and_then(|a| a.team), Some(1));
        // The new map's POV, before its `Map`: no fight to land in.
        p.push(21_000, &Event::Pov { id: 7 });
        assert!(p.active.is_none());
    }

    /// A grace longer than `inactive_ms`: the wait governs, not inactivity. The fight still
    /// ends at the last exit, without the noise seen while waiting.
    #[test]
    fn grace_longer_than_inactivity_waits_it_out() {
        let mut p = Processor::new(WvwRules {
            regroup_ms: 25_000,
            ..WvwRules::default()
        });
        squad(&mut p, 6);
        enemy(&mut p, 100);
        enemy(&mut p, 101);
        p.push(0, &combat(1, true));
        p.push(15_000, &combat(1, false));
        p.push(16_000, &strike(100, 101));
        assert!(p.tick(35_001).is_none(), "inactivity does not end a waiting fight");
        assert!(p.tick(40_000).is_none());
        let (f, _) = ended(p.tick(40_001));
        assert_eq!(f.end_ms, 15_000);
        assert!(f.events.iter().all(|&(t, _)| t <= 15_000));
    }

    /// Core turning off while waiting ends the fight at the last exit, with the trip recorded.
    #[test]
    fn core_trip_while_waiting_ends_at_exit() {
        let mut p = p_grace();
        squad(&mut p, 6);
        enemy(&mut p, 100);
        enemy(&mut p, 101);
        p.push(0, &status(0, 1_700_000_000));
        p.push(0, &combat(1, true));
        p.push(15_000, &combat(1, false));
        p.push(16_000, &strike(100, 101));
        let (f, _) = ended(p.push(17_000, &status(2, 1_700_000_017)));
        assert_eq!(f.end_ms, 15_000);
        assert!(f.events.iter().all(|&(t, _)| t <= 15_000));
        assert!(matches!(f.status, Some(Event::Status { group_state, .. }) if group_state[0] == 2));
        assert_eq!(f.unix_at, Some((17_000, 1_700_000_017)));
    }

    /// `LogControl::End` while waiting ends the fight at the last exit.
    #[test]
    fn log_end_while_waiting_ends_at_exit() {
        let mut p = p_grace();
        squad(&mut p, 6);
        enemy(&mut p, 100);
        enemy(&mut p, 101);
        p.push(0, &combat(1, true));
        p.push(15_000, &combat(1, false));
        p.push(16_000, &strike(100, 101));
        let end = Event::LogControl {
            action: LogAction::End,
            reason: 0,
        };
        let (f, _) = ended(p.push(17_000, &end));
        assert_eq!(f.end_ms, 15_000);
        assert!(f.events.iter().all(|&(t, _)| t <= 15_000));
    }

    /// No grace: the last exit ends the fight at once (arcdps parity).
    #[test]
    fn zero_grace_ends_at_once() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        let (f, _) = ended(p.push(15_000, &combat(1, false)));
        assert_eq!(f.end_ms, 15_000);
        assert!(p.active.is_none());
    }

    /// `set_regroup_ms` changes the grace.
    #[test]
    fn set_regroup_ms_changes_the_grace() {
        let mut p = p_grace();
        p.set_regroup_ms(0);
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        assert!(p.push(15_000, &combat(1, false)).is_some());
    }

    /// A WvW fight (map type 9) with a 6-man squad, POV 1, and enemy players 100.. on team 2,
    /// with a minimum of `min` enemies.
    fn wvw_min(min: usize, map_type: u32, enemies: u32) -> Processor {
        let mut p = p();
        p.set_min_enemies(min);
        p.push(
            0,
            &Event::Map {
                map_id: 38,
                map_type,
                shard: 0,
                gw2_build: 1,
            },
        );
        squad(&mut p, 6);
        p.push(0, &Event::Pov { id: 1 });
        for id in 100..100 + enemies {
            enemy(&mut p, id);
        }
        p
    }

    /// A player or NPC on `team`, not in the squad.
    fn other(id: u32, kind: AgentKind, team: u32) -> Event {
        Event::AgentAdd {
            id,
            kind,
            prof: 1,
            elite: 0,
            species: 0,
            team,
            subgroup: 0,
            wvw_rank: 0,
            wvw_rank_def: 0,
        }
    }

    /// The squad fights enemies 100..100+n (hits on them, or hits from them), then leaves
    /// combat at 15 s.
    fn fight_enemies(p: &mut Processor, n: u32) -> Option<FightOutcome> {
        p.push(0, &combat(1, true));
        for (i, id) in (100..100 + n).enumerate() {
            let t = 1000 + i as u64 * 100;
            if i % 2 == 0 {
                p.push(t, &strike(1, id));
            } else {
                p.push(t, &strike(id, 2));
            }
        }
        p.push(15_000, &combat(1, false))
    }

    fn few_enemies(o: &Option<FightOutcome>) -> bool {
        matches!(
            o,
            Some(FightOutcome::Discarded {
                reason: DiscardReason::FewEnemies,
                ..
            })
        )
    }

    /// #96: under the minimum, a WvW fight's log is discarded; at it, saved.
    #[test]
    fn wvw_fight_needs_min_enemies() {
        let mut p = wvw_min(3, 9, 3);
        let o = fight_enemies(&mut p, 2);
        assert!(few_enemies(&o), "{o:?}");
        let mut p = wvw_min(3, 9, 3);
        ended(fight_enemies(&mut p, 3));
    }

    /// 0 (the default) keeps today's behaviour: a WvW fight with no enemy player is saved.
    #[test]
    fn no_min_enemies_saves_every_fight() {
        let mut p = wvw_min(0, 9, 0);
        ended(fight_enemies(&mut p, 0));
    }

    /// The minimum is a WvW rule: elsewhere (PvE, the Armistice Bastion lounge) it doesn't apply.
    #[test]
    fn min_enemies_is_wvw_only() {
        for map_type in [5, 18] {
            let mut p = wvw_min(5, map_type, 1);
            ended(fight_enemies(&mut p, 1));
        }
    }

    /// A mode switched off in the hub discards its fights' logs and only its own: WvW off
    /// drops a WvW fight but keeps a PvE one (map type 5), and the other way round.
    #[test]
    fn log_modes_switch_off_one_mode() {
        use crate::rules::LogModes;
        let modes = |wvw, pve| LogModes {
            wvw,
            pve,
            pvp: true,
        };
        for (modes, map_type, saved) in [
            (modes(false, true), 9, false),
            (modes(false, true), 5, true),
            (modes(true, false), 9, true),
            (modes(true, false), 5, false),
        ] {
            let mut p = wvw_min(0, map_type, 1);
            p.set_log_modes(modes);
            let o = fight_enemies(&mut p, 1);
            if saved {
                ended(o);
            } else {
                assert!(
                    matches!(
                        o,
                        Some(FightOutcome::Discarded {
                            reason: DiscardReason::ModeOff,
                            ..
                        })
                    ),
                    "{modes:?} map type {map_type}: {o:?}"
                );
            }
        }
    }

    /// The squad fights enemy 100 from 1 s to 12 s, then stays in combat hitting a guard (an
    /// NPC, 200) every 2 s up to `until`, the way a 40-man squad keeps someone in combat
    /// between fights. Returns the first outcome.
    fn enemies_then_guard(p: &mut Processor, until: u64) -> Option<FightOutcome> {
        p.push(0, &other(200, AgentKind::Npc, 3));
        p.push(0, &combat(1, true));
        let mut out = None;
        let mut t = 1000;
        while t <= 12_000 {
            out = out.or(p.push(t, &strike(1, 100)));
            t += 1000;
        }
        let mut t = 14_000;
        while t <= until {
            out = out.or(p.push(t, &strike(1, 200)));
            t += 2000;
        }
        out
    }

    /// Guards and NPCs not counted (the user's "WvW guards and NPCs" off).
    fn guards_off(p: &mut Processor) {
        p.set_counting(Counting {
            wvw_gadgets: true,
            wvw_npcs: false,
        });
    }

    /// 2026-12-04: arcdps split a squad's evening into 16 fights and axidps into 8, because a
    /// fight only ended once all 40 squad members left combat, and someone was always still
    /// fighting a guard. In WvW a fight now ends `enemy_gap_ms` after the last hit to or from
    /// an enemy player, at that hit, and drops what came after.
    #[test]
    fn wvw_fight_ends_when_enemies_stop() {
        let mut p = wvw_min(0, 9, 1);
        guards_off(&mut p);
        p.set_enemy_gap_ms(20_000);
        let (fight, _) = ended(enemies_then_guard(&mut p, 40_000));
        assert_eq!(fight.end_ms, 12_000);
        assert_eq!(fight.end_reason, Some(EndReason::NoEnemies));
        assert_eq!(fight.end_reason.unwrap().as_str(), "no_enemies");
        assert!(fight.events.iter().all(|&(t, _)| t <= 12_000));
        assert!(!p.recording() || p.fight_start_ms() > Some(12_000));
    }

    /// 2026-12-20 (Larvy): a WvW fight stayed "in combat" for minutes after the squad wiped and
    /// waypointed. The only hits left were empty defiance-bar strikes (result 10, value 0) on
    /// squad members from an agent the game never introduced, every 10-20 s; an unknown agent
    /// counted like a guard, so the enemies never "stopped". Only known guards, siege and players
    /// keep a fight going.
    #[test]
    fn hits_from_unknown_agents_dont_keep_the_fight_going() {
        let mut p = wvw_min(0, 9, 1);
        p.set_counting(Counting::SETTINGS_DEFAULT);
        p.set_enemy_gap_ms(20_000);
        p.push(0, &combat(1, true));
        let mut out = None;
        for t in (1000..=12_000).step_by(1000) {
            out = out.or(p.push(t, &strike(1, 100)));
        }
        for t in (14_000..=60_000).step_by(10_000) {
            let breakbar = Event::Strike {
                src: 11_201,
                dst: 2,
                skill: 23_276,
                value: 0,
                overstack: 0,
                result: 10,
            };
            out = out.or(p.push(t, &breakbar));
        }
        let (fight, _) = ended(out);
        assert_eq!(fight.end_reason, Some(EndReason::NoEnemies));
        assert_eq!(fight.end_ms, 12_000);
    }

    /// With guards counted, fighting them is part of the fight and keeps it going.
    #[test]
    fn counted_guards_keep_the_fight_going() {
        let mut p = wvw_min(0, 9, 1);
        p.set_enemy_gap_ms(20_000);
        assert!(enemies_then_guard(&mut p, 40_000).is_none());
        assert_eq!(p.fight_start_ms(), Some(0));
    }

    /// With guards counted, a critter (1 max health) still isn't one: hitting it keeps no fight
    /// going.
    #[test]
    fn critters_dont_keep_the_fight_going() {
        let mut p = wvw_min(0, 9, 1);
        p.set_enemy_gap_ms(20_000);
        p.push(0, &other(200, AgentKind::Npc, 3));
        p.push(0, &Event::Health { id: 200, pct_x100: 10_000, max: 1 });
        let (fight, _) = ended(enemies_then_guard(&mut p, 40_000));
        assert_eq!(fight.end_ms, 12_000);
        assert_eq!(fight.end_reason, Some(EndReason::NoEnemies));
    }

    /// 0 turns it off: the squad still in combat keeps the fight going, as before.
    #[test]
    fn enemy_gap_off_keeps_one_fight() {
        let mut p = wvw_min(0, 9, 1);
        guards_off(&mut p);
        p.set_enemy_gap_ms(0);
        assert!(enemies_then_guard(&mut p, 40_000).is_none());
        assert_eq!(p.fight_start_ms(), Some(0));
    }

    /// Only WvW: in PvE the squad fights NPCs, so they keep a fight going.
    #[test]
    fn enemy_gap_is_wvw_only() {
        let mut p = wvw_min(0, 5, 1);
        guards_off(&mut p);
        p.set_enemy_gap_ms(20_000);
        assert!(enemies_then_guard(&mut p, 40_000).is_none());
        assert_eq!(p.fight_start_ms(), Some(0));
    }

    /// With no team known for the POV no hit can be told to be on an enemy player, so the
    /// rule stays out of it rather than ending every fight.
    #[test]
    fn enemy_gap_needs_known_teams() {
        let mut p = p();
        guards_off(&mut p);
        p.set_enemy_gap_ms(20_000);
        p.push(0, &Event::Map { map_id: 38, map_type: 9, shard: 0, gw2_build: 1 });
        squad(&mut p, 6);
        enemy(&mut p, 100);
        assert!(enemies_then_guard(&mut p, 40_000).is_none());
        assert_eq!(p.fight_start_ms(), Some(0));
    }

    /// 2026-12-12: Team Breakdown hid specializations long after the last enemy, because the
    /// recording runs on through guard and siege fire. Fighting now is counted hits in the last
    /// `ENGAGED_MS`; with the default settings (guards off) a guard hit isn't one.
    #[test]
    fn engaged_follows_enemy_hits_not_the_recording() {
        let mut p = wvw_min(0, 9, 1);
        p.set_enemy_gap_ms(20_000);
        p.set_counting(Counting::SETTINGS_DEFAULT);
        assert!(!p.engaged());
        p.push(0, &other(200, AgentKind::Npc, 3));
        p.push(0, &combat(1, true));
        // In combat, but no enemy player yet: recording, not fighting.
        assert!(p.recording());
        assert!(!p.engaged());
        p.push(1000, &strike(1, 100));
        assert!(p.engaged());
        p.push(6000, &strike(1, 200));
        assert!(p.engaged());
        p.push(6001, &strike(1, 200));
        assert!(p.recording());
        assert!(!p.engaged());
        // A tick alone runs the window out too.
        p.push(7000, &strike(100, 1));
        assert!(p.engaged());
        p.tick(12_001);
        assert!(!p.engaged());
        p.tick(30_000);
        assert!(!p.engaged());
    }

    /// With "WvW guards and NPCs" on, guard hits count as fighting now too.
    #[test]
    fn engaged_follows_the_counting_settings() {
        let mut p = wvw_min(0, 9, 1);
        p.set_enemy_gap_ms(20_000);
        p.set_counting(Counting {
            wvw_gadgets: false,
            wvw_npcs: true,
        });
        p.push(0, &other(200, AgentKind::Npc, 3));
        p.push(0, &combat(1, true));
        p.push(1000, &strike(1, 200));
        assert!(p.engaged());
        p.tick(6001);
        assert!(!p.engaged());
    }

    /// Outside WvW (or with no team known) fighting now is the recording, as before.
    #[test]
    fn engaged_is_the_recording_outside_wvw() {
        let mut p = wvw_min(0, 5, 1);
        p.push(0, &other(200, AgentKind::Npc, 3));
        p.push(0, &combat(1, true));
        p.push(1000, &strike(1, 200));
        p.tick(15_000);
        assert_eq!(p.engaged(), p.recording());
        assert!(p.engaged());
    }

    /// The next enemy hit, with the squad still in combat, starts the next fight.
    #[test]
    fn next_enemy_hit_starts_the_next_fight() {
        let mut p = wvw_min(0, 9, 1);
        guards_off(&mut p);
        p.set_enemy_gap_ms(20_000);
        ended(enemies_then_guard(&mut p, 34_000));
        // Guard hits alone open fights that end with no enemy in them (discarded).
        let _ = p.push(60_000, &strike(1, 200));
        let _ = p.push(81_000, &strike(1, 200));
        let _ = p.push(90_000, &strike(1, 100));
        assert!(p.recording());
        let start = p.fight_start_ms().unwrap();
        assert!(start >= 81_000, "{start}");
    }

    /// Allies (same team, not squad), NPCs, and enemies hitting each other are not enemies
    /// fought; an enemy hit twice counts once.
    #[test]
    fn only_enemy_players_the_squad_fights_count() {
        let mut p = wvw_min(2, 9, 3);
        p.push(0, &other(50, AgentKind::Player, 1));
        p.push(0, &other(60, AgentKind::Npc, 2));
        p.push(0, &combat(1, true));
        p.push(1000, &strike(1, 50));
        p.push(1100, &strike(1, 60));
        p.push(1200, &strike(101, 102));
        p.push(1300, &strike(1, 100));
        p.push(1400, &strike(2, 100));
        let o = p.push(15_000, &combat(1, false));
        assert!(few_enemies(&o), "{o:?}");
    }

    /// An enemy's pet hitting the squad counts as its owner.
    #[test]
    fn an_enemy_pet_counts_as_its_owner() {
        let mut p = wvw_min(2, 9, 2);
        p.push(0, &other(61, AgentKind::Npc, 2));
        p.push(0, &Event::AgentMaster { id: 61, master: 101 });
        p.push(0, &combat(1, true));
        p.push(1300, &strike(1, 100));
        p.push(
            1400,
            &Event::BuffDamage {
                src: 61,
                dst: 3,
                buff: 736,
                value: 50,
                barrier: 0,
                stacks: 1,
            },
        );
        ended(p.push(15_000, &combat(1, false)));
    }

    /// One enemy player seen under two instance ids (out of view and back) counts once.
    #[test]
    fn an_enemy_with_two_ids_counts_once() {
        let mut p = wvw_min(2, 9, 2);
        let g = [7u8; 16];
        p.push(0, &Event::AgentGuid { id: 100, guid: g });
        p.push(0, &Event::AgentGuid { id: 101, guid: g });
        let o = fight_enemies(&mut p, 2);
        assert!(few_enemies(&o), "{o:?}");
    }

    /// A fight under the minimum still records (the live meter shows it); only its log is
    /// skipped when it ends.
    #[test]
    fn under_min_enemies_still_records() {
        let mut p = wvw_min(10, 9, 1);
        p.push(0, &combat(1, true));
        p.push(1000, &strike(1, 100));
        assert!(p.recording());
        assert!(few_enemies(&p.push(15_000, &combat(1, false))));
    }

    /// Replay 2026-11-24 (log 21:34:53): 19 members entered combat before the poll had marked
    /// them squad; one member's exit then ended the fight while they still fought. A member who
    /// becomes squad while in combat counts as in combat.
    #[test]
    fn member_identified_while_in_combat_keeps_the_fight() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.push(100, &combat(7, true)); // not squad yet
        p.push(200, &add(7, 2));
        for e in name_events(7, NameField::Account, ":Late.0007") {
            p.push(200, &e);
        }
        assert!(p.push(300, &combat(1, false)).is_none());
        assert!(p.active.is_some());
        assert!(p.push(400, &combat(7, false)).is_some(), "now the last one");
    }

    /// A member identified while waiting who is already in combat cancels the wait: the squad
    /// is fighting again.
    #[test]
    fn member_identified_while_waiting_cancels_the_wait() {
        let mut p = p_grace();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.push(100, &combat(7, true)); // not squad yet
        assert!(p.push(15_000, &combat(1, false)).is_none());
        assert_eq!(p.active.as_ref().unwrap().empty_since, Some(15_000));
        p.push(16_000, &add(7, 2));
        for e in name_events(7, NameField::Account, ":Late.0007") {
            p.push(16_000, &e);
        }
        assert_eq!(p.active.as_ref().unwrap().empty_since, None);
        assert!(p.tick(20_001).is_none(), "the wait was cancelled");
        assert!(p.push(25_000, &combat(7, false)).is_none());
        let (f, _) = ended(p.tick(30_001));
        assert_eq!(f.end_ms, 25_000);
    }

    /// Stacks applied before a fight are in its snapshot; a despawn drops them.
    #[test]
    fn buff_stacks_seed_the_fight() {
        let mut p = p();
        squad(&mut p, 6);
        let apply = |dst, inst| Event::BuffApply {
            dst,
            src: 0,
            buff: 740,
            inst,
            duration: 5000,
            level: 0,
            active: true,
        };
        p.push(10, &apply(1, 1));
        p.push(10, &apply(2, 2));
        p.push(20, &Event::AgentRemove { id: 2 });
        p.push(100, &combat(1, true));
        assert_eq!(p.active.as_ref().unwrap().fight.buffs.len(), 1);
    }

    /// A cast open before a fight is in its snapshot; a new map forgets casts.
    #[test]
    fn casts_seed_the_fight() {
        let mut p = p();
        squad(&mut p, 6);
        let start = Event::CastStart {
            agent: 2,
            target: 0,
            skill: 5491,
            kind: 1,
            x: 0,
        };
        p.push(10, &start);
        p.push(100, &combat(1, true));
        let f = &p.active.as_ref().unwrap().fight;
        assert_eq!(f.casts.open(2).map(|o| o.skill), Some(5491));
        assert!(named_ids(&start).contains(&Some(2)));
    }

    /// A missile created before a fight is in its snapshot; effect events name their agents.
    #[test]
    fn effects_seed_the_fight() {
        let mut p = p();
        squad(&mut p, 6);
        let create = Event::MissileCreate {
            id: 4,
            owner: 2,
            skill: 5491,
            skin: 0,
            word_1e: 0,
            pos: [0; 3],
            byte_22: 0,
            byte_23: 0,
        };
        p.push(10, &create);
        p.push(100, &combat(1, true));
        let f = &p.active.as_ref().unwrap().fight;
        let mut fx = f.effects.clone();
        let rows = fx.apply(&Event::MissileRemove {
            id: 4,
            owner: 0,
            skill: 0,
            other: 0,
            pos: [0; 3],
            bits: 0,
        });
        assert_eq!((rows[0].src, rows[0].skill), (2, 5491));
        assert!(named_ids(&create).contains(&Some(2)));
        let agent = Event::EffectAgent {
            host: 6,
            src: 7,
            effect: 1,
            duration: 0,
            tracking: 0,
        };
        assert_eq!(named_ids(&agent), [Some(6), Some(7)]);
    }

    #[test]
    fn non_squad_exit_does_not_end_and_reentry_keeps_going() {
        let mut p = p();
        squad(&mut p, 6);
        enemy(&mut p, 100);
        p.push(0, &combat(1, true));
        p.push(100, &combat(100, true));
        assert!(p.push(200, &combat(100, false)).is_none());
        p.push(300, &combat(2, true));
        assert!(p.push(400, &combat(1, false)).is_none());
        p.push(500, &combat(1, true)); // re-entry
        assert!(p.push(600, &combat(2, false)).is_none());
        assert!(p.active.is_some());
    }

    #[test]
    fn inactivity_ends_at_last_activity() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.push(11_000, &strike(1, 100));
        assert!(p.tick(31_000).is_none());
        let (f, _) = ended(p.tick(31_001));
        assert_eq!(f.end_ms, 11_000);
        assert!(p.tick(99_000).is_none());
    }

    /// Still in combat after the inactivity end (the player stopped hitting for 20 s but never left
    /// combat): the next squad strike starts a fight and is in it. Out of combat it does not.
    #[test]
    fn a_strike_still_in_combat_after_inactivity_starts_a_fight() {
        let mut p = p();
        squad(&mut p, 6);
        enemy(&mut p, 100);
        p.push(0, &combat(1, true));
        p.push(11_000, &strike(1, 100));
        let (f, _) = ended(p.push(40_000, &strike(1, 100)));
        assert_eq!(f.end_ms, 11_000);
        let a = p.active.as_ref().expect("the strike starts the next fight");
        assert_eq!(a.fight.start_ms, 40_000);
        assert!(a.fight.events.iter().any(|(t, e)| *t == 40_000 && *e == strike(1, 100)));
        // An enemy hitting a squad member still in combat starts one too.
        p.push(41_000, &strike(1, 100));
        let _ = p.tick(70_000);
        assert!(p.active.is_none());
        p.push(71_000, &strike(100, 1));
        assert_eq!(p.active.as_ref().map(|a| a.fight.start_ms), Some(71_000));
        // Out of combat, a strike is not a start.
        p.push(72_000, &combat(1, false));
        assert!(p.active.is_none());
        p.push(73_000, &strike(1, 100));
        assert!(p.active.is_none());
    }

    #[test]
    fn enemy_only_strikes_are_not_activity_and_push_checks_inactivity() {
        let mut p = p();
        squad(&mut p, 6);
        enemy(&mut p, 100);
        enemy(&mut p, 101);
        p.push(0, &combat(1, true));
        p.push(11_000, &strike(1, 100));
        p.push(30_000, &strike(100, 101)); // enemy-only: not activity
        let (f, _) = ended(p.push(31_001, &strike(100, 101)));
        assert_eq!(f.end_ms, 11_000);
        // The event that revealed the inactivity is not part of the ended fight.
        assert_eq!(f.events.len(), 3);
    }

    #[test]
    fn map_change_ends_fight() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(
            0,
            &Event::Map {
                map_id: 38,
                map_type: 1,
                shard: 0,
                gw2_build: 1,
            },
        );
        p.push(1000, &combat(1, true));
        p.push(12_000, &strike(1, 100));
        let (f, _) = ended(p.push(
            13_000,
            &Event::Map {
                map_id: 95,
                map_type: 1,
                shard: 0,
                gw2_build: 1,
            },
        ));
        assert_eq!(f.end_ms, 13_000);
        assert!(f.map_exit, "ended by leaving the map");
        assert!(matches!(f.map, Some(Event::Map { map_id: 38, .. })));
        assert!(!f.events.iter().any(|(_, e)| matches!(e, Event::Map { .. })));
        // The new map seeds the next fight (the squad is re-added on the new map).
        squad(&mut p, 6);
        p.push(14_000, &combat(1, true));
        assert!(matches!(
            p.active.as_ref().unwrap().fight.map,
            Some(Event::Map { map_id: 95, .. })
        ));
    }

    /// A solo-queue PvP match on `map_id` (type 2), default rules (5 squad members, 5 s
    /// regroup): the POV (1, team 1, no squad), teammates 2..=4 (team 1, no account) and enemies
    /// 100..=104 (team 2).
    fn pvp(map_id: u32) -> Processor {
        let mut p = p_grace();
        p.push(
            0,
            &Event::Map {
                map_id,
                map_type: 2,
                shard: 0,
                gw2_build: 1,
            },
        );
        for id in 1..=4 {
            p.push(0, &other(id, AgentKind::Player, 1));
        }
        p.push(0, &Event::Pov { id: 1 });
        for id in 100..=104 {
            p.push(0, &other(id, AgentKind::Player, 2));
        }
        p
    }

    #[test]
    fn pvp_match_maps_leave_out_heart_of_the_mists() {
        assert!(crate::names::is_pvp_match(2, 1171));
        assert!(crate::names::is_pvp_match(6, 1171) && crate::names::is_pvp_match(8, 1171));
        assert!(!crate::names::is_pvp_match(2, crate::names::HEART_OF_THE_MISTS));
        assert!(!crate::names::is_pvp_match(9, 38) && !crate::names::is_pvp_match(5, 15));
    }

    #[test]
    fn pvp_team_is_the_side_but_not_the_squad() {
        let p = pvp(1171);
        let r = p.registry();
        assert!(r.is_side(1) && r.is_side(2) && r.is_side(4));
        assert!(!r.is_side(100), "an enemy");
        assert!(!r.is_squad(2), "plugins and squad share keep the real squad");
        let p = pvp(crate::names::HEART_OF_THE_MISTS);
        assert!(!p.registry().is_side(2), "the lobby is no match");
    }

    #[test]
    fn a_teammate_starts_the_match() {
        let mut p = pvp(1171);
        p.push(1000, &combat(3, true));
        assert!(p.recording());
    }

    #[test]
    fn pvp_match_goes_on_through_leaving_combat() {
        let mut p = pvp(1171);
        p.push(1000, &combat(1, true));
        p.push(2000, &strike(1, 100));
        // The POV dies and respawns: everyone out of combat well past the regroup grace.
        assert!(p.push(5000, &combat(1, false)).is_none());
        assert!(p.push(30_000, &combat(2, true)).is_none());
        p.push(31_000, &strike(2, 101));
        assert!(p.push(32_000, &combat(2, false)).is_none());
        assert!(p.recording(), "one match, one fight");
    }

    #[test]
    fn pvp_match_ends_after_a_minute_idle_at_the_last_activity() {
        let mut p = pvp(1171);
        p.push(1000, &combat(1, true));
        p.push(20_000, &strike(1, 100));
        p.push(21_000, &combat(1, false));
        assert!(p.tick(21_000 + 60_000).is_none(), "a minute is not past it");
        let (f, _) = ended(p.tick(21_000 + 60_001));
        assert_eq!(f.end_ms, 21_000);
        assert_eq!(f.end_reason, Some(EndReason::Inactive));
    }

    #[test]
    fn leaving_a_pvp_match_ends_it_at_the_last_activity_and_saves_it_solo() {
        let mut p = pvp(1171);
        p.push(1000, &combat(1, true));
        p.push(20_000, &strike(1, 100));
        p.push(21_000, &combat(1, false));
        // The scoreboard wait, then back to the lobby.
        p.push(40_000, &Event::Health { id: 1, pct_x100: 10_000, max: 0 });
        let (f, reg) = ended(p.push(
            50_000,
            &Event::Map {
                map_id: crate::names::HEART_OF_THE_MISTS,
                map_type: 2,
                shard: 0,
                gw2_build: 1,
            },
        ));
        assert_eq!(f.end_ms, 21_000);
        assert!(f.map_exit);
        assert!(f.events.iter().all(|&(t, _)| t <= 21_000));
        assert!(reg.pvp_match(), "the log is assembled as the match's");
        assert!(!p.registry().pvp_match(), "the lobby is no match");
    }

    #[test]
    fn heart_of_the_mists_fights_are_pve_style() {
        let mut p = pvp(crate::names::HEART_OF_THE_MISTS);
        assert!(p.push(1000, &combat(2, true)).is_none());
        assert!(!p.recording(), "a teammate there is no side");
        p.push(1000, &combat(1, true));
        p.push(15_000, &combat(1, false));
        assert!(p.recording(), "waits the regroup grace");
        assert!(matches!(
            p.tick(21_000),
            Some(FightOutcome::Discarded {
                reason: DiscardReason::SmallSquad,
                ..
            })
        ));
    }

    /// The server tick is kept between fights and seeds the next one; a map change resets it
    /// (EVTC logs reset their tick at a map load); in a fight the ticks are recorded.
    #[test]
    fn server_tick_seeds_fight_and_map_change_resets_it() {
        let tick = |tick| Event::ServerTick {
            tick,
            ping: 95,
            server_ip: 0xcfdf_3164, // public-check:ok
            shard_ids: 0x8000_0002, // public-check:ok
        };
        let map = |map_id| Event::Map {
            map_id,
            map_type: 1,
            shard: 0,
            gw2_build: 1,
        };
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &map(38));
        p.push(500, &tick(100));
        p.push(1000, &combat(1, true));
        p.push(1200, &tick(105));
        {
            let f = &p.active.as_ref().unwrap().fight;
            assert_eq!(f.server.clock.extrapolate(500), (100, 0));
            assert_eq!((f.server.ping, f.server.shard_ids), (95, 0x8000_0002)); // public-check:ok
            assert!(f.events.iter().any(|(t, e)| *t == 1200 && *e == tick(105)));
        }
        assert_eq!(p.server.clock.extrapolate(1200), (105, 0));
        let _ = p.push(13_000, &map(95));
        assert!(!p.server.clock.seeded());
        assert_eq!(p.server.shard_ids, 0);
        // prime keeps it too.
        p.prime(14_000, &tick(200));
        assert_eq!(p.server.clock.extrapolate(14_000), (200, 0));
    }

    #[test]
    fn log_control_end_and_start() {
        let mut p = p();
        // Start while idle starts a fight even though nothing triggers.
        p.push(
            100,
            &Event::LogControl {
                action: LogAction::Start,
                reason: 0,
            },
        );
        assert_eq!(p.active.as_ref().unwrap().fight.start_ms, 100);
        let o = p.push(
            10_100,
            &Event::LogControl {
                action: LogAction::End,
                reason: 0,
            },
        );
        // Not enough squad members known: discarded as a small squad.
        assert!(matches!(
            o,
            Some(FightOutcome::Discarded {
                reason: DiscardReason::SmallSquad,
                duration_ms: 10_000
            })
        ));
        let mut p = Processor::new(WvwRules {
            min_squad: 0,
            ..WvwRules::default()
        });
        p.push(
            100,
            &Event::LogControl {
                action: LogAction::Start,
                reason: 0,
            },
        );
        let (f, _) = ended(p.push(
            10_100,
            &Event::LogControl {
                action: LogAction::End,
                reason: 0,
            },
        ));
        assert_eq!((f.start_ms, f.end_ms), (100, 10_100));
        assert!(f.events.is_empty());
    }

    fn short_long(len: u64) -> Option<FightOutcome> {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.push(len, &combat(1, false))
    }

    #[test]
    fn too_short_discarded() {
        assert!(matches!(
            short_long(9_999),
            Some(FightOutcome::Discarded {
                reason: DiscardReason::TooShort,
                duration_ms: 9_999
            })
        ));
    }

    #[test]
    fn ten_seconds_kept() {
        let (f, _) = ended(short_long(10_000));
        assert_eq!(f.end_ms - f.start_ms, 10_000);
    }

    fn agent(p: &mut Processor, id: u32, kind: AgentKind) {
        p.push(
            0,
            &Event::AgentAdd {
                id,
                kind,
                prof: 0,
                elite: 0,
                species: 7,
                team: 2,
                subgroup: 0,
                wvw_rank: 0,
                wvw_rank_def: 0,
            },
        );
    }

    /// A 15 s fight on map type `map_type` where the squad (6) and `foe` (ids 50+) trade hits,
    /// with the counting settings `c`.
    fn skipped_fight(map_type: u32, c: Counting, foes: &[(u32, AgentKind)]) -> Option<FightOutcome> {
        let mut p = p();
        p.set_counting(c);
        p.push(
            0,
            &Event::Map {
                map_id: 38,
                map_type,
                shard: 1,
                gw2_build: 1,
            },
        );
        squad(&mut p, 6);
        for &(id, kind) in foes {
            agent(&mut p, id, kind);
        }
        p.push(0, &combat(1, true));
        for (i, &(id, _)) in foes.iter().enumerate() {
            p.push(1000 + i as u64, &strike(1, id));
            p.push(2000 + i as u64, &strike(id, 2));
        }
        p.push(15_000, &combat(1, false))
    }

    const OFF: Counting = Counting {
        wvw_gadgets: false,
        wvw_npcs: false,
    };
    const ON: Counting = Counting {
        wvw_gadgets: true,
        wvw_npcs: true,
    };

    fn skipped(o: &Option<FightOutcome>) -> bool {
        matches!(
            o,
            Some(FightOutcome::Discarded {
                reason: DiscardReason::OnlySkippedTargets,
                ..
            })
        )
    }

    /// In WvW with NPCs and gadgets switched off, hitting only a gate and a guard saves no log.
    #[test]
    fn only_skipped_targets_saves_no_log() {
        let o = skipped_fight(9, OFF, &[(50, AgentKind::Gadget), (51, AgentKind::Npc)]);
        assert!(skipped(&o), "{o:?}");
        // Only gadgets off: the guard still counts.
        let gadgets_off = Counting {
            wvw_gadgets: false,
            wvw_npcs: true,
        };
        let o = skipped_fight(9, gadgets_off, &[(50, AgentKind::Gadget), (51, AgentKind::Npc)]);
        ended(o);
        let o = skipped_fight(9, gadgets_off, &[(50, AgentKind::Gadget)]);
        assert!(skipped(&o), "{o:?}");
    }

    /// A tower with no enemy players: the ordinary fight restarts every 30 s, a fork counting
    /// everything runs on.
    #[test]
    fn a_fork_counting_siege_keeps_an_empty_tower_fight_going() {
        let mut main = wvw_min(0, 9, 1);
        main.set_counting(OFF);
        main.push(0, &other(50, AgentKind::Gadget, 3));
        let mut all = main.fork(ON);
        for p in [&mut main, &mut all] {
            p.push(0, &combat(1, true));
        }
        let mut ended_main = 0;
        for i in 1..120u64 {
            ended_main += usize::from(main.push(i * 1000, &strike(1, 50)).is_some());
            assert!(all.push(i * 1000, &strike(1, 50)).is_none());
        }
        assert_eq!(ended_main, 3);
        assert_eq!(all.fight_start_ms(), Some(0));
        let events = &all.active.as_ref().unwrap().fight.events;
        assert!(events.is_empty(), "a fork keeps no events");
    }

    /// Forked mid-fight it has no fight, knows the squad, and starts one at the next hit.
    #[test]
    fn a_fork_mid_fight_starts_at_the_next_hit() {
        let mut main = wvw_min(0, 9, 1);
        main.push(0, &combat(1, true));
        main.push(5000, &strike(1, 100));
        let mut f = main.fork(ON);
        assert_eq!(f.fight_start_ms(), None);
        assert!(f.registry().is_side(1));
        f.push(6000, &strike(1, 100));
        assert_eq!(f.fight_start_ms(), Some(6000));
        assert_eq!(main.fight_start_ms(), Some(0));
    }

    /// An enemy player in the fight keeps the log; so does the same fight outside WvW, or with
    /// the settings on.
    #[test]
    fn players_other_maps_and_default_settings_keep_the_log() {
        ended(skipped_fight(9, OFF, &[(50, AgentKind::Gadget), (51, AgentKind::Player)]));
        ended(skipped_fight(5, OFF, &[(50, AgentKind::Gadget), (51, AgentKind::Npc)]));
        ended(skipped_fight(9, ON, &[(50, AgentKind::Gadget)]));
        // Armistice Bastion's golems follow the settings too.
        assert!(skipped(&skipped_fight(18, OFF, &[(51, AgentKind::Npc)])));
    }

    /// A player's pet or a gadget a player owns is the player's: hits on it count.
    #[test]
    fn hits_on_an_enemy_players_pet_count() {
        let mut p = p();
        p.set_counting(OFF);
        p.push(0, &Event::Map { map_id: 38, map_type: 9, shard: 1, gw2_build: 1 });
        squad(&mut p, 6);
        enemy(&mut p, 60);
        agent(&mut p, 61, AgentKind::Npc);
        p.push(0, &Event::AgentMaster { id: 61, master: 60 });
        p.push(0, &combat(1, true));
        p.push(1000, &strike(1, 61));
        ended(p.push(15_000, &combat(1, false)));
    }

    #[test]
    fn small_squad_discarded() {
        let mut p = p();
        squad(&mut p, 4);
        p.push(0, &combat(1, true));
        let o = p.push(15_000, &combat(1, false));
        assert!(matches!(
            o,
            Some(FightOutcome::Discarded {
                reason: DiscardReason::SmallSquad,
                ..
            })
        ));
    }

    #[test]
    fn squad_seen_includes_members_who_arrive_mid_fight() {
        let mut p = p();
        squad(&mut p, 4);
        p.push(0, &combat(1, true));
        p.push(1000, &add(5, 1));
        for e in name_events(5, NameField::Account, ":Alpha.0005") {
            p.push(1000, &e);
        }
        let (f, _) = ended(p.push(15_000, &combat(1, false)));
        assert_eq!(f.squad_seen.len(), 5);
    }

    #[test]
    fn trigger_any_starts_on_any_agent() {
        let mut p = Processor::new(WvwRules {
            trigger: Trigger::Any,
            min_squad: 0,
            regroup_ms: 0,
            ..WvwRules::default()
        });
        enemy(&mut p, 100);
        p.push(0, &combat(100, true));
        assert!(p.active.is_some());
        let (f, _) = ended(p.push(10_000, &combat(100, false)));
        assert_eq!(f.end_ms, 10_000);
    }

    fn status(core: u8, unix_s: i64) -> Event {
        let mut group_state = [0u8; 16];
        group_state[0] = core;
        Event::Status {
            unix_s,
            dll_version: 1,
            group_state,
        }
    }

    #[test]
    fn core_trip_ends_fight_and_blocks_new() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &status(0, 1_700_000_000));
        p.push(0, &combat(1, true));
        let (f, reg) = ended(p.push(12_000, &status(2, 1_700_000_012)));
        assert_eq!(f.end_ms, 12_000);
        // The log records the trip, not the Live state the fight started with.
        assert!(matches!(f.status, Some(Event::Status { group_state, .. }) if group_state[0] == 2));
        assert_eq!(f.unix_at, Some((12_000, 1_700_000_012)));
        assert_eq!(group_row(&build_log(&f, &reg), 0), 2);
        assert!(
            !f.events
                .iter()
                .any(|(_, e)| matches!(e, Event::Status { .. }))
        );
        // Blocked: neither a squad enter nor LogControl::Start begins a fight.
        p.push(13_000, &combat(1, false));
        p.push(14_000, &combat(1, true));
        p.push(
            14_000,
            &Event::LogControl {
                action: LogAction::Start,
                reason: 0,
            },
        );
        assert!(p.active.is_none());
        // Live again unblocks.
        p.push(15_000, &status(0, 1_700_000_015));
        p.push(16_000, &combat(1, true));
        assert!(p.active.is_some());
    }

    #[test]
    fn idle_context_seeds_fights_and_unix_pair_carries() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(
            5,
            &Event::Map {
                map_id: 38,
                map_type: 1,
                shard: 0,
                gw2_build: 9,
            },
        );
        p.push(6, &Event::Pov { id: 3 });
        p.push(7, &status(0, 1_700_000_000));
        p.push(1000, &combat(1, true));
        let a = p.active.as_ref().unwrap();
        assert_eq!(a.fight.pov, Some(3));
        assert_eq!(a.fight.unix_at, Some((7, 1_700_000_000)));
        assert!(matches!(a.fight.status, Some(Event::Status { .. })));
        assert!(matches!(a.fight.map, Some(Event::Map { map_id: 38, .. })));
    }

    /// The value of extension group row `group` in a built log.
    fn group_row(l: &axidps_evtc::Log, group: u32) -> i32 {
        l.events
            .iter()
            .find(|e| e.is_statechange == 40 && e.pad == extension::SIG && e.skillid == group)
            .unwrap()
            .value
    }

    #[test]
    fn dropped_adds_up_and_flush_ends_at_last_activity() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.note_dropped(3);
        p.note_dropped(2);
        p.push(12_000, &strike(1, 100));
        p.push(13_000, &strike(100, 101));
        let (f, _) = ended(p.flush());
        assert_eq!((f.dropped, f.end_ms), (5, 12_000));
        assert!(p.flush().is_none());
    }

    #[test]
    fn drops_while_idle_go_to_the_next_fight_only() {
        let mut p = p();
        squad(&mut p, 6);
        p.note_dropped(5);
        p.push(0, &combat(1, true));
        let (f, _) = ended(p.push(12_000, &combat(1, false)));
        assert_eq!(f.dropped, 5);
        p.push(20_000, &combat(1, true));
        let (f, _) = ended(p.push(32_000, &combat(1, false)));
        assert_eq!(f.dropped, 0);
    }

    #[test]
    fn header_status_seeds_a_fight_with_no_status_event() {
        let mut p = p();
        squad(&mut p, 6);
        let mut gs = [3u8; 16];
        gs[0] = 0;
        p.set_header_status(gs, 0x0001_0203); // public-check:ok
        p.push(0, &combat(1, true));
        let (f, reg) = ended(p.push(12_000, &combat(1, false)));
        let l = build_log(&f, &reg);
        assert_eq!(group_row(&l, 0), 0);
        let v = l
            .events
            .iter()
            .find(|e| e.skillid == extension::ROW_VERSIONS)
            .unwrap();
        assert_eq!(v.src_agent, 0x0001_0203); // public-check:ok
        // A real Status wins over the header.
        p.push(13_000, &status(0, 1_700_000_013));
        p.push(14_000, &combat(1, true));
        let (f, _) = ended(p.push(26_000, &combat(1, false)));
        assert!(matches!(
            f.status,
            Some(Event::Status { dll_version: 1, .. })
        ));
    }

    fn map(map_id: u32) -> Event {
        Event::Map {
            map_id,
            map_type: 1,
            shard: 0,
            gw2_build: 1,
        }
    }

    #[test]
    fn map_change_forgets_instances() {
        let mut p = Processor::new(WvwRules {
            trigger: Trigger::Any,
            min_squad: 0,
            regroup_ms: 0,
            ..WvwRules::default()
        });
        p.push(0, &map(38));
        enemy(&mut p, 7);
        for e in name_events(7, NameField::Character, "Old Seven") {
            p.push(0, &e);
        }
        p.push(100, &combat(7, true));
        assert!(p.active.is_some());
        p.push(200, &map(95));
        assert!(p.active.is_none());
        // New map, new fight: nothing about instance 7 carries over.
        p.push(1000, &combat(100, true));
        let (f, reg) = ended(p.push(12_000, &combat(100, false)));
        assert_eq!(f.squad_seen, BTreeSet::from([100]));
        assert!(f.start_snapshot.is_empty());
        assert!(reg.agent(7).is_none());
        let l = build_log(&f, &reg);
        assert_eq!(l.agents.len(), 1);
        assert!(!l.agents.iter().any(|a| a.name.starts_with(b"Old Seven")));
    }

    #[test]
    fn agents_removed_before_the_fight_are_not_in_it() {
        // Live 2026-11-24: every agent ever seen got a TEAM_CHANGE row at fight start.
        let mut p = Processor::new(WvwRules {
            trigger: Trigger::Any,
            min_squad: 0,
            regroup_ms: 0,
            ..WvwRules::default()
        });
        enemy(&mut p, 7);
        for e in name_events(7, NameField::Character, "Gone Seven") {
            p.push(0, &e);
        }
        p.push(50, &Event::AgentRemove { id: 7 });
        p.push(1000, &combat(100, true));
        let (f, reg) = ended(p.push(12_000, &combat(100, false)));
        assert!(f.start_snapshot.iter().all(|a| a.id != 7));
        let l = build_log(&f, &reg);
        assert!(!l.agents.iter().any(|a| a.name.starts_with(b"Gone Seven")));
    }

    #[test]
    fn same_map_repush_keeps_fight_and_agents() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &map(38));
        p.push(1000, &combat(1, true));
        assert!(p.push(5000, &map(38)).is_none());
        assert!(p.active.is_some());
        assert!(p.registry.agent(1).is_some());
    }

    #[test]
    fn first_map_while_recording_fills_the_fight_map() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(1000, &combat(1, true));
        assert!(p.push(2000, &map(38)).is_none());
        let (f, _) = ended(p.push(12_000, &combat(1, false)));
        assert!(matches!(f.map, Some(Event::Map { map_id: 38, .. })));
    }

    #[test]
    fn prime_updates_state_but_never_starts_or_ends_fights() {
        let mut p = p();
        let mut evs = vec![status(0, 1_700_000_000), map(38), Event::Pov { id: 1 }];
        for id in 1..=6 {
            evs.push(add(id, 1));
            evs.extend(name_events(
                id,
                NameField::Account,
                &format!(":Alpha.{id:04}"),
            ));
        }
        evs.push(combat(1, true));
        evs.push(strike(1, 100));
        evs.push(Event::LogControl {
            action: LogAction::Start,
            reason: 0,
        });
        evs.push(combat(1, false));
        for e in &evs {
            p.prime(10, e);
        }
        assert!(p.active.is_none());
        assert!(p.registry.is_squad(6));
        assert!(p.registry.agent(100).is_none(), "strikes are not primed");
        assert_eq!(p.pov, Some(1));
        // A live squad enter after priming starts a fight seeded from the primed state.
        p.push(1000, &combat(2, true));
        let a = p.active.as_ref().unwrap();
        assert_eq!(a.fight.squad_seen.len(), 6);
        assert_eq!(a.fight.unix_at, Some((10, 1_700_000_000)));
        assert!(matches!(a.fight.map, Some(Event::Map { map_id: 38, .. })));
        // A primed trip blocks; a primed map change forgets instances.
        let mut p2 = Processor::new(WvwRules::default());
        p2.prime(0, &status(2, 1));
        p2.prime(0, &map(38));
        p2.prime(0, &add(1, 1));
        p2.prime(0, &map(95));
        assert!(p2.registry.agent(1).is_none());
        p2.push(
            1,
            &Event::LogControl {
                action: LogAction::Start,
                reason: 0,
            },
        );
        assert!(p2.active.is_none());
    }

    #[test]
    fn same_timestamp_events_keep_order() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.push(0, &combat(2, true));
        p.push(10_000, &combat(1, false));
        let (f, _) = ended(p.push(10_000, &combat(2, false)));
        assert_eq!(f.events.len(), 4);
        assert_eq!(f.end_ms, 10_000);
    }

    fn log_end() -> Event {
        Event::LogControl {
            action: LogAction::End,
            reason: 0,
        }
    }

    #[test]
    fn reason_names_are_the_meta_strings() {
        assert_eq!(StartReason::Combat.as_str(), "combat");
        assert_eq!(StartReason::LogControl.as_str(), "log_control");
        assert_eq!(EndReason::MapExit.as_str(), "map_exit");
        assert_eq!(EndReason::LogControl.as_str(), "log_control");
        assert_eq!(EndReason::Status.as_str(), "status");
        assert_eq!(EndReason::SquadLeftCombat.as_str(), "squad_out_of_combat");
        assert_eq!(EndReason::RegroupTimeout.as_str(), "regroup_timeout");
        assert_eq!(EndReason::Inactive.as_str(), "inactive");
        assert_eq!(EndReason::Shutdown.as_str(), "shutdown");
    }

    #[test]
    fn combat_start_is_its_reason() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        let a = p.active.as_ref().unwrap();
        assert_eq!(a.fight.start_reason, StartReason::Combat);
        assert_eq!(a.fight.end_reason, None, "None while recording");
    }

    #[test]
    fn log_control_start_is_its_reason() {
        let mut p = p();
        p.push(
            100,
            &Event::LogControl {
                action: LogAction::Start,
                reason: 0,
            },
        );
        assert_eq!(
            p.active.as_ref().unwrap().fight.start_reason,
            StartReason::LogControl
        );
    }

    #[test]
    fn log_control_end_is_its_reason() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        let (f, _) = ended(p.push(12_000, &log_end()));
        assert_eq!(f.end_reason, Some(EndReason::LogControl));
    }

    #[test]
    fn log_control_end_while_waiting_keeps_its_reason() {
        let mut p = p_grace();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.push(15_000, &combat(1, false));
        let (f, _) = ended(p.push(16_000, &log_end()));
        assert_eq!(f.end_ms, 15_000);
        assert_eq!(f.end_reason, Some(EndReason::LogControl));
    }

    #[test]
    fn map_exit_end_is_its_reason() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &map(38));
        p.push(1000, &combat(1, true));
        let (f, _) = ended(p.push(13_000, &map(95)));
        assert_eq!(f.end_reason, Some(EndReason::MapExit));
    }

    #[test]
    fn status_trip_end_is_its_reason() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &status(0, 1_700_000_000));
        p.push(1000, &combat(1, true));
        let (f, _) = ended(p.push(13_000, &status(2, 1_700_000_013)));
        assert_eq!(f.end_reason, Some(EndReason::Status));
    }

    #[test]
    fn squad_left_combat_end_is_its_reason() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        let (f, _) = ended(p.push(15_000, &combat(1, false)));
        assert_eq!(f.end_reason, Some(EndReason::SquadLeftCombat));
    }

    #[test]
    fn regroup_expiry_is_its_reason() {
        let mut p = p_grace();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.push(15_000, &combat(1, false));
        let (f, _) = ended(p.tick(20_001));
        assert_eq!(f.end_ms, 15_000);
        assert_eq!(f.end_reason, Some(EndReason::RegroupTimeout));
    }

    #[test]
    fn inactivity_end_is_its_reason() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.push(11_000, &strike(1, 100));
        let (f, _) = ended(p.tick(31_001));
        assert_eq!(f.end_ms, 11_000);
        assert_eq!(f.end_reason, Some(EndReason::Inactive));
    }

    #[test]
    fn flush_end_is_its_reason() {
        let mut p = p();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.push(12_000, &strike(1, 100));
        let (f, _) = ended(p.flush());
        assert_eq!(f.end_reason, Some(EndReason::Shutdown));
    }

    #[test]
    fn flush_while_waiting_is_its_reason() {
        let mut p = p_grace();
        squad(&mut p, 6);
        p.push(0, &combat(1, true));
        p.push(15_000, &combat(1, false));
        let (f, _) = ended(p.flush());
        assert_eq!(f.end_ms, 15_000);
        assert_eq!(f.end_reason, Some(EndReason::Shutdown));
    }

    fn tag(id: u32, tag: u32, commander: bool) -> Event {
        Event::Tag { id, tag, commander }
    }

    /// The DLL reads markers before MumbleLink in each poll, so the first tags on a new map come
    /// in the same tick as its `Map`, ahead of it, and are not sent again while they stay up.
    /// They belong to the new map and must outlive the reset; tags from earlier ticks do not.
    #[test]
    fn tags_sent_with_a_map_change_outlive_it() {
        let mut p = p();
        p.push(0, &map(38));
        squad(&mut p, 2);
        p.push(500, &tag(2, 212, true));
        p.push(1000, &tag(1, 0, false));
        p.push(1000, &tag(1, 3277, true));
        p.push(1000, &map(1654));
        assert_eq!(
            p.registry().agent(1).map(|a| a.tags.clone()),
            Some(vec![(3277, true)])
        );
        assert!(
            p.registry().agent(2).is_none_or(|a| a.tags.is_empty()),
            "an earlier tick's tags belong to the old map"
        );
        // A later map change does not carry them again.
        p.push(2000, &map(38));
        assert!(p.registry().agent(1).is_none_or(|a| a.tags.is_empty()));
    }

    /// Tags up when core attached (primed from the ring) seed the next fight's start rows.
    #[test]
    fn primed_tags_are_kept() {
        let mut p = p();
        p.prime(0, &map(38));
        p.prime(0, &add(1, 1));
        p.prime(10, &tag(1, 0, false));
        p.prime(10, &tag(1, 3277, true));
        assert_eq!(
            p.registry().agent(1).map(|a| a.tags.clone()),
            Some(vec![(3277, true)])
        );
    }

    /// Special Forces Training Area, an instance (MumbleLink map type 4).
    fn pve_map() -> Event {
        Event::Map {
            map_id: 1154,
            map_type: 4,
            shard: 0,
            gw2_build: 1,
        }
    }

    /// An NPC of `species` (hostile, team 3) spawns as `id`.
    fn boss(p: &mut Processor, id: u32, species: u32) {
        p.push(
            0,
            &Event::AgentAdd {
                id,
                kind: AgentKind::Npc,
                prof: 0,
                elite: 0,
                species,
                team: 3,
                subgroup: 0,
                wvw_rank: 0,
                wvw_rank_def: 0,
            },
        );
    }

    /// The boss entering combat starts its own log, even before the squad does.
    #[test]
    fn boss_combat_starts_a_boss_log() {
        let mut p = p();
        p.push(0, &pve_map());
        squad(&mut p, 1);
        boss(&mut p, 500, 16199);
        p.push(1000, &combat(500, true));
        assert!(p.recording());
        assert_eq!(p.encounter().unwrap().id, 16199);
        let f = &p.active.as_ref().unwrap().fight;
        assert_eq!(f.start_ms, 1000);
        assert_eq!(f.start_reason, StartReason::Combat);
        assert_eq!(f.encounter, Some(16199));
        assert_eq!(f.events, vec![(1000, combat(500, true))]);
    }

    /// A squad hit on the boss starts its log when no boss combat event came first; its
    /// targets are the boss agents alive then and those that spawn later.
    #[test]
    fn squad_hit_on_boss_starts_a_boss_log() {
        let mut p = p();
        p.push(0, &pve_map());
        squad(&mut p, 1);
        boss(&mut p, 500, 16199);
        boss(&mut p, 600, 1); // not a target
        p.push(1000, &strike(1, 500));
        assert_eq!(p.encounter().map(|e| e.id), Some(16199));
        assert_eq!(p.active.as_ref().unwrap().fight.encounter, Some(16199));
        let targets = |p: &Processor| -> Vec<u32> {
            let boss = p.active.as_ref().unwrap().boss.as_ref().unwrap();
            boss.targets.keys().copied().collect()
        };
        assert_eq!(targets(&p), vec![500]);
        boss(&mut p, 501, 16199);
        assert_eq!(targets(&p), vec![500, 501]);
    }

    /// Trash fought before the boss is its own map log; the boss pull ends it and starts the
    /// boss log at the same moment.
    #[test]
    fn trash_before_boss_ends_as_encounter() {
        let mut p = p();
        p.push(0, &pve_map());
        squad(&mut p, 6);
        boss(&mut p, 500, 16199);
        p.push(0, &combat(1, true));
        assert!(p.recording() && p.encounter().is_none());
        assert_eq!(p.active.as_ref().unwrap().fight.encounter, None);
        let (f, _) = ended(p.push(20_000, &strike(1, 500)));
        assert_eq!(f.end_reason, Some(EndReason::Encounter));
        assert_eq!(f.end_ms, 20_000);
        assert_eq!(f.encounter, None);
        let a = p.active.as_ref().unwrap();
        assert_eq!(a.fight.encounter, Some(16199));
        assert_eq!(a.fight.start_ms, 20_000);
        assert_eq!(a.fight.events, vec![(20_000, strike(1, 500))]);
    }

    #[test]
    fn short_trash_before_boss_is_discarded() {
        let mut p = p();
        p.push(0, &pve_map());
        squad(&mut p, 6);
        boss(&mut p, 500, 16199);
        p.push(0, &combat(1, true));
        assert!(matches!(
            p.push(3000, &strike(1, 500)),
            Some(FightOutcome::Discarded {
                reason: DiscardReason::TooShort,
                duration_ms: 3000,
            })
        ));
        assert_eq!(p.encounter().map(|e| e.id), Some(16199));
        assert_eq!(p.fight_start_ms(), Some(3000));
    }

    /// In WvW and in a PvP match, a boss species is just another NPC: today's rules apply.
    #[test]
    fn boss_species_on_wvw_is_a_plain_fight() {
        for map_type in [9, 2] {
            let mut p = p();
            p.push(
                0,
                &Event::Map {
                    map_id: 1154,
                    map_type,
                    shard: 0,
                    gw2_build: 1,
                },
            );
            squad(&mut p, 6);
            boss(&mut p, 500, 16199);
            p.push(1000, &combat(500, true));
            p.push(1500, &strike(1, 500));
            assert!(
                !p.recording(),
                "map type {map_type}: the boss alone starts nothing"
            );
            p.push(2000, &combat(1, true));
            assert!(p.recording());
            p.push(3000, &strike(1, 500));
            assert!(p.encounter().is_none(), "map type {map_type}");
            let a = p.active.as_ref().unwrap();
            assert_eq!(a.fight.start_ms, 2000);
            assert_eq!(a.fight.encounter, None);
        }
    }

    #[test]
    fn encounter_reason_string() {
        assert_eq!(EndReason::Encounter.as_str(), "encounter");
    }

    fn dead(id: u32) -> Event {
        Event::State {
            id,
            state: AgentState::Dead,
        }
    }

    fn reward() -> Event {
        Event::Reward { id: 1, kind: 1 }
    }

    /// Solo on the training area, the Standard Kitty Golem (500) pulled at 1000.
    fn golem_pull() -> Processor {
        let mut p = p();
        p.push(0, &pve_map());
        squad(&mut p, 1);
        boss(&mut p, 500, 16199);
        p.push(1000, &combat(500, true));
        p.push(1000, &combat(1, true));
        assert_eq!(p.encounter().map(|e| e.id), Some(16199));
        p
    }

    /// A kill ends the log `BOSS_TAIL_MS` after the death, keeping what came in the tail.
    #[test]
    fn kill_ends_after_the_tail() {
        let mut p = golem_pull();
        p.push(30_000, &strike(1, 500));
        p.push(60_000, &dead(500));
        p.push(61_000, &reward());
        assert!(p.tick(62_999).is_none());
        assert!(p.recording());
        let (f, _) = ended(p.tick(63_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 63_000);
        assert!(f.events.contains(&(60_000, dead(500))));
        assert!(f.events.contains(&(61_000, reward())));
    }

    /// An encounter with several targets succeeds only when every one has died.
    #[test]
    fn multi_boss_needs_every_target_dead() {
        let mut p = p();
        p.push(0, &pve_map());
        squad(&mut p, 1);
        // Old Lion's Court (AllTargetsDead): three of its targets.
        boss(&mut p, 500, 25413);
        boss(&mut p, 501, 25414);
        boss(&mut p, 502, 25415);
        p.push(1000, &combat(500, true));
        p.push(1000, &combat(1, true));
        assert_eq!(p.encounter().map(|e| e.id), Some(25413));
        p.push(20_000, &dead(500));
        p.push(30_000, &dead(501));
        assert!(p.tick(40_000).is_none());
        assert!(p.recording());
        p.push(50_000, &dead(502));
        assert!(p.tick(53_000).is_none());
        let (f, _) = ended(p.tick(53_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 53_000);
    }

    /// The squad out of combat for `WIPE_GRACE_MS` is a wipe, ended at the last exit.
    #[test]
    fn wipe_ends_at_the_last_exit() {
        let mut p = p();
        p.push(0, &pve_map());
        squad(&mut p, 2);
        boss(&mut p, 500, 16199);
        p.push(1000, &combat(500, true));
        p.push(1000, &combat(1, true));
        p.push(1000, &combat(2, true));
        p.push(40_000, &combat(1, false));
        p.push(41_000, &combat(2, false));
        assert!(p.tick(51_000).is_none());
        let (f, _) = ended(p.tick(51_001));
        assert_eq!(f.end_reason, Some(EndReason::Wipe));
        assert_eq!(f.end_ms, 41_000);
    }

    #[test]
    fn short_squad_out_of_combat_is_not_a_wipe() {
        let mut p = golem_pull();
        p.push(40_000, &combat(1, false));
        assert!(p.recording());
        p.push(45_000, &combat(1, true));
        assert!(p.tick(60_000).is_none());
        assert!(p.recording());
        assert_eq!(p.waiting_since(), None);
    }

    #[test]
    fn boss_despawn_without_kill_is_a_reset() {
        let mut p = golem_pull();
        p.push(20_000, &strike(1, 500));
        p.push(30_000, &Event::AgentRemove { id: 500 });
        assert!(p.tick(35_000).is_none());
        let (f, _) = ended(p.tick(35_001));
        assert_eq!(f.end_reason, Some(EndReason::Reset));
        assert_eq!(f.end_ms, 30_000);
    }

    /// The boss respawning during the wait cancels the reset.
    #[test]
    fn boss_respawn_clears_the_reset_wait() {
        let mut p = golem_pull();
        p.push(30_000, &Event::AgentRemove { id: 500 });
        boss(&mut p, 500, 16199);
        assert!(p.tick(36_000).is_none());
        assert!(p.recording());
    }

    /// The squad wiping, then the boss leaving combat, is a wipe at the squad's last exit, as
    /// soon as the reset is due.
    #[test]
    fn squad_out_then_boss_resets_is_a_wipe() {
        let mut p = golem_pull();
        p.push(20_000, &strike(1, 500));
        p.push(40_000, &combat(1, false));
        p.push(42_000, &combat(500, false));
        assert!(p.tick(47_000).is_none());
        let (f, _) = ended(p.tick(47_001));
        assert_eq!(f.end_reason, Some(EndReason::Wipe));
        assert_eq!(f.end_ms, 40_000);
    }

    /// The kill landing inside the wipe grace is still a win.
    #[test]
    fn squad_out_then_kill_in_grace_is_a_success() {
        let mut p = golem_pull();
        p.push(20_000, &strike(1, 500));
        p.push(40_000, &combat(1, false));
        p.push(45_000, &dead(500));
        assert!(p.tick(48_000).is_none());
        let (f, _) = ended(p.tick(48_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 48_000);
        assert!(f.events.contains(&(45_000, dead(500))));
    }

    #[test]
    fn boss_leaving_combat_is_a_reset() {
        let mut p = golem_pull();
        p.push(20_000, &strike(1, 500));
        p.push(30_000, &combat(500, false));
        assert!(p.tick(35_000).is_none());
        let (f, _) = ended(p.tick(35_001));
        assert_eq!(f.end_reason, Some(EndReason::Reset));
        assert_eq!(f.end_ms, 30_000);
    }

    /// The boss coming back into combat in time cancels the reset.
    #[test]
    fn boss_back_in_combat_is_not_a_reset() {
        let mut p = golem_pull();
        p.push(30_000, &combat(500, false));
        p.push(33_000, &combat(500, true));
        assert!(p.tick(40_000).is_none());
        assert!(p.recording());
    }

    /// A dead target that later despawns stays dead: no reset.
    #[test]
    fn dead_then_removed_is_not_a_reset() {
        let mut p = p();
        p.push(0, &pve_map());
        squad(&mut p, 1);
        boss(&mut p, 500, 25413);
        boss(&mut p, 501, 25414);
        p.push(1000, &combat(500, true));
        p.push(1000, &combat(1, true));
        p.push(20_000, &dead(500));
        p.push(30_000, &Event::AgentRemove { id: 500 });
        assert!(p.tick(40_000).is_none());
        assert!(p.recording());
    }

    /// A Reward-end encounter whose boss despawns waits for a late reward: a reset keeps
    /// `BOSS_TAIL_MS` after the despawn, and a reward in the wait is a success.
    #[test]
    fn reward_encounter_despawn_keeps_the_tail() {
        let pull = || {
            let mut p = p();
            p.push(0, &pve_map());
            squad(&mut p, 1);
            boss(&mut p, 500, 17632); // Skorvald (Reward)
            p.push(1000, &combat(500, true));
            p.push(1000, &combat(1, true));
            p.push(20_000, &strike(1, 500));
            p.push(30_000, &Event::AgentRemove { id: 500 });
            p
        };
        let mut p = pull();
        p.push(34_000, &strike(1, 1));
        assert!(p.tick(35_000).is_none());
        let (f, _) = ended(p.tick(35_001));
        assert_eq!(f.end_reason, Some(EndReason::Reset));
        assert_eq!(f.end_ms, 33_000);
        assert!(f.events.iter().all(|&(t, _)| t <= 33_000));

        let mut p = pull();
        p.push(31_000, &reward());
        assert!(p.tick(34_000).is_none());
        let (f, _) = ended(p.tick(34_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 34_000);
        assert!(f.events.contains(&(31_000, reward())));
    }

    /// A boss log rides out a long idle phase; only `BOSS_IDLE_MS` without activity ends it.
    #[test]
    fn idle_phase_does_not_end_a_boss_log() {
        let mut p = golem_pull();
        p.push(30_000, &strike(1, 500));
        assert!(p.tick(150_000).is_none());
        assert!(p.recording());
        assert!(p.tick(30_000 + BOSS_IDLE_MS).is_none());
        let (f, _) = ended(p.tick(30_000 + BOSS_IDLE_MS + 1));
        assert_eq!(f.end_reason, Some(EndReason::Inactive));
        assert_eq!(f.end_ms, 30_000);
    }

    #[test]
    fn boss_log_saved_solo() {
        let mut p = golem_pull();
        p.push(60_000, &dead(500));
        let (f, _) = ended(p.tick(70_000));
        assert_eq!(f.squad_seen.len(), 1);
        assert_eq!(f.end_reason, Some(EndReason::Success));
    }

    #[test]
    fn pve_trash_still_needs_five() {
        let mut p = p();
        p.push(0, &pve_map());
        squad(&mut p, 1);
        p.push(1000, &combat(1, true));
        assert!(matches!(
            p.push(20_000, &combat(1, false)),
            Some(FightOutcome::Discarded {
                reason: DiscardReason::SmallSquad,
                ..
            })
        ));
    }

    #[test]
    fn map_exit_mid_boss_saves_solo() {
        let mut m = golem_pull();
        let (f, _) = ended(m.push(
            30_000,
            &Event::Map {
                map_id: 1155,
                map_type: 4,
                shard: 0,
                gw2_build: 1,
            },
        ));
        assert_eq!(f.end_reason, Some(EndReason::MapExit));
        assert_eq!(f.encounter, Some(16199));

        let mut p = p();
        p.push(0, &pve_map());
        squad(&mut p, 1);
        p.push(0, &Event::Pov { id: 1 });
        boss(&mut p, 500, 16199);
        p.push(1000, &combat(500, true));
        let (f, _) = ended(p.push(30_000, &Event::AgentRemove { id: 1 }));
        assert_eq!(f.end_reason, Some(EndReason::MapExit));
        assert_eq!(f.encounter, Some(16199));
    }

    /// Pulling the next boss inside the tail ends the won log there and starts the next one.
    #[test]
    fn back_to_back_bosses_two_logs() {
        let mut p = golem_pull();
        boss(&mut p, 600, 16202);
        p.push(60_000, &dead(500));
        let (f, _) = ended(p.push(61_000, &combat(600, true)));
        assert_eq!(f.encounter, Some(16199));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 61_000);
        assert_eq!(p.encounter().map(|e| e.id), Some(16202));
        assert_eq!(p.fight_start_ms(), Some(61_000));
    }

    /// A Reward-judged boss killed again (no reward: weekly), the squad still fighting, then a
    /// different boss pulled: the first log ends there as a reset, the second boss gets its own.
    #[test]
    fn reward_repeat_kill_then_next_boss_two_logs() {
        let mut p = p();
        p.push(0, &pve_map());
        squad(&mut p, 1);
        boss(&mut p, 500, 19767); // Soulless Horror (Reward)
        boss(&mut p, 600, 19844); // Eye of Fate (Statue of Darkness)
        p.push(1000, &combat(500, true));
        p.push(1000, &combat(1, true));
        p.push(20_000, &strike(1, 500));
        p.push(60_000, &dead(500));
        assert!(p.tick(80_000).is_none());
        assert_eq!(p.encounter().map(|e| e.id), Some(19767));
        let (f, _) = ended(p.push(90_000, &combat(600, true)));
        assert_eq!(f.encounter, Some(19767));
        assert_eq!(f.end_reason, Some(EndReason::Reset));
        assert_eq!(f.end_ms, 90_000);
        assert_eq!(p.encounter().map(|e| e.id), Some(19844));
        assert_eq!(p.fight_start_ms(), Some(90_000));
    }

    /// An unbeaten boss log still running isn't cut by another boss's pull.
    #[test]
    fn live_boss_not_cut_by_another_pull() {
        let mut p = golem_pull();
        boss(&mut p, 600, 16202);
        p.push(20_000, &strike(1, 500));
        assert!(p.push(30_000, &combat(600, true)).is_none());
        assert_eq!(p.encounter().map(|e| e.id), Some(16199));
    }

    /// Fraenir of Jormag (500) with its extra target, Icebrood Construct (501).
    fn fraenir_pull() -> Processor {
        let mut p = p();
        p.push(0, &pve_map());
        squad(&mut p, 1);
        boss(&mut p, 500, 22492);
        boss(&mut p, 501, 22436);
        p.push(1000, &combat(500, true));
        p.push(1000, &combat(1, true));
        assert_eq!(p.encounter().map(|e| e.id), Some(22492));
        p
    }

    /// An extra target in combat holds off a reset; its own exit starts the wait.
    #[test]
    fn extra_target_in_combat_stops_a_reset() {
        let mut p = fraenir_pull();
        p.push(20_000, &combat(501, true));
        p.push(30_000, &combat(500, false));
        assert!(p.tick(40_000).is_none());
        assert!(p.recording());
        p.push(41_000, &combat(501, false));
        assert!(p.tick(46_000).is_none());
        let (f, _) = ended(p.tick(46_001));
        assert_eq!(f.end_reason, Some(EndReason::Reset));
        assert_eq!(f.end_ms, 41_000);
    }

    /// A kill doesn't wait for the extra targets.
    #[test]
    fn kill_does_not_wait_on_extra_targets() {
        let mut p = fraenir_pull();
        p.push(20_000, &combat(501, true));
        p.push(25_000, &strike(1, 501));
        p.push(60_000, &dead(500));
        assert!(p.tick(63_000).is_none());
        let (f, _) = ended(p.tick(63_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 63_000);
    }

    /// A second golem of the same species, idle on another platform, doesn't hold back the kill.
    #[test]
    fn idle_copy_of_the_boss_does_not_block_the_kill() {
        let mut p = golem_pull();
        boss(&mut p, 501, 16199);
        p.push(20_000, &strike(1, 500));
        p.push(60_000, &dead(500));
        assert!(p.tick(63_000).is_none());
        let (f, _) = ended(p.tick(63_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 63_000);
    }

    /// A `BuffApply` of `id` from `src` on `dst`, lasting `dur` ms.
    fn buff(src: u32, dst: u32, id: u32, dur: u32) -> Event {
        buff_inst(src, dst, id, dur, 1)
    }

    /// The same, adding instance `inst`.
    fn buff_inst(src: u32, dst: u32, id: u32, dur: u32, inst: u32) -> Event {
        Event::BuffApply {
            dst,
            src,
            buff: id,
            inst,
            duration: dur,
            level: 0,
            active: true,
        }
    }

    fn unbuff(dst: u32, inst: u32) -> Event {
        Event::BuffRemove {
            dst,
            remover: 0,
            inst,
        }
    }

    fn cast(agent: u32) -> Event {
        cast_skill(agent, 1)
    }

    fn cast_skill(agent: u32, skill: u32) -> Event {
        Event::CastStart {
            agent,
            target: 0,
            skill,
            kind: 0,
            x: 0,
        }
    }

    /// An NPC of `species` (hostile, team 3) spawning as `id`, mid-fight.
    fn npc_add(id: u32, species: u32) -> Event {
        Event::AgentAdd {
            id,
            kind: AgentKind::Npc,
            prof: 0,
            elite: 0,
            species,
            team: 3,
            subgroup: 0,
            wvw_rank: 0,
            wvw_rank_def: 0,
        }
    }

    /// A pull of a buff-judged encounter: one squad member, the bosses `species` as 500, 501, …,
    /// with the bosses and the squad in combat at 1000.
    fn buff_pull(species: &[u32]) -> Processor {
        let mut p = p();
        p.push(0, &pve_map());
        squad(&mut p, 1);
        for (i, &s) in species.iter().enumerate() {
            boss(&mut p, 500 + i as u32, s);
        }
        for i in 0..species.len() as u32 {
            p.push(1000, &combat(500 + i, true));
        }
        p.push(1000, &combat(1, true));
        assert!(p.encounter().is_some());
        p
    }

    /// Kanaxai: Determined on herself, then quiet, is the kill (at the apply).
    #[test]
    fn self_applied_buff_marks_the_kill() {
        let mut p = buff_pull(&[25577]);
        p.push(60_000, &buff(500, 500, 762, 10_000));
        assert!(p.tick(65_000).is_none());
        let (f, _) = ended(p.tick(65_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 63_000);
    }

    #[test]
    fn kill_survives_the_boss_leaving_combat() {
        let mut p = buff_pull(&[25577]);
        p.push(60_000, &buff(500, 500, 762, 10_000));
        p.push(60_100, &combat(500, false));
        assert!(p.tick(65_000).is_none());
        let (f, _) = ended(p.tick(65_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 63_000);
    }

    /// The boss casting after the buff: the kill waits for quiet after the cast, and its tail
    /// starts there.
    #[test]
    fn boss_cast_restarts_the_quiet_wait() {
        let mut p = buff_pull(&[25577]);
        p.push(60_000, &buff(500, 500, 762, 10_000));
        p.push(62_000, &cast(500));
        assert!(p.tick(67_000).is_none());
        let (f, _) = ended(p.tick(67_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 65_000);
    }

    #[test]
    fn boss_strike_after_the_buff_delays_the_kill() {
        let mut p = buff_pull(&[25577]);
        p.push(60_000, &buff(500, 500, 762, 10_000));
        p.push(62_000, &strike(500, 1));
        assert!(p.tick(65_001).is_none());
        assert!(p.tick(67_000).is_none());
        let (f, _) = ended(p.tick(67_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 65_000);
    }

    /// The boss's conditions keep ticking after the kill: not fighting.
    #[test]
    fn boss_condition_tick_after_the_buff_is_still_a_kill() {
        let mut p = buff_pull(&[25577]);
        p.push(60_000, &buff(500, 500, 762, 10_000));
        p.push(
            62_000,
            &Event::BuffDamage {
                src: 500,
                dst: 1,
                buff: 737,
                value: 100,
                barrier: 0,
                stacks: 1,
            },
        );
        assert!(p.tick(65_000).is_none());
        let (f, _) = ended(p.tick(65_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 63_000);
    }

    /// Stowing a weapon after the kill isn't fighting.
    #[test]
    fn boss_weapon_stow_after_the_buff_is_still_a_kill() {
        let mut p = buff_pull(&[25577]);
        p.push(60_000, &buff(500, 500, 762, 10_000));
        p.push(62_000, &cast_skill(500, 23285));
        assert!(p.tick(65_000).is_none());
        let (f, _) = ended(p.tick(65_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 63_000);
    }

    /// The buff removed: no kill, and the reset rules apply again.
    #[test]
    fn removing_the_buff_drops_the_kill() {
        let mut p = buff_pull(&[25577]);
        p.push(60_000, &buff_inst(500, 500, 762, 10_000, 7));
        p.push(61_000, &unbuff(500, 7));
        assert!(p.tick(70_000).is_none());
        assert!(p.recording());
        p.push(71_000, &combat(500, false));
        assert!(p.tick(76_000).is_none());
        let (f, _) = ended(p.tick(76_001));
        assert_eq!(f.end_reason, Some(EndReason::Reset));
    }

    #[test]
    fn removing_another_instance_keeps_the_kill() {
        let mut p = buff_pull(&[25577]);
        p.push(60_000, &buff_inst(500, 500, 762, 10_000, 7));
        p.push(61_000, &unbuff(500, 8));
        let (f, _) = ended(p.tick(65_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
    }

    #[test]
    fn removing_every_stack_of_the_buff_drops_the_kill() {
        let mut p = buff_pull(&[25577]);
        p.push(60_000, &buff_inst(500, 500, 762, 10_000, 7));
        p.push(
            61_000,
            &Event::BuffRemoveAll {
                dst: 500,
                remover: 0,
                buff: 762,
            },
        );
        assert!(p.tick(70_000).is_none());
        assert!(p.recording());
    }

    /// A lingering extra target acting doesn't hold the kill back.
    #[test]
    fn extra_target_activity_does_not_clear_the_kill() {
        let mut p = buff_pull(&[24485, 24261]);
        p.push(60_000, &buff(0, 500, 848, 1_000));
        p.push(62_000, &cast(501));
        p.push(62_500, &strike(501, 1));
        let (f, _) = ended(p.tick(65_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 63_000);
    }

    #[test]
    fn kanaxai_despawn_with_the_buff_is_not_a_kill() {
        let mut p = buff_pull(&[25577]);
        p.push(60_000, &buff(500, 500, 762, 10_000));
        p.push(60_000, &Event::AgentRemove { id: 500 });
        let (f, _) = ended(p.tick(70_000));
        assert_eq!(f.end_reason, Some(EndReason::Reset));
    }

    /// Despawning first, then the buff at the same moment: not a kill either.
    #[test]
    fn buff_on_a_despawned_boss_does_not_count() {
        let mut p = buff_pull(&[25577]);
        p.push(60_000, &Event::AgentRemove { id: 500 });
        p.push(60_000, &buff(500, 500, 762, 10_000));
        let (f, _) = ended(p.tick(70_000));
        assert_eq!(f.end_reason, Some(EndReason::Reset));
    }

    #[test]
    fn kanaxai_late_despawn_is_still_a_kill() {
        let mut p = buff_pull(&[25577]);
        p.push(60_000, &buff(500, 500, 762, 10_000));
        p.push(62_000, &Event::AgentRemove { id: 500 });
        assert!(p.tick(65_000).is_none());
        let (f, _) = ended(p.tick(65_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 63_000);
    }

    #[test]
    fn squad_out_during_quiet_is_still_a_kill() {
        let mut p = buff_pull(&[25577]);
        p.push(60_000, &buff(500, 500, 762, 10_000));
        p.push(60_000, &combat(1, false));
        let (f, _) = ended(p.tick(65_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 63_000);
    }

    #[test]
    fn short_determined_on_ai_is_ignored() {
        let mut p = buff_pull(&[23254]);
        p.push(60_000, &buff(500, 500, 895, 5_000));
        assert!(p.tick(80_000).is_none());
        assert!(p.recording());
    }

    /// Ai gets Determined before her dark phase too; her dark casts hold the kill, and the last
    /// Determined moves it.
    #[test]
    fn ai_dark_phase_waits_for_the_last_determined() {
        let mut p = buff_pull(&[23254]);
        p.push(60_000, &buff(500, 500, 895, 600_000_000));
        for t in (65_000..=115_000).step_by(5000) {
            assert!(p.push(t, &cast(500)).is_none());
        }
        assert!(p.tick(116_000).is_none());
        p.push(120_000, &buff(500, 500, 895, 600_000_000));
        assert!(p.tick(135_000).is_none());
        let (f, _) = ended(p.tick(135_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 123_000);
    }

    /// The elemental phase's Determined removed, then the dark phase: the kill is the second.
    #[test]
    fn ai_removed_determined_then_the_dark_phase() {
        let mut p = buff_pull(&[23254]);
        p.push(60_000, &buff_inst(500, 500, 895, 600_000_000, 1));
        p.push(61_000, &unbuff(500, 1));
        for t in (70_000..=110_000).step_by(10_000) {
            assert!(p.push(t, &cast(500)).is_none());
        }
        assert!(p.tick(110_000).is_none());
        assert!(p.recording());
        p.push(120_000, &buff_inst(500, 500, 895, 600_000_000, 2));
        assert!(p.tick(135_000).is_none());
        let (f, _) = ended(p.tick(135_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 123_000);
    }

    #[test]
    fn eparch_cm_needs_three_determined() {
        let mut p = buff_pull(&[26231]);
        p.push(
            2000,
            &Event::Health {
                id: 500,
                pct_x100: 10_000,
                max: 16_113_741,
            },
        );
        p.push(30_000, &buff(500, 500, 762, 10_000));
        p.push(32_000, &cast(500));
        assert!(p.tick(40_000).is_none());
        p.push(60_000, &buff(500, 500, 762, 10_000));
        p.push(62_000, &cast(500));
        assert!(p.tick(70_000).is_none());
        p.push(90_000, &buff(500, 500, 762, 10_000));
        assert!(p.tick(95_000).is_none());
        let (f, _) = ended(p.tick(95_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 93_000);
    }

    /// Normal health, but an Incarnation spawned: that's CM, so one Determined isn't the kill.
    #[test]
    fn eparch_incarnation_makes_it_three() {
        let mut p = buff_pull(&[26231]);
        boss(&mut p, 510, 26270);
        p.push(60_000, &buff(500, 500, 762, 10_000));
        assert!(p.tick(70_000).is_none());
        assert!(p.recording());
    }

    #[test]
    fn cerus_and_deimos_need_both() {
        let mut p = buff_pull(&[26257, 26226]);
        p.push(60_000, &buff(500, 500, 762, 10_000));
        assert!(p.tick(70_000).is_none());
        p.push(75_000, &buff(501, 501, 762, 10_000));
        assert!(p.tick(80_000).is_none());
        let (f, _) = ended(p.tick(80_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 78_000);
    }

    #[test]
    fn minister_li_resurrection_is_the_kill() {
        let mut p = buff_pull(&[24485]);
        p.push(60_000, &buff(0, 500, 848, 1_000));
        assert!(p.tick(65_000).is_none());
        let (f, _) = ended(p.tick(65_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 63_000);
    }

    /// Eparch at CM health: one Determined, then quiet, isn't the kill (it takes three).
    #[test]
    fn eparch_cm_health_one_determined_is_not_a_kill() {
        let mut p = buff_pull(&[26231]);
        p.push(
            2000,
            &Event::Health {
                id: 500,
                pct_x100: 10_000,
                max: 16_113_741,
            },
        );
        p.push(60_000, &buff(500, 500, 762, 10_000));
        assert!(p.tick(70_000).is_none());
        assert!(p.recording());
    }

    /// The same, with the CM health known before the pull.
    #[test]
    fn eparch_cm_health_before_the_pull() {
        let mut p = p();
        p.push(0, &pve_map());
        squad(&mut p, 1);
        boss(&mut p, 500, 26231);
        p.push(
            0,
            &Event::Health {
                id: 500,
                pct_x100: 10_000,
                max: 16_113_741,
            },
        );
        p.push(1000, &combat(500, true));
        p.push(1000, &combat(1, true));
        assert_eq!(p.encounter().map(|e| e.id), Some(26231));
        p.push(60_000, &buff(500, 500, 762, 10_000));
        assert!(p.tick(70_000).is_none());
        assert!(p.recording());
    }

    /// The boss left combat during the pending kill, then acted again and the kill was dropped:
    /// no stale reset.
    #[test]
    fn boss_acting_after_the_buff_is_not_a_reset() {
        let mut p = buff_pull(&[25577]);
        p.push(60_000, &buff(500, 500, 762, 10_000));
        p.push(60_100, &combat(500, false));
        p.push(62_000, &cast(500));
        p.push(62_500, &unbuff(500, 1));
        for t in (63_000..=70_000).step_by(1000) {
            assert!(p.push(t, &strike(1, 500)).is_none());
        }
        assert!(p.tick(70_000).is_none());
        assert!(p.recording());
    }

    /// A target spawning drops the kill; a reset wait from before it is over too.
    #[test]
    fn spawn_dropping_the_kill_is_not_a_stale_reset() {
        let mut p = buff_pull(&[26231]);
        p.push(60_000, &buff(500, 500, 762, 10_000));
        p.push(60_500, &combat(500, false));
        p.push(61_000, &npc_add(510, 26270));
        for t in (62_000..=70_000).step_by(1000) {
            assert!(p.push(t, &strike(1, 500)).is_none());
        }
        assert!(p.tick(70_000).is_none());
        assert!(p.recording());
    }

    /// Kanaxai despawning within EI's 10 ms of the buff: the same moment, not a kill.
    #[test]
    fn kanaxai_despawn_just_after_the_buff_is_not_a_kill() {
        let mut p = buff_pull(&[25577]);
        p.push(60_000, &buff(500, 500, 762, 10_000));
        p.push(60_005, &Event::AgentRemove { id: 500 });
        let (f, _) = ended(p.tick(70_000));
        assert_eq!(f.end_reason, Some(EndReason::Reset));
    }

    /// Kanaxai spawns with Determined: an apply before she fights doesn't count.
    #[test]
    fn buff_on_a_boss_not_fighting_yet_does_not_count() {
        let mut p = buff_pull(&[25577]);
        p.push(30_000, &npc_add(510, 25577));
        p.push(30_000, &buff(510, 510, 762, 10_000));
        assert!(p.tick(40_000).is_none());
        assert!(p.recording());
    }

    #[test]
    fn buff_encounter_without_the_buff_still_wipes() {
        let mut p = buff_pull(&[25577]);
        p.push(60_000, &combat(1, false));
        assert!(p.tick(70_000).is_none());
        let (f, _) = ended(p.tick(70_001));
        assert_eq!(f.end_reason, Some(EndReason::Wipe));
        assert_eq!(f.end_ms, 60_000);
    }

    #[test]
    fn cerus_and_deimos_deimos_first() {
        let mut p = buff_pull(&[26257, 26226]);
        p.push(60_000, &buff(501, 501, 762, 10_000));
        assert!(p.tick(70_000).is_none());
        p.push(75_000, &buff(500, 500, 762, 10_000));
        assert!(p.tick(80_000).is_none());
        let (f, _) = ended(p.tick(80_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 78_000);
    }

    /// Resurrection running out after the kill: not a removal.
    #[test]
    fn buff_running_out_keeps_the_kill() {
        let mut p = buff_pull(&[24485]);
        p.push(60_000, &buff(0, 500, 848, 1_000));
        p.push(61_000, &unbuff(500, 1));
        assert!(p.tick(65_000).is_none());
        let (f, _) = ended(p.tick(65_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 63_000);
    }

    #[test]
    fn every_stack_running_out_keeps_the_kill() {
        let mut p = buff_pull(&[24485]);
        p.push(60_000, &buff(0, 500, 848, 1_000));
        p.push(
            60_970,
            &Event::BuffRemoveAll {
                dst: 500,
                remover: 0,
                buff: 848,
            },
        );
        let (f, _) = ended(p.tick(65_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 63_000);
    }

    /// A pull of Cerus (500, in combat) and Deimos (501, never in combat).
    fn cerus_deimos_idle_deimos() -> Processor {
        let mut p = p();
        p.push(0, &pve_map());
        squad(&mut p, 1);
        boss(&mut p, 500, 26257);
        boss(&mut p, 501, 26226);
        p.push(1000, &combat(500, true));
        p.push(1000, &combat(1, true));
        assert!(p.encounter().is_some());
        p
    }

    /// Deimos only struck by the squad, never in combat: his Determined still counts.
    #[test]
    fn deimos_struck_but_never_in_combat_counts() {
        let mut p = cerus_deimos_idle_deimos();
        p.push(30_000, &strike(1, 501));
        p.push(60_000, &buff(500, 500, 762, 10_000));
        p.push(75_000, &buff(501, 501, 762, 10_000));
        assert!(p.tick(80_000).is_none());
        let (f, _) = ended(p.tick(80_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 78_000);
    }

    /// Deimos never seen fighting at all: he still counts for the kill, so his Determined does.
    #[test]
    fn deimos_never_fought_still_counts() {
        let mut p = cerus_deimos_idle_deimos();
        p.push(60_000, &buff(500, 500, 762, 10_000));
        p.push(75_000, &buff(501, 501, 762, 10_000));
        assert!(p.tick(80_000).is_none());
        let (f, _) = ended(p.tick(80_001));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 78_000);
    }

    #[test]
    fn map_exit_during_the_pending_kill_is_a_kill() {
        let mut p = buff_pull(&[24485]);
        p.push(60_000, &buff(0, 500, 848, 1_000));
        let (f, _) = ended(p.push(
            61_000,
            &Event::Map {
                map_id: 95,
                map_type: 4,
                shard: 0,
                gw2_build: 1,
            },
        ));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 61_000);
    }

    /// A map exit while the kill waits after the boss's last strike: the tail starts there.
    #[test]
    fn map_exit_after_a_late_boss_strike_is_a_kill() {
        let mut p = buff_pull(&[24485]);
        p.push(60_000, &buff(0, 500, 848, 1_000));
        p.push(61_000, &strike(500, 1));
        let (f, _) = ended(p.push(
            65_000,
            &Event::Map {
                map_id: 95,
                map_type: 4,
                shard: 0,
                gw2_build: 1,
            },
        ));
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 64_000);
    }

    #[test]
    fn shutdown_during_the_pending_kill_is_a_kill() {
        let mut p = buff_pull(&[24485]);
        p.push(59_000, &strike(1, 500));
        p.push(60_000, &buff(0, 500, 848, 1_000));
        p.push(61_000, &strike(1, 500));
        let (f, _) = ended(p.flush());
        assert_eq!(f.end_reason, Some(EndReason::Success));
        assert_eq!(f.end_ms, 61_000);
    }

    #[test]
    fn no_boss_log_before_the_map_is_known() {
        let mut p = p();
        squad(&mut p, 1);
        boss(&mut p, 500, 17632);
        p.push(1000, &combat(500, true));
        p.push(1000, &strike(1, 500));
        assert!(!p.recording());
    }

    #[test]
    fn new_reason_strings() {
        assert_eq!(EndReason::Success.as_str(), "success");
        assert_eq!(EndReason::Wipe.as_str(), "wipe");
        assert_eq!(EndReason::Reset.as_str(), "reset");
    }
}
