//! Cursor replacements: what the overlay host hands the DLL so it can swap the game's mouse
//! cursors for the player's images (the built-in Cursors plugin, permission `cursors`), and the
//! game cursors the DLL has seen, handed back so the plugin can list them.
//!
//! Its own shared file, `axidps-cursors` in the shared folder (`axidps_protocol::shared`):
//!
//! ```text
//! 0          u32 magic, u32 version, u64 seq (host; bumped after each complete write, odd while writing)
//! 16         u32 entry count, u32 reserved, u64 host heartbeat ms
//! 32         MAX_ENTRIES slots of SLOT_LEN bytes (see below)
//! SEEN_OFF   u64 seen seq (DLL; same odd/even rule), u32 seen count, u32 reserved
//! SEEN_OFF+16 MAX_SEEN slots of SLOT_LEN bytes
//! ```
//!
//! A slot is `u64 id, u32 w, u32 h, u32 hot_x, u32 hot_y, u64 reserved`, then `w * h * 4` bytes
//! of pixels (in a `MAX_SIDE * MAX_SIDE * 4` area). Seen slots leave the hotspot at 0. Pixels are
//! top-down rows of BGRA bytes, straight alpha. Every multi-byte value is little-endian. The DLL
//! only acts on entries whose heartbeat is fresh, so replacements go away when the host stops.

pub const MAGIC: u32 = 0x5543_5841; // "AXCU" public-check:ok
pub const VERSION: u32 = 1;
pub const MAX_ENTRIES: usize = 64;
pub const MAX_SEEN: usize = 64;
pub const MAX_SIDE: u32 = 128;
/// Entries whose host heartbeat is older than this are ignored.
pub const STALE_MS: u64 = 5_000;
pub const SEQ_OFF: usize = 8;
pub const COUNT_OFF: usize = 16;
pub const HB_OFF: usize = 24;
pub const ENTRIES_OFF: usize = 32;
const SLOT_HEAD: usize = 32;
pub const SLOT_LEN: usize = SLOT_HEAD + (MAX_SIDE * MAX_SIDE * 4) as usize;
pub const SEEN_OFF: usize = ENTRIES_OFF + MAX_ENTRIES * SLOT_LEN;
pub const SEEN_SEQ_OFF: usize = SEEN_OFF;
const SEEN_COUNT_OFF: usize = SEEN_OFF + 8;
const SEEN_SLOTS_OFF: usize = SEEN_OFF + 16;
pub const FILE_LEN: usize = SEEN_SLOTS_OFF + MAX_SEEN * SLOT_LEN;

/// A replacement: the game cursor `id` shows `bgra` (`w` x `h`) with its hotspot at `hot_x, hot_y`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub w: u32,
    pub h: u32,
    pub hot_x: u32,
    pub hot_y: u32,
    pub bgra: Vec<u8>,
}

/// A game cursor the DLL has seen: its id and its own pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub id: u64,
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

/// A cursor's id: FNV-1a 64 over `w`, `h` (little-endian) and its BGRA pixels.
pub fn cursor_id(w: u32, h: u32, bgra: &[u8]) -> u64 {
    let mut x: u64 = 0xcbf2_9ce4_8422_2325; // public-check:ok
    for &b in w.to_le_bytes().iter().chain(&h.to_le_bytes()).chain(bgra) {
        x ^= b as u64;
        x = x.wrapping_mul(0x0000_0100_0000_01b3); // public-check:ok
    }
    x
}

