//! My themes: the player's own theme files in `<config>/my-themes/<id>.json`, kept for the hub's
//! theme editor. A file that fails the theme check is still listed (with its problems) so the
//! player can fix it; only a file that can't be one of ours (too big, not an object, bad id, id
//! different from the file name) is skipped.

use axidps_plugins::theme::{MAX_THEME_BYTES, check_theme};
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The folder of the player's own themes.
pub fn dir(config: &Path) -> PathBuf {
    config.join("my-themes")
}

/// `[a-z0-9-]{1,32}`.
fn id_ok(id: &str) -> bool {
    (1..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The theme's id, if `file` is an object with a good id.
fn good_id(file: &Value) -> Result<&str, String> {
    let o = file.as_object().ok_or("not a JSON object")?;
    let id = o.get("id").and_then(Value::as_str).ok_or("no id")?;
    if id_ok(id) { Ok(id) } else { Err("bad id".into()) }
}

/// Every good file as `{"file", "problems"}`, sorted by label then id, and one log line per
/// skipped file.
pub fn list(dir: &Path) -> (Vec<Value>, Vec<String>) {
    let mut found: Vec<(String, String, Value)> = Vec::new();
    let mut log = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return (Vec::new(), log) };
    let mut paths: Vec<PathBuf> = rd
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    for p in paths {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let name = axidps_plugins::logline::clean(&name);
        let mut bytes = Vec::new();
        let read = std::fs::File::open(&p)
            .and_then(|f| f.take(MAX_THEME_BYTES as u64 + 1).read_to_end(&mut bytes));
        if let Err(e) = read {
            log.push(format!("my theme {name}: cannot read ({e})"));
            continue;
        }
        if bytes.len() > MAX_THEME_BYTES {
            log.push(format!("my theme {name}: skipped, bigger than {MAX_THEME_BYTES} bytes"));
            continue;
        }
        let Ok(file) = serde_json::from_slice::<Value>(&bytes) else {
            log.push(format!("my theme {name}: skipped, not valid JSON"));
            continue;
        };
        let id = match good_id(&file) {
            Ok(id) => id.to_string(),
            Err(why) => {
                log.push(format!("my theme {name}: skipped, {why}"));
                continue;
            }
        };
        if p.file_stem().and_then(|s| s.to_str()) != Some(id.as_str()) {
            log.push(format!("my theme {name}: skipped, id is not the file name"));
            continue;
        }
        let problems = match check_theme(&bytes, &[]) {
            Ok(_) => Vec::new(),
            Err(v) => v,
        };
        let label = file.get("label").and_then(Value::as_str).unwrap_or_default().to_lowercase();
        found.push((label, id, serde_json::json!({"file": file, "problems": problems})));
    }
    found.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    (found.into_iter().map(|f| f.2).collect(), log)
}

/// The pretty text (2-space indent) a theme file is written as, or why it can't be saved: the id
/// and size rules of [`save`].
pub fn file_text(file: &Value) -> Result<String, String> {
    good_id(file).map_err(|e| format!("cannot save: {e}"))?;
    let text = serde_json::to_string_pretty(file).map_err(|e| e.to_string())?;
    if text.len() > MAX_THEME_BYTES {
        return Err(format!("cannot save: bigger than {MAX_THEME_BYTES} bytes"));
    }
    Ok(text)
}

/// The lines of `log` not printed yet. `seen` is then cut down to the lines still in `log`, so a
/// file that is fixed and breaks again logs again.
pub fn new_lines(seen: &mut std::collections::HashSet<String>, log: Vec<String>) -> Vec<String> {
    let fresh: Vec<String> = log.iter().filter(|l| !seen.contains(*l)).cloned().collect();
    *seen = log.into_iter().collect();
    fresh
}

/// Write `<id>.json` (pretty, 2-space indent) through a temporary file and a rename.
pub fn save(dir: &Path, file: &Value) -> Result<(), String> {
    let text = file_text(file)?;
    let id = good_id(file)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot save: {e}"))?;
    let tmp = dir.join(format!("{id}.tmp"));
    let to = dir.join(format!("{id}.json"));
    std::fs::write(&tmp, text).map_err(|e| format!("cannot save: {e}"))?;
    std::fs::rename(&tmp, &to).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("cannot save: {e}")
    })
}

