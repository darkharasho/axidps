---
name: axidps-plugin
description: Scaffold, write and check an axidps overlay plugin (a folder with axidps-plugin.json plus plain HTML/JS windows that use the /_sdk/axidps.js SDK). Use this whenever someone wants to make, start, extend or fix an axidps plugin or overlay window for Guild Wars 2, for example a DPS card, a squad list, boon tracker, log uploader, commander marker, minimap or position readout, even if they don't say "plugin" or "scaffold", and whenever they ask which axidps permission, event or manifest field to use.
---

# axidps plugin

An axidps plugin is a folder of plain HTML, CSS and JavaScript with a manifest,
`axidps-plugin.json`. There is no build step and no npm. Each plugin adds 1–4 windows to the
in-game overlay; each window is a sandboxed iframe that loads one HTML file and talks to axidps
only through the SDK served at `/_sdk/axidps.js`.

## Where the reference lives

The rules below are enough for most plugins. When you need an exact field, event value or
limit, read the docs instead of guessing. In the axidps repo they are local; elsewhere, fetch
them from GitHub:

| Doc | Local | Online |
| --- | --- | --- |
| Guide: manifest, limits, preview, installing | `docs/plugins/README.md` | https://github.com/darkharasho/axidps/blob/main/docs/plugins/README.md |
| API overview: every member at a glance, versioning | `docs/plugins/api.md` | https://github.com/darkharasho/axidps/blob/main/docs/plugins/api.md |
| API: the SDK (events, settings, window, notices, helpers like `specIcon`/`buffIcon`) | `docs/plugins/api/sdk.md` | https://github.com/darkharasho/axidps/blob/main/docs/plugins/api/sdk.md |
| API: `fight`, `combat`, `players` feeds and saved logs | `docs/plugins/api/fight-feeds.md` | https://github.com/darkharasho/axidps/blob/main/docs/plugins/api/fight-feeds.md |
| API: `squad`, `position`, `game`, `wvw`, `build` feeds | `docs/plugins/api/game-feeds.md` | https://github.com/darkharasho/axidps/blob/main/docs/plugins/api/game-feeds.md |
| API: hotkeys, channels, GW2 API tokens | `docs/plugins/api/hotkeys-channels-gw2api.md` | https://github.com/darkharasho/axidps/blob/main/docs/plugins/api/hotkeys-channels-gw2api.md |
| API: `textures`, `world` (and layers), `files` | `docs/plugins/api/world-and-files.md` | https://github.com/darkharasho/axidps/blob/main/docs/plugins/api/world-and-files.md |
| API: theming (CSS variables, body classes) | `docs/plugins/api/theming.md` | https://github.com/darkharasho/axidps/blob/main/docs/plugins/api/theming.md |
| The AxiDPS tenets: what a plugin may and may not do in a fight | `docs/tenets.md` | https://github.com/darkharasho/axidps/blob/main/docs/tenets.md |
| Permissions, sandbox, trust, dev passes | `docs/plugins/permissions.md` | https://github.com/darkharasho/axidps/blob/main/docs/plugins/permissions.md |
| Boon ids and how boons are measured | `docs/custom-windows-stats.md#boons` | https://github.com/darkharasho/axidps/blob/main/docs/custom-windows-stats.md#boons |
| A small complete example | `docs/plugins/example/` | https://github.com/darkharasho/axidps/tree/main/docs/plugins/example |

Read the API section for each feed the plugin uses before writing code that reads its fields;
the feeds are detailed and field names matter (`dps`, not `DPS`; `prof` is a number 1–9 in
`fight` and `squad` but a name in `players`).

## 0. Check the idea against the AxiDPS tenets

Before anything else, ask these about what the plugin would show or do while the player is in
a fight (`docs/tenets.md` has the full text and examples):

1. **Does it tell you to act right now?** An alert, sound, voice, flash, toast, colour change or
   countdown that fires on something in the fight and nudges the player to re-apply a boon,
   dodge, move, cleanse or press a skill.
