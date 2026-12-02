//! The texture atlas of the world layers: plugins name PNG textures in their own file storage,
//! this packs them into one 2048 x 2048 straight-alpha RGBA8 sheet (see
//! `axidps_overlay_shm::atlas` for the shared file it is written to). Pure: no threads and no
//! file writes; the caller writes `pixels()` / `cells()` / `gen()` with `atlas::write`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use axidps_overlay_shm::atlas::{MAX_CELLS, SIZE};
use axidps_plugins::files::Store;

/// Longest side a texture is scaled down to (never up).
const MAX_SIDE: usize = 128;
/// Edge-clamped border around each cell, so filtering never bleeds into a neighbour.
const GUTTER: usize = 2;
/// PNGs wider or taller than this are refused.
const MAX_DIM: u32 = 4096;
/// PNGs that would decode to more than this are refused.
const MAX_DECODED: usize = 64 << 20;
/// Scaled images kept between builds.
const CACHE_BYTES: usize = 64 << 20;
/// Cell 0, the default icon, is this many pixels square.
const DEFAULT_SIDE: usize = 64;

/// A decoded, scaled image: straight alpha RGBA8.
struct Img {
    w: usize,
    h: usize,
    rgba: Vec<u8>,
}

/// (store pointer, path lowercased with `/`, size, modified). Entries inside archives report
/// `modified` 0, so an archive entry that changes without changing size would keep its old
/// image until the cache drops it.
type Key = (usize, String, u64, u64);

struct Cached {
    /// Keeps the store alive so its pointer in the key is never reused by another store.
    _store: Arc<Store>,
    img: Option<Arc<Img>>,
    used: u64,
}

/// What a build produced.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Built {
    /// Cell number for every index of `wants` (cell 0 for missing, broken and unplaced ones).
    pub cells: HashMap<usize, u16>,
    /// Paths that could not be read or decoded.
    pub missing: Vec<String>,
    /// Wants that did not fit (a full sheet or `MAX_CELLS`) and got cell 0.
    pub full: usize,
}

pub struct Atlas {
    pixels: Vec<u8>,
    cells: Vec<[u16; 4]>,
    layout: Vec<(Key, [u16; 4])>,
    generation: u64,
    cache: HashMap<Key, Cached>,
    cache_bytes: usize,
    tick: u64,
}

impl Atlas {
    pub fn new() -> Atlas {
        let mut a = Atlas {
            pixels: vec![0; SIZE * SIZE * 4],
            cells: Vec::new(),
            layout: Vec::new(),
            // Wall-clock seeded: a restarted host never repeats a generation the DLL still holds.
            generation: crate::textures::now_ms().max(1),
            cache: HashMap::new(),
            cache_bytes: 0,
            tick: 0,
        };
        a.repaint();
        a
    }

