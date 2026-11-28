// Scratch (not committed): per player account, Combat events and local Heal events by id.
use axidps_core::registry::Registry;
use axidps_core::replay::{Player, Step};
use axidps_protocol::v2::Event;
use std::collections::BTreeMap;

fn main() {
    let file = std::env::args().nth(1).unwrap();
    let mut p = Player::new(std::io::BufReader::new(std::fs::File::open(&file).unwrap())).unwrap();
    let mut reg = Registry::new();
    let mut combat: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
    let mut heals: BTreeMap<u32, u32> = BTreeMap::new();
    while let Ok(Some(s)) = p.next_step() {
        if let Step::Push(t, e) | Step::Prime(t, e) = s {
            match e {
                Event::Combat { id, in_combat } => {
                    let c = combat.entry(id).or_default();
                    if in_combat { c.0 += 1 } else { c.1 += 1 }
                }
                Event::Heal { src, .. } => *heals.entry(src).or_default() += 1,
                _ => {}
            }
            reg.apply(t, &e);
        }
    }
    let pov = reg.pov();
    let mut by_acc: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let ids: std::collections::BTreeSet<u32> = combat.keys().chain(heals.keys()).copied().collect();
    for id in ids {
        let Some(a) = reg.agent(id) else { continue };
        if a.account.is_empty() {
            continue;
        }
        let c = combat.get(&id).copied().unwrap_or_default();
        by_acc.entry(a.account.clone()).or_default().push(format!(
            "id {id}{} enter {} exit {} heals-from {}",
            if pov == Some(id) { " (pov)" } else { "" },
            c.0,
            c.1,
            heals.get(&id).copied().unwrap_or(0)
        ));
    }
    for (acc, v) in by_acc {
        println!("{acc}: {}", v.join("; "));
    }
}
