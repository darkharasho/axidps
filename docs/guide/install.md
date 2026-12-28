# Installing and updating

axidps has three parts. The **launcher** (`axidps`) installs the in-game DLL, keeps the other
two parts running and updates everything. **Core** (`axidps-core`) turns what the DLL captures
into the live meter and into logs. The **overlay host** draws the windows you see in game.

Download the latest release from the
[releases page](https://github.com/darkharasho/axidps/releases).

## Windows

1. Download `axidps-<version>-Setup.exe` and run it. Close Guild Wars 2 first: the installer
   says "Close Guild Wars 2 first." and stops while the game runs.
2. The installer is per user and needs no administrator rights. It installs to
   `%LOCALAPPDATA%\Programs\axidps`.
3. It then installs the DLL into your game folder and starts the launcher. If the game folder
   isn't writable for your account (for example under `C:\Program Files`), Windows asks once for
   administrator access. That gives your account write access to the game folder, so later
   updates need no prompt.
4. Start Guild Wars 2.

The installer also adds AxiDPS to the Start menu. You rarely need it, because AxiDPS starts with
the game.

On Windows the launcher has a tray icon (AxiDPS) with **Check for updates**, **Open fight logs
folder** (`Documents\Guild Wars 2\axidps\logs`, see [Logs](logs.md)), **Open app log** (see
[The log](troubleshooting.md#the-log)) and **Quit**. While AxiDPS doesn't work in the running
game, the menu's first line says so (see [Troubleshooting](troubleshooting.md#axidps-isnt-loaded-in-guild-wars-2)).

The installer says where it set up the game, or why it couldn't (the game wasn't found, or its
folder needs administrator access). Anything it couldn't do, the launcher finishes while it
runs.

## Linux and Steam Deck

1. Download `axidps-<version>.AppImage`, make it executable and run it. The AppImage needs
   glibc 2.39 or newer: SteamOS 3.7, Ubuntu 24.04, Debian 13 and newer.
2. Under Steam (Proton), set this launch option on Guild Wars 2, so the game loads the
   `d3d11.dll` in its folder:

   ```
   WINEDLLOVERRIDES="d3d11=n,b" %command%
   ```

3. Start Guild Wars 2.

Steam installs, Lutris, Bottles and plain Wine prefixes are supported. For a Steam install,
axidps uses that Steam library's Proton prefix for Guild Wars 2. For the others, it uses the
prefix the game folder sits in.

On KDE, the launcher adds a KWin rule that keeps the overlay host's own window off the taskbar,
the pager and Alt+Tab (it needs `kwriteconfig6`). Other desktops, such as GNOME, have no such
rule, so a window titled "axidps overlay host" shows there. Leave it open: it is the overlay.

## Finding the game

The launcher looks for the folder that holds `Gw2-64.exe`, in this order: the folder it saved
last time, the one AxiAM or AxiOM has set, the one Windows recorded for the install, then the
usual install places and every Steam library. If it finds none, it asks:

> axidps couldn't find Guild Wars 2. Pick the folder that contains Gw2-64.exe.

Picking the `bin64` folder inside it works too. If you cancel, it keeps looking every 15 s.

With two installs (say the standalone game and the Steam one), AxiDPS stays set up in each one
you have played with it running, keeps them all up to date, and restores them all when you
uninstall it. See
[AxiDPS isn't loaded](troubleshooting.md#axidps-isnt-loaded-in-guild-wars-2) for adding the
second one.

## What goes in the game folder

The DLL goes in the game folder (beside `Gw2-64.exe`) as `d3d11.dll`. The game loads it like any
`d3d11.dll` proxy, and it passes the real Direct3D calls through.

The launcher only changes the game folder while the game is closed. It never deletes a file it
didn't create:

- **arcdps or another loader already there.** If the game folder already has a `d3d11.dll`
  that isn't axidps's, the launcher renames it to `axidps_chain_d3d11.dll`, and the axidps DLL
  loads it in turn. arcdps and its addons keep working.
- **Something replaced axidps's DLL** (an arcdps update, for example). The launcher moves the
  new file to `axidps_chain_d3d11.dll` and puts its DLL back. It keeps the loader that was there
  before once, as `axidps_chain_d3d11.dll.axidps-old`.
- **A newer axidps DLL is already there** (from another, newer install). The launcher leaves it
  alone rather than downgrade it, and its log says so.

## Switching arcdps, Nexus and plugins off

In the hub, the **Other addons** page has a switch for arcdps or Nexus, whichever the game
loads, and one for each arcdps plugin in the game folder. Turn one off to stop it loading, say
when an update crashes the game after a patch, without deleting anything. Plugins only load
with arcdps, so turning arcdps off stops them all. Turning Nexus off stops every Nexus addon,
and arcdps too when Nexus is what loads it.

A switch takes effect the next time the game starts, never while it runs. Until then the row
says "Off from the next game start" (or "On"), and flipping it back cancels the change.

What changes in the game folder:

- **arcdps off:** axidps adds a file named `axidps-arcdps-off` and doesn't load
  `axidps_chain_d3d11.dll` while it is there. arcdps itself stays where it is.
- **Nexus off:** the same, with a file named `axidps-nexus-off`. Nexus and its `addons` folder
  stay as they are.
- **A plugin off:** its DLL is renamed to `<name>.dll.axidps-off`, so arcdps doesn't load it.
  Turning it on renames it back.

Each marker only stops the loader it was made for: if you later put a different one in its
place, it loads. Single Nexus addons aren't listed: switch those in Nexus. Uninstalling AxiDPS
turns everything you switched off here back on.

## How it starts

Once the game folder has an axidps DLL that can start the launcher, the game starts it, and the launcher quits about
10 s after the game closes. On Windows the DLL starts it. On Linux a systemd user unit
(`axidps-launch.path`) starts it when the game runs.

Until the game folder has such a DLL, the launcher starts when you log in instead and stays
running: a `Run` value on Windows, an XDG autostart entry on Linux. On Linux it also does that
when `systemctl --user` isn't available.

Only one launcher runs per user. A second one exits at once.

## Updates

The launcher checks the [releases](https://github.com/darkharasho/axidps/releases) every 6
hours, and on Windows also when you click **Check for updates** in the tray. It installs stable
versions only, unless you turn on **Test builds** in the hub (Software update, then Advanced) to get
pre-releases (versions like `1.1.0-rc.1`) as well. A pre-release install keeps getting
pre-releases until it reaches the next stable version.

An update is downloaded in the background and installs **when you close the game**. The new
launcher then updates the DLL in the game folder, also while the game is closed.

### Update now

You don't have to close the game: while a version waits, the hub's Software update page has an
**Update now** button. It installs the new version while you play:

- The fight in progress is cut in two: its log ends there, and a new one starts after.
- The overlay disappears for a few seconds (up to about half a minute) while AxiDPS restarts.
- The in-game part (`d3d11.dll` in the game folder) can't change while the game runs. It updates
  the next time you start the game; until then the new version works with the one loaded, and
  Software update says "Restart the game to finish updating".

**Update now** shows only when that works: when the new version's in-game interfaces (the
overlay's shared files and the event ring) are the same as the one the game has loaded. Each
release lists them in a `compat.json` file, checked against `SHA256SUMS` like the downloads.
When they differ, or the game folder's DLL is from another version (you already used Update now
this session, for example), the update waits for you to close the game as before.

An update installs only if it passes its checks:

- Every download must match the release's `SHA256SUMS`.
- **Windows:** the installer must carry a valid Authenticode signature from the axidps
  publisher.
- **Linux:** `SHA256SUMS` itself must be signed with axidps's release key. That key is kept
  offline and never reaches the build servers, so publishing a release isn't enough to push an
  update to Linux players.

A file that fails is deleted, and the hub shows "Download failed its check; will retry".

To stop automatic updates, turn off **Install AxiDPS updates** in the hub (Software update,
under **Automatic updates**). The hub then only says a new version is available.

What the hub's Software update page shows:

| Text | Meaning |
| --- | --- |
| Up to date | You have the newest release. |
| Version *x* available | A newer release is out. Automatic updates are off, or it can't be installed here (see below). |
| Version *x* is ready: restart the game to install it | It's downloaded and checked, and installs when you close the game. With **Update now** beside it, you can install it while you play (see [Update now](#update-now)). |
| Restart the game to finish updating | AxiDPS is updated (after **Update now**), but the game still runs the older in-game part. It updates the next time you start the game. |
| Installing *x*… | It's being installed now. |
| Couldn't check for updates | The release list couldn't be fetched. It tries again later. |
| Download failed its check; will retry | The download didn't match its checksum or signature. |
| Version *x* available in AxiOM | Linux: your AppImage is in `~/AppImages` (where Gear Lever keeps them), so the launcher leaves it alone. |

On Linux the launcher replaces the AppImage you started in place. If you didn't start it from an
AppImage, it downloads the update but doesn't install it.

## Uninstalling

**Windows:** uninstall AxiDPS from Windows' installed apps list (or run `uninstall.exe` in the
install folder). Close the game first. The uninstaller puts the game folder back as it was: it
removes axidps's `d3d11.dll` and, if it had moved a loader aside, renames it back to
`d3d11.dll`. arcdps, Nexus and any plugins you switched off in the hub come back on. If that fails, it says "Restoring the game folder failed, so AxiDPS was not
removed. Close Guild Wars 2 and try again." and changes nothing.

**Linux:** close the game, then run the AppImage with `--uninstall`:

```
./axidps-<version>.AppImage --uninstall
```

This puts the game folder back the same way and removes what starts the launcher (the systemd
units and the autostart entry). Then delete the AppImage.

Neither removes your settings folder: `%APPDATA%\axidps` on Windows, `~/.config/axidps` on Linux
(`$XDG_CONFIG_HOME/axidps` if that is set). Delete it yourself if you want them gone. Your logs
stay where they are.

## Where things are

| What | Windows | Linux |
| --- | --- | --- |
| Settings (window layout, theme, plugins) | `%APPDATA%\axidps\` | `~/.config/axidps/` |
| The axidps log | `%APPDATA%\axidps\axidps.log` | `~/.config/axidps/axidps.log`, or the terminal you started it from |
| Your plugins | `%APPDATA%\axidps\plugins\` | `~/.config/axidps/plugins/` |
| Your cursor files | `%APPDATA%\axidps\cursors\` | `~/.config/axidps/cursors/` |
| Files the game and axidps share | `%TEMP%\axidps` | `/dev/shm/axidps-<uid>` |
| Logs | See [Logs](logs.md#where-logs-go) | See [Logs](logs.md#where-logs-go) |
