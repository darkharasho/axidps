//! Cursor images: `.cur` (every image in it, with its hotspot) and `.png` (one image, hotspot at
//! the top left), as top-down BGRA with straight alpha, plus picking a size and scaling.

/// One cursor image: `w` x `h` BGRA pixels, top-down rows, straight alpha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub hot_x: u32,
    pub hot_y: u32,
    pub bgra: Vec<u8>,
}

/// Entries wider or taller than this are refused.
pub const MAX_DECODE: u32 = 256;
/// A `.cur` with more images than this is refused (real ones have up to about 20).
pub const MAX_IMAGES: usize = 32;

/// Every image in a `.cur` (`ext` "cur") or the image of a `.png` (`ext` "png").
pub fn decode(bytes: &[u8], ext: &str) -> Result<Vec<Image>, String> {
    match ext {
        "cur" => decode_cur(bytes),
        "png" => decode_png(bytes).map(|i| vec![i]),
        _ => Err(format!("not a cursor file (.{ext})")),
    }
}

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn decode_cur(b: &[u8]) -> Result<Vec<Image>, String> {
    let bad = || "not a valid .cur file".to_string();
    if u16_at(b, 0) != Some(0) || u16_at(b, 2) != Some(2) {
        return Err(bad());
    }
    let n = u16_at(b, 4).ok_or_else(bad)? as usize;
    if n == 0 {
        return Err("the .cur file has no images".into());
    }
    if n > MAX_IMAGES {
        return Err(format!("the .cur file has {n} images, more than {MAX_IMAGES}"));
    }
    let mut out = Vec::new();
    for i in 0..n {
        let e = 6 + i * 16;
        let hot_x = u16_at(b, e + 4).ok_or_else(bad)? as u32;
        let hot_y = u16_at(b, e + 6).ok_or_else(bad)? as u32;
        let len = u32_at(b, e + 8).ok_or_else(bad)? as usize;
        let off = u32_at(b, e + 12).ok_or_else(bad)? as usize;
        let data = off.checked_add(len).and_then(|end| b.get(off..end)).ok_or_else(bad)?;
        let mut img = if data.starts_with(b"\x89PNG") { decode_png(data)? } else { decode_dib(data)? };
        img.hot_x = hot_x.min(img.w - 1);
        img.hot_y = hot_y.min(img.h - 1);
        out.push(img);
    }
    Ok(out)
}

fn check_size(w: u32, h: u32) -> Result<(), String> {
    if w == 0 || h == 0 {
        return Err("an image in it is empty".into());
    }
    if w > MAX_DECODE || h > MAX_DECODE {
        return Err(format!("an image in it is {w}x{h}, larger than {MAX_DECODE}x{MAX_DECODE}"));
    }
    Ok(())
}

