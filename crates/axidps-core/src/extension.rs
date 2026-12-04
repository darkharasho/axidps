//! The axidps extension block: rows tagged `is_statechange = 40` with signature `"AXID"`.

use axidps_evtc::Event as EvtcEvent;
use axidps_protocol::v2::PROTOCOL_VERSION;

/// `"AXID"` little-endian.
pub const SIG: u32 = 0x4449_5841; // public-check:ok
/// 2: the versions row's DLL version is `axidps_protocol::ident::pack_version` of the DLL's build
/// version (release candidates apart). Revision 1 packed `major << 16 | minor << 8 | patch` of a
/// crate version that never changed (0.1.0). 3: adds the fight-id row (`ROW_FIGHT_ID`), pairing
/// the log with its `.axlog`.
pub const REVISION: u64 = 3;
/// Ring events dropped during the fight.
pub const ROW_DROPS: u32 = 0x100;
/// `src_agent` = DLL version (see [`REVISION`]), `dst_agent` = protocol version.
pub const ROW_VERSIONS: u32 = 0x101;
/// `src_agent` = bytes 0..8 and `dst_agent` = bytes 8..16 of the fight id, little-endian.
pub const ROW_FIGHT_ID: u32 = 0x102;
/// Group rows written: core, buffs, casts, condition, positions, markers, effects, heal, objectives.
pub const GROUPS: usize = 9;

const STATECHANGE_EXTENSION: u8 = 40;

/// The rows that follow LOG_START (registration, 9 group rows, versions, fight id), and the drops row
/// that goes just before LOG_END. `dropped` saturates into the row's `value`.
pub fn rows(
    start_ms: u64,
    end_ms: u64,
    group_state: [u8; 16],
    dropped: u64,
    dll_version: u32,
    fight_id: [u8; 16],
) -> (Vec<EvtcEvent>, EvtcEvent) {
    let row = |time: u64| EvtcEvent {
        time,
        is_statechange: STATECHANGE_EXTENSION,
        ..Default::default()
    };
    let mut out = Vec::with_capacity(GROUPS + 3);
    out.push(EvtcEvent {
        src_agent: u64::from(SIG) | (REVISION << 32),
        pad: 0,
        ..row(start_ms)
    });
    for (i, state) in group_state.iter().take(GROUPS).enumerate() {
        out.push(EvtcEvent {
            pad: SIG,
            skillid: i as u32,
            value: i32::from(*state),
            ..row(start_ms)
        });
    }
    out.push(EvtcEvent {
        pad: SIG,
        skillid: ROW_VERSIONS,
        src_agent: u64::from(dll_version),
        dst_agent: u64::from(PROTOCOL_VERSION),
        ..row(start_ms)
    });
    let half = |i: usize| u64::from_le_bytes(fight_id[i..i + 8].try_into().unwrap_or([0; 8]));
    out.push(EvtcEvent {
        pad: SIG,
        skillid: ROW_FIGHT_ID,
        src_agent: half(0),
        dst_agent: half(8),
        ..row(start_ms)
    });
    let drops = EvtcEvent {
        pad: SIG,
        skillid: ROW_DROPS,
        value: i32::try_from(dropped).unwrap_or(i32::MAX),
        ..row(end_ms)
    };
    (out, drops)
}

/// The arcdps_healing_stats addon's signature (Krappa322), as its rows carry it.
pub const HEALING_SIG: u32 = 0x9c9b_3c99; // public-check:ok
/// Its EVTC revision; Elite Insights reads revisions 1 and 2.
pub const HEALING_REVISION: u64 = 2;
/// `is_statechange` of the addon's combat rows (extension event `e10`, EXTENSION_COMBAT).
pub const STATECHANGE_EXTENSION_COMBAT: u8 = 49;
/// The version string axidps writes in the registration row. The addon writes its own version
/// (`2.20rc1` in the owner's logs); readers only display it.
pub const HEALING_VERSION: &[u8] = b"axidps";

/// Healing-extension flags in `is_offcycle` (the addon's `HealingEventFlags`): the target was
/// downed (buff heals only), the target sent the row, the source sent the row.
pub const HEAL_TARGET_DOWNED: u8 = 1 << 5;
pub const HEAL_FROM_DST: u8 = 1 << 6;
pub const HEAL_FROM_SRC: u8 = 1 << 7;

/// The fight id as 32 lowercase hex characters, bytes in order (`META.fight_id`).
pub fn fight_id_hex(id: &[u8; 16]) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

/// The healing extension's registration row, as the addon writes it with extension event `e9` at squad
/// combat start: `is_statechange` 40, `pad` 0, `src_agent` = signature | revision << 32 |
/// version length << 56, `dst_agent` = the version string's bytes.
pub fn healing_registration(time: u64) -> EvtcEvent {
    let mut version = [0u8; 8];
    version[..HEALING_VERSION.len()].copy_from_slice(HEALING_VERSION);
    EvtcEvent {
        time,
        is_statechange: STATECHANGE_EXTENSION,
        src_agent: u64::from(HEALING_SIG)
            | (HEALING_REVISION << 32)
            | ((HEALING_VERSION.len() as u64) << 56),
        dst_agent: u64::from_le_bytes(version),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fight_id_row_follows_versions_row() {
        let id: [u8; 16] = std::array::from_fn(|i| i as u8 + 1);
        let (rows, _) = rows(10, 20, [0; 16], 0, 0, id);
        assert_eq!(rows[0].src_agent >> 32, 3);
        let v = rows.iter().position(|e| e.skillid == ROW_VERSIONS).unwrap();
        let r = &rows[v + 1];
        assert_eq!(r.skillid, 0x102);
        assert_eq!(r.pad, SIG);
        assert_eq!(r.src_agent, u64::from_le_bytes(id[..8].try_into().unwrap()));
        assert_eq!(r.dst_agent, u64::from_le_bytes(id[8..].try_into().unwrap()));
        assert_eq!(r.time, 10);
    }

    #[test]
    fn fight_id_hex_is_lowercase_byte_order() {
        let mut id = [0u8; 16];
        id[0] = 0xAB;
        id[15] = 0x01;
        let s = fight_id_hex(&id);
        assert_eq!(s.len(), 32);
        assert!(s.starts_with("ab00") && s.ends_with("01"));
    }
}
