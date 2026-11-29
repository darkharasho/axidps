//! The character outline's settings from the page to the game. The page sends
//! `{"outline": {...}}` (or `null` for off); this turns it into wire settings
//! (`axidps_overlay_shm::outline`), clamped, and writes the shared file, whose heartbeat this
//! keeps fresh while the host runs.
//!
//! ```json
//! {"on": true, "outline": true, "color": [0.2, 1, 0.9], "thickness": 3, "fill": 0.15,
//!  "fillColor": [0.2, 1, 0.9], "pve": true, "wvw": true,
//!  "markers": {"ring": true, "glow": false, "chevron": false, "beam": false, "pip": false,
//!              "color": [0.16, 0.92, 0.78], "opacity": 0.9, "border": true,
//!              "borderColor": [1, 1, 1], "borderWidth": 2, "ringRadius": 0.6,
//!              "glowWidth": 1, "glowAmount": 0.5, "glowHeight": 1.9, "fitRace": true,
//!              "raceHeights": [1.05, 2.35, 2.05, 2.75, 2], "pipBase": 2.2,
//!              "chevronBase": 2.2, "pipNudge": 0.2, "chevronNudge": 0.45,
//!              "chevronSize": 24, "beamHeight": 3, "beamWidth": 12, "fade": true,
//!              "fadeNear": 3, "fadeFar": 14, "arrow": true, "arrowSize": 18,
//!              "hideMap": true, "hideUnfocused": true}}
//! ```
//!
//! `outline` is top level (default on). A missing `markers` key means every marker element is off.

use axidps_overlay_shm::outline::{self as wire, Markers, Settings};
use serde_json::Value;

use crate::textures::now_ms;

fn color(v: &Value, def: [f32; 3]) -> [f32; 3] {
    let Some(a) = v.as_array().filter(|a| a.len() == 3) else { return def };
    let mut c = def;
    for (i, x) in a.iter().enumerate() {
        match x.as_f64() {
            Some(f) => c[i] = f as f32,
            None => return def,
        }
    }
    c
}

/// The `markers` object. Missing or non-object is the defaults (all elements off); each key falls
/// back to its default when missing or the wrong type. `raceHeights` must be exactly five numbers.
fn markers(v: Option<&Value>) -> Markers {
    let d = Markers::DEFAULT;
    let Some(v) = v.filter(|v| v.is_object()) else { return d };
    let num = |k: &str, def: f32| v.get(k).and_then(Value::as_f64).map_or(def, |f| f as f32);
    let flag = |k: &str, def: bool| v.get(k).and_then(Value::as_bool).unwrap_or(def);
    let col = |k: &str, def: [f32; 3]| v.get(k).map_or(def, |c| color(c, def));
    let mut race_heights = d.race_heights;
    if let Some(a) = v.get("raceHeights").and_then(Value::as_array).filter(|a| a.len() == 5) {
        let nums: Option<Vec<f32>> = a.iter().map(|x| x.as_f64().map(|f| f as f32)).collect();
        if let Some(n) = nums {
            race_heights.copy_from_slice(&n);
        }
    }
    Markers {
        ring: flag("ring", d.ring),
        glow: flag("glow", d.glow),
        chevron: flag("chevron", d.chevron),
        beam: flag("beam", d.beam),
        pip: flag("pip", d.pip),
        border: flag("border", d.border),
        fit_race: flag("fitRace", d.fit_race),
        fade: flag("fade", d.fade),
        arrow: flag("arrow", d.arrow),
        hide_map: flag("hideMap", d.hide_map),
        hide_unfocused: flag("hideUnfocused", d.hide_unfocused),
        color: col("color", d.color),
        opacity: num("opacity", d.opacity),
        border_color: col("borderColor", d.border_color),
        border_width: num("borderWidth", d.border_width),
        ring_radius: num("ringRadius", d.ring_radius),
        glow_width: num("glowWidth", d.glow_width),
        glow_amount: num("glowAmount", d.glow_amount),
        glow_height: num("glowHeight", d.glow_height),
        race_heights,
        pip_base: num("pipBase", d.pip_base),
        chevron_base: num("chevronBase", d.chevron_base),
        pip_nudge: num("pipNudge", d.pip_nudge),
        chevron_nudge: num("chevronNudge", d.chevron_nudge),
        chevron_size: num("chevronSize", d.chevron_size),
        beam_height: num("beamHeight", d.beam_height),
        beam_width: num("beamWidth", d.beam_width),
        fade_near: num("fadeNear", d.fade_near),
        fade_far: num("fadeFar", d.fade_far),
        arrow_size: num("arrowSize", d.arrow_size),
    }
}

