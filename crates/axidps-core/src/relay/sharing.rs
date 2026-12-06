//! Who is sharing over the relay, for the live feed's `relay`: our own connection's state and
//! the peers in the current room: every member the relay says is connected, or, from a relay
//! that does not say, the peers heard from.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// A peer heard from less than this long ago is current (`fresh`).
pub const FRESH: Duration = Duration::from_secs(5);
/// A peer not heard from for this long is forgotten.
pub const FORGET: Duration = Duration::from_secs(10 * 60);

/// Our own relay connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Link {
    /// The setting is off: nothing is sent or received.
    #[default]
    Off,
    /// On, but not in a squad or party (or its account is not known yet).
    Idle,
    /// Wanted but not connected: connecting, or retrying after a lost connection.
    Reconnecting,
    Connected,
}

impl Link {
    pub fn as_str(self) -> &'static str {
        match self {
            Link::Off => "off",
            Link::Idle => "idle",
            Link::Reconnecting => "reconnecting",
            Link::Connected => "connected",
        }
    }
}

/// Our link and the peers heard in this room, with a generation that changes with the feed value.
#[derive(Debug, Default)]
pub struct Sharing {
    link: Link,
    room: Option<String>,
    /// Account -> when its last batch arrived.
    heard: BTreeMap<String, Instant>,
    /// Account -> when its last event arrived from the arcdps healing stats server.
    addon: BTreeMap<String, Instant>,
    /// The room's other members as the relay last told them (`None`: it did not).
    members: Option<Vec<String>>,
    /// The peers as last ticked: (account, fresh, via healing stats), by account.
    shown: Vec<(String, bool, bool)>,
    generation: u64,
}

impl Sharing {
    pub fn set_link(&mut self, link: Link) {
        if link != self.link {
            self.link = link;
            self.generation += 1;
        }
    }

    /// A new room is a new group: its peers start unknown.
    pub fn set_room(&mut self, room: Option<&str>) {
        if room == self.room.as_deref() {
            return;
        }
        self.room = room.map(str::to_owned);
        self.heard.clear();
        self.addon.clear();
        if !self.shown.is_empty() {
            self.shown.clear();
            self.generation += 1;
        }
    }

    /// The room's other members as the relay tells them, without our own account; `None` when
    /// it does not (not connected, or a relay from before presence).
    pub fn set_members(&mut self, members: Option<Vec<String>>) {
        self.members = members;
    }

    /// A batch from `account` arrived at `now`.
    pub fn heard(&mut self, account: &str, now: Instant) {
        if let Some(t) = self.heard.get_mut(account) {
            *t = now;
        } else {
            self.heard.insert(account.to_owned(), now);
        }
    }

    /// An event from `account` arrived over the arcdps healing stats server at `now`. It shows
    /// with the peers (unless it is on the relay too), marked as the addon's.
    pub fn heard_addon(&mut self, account: &str, now: Instant) {
        if let Some(t) = self.addon.get_mut(account) {
            *t = now;
        } else {
            self.addon.insert(account.to_owned(), now);
        }
    }

    /// Time moved on to `now`: peers go stale, and long-silent ones are forgotten. Member
    /// changes show from here too.
    pub fn tick(&mut self, now: Instant) {
        self.heard
            .retain(|_, t| now.saturating_duration_since(*t) < FORGET);
        self.addon
            .retain(|_, t| now.saturating_duration_since(*t) < FORGET);
        let recent = |m: &BTreeMap<String, Instant>, a: &str| {
            m.get(a)
                .is_some_and(|t| now.saturating_duration_since(*t) < FRESH)
        };
        let mut shown: Vec<(String, bool, bool)> = match &self.members {
            Some(m) => m.iter().map(|a| (a.clone(), recent(&self.heard, a), false)).collect(),
            None => self
                .heard
                .keys()
                .map(|a| (a.clone(), recent(&self.heard, a), false))
                .collect(),
        };
        for a in self.addon.keys() {
            if !shown.iter().any(|s| s.0 == *a) {
                shown.push((a.clone(), recent(&self.addon, a), true));
            }
        }
        shown.sort();
        shown.dedup();
        if shown != self.shown {
            self.shown = shown;
            self.generation += 1;
        }
    }

