//! Character outline settings: what the overlay host hands the DLL so it can outline the
//! player's own character. The host checks the plugin's grant, clamps every value and writes
//! them here.
//!
//! The settings live in their own small shared file, `axidps-outline` in the shared folder
//! (`axidps_protocol::shared`: `/dev/shm/axidps-<uid>` on Linux), next to the texstyle file:
//!
//! ```text
//! 0   u32 magic, u32 version, u64 seq (bumped after each complete write; odd while writing)
//! 16  u64 reserved, u64 host heartbeat ms
//! 32  REC_LEN-byte record (see `Settings::encode`):
//!       +0 u32 flags (bit 0 on, bit 1 pve, bit 2 wvw, bit 3 outline)
//!       +4 f32 thickness, +8 f32 fill, +12 f32 x3 color, +24 f32 x3 fill_color
//!       +36 u32 marker flags (bit 0 ring, 1 glow, 2 chevron, 3 beam, 4 pip, 5 border,
//!           6 fit_race, 7 fade, 8 arrow, 9 hide_map, 10 hide_unfocused)
//!       +40 27 x f32 marker values, in `Markers` field order: color x3, opacity,
//!           border_color x3, border_width, ring_radius, glow_width, glow_amount, glow_height,
//!           race_heights x5, pip_base, chevron_base, pip_nudge, chevron_nudge, chevron_size,
//!           beam_height, beam_width, fade_near, fade_far, arrow_size
//!       +148 12 zero bytes
//! ```
//!
//! Every multi-byte value is little-endian. The DLL only acts on settings whose heartbeat is
//! fresh, so the outline vanishes when the host stops.

pub const MAGIC: u32 = 0x4C4F_5841; // "AXOL" public-check:ok
pub const VERSION: u32 = 2;
pub const SEQ_OFF: usize = 8;
pub const HB_OFF: usize = 24;
pub const REC_OFF: usize = 32;
pub const REC_LEN: usize = 160;
pub const FILE_LEN: usize = REC_OFF + REC_LEN;
/// Settings whose host heartbeat is older than this are ignored.
pub const STALE_MS: u64 = 5_000;

const F_ON: u32 = 1;
const F_PVE: u32 = 2;
const F_WVW: u32 = 4;
const F_OUTLINE: u32 = 8;
const F_ALL: u32 = F_ON | F_PVE | F_WVW | F_OUTLINE;

const MARKER_FLAGS_OFF: usize = 36;
const MARKER_FLOATS_OFF: usize = 40;
const MARKER_FLOATS: usize = 27;
const MARKER_FLAGS_ALL: u32 = (1 << 11) - 1;

/// The on-screen character markers' settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Markers {
    pub ring: bool,
    pub glow: bool,
    pub chevron: bool,
    pub beam: bool,
    pub pip: bool,
    pub border: bool,
    pub fit_race: bool,
    pub fade: bool,
    pub arrow: bool,
    pub hide_map: bool,
    pub hide_unfocused: bool,
    /// Marker colour, channels 0..=1.
    pub color: [f32; 3],
    /// 0.05..=1.
    pub opacity: f32,
    pub border_color: [f32; 3],
    /// 0.5..=8.
    pub border_width: f32,
    /// 0.2..=2.5.
    pub ring_radius: f32,
    /// 0.4..=2.
    pub glow_width: f32,
    /// 0..=2.
    pub glow_amount: f32,
    /// 0.8..=3.2.
    pub glow_height: f32,
    /// Per race (MumbleLink 0..=4), each 0.5..=3.5.
    pub race_heights: [f32; 5],
    /// 0..=3.5.
    pub pip_base: f32,
    pub chevron_base: f32,
    /// -0.5..=1.5.
    pub pip_nudge: f32,
    pub chevron_nudge: f32,
    /// 8..=80.
    pub chevron_size: f32,
    /// 0.5..=6.
    pub beam_height: f32,
    /// 2..=40.
    pub beam_width: f32,
    /// 0.5..=30.
    pub fade_near: f32,
    /// 1..=60, then at least `fade_near + 0.5`.
    pub fade_far: f32,
    /// 8..=48.
    pub arrow_size: f32,
}