/// The page's value; null or anything that isn't an object is off. Wrong-typed keys keep their
/// defaults.
pub fn settings(v: &Value) -> Settings {
    let d = Settings::default();
    if !v.is_object() {
        return d;
    }
    let num = |k: &str, def: f32| v.get(k).and_then(Value::as_f64).map_or(def, |f| f as f32);
    let flag = |k: &str, def: bool| v.get(k).and_then(Value::as_bool).unwrap_or(def);
    Settings {
        on: flag("on", d.on),
        pve: flag("pve", d.pve),
        wvw: flag("wvw", d.wvw),
        outline: flag("outline", d.outline),
        markers: markers(v.get("markers")),
        thickness: num("thickness", d.thickness),
        fill: num("fill", d.fill),
        color: v.get("color").map_or(d.color, |c| color(c, d.color)),
        fill_color: v.get("fillColor").map_or(d.fill_color, |c| color(c, d.fill_color)),
    }
    .clamped()
}

/// The shared outline file, made at start with the outline off.
pub struct File {
    map: memmap2::MmapMut,
}

impl File {
    pub fn create(path: &std::path::Path) -> anyhow::Result<Self> {
        let f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        f.set_len(wire::FILE_LEN as u64)?;
        let mut map = unsafe { memmap2::MmapMut::map_mut(&f)? };
        wire::write(&mut map, &Settings::default(), now_ms());
        Ok(File { map })
    }

    pub fn set(&mut self, s: &Settings) {
        wire::write(&mut self.map, s, now_ms());
    }

    pub fn heartbeat(&mut self) {
        wire::heartbeat(&mut self.map, now_ms());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn null_and_garbage_are_off() {
        assert_eq!(settings(&json!(null)), Settings::default());
        assert_eq!(settings(&json!([1, 2])), Settings::default());
        assert!(!settings(&json!({"on": "yes"})).on);
    }

    #[test]
    fn fields_parse_and_clamp() {
        let s = settings(&json!({"on": true, "color": [1, 0, 0.5], "thickness": 12, "fill": 0.3,
                                 "fillColor": [0, 0, 1], "pve": false, "wvw": true}));
        assert!(s.on && !s.pve && s.wvw);
        assert_eq!(s.color, [1.0, 0.0, 0.5]);
        assert_eq!(s.thickness, 8.0);
        assert_eq!(s.fill, 0.3);
        assert_eq!(s.fill_color, [0.0, 0.0, 1.0]);
        assert_eq!(settings(&json!({"on": true, "color": [1, 0]})).color, [0.2, 1.0, 0.9]);
    }

    #[test]
    fn marker_fields_parse_and_clamp() {
        let s = settings(&json!({"on": true, "outline": false, "markers": {"ring": true,
            "color": [1, 0, 0], "ringRadius": 9, "raceHeights": [1, 1, 1, 1, 1],
            "hideMap": false}}));
        assert!(!s.outline);
        let m = s.markers;
        assert!(m.ring && !m.hide_map);
        assert_eq!(m.color, [1.0, 0.0, 0.0]);
        assert_eq!(m.ring_radius, 2.5);
        assert_eq!(m.race_heights, [1.0; 5]);
        let expect = Markers {
            ring: true,
            hide_map: false,
            color: [1.0, 0.0, 0.0],
            ring_radius: 2.5,
            race_heights: [1.0; 5],
            ..Markers::DEFAULT
        };
        assert_eq!(m, expect);
    }

    #[test]
    fn missing_markers_key_is_all_off() {
        let s = settings(&json!({"on": true}));
        assert!(s.outline);
        assert!(!s.markers.any());
    }

    #[test]
    fn bad_race_heights_keep_the_defaults() {
        let d = Markers::DEFAULT.race_heights;
        for bad in [json!([1, 1, 1, 1]), json!([1, 1, "x", 1, 1])] {
            let s = settings(&json!({"on": true, "markers": {"raceHeights": bad}}));
            assert_eq!(s.markers.race_heights, d);
        }
    }

    #[test]
    fn file_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("axidps-outline");
        let mut f = File::create(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes.len(), wire::FILE_LEN);
        assert_eq!(wire::read(&bytes, now_ms()).unwrap().1, Settings::default());
        let s = settings(&json!({"on": true, "thickness": 5, "wvw": false}));
        f.set(&s);
        f.heartbeat();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(wire::read(&bytes, now_ms()).unwrap().1, s);
    }
}
