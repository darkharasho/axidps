# Working on the overlay page

The overlay page is `apps/axidps-overlay/page` (`index.html`, `ui.js`, `hub-model.js`,
`plugin-host.js` and friends). In game, the overlay host renders it offscreen with Servo into a
2048×2048 atlas, and the DLL draws each window from its spot in the atlas to its place on the
screen. You don't need the game to work on it. From fastest to slowest:

- **The workbench**: the page in your browser, any hub state picked from a panel, reloaded on save.
- **The Servo lane**: the same state drawn by the real overlay host, beside the browser's.
- **The contact sheet**: every hub page in two themes, drawn by both, on one page.

Check in game last.

## Start the preview

From a checkout:

```sh
CARGO_BUILD_JOBS=6 nice -n 19 cargo build -p axidps-app
O=apps/axidps-overlay
target/debug/axidps plugin preview --page $O/page --sdk $O/sdk --plugins $O/plugins
```

This prints the workbench's address, `http://127.0.0.1:8711/workbench.html`; `--port` changes
the port and `--no-open` keeps the browser closed. Saving a file in the page or SDK folder
reloads the page. Pass a plugin folder as well (`axidps plugin preview path/to/plugin …`) to work
on a plugin and the overlay together; saving the plugin reloads just its frames.

## The workbench

The left side of `workbench.html` picks what to show: the hub page (every built-in page, plus
each plugin's page, each window's page and each store page), the theme, the screen size, a
settings search, and the demo flags below. The right side is the overlay at that screen's real
size, scaled to fit (set **Zoom** to 100% for real size). Windows sit where the game would put them, not where they
sit in the atlas.

Everything is in the workbench's address, so **Copy link** gives someone else the same view.
Clicks inside the overlay are followed: open another page in the hub and the **Page** list
follows it. **Open alone** opens the overlay page without the workbench.

## Demo flags

