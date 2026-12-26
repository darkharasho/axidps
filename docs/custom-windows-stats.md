# Custom window stats

A custom window can only show a stat that is a fight outcome: what happened in the fight, like the numbers the built-in windows show, and boon uptime and generation (which no built-in window shows). Gear, builds and anything ArenaNet disallows are never offered.

Each stat is one number per player. A window can list players, show a single total, or (for boon measures) list boons, one row per boon. Stats marked "per second" are fixed rates.

| Key | What it counts | Rows | Allowed because |
| --- | --- | --- | --- |
| `damage` | Damage dealt | players, total | fight outcome, also shown by the built-in windows |
| `dps` | Damage per second (per second only) | players, total | fight outcome, also shown by the built-in windows |
| `power` | Strike damage dealt | players, total | fight outcome, also shown by the built-in windows |
| `condi` | Condition damage dealt | players, total | fight outcome, also shown by the built-in windows |
| `down_contrib` | Down contribution: damage that led to enemy downs | players, total | fight outcome, also shown by the built-in windows |
| `downs` | Enemies downed (in WvW and PvP, enemy players only) | players, total | fight outcome, also shown by the built-in windows |
| `kills` | Enemies killed (in WvW and PvP, enemy players only) | players, total | fight outcome, also shown by the built-in windows |
| `deaths` | Deaths | players, total | fight outcome, also shown by the built-in windows |
| `downed` | Times downed | players, total | fight outcome, also shown by the built-in windows |
| `taken` | Damage taken | players, total | fight outcome, also shown by the built-in windows |
| `cleanses` | Conditions cleansed from squad mates: one per removal, however many stacks it took, as Elite Insights and axilog count. Cleanses by the player's pets and minions count too, as in Elite Insights 3.32 and later | players, total | fight outcome, also shown by the built-in windows |
| `cleanses_self` | Conditions cleansed from oneself, counted the same way and kept apart from `cleanses` | players, total | fight outcome, as Elite Insights reports it |
| `cleanses_npc` | Conditions cleansed by the player's pets and minions (off themselves, their master or squad mates), the arcdps meter's "from npcs" figure. Most of these are already in `cleanses` or `cleanses_self`, so don't add them together | players, total | fight outcome, as the arcdps meter reports it |
| `strips` | Boons stripped from enemies: one per removal, however many stacks it took, as Elite Insights and axilog count, strips by the player's pets and minions included (Elite Insights 3.32 and later). A player with no known team counts as an enemy | players, total | fight outcome, also shown by the built-in windows |
| `strips_npc` | Boons stripped from enemies by the player's pets and minions, the arcdps meter's "from npcs" figure. These are already in `strips`, so don't add them together | players, total | fight outcome, as the arcdps meter reports it |
| `cc` | Crowd control landed on others (stuns, knockdowns, pulls, fears and the like), one per hit | players, total | fight outcome, as Elite Insights counts applied crowd control |
| `breakbar` | Defiance bar (breakbar) damage | players, total | fight outcome, as the arcdps meter reports it |
| `blocked` | Strikes on the player that were blocked | players, total | fight outcome, as Elite Insights counts defenses |
| `evaded` | Strikes on the player that were evaded | players, total | fight outcome, as Elite Insights counts defenses |
| `missed` | Strikes on the player that missed because the attacker was blinded | players, total | fight outcome, as Elite Insights counts defenses |
| `invulned` | Strikes on the player that hit invulnerability. Live, condition ticks aren't counted; in a past fight's log they are, as Elite Insights does | players, total | fight outcome, as Elite Insights counts defenses |
| `interrupted` | Times the player was interrupted | players, total | fight outcome, as Elite Insights counts defenses |
| `mitigated` | Mitigation: strikes on the player that were blocked, evaded or hit invulnerability (`blocked` + `evaded` + `invulned`) | players, total | fight outcome, as Elite Insights counts defenses |
| `healing` | Healing given (for others, only what they gave you) | players, total | fight outcome, also shown by the built-in windows |
| `barrier` | Barrier given (for others, only what they gave you) | players, total | fight outcome, also shown by the built-in windows |
| `hps` | Healing and barrier given per second (per second only; for others, only what they gave you) | players, total | fight outcome, also shown by the built-in windows |
| `bps` | Barrier given per second (per second only; for others, only what they gave you) | players, total | fight outcome, also an optional column in the built-in Healing window |
| `healing_in` | Healing received (for others, only what you gave them) | players, total | fight outcome, also shown by the built-in windows |
| `barrier_in` | Barrier received (for others, only what you gave them) | players, total | fight outcome, also shown by the built-in windows |