2. **Does it show something you couldn't otherwise see?** Other subgroups' boons, the exact
   time left on a buff, other players' cooldowns, hidden buffs.
3. **Does it show the enemy's make-up during the fight?** Live enemy classes, specs, positions or
   cooldowns. A live count of how many is fine.
4. **Does it play for you?** A rotation helper during real fights, timers on enemy casts, input
   on the player's behalf. A practice tool used out of combat (training golem, a recorded log)
   is fine.
5. **Would a player without it be worse off in that fight?**

If any answer is yes, don't build that part. Say which question it fails and offer the nearest
version that passes, then build that if the person agrees. Usually that means:
- an alert becomes a plain display the player reads when they choose (no toast, sound or colour
  flip when something drops);
- a countdown becomes on/off, the way the game's own UI shows it;
- squad-wide or enemy data becomes a recap shown after the fight (`fight.active === false`);
- data about other subgroups narrows to the player's own subgroup.

A plugin that breaks a tenet won't pass review and would be revoked later, so this is not a
matter of taste. Don't add a setting that turns the forbidden behaviour back on.

## 1. Work out what the plugin needs

From the request, decide before writing files:

- **What it shows or does**, and how many windows (usually one). A settings-only page can be a
  hub page (`"in": "hub"`).
- **The fewest permissions that do it.** Each one is a line the player has to accept, and any
  deeper one means the plugin won't load for anyone until it is verified. Prefer basic.

| Permission | Level | Use it for |
| --- | --- | --- |
| `fight` | basic | The meter feed, 3 seconds late: squad damage, DPS, support, healing, boons, timeline, Details. Most plugins need only this. |
| `fight-live` | deeper | The same feed as it happens, instead of `fight`. Only for a plugin that really needs it now (a live meter); recaps, logs and stats pages don't. Needs review against the tenets. |
| `squad` | basic | Who is in the squad or party, groups, commander, up/down/dead, between fights too. No positions. |
| `game` | basic | What the game is doing: map and mode (WvW, PvP, PvE), loading screen, map open, typing in chat, in combat, mount, UI size and scale, screen size, your character's name and instance (shard). No positions. |
| `gw2api` | basic | The player's account from the GW2 API through a limited one-hour subtoken (`axidps.gw2api.token()`); list the API permissions in `gw2api` and `api.guildwars2.com` in `network`. |
| `wvw` | basic | Who owns each WvW objective on your map and when it flipped, live from the game (no GW2 API lag). axidps 1.0.25+. Your carried supply and your own team's slotted tactics with their cooldowns: 1.1.5+. |
| `combat` | deeper | Raw event stream (strikes, condi ticks, heals, buffs, casts, downs) involving the squad. |
| `logs` | deeper | The `.zevtc` logs saved this session, and their bytes (e.g. uploading to a log site). |
| `position` | deeper | Your position, facing, camera, map, whether the map is open; with `squad`, squad mates and squad markers. |
| `build` | deeper | Your own profession, specializations and traits, skill bar, weapon set and equipped gear, as GW2 API ids. |
| `world` | deeper | Draw markers over the game world (over you, a point, the commander or a squad mate with `squad`), and layers of icons and trails (`axidps.world.layer(name)`; textures and `.trl` files from `files`). |
| `enemies` | deeper | Anonymous team and spec of everyone around you. |
| `files` | deeper | A folder on the player's PC for the plugin, up to 1 GB (`axidps.files`: download from `network` hosts, import, list, read, write, remove; `.taco`/`.zip` read like folders). List every host a download goes through, redirects included. Window URLs `/_files/<path>` load them. |
| `textures` | deeper | Restyle the game's commander tags, markers and target icons. |

`cursors` and `outline` are for built-in plugins only; never use them. Any other name makes
the manifest invalid.

