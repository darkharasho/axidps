//! The arcdps healing stats addon's sharing protocol (`evtc_rpc`), as its server
//! (`evtc-rpc.kappa322.com`) speaks it today: gRPC `evtc_rpc.evtc_rpc/Connect`, a bidirectional
//! stream of `Message { bytes blob = 1; }`, each blob one packed little-endian message.
//!
//! axidps registers itself (account and instance id) so that addon users, who list their squad
//! as peers, have their heals forwarded to it, and reads the `CombatEvent`s that come back. See
//! the gw2-squad-share proposal, `docs/existing/healing-stats.md`, for the protocol as read from
//! the addon's source.

/// The healing stats server's default address.
pub const DEFAULT_URL: &str = "https://evtc-rpc.kappa322.com";
/// The gRPC method.
pub const PATH: &str = "/evtc_rpc.evtc_rpc/Connect";

/// `Header.MessageVersion`: anything else ends the stream.
const VERSION: u32 = 1;
const REGISTER_SELF: u32 = 1;
const SET_SELF_ID: u32 = 2;
const COMBAT_EVENT: u32 = 5;

/// arcdps `cbtevent`, the 64 bytes the addon sends, with the fields axidps reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CbtEvent {
    /// The sender's `timeGetTime()` in ms: its own clock, not ours.
    pub time: u64,
    pub value: i32,
    pub buff_dmg: i32,
    pub skillid: u32,
    pub src_instid: u16,
    pub dst_instid: u16,
    pub src_master_instid: u16,
    pub dst_master_instid: u16,
    pub iff: u8,
    pub buff: u8,
    pub result: u8,
    pub is_activation: u8,
    pub is_buffremove: u8,
    pub is_statechange: u8,
    pub is_shields: u8,
    pub is_offcycle: u8,
}

const CBT_LEN: usize = 64;

impl CbtEvent {
    fn parse(b: &[u8]) -> Option<Self> {
        let b: &[u8; CBT_LEN] = b.get(..CBT_LEN)?.try_into().ok()?;
        let u16_at = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
        let u32_at = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        Some(Self {
            time: u64::from_le_bytes(b[0..8].try_into().unwrap()),
            value: u32_at(24) as i32,
            buff_dmg: u32_at(28) as i32,
            skillid: u32_at(36),
            src_instid: u16_at(40),
            dst_instid: u16_at(42),
            src_master_instid: u16_at(44),
            dst_master_instid: u16_at(46),
            iff: b[48],
            buff: b[49],
            result: b[50],
            is_activation: b[51],
            is_buffremove: b[52],
            is_statechange: b[56],
            is_shields: b[58],
            is_offcycle: b[59],
        })
    }

    #[cfg(test)]
    pub(crate) fn to_bytes(self) -> [u8; CBT_LEN] {
        let mut b = [0u8; CBT_LEN];
        b[0..8].copy_from_slice(&self.time.to_le_bytes());
        b[24..28].copy_from_slice(&self.value.to_le_bytes());
        b[28..32].copy_from_slice(&self.buff_dmg.to_le_bytes());
        b[36..40].copy_from_slice(&self.skillid.to_le_bytes());
        b[40..42].copy_from_slice(&self.src_instid.to_le_bytes());
        b[42..44].copy_from_slice(&self.dst_instid.to_le_bytes());
        b[44..46].copy_from_slice(&self.src_master_instid.to_le_bytes());
        b[46..48].copy_from_slice(&self.dst_master_instid.to_le_bytes());
        b[48] = self.iff;
        b[49] = self.buff;
        b[50] = self.result;
        b[51] = self.is_activation;
        b[52] = self.is_buffremove;
        b[56] = self.is_statechange;
        b[58] = self.is_shields;
        b[59] = self.is_offcycle;
        b
    }
}

/// A `CombatEvent` the server forwarded: `sender` is the reporting peer's instance id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Forwarded {
    pub sender: u16,
    pub ev: CbtEvent,
}

