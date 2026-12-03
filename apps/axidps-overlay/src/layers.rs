//! World layers, host side: plugins hand over a map's icons and trails (the SDK's
//! `world.layer(name).set(...)`, chunked by the page); this validates them, reads their textures
//! and `.trl` trail files from the plugin's file storage, packs the atlas, merges every enabled
//! plugin's layers for the current map within the caps and writes the two shared files the game
//! DLL reads (`axidps_overlay_shm::layers` and `::atlas`).
//!
//! One worker thread owns the model and does all the work, so jobs take effect in the order they
//! were asked. Commit order: the atlas file first (when it changed), then the layers table naming
//! the atlas it was written with, so the DLL never pairs new cells with an old atlas.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use axidps_overlay_shm::atlas as atlas_wire;
use axidps_overlay_shm::layers::{
    self as wire, MAX_ICONS, MAX_POINTS, MAX_TRAIL_POINTS, MAX_TRAILS,
};
use serde_json::{Value, json};

use crate::atlas::Atlas;
use crate::files::Stores;
use axidps_plugins::files::Store;

/// Layers one plugin may keep.
pub const MAX_LAYERS_PER_PLUGIN: usize = 4;

/// An icon as the SDK hands it over, defaults filled in. `color` is RGBA 0-255; `alpha` is
/// multiplied into it when written.
#[derive(Clone, Debug, PartialEq)]
pub struct IconIn {
    pub id: u32,
    pub pos: [f32; 3],
    pub texture: Option<String>,
    pub size: f32,
    pub min_size: f32,
    pub max_size: f32,
    pub alpha: f32,
    pub color: [u8; 4],
    pub fade_near: f32,
    pub fade_far: f32,
    pub rotate: Option<[f32; 3]>,
    pub hidden: bool,
}

/// A trail as the SDK hands it over: exactly one of `points` and `file`.
#[derive(Clone, Debug, PartialEq)]
pub struct TrailIn {
    pub id: u32,
    pub points: Option<Vec<[f32; 3]>>,
    pub file: Option<String>,
    pub texture: Option<String>,
    pub width: f32,
    pub alpha: f32,
    pub color: [u8; 4],
    pub anim_speed: f32,
    pub fade_near: f32,
    pub fade_far: f32,
    pub wall: bool,
    pub hidden: bool,
}

/// A number field: absent or null gives `default`; anything but a finite number is an error.
fn num(v: &Value, key: &str, default: f32) -> Option<f32> {
    match v.get(key) {
        None | Some(Value::Null) => Some(default),
        Some(x) => {
            let f = x.as_f64()? as f32;
            f.is_finite().then_some(f)
        }
    }
}

fn nonneg(v: &Value, key: &str, default: f32) -> Option<f32> {
    num(v, key, default).filter(|x| *x >= 0.0)
}

fn flag(v: &Value, key: &str) -> Option<bool> {
    match v.get(key) {
        None | Some(Value::Null) => Some(false),
        Some(x) => x.as_bool(),
    }
}

fn text(v: &Value, key: &str) -> Option<Option<String>> {
    match v.get(key) {
        None | Some(Value::Null) => Some(None),
        Some(x) => x.as_str().map(|s| Some(s.to_string())),
    }
}

fn vec3(v: &Value) -> Option<[f32; 3]> {
    let a = v.as_array()?;
    if a.len() != 3 {
        return None;
    }
    let mut out = [0.0f32; 3];
    for (o, x) in out.iter_mut().zip(a) {
        let f = x.as_f64()? as f32;
        if !f.is_finite() {
            return None;
        }
        *o = f;
    }
    Some(out)
}

fn id(v: &Value) -> Option<u32> {
    u32::try_from(v.get("id")?.as_u64()?).ok()
}

/// `"#rrggbb"`, `"#rrggbbaa"`, `[r,g,b]` or `[r,g,b,a]` (0-255).
fn color(v: &Value) -> Option<[u8; 4]> {
    match v {
        Value::String(s) => {
            let h = s.strip_prefix('#')?;
            if !h.is_ascii() || (h.len() != 6 && h.len() != 8) {
                return None;
            }
            let b = |i: usize| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).ok();
            Some([b(0)?, b(1)?, b(2)?, if h.len() == 8 { b(3)? } else { 255 }])
        }
        Value::Array(a) if a.len() == 3 || a.len() == 4 => {
            let mut out = [255u8; 4];
            for (o, x) in out.iter_mut().zip(a) {
                let f = x.as_f64()?;
                if !(0.0..=255.0).contains(&f) {
                    return None;
                }
                *o = f.round() as u8;
            }
            Some(out)
        }
        _ => None,
    }
}

fn paint(v: &Value) -> Option<[u8; 4]> {
    match v.get("color") {
        None | Some(Value::Null) => Some([255; 4]),
        Some(c) => color(c),
    }
}

/// One SDK icon object, or `"bad icon: <field>"`.
pub fn icon(v: &Value) -> Result<IconIn, String> {
    let bad = |f: &str| format!("bad icon: {f}");
    if !v.is_object() {
        return Err(bad("id"));
    }
    Ok(IconIn {
        id: id(v).ok_or_else(|| bad("id"))?,
        pos: v.get("pos").and_then(vec3).ok_or_else(|| bad("pos"))?,
        texture: text(v, "texture").ok_or_else(|| bad("texture"))?,
        size: nonneg(v, "size", 1.0).ok_or_else(|| bad("size"))?,
        min_size: nonneg(v, "minSize", 0.0).ok_or_else(|| bad("minSize"))?,
        max_size: nonneg(v, "maxSize", 2048.0).ok_or_else(|| bad("maxSize"))?,
        alpha: num(v, "alpha", 1.0).ok_or_else(|| bad("alpha"))?.clamp(0.0, 1.0),
        color: paint(v).ok_or_else(|| bad("color"))?,
        fade_near: num(v, "fadeNear", -1.0).ok_or_else(|| bad("fadeNear"))?,
        fade_far: num(v, "fadeFar", -1.0).ok_or_else(|| bad("fadeFar"))?,
        rotate: match v.get("rotate") {
            None | Some(Value::Null) => None,
            Some(r) => Some(vec3(r).ok_or_else(|| bad("rotate"))?),
        },
        hidden: flag(v, "hidden").ok_or_else(|| bad("hidden"))?,
    })
}

