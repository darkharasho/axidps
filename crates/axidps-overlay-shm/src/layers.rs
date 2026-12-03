//! World layers: whole maps of icons and trails a plugin hands the host, which the DLL draws over
//! the game world every frame (textures come from the `atlas` file). The host writes one table of
//! every enabled plugin's layers for the current map into its own shared file, `axidps-layers` in
//! the shared folder:
//!
//! ```text
//! 0   u32 magic, u32 version, u64 seq (bumped after each complete write; odd while writing)
//! 16  u64 host heartbeat ms
//! 24  u32 map id, u32 icon count, u32 trail count, u32 point count
//! 40  u64 geom gen (bumped when trails or points change; flag-only writes leave it alone)
//! 48  u64 atlas gen the cells refer to
//! 56  f32 clear radius (m): trails fade out within it around the player's character; 0 off
//! 60  4 bytes reserved
//! 64  ICON_LEN-byte icons x MAX_ICONS, then TRAIL_LEN-byte trails x MAX_TRAILS, then
//!     12-byte points (f32 x, y, z) x MAX_POINTS
//! ```
//!
//! An icon (`ICON_LEN` bytes):
//!
//! ```text
//! 0   f32 x, y, z   12 f32 size (m)   16 f32 min px   20 f32 max px
//! 24  f32 fade near   28 f32 fade far   32 u32 colour RGBA (alpha already applied)
//!     (the colour u32 is little-endian, so its bytes in the file are r, g, b, a)
//! 36  u32 id   40 f32 rot x, y, z (degrees, FIXED only)   52 u16 cell   54 u16 layer
//! 56  u8 flags (HIDDEN, FIXED)   57..64 reserved
//! ```
//!
//! A trail (`TRAIL_LEN` bytes):
//!
//! ```text
//! 0   u32 first point   4 u32 point count   8 f32 width (m)   12 f32 anim
//! 16  f32 fade near   20 f32 fade far   24 u32 colour RGBA   28 u32 id
//! 32  f32 min x, y, z   44 f32 max x, y, z (bounding box)   56 u16 cell   58 u16 layer
//! 60  u8 flags (HIDDEN, WALL, BREAKS)   61..64 reserved
//! ```
//!
//! Positions are in MumbleLink's metres and axes (x east, y up, z north). Every multi-byte value
//! is little-endian. Fade: alpha 1 up to near, falling to 0 at far; a negative value turns that
//! end off. The DLL only draws a table whose heartbeat is fresh and whose map is the player's.
//! Every decode clamps (see [`Icon::decode`], [`Trail::decode`], [`read`]).

pub const MAGIC: u32 = 0x5259_414c; // public-check:ok
pub const VERSION: u32 = 1;
pub const SEQ_OFF: usize = 8;
pub const HB_OFF: usize = 16;
pub const MAP_OFF: usize = 24;
pub const ICON_COUNT_OFF: usize = 28;
pub const TRAIL_COUNT_OFF: usize = 32;
pub const POINT_COUNT_OFF: usize = 36;
pub const GEOM_GEN_OFF: usize = 40;
pub const ATLAS_GEN_OFF: usize = 48;
pub const CLEAR_OFF: usize = 56;
/// The largest clear radius, in metres.
pub const MAX_CLEAR: f32 = 10.0;
pub const ICONS_OFF: usize = 64;
pub const ICON_LEN: usize = 64;
pub const TRAIL_LEN: usize = 64;
pub const POINT_LEN: usize = 12;
pub const MAX_ICONS: usize = 32_768;
pub const MAX_TRAILS: usize = 2_048;
pub const MAX_POINTS: usize = 524_288;
pub const MAX_TRAIL_POINTS: usize = 65_536;
pub const TRAILS_OFF: usize = ICONS_OFF + MAX_ICONS * ICON_LEN;
pub const POINTS_OFF: usize = TRAILS_OFF + MAX_TRAILS * TRAIL_LEN;
pub const FILE_LEN: usize = POINTS_OFF + MAX_POINTS * POINT_LEN;
pub const STALE_MS: u64 = 5_000;
/// Where the flags byte sits inside an icon and a trail.
pub const ICON_FLAGS: usize = 56;
pub const TRAIL_FLAGS: usize = 60;

