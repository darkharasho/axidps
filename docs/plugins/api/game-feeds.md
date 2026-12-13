# Game feeds

Where you are and what the game is doing: your squad, your position, the game state, WvW objectives and your build.

## The squad feed

The `squad` event's value: who is in your squad or party. Only plugins whose manifest names
`squad` get it, and it is never part of the `fight` feed. axidps core writes it with the live
feed, at most twice a second and only when it changes, between fights too.

```json
{
  "members": [
    {"name": "Rin Ashfall", "account": ":Rin.1234", "prof": 1, "elite": 62, "spec": "Firebrand",
     "group": 1, "me": false, "commander": true, "here": true, "state": "up"}
  ],
  "commander": ":Rin.1234",
  "fight": {"active": false}
}
```

| Field | Meaning |
| --- | --- |
| `members` | One row per squad or party member axidps has seen on this map, you included, sorted by `group`, then `name`. |
| `commander` | The account of the squad member wearing a commander tag, or `null`. |
| `fight` | `{active}`: whether your squad is fighting now. In WvW that means it hit, or was hit by, an enemy player in the last 5 seconds. Guard and siege fire count only if the player turned on **WvW guards and NPCs** or **WvW siege, gates and walls** (both off by default). Elsewhere it is whether a fight is running. |
| `ready_check` | `true` while the commander's ready check runs, `false` otherwise. `null` with an axidps DLL from before 1.0.7. |
| `truncated` | `true` when there were more than 100 rows and the rest were left out. Absent otherwise. |

Each row:

| Field | Meaning |
| --- | --- |
| `name`, `account` | Character and account name (either can be `""` for a moment after a player arrives). |
| `prof`, `elite`, `spec` | Profession id (1–9), elite specialization id, and its name, as in the live feed. |
| `group` | Subgroup (1–15). In a party, everyone is group 1. |
| `me` | `true` for you. |
| `commander` | `true` if the player wears a commander tag. |
| `here` | `true` if the player is near you now. A member who went out of range keeps a row with `here: false` until they come back or you change maps. |
| `state` | `"up"`, `"down"` or `"dead"`. |
| `role` | `"commander"`, `"lieutenant"`, `"member"`, `"invited"` or `"applied"`, as the game's squad panel has it; `null` in a party, or before axidps 1.0.7. Invited players and applicants show only once you've been near them. |
| `ready` | During a ready check, whether the player answered ready (`false` until they do); `null` when none runs. |

