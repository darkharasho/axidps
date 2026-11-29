//! The local player's build (gear, specializations and traits, skill bar) in the overlay's
//! shared file at [`BUILD_OFF`](crate::BUILD_OFF), written by the DLL and read by the host,
//! which hands it to plugins with the `build` permission.
//!
//! The block is [`BUILD_LEN`] bytes, a seqlock: the DLL makes `seq` odd, writes the body, then
//! makes it even (bumped by 2 each write). 0 = never written (or an older DLL). Values are the
//! game's ids, the same ones the GW2 API v2 uses; 0 = empty or unknown.
//!
//! ```text
//! 0   u32 seq (odd while writing)
//! 4   u8 valid (1 = a character is loaded; 0 = none, or a loading screen: the rest is unset),
//!     u8 profession (1 Guardian, 2 Warrior, 3 Engineer, 4 Ranger, 5 Thief, 6 Elementalist,
//!     7 Mesmer, 8 Necromancer, 9 Revenant; 0 unknown), u8 weapon set (`WEAPON_SET_*`),
//!     u8 flags (`FLAG_UNDERWATER`)
//! 8   3 specializations, 8 bytes each: u16 id, u16 traits[3] (adept, master, grandmaster)
//! 32  skills, u32 each: weapon[5], heal, utilities[3], elite, profession[5] (F1-F5)
//! 92  u8 equipment count (at most MAX_EQUIPMENT), u8 pad[3]
//! 96  equipment, MAX_EQUIPMENT x 32 bytes: u8 slot (`slot::*`), u8 pad[3], u32 item,
//!     u32 stats (itemstat id), u32 upgrades[2], u32 infusions[3]
//! 864 end
//! ```
//!
//! The DLL calls [`write`] with the build it sees (or `None` without a character) as often as
//! it likes: an unchanged build leaves the block, and its seq, alone.

use crate::BUILD_OFF;
use std::sync::atomic::{Ordering, fence};

pub const BUILD_LEN: usize = 864;
pub const MAX_EQUIPMENT: usize = 24;
const SPECS_OFF: usize = 8;
const SKILLS_OFF: usize = 32;
const COUNT_OFF: usize = 92;
const EQUIP_OFF: usize = 96;
const EQUIP_LEN: usize = 32;

pub const WEAPON_SET_A: u8 = 0;
pub const WEAPON_SET_B: u8 = 1;
pub const WEAPON_SET_AQUATIC_A: u8 = 2;
pub const WEAPON_SET_AQUATIC_B: u8 = 3;
pub const WEAPON_SET_UNKNOWN: u8 = 255;

/// Flag: the character is underwater.
pub const FLAG_UNDERWATER: u8 = 1;

/// Equipment slots, in the GW2 API v2 order (`/v2/characters/:id/equipment`); 0 = none.
pub mod slot {
    pub const HELM: u8 = 1;
    pub const SHOULDERS: u8 = 2;
    pub const COAT: u8 = 3;
    pub const GLOVES: u8 = 4;
    pub const LEGGINGS: u8 = 5;
    pub const BOOTS: u8 = 6;
    pub const WEAPON_A1: u8 = 7;
    pub const WEAPON_A2: u8 = 8;
    pub const WEAPON_B1: u8 = 9;
    pub const WEAPON_B2: u8 = 10;
    pub const BACKPACK: u8 = 11;
    pub const ACCESSORY1: u8 = 12;
    pub const ACCESSORY2: u8 = 13;
    pub const AMULET: u8 = 14;
    pub const RING1: u8 = 15;
    pub const RING2: u8 = 16;
    pub const HELM_AQUATIC: u8 = 17;
    pub const WEAPON_AQUATIC_A: u8 = 18;
    pub const WEAPON_AQUATIC_B: u8 = 19;
    pub const RELIC: u8 = 20;

    const NAMES: [&str; 20] = [
        "Helm",
        "Shoulders",
        "Coat",
        "Gloves",
        "Leggings",
        "Boots",
        "WeaponA1",
        "WeaponA2",
        "WeaponB1",
        "WeaponB2",
        "Backpack",
        "Accessory1",
        "Accessory2",
        "Amulet",
        "Ring1",
        "Ring2",
        "HelmAquatic",
        "WeaponAquaticA",
        "WeaponAquaticB",
        "Relic",
    ];