- **Network hosts**, only if it talks to the internet: exact public host names in `network`
  (`"dps.report"`, `"*.example.com"`), HTTPS on 443 only. Redirects are not followed, so use the
  final URL.
- **Hotkeys**, if the player should be able to trigger something by key: `hotkeys` in the
  manifest (`[{"id", "name", "default", "passThrough"}]`, up to 8, `default` like `"Ctrl+Shift+T"`);
  the player binds them in the hub, and the windows get `axidps.on("hotkey", h => h.id)`. No
  permission. The game sees a bound key only when its hotkey is `passThrough: true` (for a key
  that means something in the game, like F for interact).
- **Talking to other plugins**: list channel names in `channels` (`["yourname.timers"]`); then
  `axidps.send(name, data)` and `axidps.on("channel", m => m.channel/m.from/m.data)`. Only
  plugins naming the same channel hear it; never relay deeper-permission data on one.
- **Notices, sounds, clipboard** need no permission: `axidps.toast(text, "info"|"good"|"bad")`,
  `axidps.sound("ping"|"alert"|"done"|"error"|"sounds/x.wav")` (16-bit PCM WAV) and
  `await axidps.copy(text)` (only from a click handler). axidps rate-limits them, and the
  player can turn notices and sounds off. Use them for the plugin's own events (an upload
  finished, a setting couldn't be saved, a recap is ready), never for something that happened
  in the fight: that is a prompt to act (tenet 1). axidps drops them while the player is in a
  fight, so send them after it ends.
- **Player options** the hub's cog should show: `toggle`, `choice` or `number` only (there is no
  text input: the overlay gets clicks but no keys).

If the plugin needs a deeper permission, tell the user plainly: it will show "Needs
verification" and load nothing until it is either approved in the axidps-plugins registry or
the author has a developer pass (`axidps plugin dev-key`, then send the public key and GitHub
login to the axidps owner, `darkharasho`, who signs the pass; it works in developer mode only and
not for store installs).

## 2. Create the folder

```
<plugin-folder>/
  axidps-plugin.json
  <window>.html
  <window>.js
```

Start from the templates next to this file and adapt them. Name each window's files after it
(the templates' `main.html`/`main.js` become e.g. `uptime.html`/`uptime.js`, and `entry` and
the `<script src>` follow), and remove template comments that no longer apply:

- `assets/axidps-plugin.json`: the manifest
- `assets/window.html`: loads the SDK, then the window's script
- `assets/window.js`: a `fight` window (settings, the feed, title bar status, empty state).
  For a window without `fight`, drop `fightStatus`/`emptyText` and write its own waiting text.

Manifest rules that `axidps plugin check` enforces:

- `id`: 3–48 characters of `a-z 0-9 . -`, conventionally `<author>.<name>` (e.g.
  `jo.boon-board`). It must not match a bundled plugin (`axidps.*`).
- `name`, `version` (semver like `1.0.0`) and `"api": 1` are required; `author` is optional.
- `summary` (optional, at most 40 characters) is the line under the plugin's name in the hub's
  sidebar, like `"Squad boon timers"`. Write one.
- `windows`: 1–4, each with `id` (`a-z 0-9 -`), `title` and `entry` (the HTML path). Optional:
  `description`, `icon` (one of `chart users shield swords activity x grid layers sliders plug
  download columns plus`), `open`, `place` (`beside-meter` or `below-meter`), `in`
  (`overlay` or `hub`), `popout`, `popup` (a centred pop-up that clicks pass through, shown with
  `axidps.window.show()`; one per plugin; axidps 1.0.12+; hover reaches it, so it can draw
  tooltips, axidps 1.2.12+; `axidps.window.place(x, y)` moves
  it to game-screen pixels, e.g. over the game's own UI, axidps 1.0.25+), `wvw` (`true`: starts
  set to Only in WvW, hidden off WvW maps and Armistice Bastion; use it for WvW-only windows;
  axidps 1.2.4+), `rows` (`true`: the window draws player rows; its page gets Rows before scroll
  and Compact rows and its `look` carries that window's own `rows`/`compact`, so cap rows with
  `look.rows`; axidps 1.7.19+), `settings` (at most 16). Every window but pop-ups also gets
  Width/Height (Auto or Fixed) on its page; the body gets `axidps-fixw`/`axidps-fixh` then.