    /// Bumped whenever [`Sharing::value`] changes.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// `{"state": "off"|"idle"|"reconnecting"|"connected", "peers": [{"account", "fresh"}]}`,
    /// peers by account, as of the last tick. A peer heard over the arcdps healing stats server
    /// has `"addon": true`.
    pub fn value(&self) -> Value {
        let peers: Vec<Value> = self
            .shown
            .iter()
            .map(|(a, fresh, addon)| {
                let mut p = json!({"account": a, "fresh": fresh});
                if *addon {
                    p["addon"] = json!(true);
                }
                p
            })
            .collect();
        json!({"state": self.link.as_str(), "peers": peers})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_peers_and_marks_the_stale() {
        let t0 = Instant::now();
        let mut s = Sharing::default();
        assert_eq!(s.value(), json!({"state": "off", "peers": []}));
        s.set_link(Link::Connected);
        s.set_room(Some("r1"));
        s.heard(":b.2", t0);
        s.heard(":a.1", t0);
        s.tick(t0);
        assert_eq!(
            s.value(),
            json!({"state": "connected", "peers": [
                {"account": ":a.1", "fresh": true}, {"account": ":b.2", "fresh": true}]})
        );
        s.heard(":a.1", t0 + Duration::from_secs(4));
        s.tick(t0 + Duration::from_secs(6));
        assert_eq!(
            s.value()["peers"],
            json!([{"account": ":a.1", "fresh": true}, {"account": ":b.2", "fresh": false}])
        );
        s.tick(t0 + FORGET + Duration::from_secs(5));
        assert_eq!(s.value()["peers"], json!([]));
    }

    #[test]
    fn generation_follows_the_value() {
        let t0 = Instant::now();
        let mut s = Sharing::default();
        let g = s.generation();
        s.set_link(Link::Off);
        s.tick(t0);
        assert_eq!(s.generation(), g);
        s.set_link(Link::Reconnecting);
        let g1 = s.generation();
        assert_ne!(g1, g);
        s.heard(":a.1", t0);
        s.tick(t0);
        let g2 = s.generation();
        assert_ne!(g2, g1);
        // Heard again while fresh: nothing shown changes.
        s.heard(":a.1", t0 + Duration::from_secs(1));
        s.tick(t0 + Duration::from_secs(2));
        assert_eq!(s.generation(), g2);
        // Going stale is a change.
        s.tick(t0 + Duration::from_secs(7));
        assert_ne!(s.generation(), g2);
    }

    // With the relay's member list, every member shows, heard or not; peers heard but no
    // longer members drop off. Without it (an old relay, or no connection) the heard list stays.
    #[test]
    fn members_list_everyone_connected() {
        let t0 = Instant::now();
        let mut s = Sharing::default();
        s.set_link(Link::Connected);
        s.heard(":a.1", t0);
        s.heard(":z.9", t0);
        s.set_members(Some(vec![":a.1".into(), ":b.2".into()]));
        s.tick(t0 + Duration::from_secs(1));
        assert_eq!(
            s.value()["peers"],
            json!([{"account": ":a.1", "fresh": true}, {"account": ":b.2", "fresh": false}])
        );
        let g = s.generation();
        s.set_members(None);
        s.tick(t0 + Duration::from_secs(1));
        assert_ne!(s.generation(), g);
        assert_eq!(
            s.value()["peers"],
            json!([{"account": ":a.1", "fresh": true}, {"account": ":z.9", "fresh": true}])
        );
    }

    #[test]
    fn healing_stats_peers_show_marked() {
        let t0 = Instant::now();
        let mut s = Sharing::default();
        s.set_link(Link::Connected);
        s.set_members(Some(vec![":a.1".into()]));
        s.heard_addon(":h.5", t0);
        // On the relay too: it shows once, as the relay's.
        s.heard_addon(":a.1", t0);
        s.tick(t0);
        assert_eq!(
            s.value()["peers"],
            json!([{"account": ":a.1", "fresh": false}, {"account": ":h.5", "fresh": true, "addon": true}])
        );
        s.tick(t0 + FRESH);
        assert_eq!(s.value()["peers"][1]["fresh"], json!(false));
        s.set_room(Some("r2"));
        s.tick(t0 + FRESH);
        assert_eq!(s.value()["peers"], json!([{"account": ":a.1", "fresh": false}]));
    }

    #[test]
    fn a_new_room_forgets_its_peers() {
        let t0 = Instant::now();
        let mut s = Sharing::default();
        s.set_room(Some("r1"));
        s.heard(":a.1", t0);
        s.tick(t0);
        s.set_room(Some("r1"));
        assert_eq!(s.value()["peers"].as_array().unwrap().len(), 1);
        let g = s.generation();
        s.set_room(Some("r2"));
        assert_eq!(s.value()["peers"], json!([]));
        assert_ne!(s.generation(), g);
    }
}
