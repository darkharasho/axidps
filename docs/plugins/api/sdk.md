# The SDK

Loading the SDK, its events, settings, your window and the small helpers. None of it needs a permission.

Load the SDK first, in every window's HTML:

```html
<script src="/_sdk/axidps.js"></script>
```

It sets `window.axidps`. The overlay serves the copy that matches the running axidps, so never
ship your own. It also adds the overlay's fonts and base styles to your page (see
[Theming](theming.md)).

## `axidps.ready(fn)`

Calls `fn(info)` once the page has answered your frame (or at once, if it already has).
`info` is `{plugin, window, api, permissions}`: your plugin id, this window's id, the API
version (`1`) and the permissions the manifest names.

## `axidps.on(type, fn)`

Calls `fn(value)` each time the page sends `type`. A handler added later gets the latest value
at once. Each handler gets its own copy of the value. Errors thrown in a handler are logged and
don't stop other handlers.

| `type` | `value` |
| --- | --- |
| `"fight"` | The live feed (see [The live feed](fight-feeds.md#the-live-feed)), or `null` until axidps core has sent one. Only sent if the manifest names `fight`. |
| `"squad"` | The squad feed (see [The squad feed](game-feeds.md#the-squad-feed)), or `null` until core sends one. Only sent if the manifest names `squad`. Needs an axidps with the squad feed; check `(axidps.events || []).includes("squad")`. |
| `"players"` | The players feed (see [The players feed](fight-feeds.md#the-players-feed)), or `null` until core sends one. Only sent if the manifest names `enemies`. |
| `"combat"` | A batch of new combat events (see [The combat feed](fight-feeds.md#the-combat-feed)). Only sent if the manifest names `combat`. Unlike the other events it is a stream: each batch holds only events not sent before, and a handler added later gets nothing until the next batch. Check `(axidps.events || []).includes("combat")`. |
| `"logs"` | The logs axidps saved this session, newest first (see [Saved logs](fight-feeds.md#saved-logs)). Only sent if the manifest names `logs`, and only when the list changes; a closed window hears it too. Check `(axidps.events || []).includes("logs")`. |
| `"position"` | Your position and camera, up to 20 times a second while they change (see [The position feed](game-feeds.md#the-position-feed)). Only sent if the manifest names `position`. Check `(axidps.events || []).includes("position")`. |
| `"build"` | Your own gear, specializations and traits, and skill bar (see [The build feed](game-feeds.md#the-build-feed)), or `null` while you have no character in the world. Sent when it changes and once when your window loads. Only sent if the manifest names `build`. Check `(axidps.events || []).includes("build")`. |
| `"wvw"` | Who owns each WvW objective on your map and when it flipped (see [The wvw feed](game-feeds.md#the-wvw-feed)), or `null` off WvW. Sent when it changes and once when your window loads. Only sent if the manifest names `wvw`. Check `(axidps.events || []).includes("wvw")`. |
| `"hotkey"` | `{id}`: the player pressed the key bound to your hotkey `id` (see [Hotkeys](hotkeys-channels-gw2api.md#hotkeys)). Every window of your plugin hears it, open or closed. Unlike the other events it is a stream: a handler added later doesn't get the last one. Needs no permission. |
| `"channel"` | `{channel, from, data}`: another plugin sent `data` on one of your manifest's `channels`; `from` is its id (see [Channels](hotkeys-channels-gw2api.md#channels)). A stream, like `"hotkey"`. |
| `"look"` | `{theme, tokens, style, opacity, compact, rows, textScale}` (see [Theming](theming.md)). For a window with `"rows": true` in the manifest, `rows` and `compact` are that window's own (its Rows before scroll and Compact rows). |
| `"edit"` | `true` while the player is arranging windows. Your frame gets no mouse input then. |
| `"settings"` | This window's saved settings (`{}` if none). |
| `"perf"` | The game's performance over the last second, once a second: `{fps, ping, tick_rate}` (frames per second, ping in ms, server ticks per second, normally 25). `0` means not known yet. Needs no permission. |
| `"opened"` | Another of your plugin's windows opened this one with `axidps.window.toggle`: `{from, data}`, `from` being that window's id. `{from: null, data: null}` when it closed this one the same way, or the player closed it. Opened from the hub, a window hears nothing. Needs no permission. |
| `"popup"` | For a [pop-up window](#pop-up-windows) only: `{on, shown}`. `on` is false while the player has switched the pop-up off in the hub (its window's page; then `show` does nothing); `shown` is whether your plugin has it shown. Sent when your page loads (a pop-up always starts hidden), after each `show` and `hide`, and when the player flips the switch. Needs axidps 1.0.12 or later. |
| `"frame"` | What your frame sits in: `{clear, page, fixW, fixH}`. `clear` is true when the player turned on the window's see-through background, so your text sits straight over the game; `page` is true for a hub page (`"in": "hub"`). The SDK also puts the classes `axidps-clear` and `axidps-page` on `<body>`: with `axidps-clear` the text colours turn light with a dark edge on every theme, and with `axidps-page` the body is as wide as the page instead of its content. `fixW` and `fixH` are true when the player fixed the window's width or height on its page (axidps 1.7.19+): the SDK adds `axidps-fixw`, which makes the body as wide as the frame so your content reflows, and `axidps-fixh`, which lets what doesn't fit scroll. Needs no permission. |

## `axidps.settings`

- `axidps.settings.get()`: a copy of this window's settings (`{}` until they arrive).
- `axidps.settings.set(obj)`: replace this window's settings with `obj` and save them. `obj`
  must be a plain object, at most 16 KB as JSON; a larger one is not saved (the SDK logs an
  error and the settings stay as they were).

Settings are per window and are kept when the plugin is switched off and on again. They are the
only storage a plugin has.

## Settings in the hub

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

## `axidps.window`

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

## Pop-up windows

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

Clicks and the mouse wheel pass through a pop-up to the game, but hover reaches it: `:hover`
styles and `mouseover`/`mousemove` work, so a pop-up can draw its own tooltip for what's under the
pointer. Where
another axidps window sits under the pop-up, that window keeps hover. Hover on pop-ups needs
axidps 1.2.12 or later; before that the pointer passed through them too.

Pop-ups need axidps 1.0.12 or later. An older axidps ignores `popup` and shows the window as an
ordinary window (closed unless `open` says otherwise), so check
`typeof axidps.window.show === "function"` and have another way to show what it would. With an
axidps DLL older than 1.0.12, clicks over a pop-up go to it rather than to the game.

## Text fields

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

## Notices, sounds and the clipboard

None of these needs a permission. axidps draws and plays them itself, so a plugin can't make one
look like it came from the game or from axidps.

Use notices and sounds for the plugin's own events (an upload finished, a recap is ready), never
for something that happened in the fight, such as a boon dropping or an enemy casting. That
would tell the player to act, which the [AxiDPS tenets](../../tenets.md) rule out. axidps holds
to this itself: while you're in a fight, notices and sounds from plugins are dropped.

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

## Helpers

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
- `axidps.combatTypes`: the `type`s a [combat event](fight-feeds.md#the-combat-feed) can have, for
  the same check: `(axidps.combatTypes || []).includes("siege")`. axidps 1.7.17 or later.

## Errors

See [The log](../README.md#the-log). Errors (`console.error`, uncaught errors, unhandled rejections) also
count toward the developer mode error count.
