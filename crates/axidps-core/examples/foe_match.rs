// Scratch (not committed): can a peer's tick name an enemy player by (prof, elite, team, position)?
// For each POV tick on an enemy player, resolve its (prof, elite, team, position at tick) against
// positions `delay` ms later and count right / wrong / none.
use axidps_core::registry::Registry;
use axidps_core::replay::{Player, Step};
use axidps_protocol::v2::{AgentKind, Event, MotionKind};
use std::collections::{BTreeMap, VecDeque};

fn f(x: u32) -> f32 {
    f32::from_bits(x)
}

fn main() {
    let file = std::env::args().nth(1).unwrap();
    let delay: u64 = std::env::args().nth(2).map_or(1000, |s| s.parse().unwrap());
    let radius: f32 = std::env::args()
        .nth(3)
        .map_or(600.0, |s| s.parse().unwrap());
    let mut p = Player::new(std::io::BufReader::new(std::fs::File::open(&file).unwrap())).unwrap();
    let mut reg = Registry::new();
    let mut pos: BTreeMap<u32, [f32; 3]> = BTreeMap::new();
    // (resolve at, true id, prof, elite, team, xyz)
    let mut q: VecDeque<(u64, u32, u32, u32, u32, [f32; 3])> = VecDeque::new();
    let (mut right, mut wrong, mut none, mut nopos, mut amb) = (0u32, 0u32, 0u32, 0u32, 0u32);
    let mut dists = Vec::new();
    while let Ok(Some(s)) = p.next_step() {
        let (Step::Push(t, e) | Step::Prime(t, e)) = s else {
            continue;
        };
        while q.front().is_some_and(|x| x.0 <= t) {
            let (_, want, prof, elite, team, xyz) = q.pop_front().unwrap();
            let mut best: Option<(f32, u32)> = None;
            let mut near = 0;
            for a in reg.live_agents() {
                if a.kind != AgentKind::Player
                    || !a.account.is_empty()
                    || a.prof != prof
                    || a.elite != elite
                    || a.team != Some(team)
                {
                    continue;
                }
                let Some(p) = pos.get(&a.id) else { continue };
                let d =
                    ((p[0] - xyz[0]).powi(2) + (p[1] - xyz[1]).powi(2) + (p[2] - xyz[2]).powi(2))
                        .sqrt();
                if d <= radius {
                    near += 1;
                }
                if d <= radius && best.is_none_or(|b| d < b.0) {
                    best = Some((d, a.id));
                }
            }
            if near > 1 {
                amb += 1;
            }
            match best {
                Some((d, id)) if id == want => {
                    right += 1;
                    dists.push(d)
                }
                Some(_) => wrong += 1,
                None => none += 1,
            }
        }
        reg.apply(t, &e);
        match e {
            Event::Motion {
                id,
                kind: MotionKind::Position,
                xyz,
            } => {
                pos.insert(id, [f(xyz[0]), f(xyz[1]), f(xyz[2])]);
            }
            Event::AgentRemove { id } => {
                pos.remove(&id);
            }
            Event::BuffDamage { dst, value, .. } if value > 0 => {
                let Some(a) = reg.agent(dst) else { continue };
                if a.kind != AgentKind::Player || !a.account.is_empty() || reg.is_squad(dst) {
                    continue;
                }
                let Some(xyz) = pos.get(&dst).copied() else {
                    nopos += 1;
                    continue;
                };
                q.push_back((t + delay, dst, a.prof, a.elite, a.team.unwrap_or(0), xyz));
            }
            _ => {}
        }
    }
    dists.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pct = |q: f64| {
        dists
            .get(((dists.len() as f64) * q) as usize)
            .copied()
            .unwrap_or(0.0)
    };
    println!(
        "delay {delay} radius {radius}: right {right} wrong {wrong} none {none} nopos {nopos} ambiguous {amb}; dist p50 {:.0} p90 {:.0} p99 {:.0}",
        pct(0.5),
        pct(0.9),
        pct(0.99)
    );
}
