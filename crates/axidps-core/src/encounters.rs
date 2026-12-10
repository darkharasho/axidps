// Hand-maintained from Elite Insights (github.com/baaron4/GW2-Elite-Insights-Parser,
// MIT licence), commit 5664797c64297f2f50759c23c09ae52b8ab2c672, checked 2026-12-09.
// Ids are EI's `SpeciesIDs.TargetID` values; which ids make up an encounter, its success
// rule and its CM rule come from that encounter's class under `GW2EIEvtcParser/LogLogic`
// and from `LogData.DetectLogic` (which header ids EI accepts); extra targets are the other
// species EI adds to the encounter's main phase in `GetPhases`. No arcdps code or tables.
// Edit by hand; keep ENCOUNTERS sorted by id and TRIGGERS sorted by species.
//! PvE boss encounters: which species start a boss log, which count as the boss,
//! how the encounter ends on success, and when it's a challenge mode.
//!
//! `cm_max_hp`: EI's checks are "max health > X", stored here as X + 1 so the rule
//! reads "CM when a target's max health >= cm_max_hp".

/// How an encounter ends on success, mirroring EI's success check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Every target agent seen in the log has died.
    AllTargetsDead,
    /// Any one target agent has died (the boss changes agent mid-fight, e.g. Xera).
    AnyTargetDead,
    /// A reward (chest) event arrives. Used where the boss never dies and EI's
    /// success check is the reward.
    Reward,
    /// Every target agent has despawned or turned friendly.
    TargetsGone,
    /// A buff landing on the boss, confirmed once the boss stays quiet (EI's buff-judged successes).
    Buff(&'static BuffRule),
}

/// EI's buff-judged success: `buff` applies on the boss mark a pending kill, which stands
/// once the targets stay quiet for `quiet_ms`.
#[derive(Debug, PartialEq, Eq)]
pub struct BuffRule {
    pub buff: u32,
    /// Applies with a shorter duration (ms) don't count; 0 = any.
    pub min_duration: u32,
    /// Applies needed on a target (1 normally).
    pub count: u8,
    /// Applies needed when in CM (max health >= enc.cm_max_hp) or once any `cm_species` agent appeared.
    pub cm_count: u8,
    pub cm_species: &'static [u32],
    /// Every main target needs `count` (Cerus and Deimos), or any one does.
    pub every_target: bool,
    /// How long the targets must stay quiet before a pending kill is confirmed.
    pub quiet_ms: u64,
}

#[derive(Debug)]
pub struct Encounter {
    /// Header boss id, as EI matches it (`GenericTriggerID`).
    pub id: u16,
    /// Display name, used for fight names.
    pub name: &'static str,
    /// Species (or gadget species if `gadget`) whose combat start begins the encounter.
    pub triggers: &'static [u32],
    /// Species that count as the boss, for damage and for the end rule.
    pub targets: &'static [u32],
    /// More species in EI's main phase that count as the boss for damage, and hold off a
    /// reset while in combat, but aren't needed for a kill.
    pub extra_targets: &'static [u32],
    /// Triggers/targets are gadgets, not NPCs.
    pub gadget: bool,
    pub end: End,
    /// Maps the encounter is valid on; empty = any non-WvW, non-PvP map.
    pub maps: &'static [u32],
    /// CM when a target's max health >= this.
    pub cm_max_hp: Option<u32>,
}

/// Special Forces Training Area (GW2 API /v2/maps/1154).
const TRAINING_AREA: &[u32] = &[1154];

const fn boss(id: u16, name: &'static str, end: End, cm_max_hp: Option<u32>) -> Encounter {
    Encounter {
        id,
        name,
        triggers: &[],
        targets: &[],
        extra_targets: &[],
        gadget: false,
        end,
        maps: &[],
        cm_max_hp,
    }
}

use End::*;

macro_rules! enc {
    ($id:literal, $name:literal, [$($t:literal),+], [$($g:literal),+], $end:expr, $cm:expr) => {
        Encounter { triggers: &[$($t),+], targets: &[$($g),+], ..boss($id, $name, $end, $cm) }
    };
    ($id:literal, $name:literal, $end:expr, $cm:expr) => {
        Encounter { triggers: &[$id], targets: &[$id], ..boss($id, $name, $end, $cm) }
    };
}