- `cursors` (optional, at most 64): `.cur`/`.png` paths inside the folder; the Cursors page lists
  them under the plugin's name for the player to pick (a cursor pack). No permission needed. A
  plugin with `cursors` may have `"windows": []`. axidps 1.2.12+.
- `themes` (optional, at most 8) and `fonts` (optional, at most 4): a theme pack. `themes` are
  `.json` theme files, `fonts` are `.woff2`/`.ttf` files a theme can name as its `font` (by file
  name without the extension). Both need `"api": 2`, not `1`, and no permission. A theme-only
  pack has `"windows": []`, no permissions and no network, so it runs no code (the Marketplace
  says "No code: themes only"). To scaffold one, copy `docs/plugins/theme-example/`, change the
  manifest `id` and the theme's `id` and `label`, and edit the colours; the theme file keys,
  ranges and the contrast floor are in the Theme packs section of `docs/plugins/README.md`.
  `axidps plugin check` prints a `problem:` for each thing that stops the pack loading (a
  colour that is too dim, a missing key) and a `warning:` for what is ignored or adjusted.
- A setting is `{key, type, label, default}`, plus `options` for `choice` and `min`/`max`
  (and optional `step`) for `number`. Keys are `a-z 0-9 -`.
- The manifest is at most 64 KB. The folder may not have a top-level `_sdk` folder (`_logs` and `_files` are served by axidps too).

## 3. Write the window

### The feeds in brief

Read the feed's section in `api/fight-feeds.md` or `api/game-feeds.md` before using its fields;
this is only a map:

- `fight`: `{state, cleared, fight: {duration_ms, map}, players: [...], ...}` (so the length
  is `feed.fight.duration_ms`). Each player has `name`, `account`, `prof` (1–9), `spec`, `me`,
  `dps`, damage, support and healing fields, and `boons`:
  `{"<boon id>": [up, self, group, squad]}` in ms. Uptime % is `up / duration_ms * 100`; for
  Might (`740`) and Stability (`1122`) the same division is average stacks. Common ids:
  Quickness `1187`, Alacrity `30328`, Fury `725`, Protection `717`, Aegis `743`, Resistance
  `26980`, Superspeed `5974` (all in `custom-windows-stats.md#boons`).
- `squad`: `{members: [{name, account, prof, spec, group, me, commander, here, state, role,
  ready}], commander, ready_check}`; `role` is commander/lieutenant/member/invited/applied.
- `position`: `{map, avatar: {pos, front}, camera: {pos, front, fov}, map_open}`, plus
  `squad: [{account, me, pos}]` and `markers` with `squad`. Fov is in radians.
- `build`: `{profession, specializations: [{id, traits}], skills: {heal, utilities, elite,
  weapon, profession}, weaponSet, underwater, equipment: [{slot, id, stats, upgrades,
  infusions}]}`, or `null` without a character. GW2 API v2 ids and names; look them up on
  `api.guildwars2.com` (`/v2/skills`, `/v2/traits`, `/v2/items`, ...; needs that host in
  `network`). Empty skill and trait places are `null`. Only your own build.
- `game`: `{map, type, mode, in_world, map_open, typing, combat, mount, ui_size, ui_scale,
  screen: {w, h}, character, shard}`, sent when any of it changes.
