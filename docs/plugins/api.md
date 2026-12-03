# Plugin API reference

Everything a plugin page can call, hear and read. For building and testing a plugin, start with
the [plugin guide](README.md); for what a plugin is allowed to do and who decides, see
[Permissions and trust](permissions.md).

## At a glance

The whole API lives on `window.axidps`, set by the SDK the overlay serves at `/_sdk/axidps.js`.
Most of it needs no permission; the data feeds and the icon styling do.

| Area | Member | Kind | Needs |
| --- | --- | --- | --- |
| Lifecycle | [`ready(fn)`](#axidpsreadyfn) | call | |
| Events | [`on("fight")`](#the-live-feed) | event | `fight` |
| | [`on("squad")`](#the-squad-feed) | event | `squad` |
| | [`on("players")`](#the-players-feed) | event | `enemies` (verified) |
| | [`on("combat")`](#the-combat-feed) | event | `combat` (verified) |
| | [`on("logs")`, `logs.fetch(name)`](#saved-logs) | event, call | `logs` (verified) |
| | [`on("position")`](#the-position-feed) | event | `position` (verified); squad mates also need `squad` |
| | [`on("build")`](#the-build-feed) | event | `build` (verified) |
| | [`on("game")`](#the-game-feed) | event | `game` |
| | [`on("wvw")`](#the-wvw-feed) | event | `wvw` |
| | [`on("hotkey")`](#hotkeys) | event | manifest `hotkeys` |
| | [`on("channel")`, `send(channel, data)`](#channels) | event, call | manifest `channels` |
| | [`on("look")`](#theming) | event | |
| | [`on("edit")`, `on("settings")`, `on("perf")`, `on("opened")`, `on("frame")`](#axidpsontype-fn) | event | |
| Storage | [`settings.get()`, `settings.set(obj)`](#axidpssettings) | call | |
| | [Manifest `settings`](#settings-in-the-hub) (options in the hub) | manifest | |
| Window | [`window.setTitle`, `setStatus`, `autoSize`, `resize`, `tip`, `toggle`, `close`, `show`, `hide`, `place`](#axidpswindow) | call | |
| GW2 API | [`gw2api.token()`](#the-gw2-api) | call | `gw2api` |
| Notices | [`toast(text, kind)`, `sound(name)`, `copy(text)`](#notices-sounds-and-the-clipboard) | call | |
| Game icons | [`textures.targets`, `textures.set(rules)`, `textures.clear()`](#axidpstextures) | call | `textures` (verified) |
| World | [`world.set(markers)`, `world.clear()`, `world.shapes`](#axidpsworld) | call | `world` (verified); squad anchors also need `squad` |
| | [`world.layer(name)`: `set`, `hide`, `show`, `clear`](#world-layers) | call | `world` (verified); textures and trail files also need `files` |
| Files | [`files.download`, `import`, `list`, `stat`, `usage`, `read`, `write`, `remove`](#axidpsfiles) | call | `files` (verified); downloads also need `network` |
| Helpers | [`fmt`, `clock`, `esc`, `profColor`, `specIcon`, `buffIcon`, `BUFFS`, `fightStatus`, `emptyText`, `api`](#helpers) | value | |
| Network | `fetch` / `XMLHttpRequest` to your [`network`](permissions.md#network-hosts) hosts | browser | manifest `network` |
| Look | [CSS variables and body classes](#theming) | CSS | |

"Verified" means the permission is a deeper one: it only loads once the registry has approved
the plugin (see [Trust](permissions.md#trust)). Underneath the SDK is a small
[`postMessage` protocol](#wire-protocol); you never need to use it directly.

## The SDK

Load the SDK first, in every window's HTML:

```html
<script src="/_sdk/axidps.js"></script>
```

It sets `window.axidps`. The overlay serves the copy that matches the running axidps, so never
ship your own. It also adds the overlay's fonts and base styles to your page (see
[Theming](#theming)).

### `axidps.ready(fn)`

Calls `fn(info)` once the page has answered your frame (or at once, if it already has).
`info` is `{plugin, window, api, permissions}`: your plugin id, this window's id, the API
version (`1`) and the permissions the manifest names.

### `axidps.on(type, fn)`

Calls `fn(value)` each time the page sends `type`. A handler added later gets the latest value
at once. Each handler gets its own copy of the value. Errors thrown in a handler are logged and
don't stop other handlers.

| `type` | `value` |
| --- | --- |
| `"fight"` | The live feed (see [The live feed](#the-live-feed)), or `null` until axidps core has sent one. Only sent if the manifest names `fight`. |
| `"squad"` | The squad feed (see [The squad feed](#the-squad-feed)), or `null` until core sends one. Only sent if the manifest names `squad`. Needs an axidps with the squad feed; check `(axidps.events || []).includes("squad")`. |
| `"players"` | The players feed (see [The players feed](#the-players-feed)), or `null` until core sends one. Only sent if the manifest names `enemies`. |
| `"combat"` | A batch of new combat events (see [The combat feed](#the-combat-feed)). Only sent if the manifest names `combat`. Unlike the other events it is a stream: each batch holds only events not sent before, and a handler added later gets nothing until the next batch. Check `(axidps.events || []).includes("combat")`. |
| `"logs"` | The logs axidps saved this session, newest first (see [Saved logs](#saved-logs)). Only sent if the manifest names `logs`, and only when the list changes; a closed window hears it too. Check `(axidps.events || []).includes("logs")`. |
| `"position"` | Your position and camera, up to 20 times a second while they change (see [The position feed](#the-position-feed)). Only sent if the manifest names `position`. Check `(axidps.events || []).includes("position")`. |
| `"build"` | Your own gear, specializations and traits, and skill bar (see [The build feed](#the-build-feed)), or `null` while you have no character in the world. Sent when it changes and once when your window loads. Only sent if the manifest names `build`. Check `(axidps.events || []).includes("build")`. |
| `"wvw"` | Who owns each WvW objective on your map and when it flipped (see [The wvw feed](#the-wvw-feed)), or `null` off WvW. Sent when it changes and once when your window loads. Only sent if the manifest names `wvw`. Check `(axidps.events || []).includes("wvw")`. |
| `"hotkey"` | `{id}`: the player pressed the key bound to your hotkey `id` (see [Hotkeys](#hotkeys)). Every window of your plugin hears it, open or closed. Unlike the other events it is a stream: a handler added later doesn't get the last one. Needs no permission. |
| `"channel"` | `{channel, from, data}`: another plugin sent `data` on one of your manifest's `channels`; `from` is its id (see [Channels](#channels)). A stream, like `"hotkey"`. |
| `"look"` | `{theme, tokens, style, opacity, compact, rows, textScale}` (see [Theming](#theming)). |
| `"edit"` | `true` while the player is arranging windows. Your frame gets no mouse input then. |
| `"settings"` | This window's saved settings (`{}` if none). |
| `"perf"` | The game's performance over the last second, once a second: `{fps, ping, tick_rate}` (frames per second, ping in ms, server ticks per second, normally 25). `0` means not known yet. Needs no permission. |
| `"opened"` | Another of your plugin's windows opened this one with `axidps.window.toggle`: `{from, data}`, `from` being that window's id. `{from: null, data: null}` when it closed this one the same way, or the player closed it. Opened from the hub, a window hears nothing. Needs no permission. |
| `"popup"` | For a [pop-up window](#pop-up-windows) only: `{on, shown}`. `on` is false while the player has switched the pop-up off in the hub (its window's page; then `show` does nothing); `shown` is whether your plugin has it shown. Sent when your page loads (a pop-up always starts hidden), after each `show` and `hide`, and when the player flips the switch. Needs axidps 1.0.12 or later. |
| `"frame"` | What your frame sits in: `{clear, page}`. `clear` is true when the player turned on the window's see-through background, so your text sits straight over the game; `page` is true for a hub page (`"in": "hub"`). The SDK also puts the classes `axidps-clear` and `axidps-page` on `<body>`: with `axidps-clear` the text colours turn light with a dark edge on every theme, and with `axidps-page` the body is as wide as the page instead of its content. Needs no permission. |

### `axidps.settings`

- `axidps.settings.get()`: a copy of this window's settings (`{}` until they arrive).
- `axidps.settings.set(obj)`: replace this window's settings with `obj` and save them. `obj`
  must be a plain object, at most 16 KB as JSON; a larger one is not saved (the SDK logs an
  error and the settings stay as they were).

Settings are per window and are kept when the plugin is switched off and on again. They are the
only storage a plugin has.

### Settings in the hub

The hub's settings for a plugin are split between two places:

- two options every plugin window gets, on that window's page in the hub (kept by axidps and
  never sent to your page):
  - *Show title bar* (on by default). Off hides the title bar; the player still moves the window
    in Arrange. The bar comes back while the window is not responding, or, in developer mode,
    while it has errors, so those warnings still show.
  - *Transparent background* (off by default). On removes the window's background, border and
    blurred backdrop, so only what your page draws shows.
- the settings your manifest declares for each window, in order, under **Settings** on the
  plugin's page in the hub (shown while the plugin is on):

```json
"settings": [
  {"key": "big", "type": "toggle", "label": "Large numbers", "default": false},
  {"key": "unit", "type": "choice", "label": "Units", "options": ["ms", "s"], "default": "ms"},
  {"key": "rows", "type": "number", "label": "Rows", "min": 1, "max": 20, "step": 1, "default": 5}
]
```

| Field | Rules |
| --- | --- |
| `key` | `a-z 0-9 -`, unique within the window. The name of the value in `axidps.settings`. |
| `type` | `toggle`, `choice` or `number`. |
| `label` | 1–60 characters, shown as text. |
| `options` | `choice` only: 1–12 names of 1–40 characters each. |
| `min`, `max` | `number` only: required, `min` ≤ `max`. |
| `step` | `number` only: above 0, default 1. The panel shows − and + buttons that move by it. |
| `default` | Must fit the type. Left out, it is `false`, the first option, or `min`. |

A bad entry makes the manifest invalid, like any other field (`axidps plugin check` says which).
There is no text type: the overlay gets mouse clicks from the game but no keys, so nothing could
be typed into it.

The values live in the window's settings store, the same one `axidps.settings` reads. A
declared key that isn't stored yet comes to your page as its `default`. When the player changes
one, axidps merges it into the stored object, saves it, and sends the whole object in a
`settings` event. So when your page calls `settings.set`, keep the keys it didn't write itself:

```js
axidps.settings.set({...axidps.settings.get(), mine: 1});
```

The bundled Performance plugin is a small example: its *Large numbers* toggle makes the line
bigger.

### `axidps.window`

- `axidps.window.setTitle(text)`: the title bar text (`""` puts back the manifest's `title`).
- `axidps.window.setStatus(text, {live})`: the small status beside the title. `live: true`
  shows it in the "in combat" style.
- `axidps.window.autoSize(on)`: on by default. The window follows the size of your page's
  `<body>`.
- `axidps.window.toggle(id, data)`: open another of your plugin's windows (manifest `id`)
  beside this one, the way clicking a player opens Details. Called again with the same `data`
  while it is open from this window, it closes it. `data` is any JSON, at most 16 KB (or none).
  The opened window gets the `"opened"` event. Once the player closes it, it is no longer tied
  to this window: opened again from the hub, it goes to its own spot. Not for hub pages. Needs axidps 0.2.0-rc.22 or
  later; check `typeof axidps.window.toggle === "function"`.
  Called from a window with the `id` of one of your hub pages (`"in": "hub"`), it opens the hub on
  your plugin's page instead (`data` is unused), not while the player arranges windows. axidps
  versions before 1.1.1 ignore that call, so keep another way there, such as a line saying where
  the page is.
- `axidps.window.close()`: close this window. The player opens it again from the hub, or the
  window that opened it with `toggle` does (its next click opens it rather than closing it). A
  window opened with `toggle` gets `"opened"` with `{from: null, data: null}`. Use it when the
  window has nothing left to show, such as when the window that opened it went away. Not for hub
  pages. Needs axidps 0.2.0-rc.37 or later; check `typeof axidps.window.close === "function"`.
- `axidps.window.show()` and `axidps.window.hide()`: show or hide this window, for a
  [pop-up window](#pop-up-windows) only. Any other window ignores them, and the log says so. At
  most one `show` a second per plugin; a sooner one waits for its turn. Needs axidps 1.0.12 or later; check
  `typeof axidps.window.show === "function"`.
- `axidps.window.place(x, y)`: put this [pop-up window](#pop-up-windows)'s top-left corner at
  `(x, y)`, in the game's screen pixels (the same as the `game` feed's `screen`), for example
  over a part of the game's own UI. axidps keeps the whole window on screen. `place(null)` puts
  it back in the middle. Any other window ignores it, and the log says so. The place is
  forgotten when the page reloads. Needs axidps 1.0.25 or later; check
  `typeof axidps.window.place === "function"`.
- `axidps.window.resize(w, h)`: set the size yourself. Call `axidps.window.autoSize(false)`
  first, or the next body size change replaces it.
- `axidps.window.tip(el, text)`: show `text` as a tooltip when the mouse is over `el`. A
  `data-tip="..."` attribute on any element does the same.

### Pop-up windows

A window whose manifest says `"popup": true` is a pop-up: something to show over the game for a
moment, like a death recap. axidps places and draws it differently from other windows:

- It sits centred across the screen, its top 15% of the way down, above the buttons the game
  shows mid-screen, unless your page puts it somewhere else with `axidps.window.place(x, y)`.
  The player can't move it, and Arrange doesn't show it.
- It has no title bar, background or border: only what your page draws shows.
- Clicks pass through it to the game.
- It is hidden until your page calls `axidps.window.show()`, and hidden again by
  `axidps.window.hide()`. While the hub, Arrange or the world map is open it is hidden too, and it
  comes back when they close, without another `show`.
- Its page runs, and gets every feed its permissions allow, while it is hidden, so it can decide
  when to show.
- `axidps.window.close()` on a pop-up only hides it.
- The player can switch it off in the hub (its window's page); then `show` does nothing. The
  `popup` event says so (`{on, shown}`), so you can offer another way to see the same thing.
- At most one `show` a second: a `show` sooner than that is applied once the second is up,
  unless a `hide` comes first.
- At most one per plugin, and not with `"in": "hub"`. `open` and `place` are ignored on it.

```js
axidps.on("combat", batch => {
  if (diedIn(batch)) { draw(batch); axidps.window.show(); }
});
```

Pop-ups need axidps 1.0.12 or later. An older axidps ignores `popup` and shows the window as an
ordinary window (closed unless `open` says otherwise), so check
`typeof axidps.window.show === "function"` and have another way to show what it would. With an
axidps DLL older than 1.0.12, clicks over a pop-up go to it rather than to the game.

### Text fields

The game keeps the keyboard, so a plugin page only gets typed keys while axidps asks for them.
On a page in the hub, a plain text field works: an `<input>` of type `text`, `search`, `url` or
`tel` (or no type), or a `<textarea>`. While one has focus, axidps sends it each key. The field
gets a `keydown` first (`preventDefault()` skips the key), then the edit, then an `input` event,
as in a browser. The keys are characters, Backspace, Delete, the left and right arrows, Home,
End, Enter and Escape. Enter submits the field's form (a `<textarea>` gets a new line) and Escape
takes the focus away. `maxlength` is kept. There is no selecting with the keyboard and no
clipboard.

```html
<input id="q" type="search" placeholder="Search skills">
<script>
  document.getElementById("q").addEventListener("input", e => filter(e.target.value));
</script>
```

Only a page in the hub (a window with `"in": "hub"`) can type, and only while it shows in the hub,
not popped out: axidps takes the keys only while the hub is up. A field in a window or a popped-out
page still takes focus but gets no keys, so offer another way there (buttons to filter, say).
Text fields need axidps 1.1.0 or later; an older one sends no keys.

### Notices, sounds and the clipboard

None of these needs a permission. axidps draws and plays them itself, so a plugin can't make one
look like it came from the game or from axidps.

- **`axidps.toast(text, kind)`** shows a short notice (at most 140 characters) at the top of
  the screen, under the target bar, with your plugin's name above it. `kind` is `"info"`
  (default), `"good"` or `"bad"`, which colours its edge. It stays about 5 seconds (8 for
  `"bad"`) or until clicked; at most 3 show at once. One every 2 seconds per plugin: more are
  dropped. Notices don't show while the hub is open.
- **`axidps.sound(name)`** plays `"ping"`, `"alert"`, `"done"` or `"error"`, or a `.wav` file in
  your plugin's folder (`"sounds/pull.wav"`): 16-bit PCM, mono or stereo, 8000–48000 Hz, at most
  512 KB and 10 seconds. A new sound cuts off the one playing. One a second per plugin. On Linux
  axidps plays it with `pw-play`, `paplay` or `aplay`, whichever it finds.
- **`axidps.copy(text)`** puts text (at most 4096 characters) on the clipboard and resolves to
  `true` when it did. It only works within a moment of the player clicking in the overlay, so
  call it from a click handler:

  ```js
  button.onclick = async () => { button.textContent = (await axidps.copy(list)) ? "Copied" : "Couldn't copy"; };
  ```

The player can turn plugin notices and sounds off, and set the sound volume, in the hub's Plugins
tab; then the calls do nothing. They need axidps 1.0.7 or later: check
`typeof axidps.toast === "function"`.

### `axidps.textures`

Needs the `textures` permission. Restyles the game's own icons: recolours them, outlines them,
puts a ring behind them, scales or fades them. axidps finds the icons in the game's textures and
does the drawing; your plugin only says how each one should look.

- `axidps.textures.targets`: the icons a rule can name: `commander.red`, `commander.orange`,
  `commander.yellow`, `commander.green`, `commander.cyan`, `commander.blue`, `commander.purple`,
  `commander.magenta`, `commander.white`, `squad.commander`, `squad.lieutenant`, `mentor`,
  `marker.arrow`, `marker.circle`, `marker.heart`, `marker.square`, `marker.star`,
  `marker.spiral`, `marker.triangle`, `marker.cross`, `selection.orange`, `selection.blue`,
  `selection.green`, `selection.red`, `target`, `target.personal`, `target.combined`,
  `target.attack`, `target.attack-selected`. One target covers every version of that icon (on
  the world, the cat-shaped commander tag, the minimap).
- `axidps.textures.set(rules)`: replace your plugin's rules (at most 64). Rules stay while your
  plugin is enabled, so set them again whenever your settings load or change.
- `axidps.textures.clear()`: remove your plugin's rules.

A rule: every field but `target` is optional, and values outside their range are clamped.

| Field | Values | Default | |
| --- | --- | --- | --- |
| `target` | a name from `targets` | | The icon. |
| `mode` | `keep`, `oklab`, `blend`, `luminance`, `solid` | `keep` | How the icon's colours become `color`. `oklab` keeps its shading around the new colour's lightness; `blend` keeps its lightness and takes the new colour's hue; `luminance` multiplies its brightness by the colour; `solid` fills it flat. `keep` leaves the colours alone. |
| `color` | `"#rrggbb"`, `"#rgb"`, `"#rrggbbaa"` or `[r, g, b]` | white | The new colour. |
| `brightness` | 0 to 3 | 1 | Multiplies the result. |
| `contrast` | -0.3 to 0.3 | 0 | `oklab` only: flattens or deepens the shading. |
| `keepExtremes` | 0 to 1 | 0.8 | `oklab` only: how much of the icon's own highlights and shadows survive. |
| `normalize` | true, false | true | `oklab` only: lifts the darkest shading a little. |
| `outline` | `{style, width, color, outer, softness, minimap}` or absent | none | Drawn under the icon. `style`: `round`, `diamond` (pointed corners) or `double` (the colour inside, `outer` beyond). `width`: pixels of a 128 px icon, 0 to 16 (default 4). `outer`: a colour, or `"auto"` (black or white, whichever stands out). `softness`: 0.5 to 8, higher is a harder edge (default 3). `minimap`: the width on minimap icons, pixels of a 32 px icon, 0 to 4 (default 1). |
| `ring` | `{radius, thickness, color, outline}` or absent | none | A ring behind the icon. `radius` and `thickness` are fractions of half the icon's width (defaults 0.45 and 0.08). `outline`: a colour, `"auto"`, or absent for none. Not drawn on minimap icons. |
| `scale` | 0.5 to 3 | 1 | Size about the centre (not on minimap icons). Past what fits in the icon's own texture, axidps draws it bigger on screen; commander tags grow only on screen. The squad list's commander and lieutenant badges, and the commander tag in the squad panel's corner, keep the game's size. Older axidps versions stop at 2. |
| `offsetY` | -0.5 to 0.5 | 0 | Moves the icon down by this fraction of its height. |
| `opacity` | 0 to 1 | 1 | 0 hides the icon. |

```js
axidps.textures.set([
  {target: "commander.red", mode: "oklab", color: "#d55e00",
   outline: {style: "round", width: 6, color: "#ffffff"}},
  {target: "marker.star", ring: {color: "#000000", outline: "auto"}},
]);
```

When two plugins style the same icon, the one whose id sorts last wins. axidps leaves icons alone
while the Commander Tag Accessibility addon is loaded, since it restyles the same icons. The list
of icon textures matches the one that addon uses, with thanks.

### `axidps.world`

Markers drawn over the game world, like the game's own commander tag. Needs the `world`
permission. `set(markers)` replaces all of this plugin's markers (at most 64), `clear()`
removes them; they stay while the plugin is enabled, whether its window is open or not. So that
they can follow what they mark, a plugin with `world` gets its feeds with its windows closed too
(axidps 1.0.12 or later).

```js
axidps.world.set([
  {at: "commander", shape: "diamond", color: "#e69f00", size: 22, label: "Tag"},
  {at: {account: ":Jo.5678"}, shape: "ring", color: "#56b4e9"},
  {at: [-380.0, 19.5, 1010.0], shape: "square", color: "#009e73", label: "Rally",
   maxDistance: 300},
]);
```

| Field | Meaning |
| --- | --- |
| `at` | Where: `"self"` (over you), `"commander"` (over your squad's commander), `{account}` (over that squad mate), or `[x, y, z]`, a point in metres on MumbleLink's axes (see [The position feed](#the-position-feed)). `"commander"` and `{account}` need `squad` as well; a squad mate too far away to be seen has no marker until they are near. |
| `offset` | `[x, y, z]` metres added to `at`. Default `[0, 2.4, 0]` (above the head) for players, `[0, 0, 0]` for a point. |
| `shape` | `"circle"` (default), `"ring"`, `"square"` or `"diamond"` (`axidps.world.shapes`). |
| `color` | `#rrggbb`, default white. |
| `size` | The shape's size in pixels, 6–64 (default 20). It stays that size at any distance. |
| `label` | Text under the shape, at most 24 characters. |
| `labelColor` | `#rrggbb`, default white. |
| `maxDistance` | Not drawn farther than this from the camera (metres). `0`, the default, is no limit. |
| `fadeNear` | Fades out closer than this to the camera (metres), so a marker over you doesn't cover the screen. `0` (default) never fades. |

axidps draws the markers itself, in the game's frame, with the game's camera, so they stay put
as you turn. They draw under the overlay's windows and over everything in the world (nothing
hides them behind walls), and not while the world map is open. A plugin with `world` alone
never learns where anyone is: it names the commander or an account, and axidps finds them.
Needs an axidps with `axidps.world`: check `typeof axidps.world === "object"`.

#### World layers

`axidps.world.layer(name)` draws many icons and trails (a map pack, say) in the world, with
textures and trails read from the plugin's own [files](#axidpsfiles). Needs `world`, and `files`
for textures and trail files. `name` is 1 to 32 characters of `a-z 0-9 _ -`; the same name gives
the same layer. A plugin may use 4 layer names per page lifetime, cleared ones included (a fifth
`set` rejects `too many layers`). Needs an axidps with `axidps.world.layer`: check
`typeof axidps.world.layer === "function"`. The old `world.set(markers)` above is unchanged and
draws alongside.

```js
const layer = axidps.world.layer("pack");
const res = await layer.set({
  map: 1428,
  icons: [
    {id: 1, pos: [-380, 19.5, 1010], texture: "packs/a.taco/Data/Icons/x.png", size: 1.5,
     minSize: 16, maxSize: 64, fadeFar: 300},
    {id: 2, pos: [-390, 19.5, 1020], texture: "packs/a.taco/Data/Icons/sign.png", size: 2,
     rotate: [0, 90, 0]},
  ],
  trails: [
    {id: 3, file: "packs/a.taco/Data/trails/route.trl", texture: "packs/a.taco/Data/trails/t.png",
     width: 1, color: "#ffffffcc", animSpeed: 1},
  ],
});
// res: {icons: 2, trails: 1, points: 812, dropped: 0, missing: []}
layer.hide([2]);   // by id; layer.show([2]) brings it back
layer.clear();     // removes the layer
```

`layer.set({map, icons, trails})` replaces the whole layer and resolves to the result below. `map`
is the map id (the `map` of the [game feed](#the-game-feed)), a whole number from 1; `icons` and
`trails` may be left out. The layer draws only while the player is on that map; one for another
map is kept and draws when the player gets there, without another `set` (each layer holds one
map: `set` it again for a new one). `id` is a whole number you pick, unique within the layer;
hide, show and the result use it.

**Icon** fields:

| Field | Meaning |
| --- | --- |
| `id` | Required. A whole number, 0 to 4294967295. |
| `pos` | Required. `[x, y, z]` in metres on MumbleLink's axes. |
| `texture` | A PNG path in your files (inside a `.taco` or `.zip` too). Absent, or one that can't be read: a white ring. Needs `files`. |
| `size` | Metres across, default 1. It scales with distance. |
| `minSize`, `maxSize` | Limits on the size on screen, in pixels (defaults 0 and 2048), so an icon neither vanishes far away nor fills the screen up close. |
| `alpha` | 0 to 1, default 1. |
| `color` | Multiplied into the texture: `"#rrggbb"`, `"#rrggbbaa"`, `[r, g, b]` or `[r, g, b, a]` (0 to 255). Default white. |
| `fadeNear`, `fadeFar` | Metres from the camera, see Fading. Default `-1` (off). |
| `rotate` | `[x, y, z]` degrees. Present: the icon is a flat square in the world, turned by these angles (applied x, then y, then z), instead of one that always faces you. |
| `hidden` | `true` starts it hidden. |

**Trail** fields:

| Field | Meaning |
| --- | --- |
| `id` | Required, as for an icon. |
| `points` or `file` | Exactly one. `points` is a list of `[x, y, z]` (at most 65,536). `file` is a path to a TacO `.trl` in your files; it needs `files`. Prefer `file`: a single inline trail of many points is one large message. |
| `texture` | A PNG path in your files that repeats along the trail. Absent or unreadable: a plain ribbon. |
| `width` | Metres, default 1. |
| `alpha`, `color` | As for an icon. |
| `animSpeed` | How fast the texture scrolls along the trail, default 1; `0` holds it still. |
| `fadeNear`, `fadeFar` | As for an icon. |
| `wall` | `true`: a vertical wall standing on the line (`width` is its height) instead of a ribbon lying flat. |
| `hidden` | `true` starts it hidden. |

A point at exactly `[0, 0, 0]` in either form, or one that isn't a finite number (in a `.trl`),
is a break: the line stops there and starts again at the next point.

**Fading.** An icon or trail is fully visible up to `fadeNear` metres from the camera and fades
linearly to nothing at `fadeFar`. A negative value turns that end off: `fadeFar` negative means
no far limit; `fadeNear` negative with a `fadeFar` is a hard cut at `fadeFar`.
Trails also fade out within about 2 metres of the player's character, so they don't cover it,
unless the player turns **Clear trails around your character** off (Appearance). Icons don't.

**Result.** `set` resolves to `{icons, trails, points, dropped, missing}`: what was drawn, the
trail points among it, how many items were left out for the limits below, and the paths that
couldn't be read (they still draw with the fallback). For a layer on another map than the
player's, the counts are what it will draw there and textures aren't checked yet. `set` waits as
long as the host needs (a big pack takes a moment). `hide(ids)`, `show(ids)` and `clear()` don't
wait and give no answer; they apply to a layer you have set. A burst of them is merged and sent
once per tick. In the rare case axidps is overloaded (its queue of layer messages is full) one
can be lost without telling you; a later `set` of the layer puts it right.

**Limits.** All plugins together draw up to 32,768 icons, 2,048 trails and 524,288 trail points
on a map; a trail has at most 65,536 points. Past that, items are dropped (counted in
`dropped`). The room goes in plugin order (built-in plugins first, then by folder) and, within a
plugin, to its older layers first, not to whichever was set first: a `set` from a plugin earlier
in that order can take room from another plugin's layer already drawn, whose items are then
left out without a new answer. One `set` carries at most 32,768 icons, 8,192 trails and 524,288
inline trail points (`too big` otherwise; trail files don't count). Icon and trail textures are
kept at up to 512 px on their longest side (all of them shrink to 256, then 128, when the
atlas can't hold them at that size) and share one atlas of 1,023 pictures (icon
and trail textures together); further ones show as the white ring or a plain ribbon and are
listed in `missing`. Large sets are sent to axidps in pieces for you.

**Errors.** `set` rejects with an `Error` whose message is one of:

| Message | When |
| --- | --- |
| `layer.set needs a map id` | `map` isn't a whole number from 1 (checked before sending). |
| `layer.set: icons must be an array`, `layer.set: trails must be an array` | Checked before sending. |
| `bad map` | The map id is out of range. |
| `no world permission` | The plugin doesn't have `world`. |
| `no files permission` | A texture or trail `file` is named without the `files` permission. |
| `not enabled` | The plugin is off (or isn't in the enabled list yet). |
| `too many layers` | A fifth layer name (4 per plugin per page lifetime, cleared ones included). |
| `too big` | More than 32,768 icons, 8,192 trails or 524,288 inline trail points in one `set`. |
| `busy` | 16 sets of yours are already waiting, or axidps's queue of layer messages was full (try again in a moment). |
| `no layers` | This axidps couldn't set up the world layers (no data folder, or its files couldn't be made). |
| `bad icon: <field>`, `bad trail: <field>` | A field is missing or the wrong type; `<field>` names it (`id`, `pos`, `points`, `color`, ...). |
| `trail too long` | A trail over 65,536 points. |
| `bad trail file` | A `.trl` too short to be one (a missing file is reported in `missing` instead). |
| `failed` | Something else went wrong. |

`layer(name)` itself throws `layer name: 1-32 of a-z 0-9 _ -` for a bad name.

Layers draw in the game's frame with its camera, under the overlay's windows, only in gameplay
with the world map closed and the overlay shown, and only while the plugin is enabled. They
draw over everything (no depth: nothing hides them behind walls or terrain). Icons draw at
their `pos`; a trail follows the points you give it, so use points on the ground.

### `axidps.files`

A folder on the player's PC for your plugin, up to 1 GB, with the `files` permission. Your
plugin downloads files from its `network` hosts into it, or asks the player to pick a file, and
reads them back. It can't touch anything else on disk, and the player is offered to delete the
folder (with its size) when uninstalling the plugin. Needs an axidps with `axidps.files`:
check `typeof axidps.files === "object"`.

Paths are relative to your folder, like `packs/a.taco`, with `/` between names. A path has 1 to 8
names; each is 1 to 100 characters of `A-Z a-z 0-9` space `. _ - ( ) +`, doesn't end in a dot or
a space, isn't `.` or `..`, isn't a Windows device name (`CON`, `NUL`, `COM1`, ...) and doesn't end
in `.part`; the whole path is at most 240 characters. Inside a `.taco` or `.zip`, entry names may
use any characters except control characters, with no `/` or `\` within a name (see Archives). Every call returns a Promise that rejects with an `Error` whose message is one of
the lines below. A file is `{name, size, dir, modified}` (`modified` in ms since 1970).

| Call | Resolves to | Notes |
| --- | --- | --- |
| `download(url, path, {onProgress})` | the file | Saves the URL to `path`, replacing what is there. `onProgress(got, total)` runs as it goes; `total` may be `null`. |
| `import(path)` | the file | The player picks a file on their PC in a dialog; it is copied to `path`. Call it from a click handler: without a click on the overlay just before, it rejects `needs a click`. Rejects `cancelled` if they close the dialog. |
| `list(dir)` | files | The contents of `dir` (`""` is your folder; one trailing `/` is fine). Unfinished `.part` files are hidden. |
| `stat(path)` | the file | |
| `usage()` | `{used, quota}` | Bytes in use (`.part` files count) and the most you can keep: 1 GB. |
| `read(path, as)` | `ArrayBuffer`, or a string for `as = "text"` | |
| `write(path, data)` | `true` | A string, `ArrayBuffer` or typed array, at most 8 MiB. For bigger files, download them. |
| `remove(path)` | `true` | A file or a folder with everything in it. |

**Hosts.** A download may only go to your `network` hosts, and so may every redirect it
follows, up to 5. List every host a download goes through, redirects included: a GitHub
release asset, for example, starts at `github.com` and ends at
`release-assets.githubusercontent.com` (older links end at `objects.githubusercontent.com`). Downloads are HTTPS only.

**Unfinished files.** A download is written to `<path>.part` and moved into place when it is
complete, so a file that exists is a whole one. A failed or cancelled download leaves nothing;
`.part` files left by a crash are deleted the next time your folder is opened. You can't use a
name ending in `.part` yourself. One download or import per path at a time: a second one on the
same path rejects `busy`. Each plugin runs at most 3 downloads at once; the rest wait.

**Archives.** A `.taco` or `.zip` file reads like a folder: `read("packs/a.taco/data/x.png")`,
`list("packs/a.taco")`, `stat(...)`. The names inside match without regard to case, with `\` read as `/`. Archives are read-only: `write` and `remove` inside one reject.

**Showing a file.** Your windows can also load a file by URL, as `/_files/<path>` (images,
`<audio>`, `fetch`), for example `<img src="/_files/packs/a.taco/data/x.png">`. Only your own
plugin can load your files. `/_files/` is reserved beside `/_sdk/` and `/_logs/`.

Errors:

| Message | When |
| --- | --- |
| `bad path` | The path breaks the rules above, or the call can't apply there (such as writing inside an archive). |
| `bad request` | The call's arguments are malformed. |
| `no storage` | axidps has no place to keep files on this PC. |
| `failed` | Something else went wrong while doing it (an unreadable file, a failed network request, a damaged archive, ...). |
| `over quota` | It wouldn't fit in 1 GB. |
| `busy` | Another download or import is on the same path (or a picker is open). |
| `not allowed: <host>` | The URL, or a redirect, goes to a host not in `network`. |
| `too many redirects` | More than 5. |
| `https only` | The URL or a redirect isn't an `https://` one on the standard port. |
| `HTTP <status>` | The server answered with an error, like `HTTP 404`. |
| `cancelled` | The player closed the import dialog. |
| `no files permission` | The plugin doesn't have the `files` permission (not in the manifest, or not approved yet). |
| `too big` | `write` data over 8 MiB. |
| `bad data` | `write` data that isn't a string, `ArrayBuffer` or typed array. |
| `not found` | The file or folder isn't there. For `read`, any failure to read it. |
| `not a folder` | `list` on a file that isn't a `.taco` or `.zip`. |
| `too many entries` | The `.taco` or `.zip` holds over 200,000 entries. |
| `needs a click` | `import` without a click on the overlay just before. |
| `no answer` | A call other than `download` and `import` got no answer in 20 s. |

```js
// manifest: "permissions": ["files"], "network": ["github.com", "objects.githubusercontent.com", "release-assets.githubusercontent.com"]
const pack = "packs/tekkit.taco";
try {
  await axidps.files.stat(pack);
} catch (e) {
  await axidps.files.download("https://github.com/example/packs/releases/download/v1/tekkit.taco",
    pack, {onProgress: (got, total) => axidps.window.setStatus(total ? Math.round(got / total * 100) + "%" : "downloading")});
}
const xml = await axidps.files.read(pack + "/pack.xml", "text");
const icon = await axidps.files.read(pack + "/Data/Icons/Marker.png"); // ArrayBuffer
const {used, quota} = await axidps.files.usage();
```

### Helpers

The same helpers the built-in windows use:

- `axidps.fmt(n)`: a short number: `1,234`, `12.3k`, `456k`, `1.23M`, `12.3M`.
- `axidps.clock(ms)`: `m:ss`.
- `axidps.esc(s)`: `s` escaped for HTML.
- `axidps.profColor(prof)`: the colour for a profession id (`axidps.PROF` is the list, index 1–9:
  Guardian, Warrior, Engineer, Ranger, Thief, Elementalist, Mesmer, Necromancer, Revenant).
- `axidps.specIcon(spec)`: the URL of a specialization's icon for a player's `spec` (like `"Firebrand"`), the icons the built-in tables show: `<img src="${axidps.specIcon(p.spec)}">`. `""` for no spec. These are small (40px tall) PNGs; for a bigger icon use `axidps.specIcon(p.spec, "svg")`, the same icon as an SVG that stays sharp at any size (axidps 1.0.13 and later). Icons aren't square, so size them with `object-fit: contain`.
- `axidps.buffIcon(buff)`: the URL of a boon's or condition's icon, the same SVGs the built-in boon table and Details window show. Pass the buff id the feeds use (a `boons` key, a `strips`/`cleanses` id, a combat `buff` event's `skill`; a number or a numeric string) or its name (`"Might"`, `"might"`): `<img src="${axidps.buffIcon(id)}">`. They're SVGs, so they stay sharp at any size. `""` for a buff without an icon (anything not in `axidps.BUFFS`, like Superspeed). axidps 1.1.5 and later; check `axidps.buffIcon` exists before calling it.
- `axidps.BUFFS`: the 12 boons and 14 conditions `buffIcon` covers, as `{id, name, file, kind}` (`kind` is `"boon"` or `"condition"`; `file` is the icon's name under `/_sdk/icons/buffs/`). Handy for a legend or a picker:

  ```js
  for (const b of axidps.BUFFS.filter(b => b.kind === "boon"))
    row(`<img src="${axidps.buffIcon(b.id)}" width="20" height="20"> ${axidps.esc(b.name)}`);
  ```
- `axidps.fightStatus(feed)`: `{text, live}` for the title bar status, like the built-in
  windows: "in combat 1:23" (live), "last fight 1:23", "out of combat", "cleared" or
  "waiting for core".
- `axidps.emptyText(feed)`: what an empty window says for this feed, like "No fight yet.".
- `axidps.api`: `1`.
- `axidps.events`: the event types this axidps sends to `on` (any other type is ignored). Events
  added within api 1 are checked here, for example `(axidps.events || []).includes("squad")`; an
  axidps older than this list has none of the later ones.

### Errors

See [The log](README.md#the-log). Errors (`console.error`, uncaught errors, unhandled rejections) also
count toward the developer mode error count.

## The live feed

The `fight` event's value. axidps core writes it at most twice a second while something
changes, and the page passes it on.

| Field | Meaning |
| --- | --- |
| `v` | The feed's format version, `1`. |
| `t` | When it was written (Unix time, ms). |
| `state` | `"idle"` (no fight yet), `"fight"` (in combat) or `"last"` (the last fight, ended). |
| `cleared` | `true` after the player used Clear fight in the hub; `players` is then empty until the next fight. |
| `fight` | `{duration_ms, map, name}`: the fight's length so far, the map id (`0` when idle) and, on a WvW map, a name from where it happened (`"EBG: Stonemist Castle"`, the objective nearest the player), else `null`. Idle has no `name`. |
| `past` | `null` for the live fight. When the player looks back at an ended fight (the hub's fight picker), the id of that fight; `state`, `fight`, `players`, `timeline`, `healing` and `detail` are then that fight's, read back from the record core saved beside its log (`<time>.axilog`: the numbers as the live meter showed them at the fight's end). An older log without one is read with axilog instead. |
| `fights` | The fights in the logs axidps saved, newest first (up to 30): `{id, name, end, duration_ms, map}`, `end` in Unix ms. `id` is the log's time stamp as digits (`20261128194623`). |
| `loading` | The id of a picked fight whose log core is still reading (the live numbers show meanwhile), else `null`. |
| `live` | The live state (`"idle"`, `"fight"` or `"last"`), also while `past` shows an older fight. |
| `live_fight` | When the live state is `"last"` and that fight is in `fights`, its id, else `null`. |
| `players` | Your squad's rows, highest damage first (below). |
| `timeline` | `{bucket_ms, out, in}`: the squad's damage dealt (`out`) and taken (`in`) per second (`bucket_ms` is `1000`), or `null` when idle. |
| `healing` | `{out, in}`: your healing given by target and received by source, largest first. Each entry is `{name, prof, elite, me, healing, barrier}`. `null` when idle. |
| `detail` | The breakdown of the player open in the built-in Details window, or `null` when it is closed: `{account, name, prof, spec, bucket_ms, out, in, skills_out, skills_in, states, out_condi, heal_full, heal_out, heal_in, heals, heals_in, heal_targets, heal_sources, strip_series, cleanse_series, strips, cleanses, casts, skill, boon}`. `out`/`in` are that player's damage dealt and taken per second, `out_condi` the condition part of `out`; `skills_out`/`skills_in` list up to 60 skills each as `{id, name, damage, hits, condi}` (`condi`: a condition), largest first, with any of `min`, `max` (the smallest and largest hit), `crit`, `glance`, `block`, `evade`, `interrupt`, `absorb`, `miss` (strikes by result) and `barrier` (damage that hit barrier) that are above zero; `states` lists `[ms into the fight, "down" \| "dead" \| "up"]`. `heal_out`/`heal_in` are healing plus barrier given and received per second; `heals`/`heals_in` list skills as `{id, name, healing, barrier, hits}`, `heal_targets`/`heal_sources` players as `{name, account, prof, healing, barrier}`; for anyone but you and players sharing their heals (`heal_full` false) these hold only what passed between them and you. `strips`/`cleanses` list the boons stripped and conditions cleansed from others as `{id, name, count}` (removals, not stacks), and `strip_series`/`cleanse_series` count them per second. `casts` lists the player's cast starts as `[ms into the fight, skill id]`, oldest first; `skill` is the skill selected in the Details window as `{id, out, heal}` (its damage dealt and healing given per second), or `null`; when the selection is a squad boon, `boon` is `{id, up}`: the player's uptime of it per second in milliseconds (stack-milliseconds for Might and Stability), else `null`. |
| `held_detail`, `held_ms` | While a new fight records (`state` `"fight"`): `held_detail` is the open player's `detail` from the last ended fight (`null` if they weren't in it), and `held_ms` that fight's length. The built-in windows keep showing the last fight until a new one has numbers of its own, and Details uses these then. Both are `null` otherwise. axidps 1.1.0 and later. |
| `relay` | Who shares over the relay, or `null` when core runs without it: `{state, peers}`. `state` is your own connection: `"connected"`, `"reconnecting"` (connecting, or retrying after a lost connection), `"idle"` (sharing is on but you are not in a squad or party) or `"off"` (the setting is off). `peers` lists, by account as `{account, fresh}`, every other squad member connected to the relay in your group, as the relay reports it (with a relay that does not report it, the members whose relayed data reached you, forgotten after 10 minutes of silence). In a group axidps stays connected between fights, so the list shows everyone running it with sharing on, fighting or not. `fresh` is `true` when data came from them in the last 5 seconds (sharing now), `false` when they are online but sending nothing. A new group starts the list again. |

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
| `strips`, `cleanses`, `cleanses_self` | Boons stripped from enemies; conditions cleansed from squad mates; conditions cleansed from oneself. Each counts one per removal, however many stacks it took, as Elite Insights and axilog do; a pet's removals are not its master's. |
| `strips_npc`, `cleanses_npc` | The strips and cleanses the player's pets and minions made, counted the same way and credited to the master apart from `strips` and `cleanses` (the arcdps meter's "from npcs"). |
| `cc` | Crowd control the player landed on others (stuns, knockdowns, pulls, fears and the like), one per hit. |
| `breakbar` | Defiance bar (breakbar) damage the player did, with one decimal. |
| `blocked`, `evaded`, `missed`, `invulned`, `interrupted` | Strikes on the player, from anyone, that were blocked, evaded, missed (the attacker was blinded) or hit invulnerability, and times the player was interrupted, as Elite Insights counts defenses. |
| `healing`, `barrier`, `hps` | Healing and barrier given, and both per second. |
| `bps` | Barrier given per second. |
| `healing_in`, `barrier_in` | Healing and barrier received. |
| `heal_full` | `true` if the healing numbers are complete (you, and players sharing their heals). Otherwise they only count what passed between that player and you. |
| `boons` | Boon uptime and generation: `{"<boon id>": [up, self, group, squad]}`, in milliseconds since the fight started (stack-milliseconds for Might and Stability). `group` and `squad` are per target: the time the player kept the boon up on subgroup mates (or squad mates), averaged over them. Only boons with a nonzero value appear; the field is left out when there are none. The values can go down a little. See [Boons](../custom-windows-stats.md#boons). |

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
| `fight` | `{active}`: whether a fight is running. |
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

## The combat feed

The `combat` event's value: combat events as they happen, a batch at a time, about twice a
second. Only plugins whose manifest names `combat` get it. axidps core keeps the feed only while
such a plugin runs, so the first batch comes a few seconds after the plugin loads.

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
mate sent them over the relay):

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

What the feed carries:

- Every event involving your squad or party, as source or target: you, your squad mates, and
  their pets, minions and clones. Events between NPCs (a boss casting, adds healing each other)
  are in too.
- Never an event between two players outside your squad, or between such a player and an NPC.
  Two enemy players fighting each other are invisible here.
- `condi` and `heal` come only for what the game reports to you: your own condition damage and
  healing, given and taken, and what squad mates sharing over the relay send. Strikes, buffs,
  casts and states come for everyone near you.
- No positions, ever.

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
the current matchup (your team and each colour's world), the supply you carry, and the tactics
slotted in your own team's objectives with their cooldowns. It comes from the game's own messages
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
       {"slot": 0, "upgrade": 329, "ready_at": null},
       {"slot": 2, "upgrade": 583, "ready_at": 1764680600000}
     ]}
  ]
}
```

| Field | Meaning |
| --- | --- |
| `map` | The map id, as in the GW2 API. |
| `you` | Your own WvW team: `{team, colour, world, supply}`, the same as the game's WvW panel shows. `team` is your team id, `colour` `"red"`, `"blue"` or `"green"` and `world` that colour's world id (the 11001.. ids the GW2 API uses in `/v2/wvw/matches`). `supply` is the supply you carry, the number on the game's supply counter. `colour`, `world` and `supply` are `null` until the game has said; `you` is `null` before the game has named your team. |
| `worlds` | The matchup: each colour's world id, `{red, blue, green}`, each `null` until the game has said. Find the match with `/v2/wvw/matches?world=<id>` (no API key needed). |
| `objectives` | The objectives the game has sent news of since you came to this map; it starts over on each map change. Objectives the game hasn't mentioned yet aren't listed: get the rest from the GW2 API (`/v2/wvw/matches`). |
| `id` | The objective's id in the GW2 API (`/v2/wvw/objectives`), `"<map>-<objective>"`. Look its name, type and position up there. |
| `owner` | `"red"`, `"blue"` or `"green"`, or `null` while axidps doesn't know the owner's colour yet. |
| `team` | The owner's WvW team id, or `null` before the game has said. |
| `progress` | The game's upgrade progress number for it, or `null` before the game has sent one. |
| `flipped_at` | When axidps saw it change owner, Unix time in milliseconds (compare with `Date.now()`), or `null` if it hasn't flipped since you came to the map. The owners the game sends just after you arrive aren't counted as flips: for those, use `last_flipped` from `/v2/wvw/matches`. |
| `tactics` | Only on objectives your own team owns: the upgrades slotted there (guild tactics and improvements), one `{slot, upgrade, ready_at}` per slot the game has sent, by slot number. `upgrade` is the slotted upgrade's id (`null` while not known); `ready_at` is when its cooldown ends, Unix time in milliseconds, or `null` when it is ready. An empty list means nothing is slotted that the game has told axidps of. Other teams' objectives never have this field, whatever the game holds. |

A recently flipped objective is under Righteous Indignation for a few minutes after
`flipped_at`, so a plugin can count that down itself.

The feed needs axidps 1.0.25 or later: check `(axidps.events || []).includes("wvw")`. `you` and
`worlds` are missing with an axidps older than 1.1.4; `you.supply` and `tactics` with one older
than 1.1.5 (and until the game is restarted after updating, since they come from the in-game
part): treat a missing `tactics` as "not known", not "nothing slotted".

The `upgrade` ids are the game's own. They are expected to be the GW2 API's guild upgrade ids
(`/v2/guild/upgrades`, the ids `/v2/wvw/matches` lists in `guild_upgrades`), but this hasn't been
confirmed in game yet.

## Hotkeys

List the keys your plugin wants in the manifest's `hotkeys`, and the player binds them in the
hub's Hotkeys page (and on your plugin's page):

```json
"hotkeys": [
  {"id": "start", "name": "Start or stop the timer", "default": "Ctrl+Shift+T"},
  {"id": "reset", "name": "Reset the timer"},
  {"id": "interact", "name": "Note the NPC", "default": "F", "passThrough": true}
]
```

```js
axidps.on("hotkey", h => {
  if (h.id === "start") toggleTimer();
  if (h.id === "reset") resetTimer();
});
```

- A hotkey starts on its `default` unless another plugin already has that key; then it stays
  unbound until the player binds it to another key. Without a `default` it starts unbound. The
  player can change or clear any of them, and a key belongs to one hotkey at a time.
- `passThrough: true`: the game gets the key too; use it for a key that means something in the
  game, like F for interact. It belongs to the hotkey, so it follows the key the player binds.
- Keys are written like `Ctrl+Shift+K`: any of `Ctrl`, `Shift`, `Alt`, then `A`–`Z`, `0`–`9`,
  `F1`–`F24`, `Num0`–`Num9`, `Insert`, `Delete`, `Home`, `End`, `PageUp`, `PageDown`, `Up`,
  `Down`, `Left`, `Right`, `Space`, `Backspace`, `Tab`, `Enter`, `Pause` or one of
  ``- = [ ] \ ; ' , . / ` `` (a US keyboard's names). A `default` can't be `Alt+Shift+M`, `H` or `L`, which axidps's own
  keys start on (the player can move those, and then bind them to plugins).
- The game sees a bound key only when its hotkey is `passThrough`. Hotkeys don't fire while the
  player types in the game's chat. An older axidps keeps the key from the game even with
  `passThrough`. You get only your own hotkeys, never other keys.
- Hotkeys need axidps 1.0.7 or later (`(axidps.events || []).includes("hotkey")`); an older one
  loads the plugin without them.

## Channels

Plugins can talk to each other on named channels. Each plugin lists the channels it uses in its
manifest; a message reaches only plugins that list the same one:

```json
"channels": ["raid.timers"]
```

```js
axidps.send("raid.timers", {pull: Date.now() + 10000});
axidps.on("channel", m => {
  if (m.channel === "raid.timers") startCountdown(m.data.pull);
});
```

- Names are 3–48 characters of `a-z 0-9 . -`, at most 8 per plugin. Pick one unlikely to clash,
  like `yourname.timers`.
- `data` is anything JSON, at most 16 KB. Every window of every other plugin that lists the
  channel gets it, and your own plugin's other windows too, but not the window that sent it.
  Nothing is kept: a window that loads later doesn't get earlier messages.
- At most 20 messages a second per plugin; more are dropped.
- The player sees the channels on your plugin's card ("Shares messages with other plugins on
  …"), and a new channel in an update needs their OK again, like a new network host.
- Anything you send can be read by any plugin that lists the channel, whatever it may otherwise
  read. Don't pass on data from a deeper permission (positions, combat events, builds) that the
  player wouldn't want another plugin to have.
- Channels need axidps 1.0.7 or later; an older one ignores `channels` and has no `send`.

## The GW2 API

With the `gw2api` permission your plugin can read the player's account from the
[GW2 API](https://wiki.guildwars2.com/wiki/API:Main). The player saves their API keys, one per
account if they play several, on the hub's Accounts page; your plugin never sees one. It
asks for a token instead:

```json
"permissions": ["gw2api"],
"gw2api": ["account", "wallet"],
"network": ["api.guildwars2.com"]
```

```js
const t = await axidps.gw2api.token();
if (!t.token) return showNote("Add a GW2 API key in the hub (Accounts) to see your wallet.");
const wallet = await fetch("https://api.guildwars2.com/v2/account/wallet?access_token=" + t.token).then(r => r.json());
```

- Which key: the one for the account the player is logged into (the account of the live feed's
  own player, the one with `me`). If none of the keys is for that account, or axidps hasn't seen
  which account it is yet (it learns it from the squad or party list), it is the first key in the
  list. Every key has the `account` permission (the hub refuses keys without it).
- `token()` resolves to `{token, permissions, expires}`: a subtoken of that key, limited
  to the permissions in your manifest's `gw2api` that the key has (`permissions` says which),
  good until `expires` (an hour; ask again after). axidps hands back the same token while it has
  10 minutes left. Without a key, or when the key has none of them, it resolves to
  `{token: null, error}`.
- List `api.guildwars2.com` in `network`, or your `fetch` is refused.
- `gw2api` is a basic permission (since axidps 1.0.25; before that it needed the registry's
  review). The player sees the GW2 API permissions on its card, and adding one in an update needs
  their OK again.
- Needs axidps 1.0.7 or later: check `typeof axidps.gw2api === "object"`.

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

## The players feed

The `players` event's value: who is around you, by team and specialization, and who fought this
fight. Only plugins whose manifest names `enemies` get it, and it is never part of the `fight`
feed. axidps core writes it with the live feed, at most twice a second and only when it
changes, also between fights, since players arrive and leave then.

```json
{
  "you": {"team": 2},
  "teams": [{"team": 2, "colour": "blue", "name": "Blue"},
            {"team": 5, "colour": "red", "name": "Red"}],
  "players": [
    {"team": 5, "prof": "Guardian", "spec": "Firebrand", "squad": false, "self": false,
     "here": true, "fought": true}
  ],
  "fight": {"active": true}
}
```

| Field | Meaning |
| --- | --- |
| `you` | `{team}`: your team id, or `null` before it is known. |
| `teams` | One entry per team among the rows, plus yours: `{team, colour, name}`. `colour` is `"red"`, `"blue"`, `"green"` or `null` (no colour, for example outside WvW); `name` is `"Red"`, `"Blue"` or `"Green"`, else `"Team N"`. |
| `players` | One row per player in range now or who fought this fight, you included. Pets, minions, clones and NPCs are never rows. Sorted by team, then spec, then `squad`. |
| `fight` | `{active}`: whether a fight is running. Between fights, `fought` shows the last fight and resets when the next one starts. |
| `truncated` | `true` when there were more than 400 rows and the rest were left out. Absent otherwise. |

Each row has seven fields:

| Field | Meaning |
| --- | --- |
| `team` | The player's team id, or `null` if not known. |
| `prof` | Profession name, or `null` if not known. |
| `spec` | Elite specialization name, or the profession name when there is none; `null` if not known. |
| `squad` | `true` if the player is in your squad. |
| `self` | `true` for you. |
| `here` | `true` if the player is in range now. A player who fought and then left range keeps a row with `here: false` until the next fight starts. |
| `fought` | `true` if, this fight, the player (or their pet, minion or clone) hit a player on another team for damage, or applied a condition to one. |

Rows are anonymous: they carry no character or account names, no ids, no positions, and nothing
that tells one player from another between updates. Their order says nothing about when a player
arrived. A map change empties `teams` and `players` until the new map's players arrive.

## Theming

The SDK sets the player's theme on your page as CSS variables and keeps them current. Use them
and your window matches every theme (`midnight glass terminal ember verdant frost contrast`).

Colours (the `look` event's `tokens`, set as `--<name>`):

| Variable | Use |
| --- | --- |
| `--bg`, `--bar` | Window and title bar background. |
| `--raise`, `--raise-hi` | Raised surfaces (rows, cards), and their hover. |
| `--btn`, `--btn-hi` | Buttons, and their hover. |
| `--line`, `--line-hi` | Borders and dividers, and a stronger one. |
| `--text`, `--title`, `--dim`, `--faint` | Body text, headings, secondary and faint text. |
| `--accent`, `--accent-hi`, `--accent-line`, `--accent-soft` | The accent colour, a lighter one, an accent border, and an accent tint. |
| `--good`, `--bad` | Good and bad numbers. |
| `--tip` | Tooltip background. |

The player's opacity setting is already applied to `--bg`, `--bar`, `--raise` and `--raise-hi`.
Your page's own background is transparent: the window around it draws the background.

Shape and type (the `look` event's `style`):

| Variable | Use |
| --- | --- |
| `--font` | The font stack. IBM Plex Sans, Fira Code and Lato are included. |
| `--fs` | Font size, with the player's text size applied. |
| `--r`, `--rs` | Window and control corner radius. |
| `--bw` | Border width. |
| `--rh`, `--bh` | Table row height and title bar height, for the text size and compact mode. |
| `--text-scale` | The text size as a factor (`1` is Normal). Multiply your own fixed sizes by it: `font-size: calc(16px * var(--text-scale))`. |

The SDK also adds the class `compact` to `<body>` in compact mode and `caps` for themes with
uppercase titles and headers. Compact mode is spacing only: it makes `--rh` and `--bh` smaller
but leaves the text at the player's text size, so use it for padding, not font sizes.

The `look` event's other fields: `theme` (the theme id), `style.bar` (`"fill"`, `"flat"` or
`"line"`), `style.rows` (`"fill"` or `"line"`, how meter rows draw their bars), `style.caps`,
`opacity` (0.2–1), `compact` (bool), `rows` (the most table rows the player wants shown,
1–50) and `textScale` (the Text size setting as a factor: `0.8`, `0.9`, `1`, `1.15`, `1.3` or
`1.5`, for Smallest, Small, Normal, Large, Larger and Largest). `style.fs`, `style.rh` and
`style.bh` stay the theme's own values; the CSS variables above have the text size and compact
mode applied.

A page in the hub (the `frame` event's `page`, shown on your plugin's page) keeps the hub's text size: its
`--text-scale` is `1` and `--fs` is the theme's, though `textScale` still reports the setting.

The SDK's base styles make the page transparent, set the font, turn off text selection, and make
`<body>` `inline-block` and as wide as its content, so the window fits it.

## Wire protocol

The SDK does all of this for you; it is here for reference. Frame and page talk with
`postMessage`. Every message is an object `{axidps: 1, type, ...}`. The page knows which frame a
message came from by its sender alone, so a frame can only speak for itself.

Frame to page:

| `type` | Fields | |
| --- | --- | --- |
| `hello` | | The SDK has loaded (sent once per page load). |
| `resize` | `w`, `h` | The page's size in px. |
| `title` | `text` | Title bar text (at most 80 characters). |
| `status` | `text`, `live` | Status text (at most 80 characters) and whether it is live. |
| `settings` | `value` | Save this object as the window's settings (at most 16 KB as JSON). |
| `log` | `level`, `msg` | `"warn"` or `"error"`, and the message. |
| `pong` | `n` | The answer to `ping`. |
| `textures` | `rules` | This plugin's icon rules (at most 64; only with the `textures` permission). |
| `world` | `markers` | This plugin's world markers (at most 64; only with the `world` permission). |
| `toast` | `text`, `kind` | A notice (at most 140 characters; `kind` `"info"`, `"good"` or `"bad"`, or left out). |
| `sound` | `name` | A sound to play: a built-in name or a `.wav` path in the plugin. |
| `channel` | `channel`, `data` | A message on one of the manifest's `channels` (data at most 16 KB as JSON). |
| `gw2token` | `n` | Ask for a GW2 API token (only with the `gw2api` permission); `n` comes back in `gw2token`. |
| `copy` | `n`, `text` | Text for the clipboard (at most 4096 characters); `n` comes back in `copied`. |
| `typing` | `on` | One of the page's text fields took (`true`) or lost (`false`) focus. |

Page to frame:

| `type` | Fields | |
| --- | --- | --- |
| `ready` | `plugin`, `window`, `api`, `permissions` | The answer to `hello`. |
| `settings` | `value` | The window's settings. |
| `look` | `theme`, `tokens`, `style`, `opacity`, `compact`, `rows`, `textScale` | The theme and display settings. |
| `edit` | `on` | Arrange mode on or off. |
| `fight` | `feed` | The live feed (only with the `fight` permission). |
| `players` | `players` | The players feed (only with the `enemies` permission). |
| `squad` | `squad` | The squad feed (only with the `squad` permission). |
| `combat` | `batch` | New combat events (only with the `combat` permission). |
| `logs` | `logs` | The saved logs (only with the `logs` permission). |
| `position` | `position` | Your position and camera, and your squad's with `squad` (only with the `position` permission). |
| `build` | `build` | Your build, or `null` (only with the `build` permission). |
| `game` | `game` | What the game is doing (only with the `game` permission). |
| `hotkey` | `hotkey` | `{id}`: one of the manifest's `hotkeys` was pressed. |
| `ping` | `n` | Sent every 2 s; answer with `pong`. |
| `channel` | `channel`, `from`, `data` | A message from plugin `from` on one of the manifest's `channels`. |
| `gw2token` | `n`, `token`, `error` | The answer to `gw2token`: `{token, permissions, expires}` or `null` with an `error`. |
| `copied` | `n`, `ok` | Whether the `copy` numbered `n` reached the clipboard. |
| `key` | `key` | A key for the focused text field: a character or an editing key's name (hub pages only). |
| `unfocus` | | axidps stopped sending keys (a click outside the hub, the hub closed): the field loses focus. |

After `hello` the page sends `ready`, `settings`, `look`, `edit`, then `fight`, `players`, `squad`, `position`, `build` and `game` (each only with its permission). The page drops
any message that isn't one of these with fields of the right types.

## Versioning

`api` is the major version of everything in this guide. Within version 1, calls, events,
message types and fields are only ever added, never removed or changed. The overlay serves
`/_sdk/axidps.js` itself, so your plugin always runs with the SDK that matches the player's
axidps. A plugin for a later `api` is listed as "needs a newer axidps" instead of loading. A
breaking change would come as a new `api` that axidps loads beside the old one; see
[API versions](README.md#api-versions) for how an old one is retired.

So a plugin can run on an axidps older than a feature it uses: check before relying on one.
Events are listed in `axidps.events`; calls are checked with `typeof`, like
`typeof axidps.window.close === "function"`. A permission whose API an older axidps lacks is
still granted there, it just gives nothing.
