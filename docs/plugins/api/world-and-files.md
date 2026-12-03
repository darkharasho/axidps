# Game icons, the world and files

Restyling the game's icons, drawing over the game world, and keeping files on the player's PC. All three need a verified permission.

## `axidps.textures`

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

## `axidps.world`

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
| `at` | Where: `"self"` (over you), `"commander"` (over your squad's commander), `{account}` (over that squad mate), or `[x, y, z]`, a point in metres on MumbleLink's axes (see [The position feed](game-feeds.md#the-position-feed)). `"commander"` and `{account}` need `squad` as well; a squad mate too far away to be seen has no marker until they are near. |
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

### World layers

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
is the map id (the `map` of the [game feed](game-feeds.md#the-game-feed)), a whole number from 1; `icons` and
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

## `axidps.files`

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