    /// The GW2 API v2 name of a slot (`"Helm"`), or `None` for 0 or one we don't know.
    pub fn name(s: u8) -> Option<&'static str> {
        NAMES.get(usize::from(s).checked_sub(1)?).copied()
    }
}

/// The GW2 API v2 name of a profession (`"Guardian"`), or `None` for 0 or one we don't know.
pub fn profession_name(p: u8) -> Option<&'static str> {
    const NAMES: [&str; 9] = [
        "Guardian",
        "Warrior",
        "Engineer",
        "Ranger",
        "Thief",
        "Elementalist",
        "Mesmer",
        "Necromancer",
        "Revenant",
    ];
    NAMES.get(usize::from(p).checked_sub(1)?).copied()
}

/// A specialization line: its id and the three traits picked (adept, master, grandmaster).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spec {
    pub id: u16,
    pub traits: [u16; 3],
}

/// The skill bar's skill ids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Skills {
    /// Weapon skills 1-5.
    pub weapon: [u32; 5],
    pub heal: u32,
    pub utilities: [u32; 3],
    pub elite: u32,
    /// Profession skills F1-F5.
    pub profession: [u32; 5],
}

/// One equipped item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Equip {
    /// `slot::*`.
    pub slot: u8,
    pub item: u32,
    /// The itemstat id (0 = the item's own fixed stats, or none).
    pub stats: u32,
    /// Runes or sigils.
    pub upgrades: [u32; 2],
    pub infusions: [u32; 3],
}

/// The player's build, as the DLL last wrote it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Build {
    /// 1-9 (see the layout), 0 unknown.
    pub profession: u8,
    pub specializations: [Spec; 3],
    pub skills: Skills,
    /// `WEAPON_SET_*`.
    pub weapon_set: u8,
    pub underwater: bool,
    /// The first `equipment_len` are meaningful.
    pub equipment: [Equip; MAX_EQUIPMENT],
    pub equipment_len: u8,
}

impl Default for Build {
    fn default() -> Self {
        Build {
            profession: 0,
            specializations: [Spec::default(); 3],
            skills: Skills::default(),
            weapon_set: WEAPON_SET_UNKNOWN,
            underwater: false,
            equipment: [Equip::default(); MAX_EQUIPMENT],
            equipment_len: 0,
        }
    }
}

fn put16(b: &mut [u8], o: usize, v: u16) {
    b[o..o + 2].copy_from_slice(&v.to_le_bytes());
}
fn put32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}
fn get16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn get32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

impl Build {
    /// The equipped items.
    pub fn equipment(&self) -> &[Equip] {
        &self.equipment[..usize::from(self.equipment_len).min(MAX_EQUIPMENT)]
    }

    /// Adds an item; false (and nothing added) once `MAX_EQUIPMENT` are in.
    pub fn push_equipment(&mut self, e: Equip) -> bool {
        let n = usize::from(self.equipment_len);
        if n >= MAX_EQUIPMENT {
            return false;
        }
        self.equipment[n] = e;
        self.equipment_len += 1;
        true
    }

    /// The block's body for `Some(build)` (valid) or `None` (no character), seq left 0.
    pub fn encode(build: Option<&Build>) -> [u8; BUILD_LEN] {
        let mut b = [0u8; BUILD_LEN];
        let Some(x) = build else {
            b[6] = WEAPON_SET_UNKNOWN;
            return b;
        };
        b[4] = 1;
        b[5] = x.profession;
        b[6] = x.weapon_set;
        b[7] = if x.underwater { FLAG_UNDERWATER } else { 0 };
        for (i, s) in x.specializations.iter().enumerate() {
            let o = SPECS_OFF + 8 * i;
            put16(&mut b, o, s.id);
            for (j, t) in s.traits.iter().enumerate() {
                put16(&mut b, o + 2 + 2 * j, *t);
            }
        }
        let k = &x.skills;
        let words = k
            .weapon
            .iter()
            .chain([&k.heal])
            .chain(&k.utilities)
            .chain([&k.elite])
            .chain(&k.profession);
        for (i, w) in words.enumerate() {
            put32(&mut b, SKILLS_OFF + 4 * i, *w);
        }
        let eq = x.equipment();
        b[COUNT_OFF] = eq.len() as u8;
        for (i, e) in eq.iter().enumerate() {
            let o = EQUIP_OFF + EQUIP_LEN * i;
            b[o] = e.slot;
            let words = [e.item, e.stats]
                .into_iter()
                .chain(e.upgrades)
                .chain(e.infusions);
            for (j, w) in words.enumerate() {
                put32(&mut b, o + 4 + 4 * j, w);
            }
        }
        b
    }