/// Icon and trail flags.
pub const HIDDEN: u8 = 1;
/// Icon: faces a fixed direction (`rot`) instead of the camera.
pub const FIXED: u8 = 2;
/// Trail: stands up as a wall instead of lying on the ground.
pub const WALL: u8 = 2;
/// Trail: a gap in the points (a point at exactly 0,0,0) breaks the line there.
pub const BREAKS: u8 = 4;

/// One icon.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Icon {
    pub pos: [f32; 3],
    /// Metres.
    pub size: f32,
    /// Screen pixels.
    pub min_px: f32,
    pub max_px: f32,
    pub fade_near: f32,
    pub fade_far: f32,
    /// RGBA, alpha already multiplied in.
    pub color: u32,
    /// The atlas cell.
    pub cell: u16,
    pub flags: u8,
    /// Degrees, for `FIXED`.
    pub rot: [f32; 3],
    pub id: u32,
    pub layer: u16,
}

/// One trail: `count` points from `first` in the table's points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Trail {
    pub first: u32,
    pub count: u32,
    /// Metres.
    pub width: f32,
    pub cell: u16,
    pub flags: u8,
    pub color: u32,
    pub anim: f32,
    pub fade_near: f32,
    pub fade_far: f32,
    /// Bounding box of the points.
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub id: u32,
    pub layer: u16,
}

/// Everything the DLL draws for one map.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub map: u32,
    pub icons: Vec<Icon>,
    pub trails: Vec<Trail>,
    pub points: Vec<[f32; 3]>,
    /// Bumped when trails or points change (the DLL rebuilds trail geometry on a change).
    pub geom_gen: u64,
    /// The atlas gen the cells refer to.
    pub atlas_gen: u64,
    /// Metres around the player's character where trails fade out (so they don't cover it); 0 off.
    pub clear: f32,
}

fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes(b[o..o + 2].try_into().unwrap())
}
fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}
fn put_f32s(b: &mut [u8], o: usize, v: &[f32]) {
    for (i, x) in v.iter().enumerate() {
        b[o + i * 4..o + i * 4 + 4].copy_from_slice(&x.to_le_bytes());
    }
}
fn fin(v: f32, lo: f32, hi: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { 0.0 }
}
fn pos(v: [f32; 3]) -> [f32; 3] {
    v.map(|x| fin(x, -1e7, 1e7))
}
fn clear(v: f32) -> f32 {
    fin(v, 0.0, MAX_CLEAR)
}
fn fade(v: f32) -> f32 {
    fin(v, -1.0, 1e6)
}
fn cell(c: u16) -> u16 {
    if (c as usize) < crate::atlas::MAX_CELLS {
        c
    } else {
        0
    }
}

impl Icon {
    /// Values a hostile file can't make the DLL misbehave with.
    pub fn clamped(mut self) -> Self {
        self.pos = pos(self.pos);
        self.size = fin(self.size, 0.0, 1000.0);
        self.max_px = fin(self.max_px, 0.0, 4096.0);
        self.min_px = fin(self.min_px, 0.0, 4096.0).min(self.max_px);
        self.fade_near = fade(self.fade_near);
        self.fade_far = fade(self.fade_far);
        self.cell = cell(self.cell);
        self.flags &= HIDDEN | FIXED;
        self.rot = self.rot.map(|x| fin(x, -1e4, 1e4));
        self
    }

    pub fn encode(&self) -> [u8; ICON_LEN] {
        let mut b = [0u8; ICON_LEN];
        put_f32s(&mut b, 0, &self.pos);
        put_f32s(
            &mut b,
            12,
            &[
                self.size,
                self.min_px,
                self.max_px,
                self.fade_near,
                self.fade_far,
            ],
        );
        b[32..36].copy_from_slice(&self.color.to_le_bytes());
        b[36..40].copy_from_slice(&self.id.to_le_bytes());
        put_f32s(&mut b, 40, &self.rot);
        b[52..54].copy_from_slice(&self.cell.to_le_bytes());
        b[54..56].copy_from_slice(&self.layer.to_le_bytes());
        b[ICON_FLAGS] = self.flags;
        b
    }