- `wvw`: `{map, you: {team, colour, world, supply}, worlds: {red, blue, green}, objectives:
  [{id, owner, team, progress, flipped_at, tactics?}]}` or `null` off WvW. `you` (null until
  known) is your own team, `supply` the supply you carry (null until known; 1.1.5+),
  `worlds` the matchup's world ids (each null until known; axidps 1.1.4+). `tactics` (1.1.5+)
  is only on your own team's objectives: `[{slot, upgrade, ready_at}]`, `ready_at` Unix ms when
  the cooldown ends or null = ready; missing = not known. `id`
  is the GW2 API's `"<map>-<objective>"`, `owner` `"red" | "blue" | "green" | null`,
  `flipped_at` Unix ms of a flip seen live (null otherwise; use `/v2/wvw/matches`
  `last_flipped` for older ones). Lists only objectives the game has mentioned since the map
  loaded.
- `combat`: batches of raw events (strikes, condi, heals, buffs, casts, states, and `target`
  when your target changes, and `siege` when your squad or an ally places WvW siege, 1.7.17+);
  `logs`: the saved logs and a way to read their bytes.

Feeds join on `account`: position rows carry no names, so look each one up in the latest
`squad` feed's `members` (keep the latest value of each feed in a variable and redraw from
both).

### Pitfalls

The things that trip plugins up, and why:

- **Load the SDK first, from `/_sdk/axidps.js`.** The overlay serves the copy that matches the
  player's axidps; a bundled copy would drift out of date.
- **Listen with `axidps.on(type, fn)`.** A handler added late still gets the latest value at
  once (except `combat` and `hotkey`, which are streams of new events). Feeds are `null` until core sends
  one, and `fight` has `cleared: true` with no players after Clear fight, so handle both.
- **Check newer features before using them**, so the plugin still loads on an older axidps:
  `(axidps.events || []).includes("squad" | "combat" | "logs" | "position" | "build" | "game" | "wvw" | "hotkey")` for events,
  `typeof axidps.world === "object"`, `typeof axidps.window.toggle === "function"`. Show a
  short "needs a newer axidps" message instead of failing.
- **Style with the theme's CSS variables** (`--text`, `--title`, `--dim`, `--faint`, `--accent`,
  `--accent-hi`, `--good`, `--bad`, `--raise`, `--line`, `--r`, `--fs`, `--rh`, ...) and never set a page
  background: the window draws it, with the player's opacity. Scale fixed pixel sizes with
  `calc(16px * var(--text-scale))`, or the `look` event's `textScale`. This is what makes the
  window match all seven themes and the text size setting.
- **Let the window size itself.** `autoSize` is on by default and follows `<body>`; set a
  `min-width` in CSS rather than calling `resize`. Windows are 40–1000 px each way.
- **Escape anything from the feeds before putting it in HTML** with `axidps.esc(s)`, or use
  `textContent`. Character and account names come from other players.
- **Store state with `axidps.settings`** (at most 16 KB of JSON per window). There is no
  `localStorage`, cookies, IndexedDB, `alert`, popups, forms, workers or nested frames in the
  sandbox. When saving, keep keys the hub's cog owns:
  `axidps.settings.set({...axidps.settings.get(), mine: 1})`.
- **Use the helpers** instead of rewriting them: `axidps.fmt(n)` for numbers, `axidps.clock(ms)`,
  `axidps.profColor(prof)`, `axidps.specIcon(spec)` (`specIcon(spec, "svg")` for a sharp, large icon), `axidps.buffIcon(id or name)` for a boon/condition SVG (`axidps.BUFFS` lists the 26 covered), `axidps.fightStatus(feed)` for the
  title bar status, `axidps.emptyText(feed)` for an empty window.
- **Report problems with `console.warn`/`console.error`**; they go to the axidps log as
  `plugin <id>: ...`. `console.log` does not.
- **Positions** (`position`, `world`) are metres on MumbleLink's axes: `x` east, `y` up,
  `z` north. A top-down map plots `x` against `z`.
- **Keep handlers light.** `position` can come 20 times a second: store the value and redraw
  at most every 50–100 ms (a `setTimeout` that is only armed when none is pending). A frame that
  blocks for 5 s shows "not responding".
