//! Recording and replay of everything the ring delivers to the processor.
//!
//! The live loop turns each ring read into [`Step`]s and applies them with [`apply`]. With
//! `--record` the same steps are written to a file; `--replay` reads them back and applies them
//! to a fresh processor, so a play session can be re-run offline with exactly the inputs (and
//! clock ticks) the live run saw.
//!
//! File: the 8-byte [`MAGIC`], then steps. Each step is a tag byte and a fixed body, all
//! little-endian. Events are stored in the ring's own encoding (kind + 40-byte payload).

use std::io::{self, Read, Write};

use axidps_protocol::v2::{Event, PAYLOAD_SIZE};

use crate::processor::{FightOutcome, Processor};

pub const MAGIC: &[u8; 8] = b"AXREC001";

const T_HEADER: u8 = 1;
const T_DROPPED: u8 = 2;
const T_PRIME: u8 = 3;
const T_PUSH: u8 = 4;
const T_TICK: u8 = 5;
const T_FLUSH: u8 = 6;

/// One input to the processor, in the order the live loop gave it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Header {
        group_state: [u8; 16],
        dll_version: u32,
    },
    Dropped(u64),
    Prime(u64, Event),
    Push(u64, Event),
    Tick(u64),
    /// The producer left (or core is stopping): finish the fight in progress.
    Flush,
}

/// Apply one step to the processor.
pub fn apply(p: &mut Processor, step: &Step) -> Option<FightOutcome> {
    match *step {
        Step::Header {
            group_state,
            dll_version,
        } => {
            p.set_header_status(group_state, dll_version);
            None
        }
        Step::Dropped(n) => {
            p.note_dropped(n);
            None
        }
        Step::Prime(t, ev) => {
            p.prime(t, &ev);
            None
        }
        Step::Push(t, ev) => p.push(t, &ev),
        Step::Tick(t) => p.tick(t),
        Step::Flush => p.flush(),
    }
}

/// Writes steps to a recording.
pub struct Recorder<W: Write> {
    w: W,
}

impl<W: Write> Recorder<W> {
    pub fn new(mut w: W) -> io::Result<Self> {
        w.write_all(MAGIC)?;
        Ok(Recorder { w })
    }

    pub fn write(&mut self, step: &Step) -> io::Result<()> {
        let w = &mut self.w;
        match *step {
            Step::Header {
                group_state,
                dll_version,
            } => {
                w.write_all(&[T_HEADER])?;
                w.write_all(&group_state)?;
                w.write_all(&dll_version.to_le_bytes())
            }
            Step::Dropped(n) => {
                w.write_all(&[T_DROPPED])?;
                w.write_all(&n.to_le_bytes())
            }
            Step::Prime(t, ev) | Step::Push(t, ev) => {
                let tag = if matches!(step, Step::Prime(..)) {
                    T_PRIME
                } else {
                    T_PUSH
                };
                let (kind, payload) = ev.encode();
                w.write_all(&[tag])?;
                w.write_all(&t.to_le_bytes())?;
                w.write_all(&kind.to_le_bytes())?;
                w.write_all(&payload)
            }
            Step::Tick(t) => {
                w.write_all(&[T_TICK])?;
                w.write_all(&t.to_le_bytes())
            }
            Step::Flush => w.write_all(&[T_FLUSH]),
        }
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.w.flush()
    }
}

/// Reads steps back from a recording.
pub struct Player<R: Read> {
    r: R,
}

fn read_n<const N: usize>(r: &mut impl Read) -> io::Result<[u8; N]> {
    let mut b = [0u8; N];
    r.read_exact(&mut b)?;
    Ok(b)
}