macro_rules! golem {
    ($id:literal, $name:literal) => {
        Encounter {
            triggers: &[$id],
            targets: &[$id],
            maps: TRAINING_AREA,
            ..boss($id, $name, AllTargetsDead, None)
        }
    };
}

// Left out:
// - Conjured Amalgamate (43974 / 44885, W6): gadget boss: species id not shown to be
//   stable between pulls (Task 1, Q4).
// - Harvest Temple (43488, EoD strike): gadget boss: species id not shown to be stable
//   between pulls (Task 1, Q4).
// - Convergences (Outer Nayos, Mount Balrior, Nexus of Eternity): EI treats them only as
//   full-instance logs; there's no per-boss header id to write.
// - Full-instance logs (Deepstone, Captain Mai Trin fractal, raid wing instances): EI
//   detects these by instance, not by a boss id.
// - Soo-Won (open world) and Mordremoth (story): out of scope for the first cut.
// Notes on End choices:
// - Buff: EI judges these by a buff landing on the boss (Determined 762 or 895, Resurrection
//   848). The apply only marks a pending kill, confirmed once the boss stays quiet: Ai's dark
//   phase and Eparch's CM split come after a Determined, so the first apply isn't the end.
// - Raid wing / strike bosses that die: EI checks the reward, then the chest, then the
//   boss's death; the death is the rule that works every kill, so AllTargetsDead.
// - Reward entries are those where EI turns the death fallback off (FallBackMethod.None)
//   or has no death check. Raid rewards only come on the first kill each week, so a
//   repeat kill of these ends by the general wipe/reset rules instead.
// - Golem names other than Standard Kitty Golem are best effort; EI has no name list, only
//   file extensions (16174 = ToughGolem, 16176 = ResGolem).

// Ai: EI's Determined 895 with a huge duration (`Determined895DurationCheckForSuccess`).
static AI_RULE: BuffRule = BuffRule {
    buff: 895,
    min_duration: 536_870_912,
    count: 1,
    cm_count: 1,
    cm_species: &[],
    every_target: false,
    quiet_ms: 15_000,
};
// Minister Li: Resurrection.
static LI_RULE: BuffRule = BuffRule {
    buff: 848,
    min_duration: 0,
    count: 1,
    cm_count: 1,
    cm_species: &[],
    every_target: false,
    quiet_ms: 5_000,
};
// Kanaxai: Determined 762.
static KANAXAI_RULE: BuffRule = BuffRule {
    buff: 762,
    min_duration: 0,
    count: 1,
    cm_count: 1,
    cm_species: &[],
    every_target: false,
    quiet_ms: 5_000,
};
// Eparch: Determined 762; CM needs 3 once an Incarnation (26270, 26260) appeared.
static EPARCH_RULE: BuffRule = BuffRule {
    buff: 762,
    min_duration: 0,
    count: 1,
    cm_count: 3,
    cm_species: &[26270, 26260],
    every_target: false,
    quiet_ms: 5_000,
};
// Cerus and Deimos: Determined 762 on both.
static CERUS_DEIMOS_RULE: BuffRule = BuffRule {
    buff: 762,
    min_duration: 0,
    count: 1,
    cm_count: 1,
    cm_species: &[],
    every_target: true,
    quiet_ms: 5_000,
};