    /// The build in a block's body: `None` when it isn't valid (no character).
    pub fn decode(b: &[u8]) -> Option<Build> {
        if b.len() < BUILD_LEN || b[4] != 1 {
            return None;
        }
        let mut x = Build {
            profession: b[5],
            weapon_set: b[6],
            underwater: b[7] & FLAG_UNDERWATER != 0,
            ..Build::default()
        };
        for (i, s) in x.specializations.iter_mut().enumerate() {
            let o = SPECS_OFF + 8 * i;
            s.id = get16(b, o);
            for (j, t) in s.traits.iter_mut().enumerate() {
                *t = get16(b, o + 2 + 2 * j);
            }
        }
        let w = |i: usize| get32(b, SKILLS_OFF + 4 * i);
        x.skills = Skills {
            weapon: [w(0), w(1), w(2), w(3), w(4)],
            heal: w(5),
            utilities: [w(6), w(7), w(8)],
            elite: w(9),
            profession: [w(10), w(11), w(12), w(13), w(14)],
        };
        x.equipment_len = b[COUNT_OFF].min(MAX_EQUIPMENT as u8);
        for i in 0..usize::from(x.equipment_len) {
            let o = EQUIP_OFF + EQUIP_LEN * i;
            let w = |j: usize| get32(b, o + 4 + 4 * j);
            x.equipment[i] = Equip {
                slot: b[o],
                item: w(0),
                stats: w(1),
                upgrades: [w(2), w(3)],
                infusions: [w(4), w(5), w(6)],
            };
        }
        Some(x)
    }
}

/// The block's seq (0 = never written; odd = mid-write).
pub fn seq(shm: &[u8]) -> u32 {
    get32(shm, BUILD_OFF)
}

/// DLL: writes the build (`None` = no character, a loading screen) if it differs from what the
/// block holds, seq odd while writing. True if it wrote.
pub fn write(shm: &mut [u8], build: Option<&Build>) -> bool {
    let body = Build::encode(build);
    let s = seq(shm);
    let block = &mut shm[BUILD_OFF..BUILD_OFF + BUILD_LEN];
    if s != 0 && s & 1 == 0 && block[4..] == body[4..] {
        return false;
    }
    let odd = (s | 1).wrapping_add(if s & 1 == 1 { 2 } else { 0 });
    put32(block, 0, odd);
    fence(Ordering::Release);
    block[4..].copy_from_slice(&body[4..]);
    fence(Ordering::Release);
    // Even and never 0 again once written.
    put32(block, 0, odd.wrapping_add(1).max(2));
    true
}

