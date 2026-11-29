//! World markers from the page to the game. Plugins granted `world` set markers through the SDK;
//! the page (`plugin-host.js`) draws each marker's look into the world sprite sheet, resolves its
//! anchor, and sends the result here as `{"world": [...]}`. They are turned into wire markers
//! (`axidps_overlay_shm::world`), clamped, and written to the shared world file, whose heartbeat
//! this keeps fresh while the host runs.
//!
//! JSON marker (the page's, not a plugin's):
//!
//! ```json
//! {"anchor": "point", "pos": [-412.3, 21.1, 993.6], "offset": [0, 2, 0],
//!  "sprite": [0, 0, 32, 32], "max_dist": 120, "fade_near": 2}
//! ```
//!
//! `anchor` is `"point"` (`pos` as given) or `"avatar"` (the player, read by the DLL each frame).

use axidps_overlay_shm::world::{self as wire, Anchor, Marker};
use axidps_overlay_shm::Rect;
use serde_json::Value;

fn vec3(v: Option<&Value>) -> Option<[f32; 3]> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    let f = |i: usize| a[i].as_f64().map(|x| x as f32);
    Some([f(0)?, f(1)?, f(2)?])
}

/// One JSON marker, or None when it is malformed. Values are clamped by the wire format.
pub fn marker(v: &Value) -> Option<Marker> {
    let anchor = match v.get("anchor").and_then(Value::as_str).unwrap_or("point") {
        "point" => Anchor::Point,
        "avatar" => Anchor::Avatar,
        _ => return None,
    };
    let pos = match anchor {
        Anchor::Point => vec3(v.get("pos"))?,
        Anchor::Avatar => [0.0; 3],
    };
    let s = v.get("sprite")?.as_array()?;
    if s.len() != 4 {
        return None;
    }
    let i = |k: usize| s[k].as_i64().map(|x| x.clamp(-1 << 20, 1 << 20) as i32);
    let num = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    Some(
        Marker {
            anchor,
            pos,
            offset: vec3(v.get("offset")).unwrap_or([0.0; 3]),
            sprite: Rect::new(i(0)?, i(1)?, i(2)?, i(3)?),
            max_dist: num("max_dist"),
            fade_near: num("fade_near"),
        }
        .clamped(),
    )
}

/// The page's list, malformed markers dropped, at most `MAX_MARKERS`.
pub fn markers(v: &Value) -> Vec<Marker> {
    v.as_array()
        .map(|a| a.iter().filter_map(marker).take(wire::MAX_MARKERS).collect())
        .unwrap_or_default()
}

/// The shared world file, made at start with no markers.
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
        wire::write(&mut map, &[], crate::textures::now_ms());
        Ok(File { map })
    }

    pub fn set(&mut self, markers: &[Marker]) {
        wire::write(&mut self.map, markers, crate::textures::now_ms());
    }

    pub fn heartbeat(&mut self) {
        wire::heartbeat(&mut self.map, crate::textures::now_ms());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn markers_from_the_page() {
        let m = marker(&json!({"anchor": "point", "pos": [1, 2, 3], "offset": [0, 2, 0],
            "sprite": [32, 0, 32, 40], "max_dist": 50})).unwrap();
        assert_eq!(m.pos, [1.0, 2.0, 3.0]);
        assert_eq!(m.sprite, Rect::new(32, 0, 32, 40));
        assert_eq!(m.max_dist, 50.0);
        let me = marker(&json!({"anchor": "avatar", "sprite": [0, 0, 8, 8]})).unwrap();
        assert_eq!(me.anchor, Anchor::Avatar);
        assert!(marker(&json!({"anchor": "commander", "sprite": [0, 0, 8, 8]})).is_none(),
            "the page resolves every other anchor");
        assert!(marker(&json!({"pos": [1, 2], "sprite": [0, 0, 8, 8]})).is_none());
        assert!(marker(&json!({"pos": [1, 2, 3]})).is_none(), "no sprite");
        assert_eq!(markers(&json!([{"pos": [0, 0, 0], "sprite": [0, 0, 1, 1]}, 7])).len(), 1);
    }

    #[test]
    fn file_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("axidps-world");
        let mut f = File::create(&path).unwrap();
        let m = marker(&json!({"pos": [1, 2, 3], "sprite": [0, 0, 16, 16]})).unwrap();
        f.set(&[m]);
        let bytes = std::fs::read(&path).unwrap();
        let (_, got) = wire::read(&bytes, crate::textures::now_ms()).unwrap();
        assert_eq!(got, vec![m]);
    }
}