/// A BITMAPINFOHEADER DIB as stored in icons: height doubled, XOR image then AND mask, rows
/// bottom-up.
fn decode_dib(d: &[u8]) -> Result<Image, String> {
    let bad = || "an image in it is damaged".to_string();
    let hsize = u32_at(d, 0).ok_or_else(bad)? as usize;
    if hsize < 40 {
        return Err(bad());
    }
    let w = i32::from_le_bytes(d.get(4..8).ok_or_else(bad)?.try_into().unwrap());
    let h2 = i32::from_le_bytes(d.get(8..12).ok_or_else(bad)?.try_into().unwrap());
    let bpp = u16_at(d, 14).ok_or_else(bad)? as u32;
    if u32_at(d, 16).ok_or_else(bad)? != 0 || w <= 0 || h2 <= 0 {
        return Err("an image in it uses an unsupported format".into());
    }
    let (w, h) = (w as u32, h2 as u32 / 2);
    check_size(w, h)?;
    if ![1, 4, 8, 24, 32].contains(&bpp) {
        return Err(format!("an image in it has {bpp} bits per pixel"));
    }
    let colors = if bpp <= 8 {
        let used = u32_at(d, 32).ok_or_else(bad)?;
        if used == 0 || used > 1 << bpp { 1usize << bpp } else { used as usize }
    } else {
        0
    };
    let pal_off = hsize;
    let xor_off = pal_off + colors * 4;
    let xor_stride = ((w * bpp).div_ceil(32) * 4) as usize;
    let and_off = xor_off + xor_stride * h as usize;
    let and_stride = (w.div_ceil(32) * 4) as usize;
    let need = and_off + and_stride * h as usize;
    // Some 32 bpp cursors leave the AND mask out.
    let has_and = d.len() >= need;
    if d.len() < and_off || (bpp != 32 && !has_and) {
        return Err(bad());
    }
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    let mut any_alpha = false;
    for y in 0..h as usize {
        let src_row = h as usize - 1 - y;
        let xr = &d[xor_off + src_row * xor_stride..xor_off + (src_row + 1) * xor_stride];
        let ar = has_and.then(|| &d[and_off + src_row * and_stride..and_off + (src_row + 1) * and_stride]);
        for x in 0..w as usize {
            let and = ar.is_some_and(|a| a[x / 8] & (0x80 >> (x % 8)) != 0);
            let o = (y * w as usize + x) * 4;
            let px = match bpp {
                32 => {
                    let p = [xr[x * 4], xr[x * 4 + 1], xr[x * 4 + 2], xr[x * 4 + 3]];
                    any_alpha |= p[3] != 0;
                    p
                }
                24 => [xr[x * 3], xr[x * 3 + 1], xr[x * 3 + 2], if and { 0 } else { 255 }],
                _ => {
                    let per = 8 / bpp as usize;
                    let byte = xr[x / per];
                    let shift = 8 - bpp as usize * (x % per + 1);
                    let idx = ((byte >> shift) & ((1u8 << bpp) - 1)) as usize;
                    let c = d.get(pal_off + idx * 4..pal_off + idx * 4 + 3).ok_or_else(bad)?;
                    let lit = c.iter().any(|&v| v != 0);
                    match (and, lit) {
                        // Transparent, or the screen inverted: shown as white.
                        (true, false) => [0, 0, 0, 0],
                        (true, true) => [255, 255, 255, 255],
                        (false, _) => [c[0], c[1], c[2], 255],
                    }
                }
            };
            bgra[o..o + 4].copy_from_slice(&px);
        }
    }
    // An old-style 32 bpp image with no alpha at all: its AND mask says what shows.
    if bpp == 32 && !any_alpha {
        for y in 0..h as usize {
            let src_row = h as usize - 1 - y;
            for x in 0..w as usize {
                let and = has_and && d[and_off + src_row * and_stride + x / 8] & (0x80 >> (x % 8)) != 0;
                bgra[(y * w as usize + x) * 4 + 3] = if and { 0 } else { 255 };
            }
        }
    }
    Ok(Image { w, h, hot_x: 0, hot_y: 0, bgra })
}

fn decode_png(b: &[u8]) -> Result<Image, String> {
    let bad = |e: png::DecodingError| format!("not a valid PNG ({e})");
    let mut dec = png::Decoder::new(std::io::Cursor::new(b));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = dec.read_info().map_err(bad)?;
    let (w, h) = (r.info().width, r.info().height);
    check_size(w, h)?;
    let mut buf = vec![0; r.output_buffer_size().ok_or("PNG too large")?];
    let info = r.next_frame(&mut buf).map_err(bad)?;
    let px = &buf[..info.buffer_size()];
    let n = (w * h) as usize;
    let mut bgra = Vec::with_capacity(n * 4);
    for i in 0..n {
        let [r, g, b, a] = match info.color_type {
            png::ColorType::Rgba => [px[i * 4], px[i * 4 + 1], px[i * 4 + 2], px[i * 4 + 3]],
            png::ColorType::Rgb => [px[i * 3], px[i * 3 + 1], px[i * 3 + 2], 255],
            png::ColorType::GrayscaleAlpha => [px[i * 2], px[i * 2], px[i * 2], px[i * 2 + 1]],
            png::ColorType::Grayscale => [px[i], px[i], px[i], 255],
            png::ColorType::Indexed => return Err("unsupported PNG colours".into()),
        };
        bgra.extend([b, g, r, a]);
    }
    Ok(Image { w, h, hot_x: 0, hot_y: 0, bgra })
}