fn bad(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

impl<R: Read> Player<R> {
    pub fn new(mut r: R) -> io::Result<Self> {
        if &read_n::<8>(&mut r)? != MAGIC {
            return Err(bad("not an axidps recording".into()));
        }
        Ok(Player { r })
    }

    /// The next step; `Ok(None)` at the end. A step cut off at the end (core was killed mid
    /// write) also ends the recording.
    pub fn next_step(&mut self) -> io::Result<Option<Step>> {
        let mut tag = [0u8; 1];
        if self.r.read(&mut tag)? == 0 {
            return Ok(None);
        }
        let step = (|| -> io::Result<Step> {
            let r = &mut self.r;
            Ok(match tag[0] {
                T_HEADER => Step::Header {
                    group_state: read_n::<16>(r)?,
                    dll_version: u32::from_le_bytes(read_n(r)?),
                },
                T_DROPPED => Step::Dropped(u64::from_le_bytes(read_n(r)?)),
                T_PRIME | T_PUSH => {
                    let t = u64::from_le_bytes(read_n(r)?);
                    let kind = u16::from_le_bytes(read_n(r)?);
                    let payload = read_n::<PAYLOAD_SIZE>(r)?;
                    let ev = Event::decode(kind, &payload)
                        .ok_or_else(|| bad(format!("event kind {kind} does not decode")))?;
                    if tag[0] == T_PRIME {
                        Step::Prime(t, ev)
                    } else {
                        Step::Push(t, ev)
                    }
                }
                T_TICK => Step::Tick(u64::from_le_bytes(read_n(r)?)),
                T_FLUSH => Step::Flush,
                t => return Err(bad(format!("unknown step tag {t}"))),
            })
        })();
        match step {
            Ok(s) => Ok(Some(s)),
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assemble::build_log;
    use crate::registry::tests::{add, name_events};
    use crate::rules::WvwRules;
    use axidps_evtc::encode;
    use axidps_protocol::v2::NameField;

    /// A short session: six squad players fight, one is dropped, the clock runs out.
    fn session() -> Vec<Step> {
        let mut s = vec![Step::Header {
            group_state: [1; 16],
            dll_version: 7,
        }];
        for id in 1..=6 {
            s.push(Step::Prime(0, add(id, 1)));
            for e in name_events(id, NameField::Character, &format!("Char {id}")) {
                s.push(Step::Push(0, e));
            }
            for e in name_events(id, NameField::Account, &format!(":Alpha.{id:04}")) {
                s.push(Step::Push(0, e));
            }
        }
        s.push(Step::Push(
            1000,
            Event::Combat {
                id: 1,
                in_combat: true,
            },
        ));
        s.push(Step::Dropped(3));
        for t in 0..40u64 {
            s.push(Step::Push(
                1000 + t * 500,
                Event::Strike {
                    src: 1,
                    dst: 2,
                    skill: 5,
                    value: -100,
                    overstack: 0,
                    result: 0,
                },
            ));
            s.push(Step::Tick(1000 + t * 500 + 20));
        }
        s.push(Step::Tick(60_000));
        s.push(Step::Flush);
        s
    }

    /// Run steps through a processor; the encoded logs it writes.
    fn run(steps: impl IntoIterator<Item = Step>) -> Vec<Vec<u8>> {
        let mut p = Processor::new(WvwRules::default());
        let mut logs = Vec::new();
        for s in steps {
            if let Some(FightOutcome::Ended { mut fight, registry }) = apply(&mut p, &s) {
                // The id is random per fight; the runs are compared event for event.
                fight.fight_id = [0; 16];
                logs.push(encode(&build_log(&fight, &registry)));
            }
        }
        logs
    }

    fn record(steps: &[Step]) -> Vec<u8> {
        let mut r = Recorder::new(Vec::new()).unwrap();
        for s in steps {
            r.write(s).unwrap();
        }
        r.w
    }

    fn play(bytes: &[u8]) -> Vec<Step> {
        let mut p = Player::new(bytes).unwrap();
        let mut out = Vec::new();
        while let Some(s) = p.next_step().unwrap() {
            out.push(s);
        }
        out
    }

    #[test]
    fn every_step_round_trips() {
        let steps = session();
        assert_eq!(play(&record(&steps)), steps);
    }

    #[test]
    fn replay_writes_the_same_logs_as_the_live_run() {
        let steps = session();
        let live = run(steps.iter().copied());
        assert_eq!(live.len(), 1, "the session should produce one fight");
        assert_eq!(run(play(&record(&steps))), live);
    }

    #[test]
    fn a_cut_off_last_step_ends_the_recording() {
        let steps = session();
        let mut bytes = record(&steps);
        bytes.truncate(bytes.len() - 1 - 9); // drop Flush and half of the last Tick
        bytes.extend_from_slice(&[T_TICK, 1, 2, 3]);
        assert_eq!(play(&bytes), steps[..steps.len() - 2]);
    }

    #[test]
    fn rejects_a_file_that_is_not_a_recording() {
        assert!(Player::new(&b"EVTC2026"[..]).is_err());
    }

    #[test]
    fn unknown_tag_is_an_error() {
        let mut bytes = MAGIC.to_vec();
        bytes.push(99);
        assert!(Player::new(&bytes[..]).unwrap().next_step().is_err());
    }

    /// What keeping each fight's raw inputs would cost, from a real recording
    /// (`AXIDPS_REC=<file.axrec>`): per fight, its steps, their size raw and gzipped, the
    /// `.zevtc` and `.axilog` beside them, and how long replaying them through the meter takes.
    #[test]
    #[ignore]
    fn raw_event_cost() {
        use std::io::Write;
        use std::time::{Duration, Instant};
        let path = std::env::var("AXIDPS_REC").expect("AXIDPS_REC");
        let f = std::fs::File::open(&path).unwrap();
        let mut player = Player::new(io::BufReader::with_capacity(1 << 20, f)).unwrap();
        let mut p = Processor::new(WvwRules::default());
        let mut l = crate::live::LiveStats::new();
        let mut cur: Option<(Recorder<Vec<u8>>, u64, Duration)> = None;
        println!("fight_s players steps raw_MB gz_MB zevtc_MB axilog_KB gzip_ms replay_ms");
        let mut tot = [0f64; 6];
        while let Some(step) = player.next_step().unwrap() {
            let at = Instant::now();
            let o = apply(&mut p, &step);
            l.after_step(&p, &step, o.as_ref());
            let dt = at.elapsed();
            if p.recording() || o.is_some() {
                let c = cur.get_or_insert_with(|| {
                    (Recorder::new(Vec::new()).unwrap(), 0, Duration::ZERO)
                });
                c.0.write(&step).unwrap();
                c.1 += 1;
                c.2 += dt;
            }
            match &o {
                Some(FightOutcome::Ended { fight, registry }) => {
                    let (mut rec, steps, replay) = cur.take().unwrap();
                    rec.flush().unwrap();
                    let raw = rec.w;
                    let at = Instant::now();
                    let mut gz = flate2::write::GzEncoder::new(
                        Vec::new(),
                        flate2::Compression::default(),
                    );
                    gz.write_all(&raw).unwrap();
                    let gz = gz.finish().unwrap();
                    let gzip_ms = at.elapsed().as_secs_f64() * 1000.0;
                    let zevtc = axidps_evtc::zevtc("x", &encode(&build_log(fight, registry)));
                    let frozen = l.take_frozen();
                    let axilog = frozen.as_ref().map_or(0, |v| {
                        let t = std::env::temp_dir()
                            .join(format!("axidps-cost-{}.axilog", std::process::id()));
                        crate::log_view::write_axilog(&t, v).unwrap();
                        let n = std::fs::metadata(&t).unwrap().len();
                        std::fs::remove_file(&t).unwrap();
                        n
                    });
                    let players = frozen.as_ref().map_or(0, |v| v.rows.len());
                    let secs = fight.end_ms.saturating_sub(fight.start_ms) as f64 / 1000.0;
                    let mb = |n: usize| n as f64 / 1e6;
                    let replay_ms = replay.as_secs_f64() * 1000.0;
                    println!(
                        "{secs:7.0} {players:7} {steps:8} {:7.1} {:6.2} {:8.2} {:9} {gzip_ms:7.0} {replay_ms:9.0}",
                        mb(raw.len()),
                        mb(gz.len()),
                        mb(zevtc.len()),
                        axilog / 1024
                    );
                    for (t, v) in tot.iter_mut().zip([
                        secs,
                        mb(raw.len()),
                        mb(gz.len()),
                        mb(zevtc.len()),
                        axilog as f64 / 1e6,
                        replay_ms,
                    ]) {
                        *t += v;
                    }
                }
                Some(FightOutcome::Discarded { .. }) => cur = None,
                None => {}
            }
        }
        println!(
            "total: {:.0} min of fights, raw {:.0} MB, gz {:.1} MB, zevtc {:.1} MB, axilog {:.1} MB, replay {:.1} s",
            tot[0] / 60.0,
            tot[1],
            tot[2],
            tot[3],
            tot[4],
            tot[5] / 1000.0
        );
    }
}
