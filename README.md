<div align="center">

<img src="packaging/icon.png" width="96" alt="axidps">

# axidps

**A WvW combat meter, log recorder and plugin-powered overlay for Guild Wars 2.**
Windows and Linux (Proton, Steam Deck included).

[![Release](https://img.shields.io/github/v/release/darkharasho/axidps?include_prereleases&label=release&color=4c8bf5)](https://github.com/darkharasho/axidps/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/darkharasho/axidps/ci.yml?branch=main&label=CI)](https://github.com/darkharasho/axidps/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)
![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux%20%7C%20Steam%20Deck-555)

[**Download**](https://github.com/darkharasho/axidps/releases) ·
[Website](https://dps.axi.link) ·
[User guide](docs/guide/README.md) ·
[Write a plugin](docs/plugins/README.md) ·
[API reference](docs/plugins/api.md) ·
[Permissions](docs/plugins/permissions.md)

<img src="docs/assets/overlay.png" alt="The axidps overlay: damage, support, defense, healing, fight and timeline windows">

</div>

## Why axidps

axidps is built for WvW squads, and it runs and records on every map. Raid, strike, fractal
CM and training golem bosses get a log per encounter, saved at any squad size and marked Kill or
Fail in the fight list; other PvE fights get map logs, which still need 5 squad members (see
[WvW, PvE and PvP](docs/guide/logs.md#wvw-pve-and-pvp)).

- **A live meter in game.** Damage, support, defense, healing and barrier, a fight summary, a
  damage timeline and per-player details (boons included), drawn over the game in windows you
  place yourself, plus [custom windows](docs/custom-windows-stats.md) of any stats you pick.
  Seven themes, adjustable text size and opacity.
- **Standard logs, no setup.** Every fight is written as an EVTC log (`.zevtc`) to the folder
  arcdps uses, so Elite Insights and your log uploaders pick it up as they already do.
- **Healing built in.** Healing and barrier stats come with it, not as an extra addon, and
  squadmates running axidps can share theirs over the relay.
- **Plugins, safely.** Add your own windows in plain HTML, CSS and JavaScript, or install them
  from the in-game store. Each one runs in a sandbox and only gets what the player allowed.
- **Linux first-class.** Runs under Proton and on the Steam Deck, as an AppImage, with the same
  meter, logs and plugins as Windows.
- **Your own cursors.** Swap the game's mouse cursors for your own, or bring over your Custom
  Cursors setup in one click.
- **Multiboxing.** Each game client gets its own event ring, so every client is logged.
- **Stays current.** The launcher updates itself and the DLL, and only installs signed builds.

## Install

1. Download the latest release:
   - **Windows:** `axidps-<version>-Setup.exe`
   - **Linux / Steam Deck:** `axidps-<version>.AppImage` (make it executable and run it)
2. Run it. The launcher installs the in-game DLL and starts the log recorder and overlay.
3. Start Guild Wars 2.

Steam, Proton, arcdps alongside, updates and uninstalling: see [Installing](docs/guide/install.md).

| In game | |
| --- | --- |
| <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>M</kbd> | Open or close the menu (the hub) |
| <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>H</kbd> | Hide or show the overlay |

The hub is where you pick windows, arrange them, change the theme, and find plugins.

## Plugins

A plugin is a folder with a manifest and some HTML. No build step, no framework:

```json
{
  "id": "example.your-dps",
  "name": "Your DPS",
  "version": "1.0.0",
  "api": 1,
  "permissions": ["fight"],
  "windows": [{"id": "card", "title": "Your DPS", "entry": "card.html", "open": true}]
}
```

```js
axidps.on("fight", feed => {
  const me = feed?.players.find(p => p.me);
  document.body.textContent = me ? axidps.fmt(me.dps) : "—";
});
```

Preview it in your browser with a sample fight that keeps playing, reloading as you save:

```bash
axidps plugin preview my-plugin/
```

| Doc | What's in it |
| --- | --- |
| [User guide](docs/guide/README.md) | Installing, the overlay and hub, healing sharing, cursors, logs, troubleshooting |
| [Plugin guide](docs/plugins/README.md) | Building, previewing, developer mode, the manifest, limits |
| [API reference](docs/plugins/api.md) | The SDK, events, the live and players feeds, theming, the wire protocol |
| [Permissions and trust](docs/plugins/permissions.md) | Permission levels, network hosts, the sandbox, verification and signatures |
| [Example plugin](docs/plugins/example/) | A small, complete window to copy from |

Publish to the in-game store through the
[axidps-plugins](https://github.com/darkharasho/axidps-plugins) registry.

## How it works

```
GW2 process (Windows or Proton)               Host
┌──────────────────────────────┐              ┌──────────────────────────────┐
│ axidps DLL (d3d11.dll proxy) │   v2 event   │ axidps-core                  │
│  captures combat events and  │──ring file──→│  ├─ agent registry           │
│  turns itself off for any    │   (mmap)     │  ├─ fight start/end rules    │
│  feature it can't verify on  │              │  ├─ live feed → overlay      │
│  the running game build      │              │  └─ EVTC → .zevtc log folder │
└──────────────┬───────────────┘              └──────────────────────────────┘
               │ shared memory                ┌──────────────────────────────┐
               └────────────────────────────←→│ axidps-overlay (Servo)       │
                 frames ←, input →            │  meter windows, hub, plugins │
                                              └──────────────────────────────┘
```

`axidps-core` writes each log to `Documents/Guild Wars 2/axidps/logs` (inside the game's Proton
prefix on Linux): the `.zevtc` in its `zevtc` subfolder and its own `.axlog` in `axlog`. The ring is multi-producer and lock-free, and each game process
writes its own. The rings and the overlay's files live in a folder only you can use:
`/dev/shm/axidps-<uid>` on Linux (`Z:\dev\shm\axidps-<uid>` for the DLL under Proton; not
`$XDG_RUNTIME_DIR`, which Steam's container keeps private) and `%TEMP%\axidps` on Windows. A
folder by that name that another user owns is refused. Pass `--ring <path>` to `axidps-core` to
point it elsewhere.

## What's in this repo

Everything except the DLL's game-facing code. That part finds and reads the game client's
memory, and it stays in a private repo so this one isn't a ready-made map for cheat makers. The
shipped DLL is signed, and the launcher only installs signed builds.

```
crates/
  axidps-protocol/       Event format between the DLL and the host (v2)
  axidps-ringbuf/        Shared-memory ring the DLL writes and the host reads
  axidps-overlay-shm/    Shared memory between the DLL and the overlay host
  axidps-evtc/           EVTC model, encoder and .zevtc container
  axidps-core/           Fight processor: turns ring events into the live feed and EVTC logs
  axidps-app/            The launcher: installs the DLL, runs core and the overlay, updates
  axidps-plugins/        Plugin manifests, permissions, trust, store index and signatures
  axidps-mock-producer/  Fake WvW events on the ring, for working without the game
apps/
  axidps-overlay/        Overlay host (Servo), the overlay page and the plugin SDK
packaging/               Windows installer (NSIS) and Linux AppImage
docs/guide/              The user guide (also on the wiki)
docs/plugins/            Plugin guide, API reference, permissions
docs/RELEASING.md        How releases are built and published
```

## Development

Rust stable. The launcher on Linux needs `libwayland-dev libdbus-1-dev pkg-config` (or your
distro's equivalents).

```bash
cargo test --workspace

# Capture logs while the game runs
cargo run -p axidps-core -- --trigger any --min-squad 0

# Without the game: fake fights on the ring (start axidps-core first, or within 5 s)
cargo run -p axidps-mock-producer -- --fights 2
```

The overlay host is its own Cargo workspace in `apps/axidps-overlay` (Servo; see its
`rust-toolchain.toml`).

Pull requests are welcome for everything here. CI runs the public crates' tests on them; the DLL
is built only on `main` and tags.

## Community

Questions, bug reports and news are on [Discord](https://discord.gg/UjzMXMGXEg).

## License

[MIT](LICENSE)