Heal stats for other players are dimmed. The game reports only what passed between them and you.

### Two numbers in one column

These show a total with more in brackets, as arcdps's meter does. They can't be shown as per second or share, because they already include it.

| Key | Name | Shows | Allowed because |
| --- | --- | --- | --- |
| `dmg_dps` | Damage (DPS) | Damage dealt, and per second in brackets: `1.2M (9.8k)` | fight outcome, also shown by the built-in windows |
| `dmg_pct` | Damage (% share) | Damage dealt, and its share of the damage of everyone the window counts: `1.2M (9%)`. With Who to count on Squad (the default) this is arcdps's damage %; with My subgroup it's the share of your subgroup. Subgroup rows show the subgroup's share | fight outcome, as the arcdps meter reports it |
| `dmg_dps_pct` | Damage (DPS, % share) | Both: `1.2M (9.8k, 9%)` | fight outcome, as the arcdps meter reports it |
| `heal_hps` | Healing and barrier (HPS) | Healing and barrier given, and per second in brackets (for others, only what they gave you) | fight outcome, also shown by the built-in windows |
| `barr_bps` | Barrier (BPS) | Barrier given, and per second in brackets (for others, only what they gave you) | fight outcome, also shown by the built-in windows |

Condition damage (`condi`, and the `damage` and `dps` that include it) is dimmed for a player when part of it is estimated. The game reports exact condition ticks only for you; squadmates running axidps share theirs. For everyone else axidps estimates each tick from their stacks and gear, without their traits, so the estimate usually reads low.

## Boons

Each player also carries `boons`: `{"<boon id>": [up, self, group, squad]}`, integer milliseconds since the fight started, as of the feed's `duration_ms`. Only boons with a nonzero value appear, and the key is left out when there are none. The values mostly grow, but can go down a little: when the fight ends, the numbers are cut back to its last activity, and `group` and `squad` are averages that drop when a new target joins. A window over a span (last N seconds, session) counts a drop as 0. The measures:

- `up`: how long the boon was on the player.
- `self`: how long the player kept it up on themself.
- `group`: how long the player kept it up on subgroup mates, per target, averaged as axilog does (the ms on each other squad player of the same subgroup in this fight, added up and divided by how many there are).
- `squad`: the same over every other squad player in this fight, per target, averaged as axilog does.

The targets are the squad players (with a subgroup) who took part in this fight's combat, other than the player; the local player always counts. With no targets, `group` or `squad` is 0. After the target count changes, a last-N-seconds window's `group` and `squad` read low for up to N seconds.

Intensity boons (Might, Stability) are measured in stacks: stack-milliseconds. The numbers follow axilog's boon simulator.

A table shows the other boons as percentages. With its **Percentages** option on Red to green (off by default), each one is coloured by its value: red at 0%, green at 100% and over, as in arcdps's boon table. Columns shown as a share (`%`) are coloured the same way. Might and Stability stacks stay plain.

Allowed because: fight outcome, how long a boon was up and who applied it.

| Boon | Id | Measures |
| --- | --- | --- |
| Might | `740` | uptime, self, group, squad |
| Fury | `725` | uptime, self, group, squad |
| Quickness | `1187` | uptime, self, group, squad |
| Alacrity | `30328` | uptime, self, group, squad |
| Protection | `717` | uptime, self, group, squad |
| Regeneration | `718` | uptime, self, group, squad |
| Vigor | `726` | uptime, self, group, squad |
| Aegis | `743` | uptime, self, group, squad |
| Stability | `1122` | uptime, self, group, squad |
| Swiftness | `719` | uptime, self, group, squad |
| Resistance | `26980` | uptime, self, group, squad |
| Resolution | `873` | uptime, self, group, squad |
| Superspeed | `5974` | uptime, self, group, squad |

## Never offered

- Gear and its stats.
- Builds: traits, skills on the bar and templates.
- Cooldowns.
- Anything ArenaNet disallows.