    pub fn decode(b: &[u8]) -> Self {
        Icon {
            pos: [f32_at(b, 0), f32_at(b, 4), f32_at(b, 8)],
            size: f32_at(b, 12),
            min_px: f32_at(b, 16),
            max_px: f32_at(b, 20),
            fade_near: f32_at(b, 24),
            fade_far: f32_at(b, 28),
            color: u32_at(b, 32),
            id: u32_at(b, 36),
            rot: [f32_at(b, 40), f32_at(b, 44), f32_at(b, 48)],
            cell: u16_at(b, 52),
            layer: u16_at(b, 54),
            flags: b[ICON_FLAGS],
        }
        .clamped()
    }
}

impl Trail {
    pub fn clamped(mut self) -> Self {
        self.count = self.count.min(MAX_TRAIL_POINTS as u32);
        self.width = fin(self.width, 0.0, 1000.0);
        self.anim = fin(self.anim, -1e4, 1e4);
        self.fade_near = fade(self.fade_near);
        self.fade_far = fade(self.fade_far);
        self.cell = cell(self.cell);
        self.flags &= HIDDEN | WALL | BREAKS;
        self.min = pos(self.min);
        self.max = pos(self.max);
        self
    }

    pub fn encode(&self) -> [u8; TRAIL_LEN] {
        let mut b = [0u8; TRAIL_LEN];
        b[0..4].copy_from_slice(&self.first.to_le_bytes());
        b[4..8].copy_from_slice(&self.count.to_le_bytes());
        put_f32s(
            &mut b,
            8,
            &[self.width, self.anim, self.fade_near, self.fade_far],
        );
        b[24..28].copy_from_slice(&self.color.to_le_bytes());
        b[28..32].copy_from_slice(&self.id.to_le_bytes());
        put_f32s(&mut b, 32, &self.min);
        put_f32s(&mut b, 44, &self.max);
        b[56..58].copy_from_slice(&self.cell.to_le_bytes());
        b[58..60].copy_from_slice(&self.layer.to_le_bytes());
        b[TRAIL_FLAGS] = self.flags;
        b
    }

    pub fn decode(b: &[u8]) -> Self {
        Trail {
            first: u32_at(b, 0),
            count: u32_at(b, 4),
            width: f32_at(b, 8),
            anim: f32_at(b, 12),
            fade_near: f32_at(b, 16),
            fade_far: f32_at(b, 20),
            color: u32_at(b, 24),
            id: u32_at(b, 28),
            min: [f32_at(b, 32), f32_at(b, 36), f32_at(b, 40)],
            max: [f32_at(b, 44), f32_at(b, 48), f32_at(b, 52)],
            cell: u16_at(b, 56),
            layer: u16_at(b, 58),
            flags: b[TRAIL_FLAGS],
        }
        .clamped()
    }
}

/// Write the whole table (extra icons, trails and points beyond the caps are cut): seq goes odd,
/// the records are written, seq goes even.
pub fn write(shm: &mut [u8], t: &Table, now_ms: u64) {
    let (ni, nt, np) = (
        t.icons.len().min(MAX_ICONS),
        t.trails.len().min(MAX_TRAILS),
        t.points.len().min(MAX_POINTS),
    );
    let odd = begin(shm);
    shm[MAP_OFF..MAP_OFF + 4].copy_from_slice(&t.map.to_le_bytes());
    shm[ICON_COUNT_OFF..ICON_COUNT_OFF + 4].copy_from_slice(&(ni as u32).to_le_bytes());
    shm[TRAIL_COUNT_OFF..TRAIL_COUNT_OFF + 4].copy_from_slice(&(nt as u32).to_le_bytes());
    shm[POINT_COUNT_OFF..POINT_COUNT_OFF + 4].copy_from_slice(&(np as u32).to_le_bytes());
    shm[GEOM_GEN_OFF..GEOM_GEN_OFF + 8].copy_from_slice(&t.geom_gen.to_le_bytes());
    shm[ATLAS_GEN_OFF..ATLAS_GEN_OFF + 8].copy_from_slice(&t.atlas_gen.to_le_bytes());
    shm[CLEAR_OFF..CLEAR_OFF + 4].copy_from_slice(&clear(t.clear).to_le_bytes());
    for (i, ic) in t.icons.iter().take(ni).enumerate() {
        let o = ICONS_OFF + i * ICON_LEN;
        shm[o..o + ICON_LEN].copy_from_slice(&ic.encode());
    }
    for (i, tr) in t.trails.iter().take(nt).enumerate() {
        let o = TRAILS_OFF + i * TRAIL_LEN;
        shm[o..o + TRAIL_LEN].copy_from_slice(&tr.encode());
    }
    for (i, p) in t.points.iter().take(np).enumerate() {
        put_f32s(shm, POINTS_OFF + i * POINT_LEN, p);
    }
    heartbeat(shm, now_ms);
    finish(shm, odd);
}

