# Fight feeds

What happens in your fights: the live feed, combat events as they happen, the players around you, and the logs axidps saves.

## The live feed

The `fight` event's value. axidps core writes it at most twice a second while something
changes, and the page passes it on. With the `fight` permission a plugin gets each one 3 seconds
late; with `fight-live` it gets them as they happen (see
[Live fight data](../permissions.md#live-fight-data)).

| Field | Meaning |
| --- | --- |
| `v` | The feed's format version, `1`. |
| `t` | When it was written (Unix time, ms). |
| `state` | `"idle"` (no fight yet), `"fight"` (in combat) or `"last"` (the last fight, ended). |
| `cleared` | `true` after the player used Clear fight in the hub; `players` is then empty until the next fight. |
| `fight` | `{duration_ms, map, name}`: the fight's length so far, the map id (`0` when idle) and a name: in a boss log the encounter's (`"Vale Guardian"`, `"Samarog CM"`), on a WvW map one from where it happened (`"EBG: Stonemist Castle"`, the objective nearest the player), else `null`. Idle has no `name`. |
| `past` | `null` for the live fight. When the player looks back at an ended fight (the hub's fight picker), the id of that fight; `state`, `fight`, `players`, `timeline`, `healing` and `detail` are then that fight's, read back from the `.axlog` core saves beside its log (`<time>.axlog`, the `VIEW` section: the numbers as the live meter showed them at the fight's end). Older fights keep their `.axilog`, or are read with axilog. |
| `fights` | The fights in the logs axidps saved, newest first (up to 30): `{id, name, end, duration_ms, map, result}`, `end` in Unix ms. `id` is the log's time stamp as digits (`20261128194623`). `result` is always present: `"kill"` or `"fail"` for a boss log with a known outcome, else `null`. |
| `loading` | The id of a picked fight whose log core is still reading (the live numbers show meanwhile), else `null`. |
| `live` | The live state (`"idle"`, `"fight"` or `"last"`), also while `past` shows an older fight. |
| `live_fight` | When the live state is `"last"` and that fight is in `fights`, its id, else `null`. |
| `players` | Your squad's rows, highest damage first (below). |
| `timeline` | `{bucket_ms, out, in}`: the squad's damage dealt (`out`) and taken (`in`) per second (`bucket_ms` is `1000`), or `null` when idle. |
| `healing` | `{out, in}`: your healing given by target and received by source, largest first. Each entry is `{name, prof, elite, me, healing, barrier}`. `null` when idle. |
| `detail` | The breakdown of the player open in the built-in Details window, or `null` when it is closed: `{account, name, prof, spec, bucket_ms, out, in, skills_out, skills_in, states, out_condi, heal_full, heal_out, heal_in, heals, heals_in, heal_targets, heal_sources, strip_series, cleanse_series, strips, cleanses, casts, skill, boon}`. `out`/`in` are that player's damage dealt and taken per second, `out_condi` the condition part of `out`; `skills_out`/`skills_in` list up to 60 skills each as `{id, name, damage, hits, condi}` (`condi`: a condition), largest first, with any of `min`, `max` (the smallest and largest hit), `crit`, `glance`, `block`, `evade`, `interrupt`, `absorb`, `miss` (strikes by result) and `barrier` (damage that hit barrier) that are above zero; `states` lists `[ms into the fight, "down" \| "dead" \| "up"]`. `heal_out`/`heal_in` are healing plus barrier given and received per second; `heals`/`heals_in` list skills as `{id, name, healing, barrier, hits}`, `heal_targets`/`heal_sources` players as `{name, account, prof, healing, barrier}`; for anyone but you and players sharing their heals (`heal_full` false) these hold only what passed between them and you. `strips`/`cleanses` list the boons stripped and conditions cleansed from others as `{id, name, count}` (removals, not stacks), and `strip_series`/`cleanse_series` count them per second. `casts` lists the player's cast starts as `[ms into the fight, skill id]`, oldest first; `skill` is the skill selected in the Details window as `{id, out, heal}` (its damage dealt and healing given per second), or `null`; when the selection is a squad boon, `boon` is `{id, up}`: the player's uptime of it per second in milliseconds (stack-milliseconds for Might and Stability), else `null`. |
| `held_detail`, `held_ms` | While a new fight records (`state` `"fight"`): `held_detail` is the open player's `detail` from the last ended fight (`null` if they weren't in it), and `held_ms` that fight's length. The built-in windows keep showing the last fight until a new one has numbers of its own, and Details uses these then. Both are `null` otherwise. axidps 1.1.0 and later. |
| `pins`, `held_pins` | The breakdowns of the pinned Details windows (up to 4), in the order they were pinned, each shaped like `detail` with its own `skill` and `boon`, or `null` for a player not in the fight. `held_pins` is their `held_detail`: from the last ended fight while a new one records, else `null`. axidps 1.7.0 and later. |
| `relay` | Who shares over the relay, or `null` when core runs without it: `{state, peers}`. `state` is your own connection: `"connected"`, `"reconnecting"` (connecting, or retrying after a lost connection), `"idle"` (sharing is on but you are not in a squad or party) or `"off"` (the setting is off). `peers` lists, by account as `{account, fresh}`, every other squad member connected to the relay in your group, as the relay reports it (with a relay that does not report it, the members whose relayed data reached you, forgotten after 10 minutes of silence). In a group axidps stays connected between fights, so the list shows everyone running it with sharing on, fighting or not. `fresh` is `true` when data came from them in the last 5 seconds (sharing now), `false` when they are online but sending nothing. A new group starts the list again. |
| `game_updated` | `true` when Guild Wars 2 changed in a way this AxiDPS version cannot read yet (a game update), so no fight can start until AxiDPS updates. The built-in windows then say so instead of "No fight yet.". `false` otherwise. axidps 1.3.15 and later. |

Each player row:

| Field | Meaning |
| --- | --- |
| `name`, `account` | Character and account name. |
| `prof`, `elite`, `spec` | Profession id (1–9), elite specialization id, and its name. |
| `group` | Subgroup (0 if none). |
| `me` | `true` for you. |
| `damage`, `power`, `condi` | Damage dealt: total, strike, condition. |
| `dps` | Damage per second. |
| `downs`, `kills` | Enemies downed and killed. |
| `down_contrib` | Down contribution: damage that led to enemy downs. |
| `deaths`, `downed` | Times died and times downed. |
| `taken` | Damage taken. |
| `strips`, `cleanses`, `cleanses_self` | Boons stripped from enemies; conditions cleansed from squad mates; conditions cleansed from oneself. Each counts one per removal, however many stacks it took, as Elite Insights and axilog do. A pet's or minion's removals count for its master (Elite Insights 3.32 and later); a pet cleansing its master is the master's self-cleanse. |
| `strips_npc`, `cleanses_npc` | The strips and cleanses the player's pets and minions made, counted the same way (the arcdps meter's "from npcs"). They overlap `strips`, `cleanses` and `cleanses_self`, which already include them; only a pet cleansing itself is here alone. |
| `cc` | Crowd control the player landed on others (stuns, knockdowns, pulls, fears and the like), one per hit. |
| `breakbar` | Defiance bar (breakbar) damage the player did, with one decimal. |
| `blocked`, `evaded`, `missed`, `invulned`, `interrupted` | Strikes on the player, from anyone, that were blocked, evaded, missed (the attacker was blinded) or hit invulnerability, and times the player was interrupted, as Elite Insights counts defenses. |
| `mitigated` | Strikes on the player that were blocked, evaded or hit invulnerability: `blocked` + `evaded` + `invulned`. |
| `healing`, `barrier`, `hps` | Healing and barrier given, and both per second. |
| `bps` | Barrier given per second. |
| `healing_in`, `barrier_in` | Healing and barrier received. |
| `heal_full` | `true` if the healing numbers are complete (you, and players sharing their heals). Otherwise they only count what passed between that player and you. |
| `boons` | Boon uptime and generation: `{"<boon id>": [up, self, group, squad]}`, in milliseconds since the fight started (stack-milliseconds for Might and Stability). `group` and `squad` are per target: the time the player kept the boon up on subgroup mates (or squad mates), averaged over them. Only boons with a nonzero value appear; the field is left out when there are none. The values can go down a little. See [Boons](../../custom-windows-stats.md#boons). |

## The combat feed

The `combat` event's value: combat events as they happen, a batch at a time, about twice a
second. Only plugins whose manifest names `combat` get it. axidps core keeps the feed only while
such a plugin runs, so the first batch comes a few seconds after the plugin loads. Only windows with an `on("combat")`
handler get batches, so a plugin's other windows don't pay for them.

```json
{
  "events": [
    {"seq": 41, "t": 812345, "type": "strike", "src": 1, "dst": 20, "skill": 9168,
     "value": 2140, "result": "crit"},
    {"seq": 42, "t": 812351, "type": "buff", "src": 4, "dst": 1, "skill": 740, "duration": 5000}
  ],
  "agents": {
    "1": {"kind": "squad", "name": "Rin Ashfall", "account": ":Rin.1234", "prof": 1,
          "elite": 62, "spec": "Firebrand", "group": 1, "me": true},
    "4": {"kind": "squad", "name": "Jo", "account": ":Jo.5678", "prof": 4, "elite": 55,
          "spec": "Soulbeast", "group": 1, "me": false},
    "20": {"kind": "player", "team": 5, "prof": 2, "elite": 18, "spec": "Berserker"}
  },
  "skills": {"9168": "Zealot's Defense", "740": "Might"},
  "missed": 0
}
```

| Field | Meaning |
| --- | --- |
| `events` | The new events, oldest first. |
| `agents` | Every agent the events name, by id: `{kind: "squad", name, account, prof, elite, spec, group, me}` for your squad or party, `{kind: "player", team, prof, elite, spec}` for other players (no name or account), `{kind: "npc", species, name}`, `{kind: "gadget", name}` or `{kind: "unknown"}`. A pet, minion or clone also has `master`, its owner's id, and the owner is listed too. |
| `skills` | Skill and buff names by id, for the ids the events name (`""` if not known). |
| `missed` | How many events were lost before this batch (core keeps 1.5 s of them, at most 4000; a stalled page can fall behind). Usually `0`. |

Each event has `seq` (numbers every event in order, starting again at 1 when axidps core
restarts), `t` (core time in ms: only differences mean anything), `type`, `src` and `dst`
(agent ids; `0` = none), and by type (`condi` and `heal` also have `relayed: true` when a squad
mate sent them over the relay). A relayed `heal` also has `sender`, the agent id of the squad mate
who sent that copy, and `downed`, whether they saw `dst` downed when it landed. Each sharing squad
mate relays the heals they give and the heals they receive, so one heal can arrive several times:
locally and once per sharer it involves. To count each heal once, take the healer's own copy
(`sender` is `src`, or `src`'s `master`). axidps 1.7.9 or later.

| `type` | Fields | |
| --- | --- | --- |
| `strike` | `skill`, `value`, `result` | A direct hit. `result` is `"normal"`, `"crit"`, `"glance"`, `"block"`, `"evade"`, `"interrupt"`, `"absorb"`, `"miss"` (no damage for the last five), `"kill"`, `"down"` (the hit that killed or downed `dst`), `"breakbar"` (`value` is defiance bar damage in tenths), `"cc"` (crowd control landed) or `"other"`. |
| `condi` | `skill`, `value`, `barrier` | A condition damage tick: `skill` is the condition's id, `value` the damage, `barrier` the part barrier took. |
| `heal` | `skill`, `value`, `barrier` | Healing plus barrier given; `barrier` is the barrier part. |
| `buff` | `skill`, `duration` | A boon, condition or other buff applied to `dst`: `duration` in ms, `null` for an endless one. |
| `buff_end` | `skill` | Every stack of `skill` removed from `dst`; `src` is who removed it (`0` = it ran out). |
| `cast` | `skill` | `src` started casting `skill` (at `dst`, or `0`). |
| `state` | `state` | `src` is now `"up"`, `"down"` or `"dead"` (`dst` is `0`). |
| `target` | | Your current target changed: `src` is you, `dst` what the game's target frame shows now (`0`: nothing). axidps 1.0.7 or later. |
| `siege` | `siege` | WvW: `src` just placed the siege build site `dst`, in a fight or not. `siege` is `"ram"`, `"catapult"`, `"arrow-cart"`, `"trebuchet"`, `"ballista"`, `"golem"` or `"shield"` (a shield generator). Sent once per site, for your squad and for allies outside it (who carry no name, as always), never for enemies. Sites already standing when you come near aren't sent. axidps 1.7.17 or later: check `(axidps.combatTypes \|\| []).includes("siege")`. |

What the feed carries:

- Every event involving your squad or party, as source or target: you, your squad mates, and
  their pets, minions and clones. Events between NPCs (a boss casting, adds healing each other)
  are in too.
- Never an event between two players outside your squad, or between such a player and an NPC.
  Two enemy players fighting each other are invisible here. The one exception is `siege`, which
  also covers allies outside your squad.
- `condi` and `heal` come only for what the game reports to you: your own condition damage and
  healing, given and taken, and what squad mates sharing over the relay send. Strikes, buffs,
  casts and states come for everyone near you.
- No positions, ever.

## The players feed

The `players` event's value: who is around you, by team and specialization, and who fought this
fight. Only plugins whose manifest names `enemies` get it, and it is never part of the `fight`
feed. axidps core writes it with the live feed, at most twice a second and only when it
changes, also between fights, since players arrive and leave then.

While the player looks back at a past fight (the Fights window), `fought`, `damage`, `downs` and
`deaths` are that fight's, as in the `fight` feed: everyone who fought in it has a row with
`here: false`, and those in range now keep their own row with `fought: false`, so one player can
have both. A fight saved by an older version has no fighters to show. axidps 1.7.16 or later.

```json
{
  "you": {"team": 2},
  "teams": [{"team": 2, "colour": "blue", "name": "Blue"},
            {"team": 5, "colour": "red", "name": "Red"}],
  "players": [
    {"team": 5, "prof": "Guardian", "spec": "Firebrand", "squad": false, "self": false,
     "here": true, "fought": true, "damage": 48210, "downs": 1, "deaths": 0}
  ],
  "fight": {"active": true}
}
```

| Field | Meaning |
| --- | --- |
| `you` | `{team}`: your team id, or `null` before it is known. |
| `teams` | One entry per team among the rows, plus yours: `{team, colour, name}`. `colour` is `"red"`, `"blue"`, `"green"` or `null` (no colour, for example outside WvW); `name` is `"Red"`, `"Blue"` or `"Green"`, else `"Team N"`. |
| `players` | One row per player in range now or who fought this fight, you included. Pets, minions, clones and NPCs are never rows. Sorted by team, then spec, then `squad`. |
| `fight` | `{active}`: whether your squad is fighting now, also while a past fight is shown. In WvW that means it hit, or was hit by, an enemy player in the last 5 seconds. Guard and siege fire count only if the player turned on **WvW guards and NPCs** or **WvW siege, gates and walls** (both off by default). Elsewhere it is whether a fight is running. Between fights, `fought`, `damage`, `downs` and `deaths` show the last fight and reset when the next one starts. |
| `past` | The id of the past fight shown (as the `fight` feed's `past`). Absent while live. axidps 1.7.16 or later. |
| `truncated` | `true` when there were more than 400 rows and the rest were left out. Absent otherwise. |

Each row has these fields:

| Field | Meaning |
| --- | --- |
| `team` | The player's team id, or `null` if not known. |
| `prof` | Profession name, or `null` if not known. |
| `spec` | Elite specialization name, or the profession name when there is none; `null` if not known. |
| `squad` | `true` if the player is in your squad. |
| `self` | `true` for you. |
| `here` | `true` if the player is in range now. A player who fought and then left range keeps a row with `here: false` until the next fight starts. |
| `fought` | `true` if, this fight, the player (or their pet, minion or clone) hit a player on another team for damage, or applied a condition to one. |
| `damage` | Damage the player (with their pets, minions and clones) dealt to players on other teams this fight: strikes, plus the condition damage the game reports to you or squad mates relay. axidps 1.2.11 or later. |
| `downs` | How many times the player went down this fight. axidps 1.2.11 or later. |
| `deaths` | How many times the player died this fight. axidps 1.2.11 or later. |

Rows are anonymous: they carry no character or account names, no ids and no positions. Their order says nothing about when a player
arrived. A map change empties `teams` and `players` until the new map's players arrive.

## Saved logs

With the `logs` permission, `on("logs")` gets the logs axidps core wrote this session, newest
first (at most 20), each time a new one is written:

```json
[{"name": "20261128-213045.zevtc", "size": 482113, "end": 1795901445, "duration_ms": 94000,
  "map": 38}]
```

| Field | Meaning |
| --- | --- |
| `name` | The file name (the log's folder isn't given). |
| `size` | Its size in bytes. |
| `end` | When the fight ended (Unix time, s). |
| `duration_ms` | How long the fight was. |
| `map` | The map id (`0` if not known). |

`axidps.logs.fetch(name)` resolves to the file's bytes as an `ArrayBuffer` (a zipped EVTC
log), for example to upload it to a log site named in your `network`:

```js
let lastUploaded = "";
axidps.on("logs", async logs => {
  const newest = logs[0];
  if (!newest || newest.name === lastUploaded) return;
  const bytes = await axidps.logs.fetch(newest.name);
  const body = new FormData();
  body.append("file", new Blob([bytes]), newest.name);
  await fetch("https://dps.report/uploadContent?json=1", {method: "POST", body});
  lastUploaded = newest.name;
});
```

Only logs in the current list can be fetched: nothing else on disk is reachable, and a log
written before axidps started isn't listed. The first list comes with the plugin's first
`logs` event, so a plugin that loads mid-session sees the logs already written.