/// Sorted by id.
pub static ENCOUNTERS: &[Encounter] = &[
    enc!(15375, "Sabetha", AllTargetsDead, None),
    // EI's trigger is Wall of Ghosts (NPC); the barrier gadget path is left to EI.
    enc!(15415, "Spirit Race", Reward, None),
    enc!(15429, "Gorseval", AllTargetsDead, None),
    enc!(15438, "Vale Guardian", AllTargetsDead, None),
    // Berg, Narella, Zane. EI: FallBackMethod.None, success by reward/chest only.
    enc!(
        16088,
        "Bandit Trio",
        [16088, 16125, 16137],
        [16088, 16137, 16125],
        Reward,
        None
    ),
    enc!(16115, "Matthias", AllTargetsDead, None),
    enc!(16123, "Slothasor", AllTargetsDead, None),
    golem!(16169, "Massive Kitty Golem 10M"),
    golem!(16174, "Tough Kitty Golem"),
    golem!(16176, "Resistant Kitty Golem"),
    golem!(16177, "Average Kitty Golem"),
    golem!(16178, "Massive Kitty Golem 1M"),
    golem!(16198, "Vital Kitty Golem"),
    golem!(16199, "Standard Kitty Golem"),
    golem!(16202, "Massive Kitty Golem 4M"),
    enc!(16235, "Keep Construct", AllTargetsDead, None),
    // Xera, then Xera's second form (16286) which is the one that dies.
    enc!(16246, "Xera", [16246], [16246, 16286], AnyTargetDead, None),
    // Haunting Statue.
    enc!(16247, "Twisted Castle", Reward, None),
    // McLeod the Silent. EI: FallBackMethod.None, no success targets.
    enc!(16253, "Escort", Reward, None),
    enc!(16948, "Ensolyss", AllTargetsDead, None),
    enc!(17021, "MAMA", AllTargetsDead, None),
    enc!(17028, "Siax", AllTargetsDead, None),
    // EI: FallBackMethod.None; Deimos turns untargetable rather than dying.
    enc!(17154, "Deimos", Reward, Some(40_000_001)),
    enc!(17172, "Mursaat Overseer", AllTargetsDead, Some(25_000_001)),
    enc!(17188, "Samarog", AllTargetsDead, Some(30_000_001)),
    enc!(17194, "Cairn", AllTargetsDead, None),
    // Shattered Observatory: EI checks the daily reward, then death, then a Determined buff.
    enc!(17632, "Skorvald", Reward, None),
    enc!(17759, "Arkk", Reward, None),
    enc!(17949, "Artsariiv", Reward, None),
    enc!(19450, "Dhuum", AllTargetsDead, Some(35_000_001)),
    // Eater of Souls.
    enc!(19536, "Statue of Death", AllTargetsDead, None),
    golem!(19645, "Medium Kitty Golem"),
    golem!(19676, "Large Kitty Golem"),
    // Broken King.
    enc!(19691, "Statue of Ice", AllTargetsDead, None),
    // EI: FallBackMethod.None; success by reward/chest or a buff on death.
    enc!(19767, "Soulless Horror", Reward, None),
    // Desmina. EI: FallBackMethod.None, reward/chest only.
    enc!(19828, "River of Souls", Reward, None),
    // Eye of Judgement (19651) and Eye of Fate (19844).
    enc!(
        19844,
        "Statue of Darkness",
        [19651, 19844],
        [19844, 19651],
        AllTargetsDead,
        None
    ),
    // Ancient Invoked Hydra (21285) starts the fight; EI maps it to Qadim.
    enc!(
        20934,
        "Qadim",
        [20934, 21285],
        [20934],
        AllTargetsDead,
        Some(21_000_001)
    ),
    // Kenut (21089), Nikare (21105). EI: Nikare max health > 18e6 (or Aquatic Domain cast).
    enc!(
        21105,
        "Twin Largos",
        [21089, 21105],
        [21105, 21089],
        AllTargetsDead,
        Some(18_000_001)
    ),
    // EI: reward only.
    enc!(21333, "Freezie", Reward, None),
    enc!(21964, "Sabir", AllTargetsDead, Some(32_000_001)),
    enc!(
        22000,
        "Qadim the Peerless",
        AllTargetsDead,
        Some(48_000_001)
    ),
    enc!(22006, "Adina", AllTargetsDead, Some(23_000_001)),
    enc!(22154, "Icebrood Construct", AllTargetsDead, None),
    // Voice of the Fallen (22343), Claw of the Fallen (22481).
    enc!(
        22343,
        "Super Kodan Brothers",
        [22343, 22481],
        [22343, 22481],
        AllTargetsDead,
        None
    ),
    // Icebrood Construct (22436) is in EI's main phase but only Fraenir must die.
    Encounter {
        extra_targets: &[22436],
        ..enc!(22492, "Fraenir of Jormag", AllTargetsDead, None)
    },
    enc!(22521, "Boneskinner", AllTargetsDead, None),
    enc!(22711, "Whisper of Jormag", AllTargetsDead, None),
    // Varinia Stormsounder.
    enc!(22836, "Cold War", AllTargetsDead, None),
    // EI: Determined 895 on Ai. Elemental and dark Ai share this id; EI's dark Ai species
    // is internal (negative), so it's not listed.
    enc!(23254, "Ai, Keeper of the Peak", Buff(&AI_RULE), None),
    // Ankka.
    enc!(
        23957,
        "Xunlai Jade Junkyard",
        AllTargetsDead,
        Some(40_000_001)
    ),
    // Mai Trin + Echo of Scarlet Briar (NM 24768, CM 25247). EI: FallBackMethod.None.
    // EI's CM rule (Mai Trin > 8e6) isn't kept: Echo is a target too and could pass it.
    enc!(
        24033,
        "Aetherblade Hideout",
        [24033],
        [24033, 24768, 25247],
        Reward,
        None
    ),
    // Minister Li CM (24266). EI: Resurrection on Li. Main phase adds the CM bodyguards:
    // Enforcer, Mindblade, Mech Rider, Sniper, Ritualist.
    Encounter {
        triggers: &[24266],
        targets: &[24485, 24266],
        extra_targets: &[25236, 25280, 25271, 25259, 25242],
        ..boss(24266, "Kaineng Overlook CM", Buff(&LI_RULE), None)
    },
    // Minister Li (24485), with the normal-mode bodyguards.
    Encounter {
        triggers: &[24485],
        targets: &[24485, 24266],
        extra_targets: &[24261, 24254, 24660, 23612, 23618],
        ..boss(24485, "Kaineng Overlook", Buff(&LI_RULE), None)
    },
    // Prototypes Vermilion, Arsenite, Indigo (normal and CM species).
    enc!(
        25413,
        "Old Lion's Court",
        [25413, 25414, 25415, 25416, 25419, 25423],
        [25413, 25414, 25415, 25416, 25419, 25423],
        AllTargetsDead,
        Some(18_000_001)
    ),
    // Kanaxai (CM species). EI: Determined 762; a despawn at the same time is a fail.
    enc!(25577, "Kanaxai", Buff(&KANAXAI_RULE), None),
    // Dagda. EI also checks a Demonic Aura buff before calling it CM.
    enc!(
        25705,
        "Cosmic Observatory",
        AllTargetsDead,
        Some(50_000_001)
    ),
    // Cerus. EI: legendary CM above 115e6 is labelled CM here.
    enc!(25989, "Temple of Febe", AllTargetsDead, Some(80_000_001)),
    // Eparch. EI: Determined 762; the main phase adds the Incarnations of Cruelty (26270)
    // and Judgement (26260), which also show it's the CM (3 Determined applies).
    Encounter {
        extra_targets: &[26270, 26260],
        ..enc!(26231, "Eparch", Buff(&EPARCH_RULE), Some(16_113_741))
    },
    // Cerus (26257) and Deimos (26226): EI needs Determined 762 on both.
    enc!(
        26257,
        "Cerus and Deimos",
        [26257, 26226],
        [26257, 26226],
        Buff(&CERUS_DEIMOS_RULE),
        None
    ),
    // EI: legendary CM above 90e6 is labelled CM here.
    enc!(26712, "Ura", AllTargetsDead, Some(70_000_001)),
    // EI's CM (Godspoil Greer) is decided by Ereg being present, not health. Gree (26771),
    // Reeg (26742) and Ereg (26859, CM) are in EI's main phase but only Greer must die.
    Encounter {
        extra_targets: &[26742, 26771, 26859],
        ..enc!(26725, "Greer", AllTargetsDead, None)
    },
    enc!(26774, "Decima", AllTargetsDead, None),
    // CM Decima has its own species; EI decides CM by this trigger id.
    enc!(26867, "Decima CM", AllTargetsDead, None),
    // EI's CM is decided by a buff, not health.
    enc!(27010, "Whispering Shadow", AllTargetsDead, None),
    // Kela. EI: FallBackMethod.None; reward/chest or a Determined buff.
    enc!(27124, "Guardian's Glade", Reward, Some(55_000_001)),
    // EI: death, or invulnerability ending at <= 1% health. CM: max health >= 13_664_274.
    enc!(
        28051,
        "The Eternal Tyrant",
        AllTargetsDead,
        Some(13_664_274)
    ),
    // Vloxx. EI: FallBackMethod.None, reward/chest only. Legendary CM labelled CM.
    enc!(28106, "Nexus of Eternity", Reward, Some(70_000_001)),
];

