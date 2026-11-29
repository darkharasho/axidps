//! The logs core saved this session, newest first, for the live feed's `logs` (plugins with
//! the `logs` permission read them through the overlay).
//!
//! Logs are written on the writer thread, so the list is shared: the write job adds to it and
//! the live feed reads it.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

/// The newest this many are listed.
pub const MAX: usize = 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub path: PathBuf,
    pub size: u64,
    /// When the fight ended (Unix time, s).
    pub end: i64,
    pub duration_ms: u64,
    /// The map id, `0` if not known.
    pub map: u32,
}

#[derive(Debug, Default)]
struct Inner {
    list: VecDeque<Saved>,
    generation: u64,
}

#[derive(Debug, Clone, Default)]
pub struct SavedLogs(Arc<Mutex<Inner>>);

impl SavedLogs {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn add(&self, s: Saved) {
        let mut i = self.lock();
        i.list.push_front(s);
        i.list.truncate(MAX);
        i.generation += 1;
    }

    /// Bumped whenever [`SavedLogs::value`] would differ.
    pub fn generation(&self) -> u64 {
        self.lock().generation
    }

    /// The `logs` list: `{name, path, size, end, duration_ms, map}`, newest first. The page
    /// keeps `path` to itself; plugins get the rest and fetch a log by `name`.
    pub fn value(&self) -> Value {
        let i = self.lock();
        Value::Array(
            i.list
                .iter()
                .map(|s| {
                    let name = s
                        .path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    json!({
                        "name": name,
                        "path": s.path.to_string_lossy(),
                        "size": s.size,
                        "end": s.end,
                        "duration_ms": s.duration_ms,
                        "map": s.map,
                    })
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(n: u32) -> Saved {
        Saved {
            path: PathBuf::from(format!("/logs/WvW (1)/2026112{n}-120000.zevtc")),
            size: 100 + u64::from(n),
            end: 1_700_000_000 + i64::from(n),
            duration_ms: 1000,
            map: 38,
        }
    }

    #[test]
    fn newest_first_capped_and_shared() {
        let logs = SavedLogs::new();
        let writer = logs.clone();
        assert_eq!(logs.value(), json!([]));
        let g = logs.generation();
        writer.add(saved(1));
        writer.add(saved(2));
        assert!(logs.generation() > g);
        let v = logs.value();
        assert_eq!(v[0]["name"], "20261122-120000.zevtc");
        assert_eq!(v[1]["name"], "20261121-120000.zevtc");
        assert_eq!(v[0]["size"], 102);
        assert_eq!(v[0]["map"], 38);
        for n in 0..30 {
            writer.add(saved(n % 10));
        }
        assert_eq!(logs.value().as_array().unwrap().len(), MAX);
    }
}
