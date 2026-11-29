//! World markers: what the overlay host hands the DLL so it can draw plugins' markers over the
//! game world. Plugins with the `world` permission set markers through the SDK; the page draws
//! each marker's look into a sprite sheet (a window flagged [`crate::FLAG_WORLD`] that the DLL
//! never draws as a window), resolves each anchor to a point, and the host writes the records
//! here. Every frame the DLL projects each point with the game camera and draws the sprite there.
//!
//! The records live in their own small shared file, `axidps-world` in the shared folder:
//!
//! ```text
//! 0   u32 magic, u32 version, u64 seq (bumped after each complete write; odd while writing)
//! 16  u32 marker count, u32 reserved, u64 host heartbeat ms
//! 32  MARKER_LEN-byte markers (see `Marker::encode`), up to MAX_MARKERS
//! ```
//!
//! Positions are in MumbleLink's metres and axes (x east, y up, z north). Every multi-byte value
//! is little-endian. The DLL only draws a table whose heartbeat is fresh.

use crate::Rect;

pub const MAGIC: u32 = 0x4c52_5741; // public-check:ok
pub const VERSION: u32 = 1;
pub const SEQ_OFF: usize = 8;
pub const COUNT_OFF: usize = 16;
pub const HB_OFF: usize = 24;
pub const MARKERS_OFF: usize = 32;
pub const MARKER_LEN: usize = 64;
pub const MAX_MARKERS: usize = 256;
pub const FILE_LEN: usize = MARKERS_OFF + MAX_MARKERS * MARKER_LEN;
pub const STALE_MS: u64 = 5_000;
/// The window name of the sprite sheet.
pub const SHEET: &str = "world";

/// What a marker's point follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Anchor {
    /// `pos` as given.
    #[default]
    Point = 0,
    /// The player's avatar as the DLL reads it each frame (`pos` ignored): it never lags.
    Avatar = 1,
}

/// One marker: where it is, and which part of the sprite sheet it shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Marker {
    pub anchor: Anchor,
    /// The point (metres), for `Anchor::Point`.
    pub pos: [f32; 3],
    /// Added to the anchor's point (metres), e.g. `[0, 2, 0]` above a head.
    pub offset: [f32; 3],
    /// The sprite, sheet-local pixels. It is drawn centred on the point, at its own size.
    pub sprite: Rect,
    /// Not drawn farther than this from the camera (metres); 0 = no limit.
    pub max_dist: f32,
    /// Below this distance from the camera (metres) the sprite fades out; 0 = never.
    pub fade_near: f32,
}

fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn i32_at(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

impl Marker {
    /// Values a hostile page can't make the DLL misbehave with: finite, sprite sizes capped.
    pub fn clamped(mut self) -> Self {
        let fin = |v: f32| if v.is_finite() { v.clamp(-1e7, 1e7) } else { 0.0 };
        self.pos = self.pos.map(fin);
        self.offset = self.offset.map(|v| fin(v).clamp(-100.0, 100.0));
        self.sprite.x = self.sprite.x.clamp(0, 4096);
        self.sprite.y = self.sprite.y.clamp(0, 4096);
        self.sprite.w = self.sprite.w.clamp(0, 256);
        self.sprite.h = self.sprite.h.clamp(0, 256);
        self.max_dist = fin(self.max_dist).clamp(0.0, 1e5);
        self.fade_near = fin(self.fade_near).clamp(0.0, 1e3);
        self
    }

    pub fn encode(&self) -> [u8; MARKER_LEN] {
        let mut b = [0u8; MARKER_LEN];
        b[0] = self.anchor as u8;
        let mut o = 4;
        for v in self.pos.iter().chain(&self.offset) {
            b[o..o + 4].copy_from_slice(&v.to_le_bytes());
            o += 4;
        }
        for v in [self.sprite.x, self.sprite.y, self.sprite.w, self.sprite.h] {
            b[o..o + 4].copy_from_slice(&v.to_le_bytes());
            o += 4;
        }
        b[o..o + 4].copy_from_slice(&self.max_dist.to_le_bytes());
        b[o + 4..o + 8].copy_from_slice(&self.fade_near.to_le_bytes());
        b
    }

    pub fn decode(b: &[u8]) -> Self {
        let v = |o: usize| [f32_at(b, o), f32_at(b, o + 4), f32_at(b, o + 8)];
        Marker {
            anchor: if b[0] == 1 { Anchor::Avatar } else { Anchor::Point },
            pos: v(4),
            offset: v(16),
            sprite: Rect::new(i32_at(b, 28), i32_at(b, 32), i32_at(b, 36), i32_at(b, 40)),
            max_dist: f32_at(b, 44),
            fade_near: f32_at(b, 48),
        }
        .clamped()
    }
}

/// Write the whole table: seq goes odd, the markers and count are written, seq goes even.
pub fn write(shm: &mut [u8], markers: &[Marker], now_ms: u64) {
    let n = markers.len().min(MAX_MARKERS);
    let seq = u64::from_le_bytes(shm[SEQ_OFF..SEQ_OFF + 8].try_into().unwrap());
    let odd = (seq | 1).wrapping_add(if seq & 1 == 1 { 2 } else { 0 });
    shm[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    shm[4..8].copy_from_slice(&VERSION.to_le_bytes());
    shm[SEQ_OFF..SEQ_OFF + 8].copy_from_slice(&odd.to_le_bytes());
    std::sync::atomic::fence(std::sync::atomic::Ordering::Release);
    shm[COUNT_OFF..COUNT_OFF + 4].copy_from_slice(&(n as u32).to_le_bytes());
    for (i, m) in markers.iter().take(n).enumerate() {
        let o = MARKERS_OFF + i * MARKER_LEN;
        shm[o..o + MARKER_LEN].copy_from_slice(&m.clamped().encode());
    }
    heartbeat(shm, now_ms);
    std::sync::atomic::fence(std::sync::atomic::Ordering::Release);
    shm[SEQ_OFF..SEQ_OFF + 8].copy_from_slice(&odd.wrapping_add(1).to_le_bytes());
}

/// The host is alive (written about once a second).
pub fn heartbeat(shm: &mut [u8], now_ms: u64) {
    shm[HB_OFF..HB_OFF + 8].copy_from_slice(&now_ms.to_le_bytes());
}

/// The seq a reader compares to tell whether to read again (None while mid-write or not ours).
pub fn seq(shm: &[u8]) -> Option<u64> {
    if shm.len() < FILE_LEN
        || u32::from_le_bytes(shm[0..4].try_into().unwrap()) != MAGIC
        || u32::from_le_bytes(shm[4..8].try_into().unwrap()) != VERSION
    {
        return None;
    }
    let s = u64::from_le_bytes(shm[SEQ_OFF..SEQ_OFF + 8].try_into().unwrap());
    (s & 1 == 0).then_some(s)
}

/// Read the table, or None if it is mid-write or foreign; empty once its host has gone quiet.
pub fn read(shm: &[u8], now_ms: u64) -> Option<(u64, Vec<Marker>)> {
    let s = seq(shm)?;
    std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
    let hb = u64::from_le_bytes(shm[HB_OFF..HB_OFF + 8].try_into().unwrap());
    let n = (u32::from_le_bytes(shm[COUNT_OFF..COUNT_OFF + 4].try_into().unwrap()) as usize)
        .min(MAX_MARKERS);
    let markers = (0..n)
        .map(|i| Marker::decode(&shm[MARKERS_OFF + i * MARKER_LEN..][..MARKER_LEN]))
        .collect();
    std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
    if seq(shm) != Some(s) {
        return None;
    }
    if now_ms.saturating_sub(hb) > STALE_MS {
        return Some((s, Vec::new()));
    }
    Some((s, markers))
}

/// The game camera, from MumbleLink (metres and axes as above).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub pos: [f32; 3],
    /// Unit vector the camera looks along.
    pub front: [f32; 3],
    /// Vertical field of view, radians.
    pub fov: f32,
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: [f32; 3]) -> Option<[f32; 3]> {
    let l = dot(a, a).sqrt();
    (l > 1e-6 && l.is_finite()).then(|| a.map(|v| v / l))
}

/// Where point `p` lands on a `w` x `h` screen, and its distance from the camera, or None if it
/// is behind the camera (or nearer than 10 cm). MumbleLink's axes are left-handed (x east, y up,
/// z north): the camera's right is `up x front`.
pub fn project(cam: &Camera, p: [f32; 3], w: f32, h: f32) -> Option<(f32, f32, f32)> {
    let f = norm(cam.front)?;
    let r = norm(cross([0.0, 1.0, 0.0], f))?;
    let u = cross(f, r);
    let d = sub(p, cam.pos);
    let z = dot(d, f);
    if !(z > 0.1) || !(cam.fov > 0.01 && cam.fov < 3.1) || w <= 0.0 || h <= 0.0 {
        return None;
    }
    let t = (cam.fov / 2.0).tan();
    let aspect = w / h;
    let nx = dot(d, r) / (z * t * aspect);
    let ny = dot(d, u) / (z * t);
    let dist = dot(d, d).sqrt();
    Some(((nx + 1.0) * 0.5 * w, (1.0 - ny) * 0.5 * h, dist))
}

/// How opaque a marker at `dist` metres from the camera is drawn (0 = not at all).
pub fn alpha(m: &Marker, dist: f32) -> f32 {
    if m.max_dist > 0.0 && dist > m.max_dist {
        return 0.0;
    }
    if m.fade_near > 0.0 && dist < m.fade_near {
        return (dist / m.fade_near).clamp(0.0, 1.0);
    }
    1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam() -> Camera {
        // At the origin, 2 m up, looking north.
        Camera {
            pos: [0.0, 2.0, 0.0],
            front: [0.0, 0.0, 1.0],
            fov: std::f32::consts::FRAC_PI_2,
        }
    }

    #[test]
    fn projects_ahead_and_refuses_behind() {
        let c = cam();
        // Straight ahead, at eye height: the screen's centre.
        let (x, y, d) = project(&c, [0.0, 2.0, 10.0], 1920.0, 1080.0).unwrap();
        assert!((x - 960.0).abs() < 0.01 && (y - 540.0).abs() < 0.01 && (d - 10.0).abs() < 0.01);
        // East is to the right, up is up.
        let (x, y, _) = project(&c, [5.0, 7.0, 10.0], 1920.0, 1080.0).unwrap();
        assert!(x > 960.0 && y < 540.0, "{x} {y}");
        // 45 degrees up with a 90 degree vertical fov: the top edge.
        let (_, y, _) = project(&c, [0.0, 12.0, 10.0], 1920.0, 1080.0).unwrap();
        assert!(y.abs() < 0.01, "{y}");
        assert!(project(&c, [0.0, 2.0, -10.0], 1920.0, 1080.0).is_none());
        assert!(project(&c, [0.0, 2.0, 0.05], 1920.0, 1080.0).is_none());
        let bad = Camera { front: [0.0; 3], ..c };
        assert!(project(&bad, [0.0, 2.0, 10.0], 1920.0, 1080.0).is_none());
    }

    #[test]
    fn alpha_by_distance() {
        let m = Marker { max_dist: 100.0, fade_near: 4.0, ..Marker::default() };
        assert_eq!(alpha(&m, 150.0), 0.0);
        assert_eq!(alpha(&m, 50.0), 1.0);
        assert_eq!(alpha(&m, 2.0), 0.5);
        assert_eq!(alpha(&Marker::default(), 1e6), 1.0);
    }

    #[test]
    fn markers_round_trip_clamped() {
        let m = Marker {
            anchor: Anchor::Avatar,
            pos: [1.0, -2.5, 300.0],
            offset: [0.0, 2.0, 0.0],
            sprite: Rect::new(32, 0, 32, 40),
            max_dist: 80.0,
            fade_near: 3.0,
        };
        assert_eq!(Marker::decode(&m.encode()), m);
        let wild = Marker {
            pos: [f32::NAN, f32::INFINITY, 1e30],
            offset: [500.0, 0.0, 0.0],
            sprite: Rect::new(-5, 0, 9999, 10),
            ..Marker::default()
        };
        let c = Marker::decode(&wild.encode());
        assert_eq!(c.pos, [0.0, 0.0, 1e7]);
        assert_eq!(c.offset[0], 100.0);
        assert_eq!((c.sprite.x, c.sprite.w), (0, 256));
    }

    #[test]
    fn file_round_trip_and_staleness() {
        let mut shm = vec![0u8; FILE_LEN];
        assert!(read(&shm, 0).is_none(), "not written yet");
        let m = Marker { sprite: Rect::new(0, 0, 16, 16), ..Marker::default() };
        write(&mut shm, &[m, m], 1000);
        let (s, got) = read(&shm, 1500).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(s & 1, 0);
        assert!(read(&shm, 1000 + STALE_MS + 1).unwrap().1.is_empty());
        let many = vec![m; MAX_MARKERS + 10];
        write(&mut shm, &many, 2000);
        assert_eq!(read(&shm, 2000).unwrap().1.len(), MAX_MARKERS);
        assert!(read(&shm, 2000).unwrap().0 > s);
    }
}
