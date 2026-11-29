//! Relay wire format (version 1) and room id.
//!
//! Messages are JSON text the server relays with `from` set to the sender's bound account:
//! hello `{"v":1,"hello":{"account":..,"client":..,"token":null|".."}}`, batch
//! `{"v":1,"from":..,"heals":[[t_unix_ms, src, dst, skill, heal, barrier, flags], ..],
//! "combat":[[t_unix_ms, in_combat 0|1], ..]}` (`combat` optional: the sender's own enter and
//! exit combat, which peers need to count its heals the way the healing addon does; the server
//! relays any message with `heals`, and older clients ignore `combat`).
//! Flags: bit0 buff, bit1 downed. Endpoints: player `"acc"`, minion `["owner", species]`,
//! other `[null, species]`, and (condition targets only) an unnamed enemy player
//! `[prof, elite, team, x, y, z]`: its position in whole game units when the tick landed.
//!
//! Instance ids: `"heal_ids":[[src, dst], ..]` (and `"condi_ids"` for `condi`), one pair per
//! entry in order, are the game's instance ids of the two endpoints (0: not known). Every
//! client on the same map instance shares them, so they tell apart agents the description
//! cannot (two of one species, enemy players of one build); a receiver uses one only when its
//! agent fits the description. Sent only when some id is known; older clients ignore them.
//!
//! A batch may also carry `"condi":[[t_unix_ms, src, dst, buff, damage, barrier], ..]`: the
//! sender's own condition ticks (its or its minions'), the game's exact amounts (`damage`
//! includes `barrier`). Older clients ignore it.
//!
//! Accounts are bound per room on first use. The server answers the first hello for an account
//! with `{"v":1,"welcome":{"token":".."}}`; later hellos for that account in that room must
//! carry the token. A refused hello gets `{"v":1,"error":{"code":"account_bound",..}}` and the
//! socket closes; a socket another hello with the token took over gets code `replaced`. Older
//! clients send no `token` key and ignore both messages.
//!
//! Presence: after an accepted hello the server sends `{"v":1,"members":[..]}` (the other
//! accounts bound in the room), then `{"v":1,"join":".."}` and `{"v":1,"leave":".."}` as they
//! change. Relays from before it send none.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use axidps_protocol::v2::AgentKind;

use crate::registry::Registry;

/// Wire format version.
pub const VERSION: u64 = 1;

/// The room for a squad/party group key: lowercase hex SHA-256 of `axidps-room-v1:` + key.
/// `None` for an all-zero key (no group).
pub fn room_id(key: [u8; 16]) -> Option<String> {
    if key == [0u8; 16] {
        return None;
    }
    let mut h = Sha256::new();
    h.update(b"axidps-room-v1:");
    h.update(key);
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    Player(String),
    Minion {
        owner: String,
        species: u32,
    },
    Other {
        species: u32,
    },
    /// An enemy player, who has no name: matched by build, team and where it was.
    Foe {
        prof: u32,
        elite: u32,
        team: u32,
        xyz: [i32; 3],
    },
}

impl Endpoint {
    fn to_json(&self) -> Value {
        match self {
            Endpoint::Player(a) => json!(a),
            Endpoint::Minion { owner, species } => json!([owner, species]),
            Endpoint::Other { species } => json!([null, species]),
            Endpoint::Foe {
                prof,
                elite,
                team,
                xyz,
            } => json!([prof, elite, team, xyz[0], xyz[1], xyz[2]]),
        }
    }