/// Custom Cursors' saved pixels (one 0xAARRGGBB value each) as BGRA bytes.
pub fn cc_pixels(bits: &[u32]) -> Vec<u8> {
    bits.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

fn valid(w: u32, h: u32, len: usize) -> bool {
    (1..=MAX_SIDE).contains(&w) && (1..=MAX_SIDE).contains(&h) && len == (w * h * 4) as usize
}

fn put_slot(b: &mut [u8], id: u64, w: u32, h: u32, hot: (u32, u32), bgra: &[u8]) {
    b[0..8].copy_from_slice(&id.to_le_bytes());
    b[8..12].copy_from_slice(&w.to_le_bytes());
    b[12..16].copy_from_slice(&h.to_le_bytes());
    b[16..20].copy_from_slice(&hot.0.to_le_bytes());
    b[20..24].copy_from_slice(&hot.1.to_le_bytes());
    b[SLOT_HEAD..SLOT_HEAD + bgra.len()].copy_from_slice(bgra);
}

/// (id, w, h, hot_x, hot_y, pixels), or None for a slot with a bad size.
fn get_slot(b: &[u8]) -> Option<(u64, u32, u32, u32, u32, Vec<u8>)> {
    let (w, h) = (u32_at(b, 8), u32_at(b, 12));
    if !(1..=MAX_SIDE).contains(&w) || !(1..=MAX_SIDE).contains(&h) {
        return None;
    }
    let px = b[SLOT_HEAD..SLOT_HEAD + (w * h * 4) as usize].to_vec();
    Some((u64_at(b, 0), w, h, u32_at(b, 16), u32_at(b, 20), px))
}

/// Bumps the seq at `off` to odd (writing) and returns the even value to store when done.
fn begin(shm: &mut [u8], off: usize) -> u64 {
    let s = u64_at(shm, off);
    let odd = (s | 1).wrapping_add(if s & 1 == 1 { 2 } else { 0 });
    shm[off..off + 8].copy_from_slice(&odd.to_le_bytes());
    std::sync::atomic::fence(std::sync::atomic::Ordering::Release);
    odd.wrapping_add(1)
}

fn end(shm: &mut [u8], off: usize, even: u64) {
    std::sync::atomic::fence(std::sync::atomic::Ordering::Release);
    shm[off..off + 8].copy_from_slice(&even.to_le_bytes());
}

/// Host: write the whole table (seq odd while writing). Entries with a bad size are dropped,
/// and only the first MAX_ENTRIES are kept.
pub fn write(shm: &mut [u8], entries: &[Entry], now_ms: u64) {
    let keep: Vec<&Entry> = entries.iter().filter(|e| valid(e.w, e.h, e.bgra.len())).take(MAX_ENTRIES).collect();
    shm[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    shm[4..8].copy_from_slice(&VERSION.to_le_bytes());
    let even = begin(shm, SEQ_OFF);
    shm[COUNT_OFF..COUNT_OFF + 4].copy_from_slice(&(keep.len() as u32).to_le_bytes());
    for (i, e) in keep.iter().enumerate() {
        let o = ENTRIES_OFF + i * SLOT_LEN;
        put_slot(&mut shm[o..o + SLOT_LEN], e.id, e.w, e.h, (e.hot_x, e.hot_y), &e.bgra);
    }
    heartbeat(shm, now_ms);
    end(shm, SEQ_OFF, even);
}

/// Host: alive (written about once a second).
pub fn heartbeat(shm: &mut [u8], now_ms: u64) {
    shm[HB_OFF..HB_OFF + 8].copy_from_slice(&now_ms.to_le_bytes());
}

/// The entries' seq a reader compares to tell whether to read again (None mid-write or not ours).
pub fn seq(shm: &[u8]) -> Option<u64> {
    if u32_at(shm, 0) != MAGIC || u32_at(shm, 4) != VERSION {
        return None;
    }
    let s = u64_at(shm, SEQ_OFF);
    (s & 1 == 0).then_some(s)
}

/// DLL: the host is running (our file, heartbeat fresh), whether or not it is mid-write.
pub fn host_fresh(shm: &[u8], now_ms: u64) -> bool {
    u32_at(shm, 0) == MAGIC && u32_at(shm, 4) == VERSION && now_ms.saturating_sub(u64_at(shm, HB_OFF)) <= STALE_MS
}

/// DLL: the entries, or None if mid-write or not ours; empty when the host has gone quiet.
pub fn read(shm: &[u8], now_ms: u64) -> Option<(u64, Vec<Entry>)> {
    let s = seq(shm)?;
    std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
    let hb = u64_at(shm, HB_OFF);
    let n = (u32_at(shm, COUNT_OFF) as usize).min(MAX_ENTRIES);
    let entries = (0..n)
        .filter_map(|i| get_slot(&shm[ENTRIES_OFF + i * SLOT_LEN..ENTRIES_OFF + (i + 1) * SLOT_LEN]))
        .map(|(id, w, h, hot_x, hot_y, bgra)| Entry { id, w, h, hot_x, hot_y, bgra })
        .collect();
    std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
    if seq(shm) != Some(s) {
        return None;
    }
    if now_ms.saturating_sub(hb) > STALE_MS {
        return Some((s, Vec::new()));
    }
    Some((s, entries))
}

/// DLL: write the game cursors seen so far (bad sizes dropped, at most MAX_SEEN).
pub fn write_seen(shm: &mut [u8], seen: &[Seen]) {
    let keep: Vec<&Seen> = seen.iter().filter(|s| valid(s.w, s.h, s.bgra.len())).take(MAX_SEEN).collect();
    let even = begin(shm, SEEN_SEQ_OFF);
    shm[SEEN_COUNT_OFF..SEEN_COUNT_OFF + 4].copy_from_slice(&(keep.len() as u32).to_le_bytes());
    for (i, s) in keep.iter().enumerate() {
        let o = SEEN_SLOTS_OFF + i * SLOT_LEN;
        put_slot(&mut shm[o..o + SLOT_LEN], s.id, s.w, s.h, (0, 0), &s.bgra);
    }
    end(shm, SEEN_SEQ_OFF, even);
}

/// Host: the game cursors the DLL has seen (empty while it is mid-write).
pub fn read_seen(shm: &[u8]) -> Vec<Seen> {
    let s = u64_at(shm, SEEN_SEQ_OFF);
    if s & 1 == 1 {
        return Vec::new();
    }
    std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
    let n = (u32_at(shm, SEEN_COUNT_OFF) as usize).min(MAX_SEEN);
    let out = (0..n)
        .filter_map(|i| get_slot(&shm[SEEN_SLOTS_OFF + i * SLOT_LEN..SEEN_SLOTS_OFF + (i + 1) * SLOT_LEN]))
        .map(|(id, w, h, _, _, bgra)| Seen { id, w, h, bgra })
        .collect();
    std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
    if u64_at(shm, SEEN_SEQ_OFF) != s {
        return Vec::new();
    }
    out
}

/// A monochrome cursor as BGRA, from its mask bitmap read at 32 bpp: `and` is the top half, `xor`
/// the bottom (each the same size). AND white + XOR black is transparent; AND white + XOR white
/// (the screen inverted) shows white; AND black shows the XOR colour.
pub fn mono_to_bgra(and: &[u8], xor: &[u8]) -> Vec<u8> {
    and.chunks_exact(4)
        .zip(xor.chunks_exact(4))
        .flat_map(|(a, x)| {
            let lit = |p: &[u8]| p[0] | p[1] | p[2] != 0;
            match (lit(a), lit(x)) {
                (true, false) => [0, 0, 0, 0],
                (true, true) => [255, 255, 255, 255],
                (false, _) => [x[0], x[1], x[2], 255],
            }
        })
        .collect()
}

/// A colour cursor with no alpha at all (every alpha byte 0) takes its transparency from the AND
/// mask (read at 32 bpp, white = transparent). Pixels with alpha are left alone.
pub fn mask_alpha(bgra: &mut [u8], and: &[u8]) {
    if bgra.chunks_exact(4).any(|p| p[3] != 0) {
        return;
    }
    for (p, a) in bgra.chunks_exact_mut(4).zip(and.chunks_exact(4)) {
        p[3] = if a[0] | a[1] | a[2] != 0 { 0 } else { 255 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64, side: u32) -> Entry {
        let bgra = (0..side * side * 4).map(|i| (i % 251) as u8).collect();
        Entry { id, w: side, h: side, hot_x: 1, hot_y: side - 1, bgra }
    }

    #[test]
    fn entries_round_trip() {
        let mut shm = vec![0u8; FILE_LEN];
        let es = vec![entry(7, 2), entry(u64::MAX, MAX_SIDE)];
        write(&mut shm, &es, 1000);
        let (s, got) = read(&shm, 1500).unwrap();
        assert_eq!(s % 2, 0);
        assert_eq!(got, es);
        // Stale: nothing.
        assert_eq!(read(&shm, 1000 + STALE_MS + 1).unwrap().1, vec![]);
        // Not ours: None.
        assert!(read(&vec![0u8; FILE_LEN], 0).is_none());
    }

    #[test]
    fn oversized_or_short_slots_dropped() {
        let mut shm = vec![0u8; FILE_LEN];
        let mut big = entry(1, 2);
        big.w = MAX_SIDE + 1;
        let mut short = entry(2, 4);
        short.bgra.pop();
        let good = entry(3, 3);
        write(&mut shm, &[big, short, good.clone()], 0);
        assert_eq!(read(&shm, 0).unwrap().1, vec![good]);
    }

    #[test]
    fn too_many_entries_truncated() {
        let mut shm = vec![0u8; FILE_LEN];
        let es: Vec<Entry> = (0..MAX_ENTRIES as u64 + 5).map(|i| entry(i, 1)).collect();
        write(&mut shm, &es, 0);
        assert_eq!(read(&shm, 0).unwrap().1.len(), MAX_ENTRIES);
    }

    #[test]
    fn seen_round_trip() {
        let mut shm = vec![0u8; FILE_LEN];
        let s = vec![Seen { id: 9, w: 2, h: 1, bgra: vec![1, 2, 3, 4, 5, 6, 7, 8] }];
        write_seen(&mut shm, &s);
        assert_eq!(read_seen(&shm), s);
        // The host's write doesn't touch what the DLL saw.
        write(&mut shm, &[entry(1, 1)], 0);
        assert_eq!(read_seen(&shm), s);
    }

    #[test]
    fn cursor_id_is_stable() {
        assert_eq!(cursor_id(1, 1, &[1, 2, 3, 4]), 0xef73_dc3a_80c8_da6d); // public-check:ok
        let px = [0u8; 8];
        assert_ne!(cursor_id(1, 2, &px), cursor_id(2, 1, &px));
    }

    #[test]
    fn cc_bits_hash_like_dll() {
        assert_eq!(cc_pixels(&[0xFF11_2233]), vec![0x33, 0x22, 0x11, 0xFF]); // public-check:ok
    }

    #[test]
    fn mask_only_cursor_expands() {
        const W: [u8; 4] = [255, 255, 255, 0];
        const B: [u8; 4] = [0, 0, 0, 0];
        let and = [W, W, B, B].concat();
        let xor = [B, W, B, W].concat();
        assert_eq!(
            mono_to_bgra(&and, &xor),
            [[0, 0, 0, 0], [255, 255, 255, 255], [0, 0, 0, 255], [255, 255, 255, 255]].concat()
        );
    }

    #[test]
    fn mask_gives_alpha_only_without_any() {
        let and = [[255, 255, 255, 0], [0, 0, 0, 0]].concat();
        let mut px = vec![9, 9, 9, 0, 8, 8, 8, 0];
        mask_alpha(&mut px, &and);
        assert_eq!(px, [9, 9, 9, 0, 8, 8, 8, 255]);
        let mut with = vec![9, 9, 9, 10, 8, 8, 8, 0];
        mask_alpha(&mut with, &and);
        assert_eq!(with, [9, 9, 9, 10, 8, 8, 8, 0], "has alpha: untouched");
    }

    #[test]
    fn host_fresh_ignores_a_write_in_progress() {
        let mut shm = vec![0u8; FILE_LEN];
        assert!(!host_fresh(&shm, 0), "not ours");
        write(&mut shm, &[entry(1, 1)], 1000);
        assert!(host_fresh(&shm, 1000 + STALE_MS));
        assert!(!host_fresh(&shm, 1000 + STALE_MS + 1));
        // Mid-write (seq odd): still running.
        let s = u64_at(&shm, SEQ_OFF) | 1;
        shm[SEQ_OFF..SEQ_OFF + 8].copy_from_slice(&s.to_le_bytes());
        assert!(seq(&shm).is_none());
        assert!(host_fresh(&shm, 1000));
    }
}
