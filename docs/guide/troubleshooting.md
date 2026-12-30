# Troubleshooting

This page lists what axidps itself reports when something is wrong, and what to do.

## The log

Most of what goes wrong is written to the axidps log. The launcher, core and the overlay host
all write to it.

- **Windows:** `%APPDATA%\axidps\axidps.log` (the previous one is `axidps.log.1`).
- **Linux:** `~/.config/axidps/axidps.log`, or the terminal if you started axidps from one.

The log is moved to `axidps.log.1` when it reaches 4 MB. Lines quoted below start with
`axidps:` there.

On Windows, the tray icon's **Open app log** opens it.

## AxiDPS isn't loaded in Guild Wars 2

The game has run for 90 seconds and AxiDPS's DLL isn't loaded in it, so there is no overlay.
On Windows a notification says so and the tray menu's first line shows it; the log says
`AxiDPS isn't loaded in Guild Wars 2` with what the game folder holds:

- **Replaced:** another program's `d3d11.dll` is in the game folder. AxiDPS puts its own back
  (and chain-loads the other one) when the game closes; restart the game then.
- **Missing:** no `d3d11.dll` in the game folder. AxiDPS installs it when the game closes.
- **NotLoadedByGame:** AxiDPS's DLL is there but the game didn't load it. Restart the game.

If the game runs from another folder than the one AxiDPS set up (a second install, or one you
moved), the launcher sets that folder up too (`Guild Wars 2 runs from <folder>, not <folder>;
using that folder too`) when the game closes. On Windows, a second install has nothing to start
AxiDPS the first time: open AxiDPS from the Start menu while that game runs, then close the
game. After that, AxiDPS starts with either install. If AxiDPS isn't in the Start menu (v1.7.18
and older didn't add it), press Win+R and run `%LOCALAPPDATA%\Programs\axidps\axidps.exe`.

## The AxiDPS overlay can't reach the game

The DLL is loaded, but for a minute it and the overlay haven't been connected, so nothing shows
in game. The notification and the tray status say so, and so does the log. The launcher keeps
restarting the overlay; the lines around it in the log say why it stops.

## AxiDPS is damaged