/// Host: `(seq, build)` as last written, `build` `None` without a character. `None` overall
/// before the first write, mid-write, or when the read tore (try again next tick).
pub fn read(shm: &[u8]) -> Option<(u32, Option<Build>)> {
    let s = seq(shm);
    if s == 0 || s & 1 == 1 {
        return None;
    }
    fence(Ordering::Acquire);
    let b = Build::decode(&shm[BUILD_OFF..BUILD_OFF + BUILD_LEN]);
    fence(Ordering::Acquire);
    (seq(shm) == s).then_some((s, b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DLL_CAPS_OFF, FRAME_OFF};

    fn sample() -> Build {
        let mut b = Build {
            profession: 1,
            specializations: [
                Spec {
                    id: 42,
                    traits: [1, 2, 3],
                },
                Spec {
                    id: 16,
                    traits: [654, 0, 1022],
                },
                Spec {
                    id: 0,
                    traits: [0; 3],
                },
            ],
            skills: Skills {
                weapon: [9137, 9138, 9139, 9140, 9141],
                heal: 9083,
                utilities: [9153, 0, 9093],
                elite: 30273,
                profession: [9112, 9115, 9118, 0, 0],
            },
            weapon_set: WEAPON_SET_B,
            underwater: false,
            ..Build::default()
        };
        assert!(b.push_equipment(Equip {
            slot: slot::HELM,
            item: 48079,
            stats: 1130,
            upgrades: [24836, 0],
            infusions: [49432, 0, 0]
        }));
        assert!(b.push_equipment(Equip {
            slot: slot::RING2,
            item: u32::MAX - 15,
            stats: u32::MAX,
            upgrades: [0; 2],
            infusions: [1, 2, 3]
        }));
        b
    }

    #[test]
    fn fits_between_caps_and_frames() {
        const {
            assert!(DLL_CAPS_OFF + 4 <= BUILD_OFF);
            assert!(BUILD_OFF + BUILD_LEN <= FRAME_OFF);
            assert!(EQUIP_OFF + MAX_EQUIPMENT * EQUIP_LEN == BUILD_LEN);
            assert!(SKILLS_OFF + 15 * 4 == COUNT_OFF);
            assert!(BUILD_OFF.is_multiple_of(8));
        }
    }

    #[test]
    fn round_trips() {
        let b = sample();
        assert_eq!(Build::decode(&Build::encode(Some(&b))), Some(b));
        assert_eq!(Build::decode(&Build::encode(None)), None);
        let mut full = Build::default();
        for i in 0..MAX_EQUIPMENT {
            assert!(full.push_equipment(Equip {
                slot: (i % 20) as u8 + 1,
                item: i as u32 + 1,
                ..Equip::default()
            }));
        }
        assert!(
            !full.push_equipment(Equip::default()),
            "only MAX_EQUIPMENT fit"
        );
        full.underwater = true;
        full.weapon_set = WEAPON_SET_AQUATIC_A;
        assert_eq!(Build::decode(&Build::encode(Some(&full))), Some(full));
    }

    #[test]
    fn a_bad_count_is_clamped() {
        let mut body = Build::encode(Some(&sample()));
        body[COUNT_OFF] = 200;
        assert_eq!(
            Build::decode(&body).unwrap().equipment().len(),
            MAX_EQUIPMENT
        );
    }

    #[test]
    fn seqlock_writes_on_change_only() {
        let mut shm = vec![0u8; FRAME_OFF];
        assert_eq!(read(&shm), None, "an older DLL writes nothing");
        assert!(write(&mut shm, None));
        let s1 = seq(&shm);
        assert_eq!(read(&shm), Some((s1, None)));
        assert!(!write(&mut shm, None), "unchanged: no write");
        assert_eq!(seq(&shm), s1);
        let b = sample();
        assert!(write(&mut shm, Some(&b)));
        let s2 = seq(&shm);
        assert!(s2 > s1 && s2.is_multiple_of(2));
        assert_eq!(read(&shm), Some((s2, Some(b))));
        assert!(!write(&mut shm, Some(&b)));
        // Mid-write: nothing to read.
        shm[BUILD_OFF..BUILD_OFF + 4].copy_from_slice(&(s2 + 1).to_le_bytes());
        assert_eq!(read(&shm), None);
        // A writer that died mid-write: the next write finishes even again.
        assert!(write(&mut shm, Some(&b)));
        assert!(seq(&shm).is_multiple_of(2));
        assert_eq!(read(&shm).unwrap().1, Some(b));
    }

    #[test]
    fn seq_wraps_past_zero() {
        let mut shm = vec![0u8; FRAME_OFF];
        shm[BUILD_OFF..BUILD_OFF + 4].copy_from_slice(&(u32::MAX - 1).to_le_bytes());
        assert!(write(&mut shm, None));
        assert_ne!(seq(&shm), 0);
        assert!(seq(&shm).is_multiple_of(2));
    }

    #[test]
    fn names() {
        assert_eq!(slot::name(slot::HELM), Some("Helm"));
        assert_eq!(slot::name(slot::RELIC), Some("Relic"));
        assert_eq!(slot::name(slot::WEAPON_AQUATIC_B), Some("WeaponAquaticB"));
        assert_eq!(slot::name(0), None);
        assert_eq!(slot::name(21), None);
        assert_eq!(profession_name(1), Some("Guardian"));
        assert_eq!(profession_name(9), Some("Revenant"));
        assert_eq!(profession_name(0), None);
        assert_eq!(profession_name(10), None);
    }
}
