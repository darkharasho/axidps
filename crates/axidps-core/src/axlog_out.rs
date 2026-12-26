//! The `.axlog` written beside each `.zevtc`: the same EVTC bytes, plus a `META` section, the
//! live meter's `VIEW`, the squad roster's `SQAD`, and the recorder's target (`TRGT`) and
//! players' stats (`STAT`) over the fight.

use std::io;
use std::path::{Path, PathBuf};

use axilog_api::results::{STORED_DEFAULT_OPTS, results_section};
use axlog_format::squad::{SQAD_ID, SquadRoster, encode_squad};
use axlog_format::stats::{STAT_ID, encode_stats};
use axlog_format::target::{TRGT_ID, encode_targets};
use axlog_format::{Codec, FormatError, Meta, RSLT_ID, Section, add_section, from_evtc_bytes, write_axlog};

use crate::extension::fight_id_hex;
use crate::fight_facts::FightFacts;
use crate::log_view::LogView;
use crate::processor::Fight;
use crate::registry::Registry;
use axidps_protocol::v2::Event;

/// Section id of the live meter's view.
pub const VIEW_ID: [u8; 4] = *b"VIEW";

/// The `.axlog` beside a `.zevtc`: its time, without the `_axidps` the `.zevtc` needs beside
/// other loggers (`20261129-201500_axidps.zevtc` -> `20261129-201500.axlog`; a `_2` stays).
pub fn axlog_path(zevtc: &Path) -> PathBuf {
    let stem = zevtc.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let stem = stem.strip_suffix("_axidps").unwrap_or(stem);
    zevtc.with_file_name(format!("{stem}.axlog"))
}

/// Where axidps keeps the `.axlog` of the `.zevtc` at `zevtc`:
/// - in `Guild Wars 2/axidps/logs/zevtc` or a game mode's `logs/WvW/zevtc`: the `axlog`
///   folder beside it;
/// - in arcdps's folder (`Guild Wars 2/addons/arcdps/arcdps.cbtlogs`, where 1.2.2–1.2.4 saved
///   the `.zevtc`): `Guild Wars 2/axidps/logs`;
/// - else beside the `.zevtc` ([`axlog_path`]).
///
/// Only axidps's names (`_axidps`, `_axidps_<n>`) are moved: an arcdps log has no `.axlog`.
pub fn axlog_home(zevtc: &Path) -> PathBuf {
    use crate::output::{AXLOG_SUBDIR, ZEVTC_SUBDIR, own_log_dir_beside, splits_by_kind};
    let beside = axlog_path(zevtc);
    let ours = zevtc
        .file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.ends_with("_axidps") || s.contains("_axidps_"));
    let Some(parent) = zevtc.parent().filter(|_| ours) else {
        return beside;
    };
    let name = beside.file_name().unwrap_or_default();
    if let Some(own) = parent
        .parent()
        .filter(|own| parent.file_name().is_some_and(|n| n == ZEVTC_SUBDIR) && splits_by_kind(own))
    {
        return own.join(AXLOG_SUBDIR).join(name);
    }
    match own_log_dir_beside(parent) {
        Some(own) => own.join(name),
        None => beside,
    }
}

/// The `.axlog` to read for `zevtc`: [`axlog_home`] when it is there, else the one beside it
/// (logs saved before the `.axlog` moved to axidps's folder).
pub fn find_axlog(zevtc: &Path) -> PathBuf {
    let home = axlog_home(zevtc);
    if home.exists() {
        home
    } else {
        axlog_path(zevtc)
    }
}

