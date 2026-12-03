# Plugin API reference

Everything a plugin page can call, hear and read. For building and testing a plugin, start with
the [plugin guide](README.md); for what a plugin is allowed to do and who decides, see
[Permissions and trust](permissions.md).

The reference is split into pages:

| Page | What's in it |
| --- | --- |
| [The SDK](api/sdk.md) | Loading the SDK, events, settings, your window, pop-ups, text fields, notices and helpers like `specIcon` and `buffIcon` |
| [Fight feeds](api/fight-feeds.md) | The live feed, the combat feed, the players feed and saved logs |
| [Game feeds](api/game-feeds.md) | The squad, position, game, wvw and build feeds |
| [Hotkeys, channels and the GW2 API](api/hotkeys-channels-gw2api.md) | Keys the player binds, messages between plugins, GW2 API tokens |
| [Game icons, the world and files](api/world-and-files.md) | `axidps.textures`, `axidps.world` and world layers, `axidps.files` |
| [Theming](api/theming.md) | CSS variables and body classes that follow the player's theme |
| [Wire protocol](api/protocol.md) | The `postMessage` messages under the SDK, for reference |

## At a glance

The whole API lives on `window.axidps`, set by the SDK the overlay serves at `/_sdk/axidps.js`.
Most of it needs no permission; the data feeds and the icon styling do.

| Area | Member | Kind | Needs |
| --- | --- | --- | --- |
| Lifecycle | [`ready(fn)`](api/sdk.md#axidpsreadyfn) | call | |
| Events | [`on("fight")`](api/fight-feeds.md#the-live-feed) | event | `fight` |
| | [`on("squad")`](api/game-feeds.md#the-squad-feed) | event | `squad` |
| | [`on("players")`](api/fight-feeds.md#the-players-feed) | event | `enemies` (verified) |
| | [`on("combat")`](api/fight-feeds.md#the-combat-feed) | event | `combat` (verified) |
| | [`on("logs")`, `logs.fetch(name)`](api/fight-feeds.md#saved-logs) | event, call | `logs` (verified) |
| | [`on("position")`](api/game-feeds.md#the-position-feed) | event | `position` (verified); squad mates also need `squad` |
| | [`on("build")`](api/game-feeds.md#the-build-feed) | event | `build` (verified) |
| | [`on("game")`](api/game-feeds.md#the-game-feed) | event | `game` |
| | [`on("wvw")`](api/game-feeds.md#the-wvw-feed) | event | `wvw` |
| | [`on("hotkey")`](api/hotkeys-channels-gw2api.md#hotkeys) | event | manifest `hotkeys` |
| | [`on("channel")`, `send(channel, data)`](api/hotkeys-channels-gw2api.md#channels) | event, call | manifest `channels` |
| | [`on("look")`](api/theming.md) | event | |
| | [`on("edit")`, `on("settings")`, `on("perf")`, `on("opened")`, `on("frame")`](api/sdk.md#axidpsontype-fn) | event | |
| Storage | [`settings.get()`, `settings.set(obj)`](api/sdk.md#axidpssettings) | call | |
| | [Manifest `settings`](api/sdk.md#settings-in-the-hub) (options in the hub) | manifest | |
| Window | [`window.setTitle`, `setStatus`, `autoSize`, `resize`, `tip`, `toggle`, `close`, `show`, `hide`, `place`](api/sdk.md#axidpswindow) | call | |
| GW2 API | [`gw2api.token()`](api/hotkeys-channels-gw2api.md#the-gw2-api) | call | `gw2api` |
| Notices | [`toast(text, kind)`, `sound(name)`, `copy(text)`](api/sdk.md#notices-sounds-and-the-clipboard) | call | |
| Game icons | [`textures.targets`, `textures.set(rules)`, `textures.clear()`](api/world-and-files.md#axidpstextures) | call | `textures` (verified) |
| World | [`world.set(markers)`, `world.clear()`, `world.shapes`](api/world-and-files.md#axidpsworld) | call | `world` (verified); squad anchors also need `squad` |
| | [`world.layer(name)`: `set`, `hide`, `show`, `clear`](api/world-and-files.md#world-layers) | call | `world` (verified); textures and trail files also need `files` |
| Files | [`files.download`, `import`, `list`, `stat`, `usage`, `read`, `write`, `remove`](api/world-and-files.md#axidpsfiles) | call | `files` (verified); downloads also need `network` |
| Helpers | [`fmt`, `clock`, `esc`, `profColor`, `specIcon`, `buffIcon`, `BUFFS`, `fightStatus`, `emptyText`, `api`](api/sdk.md#helpers) | value | |
| Network | `fetch` / `XMLHttpRequest` to your [`network`](permissions.md#network-hosts) hosts | browser | manifest `network` |
| Look | [CSS variables and body classes](api/theming.md) | CSS | |

"Verified" means the permission is a deeper one: it only loads once the registry has approved
the plugin (see [Trust](permissions.md#trust)). Underneath the SDK is a small
[`postMessage` protocol](api/protocol.md); you never need to use it directly.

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