    fn from_json(v: &Value) -> Option<Self> {
        match v {
            Value::String(a) => Some(Endpoint::Player(a.clone())),
            Value::Array(p) if p.len() == 2 => {
                let species = u32::try_from(p[1].as_u64()?).ok()?;
                match &p[0] {
                    Value::Null => Some(Endpoint::Other { species }),
                    Value::String(o) => Some(Endpoint::Minion {
                        owner: o.clone(),
                        species,
                    }),
                    _ => None,
                }
            }
            Value::Array(p) if p.len() == 6 => {
                let n = |i: usize| u32::try_from(p[i].as_u64()?).ok();
                let c = |i: usize| i32::try_from(p[i].as_i64()?).ok();
                Some(Endpoint::Foe {
                    prof: n(0)?,
                    elite: n(1)?,
                    team: n(2)?,
                    xyz: [c(3)?, c(4)?, c(5)?],
                })
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireHeal {
    pub t_unix_ms: u64,
    pub src: Endpoint,
    pub dst: Endpoint,
    pub skill: u32,
    pub heal: u32,
    pub barrier: u32,
    pub buff: bool,
    pub downed: bool,
    /// The game's instance ids of `src` and `dst` (0: not known), the same for every client on
    /// the map instance: exact where the description alone is ambiguous (see `agent_by_id`).
    pub ids: [u32; 2],
}

impl WireHeal {
    pub(crate) fn to_json(&self) -> Value {
        let flags = u32::from(self.buff) | (u32::from(self.downed) << 1);
        json!([
            self.t_unix_ms,
            self.src.to_json(),
            self.dst.to_json(),
            self.skill,
            self.heal,
            self.barrier,
            flags
        ])
    }

    fn from_json(v: &Value) -> Option<Self> {
        let a = v.as_array()?;
        if a.len() != 7 {
            return None;
        }
        let n = |i: usize| u32::try_from(a[i].as_u64()?).ok();
        let flags = n(6)?;
        Some(Self {
            t_unix_ms: a[0].as_u64()?,
            src: Endpoint::from_json(&a[1])?,
            dst: Endpoint::from_json(&a[2])?,
            skill: n(3)?,
            heal: n(4)?,
            barrier: n(5)?,
            buff: flags & 1 != 0,
            downed: flags & 2 != 0,
            ids: [0, 0],
        })
    }
}

/// A condition tick the sender (or its minion, `src`) dealt to `dst`: `damage` is health plus
/// barrier damage, `barrier` the barrier part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireCondi {
    pub t_unix_ms: u64,
    pub src: Endpoint,
    pub dst: Endpoint,
    pub buff: u32,
    pub damage: u32,
    pub barrier: u32,
    /// As in [`WireHeal::ids`].
    pub ids: [u32; 2],
}

impl WireCondi {
    pub(crate) fn to_json(&self) -> Value {
        json!([
            self.t_unix_ms,
            self.src.to_json(),
            self.dst.to_json(),
            self.buff,
            self.damage,
            self.barrier
        ])
    }

    fn from_json(v: &Value) -> Option<Self> {
        let a = v.as_array()?;
        if a.len() != 6 {
            return None;
        }
        let n = |i: usize| u32::try_from(a[i].as_u64()?).ok();
        Some(Self {
            t_unix_ms: a[0].as_u64()?,
            src: Endpoint::from_json(&a[1])?,
            dst: Endpoint::from_json(&a[2])?,
            buff: n(3)?,
            damage: n(4)?,
            barrier: n(5)?,
            ids: [0, 0],
        })
    }
}

/// The sender entered (`in_combat`) or left combat at `t_unix_ms`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WireCombat {
    pub t_unix_ms: u64,
    pub in_combat: bool,
}

impl WireCombat {
    fn to_json(self) -> Value {
        json!([self.t_unix_ms, u8::from(self.in_combat)])
    }

    fn from_json(v: &Value) -> Option<Self> {
        let a = v.as_array()?;
        if a.len() != 2 {
            return None;
        }
        Some(Self {
            t_unix_ms: a[0].as_u64()?,
            in_combat: match a[1].as_u64()? {
                0 => false,
                1 => true,
                _ => return None,
            },
        })
    }
}

/// One peer message: who sent it, its heals, condition ticks and its own combat changes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Batch {
    pub from: String,
    pub heals: Vec<WireHeal>,
    pub condi: Vec<WireCondi>,
    pub combat: Vec<WireCombat>,
}

/// The hello: `token` is the one the server gave this account in this room, `None` on first
/// use (sent as `null`, which also tells the server this client keeps tokens).
pub fn hello(account: &str, client: &str, token: Option<&str>) -> String {
    json!({"v": VERSION, "hello": {"account": account, "client": client, "token": token}})
        .to_string()
}

/// Keepalive: the relay answers [`PING`] with [`PONG`] (relays before it do not answer).
pub const PING: &str = r#"{"v":1,"ping":1}"#;
pub const PONG: &str = r#"{"v":1,"pong":1}"#;

/// A message from the server itself (not relayed from a peer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerMsg {
    /// The hello was accepted; present `token` in this room's later hellos.
    Welcome {
        token: String,
    },
    /// The hello was refused (`account_bound`) or the socket was taken over (`replaced`).
    Error {
        code: String,
        message: String,
    },
    /// The other accounts in the room when we joined.
    Members(Vec<String>),
    /// An account joined the room, or left it.
    Join(String),
    Leave(String),
}

