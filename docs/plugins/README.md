# Writing axidps plugins

This guide is for people who want to add their own windows to the axidps overlay. It covers
how to build and test a plugin, the manifest and the limits. The [API reference](api.md) and
[Permissions and trust](permissions.md) have the rest. Before you start, read the
[AxiDPS tenets](../tenets.md): what a plugin may and may not do in a fight.
The example plugin in [`example/`](example/) is walked through below. The bundled Performance
window in `apps/axidps-overlay/plugins/` is a plugin too, built on the same public API.

## What a plugin is

A plugin is a folder of plain HTML, CSS and JavaScript with a manifest, `axidps-plugin.json`.
There is no build step. Each plugin adds one to four windows to the in-game overlay. Each
window is a sandboxed frame that loads one of your HTML files. Your page talks to axidps only
through the plugin SDK, `axidps.js`. Through it you get the live fight data (if you ask for it),
the player's theme, and a small settings store, and you can set the window's title and status.

The player installs a plugin by putting its folder in their plugins folder, then turns it on
from the hub: it shows in the Marketplace and in the sidebar's Plugins. Its page there shows
what the plugin asks for, and nothing loads until the player turns it on. A cursor or theme pack
with no windows and no permissions asks for nothing, so it is on as soon as it's there and has
no page of its own (see [Cursor packs](#cursor-packs) and [Theme packs](#theme-packs)).

## Developing

### With Claude Code

The repo has a [Claude Code](https://claude.com/claude-code) skill that scaffolds a plugin for
you: [`.claude/skills/axidps-plugin`](../../.claude/skills/axidps-plugin/SKILL.md). It picks the
fewest permissions that do the job, writes the manifest and windows from templates, and runs
`axidps plugin check`. In a checkout of this repo it is there already; to use it in your own
plugin's folder, copy the `axidps-plugin` folder into `~/.claude/skills/`. Then ask for the
plugin you want, for example "make an axidps plugin that shows my quickness uptime".

### Check the manifest

```
axidps plugin check <folder>
```

This prints `ok: <id> <version>` and exits 0, or prints one `problem: <field>: <what is wrong>`
line for every problem and exits 1.

### Preview in a browser

```
axidps plugin preview <folder>
```

This serves the overlay page, the SDK, the bundled plugins and your plugin on
`http://127.0.0.1:8711/index.html?demo` and opens it in your browser. The page plays a sample
fight that keeps going, and your plugin's windows start open and enabled. When you save a file
in your plugin folder, its windows reload. Your plugin gets the same Content-Security-Policy as
in the overlay, so anything it blocks there is blocked here too.

Options: `--port <n>` (default 8711), `--no-open` (don't open the browser). The page takes the
demo's own options after `?demo`: `&theme=frost` (any theme id, see [Theming](api/theming.md)) and
`&edit` (arrange mode).

### Work in the game

Put your plugin in the player plugins folder (see [Installing](#installing)). While you work on
it, it is easiest to link the folder to your checkout instead of copying it:

```
# Linux
ln -s ~/src/my-plugin ~/.config/axidps/plugins/my-plugin
# Windows (cmd)
mklink /D "%APPDATA%\axidps\plugins\my-plugin" C:\src\my-plugin
```

The plugin folder itself may be a link. Links *inside* the folder that point outside it are not
served.

### Developer mode

Turn on Developer mode in the hub: Software update, then Advanced. As the hub says, "The
overlay restarts to switch it." Developer mode changes how fast you see your work, never what a plugin may do: the
sandbox, the Content-Security-Policy and the permissions stay the same. With it on:

- **Reload on save.** The overlay checks the player plugins folder every 250 ms. Once a
  plugin's files have been still for 200 ms, its windows reload (within about a second of the
  save) and keep their position, open state and settings. If you changed the manifest, the list
  is read again first. If the manifest now asks for more than the player allowed, the plugin is
  switched off until they turn it on again. A plugin folder with more than 2000 files is not
  watched.
- **Error counts.** A plugin window's title bar shows a red count of the errors its frame logged
  since it last loaded. Hover it to see the last 5.
- **Reload.** Each enabled player plugin's page in the hub gets a Reload button, for changes the
  watcher can't see (on a network share, for example).
- **Developer tools.** Turn on Developer tools, under Developer mode, and the overlay runs
  Servo's developer-tools server on `127.0.0.1:6080` (this machine only). In Firefox, open
  `about:debugging`, add `127.0.0.1:6080` as a network location and connect. You can then
  inspect your frames, use the console and set breakpoints. While the server runs, Servo's
  debugger keeps every script the overlay runs, and the live numbers reach the page as scripts,
  so the overlay's memory grows the whole session (gigabytes over an evening of WvW). Turn it off
  when you're done. Switching it restarts the overlay.

### Developer passes

To try deeper permissions on your own unverified plugin, ask for a developer pass: see
[Developer passes](permissions.md#developer-passes).

To let a few people try a plugin before it is public, list it in the store as hidden, or
publish a version as a preview. Only [store testers](permissions.md#store-testers) see those.

### The log

`console.warn`, `console.error`, uncaught errors and unhandled promise rejections in your frame
go to the axidps log as `plugin <id>: <message>`. `console.log` does not. Each line is cut to
500 characters on one line. About 20 lines a second are kept per plugin; past that, lines are
dropped and one `… N lines dropped` line says how many.

Where the log is:

- **Windows:** `%APPDATA%\axidps\axidps.log` (the previous one is `axidps.log.1`).
- **Linux:** `~/.config/axidps/axidps.log`, or the terminal if you started axidps from one. If
  you run the overlay as the `axidps-overlay` systemd user unit (a source install), use
  `journalctl --user -u axidps-overlay`.

## The example: "Your DPS"

[`example/`](example/) is a small window that shows your own DPS in large type:

- `axidps-plugin.json` names one window, `card`, with the `fight` permission so it gets the live
  feed.
- `card.html` loads the SDK with `<script src="/_sdk/axidps.js"></script>`, then `card.js`. Its
  styles use the theme's CSS variables (`--title`, `--dim`), so it matches every theme.
- `card.js` listens to `fight`: it finds your row (`me: true`), shows its `dps` with
  `axidps.fmt`, and sets the title bar status from `axidps.fightStatus(feed)`.
- It listens to `look` to draw the number at the player's text size (`textScale`).
- Clicking the number switches between big and small. The choice is saved with
  `axidps.settings.set({big})` and comes back through the `settings` event the next time the
  window loads.
- The window sizes itself to its content; the code never sets a size.

Try it with `axidps plugin preview docs/plugins/example`.

## The folder and manifest

```
my-plugin/
  axidps-plugin.json
  card.html
  card.js
  ...any other files: CSS, images, fonts
```

The folder's name doesn't matter; the manifest's `id` does. The folder may not have a top-level
`_sdk` folder (that path is the SDK's); `_logs/` and `_files/` are served by axidps too. Paths are case-sensitive on Linux.

`axidps-plugin.json` (at most 64 KB):

```json
{
  "id": "example.your-dps",
  "name": "Your DPS",
  "version": "1.0.0",
  "author": "axidps",
  "api": 1,
  "permissions": ["fight"],
  "network": [],
  "windows": [
    {"id": "card", "title": "Your DPS", "entry": "card.html", "description": "your DPS, big",
     "icon": "chart", "open": true, "place": "beside-meter"}
  ]
}
```

| Field | Required | Rules |
| --- | --- | --- |
| `id` | yes | 3–48 characters of `a-z 0-9 . -`. Unique: if your id is the same as a bundled plugin's, yours is ignored (the log says so). |
| `name` | yes | Shown in the hub's sidebar and on the plugin's page. |
| `summary` | no | At most 40 characters on what the plugin does, like `"Your DPS, big"`. The hub's sidebar shows it under the name. Without it the sidebar shows the start of your store description, cut to fit. Older versions of axidps ignore it. |
| `icon` | no | Your plugin's icon in the hub, by name: one of the [plugin icons](icons.md), like `"alarm-clock"`. It's your tile in the sidebar, on your plugin's page and in the store. Without it the hub uses your first window's icon. Older versions of axidps ignore it. |
| `accent` | no | Your plugin's colour in the hub, as `"#rrggbb"`: its tile in the sidebar and on its page. Without it the hub picks one from your plugin's id. Older versions of axidps ignore it. |
| `version` | yes | A semantic version, like `1.0.0`. |
| `author` | no | Shown on the plugin's page in the hub. |
| `api` | yes | The plugin API version it's written for: `1`, or `2` for a pack with `themes` or `fonts`. A number newer than this axidps loads lists the plugin as "needs a newer axidps"; one it no longer loads, as "made for an older axidps". Neither loads. See [API versions](#api-versions). |
| `permissions` | no | A list from `fight`, `squad`, `game`, `gw2api`, `wvw` (basic) and `enemies`, `textures`, `combat`, `logs`, `position`, `world`, `build`, `files` (deeper), and `outline`, `cursors` (built in only). Any other name makes the plugin invalid. See [Permissions](permissions.md). |
| `network` | no | Host names your plugin may reach over HTTPS on port 443, like `api.example.com`, or `*.example.com` for any subdomain (not the bare domain). No scheme, port or path. Public names only: no IP addresses, no single-label names like `localhost`, no `*.com`, and nothing under `.localhost`, `.local`, `.lan`, `.internal` or `.home.arpa`. |
| `windows` | yes | 1 to 4 windows. A cursor pack (with `cursors`) or a theme pack (with `themes`) may give `[]`. |
| `cursors` | no | Up to 64 cursor files your plugin brings: paths inside the plugin folder, each a `.cur` or `.png`, like `"cursors/Cutlass Steel.cur"`. The Cursors page lists them as a set under your plugin's name, and the player picks the whole set. Needs no permission. `axidps plugin check` reports a listed file that is missing or can't be read. Versions before 1.2.12 ignore it, and refuse a plugin with no windows. See [Cursor packs](#cursor-packs). |
| `themes` | no | Up to 8 theme files your plugin brings: paths inside the plugin folder, each a `.json` file, like `"themes/ash.json"`. They show on the Appearance page under your plugin's name, and the player picks one like a built-in theme. Needs `"api": 2` and no permission. See [Theme packs](#theme-packs). |
| `fonts` | no | Up to 4 font files your themes use: paths inside the plugin folder, each a `.woff2` or `.ttf`, like `"fonts/Grenze-Bold.woff2"`. A theme names one by its file name without the extension. Needs `"api": 2`. See [Theme packs](#theme-packs). |
| `channels` | no | Up to 8 channel names (3–48 characters of `a-z 0-9 . -`) your plugin talks to other plugins on: see [Channels](api/hotkeys-channels-gw2api.md#channels). Shown on the plugin's page in the hub. |
| `gw2api` | with the `gw2api` permission | The GW2 API permissions your tokens may use: any of `account`, `builds`, `characters`, `guilds`, `inventories`, `progression`, `pvp`, `tradingpost`, `unlocks`, `wallet`, `wvw`. See [The GW2 API](api/hotkeys-channels-gw2api.md#the-gw2-api). |
| `hotkeys` | no | Up to 8 keys the player can bind for your plugin, each `{"id", "name", "default", "passThrough"}`: `id` is `a-z 0-9 -` (at most 32), `name` says what it does in the hub's Hotkeys page, `default` (optional) is the key it starts on, like `"Ctrl+Shift+K"` or `"F7"`, when no other plugin has that key, and `passThrough` (optional, `true` or `false`) lets the game get the key too. The game sees a bound key only when its hotkey is `passThrough`. Your windows get a [`hotkey` event](api/hotkeys-channels-gw2api.md#hotkeys) when it's pressed. Needs no permission. |

Each window:

| Field | Required | Rules |
| --- | --- | --- |
| `id` | yes | `a-z 0-9 -`, unique within the plugin. |
| `title` | yes | The title bar text and the window's name in the hub. |
| `entry` | yes | The HTML file, a path inside the plugin folder (`card.html`, `ui/main.html`). |
| `description` | no | A short line under the window's name on the hub's Windows page. |
| `icon` | no | One of `chart users shield swords activity x grid layers sliders plug download columns plus`. Anything else shows `plug`. |
| `open` | no | `true` to show the window until the player closes it. Default `false`: the player opens it from the hub's Windows page or the plugin's page. |
| `place` | no | Where the window first appears: `beside-meter` (default; in a row to the right of the Support window) or `below-meter`. The player can move it; its position is saved. |
| `in` | no | `overlay` (default) or `hub`. A `hub` window is drawn on the plugin's page in the hub. While the plugin is on, that page gets two tabs: **View**, with just your hub windows (each under its `title` when there are several), and **About**, with the plugin's details, settings, windows, hotkeys and notifications. Use it for a plugin that needs no window over the game, only a place to show or set things. `open` and `place` are ignored for it, it isn't listed on the Windows page, and it keeps running while the hub is closed. Its frame is about 750 px wide at the hub's full size, its height is your page's (up to 8000 px), and the hub scrolls it, so leave out your own fixed width and scroll bar under `body.axidps-page`; `resize` sets only its height. axidps versions before 0.2.0-rc.18 ignore this key and show the window as an ordinary window. |
| `popout` | no | `true` gives a hub page a **Pop out** button (while the plugin is on): the hub shrinks to just this page in a small window over the game, not dimmed, so the player can watch your changes take effect. Ignored on other windows. Versions before 0.2.0-rc.21 ignore it. |
| `popup` | no | `true` makes the window a [pop-up](api/sdk.md#pop-up-windows): centred over the game, no title bar, clicks pass through it (hover still reaches it, so it can show tooltips), hidden until your page calls `axidps.window.show()`. At most one per plugin, not with `"in": "hub"`; `open` and `place` are ignored on it. Versions before 1.0.12 ignore it. |
| `wvw` | no | `true` starts the window set to **Only in WvW**: it shows only on WvW maps and in Armistice Bastion, and hides everywhere else. The player can switch it off on the window's page. For WvW-only windows (objective timers, stability, enemy teams). Not for pop-ups or `"in": "hub"` pages. Versions before 1.2.4 ignore it. |
| `rows` | no | `true` says the window draws player rows. Its window page then has **Rows before scroll** and **Compact rows**, like a built-in table's, and your `look` event carries that window's own `rows` and `compact` instead of the player's global ones. Cap your rows with `look.rows` for it to work. Not for pop-ups or `"in": "hub"` pages. Versions before 1.7.19 ignore it. Every window (but pop-ups) also gets **Width** and **Height** (Auto or Fixed) on its page; see `axidps-fixw` and `axidps-fixh` under [the `frame` event](api/sdk.md). |
| `settings` | no | Options the player sets on the plugin's page in the hub, at most 16. See [Settings in the hub](api/sdk.md#settings-in-the-hub). |

Text the page shows (titles, names, statuses) is cut to 80 characters.

### API versions

`api` says which version of the plugin API your plugin is written for. Today that's `1` or `2`.

- **`api: 2` is `api: 1` plus content packs.** Everything an api 1 plugin can do still works. A
  plugin that brings `themes` or `fonts` must say `"api": 2`; older versions of axidps list it
  as "needs a newer axidps" and don't load it. Plugins without them can stay on `1`.

- **Within an api, changes only add.** New events, feeds, fields, calls, permissions and
  manifest keys may appear in any release; nothing is renamed, removed or changes meaning. Check
  for what you use (see [Versioning](api.md#versioning)) instead of assuming a version.
- **A breaking change gets a new api number**, and axidps keeps loading the old one beside it,
  so a plugin written for `api: 1` keeps working unchanged when `api: 2` arrives.
- **An old api is dropped only after it was deprecated**: announced in the release notes at
  least one release before the one that stops loading it. Its plugins then show "made for an
  older axidps" in the hub and the store.

## Permissions

A plugin names what it needs in `permissions` and `network`. `fight` (the live feed), `squad`
(your squad or party), `game` (your map, game mode and combat state), `gw2api` (a limited
GW2 API token) and `wvw` (WvW objective owners and flips, your supply and your team's tactics)
are basic permissions: they work for any plugin. `enemies`, `textures`, `combat`, `logs`, `position`, `world`, `build` and `files`
are deeper ones and need the plugin to be verified first. The player sees every permission on the plugin's page and allows them all when they
turn it on.

The full model (each permission, network hosts, the sandbox, how plugins get verified and
developer passes) is in [Permissions and trust](permissions.md).

## API

The SDK, events, data feeds and theming are in the [API reference](api.md). In short: load
`/_sdk/axidps.js`, listen with `axidps.on(...)`, save with `axidps.settings.set(...)`, and style
with the theme's CSS variables.

## Limits

- A window is 40–1000 px wide and 24–1000 px tall (fractions are fine). It is 240x120 until your
  page reports its first size. Size changes are applied at most 4 times a second.
- At most 4 windows per plugin. The game shows at most 16 windows at once; 2 are kept for the
  hub and Arrange, so every other window, built-in or plugin, shares 14. Past that, windows stay
  closed and the hub says so.
- Settings: at most 16 KB of JSON per window.
- A frame that hasn't answered for 5 s shows "not responding" in its title bar. The SDK answers
  for you, so this only happens when your code blocks the page (a long loop, for example).

What a frame can and can't reach is in [The sandbox](permissions.md#the-sandbox).

## Installing

Copy the plugin folder into the player plugins folder:

- **Windows:** `%APPDATA%\axidps\plugins\`
- **Linux:** `~/.config/axidps/plugins/` (`$XDG_CONFIG_HOME/axidps/plugins/` if that is set)

The overlay reads the folder when it starts (in developer mode, also whenever it changes). Then
open the plugin's page in the hub (it is in the sidebar's Plugins and in the Marketplace) and
turn it on. Its windows are listed on that page and on the hub's Windows page.

## Cursor packs

A plugin can bring cursor images for the built-in Cursors plugin, so players get them from the
store and they update and uninstall like any other plugin. List the files in `cursors`:

```json
{
  "id": "example.cutlass-cursors", "name": "Cutlass cursors", "version": "1.0.0",
  "author": "you", "api": 1,
  "cursors": ["cursors/Cutlass Steel.cur", "cursors/Cutlass Steel Glow.cur"],
  "windows": []
}
```

- The Marketplace shows up to 6 of the pack's cursors (`.cur` or `.png`) as previews.
- Use `.cur` files with an image for each size you care about (32, 48, 64, 96 and 128) and the
  hotspot on the tip. A `.png` has one image and its hotspot at the top left.
- While the plugin is on, the Cursors page lists it as a cursor set under its name. The player
  picks the whole set, and every cursor it covers changes at once. There is no manifest change:
  keep listing the files in `cursors`.
- Name each file after the cursor it replaces: Pointer, Attack, Interact, Talk, Inspect, Spirit,
  Friendly, Interact off, Text, Resize left-right, Resize up-down, Resize diagonal NE-SW, Resize
  diagonal NW-SE, Hand, Grab, Grab off, Target, Target off, Spirit blue, Rotate, Rotate friendly,
  Split, Brush and Dropper. The match ignores case, spaces, `-` and `_`, so `Interact off.cur`,
  `InteractOff.cur` and `interact-off.png` are the same cursor. A pack needn't have all 24; a
  cursor it lacks stays the game's own. A file that matches no name is ignored.
- `Pointer <word>` adds a pointer colour called `<word>` (`Pointer white.cur` is "white"). The
  plain `Pointer` file is the first colour, shown as "Standard".
- A pack where no file matches a name is pointer-only: each file is a pointer colour, named after
  the file (`Ring White.cur` is "Ring White").
- A pack with no windows and no permissions (No code) has no page, sidebar entry or switch in
  the hub: it is always on, and the player updates or removes it from its card's **…** on the
  Cursors page. Removing the picked set's pack goes back to the game's own cursors.
- A plugin with windows that brings cursors too keeps its page and switch. If it is turned off
  or removed, its set leaves the gallery and the game's own cursors come back. If it was the
  picked set, it is picked again when the plugin returns.
- A pack needs no window, but it may have one (a page to try the cursors on, say). It is then a
  plugin with a page of its own.

## Theme packs

A plugin can bring themes for the Appearance page, so players get them from the Marketplace and
they update and uninstall like any other plugin. A pack that only brings themes has no code:
give it `"windows": []`, no permissions and no network, and the Marketplace marks it
**No code: themes only**. A complete sample is in [`theme-example/`](theme-example/) (Ash).

```json
{
  "id": "example.ash-themes", "name": "Ash themes", "version": "1.0.0",
  "author": "you", "api": 2,
  "windows": [],
  "themes": ["themes/ash.json"],
  "fonts": ["fonts/Grenze-Bold.woff2"]
}
```

- `themes` lists up to 8 theme files, `fonts` up to 4 font files (`.woff2` or `.ttf`, at most
  512 KB each and 1 MB together). Both need `"api": 2`.
- While the plugin is on, its themes show on the Appearance page under its name. Nothing changes
  until the player picks one; the choice remembers which plugin it came from. A theme pack with
  no windows and no permissions has no page or switch: it is always on, and its **…** on
  Appearance has Update and Remove. Removing the pack of the theme in use goes back to Midnight.
- If the plugin is turned off or removed while its theme (or font) is in use, the windows fall back to
  Midnight. This applies to pack fonts only: a bundled font is always there. The choice is kept, and the theme comes back when the pack does.
- A pack theme styles the overlay windows only. The hub always keeps its own colours and font.
- A pack may also have windows and permissions, and may bring cursors too. It then shows under
  Plugins in the Marketplace as well, with its trust label.

### A theme file

One theme per file, at most 8 KB, as JSON. Colours are `#rrggbb`; `accent-soft` may also be
`rgba(r,g,b,a)`. No `url(...)`, `var(...)` or other CSS is accepted.

| Key | Required | Rules |
| --- | --- | --- |
| `format` | yes | `1`, or `2` if the file uses any of the format 2 keys below. A newer number makes the theme "need a newer AxiDPS". |
| `id` | yes | 1–32 characters of `a-z 0-9 -`. Unique within the pack: a second theme file with the same `id` is refused. |
| `label` | yes | The name players see: 1–32 characters, no `<` or `>`. Sentence case. |
| `colours` | yes | All 19 colours below. |
| `font` | yes | A bundled font (`IBM Plex Sans`, `Fira Code`, `Lato`, `Cinzel`, or `system` for the platform's UI font) or one of the pack's own fonts, by file name without the extension. |
| `titleFont` | no | The same choices, for title bars. |
| `size` | no | Text size in px, 10–15. |
| `corners` | no | Window corner radius, 0–16. |
| `controlCorners` | no | Control corner radius, 0–10. |
| `border` | no | Border width, 0–2. |
| `rowHeight` | no | Table row height, 16–26. |
| `titleHeight` | no | Title bar height, 22–40. |
| `titleSpacing` | no | Title letter spacing in em, 0–0.4. |
| `titleScale` | no | Title text size as a factor, 0.8–1.4. |
| `titleBar` | no | `fill`, `flat` or `line`. |
| `rows` | no | `fill`, `line` or `row`: how row bars draw by default. |
| `bars` | no | `plain`, `glass` or `blood`. |
| `blood` | with `bars: "blood"` only | The six bar stops `from`, `to`, `end`, `meFrom`, `meTo`, `meEnd`, each `#rrggbb`. Left out, they come from `accent` and `accent-line`. Only allowed with `"bars": "blood"`. |
| `caps` | no | `true` for uppercase titles and headers. |
| `nameEdge` | no | `false` hides the class-colour edge on names (shown by default). |
| `meName` | no | A colour name from the list below: the colour of your own name. |
| `effects` | no | `windowLight` (`#rrggbb`), `edgeGlow` (1–3 colours), `titleSeam` (1 or 2 colours: the seam, then the title bar's bottom border) and `icons` (`colour` or `bleach`, or `hidden` in format 2). |
| `look` | no | `opacity` (0.2–1) and `blur` (0, 1, 2 or 3): the see-through level and blur the theme starts with. |

The 19 colours, all required: `bg`, `bar`, `raise`, `raise-hi`, `btn`, `btn-hi`, `line`,
`line-hi`, `text`, `title`, `dim`, `faint`, `accent`, `accent-hi`, `accent-line`, `accent-soft`,
`good`, `bad`, `tip`. They are the same names as the [theming variables](api/theming.md).

Format 2 adds these keys, all optional. A file that uses any of them must say `"format": 2`, so an
older AxiDPS lists it as "needs a newer AxiDPS" instead of drawing it wrong.

| Key | Values | Meaning |
| --- | --- | --- |
| `barColour` | `"class"` (default), `"one"`, `"gradient"` | Where the bar colour comes from. `"gradient"` uses the `blood` stops. |
| `barOne` | `#rrggbb` | The bar colour with `"one"`. |
| `finish` | `"flat"` (default), `"glass"` | The bar finish, for every colour source. |
| `barStrength` | 0.2–1 | How strong the bar is behind the text. |
| `meBar` | `"same"`, `"bright"`, `"own"` | Your row's bar. Default: `"bright"` with a gradient, `"same"` otherwise. Brighter mixes 35% white into a class or one-colour bar. |
| `meBarColour` | `#rrggbb` | Your row's bar with `"own"`. |
| `classColours` | The nine class names, each `#rrggbb` | Replaces the class colours wherever this theme draws. Missing ones keep the default. |
| `names` | `"text"` (default), `"class"` | The name colour in tables and bars. |
| `effects.icons` | adds `"hidden"` | Hides spec icons. |

`bars` is the format 1 way to say the same thing: `plain` is class colour with a flat finish,
`glass` is class colour with a glass finish, and `blood` is a gradient with a flat finish. A
format 2 file can't use `bars` at all: it is refused there, so use `barColour` and `finish`.

Class colours also reach plugin windows: see [Theming](api/theming.md).

Numbers outside their range are clamped to it, and unknown keys are ignored. Both only warn.

Contrast is checked so every theme is readable. `text`, `dim` and `title` must reach 4.5:1
against `bg`, `bar` and `raise`; `faint` must reach 3:1 against `bg`. With blood bars, white must
reach 4.5:1 against `meFrom` and `meTo`, and `text` against `from` and `to`. A theme below these
is refused.

Format 2 checks more, each against the bar as it's drawn: its colour mixed over `bg` at
`barStrength` (left out, a flat bar is 22% strong, a glass bar 33% and a gradient full strength).

- With one colour, `text` must reach 4.5:1 against `barOne`.
- With class colour bars, `text` must reach 4.5:1 against each class's bar.
- With `"meBar": "bright"`, `text` must reach 4.5:1 against your brighter bar too: the one-colour
  bar, or each class's bar, with 35% white mixed in.
- With `"names": "class"`, each class colour must reach 4.5:1 against `bg` and `raise`, and also
  4.5:1 against `barOne` with one colour, 3:1 against its own class bar with class colour bars,
  or 4.5:1 against the `from` and `to` stops with a gradient.
- With `"meBar": "own"`, white must reach 4.5:1 against `meBarColour`.

Format 1 files are checked as before.

### Fonts

Put the files in your folder and list them in `fonts`. A font's name is its file name without
the extension (`fonts/Grenze-Bold.woff2` is `Grenze-Bold`), and a theme uses it as `font` or
`titleFont`. A file must really be a `.woff2` or `.ttf` (its first bytes are checked, not just
its name). Fonts load with the pack, so on a theme's Marketplace card before install the preview
uses IBM Plex Sans instead.

### Check it

`axidps plugin check <folder>` checks the manifest, every theme and every font. It prints a
`problem:` line for each thing that stops the pack from loading (a missing key, a colour that is
too dim) and a `warning:` line for what is ignored or adjusted (an unknown key, a number out of
range). `ok: <id> <version>` prints only when there are no problems, and the command exits 0.
`axidps plugin preview <folder>` shows the theme in the sample overlay.
