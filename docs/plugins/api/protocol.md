# Wire protocol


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
| `listen` | `event` | `"combat"`: send this window combat batches (the SDK sends it when the first `on("combat")` handler is added). Without it a window gets none. |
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
| `combat` | `batch` | New combat events (only with the `combat` permission, after `listen`). |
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