/// The smallest image at least `size` wide, else the largest.
pub fn pick(images: &[Image], size: u32) -> Option<&Image> {
    images
        .iter()
        .filter(|i| i.w >= size)
        .min_by_key(|i| i.w)
        .or_else(|| images.iter().max_by_key(|i| i.w))
}

/// Premultiplied RGBA as f32, for filtering.
fn pre(img: &Image, x: u32, y: u32) -> [f32; 4] {
    let o = ((y * img.w + x) * 4) as usize;
    let a = img.bgra[o + 3] as f32 / 255.0;
    [img.bgra[o] as f32 * a, img.bgra[o + 1] as f32 * a, img.bgra[o + 2] as f32 * a, a]
}

fn unpre(p: [f32; 4]) -> [u8; 4] {
    if p[3] <= 0.0 {
        return [0, 0, 0, 0];
    }
    let c = |v: f32| (v / p[3]).round().clamp(0.0, 255.0) as u8;
    [c(p[0]), c(p[1]), c(p[2]), (p[3] * 255.0).round().clamp(0.0, 255.0) as u8]
}

/// `img` scaled to `size` x `size` (box filter down, bilinear up), its hotspot scaled with it.
pub fn scale(img: &Image, size: u32) -> Image {
    let size = size.max(1);
    let mut bgra = Vec::with_capacity((size * size * 4) as usize);
    let (sx, sy) = (img.w as f32 / size as f32, img.h as f32 / size as f32);
    for y in 0..size {
        for x in 0..size {
            let mut acc = [0f32; 4];
            if sx > 1.0 || sy > 1.0 {
                let (x0, x1) = ((x as f32 * sx) as u32, (((x + 1) as f32 * sx).ceil() as u32).min(img.w));
                let (y0, y1) = ((y as f32 * sy) as u32, (((y + 1) as f32 * sy).ceil() as u32).min(img.h));
                let mut n = 0.0;
                for yy in y0..y1.max(y0 + 1) {
                    for xx in x0..x1.max(x0 + 1) {
                        let p = pre(img, xx.min(img.w - 1), yy.min(img.h - 1));
                        for k in 0..4 {
                            acc[k] += p[k];
                        }
                        n += 1.0;
                    }
                }
                acc.iter_mut().for_each(|v| *v /= n);
            } else {
                let fx = ((x as f32 + 0.5) * sx - 0.5).clamp(0.0, (img.w - 1) as f32);
                let fy = ((y as f32 + 0.5) * sy - 0.5).clamp(0.0, (img.h - 1) as f32);
                let (x0, y0) = (fx.floor() as u32, fy.floor() as u32);
                let (x1, y1) = ((x0 + 1).min(img.w - 1), (y0 + 1).min(img.h - 1));
                let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
                let (a, b, c, d) = (pre(img, x0, y0), pre(img, x1, y0), pre(img, x0, y1), pre(img, x1, y1));
                for k in 0..4 {
                    acc[k] = (a[k] * (1.0 - tx) + b[k] * tx) * (1.0 - ty) + (c[k] * (1.0 - tx) + d[k] * tx) * ty;
                }
            }
            bgra.extend(unpre(acc));
        }
    }
    let hot = |v: u32, from: u32| ((v as f32 * size as f32 / from as f32).round() as u32).min(size - 1);
    Image { w: size, h: size, hot_x: hot(img.hot_x, img.w), hot_y: hot(img.hot_y, img.h), bgra }
}

/// `img` as a `data:image/png;base64,...` URL.
pub fn png_data_url(img: &Image) -> String {
    use base64::Engine;
    let rgba: Vec<u8> = img.bgra.chunks(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, img.w, img.h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut wr = e.write_header().expect("PNG header to memory");
        wr.write_image_data(&rgba).expect("PNG data to memory");
    }
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(out))
}

