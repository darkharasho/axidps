// Scratch (not committed): what identity enemy players carry, and motion coverage.
use axidps_core::registry::Registry;
use axidps_core::replay::{Player, Step};
use axidps_protocol::v2::{AgentKind, Event};
use std::collections::BTreeMap;

fn main() {
    let file = std::env::args().nth(1).unwrap();
    let mut p = Player::new(std::io::BufReader::new(std::fs::File::open(&file).unwrap())).unwrap();
    let mut reg = Registry::new();
    let mut motion: BTreeMap<u32, u32> = BTreeMap::new();
    let mut ticked: BTreeMap<u32, u32> = BTreeMap::new();
    let (mut named, mut unnamed, mut seen) = (0, 0, std::collections::BTreeSet::new());
    while let Ok(Some(s)) = p.next_step() {
        if let Step::Push(t, e) | Step::Prime(t, e) = s {
            reg.apply(t, &e);
            match e {
                Event::Motion { id, .. } => *motion.entry(id).or_default() += 1,
                Event::BuffDamage { dst, .. } => {
                    *ticked.entry(dst).or_default() += 1;
                    if let Some(a) = reg.agent(dst)
                        && a.kind == AgentKind::Player
                        && !reg.is_squad(dst)
                        && seen.insert(dst)
                    {
                        if a.character.is_empty() {
                            unnamed += 1
                        } else {
                            named += 1
                        }
                        if seen.len() < 8 {
                            println!(
                                "enemy {dst} char={:?} acc={:?} prof={} elite={} team={:?} species={}",
                                a.character, a.account, a.prof, a.elite, a.team, a.species
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let with_motion = ticked.keys().filter(|k| motion.contains_key(k)).count();
    println!(
        "ticked targets {} with motion {} enemy players named {} unnamed {}",
        ticked.len(),
        with_motion,
        named,
        unnamed
    );
}
