// Scratch (not committed): run a recording through the processor and the live meter; per fight,
// the squad's condition damage (exact and estimated) and the time spent.
use axidps_core::live::LiveStats;
use axidps_core::processor::{FightOutcome, Processor};
use axidps_core::replay::{Player, apply};
use axidps_core::rules::WvwRules;
use std::time::Instant;

fn main() {
    let file = std::env::args().nth(1).unwrap();
    let live_on = std::env::args().nth(2).as_deref() != Some("off");
    let mut rd = Player::new(std::io::BufReader::new(std::fs::File::open(&file).unwrap())).unwrap();
    let mut p = Processor::new(WvwRules::default());
    let mut l = LiveStats::new();
    let start = Instant::now();
    let mut fights = 0;
    while let Ok(Some(s)) = rd.next_step() {
        let o = apply(&mut p, &s);
        if live_on {
            l.after_step(&p, &s, o.as_ref());
        }
        if let Some(FightOutcome::Ended { fight, registry }) = &o {
            fights += 1;
            if !live_on {
                continue;
            }
            let v = l.snapshot(registry, 0);
            let ps = v["players"].as_array().cloned().unwrap_or_default();
            let (mut exact, mut est, mut n_est) = (0u64, 0u64, 0);
            let mut top = Vec::new();
            for q in &ps {
                let c = q["condi"].as_u64().unwrap_or(0);
                let e = q["condi_est"].as_u64().unwrap_or(0);
                exact += c - e;
                est += e;
                if e > 0 {
                    n_est += 1;
                    top.push((
                        e,
                        q["spec"].as_str().unwrap_or("?").to_string(),
                        q["me"].as_bool().unwrap_or(false),
                        c - e,
                    ));
                }
                if q["me"].as_bool().unwrap_or(false) {
                    top.push((
                        0,
                        format!("POV {}", q["spec"].as_str().unwrap_or("?")),
                        true,
                        c,
                    ));
                }
            }
            top.sort_by_key(|b| std::cmp::Reverse(b.0));
            let dur = (fight.end_ms - fight.start_ms) / 1000;
            println!(
                "fight {fights} {dur}s players {} exact {exact} est {est} ({n_est} estimated); top: {:?}",
                ps.len(),
                &top[..top.len().min(4)]
            );
        }
    }
    println!(
        "{fights} fights in {:.1}s (live {})",
        start.elapsed().as_secs_f64(),
        if live_on { "on" } else { "off" }
    );
}