The workbench builds `index.html?demo&…`. You can also open that address yourself: from the
preview, or as a `file://` page (everything but the sample plugin, whose frames need the
preview's SDK).

| Flag | What it adds |
|---|---|
| `hub` | The hub open. |
| `onscreen` | Windows at their screen positions instead of their atlas spots (the workbench's default). |
| `sample` | Squad Timer, a sample plugin that is on and uses everything a plugin page can show: settings, a hub frame, Pop out, hotkeys, an update and a notice. Its files are `page/demo-plugin/`. |
| `plugson` | Every listed plugin on. |
| `popped` | The first plugin page that can pop out, popped out. |
| `store` | The Marketplace with a canned list. |
| `clash` | An addon clash (Other addons' note and the sidebar's dot). |
| `custom` | Three custom windows; with `many`, eight. `custom=boons`, `custom=dmgshare` and `custom=boontable` add those windows too. |
| `toasts` | Plugin notices. |
| `edit` | Arrange mode. |
| `details` | The Details window, open on a player. |
| `intro` | The first-run intro from the start; `intro=<ms>` holds it at that moment. |

Values:

| Value | Meaning |
|---|---|
| `page=<id>` | The hub page: `windows`, `appearance`, `hotkeys` and so on, `win:<window id>`, `plugin:<plugin id>` or `store:<plugin id>`. The old names `tab=` and `opt=` still work. |
| `theme=<id>` | `midnight`, `glass`, `terminal`, `ember`, `verdant`, `frost` or `contrast`. |
| `screen=<W>x<H>` | The game's screen size (default 2560x1440 in the workbench). The windows' room and the hub's size follow it. |
| `find=<words>` | Text typed in the settings search; with `go=1`, the first result opened. |

The demo state lives in the `if (DEMO.includes("demo"))` block near the end of `ui.js`. The
sample plugin lives in `pluginHost.sampleTimer()` and `page/demo-plugin/`; change both together.

## The Servo lane

Chrome isn't Servo: SVG filters, some CSS and font metrics come out differently. To see a state
as the game will draw it, start the preview with the Servo lane:

```sh
target/debug/axidps plugin preview --page $O/page --sdk $O/sdk --plugins $O/plugins \
  --servo [--servo-host PATH]
```

It needs:

- a checkout, so that `--page` sits beside `tools/overlay-fake-dll.py`;
- `cage`, so the host can run headless;
- a release build of the overlay host. The default is `apps/axidps-overlay/target/release/axidps-overlay`;
  pass another build with `--servo-host`.

Set the workbench's **Engine** to Servo, or to Both to see the two side by side. Then press
**Render in Servo**: about 11 s a state, one at a time. The workbench marks a render that no
longer matches the controls. The lane runs `tools/overlay-fake-dll.py --shot` on a private shared
memory file, so a running overlay isn't touched. To run it without the preview:

```sh
python3 tools/overlay-fake-dll.py --shot --screen 2560x1440 \
  --page "apps/axidps-overlay/page/index.html?demo&hub&sample&page=plugin:demo.squad-timer" \
  --plugin apps/axidps-overlay/page/demo-plugin
```

It writes `shot.png` in its `--out` folder, with the game stood in for by a grey gradient.

## The contact sheet

Before an in-game check, look over everything at once:

```sh
tools/hub-shots --servo-host apps/axidps-overlay/target/release/axidps-overlay
```

It starts the preview itself, takes the page list from the workbench, and draws every page in
Midnight and Frost through Chrome and Servo into `target/hub-shots/index.html`, with the design
mockup's page for it in the first column. **Hub only** crops each picture to the hub, and **Find**
filters the pages. A full run is about 11 minutes, almost all of it Servo.

- `--engines mock,browser` takes about 30 s.
- `--pages 'REGEX'` draws only the pages whose id matches.
- `--themes a,b` picks other themes.
- `--flags` changes the demo flags (default `hub,sample`).
- `--screen WxH` changes the screen size.

It needs `node` and `playwright-core` (`--playwright DIR` or `$PLAYWRIGHT_CORE`), and a Chrome
(`--chrome`, `$CH` or Playwright's own). Any picture that fails shows its error in its cell, and
the tool exits non-zero.

## The design mockup

The hub follows a design mockup, `docs/design/hub-mock.html`: its look, layout, wording and
controls. It's a page of its own (it loads Lucide and its fonts from a CDN) and is never shipped.
Open it directly, or tick **The design mockup beside it** in the workbench to see the mockup's page
for the one you're on, at the same scale. `?page=<id>` opens a page in it; a window, plugin or store
page it doesn't have shows its sample of that kind.

The hub's rules use the mockup's design tokens, the `--h-*` custom properties on `.hub` in
`index.html`. Its icons are Lucide's, copied into `page/icons-lucide.js` and drawn on canvases
(`icon("lucide:<name>", size, ink)` in `ui.js`). The page loads nothing from the network, so to use
an icon that isn't there yet, add it with `tools/lucide-icons <name> …`.

## Known differences

- The browser doesn't dim the game behind the hub; the DLL and the Servo lane do.
- Spec icons are missing in a checkout; installed builds have them.
- SVG filters differ between Chrome and Servo. Bake those images to PNG.
- Only the in-game check tests input, the DLL's drawing and real plugins with their
  permissions.

## Memory soak

To see how the overlay's memory behaves over a long session, without the game:

```sh
python3 tools/overlay-soak.py --minutes 30 --out /tmp/soak-mine --setup mine
python3 tools/overlay-soak.py --minutes 30 --out /tmp/soak-bare --setup bare
```

It runs the real host headless (needs `cage`, and a release build of the host) on private files,
and plays fights through the live and combat feeds: 3 minutes of fight at 400 combat events a
second, then a minute out of combat, over and over. `--setup mine` copies your saved layout and
installed plugins first; `--setup bare` has neither. Nothing in `~/.config/axidps` is written.

It writes `samples.csv` (the host's memory every 30 s) and Servo's own memory report beside it
(`AXIDPS_MEM_REPORT`), and prints what grew, by page and kind (JS heap, DOM, layout). The host
runs with software GL here, so graphics memory reads higher than in game; the JS side is the
same.

The host asks Servo for a full garbage collection every minute (`src/gc.rs`); Servo has no idle
collection of its own, and a plugin that rebuilds its HTML or reads the combat feed piles up
garbage without it. `--env AXIDPS_GC_SECS=0` turns that off, to compare.