    /// Bumps only when the packed result changes.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn cells(&self) -> &[[u16; 4]] {
        &self.cells
    }

    /// `SIZE` x `SIZE` RGBA8.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Packs the textures `wants` name (a store and a path in it). The same store and path
    /// share one cell.
    pub fn build(&mut self, wants: &[(Arc<Store>, String)]) -> Built {
        self.tick += 1;
        let mut built = Built::default();
        // Unique images in order of first want, and which wants use each.
        let mut order: Vec<Key> = Vec::new();
        let mut users: HashMap<Key, Vec<usize>> = HashMap::new();
        for (i, (store, path)) in wants.iter().enumerate() {
            let norm = path.replace('\\', "/").to_lowercase();
            let key = match store.stat(path) {
                Ok(info) if !info.dir => (Arc::as_ptr(store) as usize, norm, info.size, info.modified),
                _ => {
                    note_missing(&mut built.missing, path);
                    built.cells.insert(i, 0);
                    continue;
                }
            };
            if !self.cache.contains_key(&key) {
                let img = store.read(path).ok().and_then(|b| decode(&b)).map(Arc::new);
                if let Some(im) = &img {
                    self.cache_bytes += im.rgba.len();
                }
                self.cache.insert(key.clone(), Cached { _store: store.clone(), img, used: 0 });
            }
            self.cache.get_mut(&key).unwrap().used = self.tick;
            if self.cache[&key].img.is_none() {
                note_missing(&mut built.missing, path);
                built.cells.insert(i, 0);
                continue;
            }
            let u = users.entry(key.clone()).or_default();
            if u.is_empty() {
                order.push(key);
            }
            u.push(i);
        }

        // Tallest first (ties keep want order), shelf by shelf.
        order.sort_by_key(|k| std::cmp::Reverse(self.cache[k].img.as_ref().unwrap().h));
        let mut cells = vec![default_cell()];
        let mut layout: Vec<(Key, [u16; 4])> = Vec::new();
        let step = DEFAULT_SIDE + 2 * GUTTER;
        let (mut x, mut y, mut shelf_h) = (step, 0, step);
        for key in order {
            let im = self.cache[&key].img.as_ref().unwrap();
            let (fw, fh) = (im.w + 2 * GUTTER, im.h + 2 * GUTTER);
            let (mut px, mut py, mut ph) = (x, y, shelf_h);
            if px + fw > SIZE {
                px = 0;
                py = y + shelf_h;
                ph = 0;
            }
            if py + fh > SIZE || cells.len() >= MAX_CELLS {
                built.full += users[&key].len();
                for &i in &users[&key] {
                    built.cells.insert(i, 0);
                }
                continue;
            }
            let rect = [(px + GUTTER) as u16, (py + GUTTER) as u16, im.w as u16, im.h as u16];
            (x, y, shelf_h) = (px + fw, py, ph.max(fh));
            for &i in &users[&key] {
                built.cells.insert(i, cells.len() as u16);
            }
            cells.push(rect);
            layout.push((key, rect));
        }

        if layout != self.layout {
            self.layout = layout;
            self.cells = cells;
            self.generation += 1;
            self.repaint();
        }
        self.evict();
        built
    }

    /// Clears the sheet and draws cell 0 and every laid-out image.
    fn repaint(&mut self) {
        self.pixels.fill(0);
        let ring = default_icon();
        blit(&mut self.pixels, &ring, default_cell());
        if self.cells.is_empty() {
            self.cells.push(default_cell());
        }
        for (key, rect) in &self.layout {
            if let Some(Cached { img: Some(im), .. }) = self.cache.get(key) {
                blit(&mut self.pixels, im, *rect);
            }
        }
    }

    /// Drops the least recently used images (never one in the current layout) over the budget.
    fn evict(&mut self) {
        if self.cache_bytes <= CACHE_BYTES {
            return;
        }
        let keep: HashSet<&Key> = self.layout.iter().map(|(k, _)| k).collect();
        let mut old: Vec<(u64, Key)> = self
            .cache
            .iter()
            .filter(|(k, _)| !keep.contains(k))
            .map(|(k, c)| (c.used, k.clone()))
            .collect();
        old.sort();
        for (_, k) in old {
            if self.cache_bytes <= CACHE_BYTES {
                break;
            }
            if let Some(c) = self.cache.remove(&k) {
                self.cache_bytes -= c.img.map_or(0, |i| i.rgba.len());
            }
        }
    }
}

fn note_missing(missing: &mut Vec<String>, path: &str) {
    if !missing.iter().any(|m| m == path) {
        missing.push(path.to_string());
    }
}

fn default_cell() -> [u16; 4] {
    [GUTTER as u16, GUTTER as u16, DEFAULT_SIDE as u16, DEFAULT_SIDE as u16]
}

/// A white ring, transparent elsewhere, anti-aliased.
fn default_icon() -> Img {
    let (c, inner, outer) = (DEFAULT_SIDE as f32 / 2.0, 22.0f32, 30.0f32);
    let mut rgba = vec![255u8; DEFAULT_SIDE * DEFAULT_SIDE * 4];
    for py in 0..DEFAULT_SIDE {
        for px in 0..DEFAULT_SIDE {
            let d = ((px as f32 + 0.5 - c).powi(2) + (py as f32 + 0.5 - c).powi(2)).sqrt();
            let cov = (d - inner + 0.5).clamp(0.0, 1.0) * (outer - d + 0.5).clamp(0.0, 1.0);
            rgba[(py * DEFAULT_SIDE + px) * 4 + 3] = (cov * 255.0).round() as u8;
        }
    }
    Img { w: DEFAULT_SIDE, h: DEFAULT_SIDE, rgba }
}

/// Copies `im` into the cell `rect` and fills the gutter around it with the clamped edges.
fn blit(sheet: &mut [u8], im: &Img, rect: [u16; 4]) {
    let (rx, ry) = (rect[0] as usize, rect[1] as usize);
    let g = GUTTER as isize;
    for dy in -g..im.h as isize + g {
        let sy = dy.clamp(0, im.h as isize - 1) as usize;
        for dx in -g..im.w as isize + g {
            let sx = dx.clamp(0, im.w as isize - 1) as usize;
            let s = (sy * im.w + sx) * 4;
            let d = ((ry as isize + dy) as usize * SIZE + (rx as isize + dx) as usize) * 4;
            sheet[d..d + 4].copy_from_slice(&im.rgba[s..s + 4]);
        }
    }
}