/// `(trigger species, encounter id)`, sorted by species.
static TRIGGERS: &[(u32, u16)] = &[
    (15375, 15375),
    (15415, 15415),
    (15429, 15429),
    (15438, 15438),
    (16088, 16088),
    (16115, 16115),
    (16123, 16123),
    (16125, 16088),
    (16137, 16088),
    (16169, 16169),
    (16174, 16174),
    (16176, 16176),
    (16177, 16177),
    (16178, 16178),
    (16198, 16198),
    (16199, 16199),
    (16202, 16202),
    (16235, 16235),
    (16246, 16246),
    (16247, 16247),
    (16253, 16253),
    (16948, 16948),
    (17021, 17021),
    (17028, 17028),
    (17154, 17154),
    (17172, 17172),
    (17188, 17188),
    (17194, 17194),
    (17632, 17632),
    (17759, 17759),
    (17949, 17949),
    (19450, 19450),
    (19536, 19536),
    (19645, 19645),
    (19651, 19844),
    (19676, 19676),
    (19691, 19691),
    (19767, 19767),
    (19828, 19828),
    (19844, 19844),
    (20934, 20934),
    (21089, 21105),
    (21105, 21105),
    (21285, 20934),
    (21333, 21333),
    (21964, 21964),
    (22000, 22000),
    (22006, 22006),
    (22154, 22154),
    (22343, 22343),
    (22481, 22343),
    (22492, 22492),
    (22521, 22521),
    (22711, 22711),
    (22836, 22836),
    (23254, 23254),
    (23957, 23957),
    (24033, 24033),
    (24266, 24266),
    (24485, 24485),
    (25413, 25413),
    (25414, 25413),
    (25415, 25413),
    (25416, 25413),
    (25419, 25413),
    (25423, 25413),
    (25577, 25577),
    (25705, 25705),
    (25989, 25989),
    (26226, 26257),
    (26231, 26231),
    (26257, 26257),
    (26712, 26712),
    (26725, 26725),
    (26774, 26774),
    (26867, 26867),
    (27010, 27010),
    (27124, 27124),
    (28051, 28051),
    (28106, 28106),
];