impl Markers {
    pub const DEFAULT: Markers = Markers {
        ring: false,
        glow: false,
        chevron: false,
        beam: false,
        pip: false,
        border: true,
        fit_race: true,
        fade: true,
        arrow: true,
        hide_map: true,
        hide_unfocused: true,
        color: [0.16, 0.92, 0.78],
        opacity: 0.90,
        border_color: [1.0, 1.0, 1.0],
        border_width: 2.0,
        ring_radius: 0.6,
        glow_width: 1.0,
        glow_amount: 0.5,
        glow_height: 1.9,
        race_heights: [1.05, 2.35, 2.05, 2.75, 2.00],
        pip_base: 2.20,
        chevron_base: 2.20,
        pip_nudge: 0.20,
        chevron_nudge: 0.45,
        chevron_size: 24.0,
        beam_height: 3.0,
        beam_width: 12.0,
        fade_near: 3.0,
        fade_far: 14.0,
        arrow_size: 18.0,
    };

    /// Any of the five elements (ring, glow, chevron, beam, pip) is on.
    pub fn any(&self) -> bool {
        self.ring || self.glow || self.chevron || self.beam || self.pip
    }

    /// Every value forced into its range (a non-finite value becomes the default).
    pub fn clamped(mut self) -> Self {
        let d = Markers::DEFAULT;
        self.color = clamp_color(self.color, d.color);
        self.opacity = clampf(self.opacity, 0.05, 1.0, d.opacity);
        self.border_color = clamp_color(self.border_color, d.border_color);
        self.border_width = clampf(self.border_width, 0.5, 8.0, d.border_width);
        self.ring_radius = clampf(self.ring_radius, 0.2, 2.5, d.ring_radius);
        self.glow_width = clampf(self.glow_width, 0.4, 2.0, d.glow_width);
        self.glow_amount = clampf(self.glow_amount, 0.0, 2.0, d.glow_amount);
        self.glow_height = clampf(self.glow_height, 0.8, 3.2, d.glow_height);
        for i in 0..5 {
            self.race_heights[i] = clampf(self.race_heights[i], 0.5, 3.5, d.race_heights[i]);
        }
        self.pip_base = clampf(self.pip_base, 0.0, 3.5, d.pip_base);
        self.chevron_base = clampf(self.chevron_base, 0.0, 3.5, d.chevron_base);
        self.pip_nudge = clampf(self.pip_nudge, -0.5, 1.5, d.pip_nudge);
        self.chevron_nudge = clampf(self.chevron_nudge, -0.5, 1.5, d.chevron_nudge);
        self.chevron_size = clampf(self.chevron_size, 8.0, 80.0, d.chevron_size);
        self.beam_height = clampf(self.beam_height, 0.5, 6.0, d.beam_height);
        self.beam_width = clampf(self.beam_width, 2.0, 40.0, d.beam_width);
        self.fade_near = clampf(self.fade_near, 0.5, 30.0, d.fade_near);
        let far = clampf(self.fade_far, 1.0, 60.0, d.fade_far);
        self.fade_far = far.max(self.fade_near + 0.5).clamp(1.0, 60.0);
        self.arrow_size = clampf(self.arrow_size, 8.0, 48.0, d.arrow_size);
        self
    }

    fn flags(&self) -> u32 {
        [
            self.ring,
            self.glow,
            self.chevron,
            self.beam,
            self.pip,
            self.border,
            self.fit_race,
            self.fade,
            self.arrow,
            self.hide_map,
            self.hide_unfocused,
        ]
        .iter()
        .enumerate()
        .fold(0, |a, (i, &b)| a | ((b as u32) << i))
    }

    fn floats(&self) -> [f32; MARKER_FLOATS] {
        let c = self.color;
        let b = self.border_color;
        let r = self.race_heights;
        [
            c[0],
            c[1],
            c[2],
            self.opacity,
            b[0],
            b[1],
            b[2],
            self.border_width,
            self.ring_radius,
            self.glow_width,
            self.glow_amount,
            self.glow_height,
            r[0],
            r[1],
            r[2],
            r[3],
            r[4],
            self.pip_base,
            self.chevron_base,
            self.pip_nudge,
            self.chevron_nudge,
            self.chevron_size,
            self.beam_height,
            self.beam_width,
            self.fade_near,
            self.fade_far,
            self.arrow_size,
        ]
    }
}

impl Default for Markers {
    fn default() -> Self {
        Markers::DEFAULT
    }
}

/// The outline's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub on: bool,
    /// Drawn in PvE (everything that is neither WvW nor PvP).
    pub pve: bool,
    pub wvw: bool,
    /// The character outline itself is drawn (the markers are separate).
    pub outline: bool,
    /// Outline thickness in pixels, 1..=8.
    pub thickness: f32,
    /// Opacity of the shading inside the outline, 0..=0.6.
    pub fill: f32,
    /// Outline colour, channels 0..=1.
    pub color: [f32; 3],
    /// Colour of the inside shading, channels 0..=1.
    pub fill_color: [f32; 3],
    pub markers: Markers,
}

