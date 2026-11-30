//! The hub's arcdps, Nexus and plugin switches (`axidps_protocol::addons`): what the game folder has,
//! and the page's asks (`{"addons": "scan"}`, `{"addons": {"file": .., "on": ..}}`). The DLL
//! carries the switches out at the next game start.

use std::path::Path;

use axidps_protocol::addons as a;
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Scan,
    Switch { file: String, on: bool },
}

pub fn ask(v: &Value) -> Option<Ask> {
    if v.as_str() == Some("scan") {
        return Some(Ask::Scan);
    }
    Some(Ask::Switch {
        file: v.get("file")?.as_str()?.to_string(),
        on: v.get("on")?.as_bool()?,
    })
}

/// What a switch is now: `None` when the folder has no such addon.
fn now(found: &a::Found, file: &str) -> Option<bool> {
    if file == a::ARCDPS {
        return found.arcdps.then_some(found.arcdps_on);
    }
    if file == a::NEXUS {
        return found.nexus.then_some(found.nexus_on);
    }
    found.plugins.iter().find(|p| p.file.eq_ignore_ascii_case(file)).map(|p| p.on)
}

/// Carries out `asks` in the game folder `game`, and gives the page's state after them:
/// `{can, dir, arcdps: {on, want} | null, nexus: {on, want, arcdps} | null, plugins: [{file,
/// on, want}], error}`, where `nexus.arcdps` is whether Nexus loads arcdps, and `on` is
/// how it is this session and `want` how it will be from the next start. `can`: the DLL
/// carries switches out (`CAP_ADDON_SWITCHES`).
pub fn run(game: Option<&Path>, asks: &[Ask], can: bool) -> Value {
    let Some(game) = game else {
        return json!({"can": can, "dir": false, "arcdps": null, "nexus": null, "plugins": [], "error": null});
    };
    let mut found = a::scan(game);
    let mut error = None;
    for ask in asks {
        let Ask::Switch { file, on } = ask else { continue };
        let Some(was) = now(&found, file) else { continue };
        let list = a::switch(&a::read_list(game), file, *on, was);
        if let Err(e) = a::write_list(game, &list) {
            println!("addons: could not write {}: {e}", a::LIST);
            error = Some(format!("Could not save that in the game folder: {e}"));
        }
        found = a::scan(game);
    }
    state(&found, &a::read_list(game), can, error)
}

fn state(found: &a::Found, list: &[(String, bool)], can: bool, error: Option<String>) -> Value {
    let want = |file: &str, on: bool| {
        list.iter().find(|(f, _)| f.eq_ignore_ascii_case(file)).map_or(on, |(_, w)| *w)
    };
    let arcdps = found.arcdps.then(|| {
        json!({"on": found.arcdps_on, "want": want(a::ARCDPS, found.arcdps_on)})
    });
    let nexus = found.nexus.then(|| {
        json!({"on": found.nexus_on, "want": want(a::NEXUS, found.nexus_on), "arcdps": found.nexus_arcdps})
    });
    let plugins: Vec<Value> = found
        .plugins
        .iter()
        .map(|p| json!({"file": p.file, "on": p.on, "want": want(&p.file, p.on)}))
        .collect();
    json!({"can": can, "dir": true, "arcdps": arcdps, "nexus": nexus, "plugins": plugins, "error": error})
}

/// The page call with `state`.
pub fn call(state: &Value) -> String {
    format!("window.axidps && window.axidps.addons && window.axidps.addons({state})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_pages_asks() {
        assert_eq!(ask(&json!("scan")), Some(Ask::Scan));
        assert_eq!(
            ask(&json!({"file": "arcdps_a.dll", "on": false})),
            Some(Ask::Switch { file: "arcdps_a.dll".into(), on: false })
        );
        assert_eq!(ask(&json!({"file": "x"})), None);
        assert_eq!(ask(&json!(3)), None);
    }

    #[test]
    fn state_shows_now_and_what_the_next_start_brings() {
        let found = a::Found {
            arcdps: true,
            arcdps_on: true,
            plugins: vec![
                a::Plugin { file: "arcdps_a.dll".into(), on: true },
                a::Plugin { file: "arcdps_b.dll".into(), on: false },
            ],
            ..Default::default()
        };
        let s = state(&found, &[("arcdps".into(), false), ("ARCDPS_B.dll".into(), true)], true, None);
        assert_eq!(s["arcdps"], json!({"on": true, "want": false}));
        assert_eq!(s["plugins"][0], json!({"file": "arcdps_a.dll", "on": true, "want": true}));
        assert_eq!(s["plugins"][1], json!({"file": "arcdps_b.dll", "on": false, "want": true}));
        let none = state(&a::Found::default(), &[], false, None);
        assert_eq!(none["arcdps"], Value::Null);
        assert_eq!(none["nexus"], Value::Null);
        let nexus = a::Found { nexus: true, nexus_on: true, nexus_arcdps: true, ..Default::default() };
        let s = state(&nexus, &[("nexus".into(), false)], true, None);
        assert_eq!(s["nexus"], json!({"on": true, "want": false, "arcdps": true}));
        assert_eq!(run(None, &[Ask::Scan], true)["dir"], json!(false));
    }
}
