# Hotkeys, channels and the GW2 API

Keys the player binds for your plugin, messages between plugins, and GW2 API tokens.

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