/// The page call for a My theme that couldn't be written (`file` as the page sent it).
pub fn save_failed_call(file: &Value, error: &str) -> String {
    let id = file.get("id").and_then(Value::as_str).unwrap_or_default();
    format!(
        "window.axidps && window.axidps.myThemeSaveFailed && window.axidps.myThemeSaveFailed({}, {})",
        Value::from(id),
        Value::from(axidps_plugins::logline::clean(error))
    )
}

/// How Save file… ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileSaved {
    Ok,
    Cancelled,
    /// Plain words for the player.
    Error(&'static str),
}

/// Plain words for why [`file_text`] refused a file.
pub fn file_text_words(error: &str) -> &'static str {
    if error.contains("bigger") { "That theme is too big to save." } else { "AxiDPS couldn't save that theme." }
}

/// The words for a file the dialog picked but couldn't be written.
pub const WRITE_FAILED: &str = "AxiDPS couldn't write that file.";

/// The page call that answers Save file….
pub fn file_saved_call(r: FileSaved) -> String {
    let arg = match r {
        FileSaved::Ok => serde_json::json!({"ok": true}),
        FileSaved::Cancelled => serde_json::json!({"cancelled": true}),
        FileSaved::Error(e) => serde_json::json!({"error": e}),
    };
    format!("window.axidps && window.axidps.themeFileSaved && window.axidps.themeFileSaved({arg})")
}