/// The `META` of `f`'s `.axlog`; a key whose source is absent is left out. `end_unix_ms` is when
/// the fight ended.
pub fn fight_meta(f: &Fight, reg: &Registry, end_unix_ms: u64, fight_name: Option<String>) -> Meta {
    let pov = f.pov.and_then(|id| reg.agent(id));
    let non_empty = |s: Option<&String>| s.filter(|s| !s.is_empty()).cloned();
    Meta {
        fight_id: Some(fight_id_hex(&f.fight_id)),
        recorder_account: non_empty(pov.map(|a| &a.account)),
        recorder_character: non_empty(pov.map(|a| &a.character)),
        producer: Some(format!(
            "axidps-core {}",
            axidps_protocol::ident::build_version()
        )),
        dll_version: match f.status {
            Some(Event::Status { dll_version, .. }) if dll_version != 0 => {
                Some(axidps_protocol::ident::unpack_version(dll_version))
            }
            _ => None,
        },
        protocol_version: Some(axidps_protocol::v2::PROTOCOL_VERSION),
        map_id: match f.map {
            Some(Event::Map { map_id, .. }) => Some(map_id),
            _ => None,
        },
        map_name: None,
        start_unix_ms: Some(end_unix_ms.saturating_sub(f.end_ms.saturating_sub(f.start_ms))),
        end_unix_ms: Some(end_unix_ms),
        start_reason: Some(f.start_reason.as_str().to_owned()),
        end_reason: f.end_reason.map(|r| r.as_str().to_owned()),
        fight_name,
        dropped_events: Some(f.dropped),
        pov_instid: f.pov.and_then(|id| u16::try_from(id).ok()),
    }
}

fn invalid(e: FormatError) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}

/// Add the `RSLT` section (axilog's parse results, zstd) to `axlog`. `render` makes the section
/// data from the file's bytes and the name it is parsed under. A render that fails or panics
/// leaves `axlog` as it was and returns the reason: results are an optimisation, never a reason
/// to lose a fight.
pub fn add_results(
    axlog: Vec<u8>,
    file_name: &str,
    render: impl FnOnce(&[u8], &str) -> Result<Vec<u8>, String>,
) -> (Vec<u8>, Option<String>) {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let data = match catch_unwind(AssertUnwindSafe(|| render(&axlog, file_name))) {
        Ok(Ok(data)) => data,
        Ok(Err(e)) => return (axlog, Some(e)),
        Err(p) => {
            let what = p
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| p.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".to_owned());
            return (axlog, Some(format!("render panicked: {what}")));
        }
    };
    match add_section(
        &axlog,
        &Section {
            id: RSLT_ID,
            codec: Codec::Zstd,
            data,
        },
    ) {
        Ok(out) => (out, None),
        Err(e) => (axlog, Some(e.to_string())),
    }
}