fn blob(kind: u32, body: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(8 + body.len());
    b.extend_from_slice(&VERSION.to_le_bytes());
    b.extend_from_slice(&kind.to_le_bytes());
    b.extend_from_slice(body);
    b
}

/// `RegisterSelf`: our instance id and account name as arcdps gives it (`:Name.1234`). `None`
/// for a name that does not fit its one-byte length.
pub fn register_self(id: u16, account: &str) -> Option<Vec<u8>> {
    let len = u8::try_from(account.len()).ok().filter(|&l| l > 0)?;
    let mut body = Vec::with_capacity(3 + account.len());
    body.extend_from_slice(&id.to_le_bytes());
    body.push(len);
    body.extend_from_slice(account.as_bytes());
    Some(blob(REGISTER_SELF, &body))
}

/// `SetSelfId`: our instance id after a map change.
pub fn set_self_id(id: u16) -> Vec<u8> {
    blob(SET_SELF_ID, &id.to_le_bytes())
}

/// A blob from the server: a forwarded `CombatEvent`, else `None` (other types are ignored, as
/// the addon does).
pub fn parse_blob(b: &[u8]) -> Option<Forwarded> {
    let version = u32::from_le_bytes(b.get(0..4)?.try_into().ok()?);
    let kind = u32::from_le_bytes(b.get(4..8)?.try_into().ok()?);
    if version != VERSION || kind != COMBAT_EVENT || b.len() != 8 + CBT_LEN + 2 {
        return None;
    }
    let ev = CbtEvent::parse(&b[8..8 + CBT_LEN])?;
    let sender = u16::from_le_bytes([b[8 + CBT_LEN], b[8 + CBT_LEN + 1]]);
    Some(Forwarded { sender, ev })
}

/// The protobuf `Message { bytes blob = 1; }` around `blob`.
pub fn message(blob: &[u8]) -> Vec<u8> {
    let mut m = Vec::with_capacity(blob.len() + 6);
    m.push(0x0a);
    let mut n = blob.len() as u64;
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            m.push(byte);
            break;
        }
        m.push(byte | 0x80);
    }
    m.extend_from_slice(blob);
    m
}

fn varint(b: &[u8], at: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *b.get(*at)?;
        *at += 1;
        v |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// The `blob` field of a protobuf `Message` (empty if absent), skipping unknown fields.
pub fn parse_message(m: &[u8]) -> Option<&[u8]> {
    let mut at = 0;
    let mut out: &[u8] = &[];
    while at < m.len() {
        let key = varint(m, &mut at)?;
        match key & 7 {
            0 => {
                varint(m, &mut at)?;
            }
            1 => at = at.checked_add(8)?,
            2 => {
                let len = usize::try_from(varint(m, &mut at)?).ok()?;
                let end = at.checked_add(len)?;
                let v = m.get(at..end)?;
                if key >> 3 == 1 {
                    out = v;
                }
                at = end;
            }
            5 => at = at.checked_add(4)?,
            _ => return None,
        }
    }
    (at == m.len()).then_some(out)
}

/// A gRPC length-prefixed frame (uncompressed) around a protobuf message.
pub fn frame(msg: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(5 + msg.len());
    f.push(0);
    f.extend_from_slice(&(msg.len() as u32).to_be_bytes());
    f.extend_from_slice(msg);
    f
}

/// Largest gRPC message accepted: forwarded events are 76 bytes, so this is generous.
const MAX_FRAME: usize = 64 * 1024;

/// Splits a byte stream into gRPC frames.
#[derive(Debug, Default)]
pub struct Deframer {
    buf: Vec<u8>,
}

impl Deframer {
    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    /// The next whole frame's message, `Some(Err)` for a frame that can't be read (compressed or
    /// too large: the stream is unusable).
    pub fn next_frame(&mut self) -> Option<Result<Vec<u8>, String>> {
        if self.buf.len() < 5 {
            return None;
        }
        if self.buf[0] != 0 {
            return Some(Err("compressed gRPC frame".into()));
        }
        let len = u32::from_be_bytes(self.buf[1..5].try_into().unwrap()) as usize;
        if len > MAX_FRAME {
            return Some(Err(format!("gRPC frame of {len} bytes")));
        }
        if self.buf.len() < 5 + len {
            return None;
        }
        let msg = self.buf[5..5 + len].to_vec();
        self.buf.drain(..5 + len);
        Some(Ok(msg))
    }
}

/// arcdps `CBTS_ENTERCOMBAT` / `CBTS_EXITCOMBAT`.
const CBTS_ENTERCOMBAT: u8 = 1;
const CBTS_EXITCOMBAT: u8 = 2;
/// Glyph of the Stars: only ever heals downed players, but the game doesn't mark it so (the
/// addon patches it the same way).
const GLYPH_OF_THE_STARS: u32 = 55026;

/// What a forwarded event means to axidps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Meaning {
    /// The sender entered or left combat (its own clock).
    Combat { time: u64, in_combat: bool },
    /// A heal or barrier in the sender's local stream.
    Heal {
        time: u64,
        src: u16,
        src_master: u16,
        dst: u16,
        skill: u32,
        amount: u32,
        barrier: bool,
        /// Over time (`buff_dmg`), not direct.
        buff: bool,
        downed: bool,
    },
}

