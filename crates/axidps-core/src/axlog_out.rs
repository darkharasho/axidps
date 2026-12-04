//! The `.axlog` written beside each `.zevtc`: the same EVTC bytes, plus a `META` section and the
//! live meter's `VIEW`.

use std::io;
use std::path::{Path, PathBuf};

use axlog_format::{Codec, FormatError, Meta, Section, from_evtc_bytes, write_axlog};

use crate::extension::fight_id_hex;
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

/// Write the `.axlog` for `evtc` (the bytes the `.zevtc` holds) at `path`: `meta`, the EVTC
/// sections and, when there is one, the live meter's `view` as zstd JSON. Written atomically.
pub fn write_axlog_file(
    path: &Path,
    evtc: &[u8],
    meta: Meta,
    view: Option<&LogView>,
) -> io::Result<()> {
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
    let out = write_axlog(&file).map_err(invalid)?;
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
    res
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
        write_axlog_file(&path, &evtc, m.clone(), None).unwrap();
        let read = axlog_format::read_axlog(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(read.meta, m);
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
        write_axlog_file(&path, &evtc, Meta::default(), Some(&view)).unwrap();
        let mut f = std::fs::File::open(&path).unwrap();
        let bytes = axlog_format::read_section_from(&mut f, VIEW_ID)
            .unwrap()
            .unwrap();
        let back: LogView = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(back.summary(), view.summary());
        assert!(!dir.join("v.axlog.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
