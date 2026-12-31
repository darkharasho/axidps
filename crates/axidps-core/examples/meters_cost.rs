//! What the extra meters cost: play a recording through core's fight tracker and live meter with 0,
//! 1 or 2 extra meters, and print the time and peak memory. The hash covers every main fight
//! outcome and its end rows, so it is the same whatever the number of meters.
//!
//! `cargo run --release --example meters_cost -- <file.axrec> <0|1|2>`

use axidps_core::live::{Counting, LiveStats};
use axidps_core::meters::{Meters, Want};
use axidps_core::processor::{FightOutcome, Processor};
use axidps_core::replay::{Player, apply};
use axidps_core::rules::WvwRules;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: u8 = args[2].parse().expect("0, 1 or 2");
    let file = std::fs::File::open(&args[1]).expect("a recording");
    let mut player = Player::new(std::io::BufReader::new(file)).expect("a recording");
    // Siege counted, guards not: both extra meters differ from it, and every run has the same one.
    let global = Counting {
        wvw_gadgets: true,
        wvw_npcs: false,
    };
    let (mut p, mut stats) = (Processor::new(WvwRules::default()), LiveStats::new());
    p.set_counting(global);
    stats.set_counting(global);
    let mut meters = Meters::new();
    meters.set_want(Want {
        players: n > 1,
        all: n > 0,
    });
    let (mut steps, mut fights, mut ran) = (0u64, 0u32, 0u64);
    let mut hash = DefaultHasher::new();
    let start = Instant::now();
    while let Ok(Some(s)) = player.next_step() {
        steps += 1;
        let o = apply(&mut p, &s);
        stats.after_step(&p, &s, o.as_ref());
        stats.take_frozen();
        meters.after_step(&s);
        meters.sync(global, &p, &stats);
        if let Some(o) = o {
            fights += 1;
            match &o {
                FightOutcome::Ended { fight, .. } => {
                    (fight.start_ms, fight.end_ms, fight.events.len()).hash(&mut hash)
                }
                FightOutcome::Discarded { duration_ms, .. } => duration_ms.hash(&mut hash),
            }
            stats.snapshot(p.registry(), 0)["players"].to_string().hash(&mut hash);
            ran += u64::from(meters.value().is_some());
        }
    }
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let peak = status.lines().find(|l| l.starts_with("VmHWM")).unwrap_or("VmHWM: ?");
    println!(
        "{n} meters: {steps} steps, {fights} fights ({ran} with a meter up), {:.2} s, {peak}, hash {:x}",
        start.elapsed().as_secs_f64(),
        hash.finish()
    );
}