/// Decodes a PNG of any kind to RGBA8 and scales it to at most `MAX_SIDE` on its longest side.
fn decode(bytes: &[u8]) -> Option<Img> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_limits(png::Limits { bytes: MAX_DECODED });
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let (w, h) = (reader.info().width, reader.info().height);
    let size = reader.output_buffer_size()?;
    if w == 0 || h == 0 || w > MAX_DIM || h > MAX_DIM || size > MAX_DECODED {
        return None;
    }
    let mut buf = vec![0; size];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (w as usize, h as usize);
    if info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    let mut rgba = Vec::with_capacity(w * h * 4);
    for row in 0..h {
        let line = &buf[row * info.line_size..(row + 1) * info.line_size];
        match info.color_type {
            png::ColorType::Rgba => rgba.extend_from_slice(&line[..w * 4]),
            png::ColorType::Rgb => line[..w * 3].chunks_exact(3).for_each(|p| {
                rgba.extend_from_slice(&[p[0], p[1], p[2], 255]);
            }),
            png::ColorType::Grayscale => line[..w].iter().for_each(|&g| {
                rgba.extend_from_slice(&[g, g, g, 255]);
            }),
            png::ColorType::GrayscaleAlpha => line[..w * 2].chunks_exact(2).for_each(|p| {
                rgba.extend_from_slice(&[p[0], p[0], p[0], p[1]]);
            }),
            png::ColorType::Indexed => return None,
        }
    }
    Some(scale_down(Img { w, h, rgba }))
}

