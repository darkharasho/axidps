# Permissions and trust

A plugin is someone else's code running over your game, so axidps limits it in three layers:

1. **The sandbox.** Every plugin, always. A plugin window is a locked-down web frame that sees
   nothing but what axidps sends it.
2. **Permissions.** What the plugin asks for in its manifest: which data feeds and features it
   gets, and which web hosts it may talk to. The player sees the list and allows it.
3. **Trust.** Who vouched for the plugin. Basic permissions need no one; deeper permissions only
   load once the axidps registry has approved the plugin, checked by signatures built into axidps.

```mermaid
flowchart LR
  M["Manifest<br/>permissions + network"] --> C{"Player turns it on"}
  C --> L{"Any deeper permission?"}
  L -- "no" --> R["Loads in the sandbox"]
  L -- "yes" --> T{"Granted by its trust?<br/>(Verified, Approved, Dev pass)"}
  T -- "yes" --> R
  T -- "no" --> N["Needs verification<br/>(doesn't load)"]
```

## Permissions

| Permission | Level | What it gives | The player sees |
| --- | --- | --- | --- |
| `fight` | basic | The [live feed](api/fight-feeds.md#the-live-feed): your squad's damage, support, defense, healing and boons, the timeline and Details, 3 seconds after it happens. | "Reads your fight data, 3 seconds late" |
| `fight-live` | deeper | The same feed as it happens. A plugin that names it needs nothing else for the feed. See [Live fight data](#live-fight-data). | "Reads your fight data as it happens" |
| `squad` | basic | The [squad feed](api/game-feeds.md#the-squad-feed): who is in your squad or party, between fights too, with groups, commander tag and up/down/dead. No positions. | "Reads your squad and party" |
| `game` | basic | The [game feed](api/game-feeds.md#the-game-feed): your map and game mode, whether you're in the world or on a loading screen, whether the map or the chat box is open, whether you're in combat, your mount, and your character's name and instance. No positions. | "Knows your map, game mode, character name and instance" |
| `gw2api` | basic | A [GW2 API token](api/hotkeys-channels-gw2api.md#the-gw2-api): a subtoken of one of the player's API keys (the key for the account being played, else the first key in the list), limited to the GW2 API permissions the manifest's `gw2api` lists, good for an hour. Never the key itself. Also list `api.guildwars2.com` in `network`. | "Uses your GW2 API key, through a limited key that lasts an hour", plus "GW2 API: …" |
| `enemies` | deeper | The [players feed](api/fight-feeds.md#the-players-feed): anonymous team and spec of everyone around you, enemies included. With `wvw`, also the upgrades other teams have slotted in their objectives (never their cooldowns). | "Reads players around you, enemies included, and other teams' WvW upgrades" |
| `wvw` | basic | The [wvw feed](api/game-feeds.md#the-wvw-feed): who owns each WvW objective on your map, and when it flipped, and the matchup (your team and each colour's world), as the game reports it, plus your carried supply and your own team's slotted tactics and their cooldowns. Nothing the game doesn't already show you; other teams' upgrades only with `enemies`, never their cooldowns. | "Knows who owns each WvW objective on your map and when it flipped, your team's tactics and your supply" |
| `textures` | deeper | [`axidps.textures`](api/world-and-files.md#axidpstextures): restyle the game's commander tags, markers and target icons. | "Changes how the game's icons look (commander tags, markers, targets)" |
| `combat` | deeper | The [combat feed](api/fight-feeds.md#the-combat-feed): hits, condition damage, heals, boons, casts and downs as they happen, where your squad is involved. Also WvW siege as your squad or an ally places it (allies outside your squad unnamed). Otherwise never events between players outside your squad, and never enemy siege or positions. | "Reads combat events involving your squad (hits, heals, boons, casts) and siege your side places" |
| `logs` | deeper | The [logs](api/fight-feeds.md#saved-logs) axidps saved this session: the list as they are written, and each file's bytes through `axidps.logs.fetch`. | "Reads the fight logs axidps saves" |
| `files` | deeper | [`axidps.files`](api/world-and-files.md#axidpsfiles): a folder on your PC for this plugin, up to 1 GB: files it downloads from its `network` hosts and files you pick. Nothing else on disk. | "Downloads and keeps files on your PC (up to 1 GB)" |
| `world` | deeper | [`axidps.world`](api/world-and-files.md#axidpsworld): markers drawn over the game world, at a point, over you, over a squad mate or the commander (those two with `squad` too), and [world layers](api/world-and-files.md#world-layers): many icons and trails for a map, like a marker pack (textures and trail files with `files` too). The plugin says where; axidps draws, and the plugin never learns where a squad mate is from it. | "Draws over the game world" |
| `position` | deeper | The [position feed](api/game-feeds.md#the-position-feed): your position, facing and camera, the map, and whether the map is open. With `squad` too, where your squad mates and the squad markers are. Never anyone outside your squad. | "Reads your position and camera" (with `squad`, also "Sees where your squad mates are") |
| `build` | deeper | The [build feed](api/game-feeds.md#the-build-feed): your own character's profession, specializations and traits, skill bar, weapon set and equipped gear (items, stats, upgrades, infusions), as game ids. Never anyone else's. | "Sees your gear and build" |
| `cursors` | privileged | Replaces the game's mouse cursors with the player's images. Built-in plugins only. | "Changes your mouse cursor" |
| `outline` | privileged | The character outline. Built-in plugins only. | "Outlines your character" |

- **Basic** permissions (`fight`, `squad`, `game`, `gw2api` and `wvw`) load for any plugin once the player enables it.
  `fight` gives the fight numbers 3 seconds late; `fight-live` is the deeper one.
- **Deeper** permissions load only when the plugin's [trust](#trust) grants them. Until then the
  plugin is listed with "Needs verification" and none of it loads, not even its basic parts.
- **Privileged** permissions are for plugins built into axidps. Any other plugin that names one
  doesn't load.
- Any other name makes the manifest invalid. That includes a permission newer than the
  player's axidps: `game` needs axidps 1.0.7 or later, `wvw` 1.0.25 and `fight-live` 1.5.0, and an
  older one doesn't load a plugin that names them.

Everything else in the [API](api.md) (settings, the window, theming, the `perf` and `frame`
events, the helpers) needs no permission.

### Network hosts

A plugin can't reach the internet unless its manifest lists the hosts in `network`:

```json
"network": ["api.example.com", "*.cdn.example.com"]
```

- HTTPS on port 443 only, with `fetch`, `XMLHttpRequest` and images.
- `*.example.com` covers any subdomain, not the bare domain.
- Public names only: no IP addresses, no single-label names like `localhost`, no `*.com`, and
  nothing under `.localhost`, `.local`, `.lan`, `.internal` or `.home.arpa`.
- Each host shows on the plugin's card as "Talks to `<domain>`".

### Consent

The plugin's page in the hub (and its page in the Marketplace) lists one line per permission
and host. Turning it on, or installing it from the store, allows exactly that list. If a later version asks for more (a new permission or a new host), the
plugin is switched off until the player turns it on again. A version that asks for the same
or less keeps running.

## The sandbox

What every plugin window can and can't do, whatever its permissions:

- Each window is an `<iframe sandbox="allow-scripts">` with its own opaque origin. It can't
  reach the overlay page, other plugins, or the player's files. There is no `localStorage`,
  cookies or IndexedDB; use `axidps.settings`. Popups, dialogs (`alert`), forms and navigating
  the overlay are not available.
- The Content-Security-Policy allows scripts, styles, fonts and images from your own folder,
  inline scripts and styles, and `data:` images. `fetch` and `XMLHttpRequest` may reach only
  your `network` hosts, over HTTPS (images may load from them too). No workers, no nested
  frames, nothing else. Redirects aren't followed: a request your host answers with a redirect
  fails, so point `fetch` at the final URL. Your window can't navigate to a web page either,
  even one on your own hosts: load data with `fetch` and render it yourself.
- Hosts are checked by name, not by address. A name you declare could later be pointed at the
  player's own network, but only HTTPS on port 443 is allowed, and a device there can't present
  a valid certificate for your domain, so such a connection fails.
- Nothing from the game reaches a frame except the messages in the
  [wire protocol](api/protocol.md), and the feeds only with their permissions. A frame can
  only speak for itself: the page knows which frame sent a message by its sender alone.
- Developer mode changes how fast you see your work, never what a plugin may do: the sandbox,
  the Content-Security-Policy and the permissions stay the same.

## Trust

Each plugin gets one trust level, shown beside its name in the hub's Marketplace and on its page:

| Level | Card shows | Deeper permissions it grants |
| --- | --- | --- |
| Bundled | nothing | All it names: it ships with axidps. |
| Verified | verified | Those approved for this exact version and its exact files. Someone read this version's code. |
| Permissions approved | Permissions approved | Those in the plugin's standing approval, for versions the store lists with those exact files. darkharasho approved what the plugin can do; this version's code wasn't read. |
| Dev | dev | Those in the author's developer pass, in developer mode only. See [Developer passes](#developer-passes). |
| Unverified | unverified | None. Basic permissions still work. |
| Revoked | revoked | None, and the plugin doesn't load. The card says why. |

### Live fight data

With `fight`, a plugin gets the [live feed](api/fight-feeds.md#the-live-feed) 3 seconds after it
happens, like arcdps's own delayed API. That's enough for a meter, a recap or a log, but not for
turning fight numbers into a prompt to act mid-fight (see the [AxiDPS tenets](../tenets.md)).
A plugin that needs the numbers as they happen names `fight-live` instead. It is a deeper
permission like any other: it loads once the plugin is verified or approved for it, and the review
checks the plugin against the tenets. Plugins built into axidps get the feed as it happens.

axidps decides in this order and takes the first that applies:

1. **Revoked?** If the registry pulled the plugin (every version) or this version with these
   files, it doesn't load. AxiDPS checks the store every hour, so a running plugin that gets
   revoked is turned off within the hour.
2. **Hashed?** axidps hashes the plugin's files (the tree hash). If they can't be hashed, the
   plugin is Unverified.
3. **Approved version?** An approval for this id, version and tree hash makes it Verified,
   unless that verification was revoked.
4. **Standing approval?** A standing approval for the id makes it Permissions approved, but only
   for a version the store lists with these exact files.
5. **Developer pass?** In developer mode, for a plugin you added yourself (not a store
   install), a live pass for your developer key makes it Dev.
6. Otherwise it is Unverified.

Changing a single file of an approved plugin changes its tree hash, so it falls back to
Unverified and its deeper permissions stop loading.

### Signatures

axidps checks trust itself; it never takes a server's word for it. The Marketplace's
`index.json` comes from the [axidps-plugins](https://github.com/darkharasho/axidps-plugins)
registry, and two kinds of Ed25519 keys are built into axidps:

- **The index key** signs `index.json`. It vouches for the listing only: which plugins and
  versions exist and where their zips are. It can never grant more than basic.
- **The approver key** signs each approval, standing approval, developer pass and
  `revoked.json` on its own. Only these grant deeper permissions or take them away. Its private
  half never leaves the owner's password manager.

Each signed item is checked on its own, and a bad one is skipped with a log line. `revoked.json`
has a sequence number that only goes up: axidps remembers the highest it has seen, ignores an
older copy, and drops every grant when the newest revocation list is missing, so an old index
can't bring back something that was revoked.

The store downloads packages only from the registry's own releases, checks each against the
index before unpacking, and only ever replaces or removes folders it installed itself. A plugin
folder you added by hand with the same id is left alone.

### Getting verified

Publish your plugin to the store with a pull request to
[axidps-plugins](https://github.com/darkharasho/axidps-plugins) (see its
[publishing guide](https://github.com/darkharasho/axidps-plugins/blob/main/docs/publishing.md)).
Basic-only plugins are listed as Unverified, automatically once their checks pass. To ask for
Verified or for deeper permissions, set `"verify": true` in your registry entry and list them in
`elevated`; the owner reviews the package against the
[verification checklist](https://github.com/darkharasho/axidps-plugins/blob/main/docs/verification.md):
readable source, every network host and deeper permission explained in your README, nothing
against the [AxiDPS tenets](../tenets.md) and nothing against ArenaNet's third-party tool policy.

### Developer passes

A developer pass lets your own unverified plugin use deeper permissions while you build it.
It works in developer mode only, never for store installs, and only until it expires.

To ask for one, run `axidps plugin dev-key`. It makes a key on this machine the first time and
prints `public key: ...`. Send that key and your GitHub login to the axidps owner (`darkharasho`).

`axidps plugin dev-key --new` makes a new key. A new key cancels any pass you already have.

A pass names your GitHub login, your developer key, the plugin ids it covers (exact, or
`yourname.*`), the deeper permissions it grants and an expiry date. It can be revoked like
anything else the approver signs.

### Store testers

The owner keeps a list of store testers. Testers see plugins that aren't public yet, marked
**Testers** in the store, and preview versions of public plugins, marked **Preview**. Both
update the usual way: a tester on `0.2.0-beta.1` gets `0.2.0-beta.2`, then `0.2.0`.

Testers use the same key as a developer pass: run `axidps plugin dev-key` and send the key and
your GitHub login to the owner. Nothing else needs setting up, and developer mode isn't needed.
Once you're on the list, `axidps plugin dev-key` says `store tester: yes` (after the store has
refreshed). The store also says so at the top.

Being a tester only changes what the store shows you. A preview still needs approval for any
reviewed access, like any other version. If you leave the list, plugins you installed keep
working: a hidden plugin stays in the store so you can uninstall it but gets no more updates,
and a preview updates to the next public version.