Squad members you haven't been near on this map aren't listed yet. Rows never carry a position:
where your squad is comes with `position` (see [The position feed](#the-position-feed)).

## The position feed

The `position` event's value: where you are and where the camera looks, from the game's
MumbleLink. It comes up to 20 times a second while either changes, and not at all while you
stand still with the camera at rest. With `squad` as well, it also carries your squad mates' and
the squad markers' positions, which change about twice a second.

```json
{
  "map": 38,
  "avatar": {"pos": [-412.31, 21.07, 993.6], "front": [0.71, 0, 0.71]},
  "camera": {"pos": [-416.9, 24.3, 988.1], "front": [0.62, -0.31, 0.72], "fov": 1.222},
  "map_open": false,
  "squad": [{"account": ":Jo.5678", "me": false, "pos": [-398.5, 20.9, 1002.13]}],
  "markers": [{"slot": 0, "pos": [-380.0, 19.5, 1010.0]}]
}
```

| Field | Meaning |
| --- | --- |
| `map` | The map id. |
| `avatar` | `{pos, front}`: your character's position and the unit vector it faces. |
| `camera` | `{pos, front, fov}`: the camera's position, the unit vector it looks along, and the vertical field of view in radians. |
| `map_open` | `true` while the world map is open. |
| `squad` | With `squad` only: `{account, me, pos}` for each squad or party member near enough for the game to show (you included, `me: true`). |
| `markers` | With `squad` only: the squad's ground markers that are placed, `{slot, pos}`, `slot` 0–7 in the game's order. |

Positions are in metres on MumbleLink's axes: `x` east, `y` up, `z` north, the same numbers
MumbleLink gives other addons. For a top-down map, plot `x` against `z`.

No position of anyone outside your squad or party is ever in this feed, or anywhere else in the
plugin API.

## The game feed

The `game` event's value: what the game is doing, without any positions. It comes when any of
it changes and once when your window loads. Use it to show a window only in WvW, to hide it on
the world map, or to ignore your hotkeys while the player types.

```json
{
  "map": 1099, "type": 11, "mode": "wvw", "in_world": true,
  "map_open": false, "typing": false, "combat": true, "mount": 0,
  "ui_size": "normal", "ui_scale": 1.5, "screen": {"w": 2560, "h": 1440},
  "character": "Zoë Æther", "shard": 77
}
```

| Field | Meaning |
| --- | --- |
| `map` | The map id, as in the [GW2 API](https://wiki.guildwars2.com/wiki/API:2/maps). `null` before the game has shown a map. |
| `type` | MumbleLink's map type (5 is open-world PvE, 9 to 15 are WvW maps). |
| `mode` | `"wvw"`, `"pvp"` or `"pve"` (everything else: open world, instances, raids, fractals). |
| `in_world` | `false` on a loading screen, the character select or a menu. |
| `map_open` | `true` while the world map is open. |
| `typing` | `true` while the chat box (or another text field of the game's) has focus. |
| `combat` | `true` while your character is in combat. |
| `mount` | The mount you're on, MumbleLink's index; `0` when on foot. |
| `ui_size` | The game's interface size: `"small"`, `"normal"`, `"large"` or `"larger"`. `null` before the game has shown a map. |
| `ui_scale` | How much larger than "normal" the game draws its UI: the interface size times the game's own DPI scaling (`1.5` is "normal" with DPI scaling at 144 dpi). Use it to size a window to sit beside the game's UI. `null` with `ui_size`. |
| `screen` | The game's screen size in pixels, `{w, h}`. `null` before the first frame. |
| `character` | Your character's name, or `null` before the game has said. |
| `shard` | MumbleLink's shard id: changes when you move to another instance of the map. `null` before the game has said. |

`type`, `mode`, `mount`, `character` and `shard` are `null` with an axidps DLL older than the overlay. The feed needs
axidps 1.0.7 or later: check `(axidps.events || []).includes("game")`.

## The wvw feed

The `wvw` event's value: who owns each WvW objective on your map, and when it last flipped, plus
the current matchup (your team and each colour's world), the supply you carry, and the upgrades
slotted in your own team's objectives with their cooldowns (and, with `enemies`, what other teams
have slotted). It comes from the game's own messages
as they arrive, so a flip shows here at once, where the GW2 API takes a while to catch up, and
the matchup needs no API key. It is `null` off WvW maps. It comes when anything in it changes and
once when your window loads.

```json
{
  "map": 38,
  "you": {"team": 2780, "colour": "green", "world": 11006, "supply": 10},
  "worlds": {"red": 11005, "blue": 11001, "green": 11006},
  "objectives": [
    {"id": "38-6", "owner": "red", "team": 2701, "progress": 0, "flipped_at": 1764680000000},
    {"id": "38-9", "owner": "green", "team": 2780, "progress": 40, "flipped_at": null,
     "tactics": [
       {"slot": 0, "kind": "tactic", "upgrade": 178, "ready_at": 1764680600000},
       {"slot": 15, "kind": "improvement", "upgrade": 583, "ready_at": null}
     ]}
  ]
}
```

| Field | Meaning |
| --- | --- |
| `map` | The map id, as in the GW2 API. |
| `you` | Your own WvW team: `{team, colour, world, supply}`, the same as the game's WvW panel shows. `team` is your team id, `colour` `"red"`, `"blue"` or `"green"` and `world` that colour's world id (the 11001.. ids the GW2 API uses in `/v2/wvw/matches`). `supply` is the supply you carry, the number on the game's supply counter. `colour`, `world` and `supply` are `null` until the game has said; `you` is `null` before the game has named your team. |
| `worlds` | The matchup: each colour's world id, `{red, blue, green}`, each `null` until the game has said. Find the match with `/v2/wvw/matches?world=<id>` (no API key needed). |
| `objectives` | Every objective on your map the game has told axidps about since you loaded into it (the game sends the map's objectives as you arrive); it starts over on each map change. The in-game part sends them all again every 30 seconds, so after an AxiDPS restart the whole list is back within half a minute. |
| `id` | The objective's id in the GW2 API (`/v2/wvw/objectives`), `"<map>-<objective>"`. Look its name, type and position up there. |
| `owner` | `"red"`, `"blue"` or `"green"`, or `null` while axidps doesn't know the owner's colour yet. |
| `team` | The owner's WvW team id, or `null` before the game has said. |
| `progress` | The game's upgrade progress number for it, or `null` before the game has sent one. |
| `flipped_at` | When axidps saw it change owner, Unix time in milliseconds (compare with `Date.now()`), or `null` if it hasn't flipped since you came to the map. The owners the game sends just after you arrive aren't counted as flips: for those, use `last_flipped` from `/v2/wvw/matches`. |
| `tactics` | The upgrades slotted there (guild tactics and improvements), one `{slot, kind, upgrade, ready_at}` per slot with something in it or cooling down, by slot number. `null` while axidps doesn't know yet what is slotted; `[]` means nothing is. `kind` is `"tactic"` (slots 0, 3 and 6) or `"improvement"` (slots 15, 18 and 21), as seen in game, or `null` for another slot. `upgrade` is the GW2 API's guild upgrade id (`/v2/guild/upgrades`, as `/v2/wvw/matches` lists them in `guild_upgrades`), or `null` when the slot is only cooling down or the id isn't known. `ready_at` is when its cooldown ends, Unix time in milliseconds, or `null` when it is ready. Your own team's objectives always have this field once your team is known. Other teams' objectives have it only for plugins with the `enemies` permission, and then without `ready_at` and without slots that are only cooling down: their cooldowns are never in the feed. |

A recently flipped objective is under Righteous Indignation for a few minutes after
`flipped_at`, so a plugin can count that down itself.

The feed needs axidps 1.0.25 or later: check `(axidps.events || []).includes("wvw")`. `you` and
`worlds` are missing with an axidps older than 1.1.4; `you.supply` and `tactics` with one older
than 1.1.5 (and until the game is restarted after updating, since they come from the in-game
part): treat a missing `tactics` as "not known", not "nothing slotted".

Before 1.3.7, `upgrade` was the game's own content id rather than the GW2 API's, `kind` and the
`null` "not known yet" were missing, other teams' upgrades never showed, and objectives the game
hadn't mentioned since AxiDPS started weren't listed. The whole-map list needs the in-game part
from 1.3.7 too, so restart the game after updating.

## The build feed

The `build` event's value: your own character's build as it is right now, the profession,
specializations and traits, the skill bar and the equipped gear. It comes when any of it
changes (a weapon swap, a trait or skill change, new gear, going underwater) and once when your
window loads. On a loading screen or the character select it is `null`, and so it is before the
game has shown a character at all. Only yours: no other player's build is in the plugin API.

The ids are the game's, the same ones the [GW2 API v2](https://wiki.guildwars2.com/wiki/API:Main)
uses, and the names follow it too. Look them up on `api.guildwars2.com` without an API key:
`/v2/specializations`, `/v2/traits`, `/v2/skills`, `/v2/items` and `/v2/itemstats` (name
`api.guildwars2.com` in your manifest's `network`).

```json
{
  "profession": "Guardian",
  "specializations": [
    {"id": 42, "traits": [566, 1683, 1686]},
    {"id": 16, "traits": [565, 1640, 1652]},
    {"id": 62, "traits": [2075, 2103, 2179]}
  ],
  "skills": {
    "heal": 41714, "utilities": [9153, null, 40915], "elite": 43357,
    "weapon": [40624, 40074, 41968, 9112, 9089],
    "profession": [41927, 40624, 9094, null, null]
  },
  "weaponSet": "A",
  "underwater": false,
  "equipment": [
    {"slot": "Helm", "id": 48079, "stats": 1130, "upgrades": [24836], "infusions": [49432]},
    {"slot": "WeaponA1", "id": 30699, "stats": null, "upgrades": [24615, 24868], "infusions": []}
  ]
}
```

| Field | Meaning |
| --- | --- |
| `profession` | `"Guardian"`, `"Warrior"`, `"Engineer"`, `"Ranger"`, `"Thief"`, `"Elementalist"`, `"Mesmer"`, `"Necromancer"` or `"Revenant"`; `null` if not known. |
| `specializations` | Always three lines, in the build's order (the third is where an elite specialization goes): `{id, traits}`, `traits` the adept, master and grandmaster trait picked. An empty line or trait is `null`. |
| `skills` | Skill ids: `heal`, `utilities` (three), `elite`, `weapon` (skills 1–5 of the weapon set in hand) and `profession` (F1–F5). An empty slot is `null`; the lists keep their places. |
| `weaponSet` | The weapon set in hand: `"A"`, `"B"`, `"AquaticA"`, `"AquaticB"`, or `null` if not known. |
| `underwater` | `true` while you are underwater. |
| `equipment` | One row per equipped item: `slot` (the API's names: `Helm`, `Shoulders`, `Coat`, `Gloves`, `Leggings`, `Boots`, `WeaponA1`, `WeaponA2`, `WeaponB1`, `WeaponB2`, `Backpack`, `Accessory1`, `Accessory2`, `Amulet`, `Ring1`, `Ring2`, `HelmAquatic`, `WeaponAquaticA`, `WeaponAquaticB`, `Relic`), `id` (the item), `stats` (the itemstat id chosen for the item, or `null` when the item's stats are its own), `upgrades` (runes or sigils) and `infusions`, both listing only what is slotted. An empty slot has no row. |

Unlike `/v2/characters/:id/equipment`, `stats` is the itemstat id alone; fetch
`/v2/itemstats/<id>` for its name and attributes.

```js
axidps.on("build", b => {
  if (!b) return show("No character");
  const elite = b.specializations[2].id;
  show(`${b.profession}, weapon set ${b.weaponSet || "?"}, ${b.equipment.length} items`);
  if (elite) fetch(`https://api.guildwars2.com/v2/specializations/${elite}`)
    .then(r => r.json()).then(s => setTitle(s.name));
});
```
