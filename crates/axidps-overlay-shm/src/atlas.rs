//! The texture atlas of the world layers: one 2048 x 2048 RGBA8 (straight alpha) picture that
//! holds every icon and trail texture, in its own shared file, `axidps-atlas` in the shared
//! folder. The cells (where each texture sits) are numbered; `layers` records refer to them by
//! index, and cell 0 is the built-in default icon the DLL draws by code.
//!
//! ```text
//! 0   u32 magic, u32 version, u64 seq (bumped after each complete write; odd while writing)
//! 16  u64 gen (bumped on each new atlas; layers carry the gen their cells refer to)
//! 24  u16 width, u16 height, u32 cell count
//! 32  MAX_CELLS cells of 8 bytes: u16 x, y, w, h
//! PIXELS_OFF  width x height RGBA8 pixels, row stride SIZE * 4
//! ```
//!
//! Every multi-byte value is little-endian.

pub const MAGIC: u32 = 0x534c_5441; // public-check:ok
pub const VERSION: u32 = 1;
pub const SIZE: usize = 2048;
/// Cells and their gutters start on multiples of this, so the DLL's mip levels (down to 1/ALIGN
/// size) never mix one cell with the next.
pub const ALIGN: usize = 4;
pub const MAX_CELLS: usize = 1024;
pub const SEQ_OFF: usize = 8;
pub const GEN_OFF: usize = 16;
pub const DIM_OFF: usize = 24;
pub const COUNT_OFF: usize = 28;
pub const CELLS_OFF: usize = 32;
pub const PIXELS_OFF: usize = CELLS_OFF + MAX_CELLS * 8;
pub const PIXELS_LEN: usize = SIZE * SIZE * 4;
pub const FILE_LEN: usize = PIXELS_OFF + PIXELS_LEN;

/// Write the atlas: seq goes odd, cells and pixels are written, seq goes even. `pixels` is
/// `SIZE` x `SIZE` RGBA8 (anything longer is cut, shorter leaves the rest as it was).
pub fn write(shm: &mut [u8], generation: u64, cells: &[[u16; 4]], pixels: &[u8]) {
    let n = cells.len().min(MAX_CELLS);
    let seq = u64::from_le_bytes(shm[SEQ_OFF..SEQ_OFF + 8].try_into().unwrap());
    let odd = (seq | 1).wrapping_add(if seq & 1 == 1 { 2 } else { 0 });
    shm[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    shm[4..8].copy_from_slice(&VERSION.to_le_bytes());
    shm[SEQ_OFF..SEQ_OFF + 8].copy_from_slice(&odd.to_le_bytes());
    std::sync::atomic::fence(std::sync::atomic::Ordering::Release);
    shm[GEN_OFF..GEN_OFF + 8].copy_from_slice(&generation.to_le_bytes());
    shm[DIM_OFF..DIM_OFF + 2].copy_from_slice(&(SIZE as u16).to_le_bytes());
    shm[DIM_OFF + 2..DIM_OFF + 4].copy_from_slice(&(SIZE as u16).to_le_bytes());
    shm[COUNT_OFF..COUNT_OFF + 4].copy_from_slice(&(n as u32).to_le_bytes());
    for (i, c) in cells.iter().take(n).enumerate() {
        let o = CELLS_OFF + i * 8;
        for (k, v) in c.iter().enumerate() {
            shm[o + k * 2..o + k * 2 + 2].copy_from_slice(&v.to_le_bytes());
        }
    }
    let p = pixels.len().min(PIXELS_LEN);
    shm[PIXELS_OFF..PIXELS_OFF + p].copy_from_slice(&pixels[..p]);
    std::sync::atomic::fence(std::sync::atomic::Ordering::Release);
    shm[SEQ_OFF..SEQ_OFF + 8].copy_from_slice(&odd.wrapping_add(1).to_le_bytes());
}

fn seq(shm: &[u8]) -> Option<u64> {
    if shm.len() < FILE_LEN
        || u32::from_le_bytes(shm[0..4].try_into().unwrap()) != MAGIC
        || u32::from_le_bytes(shm[4..8].try_into().unwrap()) != VERSION
    {
        return None;
    }
    let s = u64::from_le_bytes(shm[SEQ_OFF..SEQ_OFF + 8].try_into().unwrap());
    (s & 1 == 0).then_some(s)
}

/// The seq, gen and cells, or None while mid-write or foreign. Cells are clamped: at most
/// `MAX_CELLS`, and each rectangle inside the atlas (one that is not becomes empty).
pub fn read_header(shm: &[u8]) -> Option<(u64, u64, Vec<[u16; 4]>)> {
    let s = seq(shm)?;
    std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
    let generation = u64::from_le_bytes(shm[GEN_OFF..GEN_OFF + 8].try_into().unwrap());
    let n = (u32::from_le_bytes(shm[COUNT_OFF..COUNT_OFF + 4].try_into().unwrap()) as usize)
        .min(MAX_CELLS);
    let cells = (0..n)
        .map(|i| {
            let o = CELLS_OFF + i * 8;
            let v =
                |k: usize| u16::from_le_bytes(shm[o + k * 2..o + k * 2 + 2].try_into().unwrap());
            let (x, y, w, h) = (v(0) as usize, v(1) as usize, v(2) as usize, v(3) as usize);
            if x + w <= SIZE && y + h <= SIZE {
                [x as u16, y as u16, w as u16, h as u16]
            } else {
                [0; 4]
            }
        })
        .collect();
    std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
    (seq(shm) == Some(s)).then_some((s, generation, cells))
}

/// The pixel bytes (`SIZE` x `SIZE` RGBA8), or None if the file is too short.
pub fn pixels(shm: &[u8]) -> Option<&[u8]> {
    shm.get(PIXELS_OFF..PIXELS_OFF + PIXELS_LEN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_header_roundtrip() {
        let mut shm = vec![0u8; FILE_LEN];
        assert!(read_header(&shm).is_none(), "not written yet");
        let cells = [[0, 0, 0, 0], [2, 2, 64, 32], [70, 2, 128, 128]];
        let mut px = vec![0u8; 64];
        px[..4].copy_from_slice(&[1, 2, 3, 4]);
        write(&mut shm, 7, &cells, &px);
        let (s, generation, got) = read_header(&shm).unwrap();
        assert_eq!((s & 1, generation), (0, 7));
        assert_eq!(got, cells);
        assert_eq!(&pixels(&shm).unwrap()[..4], &[1, 2, 3, 4]);
        write(&mut shm, 8, &cells[..1], &[]);
        let (s2, gen2, got2) = read_header(&shm).unwrap();
        assert!(s2 > s);
        assert_eq!((gen2, got2.len()), (8, 1));
    }

    #[test]
    fn garbage_header_is_clamped() {
        let mut shm = vec![0u8; FILE_LEN];
        write(&mut shm, 1, &[[0, 0, 4, 4]], &[]);
        shm[COUNT_OFF..COUNT_OFF + 4].copy_from_slice(&99_999u32.to_le_bytes());
        let o = CELLS_OFF + 8;
        shm[o..o + 8].copy_from_slice(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
        let (_, _, cells) = read_header(&shm).unwrap();
        assert_eq!(cells.len(), MAX_CELLS);
        assert_eq!(cells[1], [0; 4]);
        shm[SEQ_OFF] |= 1;
        assert!(read_header(&shm).is_none(), "mid-write");
        assert!(read_header(&shm[..100]).is_none(), "too short");
    }
}