impl Settings {
    pub const DEFAULT: Settings = Settings {
        on: false,
        pve: true,
        wvw: true,
        outline: true,
        thickness: 3.0,
        fill: 0.15,
        color: [0.2, 1.0, 0.9],
        fill_color: [0.2, 1.0, 0.9],
        markers: Markers::DEFAULT,
    };
}

impl Default for Settings {
    fn default() -> Self {
        Settings::DEFAULT
    }
}

fn clampf(v: f32, lo: f32, hi: f32, def: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { def }
}

fn clamp_color(c: [f32; 3], def: [f32; 3]) -> [f32; 3] {
    [
        clampf(c[0], 0.0, 1.0, def[0]),
        clampf(c[1], 0.0, 1.0, def[1]),
        clampf(c[2], 0.0, 1.0, def[2]),
    ]
}

impl Settings {
    /// Every value forced into its range (a non-finite value becomes the default).
    pub fn clamped(mut self) -> Self {
        let d = Settings::DEFAULT;
        self.thickness = clampf(self.thickness, 1.0, 8.0, d.thickness);
        self.fill = clampf(self.fill, 0.0, 0.6, d.fill);
        self.color = clamp_color(self.color, d.color);
        self.fill_color = clamp_color(self.fill_color, d.fill_color);
        self.markers = self.markers.clamped();
        self
    }