/// Area average (weighted by alpha, so transparent pixels do not darken edges) down to a
/// longest side of `MAX_SIDE`. Smaller images are left as they are.
fn scale_down(im: Img) -> Img {
    let m = im.w.max(im.h);
    if m <= MAX_SIDE {
        return im;
    }
    let nw = ((im.w * MAX_SIDE + m / 2) / m).max(1);
    let nh = ((im.h * MAX_SIDE + m / 2) / m).max(1);
    let (sx, sy) = (im.w as f32 / nw as f32, im.h as f32 / nh as f32);
    let mut out = vec![0u8; nw * nh * 4];
    for oy in 0..nh {
        let (y0, y1) = (oy as f32 * sy, (oy + 1) as f32 * sy);
        for ox in 0..nw {
            let (x0, x1) = (ox as f32 * sx, (ox + 1) as f32 * sx);
            let (mut r, mut g, mut b, mut a, mut wsum) = (0f32, 0f32, 0f32, 0f32, 0f32);
            for iy in y0 as usize..(y1.ceil() as usize).min(im.h) {
                let wy = (y1.min(iy as f32 + 1.0) - y0.max(iy as f32)).max(0.0);
                for ix in x0 as usize..(x1.ceil() as usize).min(im.w) {
                    let wx = (x1.min(ix as f32 + 1.0) - x0.max(ix as f32)).max(0.0);
                    let wgt = wx * wy;
                    let p = &im.rgba[(iy * im.w + ix) * 4..][..4];
                    let pa = p[3] as f32 * wgt;
                    r += p[0] as f32 * pa;
                    g += p[1] as f32 * pa;
                    b += p[2] as f32 * pa;
                    a += pa;
                    wsum += wgt;
                }
            }
            let o = (oy * nw + ox) * 4;
            if a > 0.0 && wsum > 0.0 {
                out[o] = (r / a).round() as u8;
                out[o + 1] = (g / a).round() as u8;
                out[o + 2] = (b / a).round() as u8;
                out[o + 3] = (a / wsum).round() as u8;
            }
        }
    }
    Img { w: nw, h: nh, rgba: out }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(w: u32, h: u32, color: png::ColorType, depth: png::BitDepth, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(color);
        enc.set_depth(depth);
        enc.write_header().unwrap().write_image_data(data).unwrap();
        out
    }

    fn rgba(w: u32, h: u32, px: [u8; 4]) -> Vec<u8> {
        let data: Vec<u8> = (0..w * h).flat_map(|_| px).collect();
        encode(w, h, png::ColorType::Rgba, png::BitDepth::Eight, &data)
    }

    fn store() -> (tempfile::TempDir, Arc<Store>) {
        let dir = tempfile::tempdir().unwrap();
        let s = Arc::new(Store::open(dir.path().to_path_buf()).unwrap());
        (dir, s)
    }

    fn px(a: &Atlas, x: usize, y: usize) -> [u8; 4] {
        a.pixels()[(y * SIZE + x) * 4..][..4].try_into().unwrap()
    }

    #[test]
    fn packs_and_reuses_cells() {
        let (_d, s) = store();
        s.write("a.png", &rgba(40, 30, [255, 0, 0, 255])).unwrap();
        s.write("b.png", &rgba(20, 50, [0, 255, 0, 255])).unwrap();
        let mut a = Atlas::new();
        let wants = vec![
            (s.clone(), "a.png".to_string()),
            (s.clone(), "b.png".to_string()),
            (s.clone(), "a.png".to_string()),
        ];
        let b = a.build(&wants);
        assert!(b.missing.is_empty() && b.full == 0);
        assert_eq!(b.cells[&0], b.cells[&2], "same store and path share a cell");
        assert_ne!(b.cells[&0], b.cells[&1]);
        assert!(b.cells[&0] != 0 && b.cells[&1] != 0);
        let (ca, cb) = (a.cells()[b.cells[&0] as usize], a.cells()[b.cells[&1] as usize]);
        assert_eq!([ca[2], ca[3], cb[2], cb[3]], [40, 30, 20, 50]);
        for c in a.cells() {
            let (x, y, w, h) = (c[0] as usize, c[1] as usize, c[2] as usize, c[3] as usize);
            assert!(x >= GUTTER && y >= GUTTER && x + w + GUTTER <= SIZE && y + h + GUTTER <= SIZE);
        }
        // Footprints (cell plus gutter) of all three cells (0, a, b) do not overlap.
        let fp: Vec<[usize; 4]> = a
            .cells()
            .iter()
            .map(|c| [c[0] as usize - 2, c[1] as usize - 2, c[2] as usize + 4, c[3] as usize + 4])
            .collect();
        for i in 0..fp.len() {
            for j in i + 1..fp.len() {
                let (p, q) = (fp[i], fp[j]);
                assert!(
                    p[0] + p[2] <= q[0] || q[0] + q[2] <= p[0] || p[1] + p[3] <= q[1] || q[1] + q[3] <= p[1],
                    "{p:?} overlaps {q:?}"
                );
            }
        }
        assert_eq!(px(&a, ca[0] as usize, ca[1] as usize), [255, 0, 0, 255]);
        assert_eq!(px(&a, ca[0] as usize - 2, ca[1] as usize - 2), [255, 0, 0, 255], "gutter");
        assert_eq!(px(&a, cb[0] as usize + 5, cb[1] as usize + 5), [0, 255, 0, 255]);
    }

    #[test]
    fn downsampling_averages_a_checkerboard() {
        let (_d, s) = store();
        let data: Vec<u8> = (0..128u32)
            .flat_map(|y| (0..256u32).map(move |x| if (x + y) % 2 == 0 { 0u8 } else { 255 }))
            .collect();
        s.write("check.png", &encode(256, 128, png::ColorType::Grayscale, png::BitDepth::Eight, &data))
            .unwrap();
        let mut a = Atlas::new();
        let b = a.build(&[(s.clone(), "check.png".into())]);
        let c = a.cells()[b.cells[&0] as usize];
        assert_eq!([c[2], c[3]], [128, 64]);
        for (dx, dy) in [(0, 0), (60, 30), (127, 63)] {
            let p = px(&a, c[0] as usize + dx, c[1] as usize + dy);
            assert!((p[0] as i32 - 128).abs() <= 3 && p[0] == p[1] && p[3] == 255, "{p:?}");
        }
    }

    #[test]
    fn transparent_pixels_do_not_darken_colour() {
        let (_d, s) = store();
        // Left half opaque white, right half fully transparent black; 2:1 scale to one pixel
        // wide columns pair up a white and a transparent pixel only in the middle, so use
        // alternating columns: white opaque / black transparent.
        let data: Vec<u8> = (0..128u32)
            .flat_map(|_| (0..256u32).flat_map(|x| if x % 2 == 0 { [255, 255, 255, 255] } else { [0, 0, 0, 0] }))
            .collect();
        s.write("half.png", &encode(256, 128, png::ColorType::Rgba, png::BitDepth::Eight, &data))
            .unwrap();
        let mut a = Atlas::new();
        let b = a.build(&[(s.clone(), "half.png".into())]);
        let c = a.cells()[b.cells[&0] as usize];
        let p = px(&a, c[0] as usize + 40, c[1] as usize + 20);
        assert_eq!(&p[..3], &[255, 255, 255], "colour is not darkened: {p:?}");
        assert!((p[3] as i32 - 128).abs() <= 3, "alpha is the average: {p:?}");
    }

    #[test]
    fn hostile_pngs_are_refused() {
        let (_d, s) = store();
        // Truncated image data.
        let mut t = rgba(64, 64, [1, 2, 3, 255]);
        let cut = t.len() - 40;
        t.truncate(cut);
        s.write("trunc.png", &t).unwrap();
        // 4096 wide is allowed, 4097 is refused.
        s.write("limit.png", &rgba(4096, 4, [5, 5, 5, 255])).unwrap();
        s.write("over.png", &rgba(4097, 4, [5, 5, 5, 255])).unwrap();
        // The largest allowed picture: 4096 x 4096 RGBA (16-bit input is stripped to 8-bit, so
        // no PNG within 4096 a side decodes to more than MAX_DECODED; the limit is a backstop).
        s.write("huge.png", &encode(4096, 4096, png::ColorType::Rgba, png::BitDepth::Sixteen, &vec![0u8; 4096 * 4096 * 8])).unwrap();
        let mut a = Atlas::new();
        let names = ["trunc.png", "limit.png", "over.png", "huge.png", "trunc.png"];
        let wants: Vec<_> = names.iter().map(|n| (s.clone(), n.to_string())).collect();
        let b = a.build(&wants);
        assert_eq!((b.cells[&0], b.cells[&2], b.cells[&4]), (0, 0, 0));
        let c = a.cells()[b.cells[&3] as usize];
        assert_eq!([c[2], c[3]], [128, 128], "4096 square is the boundary and decodes");
        assert_ne!(b.cells[&1], 0, "4096 wide is fine");
        let c = a.cells()[b.cells[&1] as usize];
        assert_eq!([c[2], c[3]], [128, 1]);
        assert_eq!(b.missing, ["trunc.png", "over.png"], "one entry per path");
    }

    #[test]
    fn cell_0_is_a_ring() {
        let a = Atlas::new();
        assert_eq!(a.cells()[0], [2, 2, 64, 64]);
        assert_eq!(px(&a, 2 + 32, 2 + 32)[3], 0, "centre is clear");
        assert_eq!(px(&a, 2, 2)[3], 0, "corner is clear");
        assert_eq!(px(&a, 2 + 32, 2 + 5), [255, 255, 255, 255], "ring is white");
    }

    #[test]
    fn scales_to_128_keeping_aspect() {
        let (_d, s) = store();
        s.write("big.png", &rgba(512, 256, [10, 20, 30, 255])).unwrap();
        s.write("small.png", &rgba(8, 4, [1, 2, 3, 255])).unwrap();
        let mut a = Atlas::new();
        let b = a.build(&[(s.clone(), "big.png".into()), (s.clone(), "small.png".into())]);
        let c = a.cells()[b.cells[&0] as usize];
        assert_eq!([c[2], c[3]], [128, 64]);
        assert_eq!(px(&a, c[0] as usize + 60, c[1] as usize + 30), [10, 20, 30, 255]);
        let c = a.cells()[b.cells[&1] as usize];
        assert_eq!([c[2], c[3]], [8, 4], "never scaled up");
    }

    #[test]
    fn bad_pngs_fall_back_to_cell_0() {
        let (_d, s) = store();
        s.write("text.png", b"not a png at all").unwrap();
        s.write("wide.png", &rgba(5000, 10, [0, 0, 0, 255])).unwrap();
        let mut a = Atlas::new();
        let b = a.build(&[
            (s.clone(), "nope.png".into()),
            (s.clone(), "text.png".into()),
            (s.clone(), "wide.png".into()),
        ]);
        assert_eq!((b.cells[&0], b.cells[&1], b.cells[&2]), (0, 0, 0));
        assert_eq!(b.missing, ["nope.png", "text.png", "wide.png"]);
        assert_eq!(a.cells().len(), 1);
    }

    #[test]
    fn full_sheet_counts_full() {
        let (_d, s) = store();
        let img = rgba(128, 128, [9, 9, 9, 255]);
        let mut wants = Vec::new();
        for i in 0..300 {
            s.write(&format!("t{i}.png"), &img).unwrap();
            wants.push((s.clone(), format!("t{i}.png")));
        }
        let mut a = Atlas::new();
        let b = a.build(&wants);
        let placed = a.cells().len() - 1;
        assert!(placed > 100 && placed < 300, "{placed}");
        assert_eq!(b.full, 300 - placed);
        assert_eq!(b.cells.values().filter(|&&c| c == 0).count(), b.full);
        assert!(b.missing.is_empty());
    }

    #[test]
    fn cell_count_is_capped() {
        let (_d, s) = store();
        let img = rgba(4, 4, [9, 9, 9, 255]);
        let mut wants = Vec::new();
        for i in 0..(MAX_CELLS + 20) {
            s.write(&format!("t{i}.png"), &img).unwrap();
            wants.push((s.clone(), format!("t{i}.png")));
        }
        let mut a = Atlas::new();
        let b = a.build(&wants);
        assert_eq!(a.cells().len(), MAX_CELLS);
        assert_eq!(b.full, 21);
    }

    #[test]
    fn gen_stable_when_nothing_changed() {
        let (_d, s) = store();
        s.write("a.png", &rgba(16, 16, [1, 1, 1, 255])).unwrap();
        s.write("b.png", &rgba(16, 16, [2, 2, 2, 255])).unwrap();
        let mut a = Atlas::new();
        let g0 = a.generation();
        let wants = vec![(s.clone(), "a.png".to_string())];
        a.build(&wants);
        let g1 = a.generation();
        assert_ne!(g0, g1);
        a.build(&wants);
        assert_eq!(a.generation(), g1);
        a.build(&[(s.clone(), "a.png".to_string()), (s.clone(), "b.png".to_string())]);
        let g2 = a.generation();
        assert_ne!(g1, g2);
        a.build(&[]);
        assert_ne!(a.generation(), g2, "removing a texture changes the sheet");
        // A replaced file (different size) is decoded again.
        s.write("a.png", &rgba(24, 16, [3, 3, 3, 255])).unwrap();
        let g3 = a.generation();
        let b = a.build(&wants);
        assert_ne!(a.generation(), g3);
        assert_eq!(a.cells()[b.cells[&0] as usize][2], 24);
    }

    #[test]
    fn converts_palette_grey_and_16_bit() {
        let (_d, s) = store();
        // Palette: 2x1, colours red and blue.
        let mut out = Vec::new();
        {
            let mut e = png::Encoder::new(&mut out, 2, 1);
            e.set_color(png::ColorType::Indexed);
            e.set_depth(png::BitDepth::Eight);
            e.set_palette(vec![255, 0, 0, 0, 0, 255]);
            e.write_header().unwrap().write_image_data(&[0, 1]).unwrap();
        }
        s.write("pal.png", &out).unwrap();
        s.write(
            "grey.png",
            &encode(2, 1, png::ColorType::Grayscale, png::BitDepth::Eight, &[100, 200]),
        )
        .unwrap();
        s.write(
            "grey16.png",
            &encode(1, 1, png::ColorType::Grayscale, png::BitDepth::Sixteen, &[0x80, 0x00]),
        )
        .unwrap();
        s.write(
            "rgb16.png",
            &encode(1, 1, png::ColorType::Rgba, png::BitDepth::Sixteen, &[0xff, 0xff, 0x80, 0, 0, 0, 0x40, 0x00]),
        )
        .unwrap();
        let names = ["pal.png", "grey.png", "grey16.png", "rgb16.png"];
        let wants: Vec<_> = names.iter().map(|n| (s.clone(), n.to_string())).collect();
        let mut a = Atlas::new();
        let b = a.build(&wants);
        assert!(b.missing.is_empty(), "{:?}", b.missing);
        let at = |i: usize, dx: usize| {
            let c = a.cells()[b.cells[&i] as usize];
            px(&a, c[0] as usize + dx, c[1] as usize)
        };
        assert_eq!(at(0, 0), [255, 0, 0, 255]);
        assert_eq!(at(0, 1), [0, 0, 255, 255]);
        assert_eq!(at(1, 0), [100, 100, 100, 255]);
        assert_eq!(at(1, 1), [200, 200, 200, 255]);
        assert_eq!(at(2, 0), [0x80, 0x80, 0x80, 255]);
        assert_eq!(at(3, 0), [0xff, 0x80, 0, 0x40]);
    }
}