/// Write the `.axlog` for `evtc` (the bytes the `.zevtc` holds) at `path`: `meta`, the EVTC
/// sections, when there is one the live meter's `view` as zstd JSON, when there was a squad its
/// roster as `SQAD`, `facts`' targets as `TRGT` and stats as `STAT` (each when it has rows), and
/// `RSLT`, axilog's parse results stamped with the file's name. Written atomically.
/// `Ok(Some(reason))` means it was saved without `RSLT`.
pub fn write_axlog_file(
    path: &Path,
    evtc: &[u8],
    meta: Meta,
    view: Option<&LogView>,
    squad: Option<&SquadRoster>,
    facts: &FightFacts,
) -> io::Result<Option<String>> {
    use std::io::Write;
    let mut file = from_evtc_bytes(evtc, meta).map_err(invalid)?;
    if let Some(v) = view {
        let data = serde_json::to_vec(v).map_err(io::Error::other)?;
        file.extra.push(Section {
            id: VIEW_ID,
            codec: Codec::Zstd,
            data,
        });
    }
    // Before `RSLT` (added below), so the stored results include the `squad`, `pov_targets`
    // and `stats` blocks.
    if let Some(r) = squad {
        file.extra.push(Section {
            id: SQAD_ID,
            codec: Codec::Zstd,
            data: encode_squad(r).map_err(invalid)?,
        });
    }
    if !facts.targets.is_empty() {
        file.extra.push(Section {
            id: TRGT_ID,
            codec: Codec::Zstd,
            data: encode_targets(&facts.targets).map_err(invalid)?,
        });
    }
    if !facts.stats.is_empty() {
        file.extra.push(Section {
            id: STAT_ID,
            codec: Codec::Zstd,
            data: encode_stats(&facts.stats).map_err(invalid)?,
        });
    }
    let out = write_axlog(&file).map_err(invalid)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (out, no_results) = add_results(out, &name, |b, n| {
        results_section(b, &STORED_DEFAULT_OPTS, n).map_err(|e| e.to_string())
    });
    let tmp = path.with_extension("axlog.tmp");
    let res = std::fs::File::create(&tmp)
        .and_then(|mut f| {
            f.write_all(&out)?;
            f.sync_all()
        })
        .and_then(|()| std::fs::rename(&tmp, path));
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res.map(|()| no_results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assemble::tests::{fight, world};
    use crate::processor::{EndReason, StartReason};

    #[test]
    fn paths_pair_by_the_same_stem_rule() {
        let p = |s: &str| axlog_path(Path::new(s));
        assert_eq!(
            p("d/20261118-200601_axidps.zevtc"),
            Path::new("d/20261118-200601.axlog")
        );
        assert_eq!(
            p("d/20261118-200601_axidps_2.zevtc"),
            Path::new("d/20261118-200601_axidps_2.axlog")
        );
    }

    #[test]
    fn meta_from_fight() {
        let mut f = fight(vec![]);
        f.fight_id = [0xab; 16];
        f.dropped = 3;
        f.start_reason = StartReason::Combat;
        f.end_reason = Some(EndReason::SquadLeftCombat);
        let end = 1_700_000_100_000;
        let m = fight_meta(&f, &world(), end, Some("EBG".into()));
        assert_eq!(
            m,
            Meta {
                fight_id: Some("ab".repeat(16)),
                recorder_account: Some("test.1234".into()),
                recorder_character: Some("Test Char".into()),
                producer: Some(format!(
                    "axidps-core {}",
                    axidps_protocol::ident::build_version()
                )),
                dll_version: Some("0.0.0-rc.12".into()),
                protocol_version: Some(axidps_protocol::v2::PROTOCOL_VERSION),
                map_id: Some(38),
                map_name: None,
                start_unix_ms: Some(end - 4000),
                end_unix_ms: Some(end),
                start_reason: Some(f.start_reason.as_str().into()),
                end_reason: Some(EndReason::SquadLeftCombat.as_str().into()),
                fight_name: Some("EBG".into()),
                dropped_events: Some(3),
                pov_instid: Some(1),
            }
        );

        // Nothing known about the recorder, the DLL or the map: those keys are left out.
        f.pov = None;
        f.status = None;
        f.map = None;
        f.end_reason = None;
        let m = fight_meta(&f, &world(), end, None);
        assert_eq!(
            m,
            Meta {
                fight_id: Some("ab".repeat(16)),
                producer: m.producer.clone(),
                protocol_version: Some(axidps_protocol::v2::PROTOCOL_VERSION),
                start_unix_ms: Some(end - 4000),
                end_unix_ms: Some(end),
                start_reason: Some(f.start_reason.as_str().into()),
                dropped_events: Some(3),
                ..Meta::default()
            }
        );
        let dir = std::env::temp_dir().join(format!("axidps-axlog-out-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.axlog");
        let evtc = axidps_evtc::encode(&crate::assemble::build_log(&f, &world()));
        write_axlog_file(&path, &evtc, m.clone(), None, None, &Default::default()).unwrap();
        let read = axlog_format::read_axlog(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(read.meta, m);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The `0x102` AXID row's fight id in an EVTC, as hex.
    fn zevtc_fight_id(evtc: &[u8]) -> Vec<String> {
        use axidps_evtc::{AGENT_SIZE, EVENT_SIZE, HEADER_SIZE, SKILL_SIZE};
        let u32_at = |o: usize| u32::from_le_bytes(evtc[o..o + 4].try_into().unwrap()) as usize;
        let agents = u32_at(HEADER_SIZE);
        let skills_at = HEADER_SIZE + 4 + agents * AGENT_SIZE;
        let events_at = skills_at + 4 + u32_at(skills_at) * SKILL_SIZE;
        evtc[events_at..]
            .chunks_exact(EVENT_SIZE)
            .filter(|e| {
                e[56] == 40
                    && u32::from_le_bytes(e[60..64].try_into().unwrap()) == crate::extension::SIG
                    && u32::from_le_bytes(e[36..40].try_into().unwrap())
                        == crate::extension::ROW_FIGHT_ID
            })
            .map(|e| {
                let mut id = [0u8; 16];
                id[..8].copy_from_slice(&e[8..16]);
                id[8..].copy_from_slice(&e[16..24]);
                fight_id_hex(&id)
            })
            .collect()
    }

    #[test]
    fn a_written_fight_has_the_same_id_in_both_files() {
        let mut f = fight(vec![]);
        f.fight_id = [
            0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54,
            0x32, 0x10,
        ];
        let end_ms = 1_795_032_361_000;
        let meta = fight_meta(&f, &world(), end_ms, None);
        let log = crate::assemble::build_log(&f, &world());
        let dir = std::env::temp_dir().join(format!("axidps-axlog-id-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let to_local = |s: i64| chrono::DateTime::from_timestamp(s, 0).unwrap().naive_utc();
        let zevtc = crate::output::write_fight(
            &dir,
            &log,
            (end_ms / 1000) as i64,
            to_local,
            meta,
            None,
            None,
            &Default::default(),
            |_, e| panic!("{e}"),
        )
        .unwrap();

        let axlog = axlog_format::read_axlog(&std::fs::read(axlog_path(&zevtc)).unwrap()).unwrap();
        let in_meta = axlog.meta.fight_id.expect("META has the fight id");
        let evtc = axidps_evtc::unzevtc(&std::fs::read(&zevtc).unwrap()).unwrap();
        assert_eq!(zevtc_fight_id(&evtc), vec![in_meta.clone()]);
        assert_eq!(in_meta, "0123456789abcdeffedcba9876543210");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn view_round_trips() {
        let view = LogView::from_bytes(&axidps_evtc::encode(&crate::assemble::build_log(
            &fight(vec![]),
            &world(),
        )))
        .unwrap();
        let dir = std::env::temp_dir().join(format!("axidps-axlog-view-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("v.axlog");
        let evtc = axidps_evtc::encode(&crate::assemble::build_log(&fight(vec![]), &world()));
        write_axlog_file(
            &path,
            &evtc,
            Meta::default(),
            Some(&view),
            None,
            &Default::default(),
        )
        .unwrap();
        let mut f = std::fs::File::open(&path).unwrap();
        let bytes = axlog_format::read_section_from(&mut f, VIEW_ID)
            .unwrap()
            .unwrap();
        let back: LogView = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(back.summary(), view.summary());
        assert!(!dir.join("v.axlog.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn base_axlog() -> Vec<u8> {
        let evtc = axidps_evtc::encode(&crate::assemble::build_log(&fight(vec![]), &world()));
        write_axlog(&from_evtc_bytes(&evtc, Meta::default()).unwrap()).unwrap()
    }

    #[test]
    fn the_axlog_carries_results_equal_to_a_fresh_parse() {
        use axilog_api::results::{ServeRequest, Stored, stored_hit};
        use axilog_api::{Outputs, json_bytes, render};
        let dir = std::env::temp_dir().join(format!("axidps-axlog-rslt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.axlog");
        let f = fight(vec![(2000, crate::assemble::tests::strike(1, 2, 10))]);
        let evtc = axidps_evtc::encode(&crate::assemble::build_log(&f, &world()));
        let reason = write_axlog_file(
            &path,
            &evtc,
            Meta::default(),
            None,
            None,
            &Default::default(),
        )
        .unwrap();
        assert_eq!(reason, None);
        let bytes = std::fs::read(&path).unwrap();
        let both = Outputs { native: true, ei: true };
        let hit = stored_hit(
            &bytes,
            &ServeRequest { opts: STORED_DEFAULT_OPTS, outputs: both, blocks: None, raw: true },
            Some("x.axlog"),
        )
        .expect("stored results serve");
        let fresh = render(&bytes, &STORED_DEFAULT_OPTS, both, Some("x.axlog")).unwrap();
        let raw = |s: Option<Stored>| match s {
            Some(Stored::Raw(b)) => b,
            _ => panic!("expected raw bytes"),
        };
        assert_eq!(raw(hit.native), json_bytes(&fresh.native.unwrap()).unwrap());
        assert_eq!(raw(hit.ei), json_bytes(&fresh.ei.unwrap()).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `SQAD` decodes to the roster written, sits before `RSLT` (so the stored results carry
    /// the `squad` block), and the core sections still match the `.zevtc`'s EVTC.
    #[test]
    fn the_axlog_carries_the_squad_roster() {
        use axilog_api::results::{ServeRequest, Stored, stored_hit};
        use axilog_api::{Outputs, json_bytes, render};
        use axidps_protocol::v2::Event;
        use axlog_format::squad::{SQAD_ID, decode_squad};
        let dir = std::env::temp_dir().join(format!("axidps-axlog-sqad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("s.axlog");
        let reg = world();
        let mut f = fight(vec![
            (2000, crate::assemble::tests::strike(1, 2, 10)),
            (2500, Event::SquadMember { id: 1, role: 5, ready: false }),
            (3000, Event::ReadyCheck { active: true }),
        ]);
        f.start_snapshot = reg.live_agents().cloned().collect();
        let roster = crate::squad_roster::squad_roster(&f, &reg).expect("a squad");
        let evtc = axidps_evtc::encode(&crate::assemble::build_log(&f, &reg));
        let reason = write_axlog_file(
            &path,
            &evtc,
            Meta::default(),
            None,
            Some(&roster),
            &Default::default(),
        )
        .unwrap();
        assert_eq!(reason, None);
        let bytes = std::fs::read(&path).unwrap();
        let file = axlog_format::read_axlog(&bytes).unwrap();
        assert_eq!(axlog_format::to_evtc_bytes(&file), evtc);
        let ids: Vec<_> = file.extra.iter().map(|s| s.id).collect();
        assert_eq!(ids, vec![SQAD_ID, RSLT_ID]);
        assert_eq!(decode_squad(&file.extra[0].data).unwrap(), roster);

        let native = Outputs { native: true, ei: false };
        let hit = stored_hit(
            &bytes,
            &ServeRequest { opts: STORED_DEFAULT_OPTS, outputs: native, blocks: None, raw: true },
            Some("s.axlog"),
        )
        .expect("stored results serve");
        let Some(Stored::Raw(stored)) = hit.native else { panic!("expected raw bytes") };
        let fresh = render(&bytes, &STORED_DEFAULT_OPTS, native, Some("s.axlog")).unwrap();
        assert_eq!(stored, json_bytes(&fresh.native.unwrap()).unwrap());
        let json: serde_json::Value = serde_json::from_slice(&stored).unwrap();
        let squad = &json["squad"];
        assert_eq!(squad["members"][0]["account"], "test.1234");
        assert_eq!(squad["members"][0]["roles"][0]["role"], "commander");
        assert_eq!(squad["ready_checks"].as_array().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Review focus 5: `TRGT` and `STAT` decode to the rows built, sit after `SQAD` and before
    /// `RSLT` (so the stored results carry `pov_targets` and `stats`), the stored results equal
    /// a fresh parse, and the core sections still match the `.zevtc`'s EVTC.
    #[test]
    fn the_axlog_carries_targets_and_stats() {
        use axilog_api::results::{ServeRequest, Stored, stored_hit};
        use axilog_api::{Outputs, json_bytes, render};
        use axidps_protocol::v2::Event;
        use axlog_format::squad::SQAD_ID;
        use axlog_format::stats::{STAT_ID, decode_stats};
        use axlog_format::target::{TRGT_ID, decode_targets};
        let dir = std::env::temp_dir().join(format!("axidps-axlog-trgt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.axlog");
        let reg = world();
        let mut power = [0i16; 12];
        power[1] = 1000;
        let mut f = fight(vec![
            (2000, crate::assemble::tests::strike(1, 2, 10)),
            (2500, Event::SquadMember { id: 1, role: 5, ready: false }),
            (3000, Event::Target { id: 2 }),
            (3500, Event::CoreStats { id: 1, level: 80, attrs: power }),
            (4000, Event::Target { id: 0 }),
        ]);
        f.start_snapshot = reg.live_agents().cloned().collect();
        let roster = crate::squad_roster::squad_roster(&f, &reg).expect("a squad");
        let log = crate::assemble::build_log(&f, &reg);
        let facts = crate::fight_facts::FightFacts::new(&f, &reg, &log);
        assert_eq!((facts.targets.len(), facts.stats.len()), (2, 1));
        let evtc = axidps_evtc::encode(&log);
        let reason =
            write_axlog_file(&path, &evtc, Meta::default(), None, Some(&roster), &facts).unwrap();
        assert_eq!(reason, None);
        let bytes = std::fs::read(&path).unwrap();
        let file = axlog_format::read_axlog(&bytes).unwrap();
        assert_eq!(axlog_format::to_evtc_bytes(&file), evtc);
        let ids: Vec<_> = file.extra.iter().map(|s| s.id).collect();
        assert_eq!(ids, vec![SQAD_ID, TRGT_ID, STAT_ID, RSLT_ID]);
        assert_eq!(decode_targets(&file.extra[1].data).unwrap(), facts.targets);
        assert_eq!(decode_stats(&file.extra[2].data).unwrap(), facts.stats);

        let native = Outputs { native: true, ei: false };
        let hit = stored_hit(
            &bytes,
            &ServeRequest { opts: STORED_DEFAULT_OPTS, outputs: native, blocks: None, raw: true },
            Some("t.axlog"),
        )
        .expect("stored results serve");
        let Some(Stored::Raw(stored)) = hit.native else { panic!("expected raw bytes") };
        let fresh = render(&bytes, &STORED_DEFAULT_OPTS, native, Some("t.axlog")).unwrap();
        assert_eq!(stored, json_bytes(&fresh.native.unwrap()).unwrap());
        let json: serde_json::Value = serde_json::from_slice(&stored).unwrap();
        let targets = json["pov_targets"].as_array().expect("pov_targets");
        assert_eq!(targets.len(), 1);
        assert!(targets[0]["entity"].is_u64());
        let stats = json["stats"].as_array().expect("stats");
        assert_eq!(stats.len(), 1);
        assert_eq!(stats[0]["kind"], "core");
        assert_eq!(stats[0]["level"], 80);
        assert_eq!(stats[0]["attributes"][1], 1000);
        assert!(stats[0]["entity"].is_u64());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// With no target and no stats, neither section is written (nor its block reported).
    #[test]
    fn no_targets_or_stats_write_no_sections() {
        let dir = std::env::temp_dir().join(format!("axidps-axlog-none-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("n.axlog");
        let f = fight(vec![(2000, crate::assemble::tests::strike(1, 2, 10))]);
        let log = crate::assemble::build_log(&f, &world());
        let facts = crate::fight_facts::FightFacts::new(&f, &world(), &log);
        assert_eq!(facts, Default::default());
        let evtc = axidps_evtc::encode(&log);
        write_axlog_file(&path, &evtc, Meta::default(), None, None, &facts).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let file = axlog_format::read_axlog(&bytes).unwrap();
        let ids: Vec<_> = file.extra.iter().map(|s| s.id).collect();
        assert_eq!(ids, vec![RSLT_ID]);
        let native = axilog_api::Outputs { native: true, ei: false };
        let fresh = axilog_api::render(&bytes, &STORED_DEFAULT_OPTS, native, None).unwrap();
        let json: serde_json::Value =
            serde_json::from_slice(&axilog_api::json_bytes(&fresh.native.unwrap()).unwrap())
                .unwrap();
        assert!(json.get("pov_targets").is_none() && json.get("stats").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn render_error_keeps_the_axlog_without_results() {
        let base = base_axlog();
        let (out, reason) = add_results(base.clone(), "x.axlog", |_, _| Err("boom".into()));
        assert_eq!(out, base);
        assert!(reason.unwrap().contains("boom"));
    }

    #[test]
    fn render_panic_keeps_the_axlog_without_results() {
        let base = base_axlog();
        let (out, reason) = add_results(base.clone(), "x.axlog", |_, _| panic!("kaboom"));
        assert_eq!(out, base);
        assert!(reason.is_some());
    }
}