    pub fn encode(&self) -> [u8; REC_LEN] {
        let s = self.clamped();
        let mut b = [0u8; REC_LEN];
        let flags = (s.on as u32 * F_ON)
            | (s.pve as u32 * F_PVE)
            | (s.wvw as u32 * F_WVW)
            | (s.outline as u32 * F_OUTLINE);
        b[0..4].copy_from_slice(&flags.to_le_bytes());
        let floats = [
            s.thickness,
            s.fill,
            s.color[0],
            s.color[1],
            s.color[2],
            s.fill_color[0],
            s.fill_color[1],
            s.fill_color[2],
        ];
        for (i, v) in floats.iter().enumerate() {
            b[4 + i * 4..8 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        b[MARKER_FLAGS_OFF..MARKER_FLAGS_OFF + 4].copy_from_slice(&s.markers.flags().to_le_bytes());
        for (i, v) in s.markers.floats().iter().enumerate() {
            let o = MARKER_FLOATS_OFF + i * 4;
            b[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
        b
    }

    /// `b` must hold at least REC_LEN bytes.
    pub fn decode(b: &[u8]) -> Self {
        let f = |i: usize| f32::from_le_bytes(b[4 + i * 4..8 + i * 4].try_into().unwrap());
        let m = |i: usize| {
            let o = MARKER_FLOATS_OFF + i * 4;
            f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
        };
        let flags = u32::from_le_bytes(b[0..4].try_into().unwrap()) & F_ALL;
        let mf = u32::from_le_bytes(
            b[MARKER_FLAGS_OFF..MARKER_FLAGS_OFF + 4]
                .try_into()
                .unwrap(),
        ) & MARKER_FLAGS_ALL;
        let bit = |i: u32| mf & (1 << i) != 0;
        Settings {
            on: flags & F_ON != 0,
            pve: flags & F_PVE != 0,
            wvw: flags & F_WVW != 0,
            outline: flags & F_OUTLINE != 0,
            thickness: f(0),
            fill: f(1),
            color: [f(2), f(3), f(4)],
            fill_color: [f(5), f(6), f(7)],
            markers: Markers {
                ring: bit(0),
                glow: bit(1),
                chevron: bit(2),
                beam: bit(3),
                pip: bit(4),
                border: bit(5),
                fit_race: bit(6),
                fade: bit(7),
                arrow: bit(8),
                hide_map: bit(9),
                hide_unfocused: bit(10),
                color: [m(0), m(1), m(2)],
                opacity: m(3),
                border_color: [m(4), m(5), m(6)],
                border_width: m(7),
                ring_radius: m(8),
                glow_width: m(9),
                glow_amount: m(10),
                glow_height: m(11),
                race_heights: [m(12), m(13), m(14), m(15), m(16)],
                pip_base: m(17),
                chevron_base: m(18),
                pip_nudge: m(19),
                chevron_nudge: m(20),
                chevron_size: m(21),
                beam_height: m(22),
                beam_width: m(23),
                fade_near: m(24),
                fade_far: m(25),
                arrow_size: m(26),
            },
        }
        .clamped()
    }
}

/// Write the settings: seq goes odd, the record is written, seq goes even.
pub fn write(shm: &mut [u8], s: &Settings, now_ms: u64) {
    let seq = u64::from_le_bytes(shm[SEQ_OFF..SEQ_OFF + 8].try_into().unwrap());
    let odd = (seq | 1).wrapping_add(if seq & 1 == 1 { 2 } else { 0 });
    shm[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    shm[4..8].copy_from_slice(&VERSION.to_le_bytes());
    shm[SEQ_OFF..SEQ_OFF + 8].copy_from_slice(&odd.to_le_bytes());
    std::sync::atomic::fence(std::sync::atomic::Ordering::Release);
    shm[REC_OFF..REC_OFF + REC_LEN].copy_from_slice(&s.encode());
    heartbeat(shm, now_ms);
    std::sync::atomic::fence(std::sync::atomic::Ordering::Release);
    shm[SEQ_OFF..SEQ_OFF + 8].copy_from_slice(&odd.wrapping_add(1).to_le_bytes());
}

/// The host is alive (written about once a second).
pub fn heartbeat(shm: &mut [u8], now_ms: u64) {
    shm[HB_OFF..HB_OFF + 8].copy_from_slice(&now_ms.to_le_bytes());
}

/// The seq a reader compares to tell whether to read again (None while mid-write, short or not ours).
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

/// Read the settings, or None if the file is short, foreign, mid-write, or its host has gone quiet.
pub fn read(shm: &[u8], now_ms: u64) -> Option<(u64, Settings)> {
    let s = seq(shm)?;
    std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
    let hb = u64::from_le_bytes(shm[HB_OFF..HB_OFF + 8].try_into().unwrap());
    let settings = Settings::decode(&shm[REC_OFF..REC_OFF + REC_LEN]);
    std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
    if seq(shm) != Some(s) || now_ms.saturating_sub(hb) > STALE_MS {
        return None;
    }
    Some((s, settings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_spec() {
        let d = Settings::default();
        assert!(!d.on && d.pve && d.wvw);
        assert_eq!((d.thickness, d.fill), (3.0, 0.15));
        assert_eq!(d.color, [0.2, 1.0, 0.9]);
        assert_eq!(d.fill_color, [0.2, 1.0, 0.9]);
    }

    #[test]
    fn marker_defaults_match_the_spec() {
        let d = Settings::default();
        assert!(d.outline);
        let m = Markers::default();
        assert!(!m.any());
        assert_eq!(d.markers, m);
        assert!(!m.ring && !m.glow && !m.chevron && !m.beam && !m.pip);
        assert!(m.border && m.fit_race && m.fade && m.arrow && m.hide_map && m.hide_unfocused);
        assert_eq!(m.color, [0.16, 0.92, 0.78]);
        assert_eq!((m.opacity, m.border_width), (0.90, 2.0));
        assert_eq!(m.border_color, [1.0, 1.0, 1.0]);
        assert_eq!(
            (m.ring_radius, m.glow_width, m.glow_amount, m.glow_height),
            (0.6, 1.0, 0.5, 1.9)
        );
        assert_eq!(m.race_heights, [1.05, 2.35, 2.05, 2.75, 2.00]);
        assert_eq!((m.pip_base, m.chevron_base), (2.20, 2.20));
        assert_eq!((m.pip_nudge, m.chevron_nudge), (0.20, 0.45));
        assert_eq!(
            (m.chevron_size, m.beam_height, m.beam_width),
            (24.0, 3.0, 12.0)
        );
        assert_eq!((m.fade_near, m.fade_far, m.arrow_size), (3.0, 14.0, 18.0));
        assert_eq!(Settings::DEFAULT, d);
    }

    fn non_default_markers() -> Markers {
        Markers {
            ring: true,
            glow: false,
            chevron: true,
            beam: false,
            pip: true,
            border: false,
            fit_race: false,
            fade: false,
            arrow: false,
            hide_map: false,
            hide_unfocused: false,
            color: [0.5, 0.25, 0.75],
            opacity: 0.5,
            border_color: [0.0, 0.5, 1.0],
            border_width: 4.0,
            ring_radius: 1.5,
            glow_width: 1.5,
            glow_amount: 1.25,
            glow_height: 2.5,
            race_heights: [1.0, 1.5, 2.0, 2.5, 3.0],
            pip_base: 1.5,
            chevron_base: 2.5,
            pip_nudge: -0.25,
            chevron_nudge: 1.0,
            chevron_size: 40.0,
            beam_height: 4.0,
            beam_width: 20.0,
            fade_near: 5.0,
            fade_far: 20.0,
            arrow_size: 30.0,
        }
    }

    #[test]
    fn round_trip() {
        let s = Settings {
            on: true,
            pve: false,
            wvw: true,
            outline: false,
            thickness: 5.0,
            fill: 0.4,
            color: [0.1, 0.5, 0.75],
            fill_color: [1.0, 0.25, 0.0],
            markers: non_default_markers(),
        };
        let mut f = vec![0u8; FILE_LEN];
        write(&mut f, &s, 1_000);
        let (seq, got) = read(&f, 1_000).expect("fresh file reads");
        assert!(seq > 0 && seq % 2 == 0);
        assert_eq!(got, s);
        write(&mut f, &s, 1_000);
        assert!(read(&f, 1_000).unwrap().0 > seq);
    }

    #[test]
    fn hostile_values_are_clamped() {
        let s = Settings {
            on: true,
            pve: false,
            wvw: true,
            outline: true,
            thickness: 99.0,
            fill: -1.0,
            color: [f32::NAN, 2.0, -3.0],
            fill_color: [0.5, f32::INFINITY, 0.0],
            markers: Markers::DEFAULT,
        };
        let c = Settings::decode(&s.encode());
        assert_eq!((c.thickness, c.fill), (8.0, 0.0));
        assert_eq!(c.color, [0.2, 1.0, 0.0]);
        assert_eq!(c.fill_color, [0.5, 1.0, 0.0]);
        let mut raw = s.encode();
        raw[0] = 0xff;
        raw[4..8].copy_from_slice(&f32::NAN.to_le_bytes());
        let d = Settings::decode(&raw);
        assert!(d.on && d.pve && d.wvw);
        assert_eq!(d.thickness, 3.0);
    }

    #[test]
    fn hostile_marker_values_are_clamped() {
        let mut m = Markers::DEFAULT;
        m.opacity = f32::NAN;
        m.border_width = 99.0;
        m.race_heights[3] = -1.0;
        m.fade_near = 30.0;
        m.fade_far = 1.0;
        m.pip_nudge = -9.0;
        let s = Settings {
            markers: m,
            ..Settings::DEFAULT
        };
        let c = Settings::decode(&s.encode()).markers;
        assert_eq!(c.opacity, 0.90);
        assert_eq!(c.border_width, 8.0);
        assert_eq!(c.race_heights[3], 0.5);
        assert_eq!((c.fade_near, c.fade_far), (30.0, 30.5));
        assert_eq!(c.pip_nudge, -0.5);
        // Unknown marker flag bits are masked off.
        let mut raw = s.encode();
        raw[36..40].copy_from_slice(&0xffff_ffffu32.to_le_bytes());
        let d = Settings::decode(&raw).markers;
        assert!(d.ring && d.hide_unfocused);
    }

    #[test]
    fn torn_write_reads_none() {
        let mut f = vec![0u8; FILE_LEN];
        write(&mut f, &Settings::default(), 1_000);
        assert!(read(&f, 1_000).is_some());
        let s = u64::from_le_bytes(f[SEQ_OFF..SEQ_OFF + 8].try_into().unwrap());
        f[SEQ_OFF..SEQ_OFF + 8].copy_from_slice(&(s + 1).to_le_bytes());
        assert!(read(&f, 1_000).is_none());
    }

    #[test]
    fn stale_heartbeat_reads_none() {
        let mut f = vec![0u8; FILE_LEN];
        write(&mut f, &Settings::default(), 1_000);
        assert!(read(&f, 6_000).is_some());
        assert!(read(&f, 6_001).is_none());
        heartbeat(&mut f, 6_000);
        assert!(read(&f, 6_001).is_some());
    }

    #[test]
    fn bad_magic_short_or_wrong_version_reads_none() {
        let mut f = vec![0u8; FILE_LEN];
        write(&mut f, &Settings::default(), 1_000);
        assert!(read(&f[..FILE_LEN - 1], 1_000).is_none());
        let mut m = f.clone();
        m[0] ^= 0xff;
        assert!(read(&m, 1_000).is_none());
        let mut v = f.clone();
        v[4..8].copy_from_slice(&1u32.to_le_bytes());
        assert!(read(&v, 1_000).is_none());
        let mut v3 = f.clone();
        v3[4..8].copy_from_slice(&3u32.to_le_bytes());
        assert!(read(&v3, 1_000).is_none());
    }
}
