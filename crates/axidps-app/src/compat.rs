//! The in-game interfaces a build's DLL and app must agree on: the overlay's shared files and the
//! event ring. Each release carries them as `compat.json` (listed in `SHA256SUMS`), so the updater
//! can tell whether a new app works with the DLL the running game has loaded. Only then is
//! **Update now** offered while the game runs; the DLL itself changes at the next game start.
//!
//! `compat.json`: `{"format": 1, "interfaces": {"<name>": <number>, ...}}`, made by
//! `axidps --compat` from the constants this build was compiled with. Two records match only when
//! their formats are both [`FORMAT`] and their interface maps are equal: a name missing on either
//! side counts as a change. Bump a file's `VERSION` whenever a change to it would break the other
//! side; adding a field older readers leave at zero is not such a change.

use std::collections::BTreeMap;

use axidps_overlay_shm as shm;
use axidps_protocol::v2;
use serde::{Deserialize, Serialize};

/// The release asset holding the record.
pub const ASSET: &str = "compat.json";
/// The record's own format.
pub const FORMAT: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub format: u32,
    pub interfaces: BTreeMap<String, u64>,
}

/// This build's record.
pub fn current() -> Record {
    let n = |v: usize| v as u64;
    let interfaces = [
        ("overlay", u64::from(shm::VERSION)),
        ("overlay_max_w", u64::from(shm::MAX_W)),
        ("overlay_max_h", u64::from(shm::MAX_H)),
        ("overlay_len", n(shm::FILE_LEN)),
        ("atlas", u64::from(shm::atlas::VERSION)),
        ("atlas_size", n(shm::atlas::SIZE)),
        ("atlas_len", n(shm::atlas::FILE_LEN)),
        ("layers", u64::from(shm::layers::VERSION)),
        ("layers_len", n(shm::layers::FILE_LEN)),
        ("cursors", u64::from(shm::cursors::VERSION)),
        ("cursors_len", n(shm::cursors::FILE_LEN)),
        ("outline", u64::from(shm::outline::VERSION)),
        ("outline_len", n(shm::outline::FILE_LEN)),
        ("texstyle", u64::from(shm::texstyle::VERSION)),
        ("texstyle_len", n(shm::texstyle::FILE_LEN)),
        ("world", u64::from(shm::world::VERSION)),
        ("world_len", n(shm::world::FILE_LEN)),
        ("ring", u64::from(v2::PROTOCOL_VERSION)),
        ("ring_header", n(v2::HEADER_SIZE)),
        ("ring_slot", n(v2::SLOT_SIZE)),
        ("ring_slots", n(v2::SLOT_COUNT)),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    Record {
        format: FORMAT,
        interfaces,
    }
}

/// Whether `text` (a release's `compat.json`) describes the same interfaces as `ours`. Anything
/// that does not parse, or another format, does not match.
pub fn matches(text: &[u8], ours: &Record) -> bool {
    serde_json::from_slice::<Record>(text).is_ok_and(|r| r.format == FORMAT && r == *ours)
}

/// `--compat`: prints this build's record, as the release workflow uploads it.
pub fn print() -> std::process::ExitCode {
    match serde_json::to_string_pretty(&current()) {
        Ok(text) => {
            println!("{text}");
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("axidps: cannot write the compat record: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_record_round_trips_and_matches() {
        let ours = current();
        let text = serde_json::to_vec(&ours).unwrap();
        assert!(matches(&text, &ours));
        assert_eq!(ours.interfaces["overlay"], u64::from(shm::VERSION));
        assert_eq!(ours.interfaces["ring"], 2);
    }

    #[test]
    fn any_difference_does_not_match() {
        let ours = current();
        let changed = |f: &dyn Fn(&mut Record)| {
            let mut r = ours.clone();
            f(&mut r);
            matches(&serde_json::to_vec(&r).unwrap(), &ours)
        };
        assert!(!changed(&|r| *r.interfaces.get_mut("overlay").unwrap() += 1));
        assert!(!changed(&|r| *r
            .interfaces
            .get_mut("overlay_max_w")
            .unwrap() = 4096));
        assert!(!changed(&|r| *r.interfaces.get_mut("ring").unwrap() = 3));
        assert!(!changed(&|r| {
            r.interfaces.remove("atlas");
        }));
        assert!(!changed(&|r| {
            r.interfaces.insert("new_file".into(), 1);
        }));
        assert!(!changed(&|r| r.format = 2));
    }

    #[test]
    fn garbage_does_not_match() {
        let ours = current();
        for bad in [&b""[..], b"null", b"{}", b"{\"format\":1}", b"not json"] {
            assert!(!matches(bad, &ours));
        }
    }
}