/// Change only the flags bytes of the given icons and trails (by index; out-of-range ones are
/// skipped), under the seq protocol. The geom gen is left alone: no geometry changed.
pub fn set_flags(shm: &mut [u8], icons: &[(usize, u8)], trails: &[(usize, u8)], now_ms: u64) {
    let ni = (u32_at(shm, ICON_COUNT_OFF) as usize).min(MAX_ICONS);
    let nt = (u32_at(shm, TRAIL_COUNT_OFF) as usize).min(MAX_TRAILS);
    let odd = begin(shm);
    for &(i, f) in icons.iter().filter(|(i, _)| *i < ni) {
        shm[ICONS_OFF + i * ICON_LEN + ICON_FLAGS] = f;
    }
    for &(i, f) in trails.iter().filter(|(i, _)| *i < nt) {
        shm[TRAILS_OFF + i * TRAIL_LEN + TRAIL_FLAGS] = f;
    }
    heartbeat(shm, now_ms);
    finish(shm, odd);
}

/// Stamp magic and version and make seq odd; returns the odd value.
fn begin(shm: &mut [u8]) -> u64 {
    let seq = u64_at(shm, SEQ_OFF);
    let odd = (seq | 1).wrapping_add(if seq & 1 == 1 { 2 } else { 0 });
    shm[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    shm[4..8].copy_from_slice(&VERSION.to_le_bytes());
    shm[SEQ_OFF..SEQ_OFF + 8].copy_from_slice(&odd.to_le_bytes());
    std::sync::atomic::fence(std::sync::atomic::Ordering::Release);
    odd
}

fn finish(shm: &mut [u8], odd: u64) {
    std::sync::atomic::fence(std::sync::atomic::Ordering::Release);
    shm[SEQ_OFF..SEQ_OFF + 8].copy_from_slice(&odd.wrapping_add(1).to_le_bytes());
}

/// The host is alive (written about once a second).
pub fn heartbeat(shm: &mut [u8], now_ms: u64) {
    shm[HB_OFF..HB_OFF + 8].copy_from_slice(&now_ms.to_le_bytes());
}

/// The seq a reader compares to tell whether to read again (None while mid-write or not ours).
pub fn seq(shm: &[u8]) -> Option<u64> {
    if shm.len() < FILE_LEN || u32_at(shm, 0) != MAGIC || u32_at(shm, 4) != VERSION {
        return None;
    }
    let s = u64_at(shm, SEQ_OFF);
    (s & 1 == 0).then_some(s)
}

/// Read the table, or None if it is mid-write or foreign; empty once its host has gone quiet.
/// Counts are capped, a trail whose points run past the point count is dropped, and every
/// value is clamped. With `want_points` false the points (the big part) are left unread, and
/// `points` is empty; trails are still checked against the point count.
pub fn read(shm: &[u8], now_ms: u64, want_points: bool) -> Option<(u64, Table)> {
    let s = seq(shm)?;
    std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
    let hb = u64_at(shm, HB_OFF);
    let ni = (u32_at(shm, ICON_COUNT_OFF) as usize).min(MAX_ICONS);
    let nt = (u32_at(shm, TRAIL_COUNT_OFF) as usize).min(MAX_TRAILS);
    let np = (u32_at(shm, POINT_COUNT_OFF) as usize).min(MAX_POINTS);
    let t = Table {
        map: u32_at(shm, MAP_OFF),
        icons: (0..ni)
            .map(|i| Icon::decode(&shm[ICONS_OFF + i * ICON_LEN..][..ICON_LEN]))
            .collect(),
        trails: (0..nt)
            .map(|i| Trail::decode(&shm[TRAILS_OFF + i * TRAIL_LEN..][..TRAIL_LEN]))
            .filter(|t| t.first as usize + t.count as usize <= np)
            .collect(),
        points: if want_points {
            (0..np)
                .map(|i| {
                    let o = POINTS_OFF + i * POINT_LEN;
                    pos([f32_at(shm, o), f32_at(shm, o + 4), f32_at(shm, o + 8)])
                })
                .collect()
        } else {
            Vec::new()
        },
        geom_gen: u64_at(shm, GEOM_GEN_OFF),
        atlas_gen: u64_at(shm, ATLAS_GEN_OFF),
        clear: clear(f32_at(shm, CLEAR_OFF)),
    };
    std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
    if seq(shm) != Some(s) {
        return None;
    }
    if now_ms.saturating_sub(hb) > STALE_MS {
        return Some((s, Table::default()));
    }
    Some((s, t))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icon(id: u32) -> Icon {
        Icon {
            pos: [1.0, 2.0, 3.0],
            size: 1.5,
            min_px: 8.0,
            max_px: 64.0,
            fade_near: 10.0,
            fade_far: -1.0,
            color: 0xff80_40c0, // public-check:ok
            cell: 3,
            flags: FIXED,
            rot: [10.0, 20.0, 30.0],
            id,
            layer: 1,
        }
    }
    fn trail(first: u32, count: u32) -> Trail {
        Trail {
            first,
            count,
            width: 0.8,
            cell: 2,
            flags: WALL | BREAKS,
            color: 0x80ff_ffff, // public-check:ok
            anim: 0.5,
            fade_near: -1.0,
            fade_far: 300.0,
            min: [0.0, 0.0, 0.0],
            max: [2.0, 2.0, 2.0],
            id: 9,
            layer: 2,
        }
    }
    fn table() -> Table {
        Table {
            map: 50,
            icons: vec![
                icon(1),
                Icon {
                    flags: HIDDEN,
                    ..icon(2)
                },
            ],
            trails: vec![trail(0, 3)],
            points: vec![[0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [2.0, 2.0, 2.0]],
            geom_gen: 4,
            atlas_gen: 6,
            clear: 2.0,
        }
    }

    #[test]
    fn layers_roundtrip() {
        let mut shm = vec![0u8; FILE_LEN];
        assert!(read(&shm, 0, true).is_none(), "not written yet");
        write(&mut shm, &table(), 1000);
        let (s, got) = read(&shm, 1500, true).unwrap();
        assert_eq!(s & 1, 0);
        assert_eq!(got, table());
    }

    #[test]
    fn clear_radius_is_clamped() {
        let mut shm = vec![0u8; FILE_LEN];
        for (v, want) in [(-3.0, 0.0), (f32::NAN, 0.0), (f32::INFINITY, 0.0), (50.0, MAX_CLEAR), (1.5, 1.5)] {
            write(&mut shm, &Table { clear: v, ..table() }, 1000);
            assert_eq!(read(&shm, 1000, false).unwrap().1.clear, want, "{v}");
        }
    }

    #[test]
    fn read_without_points_skips_them() {
        let mut shm = vec![0u8; FILE_LEN];
        write(&mut shm, &table(), 1000);
        let (_, got) = read(&shm, 1000, false).unwrap();
        assert!(got.points.is_empty());
        assert_eq!(got.trails, table().trails);
        assert_eq!(got.icons, table().icons);
    }

    #[test]
    fn set_flags_changes_only_flags_and_seq() {
        let mut shm = vec![0u8; FILE_LEN];
        write(&mut shm, &table(), 1000);
        let before = shm.clone();
        let (s0, _) = read(&shm, 1000, true).unwrap();
        set_flags(
            &mut shm,
            &[(0, HIDDEN), (1, 0), (99, HIDDEN)],
            &[(0, HIDDEN)],
            1000,
        );
        let (s1, got) = read(&shm, 1000, true).unwrap();
        assert!(s1 > s0);
        assert_eq!(got.geom_gen, 4);
        assert_eq!(
            (got.icons[0].flags, got.icons[1].flags, got.trails[0].flags),
            (HIDDEN, 0, HIDDEN)
        );
        let mut want = table();
        want.icons[0].flags = HIDDEN;
        want.icons[1].flags = 0;
        want.trails[0].flags = HIDDEN;
        assert_eq!(got, want);
        let changed: Vec<usize> = (0..FILE_LEN).filter(|&i| before[i] != shm[i]).collect();
        for i in changed {
            assert!(
                (SEQ_OFF..SEQ_OFF + 8).contains(&i)
                    || i == ICONS_OFF + ICON_FLAGS
                    || i == ICONS_OFF + ICON_LEN + ICON_FLAGS
                    || i == TRAILS_OFF + TRAIL_FLAGS,
                "byte {i} changed"
            );
        }
    }

    #[test]
    fn stale_heartbeat_reads_empty() {
        let mut shm = vec![0u8; FILE_LEN];
        write(&mut shm, &table(), 1000);
        assert_eq!(read(&shm, 1000 + STALE_MS, true).unwrap().1, table());
        let (_, got) = read(&shm, 1000 + STALE_MS + 1, true).unwrap();
        assert_eq!(got, Table::default());
        heartbeat(&mut shm, 9000);
        assert_eq!(read(&shm, 9001, true).unwrap().1, table());
    }

    #[test]
    fn decode_clamps_counts_ranges_and_cells() {
        let mut shm = vec![0u8; FILE_LEN];
        let mut t = table();
        t.trails.push(trail(2, 5)); // runs past the 3 points
        t.trails.push(trail(0, 2));
        t.icons[0].pos[0] = f32::NAN;
        t.icons[0].cell = 5000;
        t.icons[0].size = 5000.0;
        t.icons[0].min_px = 900.0;
        t.icons[0].max_px = 100.0;
        t.icons[1].max_px = 1e9;
        t.trails[0].width = -3.0;
        t.trails[0].cell = 5000;
        write(&mut shm, &t, 1000);
        let (_, got) = read(&shm, 1000, true).unwrap();
        assert_eq!(got.trails.len(), 2, "the trail past the points is dropped");
        assert_eq!(got.trails[1].count, 2);
        assert_eq!(got.icons[0].pos[0], 0.0);
        assert_eq!(got.icons[0].cell, 0);
        assert_eq!(got.icons[0].size, 1000.0);
        assert!(got.icons[0].min_px <= got.icons[0].max_px);
        assert_eq!(got.icons[1].max_px, 4096.0);
        assert_eq!(got.trails[0].width, 0.0);
        assert_eq!(got.trails[0].cell, 0);
        // Counts from a garbage file.
        shm[ICON_COUNT_OFF..ICON_COUNT_OFF + 4].copy_from_slice(&99_999u32.to_le_bytes());
        shm[TRAIL_COUNT_OFF..TRAIL_COUNT_OFF + 4].copy_from_slice(&99_999u32.to_le_bytes());
        shm[POINT_COUNT_OFF..POINT_COUNT_OFF + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        let (_, got) = read(&shm, 1000, true).unwrap();
        assert_eq!(got.icons.len(), 99_999.min(MAX_ICONS));
        assert!(got.trails.len() <= MAX_TRAILS);
        assert_eq!(got.points.len(), MAX_POINTS);
        // Foreign, short, mid-write.
        assert!(read(&shm[..1000], 1000, true).is_none());
        shm[SEQ_OFF] |= 1;
        assert!(read(&shm, 1000, true).is_none());
    }
}
