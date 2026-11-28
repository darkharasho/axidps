// Scratch (not committed): the room of the last GroupKey in a recording; listen there and report
// who sends heals.
use axidps_core::relay::DEFAULT_RELAY_URL as URL;
use axidps_core::relay::client::{Cmd, Relay};
use axidps_core::relay::wire::room_id;
use axidps_core::replay::{Player, Step};
use axidps_protocol::v2::Event;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let file = args.next().expect("recording");
    let secs: u64 = args.next().map_or(60, |s| s.parse().unwrap());
    let mut p = Player::new(std::io::BufReader::new(std::fs::File::open(&file).unwrap())).unwrap();
    let mut keys = Vec::new();
    while let Ok(Some(s)) = p.next_step() {
        if let Step::Push(_, Event::GroupKey { key }) | Step::Prime(_, Event::GroupKey { key }) = s
            && keys.last() != Some(&key)
        {
            keys.push(key);
        }
    }
    for k in &keys {
        println!(
            "group key -> room {}",
            room_id(*k).map_or("none".into(), |r| r[..8].to_string())
        );
    }
    let Some(room) = keys.last().and_then(|k| room_id(*k)) else {
        println!("no room");
        return;
    };
    let r = Relay::start(URL.into());
    r.send(Cmd::Account(":axidps-probe.0000".into()));
    r.send(Cmd::Room(Some(room.clone())));
    r.send(Cmd::Active(true));
    let mut seen: BTreeMap<String, (u32, u64)> = BTreeMap::new();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(secs) {
        for b in r.try_recv() {
            if !b.combat.is_empty() {
                println!("  {} combat {:?}", b.from, b.combat);
            }
            let heals = b.heals;
            let e = seen.entry(b.from).or_default();
            e.0 += heals.len() as u32;
            e.1 += heals
                .iter()
                .map(|h| u64::from(h.heal) + u64::from(h.barrier))
                .sum::<u64>();
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("listened {secs}s in room {}:", &room[..8]);
    for (a, (n, sum)) in &seen {
        println!("  {a}: {n} heals, {sum} total");
    }
    if seen.is_empty() {
        println!("  nobody sent anything");
    }
}