/// One SDK trail object, or `"bad trail: <field>"` (`"trail too long"` for inline points over
/// `MAX_TRAIL_POINTS`).
pub fn trail(v: &Value) -> Result<TrailIn, String> {
    let bad = |f: &str| format!("bad trail: {f}");
    if !v.is_object() {
        return Err(bad("id"));
    }
    let given = |k: &str| !matches!(v.get(k), None | Some(Value::Null));
    if given("points") == given("file") {
        return Err(bad("points"));
    }
    let points = match v.get("points") {
        None | Some(Value::Null) => None,
        Some(p) => {
            let a = p.as_array().ok_or_else(|| bad("points"))?;
            if a.len() > MAX_TRAIL_POINTS {
                return Err("trail too long".into());
            }
            Some(a.iter().map(vec3).collect::<Option<Vec<_>>>().ok_or_else(|| bad("points"))?)
        }
    };
    Ok(TrailIn {
        id: id(v).ok_or_else(|| bad("id"))?,
        points,
        file: text(v, "file").ok_or_else(|| bad("file"))?,
        texture: text(v, "texture").ok_or_else(|| bad("texture"))?,
        width: nonneg(v, "width", 1.0).ok_or_else(|| bad("width"))?,
        alpha: num(v, "alpha", 1.0).ok_or_else(|| bad("alpha"))?.clamp(0.0, 1.0),
        color: paint(v).ok_or_else(|| bad("color"))?,
        anim_speed: num(v, "animSpeed", 1.0).ok_or_else(|| bad("animSpeed"))?,
        fade_near: num(v, "fadeNear", -1.0).ok_or_else(|| bad("fadeNear"))?,
        fade_far: num(v, "fadeFar", -1.0).ok_or_else(|| bad("fadeFar"))?,
        wall: flag(v, "wall").ok_or_else(|| bad("wall"))?,
        hidden: flag(v, "hidden").ok_or_else(|| bad("hidden"))?,
    })
}

/// A TacO `.trl` file: `i32` version, `i32` map id, then `f32` x, y, z triples (little-endian).
/// A trailing partial triple is ignored. A point at exactly (0, 0, 0) is a break in the line;
/// it stays in the list. A non-finite point is turned into a break too.
pub fn trl(bytes: &[u8]) -> Result<(u32, Vec<[f32; 3]>), String> {
    if bytes.len() < 8 {
        return Err("bad trail file".into());
    }
    let map = i32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let body = &bytes[8..];
    if body.len() / 12 > MAX_TRAIL_POINTS {
        return Err("trail too long".into());
    }
    let f = |c: &[u8]| f32::from_le_bytes(c.try_into().unwrap());
    // A point with a NaN or infinite value becomes (0, 0, 0): a break, like TacO's own gaps.
    let pts = body
        .chunks_exact(12)
        .map(|c| [f(&c[0..4]), f(&c[4..8]), f(&c[8..12])])
        .map(|p| if p.iter().all(|v| v.is_finite()) { p } else { [0.0; 3] })
        .collect();
    Ok((map.max(0) as u32, pts))
}

/// What the main thread asks for.
#[derive(Debug)]
pub enum LayerJob {
    /// Start collecting a layer's next contents (`n`: the page's call number; `files`: the plugin
    /// has the files permission, so textures and trail files may be named).
    Begin { plugin: String, name: String, map: u32, n: u64, files: bool },
    Icons { plugin: String, name: String, items: Vec<Value> },
    Trails { plugin: String, name: String, items: Vec<Value> },
    /// Make what was collected the layer; answers `n`.
    Commit { n: u64, plugin: String, name: String },
    Hide { plugin: String, name: String, ids: Vec<u32> },
    Show { plugin: String, name: String, ids: Vec<u32> },
    Clear { plugin: String, name: String },
    /// All of a plugin's layers.
    Drop { plugin: String },
    /// The enabled plugins, in cap priority order; the others' layers go.
    Enabled(Vec<String>),
    /// The player's map (from the pose; 0 is ignored): the table holds that map's layers.
    Map(u32),
    /// Metres around the player's character where trails fade out (0 off; the player's setting).
    ClearAround(f32),
}

/// A commit's answer: `{"icons", "trails", "points", "dropped", "missing"}` or the error.
#[derive(Debug)]
pub struct LayerDone {
    pub n: u64,
    pub result: Result<Value, String>,
}

struct Files {
    layers: memmap2::MmapMut,
    atlas: memmap2::MmapMut,
}

fn map_file(path: &Path, len: usize) -> anyhow::Result<memmap2::MmapMut> {
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    f.set_len(len as u64)?;
    Ok(unsafe { memmap2::MmapMut::map_mut(&f)? })
}

/// The main thread's side.
pub struct Layers {
    tx: mpsc::Sender<LayerJob>,
    rx: mpsc::Receiver<LayerDone>,
    files: Arc<Mutex<Files>>,
    queued: Arc<AtomicUsize>,
}