/// The addon's own classification (its `GetEventType` on the local stream, then `PreProcessEvent`):
/// healing is a positive direct `value` with a strike result, or a positive `buff_dmg`.
/// Combat changes count only when the sender itself is the source.
pub fn meaning(f: &Forwarded) -> Option<Meaning> {
    let e = &f.ev;
    match e.is_statechange {
        CBTS_ENTERCOMBAT | CBTS_EXITCOMBAT => {
            return (e.src_instid == f.sender).then_some(Meaning::Combat {
                time: e.time,
                in_combat: e.is_statechange == CBTS_ENTERCOMBAT,
            });
        }
        0 => {}
        _ => return None,
    }
    if e.is_activation != 0 || e.is_buffremove != 0 {
        return None;
    }
    let (amount, buff) = if e.buff == 0 {
        // Normal, crit or glance.
        if e.result > 2 || e.value <= 0 {
            return None;
        }
        (e.value, false)
    } else {
        if e.buff_dmg <= 0 {
            return None;
        }
        (e.buff_dmg, true)
    };
    Some(Meaning::Heal {
        time: e.time,
        src: e.src_instid,
        src_master: e.src_master_instid,
        dst: e.dst_instid,
        skill: e.skillid,
        amount: amount as u32,
        barrier: e.is_shields != 0,
        buff,
        downed: e.is_offcycle == 1 || (buff && e.skillid == GLYPH_OF_THE_STARS),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forwarded(sender: u16, ev: CbtEvent) -> Vec<u8> {
        let mut body = ev.to_bytes().to_vec();
        body.extend_from_slice(&sender.to_le_bytes());
        blob(COMBAT_EVENT, &body)
    }

    #[test]
    fn register_self_matches_the_addon_layout() {
        let b = register_self(0x1234, ":A.1").unwrap();
        assert_eq!(
            b,
            [1, 0, 0, 0, 1, 0, 0, 0, 0x34, 0x12, 4, b':', b'A', b'.', b'1']
        );
        assert_eq!(set_self_id(7), [1, 0, 0, 0, 2, 0, 0, 0, 7, 0]);
        assert!(register_self(1, "").is_none());
        assert!(register_self(1, &"x".repeat(256)).is_none());
    }

    #[test]
    fn forwarded_events_round_trip() {
        let ev = CbtEvent {
            time: 123_456,
            value: 900,
            skillid: 5503,
            src_instid: 10,
            dst_instid: 11,
            iff: 0,
            ..Default::default()
        };
        let b = forwarded(10, ev);
        assert_eq!(b.len(), 8 + 66);
        assert_eq!(parse_blob(&b), Some(Forwarded { sender: 10, ev }));
        // Wrong version, other types and short blobs are ignored.
        let mut bad = b.clone();
        bad[0] = 2;
        assert_eq!(parse_blob(&bad), None);
        assert_eq!(parse_blob(&set_self_id(3)), None);
        assert_eq!(parse_blob(&b[..70]), None);
    }

    #[test]
    fn protobuf_and_grpc_framing() {
        let blob = vec![7u8; 200];
        let m = message(&blob);
        assert_eq!(&m[..3], &[0x0a, 0xc8, 0x01]);
        assert_eq!(parse_message(&m), Some(&blob[..]));
        // Unknown fields around it are skipped; an empty message has an empty blob.
        let mut with_extra = vec![0x10, 0x05];
        with_extra.extend_from_slice(&m);
        assert_eq!(parse_message(&with_extra), Some(&blob[..]));
        assert_eq!(parse_message(&[]), Some(&[][..]));
        assert_eq!(parse_message(&[0x0a, 0x05, 1]), None);

        let mut d = Deframer::default();
        let f = frame(&m);
        d.push(&f[..3]);
        assert!(d.next_frame().is_none());
        d.push(&f[3..]);
        d.push(&frame(b"x"));
        assert_eq!(d.next_frame(), Some(Ok(m)));
        assert_eq!(d.next_frame(), Some(Ok(b"x".to_vec())));
        assert!(d.next_frame().is_none());
        d.push(&[1, 0, 0, 0, 0]);
        assert!(matches!(d.next_frame(), Some(Err(_))));
    }

    #[test]
    fn classifies_like_the_addon() {
        let f = |ev| Forwarded { sender: 10, ev };
        let base = CbtEvent {
            time: 50,
            src_instid: 10,
            dst_instid: 11,
            skillid: 9,
            ..Default::default()
        };
        // Direct heal, crit.
        let heal = CbtEvent { value: 300, result: 1, ..base };
        assert_eq!(
            meaning(&f(heal)),
            Some(Meaning::Heal {
                time: 50,
                src: 10,
                src_master: 0,
                dst: 11,
                skill: 9,
                amount: 300,
                barrier: false,
                buff: false,
                downed: false
            })
        );
        // Direct damage (negative in the local stream), activations and other results are not.
        assert_eq!(meaning(&f(CbtEvent { value: -300, ..base })), None);
        assert_eq!(meaning(&f(CbtEvent { value: 300, result: 5, ..base })), None);
        assert_eq!(meaning(&f(CbtEvent { value: 300, is_activation: 1, ..base })), None);
        // Barrier over time on a downed target.
        let barrier = CbtEvent {
            buff: 1,
            buff_dmg: 120,
            is_shields: 1,
            is_offcycle: 1,
            ..base
        };
        assert!(matches!(
            meaning(&f(barrier)),
            Some(Meaning::Heal { amount: 120, barrier: true, buff: true, downed: true, .. })
        ));
        // A buff apply (no amount) is not a heal; Glyph of the Stars is always downed.
        assert_eq!(meaning(&f(CbtEvent { buff: 1, ..base })), None);
        let glyph = CbtEvent { buff: 1, buff_dmg: 40, skillid: GLYPH_OF_THE_STARS, ..base };
        assert!(matches!(meaning(&f(glyph)), Some(Meaning::Heal { downed: true, .. })));
        // Combat changes: only the sender's own.
        let enter = CbtEvent { is_statechange: CBTS_ENTERCOMBAT, ..base };
        assert_eq!(
            meaning(&f(enter)),
            Some(Meaning::Combat { time: 50, in_combat: true })
        );
        let other = CbtEvent { is_statechange: CBTS_EXITCOMBAT, src_instid: 12, ..base };
        assert_eq!(meaning(&f(other)), None);
        // Other statechanges are ignored.
        assert_eq!(meaning(&f(CbtEvent { is_statechange: 5, value: 9, ..base })), None);
    }
}