/// The server's tokens are 64 lowercase hex digits.
fn token_ok(t: &str) -> bool {
    t.len() == 64 && t.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A welcome, error or presence message. `None` for anything else, including a token of the
/// wrong shape.
pub fn parse_server(text: &str) -> Option<ServerMsg> {
    let v: Value = serde_json::from_str(text).ok()?;
    if v.get("v")?.as_u64()? != VERSION {
        return None;
    }
    if let Some(w) = v.get("welcome") {
        let token = w.get("token")?.as_str()?;
        return token_ok(token).then(|| ServerMsg::Welcome {
            token: token.to_string(),
        });
    }
    if let Some(m) = v.get("members") {
        let list = m.as_array()?.iter().map(|a| a.as_str().map(str::to_string));
        return list.collect::<Option<Vec<_>>>().map(ServerMsg::Members);
    }
    if let Some(a) = v.get("join") {
        return Some(ServerMsg::Join(a.as_str()?.to_string()));
    }
    if let Some(a) = v.get("leave") {
        return Some(ServerMsg::Leave(a.as_str()?.to_string()));
    }
    let e = v.get("error")?;
    let text = |k: &str| e.get(k).and_then(Value::as_str).map(str::to_string);
    Some(ServerMsg::Error {
        code: text("code")?,
        message: text("message").unwrap_or_default(),
    })
}

pub fn batch(from: &str, heals: &[WireHeal], condi: &[WireCondi], combat: &[WireCombat]) -> String {
    let ids = |ids: Vec<[u32; 2]>| {
        ids.iter()
            .any(|p| *p != [0, 0])
            .then(|| json!(ids))
    };
    let mut v = json!({
        "v": VERSION,
        "from": from,
        "heals": heals.iter().map(WireHeal::to_json).collect::<Vec<_>>(),
    });
    if let Some(i) = ids(heals.iter().map(|h| h.ids).collect()) {
        v["heal_ids"] = i;
    }
    if !condi.is_empty() {
        v["condi"] = Value::Array(condi.iter().map(WireCondi::to_json).collect());
        if let Some(i) = ids(condi.iter().map(|c| c.ids).collect()) {
            v["condi_ids"] = i;
        }
    }
    if !combat.is_empty() {
        v["combat"] = Value::Array(combat.iter().map(|c| c.to_json()).collect());
    }
    v.to_string()
}

/// A batch's sender, heals, condition ticks and combat changes. `None` for another version, a hello, or
/// malformed text; malformed single entries are skipped.
pub fn parse(text: &str) -> Option<Batch> {
    let v: Value = serde_json::from_str(text).ok()?;
    if v.get("v")?.as_u64()? != VERSION {
        return None;
    }
    let from = v.get("from")?.as_str()?.to_string();
    // The i-th entry's instance ids: `[0, 0]` when absent or malformed.
    let ids_of = |key: &str, i: usize| -> [u32; 2] {
        let n = |x: &Value| x.as_u64().and_then(|n| u32::try_from(n).ok());
        v.get(key)
            .and_then(|a| a.get(i))
            .and_then(|p| Some([n(p.get(0)?)?, n(p.get(1)?)?]))
            .unwrap_or([0, 0])
    };
    let heals = v
        .get("heals")?
        .as_array()?
        .iter()
        .enumerate()
        .filter_map(|(i, h)| {
            Some(WireHeal {
                ids: ids_of("heal_ids", i),
                ..WireHeal::from_json(h)?
            })
        })
        .collect();
    let condi = v
        .get("condi")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .enumerate()
                .filter_map(|(i, c)| {
                    Some(WireCondi {
                        ids: ids_of("condi_ids", i),
                        ..WireCondi::from_json(c)?
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let combat = v
        .get("combat")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(WireCombat::from_json).collect())
        .unwrap_or_default();
    Some(Batch {
        from,
        heals,
        condi,
        combat,
    })
}

fn is_player(reg: &Registry, id: u32) -> Option<&str> {
    reg.agent(id)
        .map(|a| a.account.as_str())
        .filter(|a| !a.is_empty())
}

/// How the other clients name agent `id`; `None` for an unknown id.
pub fn endpoint_of(reg: &Registry, id: u32) -> Option<Endpoint> {
    let a = reg.agent(id)?;
    if !a.account.is_empty() {
        return Some(Endpoint::Player(a.account.clone()));
    }
    if let Some(owner) = a.master.and_then(|m| is_player(reg, m)) {
        return Some(Endpoint::Minion {
            owner: owner.to_string(),
            species: a.species,
        });
    }
    Some(Endpoint::Other { species: a.species })
}

/// The local agent id an endpoint names, if it resolves. A [`Endpoint::Foe`] needs positions:
/// see `link::Positions::foe`.
/// The local agent a peer's instance id `id` names, if it is live here and fits the
/// description `e` (so a peer on another map instance, where ids name other agents, is never
/// believed). `None` for 0 or a misfit: then [`agent_of`] decides.
pub fn agent_by_id(reg: &Registry, e: &Endpoint, id: u32) -> Option<u32> {
    if id == 0 || !reg.is_live(id) {
        return None;
    }
    let a = reg.agent(id)?;
    let fits = match e {
        Endpoint::Player(acc) => !a.account.is_empty() && a.account == *acc,
        Endpoint::Minion { owner, species } => {
            a.species == *species
                && a.master.and_then(|m| is_player(reg, m)) == Some(owner.as_str())
        }
        Endpoint::Other { species } => a.account.is_empty() && a.species == *species,
        Endpoint::Foe {
            prof, elite, team, ..
        } => {
            a.kind == AgentKind::Player
                && a.account.is_empty()
                && a.prof == *prof
                && a.elite == *elite
                && a.team == Some(*team)
        }
    };
    fits.then_some(id)
}

/// The local agent for `e`: by its instance id when that fits ([`agent_by_id`]), else by the
/// description ([`agent_of`]).
pub fn resolve(reg: &Registry, e: &Endpoint, id: u32) -> Option<u32> {
    agent_by_id(reg, e, id).or_else(|| agent_of(reg, e))
}

pub fn agent_of(reg: &Registry, e: &Endpoint) -> Option<u32> {
    let player = |acc: &str| {
        reg.live_agents()
            .find(|a| !a.account.is_empty() && a.account == acc)
            .map(|a| a.id)
    };
    match e {
        Endpoint::Player(acc) => player(acc),
        Endpoint::Minion { owner, species } => {
            let owner_id = player(owner)?;
            Some(
                reg.live_agents()
                    .find(|a| a.species == *species && a.master == Some(owner_id))
                    .map_or(owner_id, |a| a.id),
            )
        }
        Endpoint::Foe { .. } => None,
        Endpoint::Other { species } => {
            let mut it = reg.live_agents().filter(|a| a.species == *species);
            let first = it.next()?;
            it.next().is_none().then_some(first.id)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::tests::{add, name_events};
    use axidps_protocol::v2::{AgentKind, Event, NameField};

    fn sample() -> Vec<WireHeal> {
        let h = |src, dst, flags: u32| WireHeal {
            ids: [0, 0],
            t_unix_ms: 1_700_000_000_123,
            src,
            dst,
            skill: 5,
            heal: 100,
            barrier: 7,
            buff: flags & 1 != 0,
            downed: flags & 2 != 0,
        };
        vec![
            h(
                Endpoint::Player(":a.1".into()),
                Endpoint::Player(":b.2".into()),
                0,
            ),
            h(
                Endpoint::Minion {
                    owner: ":a.1".into(),
                    species: 77,
                },
                Endpoint::Other { species: 5 },
                3,
            ),
        ]
    }

    #[test]
    fn room_id_zero_is_none() {
        assert_eq!(room_id([0; 16]), None);
    }

    #[test]
    fn room_id_known_value() {
        let mut h = Sha256::new();
        h.update(b"axidps-room-v1:");
        h.update([0x11u8; 16]);
        let want: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        let got = room_id([0x11; 16]).unwrap();
        assert_eq!(got, want);
        assert_eq!(got.len(), 64);
    }

    #[test]
    fn batch_parse_round_trip() {
        let heals = sample();
        let text = batch(":a.1", &heals, &[], &[]);
        assert_eq!(
            parse(&text),
            Some(Batch {
                from: ":a.1".to_string(),
                heals,
                condi: vec![],
                combat: vec![]
            })
        );
        assert!(text.contains(r#"[null,5]"#) && text.contains(r#"[":a.1",77]"#));
        assert!(!text.contains("combat"));
    }

    // Older clients read only `heals`; a batch carrying only combat changes still has it.
    #[test]
    fn combat_round_trip() {
        let combat = vec![
            WireCombat {
                t_unix_ms: 10,
                in_combat: true,
            },
            WireCombat {
                t_unix_ms: 20,
                in_combat: false,
            },
        ];
        let text = batch(":a.1", &[], &[], &combat);
        assert!(text.contains(r#""heals":[]"#) && text.contains(r#""combat":[[10,1],[20,0]]"#));
        let b = parse(&text).unwrap();
        assert_eq!(b.combat, combat);
        let bad = json!({"v": 1, "from": ":a.1", "heals": [], "combat": [[1, 2], "x", [3, 1]]});
        assert_eq!(
            parse(&bad.to_string()).unwrap().combat,
            vec![WireCombat {
                t_unix_ms: 3,
                in_combat: true
            }]
        );
    }

    #[test]
    fn condi_round_trip() {
        let condi = vec![
            WireCondi {
                ids: [0, 0],
                t_unix_ms: 5,
                src: Endpoint::Player(":a.1".into()),
                dst: Endpoint::Foe {
                    prof: 2,
                    elite: 18,
                    team: 708,
                    xyz: [-1200, 35, 7],
                },
                buff: 736,
                damage: 212,
                barrier: 30,
            },
            WireCondi {
                ids: [0, 0],
                t_unix_ms: 6,
                src: Endpoint::Minion {
                    owner: ":a.1".into(),
                    species: 77,
                },
                dst: Endpoint::Other { species: 5 },
                buff: 737,
                damage: 90,
                barrier: 0,
            },
        ];
        let text = batch(":a.1", &[], &condi, &[]);
        assert!(text.contains(r#"[2,18,708,-1200,35,7]"#), "{text}");
        assert!(text.contains(r#""heals":[]"#));
        assert_eq!(parse(&text).unwrap().condi, condi);
        // No ticks: no field, as older clients send.
        assert!(!batch(":a.1", &sample(), &[], &[]).contains("condi"));
        let bad = json!({"v": 1, "from": ":a.1", "heals": [],
            "condi": [[1, ":a.1", [1, 2, 3, 4, 5], 1, 2, 0], "x", [1, ":a.1", [null, 5], 1, 2, 0]]});
        assert_eq!(parse(&bad.to_string()).unwrap().condi.len(), 1);
    }

    #[test]
    fn parse_rejects_other_versions() {
        let text = batch(":a.1", &sample(), &[], &[]).replace(r#""v":1"#, r#""v":2"#);
        assert_eq!(parse(&text), None);
        assert_eq!(parse(&hello(":a.1", "axidps", None)), None);
        assert_eq!(parse(&welcome_text("ab")), None);
        assert_eq!(parse("not json"), None);
    }

    fn welcome_text(token: &str) -> String {
        json!({"v": 1, "welcome": {"token": token}}).to_string()
    }

    // A current hello always has `token`: the server tells older clients apart by its absence.
    #[test]
    fn hello_carries_the_token_or_null() {
        let v: Value = serde_json::from_str(&hello(":a.1", "c/1", None)).unwrap();
        assert_eq!(
            v,
            json!({"v": 1, "hello": {"account": ":a.1", "client": "c/1", "token": null}})
        );
        let t = "ab".repeat(32);
        let v: Value = serde_json::from_str(&hello(":a.1", "c/1", Some(&t))).unwrap();
        assert_eq!(v["hello"]["token"], json!(t));
    }

    #[test]
    fn server_messages_parse() {
        let t = "0f".repeat(32);
        assert_eq!(
            parse_server(&welcome_text(&t)),
            Some(ServerMsg::Welcome { token: t.clone() })
        );
        let err = json!({"v": 1, "error": {"code": "account_bound", "message": "taken"}});
        assert_eq!(
            parse_server(&err.to_string()),
            Some(ServerMsg::Error {
                code: "account_bound".into(),
                message: "taken".into()
            })
        );
        let bare = json!({"v": 1, "error": {"code": "replaced"}});
        assert_eq!(
            parse_server(&bare.to_string()),
            Some(ServerMsg::Error {
                code: "replaced".into(),
                message: String::new()
            })
        );
        let members = json!({"v": 1, "members": [":b.2", ":c.3"]});
        assert_eq!(
            parse_server(&members.to_string()),
            Some(ServerMsg::Members(vec![":b.2".into(), ":c.3".into()]))
        );
        let join = json!({"v": 1, "join": ":b.2"});
        assert_eq!(
            parse_server(&join.to_string()),
            Some(ServerMsg::Join(":b.2".into()))
        );
        let leave = json!({"v": 1, "leave": ":b.2"});
        assert_eq!(
            parse_server(&leave.to_string()),
            Some(ServerMsg::Leave(":b.2".into()))
        );
        let bad = json!({"v": 1, "members": [":b.2", 7]});
        assert_eq!(parse_server(&bad.to_string()), None);
        // Not a token the server would issue, another version, a batch, junk.
        assert_eq!(parse_server(&welcome_text("../x")), None);
        assert_eq!(parse_server(&welcome_text(&"0f".repeat(400))), None);
        let v2 = json!({"v": 2, "welcome": {"token": t}});
        assert_eq!(parse_server(&v2.to_string()), None);
        assert_eq!(parse_server(&batch(":a.1", &sample(), &[], &[])), None);
        assert_eq!(parse_server("not json"), None);
    }

    #[test]
    fn parse_skips_bad_heals() {
        let good = sample()[0].to_json();
        let text = json!({"v": 1, "from": ":a.1", "heals": [
            [1, "x"], "junk", [1, ":a", ":b", 1, 2, 3, "f"], good.clone(),
            [1, [1, 2], ":b", 1, 2, 3, 0]
        ]})
        .to_string();
        let b = parse(&text).unwrap();
        assert_eq!(b.from, ":a.1");
        assert_eq!(b.heals, vec![sample()[0].clone()]);
    }

    fn spawn(r: &mut Registry, id: u32, kind: AgentKind, species: u32, account: &str) {
        let Event::AgentAdd {
            prof,
            elite,
            team,
            subgroup,
            wvw_rank,
            wvw_rank_def,
            ..
        } = add(id, 1)
        else {
            unreachable!()
        };
        r.apply(
            0,
            &Event::AgentAdd {
                id,
                kind,
                prof,
                elite,
                species,
                team,
                subgroup,
                wvw_rank,
                wvw_rank_def,
            },
        );
        if !account.is_empty() {
            for e in name_events(id, NameField::Account, account) {
                r.apply(0, &e);
            }
        }
    }

    #[test]
    fn endpoint_mapping_both_ways() {
        let mut r = Registry::new();
        spawn(&mut r, 1, AgentKind::Player, 0, ":a.1");
        spawn(&mut r, 2, AgentKind::Npc, 77, "");
        r.apply(0, &Event::AgentMaster { id: 2, master: 1 });
        spawn(&mut r, 3, AgentKind::Npc, 5, "");

        assert_eq!(endpoint_of(&r, 1), Some(Endpoint::Player(":a.1".into())));
        assert_eq!(
            endpoint_of(&r, 2),
            Some(Endpoint::Minion {
                owner: ":a.1".into(),
                species: 77
            })
        );
        assert_eq!(endpoint_of(&r, 3), Some(Endpoint::Other { species: 5 }));
        assert_eq!(endpoint_of(&r, 99), None);
        for id in 1..=3 {
            let e = endpoint_of(&r, id).unwrap();
            assert_eq!(agent_of(&r, &e), Some(id));
        }

        // A second NPC with the same species makes Other ambiguous.
        spawn(&mut r, 4, AgentKind::Npc, 5, "");
        assert_eq!(agent_of(&r, &Endpoint::Other { species: 5 }), None);

        // A minion unknown locally resolves to its owner.
        let unknown = Endpoint::Minion {
            owner: ":a.1".into(),
            species: 1234,
        };
        assert_eq!(agent_of(&r, &unknown), Some(1));
        assert_eq!(agent_of(&r, &Endpoint::Player(":zz.9".into())), None);
    }

    // Instance ids ride in `heal_ids` / `condi_ids`, one pair per entry, so older clients
    // (which check each entry's length) still read the entries. None known: no key at all.
    #[test]
    fn instance_ids_ride_beside_the_entries() {
        let h = |ids| WireHeal { ids, ..sample()[0].clone() };
        let c = |ids| WireCondi {
            t_unix_ms: 5,
            src: Endpoint::Player(":a.1".into()),
            dst: Endpoint::Other { species: 3 },
            buff: 736,
            damage: 20,
            barrier: 0,
            ids,
        };
        let text = batch(":a.1", &[h([5, 6]), h([0, 0])], &[c([7, 9])], &[]);
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["heal_ids"], json!([[5, 6], [0, 0]]));
        assert_eq!(v["condi_ids"], json!([[7, 9]]));
        assert_eq!(v["heals"][0].as_array().unwrap().len(), 7);
        let b = parse(&text).unwrap();
        assert_eq!(b.heals.iter().map(|h| h.ids).collect::<Vec<_>>(), [[5, 6], [0, 0]]);
        assert_eq!(b.condi[0].ids, [7, 9]);
        let plain = batch(":a.1", &[h([0, 0])], &[c([0, 0])], &[]);
        assert!(!plain.contains("heal_ids") && !plain.contains("condi_ids"));
    }

    #[test]
    fn instance_ids_stay_with_their_entry_past_a_bad_one() {
        let text = r#"{"v":1,"from":":a.1","heals":[
            [1,":a.1",":b.2",5,10,0,0], "bad", [2,":a.1",":b.2",5,10,0,0]],
            "heal_ids":[[1,2],[3,4],[5,6]]}"#;
        let b = parse(text).unwrap();
        assert_eq!(b.heals.iter().map(|h| (h.t_unix_ms, h.ids)).collect::<Vec<_>>(),
            [(1, [1, 2]), (2, [5, 6])]);
        // Missing or short: unknown.
        let text = r#"{"v":1,"from":":a.1","heals":[[1,":a.1",":b.2",5,10,0,0]],"heal_ids":[]}"#;
        assert_eq!(parse(text).unwrap().heals[0].ids, [0, 0]);
    }
}