/// A `.cur` file from (w, h, hot_x, hot_y, entry data) entries.
pub(crate) fn cur(entries: &[(u32, u32, u16, u16, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0, 0, 2, 0];
    out.extend((entries.len() as u16).to_le_bytes());
    let mut off = 6 + 16 * entries.len();
    let mut data: Vec<u8> = Vec::new();
    for (w, h, hx, hy, d) in entries {
        out.push(if *w >= 256 { 0 } else { *w as u8 });
        out.push(if *h >= 256 { 0 } else { *h as u8 });
        out.extend([0, 0]);
        out.extend(hx.to_le_bytes());
        out.extend(hy.to_le_bytes());
        out.extend((d.len() as u32).to_le_bytes());
        out.extend((off as u32).to_le_bytes());
        off += d.len();
        data.extend(d);
    }
    out.extend(data);
    out
}

pub(crate) fn header(w: u32, h: u32, bpp: u16) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(40u32.to_le_bytes());
    b.extend((w as i32).to_le_bytes());
    b.extend(((h * 2) as i32).to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(bpp.to_le_bytes());
    b.extend([0u8; 24]);
    b
}

pub(crate) fn mask_stride(w: u32) -> usize {
    (w as usize).div_ceil(32) * 4
}

/// A 32 bpp DIB entry from top-down BGRA pixels (all-zero AND mask).
pub(crate) fn dib32(w: u32, h: u32, top_down: &[u8]) -> Vec<u8> {
    let mut d = header(w, h, 32);
    for y in (0..h as usize).rev() {
        d.extend(&top_down[y * w as usize * 4..(y + 1) * w as usize * 4]);
    }
    d.extend(vec![0u8; mask_stride(w) * h as usize]);
    d
}

/// A `.cur` file with `img` as its one 32 bpp entry, at the image's hotspot.
pub fn encode_cur(img: &Image) -> Vec<u8> {
    cur(&[(img.w, img.h, img.hot_x as u16, img.hot_y as u16, dib32(img.w, img.h, &img.bgra))])
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) use super::{cur, dib32};
    #[test]
    fn encode_cur_round_trips() {
        let img = Image { w: 3, h: 2, hot_x: 2, hot_y: 1, bgra: (0..24).collect() };
        let back = decode(&encode_cur(&img), "cur").unwrap();
        assert_eq!(back, vec![img]);
    }

    /// A 1 bpp DIB entry: `xor` and `and` as top-down rows of bools.
    fn dib1(w: u32, h: u32, xor: &[&[bool]], and: &[&[bool]]) -> Vec<u8> {
        let mut d = header(w, h, 1);
        d.extend([0, 0, 0, 0, 255, 255, 255, 0]);
        for rows in [xor, and] {
            for y in (0..h as usize).rev() {
                let mut row = vec![0u8; mask_stride(w)];
                for x in 0..w as usize {
                    if rows[y][x] {
                        row[x / 8] |= 0x80 >> (x % 8);
                    }
                }
                d.extend(row);
            }
        }
        d
    }

    pub fn png_bytes(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(rgba).unwrap();
        out
    }

    fn solid(w: u32, h: u32, px: [u8; 4]) -> Image {
        Image { w, h, hot_x: 0, hot_y: 0, bgra: px.repeat((w * h) as usize) }
    }

    #[test]
    fn decodes_32bpp_cur_with_hotspot() {
        let px = [1, 2, 3, 255, 4, 5, 6, 128, 7, 8, 9, 0, 10, 11, 12, 255];
        let imgs = decode(&cur(&[(2, 2, 1, 0, dib32(2, 2, &px))]), "cur").unwrap();
        assert_eq!(imgs, vec![Image { w: 2, h: 2, hot_x: 1, hot_y: 0, bgra: px.to_vec() }]);
    }

    #[test]
    fn decodes_png_in_cur() {
        let rgba = [10, 20, 30, 40, 50, 60, 70, 80];
        let imgs = decode(&cur(&[(2, 1, 1, 0, png_bytes(2, 1, &rgba))]), "cur").unwrap();
        assert_eq!(imgs[0].bgra, vec![30, 20, 10, 40, 70, 60, 50, 80]);
        assert_eq!((imgs[0].w, imgs[0].h, imgs[0].hot_x, imgs[0].hot_y), (2, 1, 1, 0));
    }

    #[test]
    fn decodes_1bpp_mask_cur() {
        // Top row: transparent (AND 1, XOR 0), white (XOR 1). Bottom row: black (AND 0, XOR 0) twice.
        let d = dib1(2, 2, &[&[false, true], &[false, false]], &[&[true, false], &[false, false]]);
        let imgs = decode(&cur(&[(2, 2, 0, 0, d)]), "cur").unwrap();
        assert_eq!(imgs[0].bgra, vec![0, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255]);
    }

    #[test]
    fn png_file_hotspot_zero() {
        let imgs = decode(&png_bytes(1, 1, &[1, 2, 3, 4]), "png").unwrap();
        assert_eq!(imgs, vec![Image { w: 1, h: 1, hot_x: 0, hot_y: 0, bgra: vec![3, 2, 1, 4] }]);
    }

    #[test]
    fn pick_prefers_smallest_not_smaller() {
        let imgs = [solid(32, 32, [0; 4]), solid(64, 64, [0; 4]), solid(48, 48, [0; 4])];
        assert_eq!(pick(&imgs, 40).unwrap().w, 48);
        assert_eq!(pick(&imgs, 48).unwrap().w, 48);
        assert_eq!(pick(&imgs, 96).unwrap().w, 64);
        assert!(pick(&[], 48).is_none());
    }

    #[test]
    fn scale_moves_hotspot() {
        let mut img = solid(32, 32, [9, 9, 9, 255]);
        (img.hot_x, img.hot_y) = (2, 2);
        let s = scale(&img, 48);
        assert_eq!((s.w, s.h, s.hot_x, s.hot_y), (48, 48, 3, 3));
        assert_eq!(s.bgra.len(), 48 * 48 * 4);
        assert!(s.bgra.chunks(4).all(|p| p == [9, 9, 9, 255]));
        let mut corner = solid(32, 32, [0; 4]);
        (corner.hot_x, corner.hot_y) = (31, 31);
        let d = scale(&corner, 16);
        assert!(d.hot_x < 16 && d.hot_y < 16);
    }

    #[test]
    fn malformed_cur_is_error() {
        let mut bad = cur(&[(2, 2, 0, 0, dib32(2, 2, &[0; 16]))]);
        let n = bad.len() as u32 + 10;
        bad[18..22].copy_from_slice(&n.to_le_bytes()); // offset past the end
        assert!(decode(&bad, "cur").is_err());
        assert!(decode(&cur(&[]), "cur").is_err());
        let mut ico = cur(&[(2, 2, 0, 0, dib32(2, 2, &[0; 16]))]);
        ico[2] = 1;
        assert!(decode(&ico, "cur").is_err());
        assert!(decode(b"nonsense", "cur").is_err());
        assert!(decode(b"nonsense", "png").is_err());
        assert!(decode(&[], "bmp").is_err());
    }

    #[test]
    fn oversized_entry_scaled_down() {
        let big = vec![0u8; 300 * 300 * 4];
        assert!(decode(&cur(&[(300, 300, 0, 0, dib32(300, 300, &big))]), "cur").is_err());
        let px = vec![200u8; 200 * 200 * 4];
        let imgs = decode(&cur(&[(200, 200, 100, 0, dib32(200, 200, &px))]), "cur").unwrap();
        let s = scale(pick(&imgs, 128).unwrap(), 128);
        assert_eq!((s.w, s.hot_x), (128, 64));
    }

    #[test]
    fn too_many_images_is_error() {
        // Many entries pointing at the same data: refused before anything is decoded.
        let one = dib32(2, 2, &[0; 16]);
        let mut f = cur(&[(2, 2, 0, 0, one)]);
        let n = (MAX_IMAGES + 1) as u16;
        f[4..6].copy_from_slice(&n.to_le_bytes());
        let entry = f[6..22].to_vec();
        let data = f[22..].to_vec();
        let mut big = f[..6].to_vec();
        let off = 6 + 16 * n as u32;
        for _ in 0..n {
            let mut e = entry.clone();
            e[12..16].copy_from_slice(&off.to_le_bytes());
            big.extend(e);
        }
        big.extend(data);
        let err = decode(&big, "cur").unwrap_err();
        assert!(err.contains("images"), "{err}");
    }

    #[test]
    fn data_url_is_png() {
        let u = png_data_url(&solid(1, 1, [1, 2, 3, 4]));
        assert!(u.starts_with("data:image/png;base64,iVBORw0KGgo"), "{u}");
    }
}
