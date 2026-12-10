# AxiDPS tenets

AxiDPS and every plugin in its store follow the same few rules about what an overlay may do in a
fight. They come from the conventions the Guild Wars 2 addon community has kept for years and
from what ArenaNet has said about third-party tools. The idea behind all of them: nobody should
feel they have to install an addon to play on the same terms as everyone else.

These rules apply to AxiDPS's own windows, to our plugins and to every plugin that asks for
verification. A plugin that breaks one isn't approved, and one that is found breaking one later
is revoked (see [Reporting a plugin](#reporting-a-plugin)).

## The questions

Ask these about anything that shows up while you play. If the answer to any of them is yes, it
doesn't belong in AxiDPS.

1. **Does it tell you to act right now?** An alert, sound, voice, flash, toast, colour change or
   countdown that fires because something happened in the fight and tells you, or nudges you,
   to do something: re-apply a boon, dodge, move out, cleanse, press a skill or the special
   action key.
2. **Does it show you something you couldn't otherwise see?** Information the game's own
   interface (and arcdps) doesn't give you: another subgroup's boons, the exact time left on a
   buff, someone else's cooldowns, hidden buffs, enemies you can't see.
3. **Does it show you the enemy's make-up during the fight?** Which classes or specs the enemy
   brought, who is in their squad, where they are or what they have ready. How many enemies
   there are is fine live; what they are waits until the fight ends.
4. **Does it play for you?** Pressing keys, moving the mouse, aiming or casting on your behalf,
   or reading anything from the game that AxiDPS doesn't give a plugin.
5. **Would a player without it be worse off in that fight?** If the honest answer is yes, think
   again, even when questions 1 to 4 are a no.

## What is fine

- **Stats and uptime tables.** Damage, healing, boon uptime, strips and cleanses for you, your
  subgroup and your squad, the way arcdps shows them.
- **Your own state.** Your own boons and conditions as the game shows them, your own build and
  rotation stats, your own cooldowns.
- **Your subgroup as the party view shows it.** Whether a squad mate in your own subgroup has a
  boon, not how long it has left.
- **Anything after the fight.** Recaps, logs, death recaps, breakdowns of both teams, session
  totals.
- **Things the game already tells you.** Objective timers, commander tags, downed squad mates,
  your team's WvW upgrades.
- **Markers you chose.** World markers, trails and cursor packs the player set up or turned on,
  each of which can be turned off.
- **Practice tools.** A rotation trainer or a skill-order guide used out of combat, on a training
  golem or against a recorded log.
- **Looks.** Themes, icons, cursors and layout.

## What isn't

| Not allowed | Why |
|---|---|
| "Stability down" alerts, voices or sounds when a boon drops | Tells you to act right now |
| A countdown in tenths of a second on a boon or buff | More than the game shows you |
| Stability or other boons for subgroups other than your own | More than the game shows you |
| Squad mates' skill cooldowns ("Veil ready in 12 s") | More than the game shows you |
| "Press special action key now", "dodge", "move out of the red circle" | Tells you to act right now |
| A rotation helper that shows the next skill to press during a real fight | Plays the game for you |
| Live enemy make-up ("6 Firebrand, 4 Scourge") or positions | The enemy's make-up during the fight |
| Timers on enemy casts or cooldowns | The enemy's make-up during the fight, and tells you to act |
| Pressing keys or casting for you | Plays the game for you |

## How AxiDPS holds to them

- **Permissions.** A plugin gets nothing by default. Combat events, positions and enemy data are
  deeper permissions that only load once the plugin is verified. See
  [Permissions and trust](plugins/permissions.md).
- **Fight numbers come 3 seconds late.** Plugins get the fight numbers 3 seconds late, like
  arcdps's delayed API, so they can't be turned into a prompt to act. Getting them as they
  happen is a permission of its own, `fight-live`, given only after review.
- **No notices or sounds in a fight.** While you're in a fight, AxiDPS drops every plugin's
  notices and sounds, whoever reviewed it.
- **Review.** Every plugin that asks for a deeper permission is reviewed against these questions
  before it's approved, and again whenever it asks for more.
- **Developer passes.** Even a developer can't use deeper permissions in their own plugin
  without a signed pass, and each pass runs out after 90 days.
- **Revocation.** A plugin, or one version of it, can be revoked. AxiDPS then stops loading it on
  every player's machine, within the hour even if it's running, and its card says why.

## Reporting a plugin

If a plugin in the store breaks one of these, open an issue on
[axidps-plugins](https://github.com/darkharasho/axidps-plugins/issues) or tell us on
[Discord](https://discord.gg/UjzMXMGXEg). Say which plugin and what it does in a fight. We'll ask
its author to change it, and revoke it if it can't be fixed.

## Writing a plugin

Run your idea past the questions above before you start. The
[`axidps-plugin` skill](https://github.com/darkharasho/axidps/blob/main/.claude/skills/axidps-plugin/SKILL.md)
does this for you, and the
[verification checklist](https://github.com/darkharasho/axidps-plugins/blob/main/docs/verification.md)
checks the same things at review.