/// The encounter `species` starts on `map_id`, if any. `gadget` says whether the agent
/// is a gadget; it must match the encounter's.
pub fn by_trigger(species: u32, gadget: bool, map_id: u32) -> Option<&'static Encounter> {
    let i = TRIGGERS.binary_search_by_key(&species, |t| t.0).ok()?;
    let enc = by_id(TRIGGERS[i].1)?;
    (enc.gadget == gadget && (enc.maps.is_empty() || enc.maps.contains(&map_id))).then_some(enc)
}

pub fn by_id(id: u16) -> Option<&'static Encounter> {
    ENCOUNTERS
        .binary_search_by_key(&id, |e| e.id)
        .ok()
        .map(|i| &ENCOUNTERS[i])
}

impl Encounter {
    pub fn is_target(&self, species: u32) -> bool {
        self.targets.contains(&species)
    }

    /// One of the extra targets: counted for damage, not needed for a kill.
    pub fn is_extra_target(&self, species: u32) -> bool {
        self.extra_targets.contains(&species)
    }

    /// A target or an extra target: what the boss meter counts damage to.
    pub fn is_meter_target(&self, species: u32) -> bool {
        self.is_target(species) || self.is_extra_target(species)
    }

    /// "Name", or "Name CM" when `max_hp` (a target's max health) reaches `cm_max_hp`.
    pub fn label(&self, max_hp: Option<u32>) -> String {
        match (self.cm_max_hp, max_hp) {
            (Some(cm), Some(hp)) if hp >= cm => format!("{} CM", self.name),
            _ => self.name.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_sorted_and_unique() {
        assert!(!ENCOUNTERS.is_empty());
        for w in ENCOUNTERS.windows(2) {
            assert!(
                w[0].id < w[1].id,
                "{} must sort before {}",
                w[0].id,
                w[1].id
            );
        }
    }

    #[test]
    fn triggers_sorted_and_resolve() {
        assert!(!TRIGGERS.is_empty());
        for w in TRIGGERS.windows(2) {
            assert!(
                w[0].0 < w[1].0,
                "trigger {} must sort before {}",
                w[0].0,
                w[1].0
            );
        }
        for &(species, id) in TRIGGERS {
            let enc =
                by_id(id).unwrap_or_else(|| panic!("trigger {species} points at unknown {id}"));
            assert!(
                enc.triggers.contains(&species),
                "{} doesn't list trigger {species}",
                enc.name
            );
        }
        for enc in ENCOUNTERS {
            assert!(!enc.triggers.is_empty(), "{} has no triggers", enc.name);
            for &species in enc.triggers {
                assert_eq!(
                    TRIGGERS
                        .binary_search_by_key(&species, |t| t.0)
                        .map(|i| TRIGGERS[i].1),
                    Ok(enc.id),
                    "{} trigger {species} missing from TRIGGERS",
                    enc.name
                );
            }
        }
    }

    #[test]
    fn known_encounters() {
        assert_eq!(by_trigger(15438, false, 0).unwrap().name, "Vale Guardian");
        assert_eq!(by_id(15438).unwrap().targets, &[15438]);
        let trio = by_trigger(16088, false, 0).unwrap(); // Berg
        assert!(trio.is_target(16137) && trio.is_target(16125)); // Zane, Narella
        assert_eq!(
            by_trigger(16199, false, 1154).unwrap().name,
            "Standard Kitty Golem"
        );
        assert!(by_trigger(16199, false, 15).is_none()); // golem species off its map
        assert!(by_trigger(1084, false, 0).is_none()); // Wild Moa
    }

    #[test]
    fn buff_judged_encounters() {
        for (species, id) in [
            (25577, 25577),
            (23254, 23254),
            (26257, 26257),
            (26226, 26257),
            (26231, 26231),
            (24485, 24485),
            (24266, 24266),
        ] {
            let e = by_trigger(species, false, 0).unwrap_or_else(|| panic!("{species}"));
            assert_eq!(e.id, id);
            assert!(matches!(e.end, End::Buff(_)), "{}", e.name);
        }
        let End::Buff(ai) = by_id(23254).unwrap().end else {
            panic!()
        };
        assert_eq!(
            (ai.buff, ai.min_duration, ai.quiet_ms),
            (895, 536_870_912, 15_000)
        );
        let eparch = by_id(26231).unwrap();
        let End::Buff(r) = eparch.end else { panic!() };
        assert_eq!((r.buff, r.count, r.cm_count), (762, 1, 3));
        assert_eq!(r.cm_species, &[26270, 26260]);
        assert_eq!(eparch.cm_max_hp, Some(16_113_741));
        assert!(eparch.is_meter_target(26270) && !eparch.is_target(26270));
        let End::Buff(cd) = by_id(26257).unwrap().end else {
            panic!()
        };
        assert!(cd.every_target);
        let End::Buff(li) = by_id(24266).unwrap().end else {
            panic!()
        };
        assert_eq!(li.buff, 848);
        assert!(by_trigger(25572, false, 0).is_none()); // Kanaxai NM stays out
    }

    /// Extra targets (from EI's main phase) count for the meter, not for the kill.
    #[test]
    fn extra_targets() {
        let greer = by_id(26725).unwrap();
        for gree_reeg_ereg in [26771, 26742, 26859] {
            assert!(greer.is_meter_target(gree_reeg_ereg));
            assert!(!greer.is_target(gree_reeg_ereg));
        }
        assert!(greer.is_meter_target(26725) && greer.is_target(26725));
        let fraenir = by_id(22492).unwrap();
        assert!(fraenir.is_meter_target(22436) && !fraenir.is_target(22436));
        assert!(!fraenir.is_meter_target(22154)); // Grothmar's Icebrood Construct
        for enc in ENCOUNTERS {
            for s in enc.extra_targets {
                assert!(!enc.targets.contains(s), "{} lists {s} twice", enc.name);
            }
        }
    }

    #[test]
    fn cm_label() {
        let mut checked = 0;
        for enc in ENCOUNTERS {
            let Some(cm) = enc.cm_max_hp else { continue };
            assert!(enc.label(Some(cm)).ends_with(" CM"), "{}", enc.name);
            assert_eq!(enc.label(Some(cm - 1)), enc.name);
            assert_eq!(enc.label(None), enc.name);
            checked += 1;
        }
        assert!(checked > 0, "no encounter has cm_max_hp");
    }
}