- **World markers** can be set any time after the SDK loads (e.g. from the `settings` handler)
  and stay while the plugin is enabled, window open or not; call `world.set` again when they
  change, not on every position update. They aren't drawn while the world map is open.
- **World layers** (`axidps.world.layer(name)`) are for packs of many icons and trails: `set({map, icons,
  trails})` for the current map (set again on a map change), `hide`/`show` by id. Prefer trail
  `file` (a `.trl`) over inline `points`. See `docs/plugins/api/world-and-files.md`.

## 4. Check it

Run these and fix what they report before saying the plugin is done:

```
axidps plugin check <plugin-folder>
axidps plugin preview <plugin-folder>
```

`check` prints `ok: <id> <version>` or one `problem: <field>: <what>` line per problem.
`preview` serves the plugin at `http://127.0.0.1:8711/index.html?demo` with a sample fight
that keeps going, reloads on save and applies the same Content-Security-Policy as the game.
Add `&theme=frost` (or another theme) to the URL to check theming; `--no-open` skips opening a
browser and `--port <n>` picks another port. The plugin's own files are at
`/plugins/<id>/<path>`.

The demo plays only the `fight` feed. For a plugin built on other feeds, still run the preview:
it shows script errors, theming and the waiting state (the other feeds stay `null`). Then test
the rest in the game, and say so in your report.

If `axidps` isn't on the PATH:

- Windows: `"%LOCALAPPDATA%\Programs\axidps\axidps.exe" plugin check <folder>`
- In an axidps checkout: `cargo run -p axidps-app -- plugin check <folder>`. For `preview`,
  also pass the overlay from the source tree:
  `cargo run -p axidps-app -- plugin preview <folder> --page apps/axidps-overlay/page --sdk apps/axidps-overlay/sdk`

If you can't run the CLI at all, say so and list the manifest rules you checked by hand.

## 5. Try it in the game

Link the folder into the player plugins folder so edits show up without copying:

```
# Windows (cmd)
mklink /D "%APPDATA%\axidps\plugins\<name>" C:\path\to\<plugin-folder>
# Linux
ln -s /path/to/<plugin-folder> ~/.config/axidps/plugins/<name>
```

Then in the hub: click the plugin under the sidebar's Plugins and turn it on. Turning on
Developer mode (Software update, then Advanced) makes windows reload on save, shows a red error count in the title bar and
adds a Reload button. The log is `%APPDATA%\axidps\axidps.log` on Windows and
`~/.config/axidps/axidps.log` on Linux.

## 6. Publishing (when asked)

Plugins are published with a pull request to
https://github.com/darkharasho/axidps-plugins (see its `docs/publishing.md`). Basic-only plugins
are listed as unverified once their checks pass. The pull request adds a registry entry,
`plugins/<id>.json`, in that repo; `verify` and `elevated` go there, not in
`axidps-plugin.json`. `elevated` is required: the deeper permissions the manifest asks for, or
`[]`. For deeper permissions, also set `"verify": true`, and explain each deeper permission and network host in the plugin's
README, since the owner reviews against `docs/verification.md` there.

Each plugin gets its own store page showing the plugin's `README.md`, plus a thumbnail and
screenshots when the registry entry lists them:
- `"thumbnail": "media/thumb.png"`
- `"screenshots": ["media/shot1.png", ...]` (at most 6)

These are paths in the plugin's repo, or links to files in it. The registry fetches them at the
newest version's tag and pins each file by hash. They must be png, jpg, webp or gif, at most 2 MB
each; the README must be at most 256 KB. README images that are paths in the repo show on the
page (at most 12). Images from other sites are left out, and so is raw HTML in the README; links
show where they go but don't open.

## When you finish

Tell the user what you made: the folder, each window and what it shows, the permissions and
hosts it asks for (and whether any need verification or a dev pass), the result of
`axidps plugin check`, how to try it (`plugin preview`, or the link + Enable steps), and anything
you left out or changed because of the tenets.