/// Delete `<id>.json`.
pub fn remove(dir: &Path, id: &str) -> Result<(), String> {
    if !id_ok(id) {
        return Err("cannot remove: bad id".into());
    }
    std::fs::remove_file(dir.join(format!("{id}.json"))).map_err(|e| format!("cannot remove: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn midnight(id: &str, label: &str) -> Value {
        json!({"format": 1, "id": id, "label": label,
          "colours": {"bg": "#12151b", "bar": "#12151b", "raise": "#1a1e26", "raise-hi": "#222833",
            "btn": "#232a35", "btn-hi": "#2e3746", "line": "#242a34", "line-hi": "#343c49",
            "text": "#e8eaee", "title": "#f2f4f7", "dim": "#8d96a5", "faint": "#646d7a",
            "accent": "#7aa2f7", "accent-hi": "#a9c1ff", "accent-line": "#34456a",
            "accent-soft": "rgba(122,162,247,.13)", "good": "#9ece6a", "bad": "#f7768e", "tip": "#0b0d11"},
          "font": "IBM Plex Sans", "size": 12, "corners": 10, "controlCorners": 6, "border": 1,
          "rowHeight": 21, "titleHeight": 32, "titleBar": "flat", "rows": "fill",
          "look": {"opacity": 0.94, "blur": 1}})
    }

    #[test]
    fn list_keeps_failing_contrast() {
        let d = tempfile::tempdir().unwrap();
        let mut t = midnight("flat", "Flat");
        t["colours"]["text"] = t["colours"]["bg"].clone();
        save(d.path(), &t).unwrap();
        save(d.path(), &midnight("fine", "Fine")).unwrap();
        let (l, log) = list(d.path());
        assert!(log.is_empty(), "{log:?}");
        assert_eq!(l.len(), 2);
        let flat = l.iter().find(|v| v["file"]["id"] == "flat").unwrap();
        assert!(!flat["problems"].as_array().unwrap().is_empty());
        let fine = l.iter().find(|v| v["file"]["id"] == "fine").unwrap();
        assert!(fine["problems"].as_array().unwrap().is_empty(), "{fine}");
    }

    #[test]
    fn list_skips_bad() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("junk.json"), "{nope").unwrap();
        std::fs::write(d.path().join("big.json"), " ".repeat(9 * 1024)).unwrap();
        let wrong = serde_json::to_string(&midnight("other", "Other")).unwrap();
        std::fs::write(d.path().join("mismatch.json"), wrong).unwrap();
        save(d.path(), &midnight("good", "Good")).unwrap();
        let (l, log) = list(d.path());
        assert_eq!(l.len(), 1);
        assert_eq!(l[0]["file"]["id"], "good");
        assert_eq!(log.len(), 3, "{log:?}");
    }

    #[test]
    fn save_then_list() {
        let d = tempfile::tempdir().unwrap();
        let sub = dir(d.path());
        save(&sub, &midnight("zed", "Zed")).unwrap();
        save(&sub, &midnight("amy", "Amy")).unwrap();
        let (l, _) = list(&sub);
        let ids: Vec<_> = l.iter().map(|v| v["file"]["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["amy", "zed"]);
        assert_eq!(l[0]["file"], midnight("amy", "Amy"));
        assert!(std::fs::read_to_string(sub.join("amy.json")).unwrap().contains("\n  \"format\""));
        assert!(!sub.join("amy.tmp").exists());
    }

    #[test]
    fn new_lines_only_once_and_again_after_a_fix() {
        let mut seen = std::collections::HashSet::new();
        let l = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(new_lines(&mut seen, l(&["a", "b"])), l(&["a", "b"]));
        assert_eq!(new_lines(&mut seen, l(&["a", "b"])), Vec::<String>::new());
        assert_eq!(new_lines(&mut seen, l(&["b", "c"])), l(&["c"]));
        assert_eq!(new_lines(&mut seen, l(&["a"])), l(&["a"]));
    }

    #[test]
    fn file_text_checks_id_and_size() {
        assert!(file_text(&midnight("ok", "Ok")).is_ok());
        assert!(file_text(&midnight("Bad", "x")).is_err());
        let mut big = midnight("big", "x");
        big["pad"] = "x".repeat(9000).into();
        assert!(file_text(&big).is_err());
    }

    #[test]
    fn save_refuses_bad_id() {
        let d = tempfile::tempdir().unwrap();
        for id in ["", "../x", "Up", "a b", &"a".repeat(33)] {
            assert!(save(d.path(), &midnight(id, "X")).is_err(), "{id}");
        }
        assert!(save(d.path(), &json!([1])).is_err());
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
    }

    #[test]
    fn save_failed_call_names_the_id_as_json() {
        let c = save_failed_call(&midnight("my-theme", "X"), "cannot save: disk \"full\"");
        assert!(c.contains("myThemeSaveFailed(\"my-theme\", \"cannot save: disk \\\"full\\\"\")"), "{c}");
        let none = save_failed_call(&json!([1]), "cannot save: not a JSON object");
        assert!(none.contains("myThemeSaveFailed(\"\", "), "{none}");
    }

    #[test]
    fn file_saved_call_says_ok_cancelled_or_why() {
        assert!(file_saved_call(FileSaved::Ok).ends_with("themeFileSaved({\"ok\":true})"));
        assert!(file_saved_call(FileSaved::Cancelled).ends_with("themeFileSaved({\"cancelled\":true})"));
        let e = file_saved_call(FileSaved::Error(WRITE_FAILED));
        assert!(e.ends_with("themeFileSaved({\"error\":\"AxiDPS couldn't write that file.\"})"), "{e}");
        let mut big = midnight("big", "x");
        big["pad"] = "x".repeat(9000).into();
        assert_eq!(file_text_words(&file_text(&big).unwrap_err()), "That theme is too big to save.");
        assert_eq!(file_text_words(&file_text(&midnight("Bad", "x")).unwrap_err()), "AxiDPS couldn't save that theme.");
    }

    #[test]
    fn remove_missing_is_ok_err() {
        let d = tempfile::tempdir().unwrap();
        assert!(remove(d.path(), "nothing").is_err());
        save(d.path(), &midnight("gone", "Gone")).unwrap();
        assert!(remove(d.path(), "gone").is_ok());
        assert!(remove(d.path(), "../x").is_err());
    }
}