impl Layers {
    /// Creates and maps both shared files (empty, atlas first) and starts the worker.
    pub fn create(stores: Stores, layers_path: &Path, atlas_path: &Path) -> anyhow::Result<Layers> {
        let mut files = Files {
            layers: map_file(layers_path, wire::FILE_LEN)?,
            atlas: map_file(atlas_path, atlas_wire::FILE_LEN)?,
        };
        let atlas = Atlas::new();
        atlas_wire::write(&mut files.atlas, atlas.generation(), atlas.cells(), atlas.pixels());
        let now = crate::textures::now_ms();
        let table = wire::Table { atlas_gen: atlas.generation(), geom_gen: now, ..Default::default() };
        wire::write(&mut files.layers, &table, now);
        let files = Arc::new(Mutex::new(files));
        let (tx, jobs) = mpsc::channel::<LayerJob>();
        let (done, rx) = mpsc::channel();
        let queued = Arc::new(AtomicUsize::new(0));
        let mut model = Model {
            stores,
            files: files.clone(),
            atlas,
            atlas_written: table.atlas_gen,
            layers: Vec::new(),
            pending: HashMap::new(),
            enabled: None,
            map: 0,
            pose_map: 0,
            next_seq: 0,
            // Wall-clock seeded: a restarted host never repeats a geom gen the DLL still holds.
            geom_gen: now,
            geom: (Vec::new(), Vec::new()),
            placed: Vec::new(),
            clear: 0.0,
        };
        let q = queued.clone();
        std::thread::spawn(move || {
            for job in jobs {
                let n = match &job {
                    LayerJob::Commit { n, .. } => Some(*n),
                    _ => None,
                };
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| model.handle(job)));
                match r {
                    Ok(Some(d)) => {
                        let _ = done.send(d);
                    }
                    Ok(None) => {}
                    Err(_) => {
                        if let Some(n) = n {
                            let _ = done.send(LayerDone { n, result: Err("failed".into()) });
                        }
                    }
                }
                q.fetch_sub(1, Ordering::SeqCst);
            }
        });
        Ok(Layers { tx, rx, files, queued })
    }

    pub fn ask(&self, job: LayerJob) {
        self.queued.fetch_add(1, Ordering::SeqCst);
        if self.tx.send(job).is_err() {
            self.queued.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// The commit answers ready since the last poll.
    pub fn poll(&mut self) -> Vec<LayerDone> {
        self.rx.try_iter().collect()
    }

    /// Every asked job has been handled (its answer, if any, is ready to poll).
    pub fn idle(&self) -> bool {
        self.queued.load(Ordering::SeqCst) == 0
    }

    pub fn heartbeat(&mut self) {
        let mut f = self.files.lock().unwrap_or_else(|e| e.into_inner());
        wire::heartbeat(&mut f.layers, crate::textures::now_ms());
    }
}

/// A layer being collected between Begin and Commit.
struct Pending {
    map: u32,
    files: bool,
    /// Inline points kept so far.
    points: usize,
    icons: Vec<IconIn>,
    trails: Vec<TrailIn>,
    /// Items past the caps while collecting.
    cut: usize,
    err: Option<String>,
}

/// A trail with its points resolved.
struct Tr {
    t: TrailIn,
    pts: Vec<[f32; 3]>,
    breaks: bool,
    min: [f32; 3],
    max: [f32; 3],
}

impl Tr {
    fn new(mut t: TrailIn, pts: Vec<[f32; 3]>) -> Tr {
        t.points = None;
        let breaks = pts.iter().any(|p| *p == [0.0; 3]);
        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in pts.iter().filter(|p| **p != [0.0; 3]) {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        if min[0] > max[0] {
            (min, max) = ([0.0; 3], [0.0; 3]);
        }
        if t.wall {
            max[1] += t.width;
        }
        Tr { t, pts, breaks, min, max }
    }

    fn flags(&self) -> u8 {
        (if self.t.hidden { wire::HIDDEN } else { 0 })
            | (if self.t.wall { wire::WALL } else { 0 })
            | (if self.breaks { wire::BREAKS } else { 0 })
    }
}

fn icon_flags(i: &IconIn) -> u8 {
    (if i.hidden { wire::HIDDEN } else { 0 }) | (if i.rotate.is_some() { wire::FIXED } else { 0 })
}

fn rgba(c: [u8; 4], alpha: f32) -> u32 {
    let a = (c[3] as f32 * alpha).round().clamp(0.0, 255.0) as u8;
    u32::from_le_bytes([c[0], c[1], c[2], a])
}

struct Layer {
    plugin: String,
    name: String,
    map: u32,
    /// Creation order; also the record's layer number.
    seq: u32,
    icons: Vec<IconIn>,
    trails: Vec<Tr>,
}

/// Where a layer's kept records sit in the written table.
struct Placed {
    layer: usize,
    icon_off: usize,
    icon_kept: usize,
    trail_off: usize,
    trail_kept: usize,
    points: usize,
}

struct Model {
    stores: Stores,
    files: Arc<Mutex<Files>>,
    atlas: Atlas,
    atlas_written: u64,
    layers: Vec<Layer>,
    pending: HashMap<(String, String), Pending>,
    enabled: Option<Vec<String>>,
    /// The table's map: the player's (`pose_map`), or before the pose has one, the newest
    /// commit's.
    map: u32,
    /// The player's map from the pose, 0 until known.
    pose_map: u32,
    next_seq: u32,
    geom_gen: u64,
    /// The trails (HIDDEN cleared: it is read per frame) and points last written under
    /// `geom_gen`; the gen moves only when these do.
    geom: (Vec<wire::Trail>, Vec<[f32; 3]>),
    placed: Vec<Placed>,
    /// The table's clear radius (`ClearAround`).
    clear: f32,
}

fn good_name(n: &str) -> bool {
    (1..=32).contains(&n.len())
        && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

impl Model {
    fn handle(&mut self, job: LayerJob) -> Option<LayerDone> {
        match job {
            LayerJob::Begin { plugin, name, map, files, .. } => {
                let err = if !good_name(&name) {
                    Some("bad layer name")
                } else if !self.is_enabled(&plugin) {
                    Some("not enabled")
                } else if map == 0 {
                    Some("no map")
                } else if self.too_many(&plugin, &name) {
                    Some("too many layers")
                } else {
                    None
                };
                let p = Pending {
                    map,
                    files,
                    icons: Vec::new(),
                    trails: Vec::new(),
                    points: 0,
                    cut: 0,
                    err: err.map(String::from),
                };
                self.pending.insert((plugin, name), p);
            }
            LayerJob::Icons { plugin, name, items } => {
                if let Some(p) = self.pending.get_mut(&(plugin, name)).filter(|p| p.err.is_none()) {
                    for it in &items {
                        match icon(it) {
                            Ok(i) if p.icons.len() < MAX_ICONS => p.icons.push(i),
                            Ok(_) => p.cut += 1,
                            Err(e) => {
                                p.err = Some(e);
                                break;
                            }
                        }
                    }
                }
            }
            LayerJob::Trails { plugin, name, items } => {
                if let Some(p) = self.pending.get_mut(&(plugin, name)).filter(|p| p.err.is_none()) {
                    for it in &items {
                        match trail(it) {
                            Ok(t) => {
                                let n = t.points.as_ref().map_or(0, Vec::len);
                                if p.trails.len() < MAX_TRAILS && p.points + n <= MAX_POINTS {
                                    p.points += n;
                                    p.trails.push(t);
                                } else {
                                    p.cut += 1;
                                }
                            }
                            Err(e) => {
                                p.err = Some(e);
                                break;
                            }
                        }
                    }
                }
            }
            LayerJob::Commit { n, plugin, name } => {
                return Some(LayerDone { n, result: self.commit(&plugin, &name) });
            }
            LayerJob::Hide { plugin, name, ids } => self.set_hidden(&plugin, &name, &ids, true),
            LayerJob::Show { plugin, name, ids } => self.set_hidden(&plugin, &name, &ids, false),
            LayerJob::Clear { plugin, name } => {
                self.pending.remove(&(plugin.clone(), name.clone()));
                let before = self.layers.len();
                self.layers.retain(|l| !(l.plugin == plugin && l.name == name));
                if self.layers.len() != before {
                    self.flush();
                }
            }
            LayerJob::Drop { plugin } => {
                self.pending.retain(|k, _| k.0 != plugin);
                let before = self.layers.len();
                self.layers.retain(|l| l.plugin != plugin);
                if self.layers.len() != before {
                    self.flush();
                }
            }
            LayerJob::Enabled(list) => {
                self.pending.retain(|k, _| list.contains(&k.0));
                let before = self.layers.len();
                self.layers.retain(|l| list.contains(&l.plugin));
                let changed = self.layers.len() != before || self.enabled.as_ref() != Some(&list);
                self.enabled = Some(list);
                if changed {
                    self.flush();
                }
            }
            LayerJob::ClearAround(r) => {
                if r != self.clear {
                    self.clear = r;
                    self.flush();
                }
            }
            LayerJob::Map(m) => {
                if m != 0 && m != self.pose_map {
                    self.pose_map = m;
                    if self.map != m {
                        self.map = m;
                        self.flush();
                    }
                }
            }
        }
        None
    }

    fn too_many(&self, plugin: &str, name: &str) -> bool {
        // Layers and layers being collected (that have not failed) both count.
        let mut names: HashSet<&str> = self
            .layers
            .iter()
            .filter(|l| l.plugin == plugin)
            .map(|l| l.name.as_str())
            .collect();
        names.extend(
            self.pending
                .iter()
                .filter(|(k, p)| k.0 == plugin && p.err.is_none())
                .map(|(k, _)| k.1.as_str()),
        );
        names.remove(name);
        names.len() >= MAX_LAYERS_PER_PLUGIN
    }

    fn is_enabled(&self, plugin: &str) -> bool {
        self.enabled.as_ref().is_none_or(|l| l.iter().any(|x| x == plugin))
    }

    fn commit(&mut self, plugin: &str, name: &str) -> Result<Value, String> {
        let p = self.pending.remove(&(plugin.to_string(), name.to_string())).ok_or("no map")?;
        if let Some(e) = p.err {
            return Err(e);
        }
        if !self.is_enabled(plugin) {
            return Err("not enabled".into());
        }
        if self.too_many(plugin, name) {
            return Err("too many layers".into());
        }
        let wants_files = p.icons.iter().any(|i| i.texture.is_some())
            || p.trails.iter().any(|t| t.texture.is_some() || t.file.is_some());
        let store: Option<Arc<Store>> = self.stores.get(plugin).ok();
        if wants_files && (!p.files || store.is_none()) {
            return Err("no files permission".into());
        }
        let mut missing: Vec<String> = Vec::new();
        let note = |m: &mut Vec<String>, s: &str| {
            if !m.iter().any(|x| x == s) {
                m.push(s.to_string());
            }
        };
        let mut cut = p.cut;
        let mut points = p.points;
        let mut trails = Vec::with_capacity(p.trails.len());
        for mut t in p.trails {
            let pts = match (t.points.take(), &t.file) {
                (Some(pts), _) => pts,
                (None, Some(f)) => {
                    if points >= MAX_POINTS {
                        cut += 1;
                        continue;
                    }
                    let read = store.as_ref().unwrap().read(f).map_err(|_| ()).and_then(|b| trl(&b).map_err(|_| ()));
                    match read {
                        Ok((_, pts)) if points + pts.len() > MAX_POINTS => {
                            cut += 1;
                            continue;
                        }
                        Ok((_, pts)) => {
                            points += pts.len();
                            pts
                        }
                        Err(()) => {
                            note(&mut missing, f);
                            continue;
                        }
                    }
                }
                (None, None) => continue,
            };
            trails.push(Tr::new(t, pts));
        }
        let total = p.icons.len() + trails.len() + cut;
        let seq = match self.layers.iter().position(|l| l.plugin == plugin && l.name == name) {
            Some(i) => self.layers.remove(i).seq,
            None => {
                self.next_seq += 1;
                self.next_seq
            }
        };
        if self.pose_map == 0 {
            self.map = p.map;
        }
        let here = p.map == self.map;
        self.layers.push(Layer {
            plugin: plugin.to_string(),
            name: name.to_string(),
            map: p.map,
            seq,
            icons: p.icons,
            trails,
        });
        let at = self.layers.len() - 1;
        // A layer for another map is kept for when the player gets there; the table stays, and
        // the answer counts what it will draw there.
        let (atlas_missing, me) = if here {
            let m = self.flush();
            (m, self.placed.iter().find(|pl| pl.layer == at).map(|m| (m.icon_kept, m.trail_kept, m.points)))
        } else {
            (Vec::new(), self.place(p.map).iter().find(|pl| pl.layer == at).map(|m| (m.icon_kept, m.trail_kept, m.points)))
        };
        let (ik, tk, pk) = me.unwrap_or((0, 0, 0));
        let l = &self.layers[at];
        let used: HashSet<&str> = l.icons[..ik]
            .iter()
            .filter_map(|i| i.texture.as_deref())
            .chain(l.trails[..tk].iter().filter_map(|t| t.t.texture.as_deref()))
            .collect();
        for m in atlas_missing.iter().filter(|m| used.contains(m.as_str())) {
            note(&mut missing, m);
        }
        Ok(json!({"icons": ik, "trails": tk, "points": pk, "dropped": total - ik - tk, "missing": missing}))
    }

    fn set_hidden(&mut self, plugin: &str, name: &str, ids: &[u32], hide: bool) {
        let Some(at) = self.layers.iter().position(|l| l.plugin == plugin && l.name == name) else {
            return;
        };
        let ids: HashSet<u32> = ids.iter().copied().collect();
        let l = &mut self.layers[at];
        for i in l.icons.iter_mut().filter(|i| ids.contains(&i.id)) {
            i.hidden = hide;
        }
        for t in l.trails.iter_mut().filter(|t| ids.contains(&t.t.id)) {
            t.t.hidden = hide;
        }
        let Some(pl) = self.placed.iter().find(|p| p.layer == at) else {
            return;
        };
        let l = &self.layers[at];
        let icons: Vec<(usize, u8)> = l.icons[..pl.icon_kept]
            .iter()
            .enumerate()
            .filter(|(_, i)| ids.contains(&i.id))
            .map(|(j, i)| (pl.icon_off + j, icon_flags(i)))
            .collect();
        let trails: Vec<(usize, u8)> = l.trails[..pl.trail_kept]
            .iter()
            .enumerate()
            .filter(|(_, t)| ids.contains(&t.t.id))
            .map(|(j, t)| (pl.trail_off + j, t.flags()))
            .collect();
        let mut f = self.files.lock().unwrap_or_else(|e| e.into_inner());
        wire::set_flags(&mut f.layers, &icons, &trails, crate::textures::now_ms());
    }

    /// Where each of `map`'s layers' kept records go, within the caps, in cap priority order
    /// (the enabled list's plugin order, then layer creation order).
    fn place(&self, map: u32) -> Vec<Placed> {
        let rank = |p: &str| match &self.enabled {
            Some(list) => list.iter().position(|x| x == p),
            None => Some(0),
        };
        let mut order: Vec<(usize, u32, usize)> = self
            .layers
            .iter()
            .enumerate()
            .filter(|(_, l)| l.map == map)
            .filter_map(|(i, l)| Some((rank(&l.plugin)?, l.seq, i)))
            .collect();
        order.sort();
        let mut placed = Vec::new();
        let (mut ni, mut nt, mut np) = (0, 0, 0);
        for &(_, _, at) in &order {
            let l = &self.layers[at];
            let icon_kept = l.icons.len().min(MAX_ICONS - ni);
            let mut trail_kept = 0;
            let mut points = 0;
            for t in &l.trails {
                if nt + trail_kept >= MAX_TRAILS || np + points + t.pts.len() > MAX_POINTS {
                    break;
                }
                points += t.pts.len();
                trail_kept += 1;
            }
            placed.push(Placed { layer: at, icon_off: ni, icon_kept, trail_off: nt, trail_kept, points });
            (ni, nt, np) = (ni + icon_kept, nt + trail_kept, np + points);
        }
        placed
    }

    /// Merges the current map's layers within the caps and writes the atlas (if it changed), then
    /// the table. Returns the texture paths the atlas could not read.
    fn flush(&mut self) -> Vec<String> {
        self.placed = self.place(self.map);

        // Textures of everything kept, one want per distinct store and path.
        let mut wants: Vec<(Arc<Store>, String)> = Vec::new();
        let mut index: HashMap<(String, String), usize> = HashMap::new();
        let mut want = |plugin: &str, path: &Option<String>| -> Option<usize> {
            let path = path.as_ref()?;
            let k = (plugin.to_string(), path.clone());
            if let Some(i) = index.get(&k) {
                return Some(*i);
            }
            let store = self.stores.get(plugin).ok()?;
            wants.push((store, path.clone()));
            index.insert(k, wants.len() - 1);
            Some(wants.len() - 1)
        };
        let mut icon_want: Vec<Vec<Option<usize>>> = Vec::new();
        let mut trail_want: Vec<Vec<Option<usize>>> = Vec::new();
        for pl in &self.placed {
            let l = &self.layers[pl.layer];
            icon_want.push(l.icons[..pl.icon_kept].iter().map(|i| want(&l.plugin, &i.texture)).collect());
            trail_want.push(l.trails[..pl.trail_kept].iter().map(|t| want(&l.plugin, &t.t.texture)).collect());
        }
        let built = self.atlas.build(&wants);
        let cell = |w: Option<usize>| w.and_then(|w| built.cells.get(&w)).copied().unwrap_or(0);

        let mut table = wire::Table {
            map: self.map,
            atlas_gen: self.atlas.generation(),
            clear: self.clear,
            ..Default::default()
        };
        for (k, pl) in self.placed.iter().enumerate() {
            let l = &self.layers[pl.layer];
            let layer = l.seq as u16;
            for (j, i) in l.icons[..pl.icon_kept].iter().enumerate() {
                table.icons.push(wire::Icon {
                    pos: i.pos,
                    size: i.size,
                    min_px: i.min_size,
                    max_px: i.max_size,
                    fade_near: i.fade_near,
                    fade_far: i.fade_far,
                    color: rgba(i.color, i.alpha),
                    cell: cell(icon_want[k][j]),
                    flags: icon_flags(i),
                    rot: i.rotate.unwrap_or([0.0; 3]),
                    id: i.id,
                    layer,
                });
            }
            for (j, t) in l.trails[..pl.trail_kept].iter().enumerate() {
                table.trails.push(wire::Trail {
                    first: table.points.len() as u32,
                    count: t.pts.len() as u32,
                    width: t.t.width,
                    cell: cell(trail_want[k][j]),
                    flags: t.flags(),
                    color: rgba(t.t.color, t.t.alpha),
                    anim: t.t.anim_speed,
                    fade_near: t.t.fade_near,
                    fade_far: t.t.fade_far,
                    min: t.min,
                    max: t.max,
                    id: t.t.id,
                    layer,
                });
                table.points.extend_from_slice(&t.pts);
            }
        }
        // The DLL re-reads the points and re-meshes (then uploads the mesh at Present) on a new geom
        // gen, so it moves only when what the mesh is built from does: the trails (but their
        // HIDDEN flag, read per frame) and the points.
        let unhidden: Vec<wire::Trail> =
            table.trails.iter().map(|t| wire::Trail { flags: t.flags & !wire::HIDDEN, ..*t }).collect();
        if unhidden != self.geom.0 || table.points != self.geom.1 {
            self.geom_gen += 1;
            self.geom = (unhidden, table.points.clone());
        }
        table.geom_gen = self.geom_gen;
        {
            let mut f = self.files.lock().unwrap_or_else(|e| e.into_inner());
            let now = crate::textures::now_ms();
            if self.atlas.generation() != self.atlas_written {
                atlas_wire::write(&mut f.atlas, self.atlas.generation(), self.atlas.cells(), self.atlas.pixels());
                self.atlas_written = self.atlas.generation();
            }
            wire::write(&mut f.layers, &table, now);
        }
        built.missing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let data: Vec<u8> = (0..w * h).flat_map(|_| [255, 0, 0, 255]).collect();
        enc.write_header().unwrap().write_image_data(&data).unwrap();
        out
    }

    struct Env {
        _dir: tempfile::TempDir,
        l: Layers,
        stores: Stores,
        lp: std::path::PathBuf,
        ap: std::path::PathBuf,
        n: u64,
        files: bool,
    }

    fn env() -> Env {
        let dir = tempfile::tempdir().unwrap();
        let stores = Stores::new(dir.path().join("files"), 1 << 30);
        let (lp, ap) = (dir.path().join("axidps-layers"), dir.path().join("axidps-atlas"));
        let l = Layers::create(stores.clone(), &lp, &ap).unwrap();
        Env { _dir: dir, l, stores, lp, ap, n: 0, files: true }
    }

    impl Env {
        fn wait(&mut self) {
            for _ in 0..4000 {
                if self.l.idle() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            panic!("worker never went idle");
        }
        /// Begin, items, commit; the commit's answer.
        fn set(&mut self, plugin: &str, name: &str, map: u32, icons: Vec<Value>, trails: Vec<Value>) -> Result<Value, String> {
            self.n += 1;
            let n = self.n;
            let (p, nm) = (plugin.to_string(), name.to_string());
            self.l.ask(LayerJob::Begin { plugin: p.clone(), name: nm.clone(), map, n, files: self.files });
            self.l.ask(LayerJob::Icons { plugin: p.clone(), name: nm.clone(), items: icons });
            self.l.ask(LayerJob::Trails { plugin: p.clone(), name: nm.clone(), items: trails });
            self.l.ask(LayerJob::Commit { n, plugin: p, name: nm });
            self.wait();
            let done = self.l.poll();
            let d = done.into_iter().rev().find(|d| d.n == n).expect("commit answered");
            d.result
        }
        fn table(&self) -> wire::Table {
            let b = std::fs::read(&self.lp).unwrap();
            wire::read(&b, crate::textures::now_ms(), true).unwrap().1
        }
        fn atlas_gen(&self) -> u64 {
            let b = std::fs::read(&self.ap).unwrap();
            axidps_overlay_shm::atlas::read_header(&b).unwrap().1
        }
    }

    fn ic(id: u32) -> Value {
        json!({"id": id, "pos": [id as f64, 2.0, 3.0]})
    }

    #[test]
    fn parses_icons_and_trails_with_defaults() {
        let i = icon(&json!({"id": 7, "pos": [1, 2, 3]})).unwrap();
        assert_eq!((i.id, i.pos, i.size, i.min_size, i.max_size), (7, [1.0, 2.0, 3.0], 1.0, 0.0, 2048.0));
        assert_eq!((i.alpha, i.color, i.fade_near, i.fade_far), (1.0, [255; 4], -1.0, -1.0));
        assert!(i.texture.is_none() && i.rotate.is_none() && !i.hidden);
        let i = icon(&json!({"id": 1, "pos": [0, 0, 0], "texture": "a.png", "color": "#ff000080",
            "rotate": [0, 90, 0], "hidden": true, "fadeNear": 5, "fadeFar": 50, "size": 2.5,
            "minSize": 8, "maxSize": 64, "alpha": 0.5})).unwrap();
        assert_eq!(i.color, [255, 0, 0, 128]);
        assert_eq!((i.rotate, i.hidden, i.fade_near, i.fade_far), (Some([0.0, 90.0, 0.0]), true, 5.0, 50.0));
        assert_eq!((i.size, i.min_size, i.max_size, i.alpha), (2.5, 8.0, 64.0, 0.5));
        assert_eq!(icon(&json!({"id": 1, "pos": [0, 0, 0], "color": [1, 2, 3]})).unwrap().color, [1, 2, 3, 255]);
        assert_eq!(icon(&json!({"id": 1, "pos": [0, 0, 0], "color": "#102030"})).unwrap().color, [16, 32, 48, 255]);

        let t = trail(&json!({"id": 3, "points": [[1, 2, 3], [4, 5, 6]]})).unwrap();
        assert_eq!(t.points.as_ref().unwrap().len(), 2);
        assert_eq!((t.width, t.anim_speed, t.alpha, t.wall, t.hidden), (1.0, 1.0, 1.0, false, false));
        assert_eq!((t.color, t.fade_near, t.fade_far), ([255; 4], -1.0, -1.0));
        let t = trail(&json!({"id": 4, "file": "packs/p.taco/trails/a.trl", "wall": true, "animSpeed": 2, "width": 0.5})).unwrap();
        assert_eq!(t.file.as_deref(), Some("packs/p.taco/trails/a.trl"));
        assert!(t.wall && t.anim_speed == 2.0 && t.width == 0.5);
    }

    #[test]
    fn rejects_bad_fields() {
        assert_eq!(icon(&json!({"id": 1, "pos": [null, 0, 0]})).unwrap_err(), "bad icon: pos");
        assert_eq!(icon(&json!({"id": 1, "pos": [f64::MAX, 0, 0]})).unwrap_err(), "bad icon: pos");
        assert_eq!(icon(&json!({"id": 1, "pos": [0, 0]})).unwrap_err(), "bad icon: pos");
        assert_eq!(icon(&json!({"id": 1, "pos": [0, 0, 0], "size": -1})).unwrap_err(), "bad icon: size");
        assert_eq!(icon(&json!({"id": 1, "pos": [0, 0, 0], "color": "red"})).unwrap_err(), "bad icon: color");
        assert_eq!(icon(&json!({"id": 1, "pos": [0, 0, 0], "color": [1, 2]})).unwrap_err(), "bad icon: color");
        assert_eq!(icon(&json!({"pos": [0, 0, 0]})).unwrap_err(), "bad icon: id");
        assert_eq!(icon(&json!({"id": -1, "pos": [0, 0, 0]})).unwrap_err(), "bad icon: id");
        assert_eq!(icon(&json!(5)).unwrap_err(), "bad icon: id");
        let flat: Vec<f64> = (0..20).map(f64::from).collect();
        assert_eq!(trail(&json!({"id": 1, "points": flat})).unwrap_err(), "bad trail: points");
        assert_eq!(trail(&json!({"id": 1})).unwrap_err(), "bad trail: points");
        assert_eq!(trail(&json!({"id": 1, "points": [], "file": "a.trl"})).unwrap_err(), "bad trail: points");
        assert_eq!(trail(&json!({"id": 1, "file": 5})).unwrap_err(), "bad trail: file");
        assert_eq!(trail(&json!({"id": 1, "points": [[0, 0, 0]], "width": -2})).unwrap_err(), "bad trail: width");
        let long: Vec<[f64; 3]> = vec![[1.0, 1.0, 1.0]; MAX_TRAIL_POINTS + 1];
        assert_eq!(trail(&json!({"id": 1, "points": long})).unwrap_err(), "trail too long");
    }

    fn trl_bytes(map: i32, pts: &[[f32; 3]], extra: &[u8]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&1i32.to_le_bytes());
        b.extend_from_slice(&map.to_le_bytes());
        for p in pts {
            for v in p {
                b.extend_from_slice(&v.to_le_bytes());
            }
        }
        b.extend_from_slice(extra);
        b
    }

    #[test]
    fn trl_reads_map_and_points() {
        let b = trl_bytes(50, &[[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]], &[9, 9, 9, 9, 9]);
        let (map, pts) = trl(&b).unwrap();
        assert_eq!(map, 50);
        assert_eq!(pts, vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]], "the trailing partial triple is ignored");
        assert!(trl(&b[..7]).is_err());
        let long = trl_bytes(1, &vec![[1.0, 1.0, 1.0]; MAX_TRAIL_POINTS + 1], &[]);
        assert_eq!(trl(&long).unwrap_err(), "trail too long");
    }

    #[test]
    fn trl_breaks_on_zero_points() {
        let b = trl_bytes(50, &[[1.0, 2.0, 3.0], [0.0, 0.0, 0.0], [4.0, 5.0, 6.0]], &[]);
        let (_, pts) = trl(&b).unwrap();
        assert_eq!(pts.len(), 3, "the break point stays in the list");
        let mut e = env();
        let s = e.stores.get("p").unwrap();
        s.write("a.trl", &b).unwrap();
        let r = e.set("p", "l", 50, vec![], vec![json!({"id": 1, "file": "a.trl", "width": 2, "wall": true})]).unwrap();
        assert_eq!((r["trails"].clone(), r["points"].clone()), (json!(1), json!(3)));
        let t = e.table();
        let tr = t.trails[0];
        assert_eq!(tr.flags, wire::BREAKS | wire::WALL);
        assert_eq!(tr.min, [1.0, 2.0, 3.0], "the break point is not in the box");
        assert_eq!(tr.max, [4.0, 5.0 + 2.0, 6.0], "a wall's box grows by its width");
        assert_eq!((tr.first, tr.count), (0, 3));
    }

    #[test]
    fn clear_around_reaches_the_table_without_new_geometry() {
        let mut e = env();
        e.l.ask(LayerJob::Enabled(vec!["p".into()]));
        e.set("p", "l", 5, vec![], vec![json!({"id": 1, "points": [[0, 0, 0], [1, 0, 0]]})]).unwrap();
        let before = e.table();
        assert_eq!(before.clear, 0.0);
        e.l.ask(LayerJob::ClearAround(2.0));
        e.wait();
        let after = e.table();
        assert_eq!(after.clear, 2.0);
        assert_eq!(after.geom_gen, before.geom_gen, "the DLL keeps its trail geometry");
        assert_eq!(after.trails.len(), 1);
    }

    #[test]
    fn caps_drop_and_count() {
        let mut e = env();
        e.l.ask(LayerJob::Enabled(vec!["a".into(), "b".into()]));
        let a: Vec<Value> = (0..30_000).map(ic).collect();
        let b: Vec<Value> = (0..5_000).map(ic).collect();
        let ra = e.set("a", "x", 5, a, vec![]).unwrap();
        assert_eq!((ra["icons"].clone(), ra["dropped"].clone()), (json!(30_000), json!(0)));
        let rb = e.set("b", "x", 5, b, vec![]).unwrap();
        assert_eq!(rb["icons"], json!(MAX_ICONS - 30_000));
        assert_eq!(rb["dropped"], json!(5_000 - (MAX_ICONS - 30_000)));
        let t = e.table();
        assert_eq!(t.icons.len(), MAX_ICONS);
        assert!(t.icons[..30_000].iter().all(|i| i.layer == t.icons[0].layer), "the first plugin is intact");
        // Trails: points cap cuts the trail that does not fit.
        let pts: Vec<[f64; 3]> = vec![[1.0, 1.0, 1.0]; MAX_TRAIL_POINTS];
        let trails: Vec<Value> = (0..9).map(|i| json!({"id": i, "points": pts.clone()})).collect();
        let r = e.set("a", "t", 5, vec![], trails).unwrap();
        assert_eq!((r["trails"].clone(), r["points"].clone(), r["dropped"].clone()), (json!(8), json!(8 * MAX_TRAIL_POINTS), json!(1)));
    }

    #[test]
    fn hide_show_flip_flags_only() {
        let mut e = env();
        e.set("p", "l", 5, vec![ic(1), ic(2)], vec![json!({"id": 3, "points": [[1, 1, 1], [2, 2, 2]]})]).unwrap();
        let before = e.table();
        assert!(before.icons.iter().all(|i| i.flags == 0));
        e.l.ask(LayerJob::Hide { plugin: "p".into(), name: "l".into(), ids: vec![2, 3] });
        e.wait();
        let t = e.table();
        assert_eq!((t.icons[0].flags, t.icons[1].flags, t.trails[0].flags), (0, wire::HIDDEN, wire::HIDDEN));
        assert_eq!(t.geom_gen, before.geom_gen);
        assert_eq!(t.atlas_gen, before.atlas_gen);
        e.l.ask(LayerJob::Show { plugin: "p".into(), name: "l".into(), ids: vec![2, 3] });
        e.wait();
        let t = e.table();
        assert_eq!((t.icons[1].flags, t.trails[0].flags), (0, 0));
        assert_eq!(t.geom_gen, before.geom_gen);
        // A commit changes the geometry.
        e.set("p", "l", 5, vec![ic(1)], vec![]).unwrap();
        assert!(e.table().geom_gen > before.geom_gen);
    }

    #[test]
    fn removing_the_only_layer_on_the_map_empties_the_table() {
        let mut e = env();
        e.set("a", "l", 10, vec![ic(1)], vec![json!({"id": 9, "points": [[1, 1, 1], [2, 2, 2]]})]).unwrap();
        e.l.ask(LayerJob::Enabled(vec!["b".into()]));
        e.wait();
        let t = e.table();
        assert!(t.icons.is_empty() && t.trails.is_empty() && t.points.is_empty());
        // After a removal, hide hits the right records.
        let mut e = env();
        e.set("a", "l", 10, vec![ic(1)], vec![]).unwrap();
        e.set("b", "l", 10, vec![ic(2), ic(3)], vec![]).unwrap();
        e.l.ask(LayerJob::Clear { plugin: "a".into(), name: "l".into() });
        e.l.ask(LayerJob::Hide { plugin: "b".into(), name: "l".into(), ids: vec![3] });
        e.wait();
        let t = e.table();
        assert_eq!(t.icons.iter().map(|i| (i.id, i.flags)).collect::<Vec<_>>(), vec![(2, 0), (3, wire::HIDDEN)]);
        e.l.ask(LayerJob::Drop { plugin: "b".into() });
        e.l.ask(LayerJob::Hide { plugin: "b".into(), name: "l".into(), ids: vec![3] });
        e.wait();
        assert!(e.table().icons.is_empty());
    }

    #[test]
    fn files_permission_and_enabled_are_checked() {
        let mut e = env();
        e.files = false;
        let tex = vec![json!({"id": 1, "pos": [0, 0, 0], "texture": "a.png"})];
        assert_eq!(e.set("p", "l", 5, tex.clone(), vec![]).unwrap_err(), "no files permission");
        assert_eq!(e.set("p", "l", 5, vec![], vec![json!({"id": 1, "file": "a.trl"})]).unwrap_err(), "no files permission");
        e.set("p", "l", 5, vec![ic(1)], vec![]).unwrap();
        e.files = true;
        e.l.ask(LayerJob::Enabled(vec!["a".into()]));
        assert_eq!(e.set("p", "l", 5, vec![ic(1)], vec![]).unwrap_err(), "not enabled");
        e.set("a", "l", 5, vec![ic(1)], vec![]).unwrap();
    }

    #[test]
    fn collecting_is_bounded() {
        let mut e = env();
        // Many uncommitted names count against the plugin's layer limit.
        for i in 0..MAX_LAYERS_PER_PLUGIN {
            e.l.ask(LayerJob::Begin { plugin: "p".into(), name: format!("n{i}"), map: 5, n: 1, files: true });
        }
        assert_eq!(e.set("p", "extra", 5, vec![], vec![]).unwrap_err(), "too many layers");
        // Inline points past MAX_POINTS are cut, not stored.
        let pts: Vec<[f64; 3]> = vec![[1.0, 1.0, 1.0]; MAX_TRAIL_POINTS];
        let trails: Vec<Value> = (0..10).map(|i| json!({"id": i, "points": pts.clone()})).collect();
        let r = e.set("q", "l", 5, vec![], trails).unwrap();
        assert_eq!((r["trails"].clone(), r["dropped"].clone()), (json!(8), json!(2)));
        // Trail files stop being read once the points are full.
        let s = e.stores.get("r").unwrap();
        s.write("a.trl", &trl_bytes(5, &vec![[1.0, 1.0, 1.0]; MAX_TRAIL_POINTS], &[])).unwrap();
        let files: Vec<Value> = (0..10).map(|i| json!({"id": i, "file": "a.trl"})).collect();
        let r = e.set("r", "l", 6, vec![], files).unwrap();
        assert_eq!((r["trails"].clone(), r["dropped"].clone()), (json!(8), json!(2)));
    }

    #[test]
    fn non_finite_trl_points_become_breaks() {
        let b = trl_bytes(5, &[[1.0, 2.0, 3.0], [f32::NAN, 1.0, 1.0], [f32::INFINITY, 0.0, 0.0]], &[]);
        let (_, pts) = trl(&b).unwrap();
        assert_eq!(pts, vec![[1.0, 2.0, 3.0], [0.0; 3], [0.0; 3]]);
    }

    #[test]
    fn commit_for_new_map_replaces_map() {
        let mut e = env();
        e.set("a", "l", 10, vec![ic(1), ic(2)], vec![]).unwrap();
        assert_eq!((e.table().map, e.table().icons.len()), (10, 2));
        e.set("b", "l", 20, vec![ic(3)], vec![]).unwrap();
        let t = e.table();
        assert_eq!((t.map, t.icons.len(), t.icons[0].id), (20, 1, 3));
        // The first plugin's layer was kept: it returns when its map is current again.
        e.set("b", "l", 10, vec![ic(4)], vec![]).unwrap();
        let t = e.table();
        assert_eq!(t.map, 10);
        let mut ids: Vec<u32> = t.icons.iter().map(|i| i.id).collect();
        ids.sort();
        assert_eq!(ids, vec![1, 2, 4]);
    }

    #[test]
    fn geom_gen_moves_only_when_trails_or_points_do() {
        let mut e = env();
        e.l.ask(LayerJob::Enabled(vec!["a".into(), "b".into()]));
        e.l.ask(LayerJob::Map(5));
        let tr = |y: f64, hidden: bool| json!({"id": 9, "points": [[1, y, 1], [2, y, 2]], "hidden": hidden});
        e.set("a", "l", 5, vec![], vec![tr(1.0, false)]).unwrap();
        let g = e.table().geom_gen;
        // Icon-only commits, of this plugin or another, leave the geometry alone.
        e.set("b", "x", 5, vec![ic(1)], vec![]).unwrap();
        e.set("a", "l", 5, vec![ic(2)], vec![tr(1.0, false)]).unwrap();
        assert_eq!(e.table().geom_gen, g, "icon-only commits");
        // So do a trail's hidden flag (read per frame), a clear of an icon layer, a layer on another
        // map and a new enabled list.
        e.set("a", "l", 5, vec![ic(2)], vec![tr(1.0, true)]).unwrap();
        e.set("b", "y", 6, vec![], vec![tr(4.0, false)]).unwrap();
        e.l.ask(LayerJob::Clear { plugin: "b".into(), name: "x".into() });
        e.l.ask(LayerJob::Enabled(vec!["a".into(), "b".into(), "c".into()]));
        e.wait();
        let t = e.table();
        assert_eq!((t.map, t.geom_gen), (5, g), "nothing the mesh is built from changed");
        assert_eq!(t.trails[0].flags, wire::HIDDEN);
        // A trail change bumps it.
        e.set("a", "l", 5, vec![ic(2)], vec![tr(3.0, false)]).unwrap();
        let g2 = e.table().geom_gen;
        assert!(g2 > g);
        // Removing the trail bumps it too.
        e.l.ask(LayerJob::Clear { plugin: "a".into(), name: "l".into() });
        e.wait();
        assert!(e.table().geom_gen > g2);
    }

    #[test]
    fn the_players_map_picks_the_table() {
        let mut e = env();
        e.l.ask(LayerJob::Map(1));
        e.set("a", "l", 1, vec![ic(1)], vec![]).unwrap();
        // Another plugin's layer for map 2 while the player is on map 1: a's layer stays drawn.
        let r = e.set("b", "l", 2, vec![ic(2), ic(3)], vec![]).unwrap();
        assert_eq!((r["icons"].clone(), r["dropped"].clone()), (json!(2), json!(0)), "counted as it will draw");
        let t = e.table();
        assert_eq!((t.map, t.icons.iter().map(|i| i.id).collect::<Vec<_>>()), (1, vec![1]));
        // The player moves to map 2: b's layer draws, no new set needed.
        e.l.ask(LayerJob::Map(2));
        e.wait();
        let t = e.table();
        assert_eq!((t.map, t.icons.iter().map(|i| i.id).collect::<Vec<_>>()), (2, vec![2, 3]));
        // Map 0 (a loading screen, no game) is ignored; back on map 1, a's layer is back.
        e.l.ask(LayerJob::Map(0));
        e.wait();
        assert_eq!(e.table().map, 2);
        e.l.ask(LayerJob::Map(1));
        e.wait();
        let t = e.table();
        assert_eq!((t.map, t.icons.iter().map(|i| i.id).collect::<Vec<_>>()), (1, vec![1]));
    }

    #[test]
    fn disabled_plugin_layers_vanish() {
        let mut e = env();
        e.set("a", "l", 10, vec![ic(1)], vec![]).unwrap();
        e.set("b", "l", 10, vec![ic(2)], vec![]).unwrap();
        assert_eq!(e.table().icons.len(), 2);
        e.l.ask(LayerJob::Enabled(vec!["b".into()]));
        e.wait();
        let t = e.table();
        assert_eq!((t.icons.len(), t.icons[0].id), (1, 2));
        e.l.ask(LayerJob::Drop { plugin: "b".into() });
        e.wait();
        assert!(e.table().icons.is_empty());
    }

    #[test]
    fn names_layer_count_and_map_are_checked() {
        let mut e = env();
        assert_eq!(e.set("p", "Bad Name", 5, vec![], vec![]).unwrap_err(), "bad layer name");
        assert_eq!(e.set("p", "", 5, vec![], vec![]).unwrap_err(), "bad layer name");
        assert_eq!(e.set("p", "ok", 0, vec![], vec![]).unwrap_err(), "no map");
        for i in 0..MAX_LAYERS_PER_PLUGIN {
            e.set("p", &format!("l{i}"), 5, vec![], vec![]).unwrap();
        }
        assert_eq!(e.set("p", "extra", 5, vec![], vec![]).unwrap_err(), "too many layers");
        e.set("p", "l0", 5, vec![], vec![]).unwrap();
        assert_eq!(e.set("p", "l0", 5, vec![json!({"id": 1, "pos": [0, 0]})], vec![]).unwrap_err(), "bad icon: pos");
        e.l.ask(LayerJob::Clear { plugin: "p".into(), name: "l1".into() });
        e.set("p", "extra", 5, vec![ic(1)], vec![]).unwrap();
        assert_eq!(
            e.set("p", "l0", 5, vec![json!({"id": 1, "pos": [0, 0, 0], "texture": "a.png"})], vec![]).map(|_| ()),
            Ok(()),
        );
    }

    #[test]
    fn icon_colour_alpha_and_missing_textures() {
        let mut e = env();
        let r = e.set("p", "l", 5, vec![json!({"id": 1, "pos": [0, 0, 0], "color": "#ff8000", "alpha": 0.5,
            "texture": "nope.png", "rotate": [0, 45, 0], "fadeNear": 3})], vec![json!({"id": 2, "file": "gone.trl"})]).unwrap();
        assert_eq!(r["missing"], json!(["gone.trl", "nope.png"]), "trail files, then textures");
        assert_eq!((r["icons"].clone(), r["trails"].clone()), (json!(1), json!(0)));
        let t = e.table();
        let i = t.icons[0];
        assert_eq!(i.color.to_le_bytes(), [255, 128, 0, 128]);
        assert_eq!((i.flags, i.rot, i.fade_near, i.fade_far, i.cell), (wire::FIXED, [0.0, 45.0, 0.0], 3.0, -1.0, 0));
    }

    #[test]
    fn textures_resolve_through_plugin_store() {
        let mut e = env();
        let s = e.stores.get("p").unwrap();
        let (fin, _) = s.part_path("packs/p.taco").unwrap();
        let f = std::fs::File::create(&fin).unwrap();
        let mut z = zip::ZipWriter::new(f);
        z.start_file("Data/Icon.PNG", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(&png(20, 10)).unwrap();
        z.finish().unwrap();
        let g0 = e.atlas_gen();
        let r = e.set("p", "l", 5, vec![json!({"id": 1, "pos": [0, 0, 0], "texture": "packs/p.taco/data/icon.png"})], vec![]).unwrap();
        assert_eq!(r["missing"], json!([]));
        let t = e.table();
        assert_ne!(t.icons[0].cell, 0);
        assert_eq!(t.atlas_gen, e.atlas_gen(), "the table names the atlas it was written with");
        assert!(e.atlas_gen() > g0);
        let b = std::fs::read(&e.ap).unwrap();
        let cells = axidps_overlay_shm::atlas::read_header(&b).unwrap().2;
        let c = cells[t.icons[0].cell as usize];
        assert_eq!((c[2], c[3]), (20, 10));
    }
}