An install that was cut short (the PC shut down, an antivirus stepped in) can leave files
missing or damaged. On Windows AxiDPS checks its files each time it starts. If some are bad, a
notification says so, the log names them (`installed file(s) missing or damaged`), and AxiDPS
downloads its installer again and runs it when the game closes, also with automatic updates off.
After three repairs that didn't help it says "AxiDPS couldn't repair itself": check that your
antivirus isn't blocking AxiDPS, then run the installer from the
[releases page](https://github.com/darkharasho/axidps/releases/latest) yourself.

## Windows say "Waiting for axidps core."

The overlay is running but core isn't sending it anything. The title bars say "waiting for
core", and the hub's Software update page says Core is "not connected". The launcher restarts core
when it stops; check the log for why.

"No fight yet." means core is running and no fight has started since. "Cleared. The next fight
starts fresh." follows **Clear this fight**.

## Windows say "Guild Wars 2 just updated."

A game update moved the parts of the game AxiDPS reads, so it can't tell who you are or when a
fight starts: no fights and no logs until AxiDPS is updated. Idle windows say "Guild Wars 2 just
updated. AxiDPS needs an update for fights and logs." and the status line says "needs an update".
Nothing is broken on your side. The AxiDPS update for the patch installs itself when it's out
(see [Updates](install.md#updates)); restart the game after it does.

## The launcher can't find Guild Wars 2

It asks: "axidps couldn't find Guild Wars 2. Pick the folder that contains Gw2-64.exe." Pick the
game folder (or its `bin64`). If you cancel, the log says `Guild Wars 2 not found; looking again
every 15 s` and it keeps looking. See [Finding the game](install.md#finding-the-game).

## The game folder needs administrator access (Windows)

When the game folder isn't writable for your account, the log says `<folder> needs
administrator access` and Windows asks once for administrator access to it. If you said no, the
DLL isn't installed; restart the launcher, or run `axidps --install-game`, to be asked again.

If access was granted before and the folder still isn't writable, the log says `access to
<folder> was granted earlier but it is still not writable; not asking again`. Check the folder's
permissions yourself.

## The game folder keeps a newer DLL

`the game folder has axidps DLL <x>, not older than this app's <y>; leaving it (update this app
if it is older)`: another, newer axidps install put its DLL there. The launcher never downgrades
it. Update this install, or remove the other one.

## No logs on Linux

Core writes logs only inside the game's Wine or Proton prefix, never to your own `~/Documents`.
With no prefix found, the log says:

> no log folder: pass --log-dir or install GW2 under Steam/Proton; waiting for one

It looks again every 10 s. Start the game once through Steam (or your Wine launcher) so the
prefix's `Documents` folder exists. See [Where logs go](logs.md#where-logs-go).

## Several fights in one log

In WvW a fight ends 30 s after your squad last fought an enemy player (**End when enemies stop**
on the hub's Combat & logs page). With **WvW guards and NPCs** on, the default, hitting guards
between fights counts as fighting and keeps the log going: turn it off, or lower **End when
enemies stop**. See [Logs](logs.md#when-a-fight-starts-and-ends).

## No logs at all

- A fight is kept only if it lasted 10 s and, for a map log, at least 5 squad members were in it.
  Shorter or smaller fights are discarded on purpose. Boss logs are kept at any squad size, solo
  too, and PvP matches likewise. In WvW, with **Enemies for a log** set on the hub's
  Combat & logs page, a fight against fewer enemy players is discarded too. See
  [Logs](logs.md#when-a-fight-starts-and-ends).
- **Linux:** check the Steam launch option `WINEDLLOVERRIDES="d3d11=n,b" %command%`. Without it
  the game doesn't load axidps's DLL. See [Linux and Steam Deck](install.md#linux-and-steam-deck).
- **A feature the DLL can't verify.** The DLL checks each of its features against the running
  game build and turns off any it can't verify. While its capture is off, core starts no new
  fight and ends the one in progress.

## Linux: started by the game, but no overlay

`started by the game with no display (DISPLAY and WAYLAND_DISPLAY are unset in systemd --user);
the overlay cannot open`. The game started the launcher through systemd, which didn't know your
desktop session. Start axidps yourself once from your desktop session; it records the session
for the next time.

## Linux: an "axidps overlay host" window on the taskbar

On desktops other than KDE, the overlay host's own window shows on the taskbar. Leave it open:
it is the overlay. On KDE, the launcher hides it with a KWin rule when `kwriteconfig6` is
installed.

## The shared folder is refused

The game and axidps share files through a folder only you can use: `/dev/shm/axidps-<uid>` on
Linux, `%TEMP%\axidps` on Windows. If a folder by that name belongs to another user, axidps
refuses it and says `<folder> belongs to uid <n>, not to this user (<m>)`. Nothing is captured
or shown until that folder is gone. A folder you own that others can open is closed to you alone first.

## A window won't open

- "axidps can show 14 windows at once. Hide one first." Hide a window, or turn off a plugin.
- "No room for more windows; close one first." The open windows fill the space the overlay draws
  them in. Close one.

## Updates

The hub's Software update page says what the updater is doing. See
[Updates](install.md#updates) for every status. In the log:

- `update check failed: …`: the release list couldn't be fetched. It tries again in 6 hours, or
  use **Check for updates** in the tray (Windows).
- `update <x> not installed: …`: the download failed its checksum or signature check, or the
  release isn't signed yet. Nothing was installed.
- `not running from an AppImage; update downloaded but not applied` (Linux): run axidps from the
  AppImage.
- `installing the update now, while the game runs; …`: **Update now** was pressed. The game
  folder's DLL updates when the game next starts.
- `update now asked, but no update can install while the game runs`: **Update now** was pressed,
  but the update no longer fits the DLL the game has loaded (or nothing waits any more). It
  installs when you close the game.

## Uninstalling fails

The uninstaller (and `--uninstall`) refuse while Guild Wars 2 runs. Close the game and try
again. See [Uninstalling](install.md#uninstalling).

## Hiding or turning off the overlay

- <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>H</kbd> hides the whole overlay; press it again to bring
  it back.
- To turn the overlay off completely, create an empty file named `axidps-overlay.off` in the
  game folder (beside `Gw2-64.exe`). Logs are still recorded. Delete the file to turn the
  overlay back on.

## Custom Cursors and Cursors both change the cursor

The Cursors page says "Custom Cursors is also running. Turn one of them off, or both will change
the same cursors." See [Cursors](cursors.md#with-custom-cursors-still-installed).

## Plugin problems

A plugin's own errors go to the same log as `plugin <id>: <message>`. Developer mode adds an
error count to its windows. See [The log](../plugins/README.md#the-log) in the plugin guide.
