# Logs

axidps writes every fight it keeps as an EVTC log (`.zevtc`), the format arcdps writes, in
AxiDPS's own log folder. Point Elite Insights, AxiBridge or your log uploader at that folder.

Each log also gets an `.axlog`: AxiDPS's own record of the fight (the meter's exact numbers and
stored results), used to open past fights quickly. The two go in separate subfolders, so tools
that only read `.zevtc` files never see the `.axlog`s.

## Where logs go

| File | Folder (inside `Documents\Guild Wars 2`) |
| --- | --- |
| `.zevtc` (the log) | `axidps\logs\zevtc` |
| `.axlog` (AxiDPS's record) | `axidps\logs\axlog` |

AxiDPS 1.2.2 to 1.2.4 saved the `.zevtc` in arcdps's folder (`addons\arcdps\arcdps.cbtlogs`), and
older versions saved both straight into `axidps\logs`. Those logs stay where they are and still
show among past fights.

Where `Documents` is:

| System | Documents folder |
| --- | --- |
| Windows | Your Documents folder |
| Linux, Steam (Proton) | Inside the game's Proton prefix: `<Steam library>/steamapps/compatdata/1284210/pfx/drive_c/users/steamuser/Documents` |
| Linux, Lutris, Bottles or Wine | Inside the Wine prefix the game folder is in (`drive_c/users/<user>/Documents`) |

On Linux, axidps never writes logs to your own `~/Documents`. If it finds no prefix, it writes
no logs and waits for one (see [Troubleshooting](troubleshooting.md#no-logs-on-linux)).

AxiDPS makes the folders the first time it saves a log.

To find the folder, open the hub, go to **Combat & logs** and press **Open folder**. It opens the
folder the `.zevtc` logs go to in your file manager. **Folder** shows the same path; hover it for
the whole path. Point log uploaders such as AxiBridge, or Elite Insights, at this folder.

Versions 1.2.0 and 1.2.1 saved both files in `axidps\logs`. Fights saved there still appear in
Past fights; nothing is moved.

To save logs somewhere else, go to **Combat & logs** in the hub and press **Choose folder…** to
pick one. Or copy the folder's path and press **Paste folder** (typing doesn't work in the
overlay). AxiDPS makes the folder if it's missing and switches to it right away, with no restart. **Use default** goes back to the
folders above. A folder you choose gets both the `.zevtc` and the `.axlog`. Point your log uploader or Elite Insights at the new folder too.

On Windows, the tray icon's **Open fight logs folder** opens the folder the `.zevtc` logs go to.

Each log is named after the local time the fight ended, with `_axidps` at the end:
`20261128-203015_axidps.zevtc`. A name already taken gets `_2`, `_3` and so on. A log only
appears once it is complete, so a folder watcher never picks up half a file.

## When a fight starts and ends

A fight starts when a squad member (you count as one) enters combat, or when a squad member
still in combat hits or is hit by a strike or a condition tick.

It ends when:

- every squad member who was in combat has left combat and stayed out for 5 s by default (**Keep a fight going** on the hub's Combat & logs page;
  0 ends it at once, as arcdps does). The log's end time is when the last one left;
- 20 s pass with no squad activity (strikes and condition ticks from or on squad members, or
  them entering or leaving combat);
- on a WvW map, 30 s pass by default with no hit between your squad and an enemy player, or
  anything else counted on the hub's Combat & logs page (**End when enemies stop**, Off or 5 to
  120 s). Squad members still in combat don't hold the fight open, so back-to-back fights get a
  log each. The log ends at the last such hit, and the next one starts a new fight. With
  **WvW guards and NPCs** on (the default), hitting guards counts too; turn it off to split
  fights at the enemy players only;
- you change maps;
- axidps stops (for an update, or when the launcher quits): it finishes the fight in progress
  first.

A fight is kept only if it lasted at least **10 s** and at least **5 squad members** were seen
in it. Shorter fights, and fights with fewer squad members, are discarded. PvP matches are kept
with any number (see [PvP matches](#pvp-matches)).

On a WvW map you can also ask for a number of enemies (**Enemies for a log** on the hub's Combat &
Logs page, 1 to 50; off by default), as arcdps's WvW option does: a fight in which your squad
fought fewer enemy players saves no log, so small skirmishes don't fill the folder. An enemy
player counts once they hit, or were hit by, someone in your squad (a pet's or minion's hit counts
for its owner; a blocked or evaded hit counts too), and counts once even if they left view and
came back. The meter still shows such a fight while it lasts and after it ends; with no log, it
isn't listed among past fights. Outside WvW the setting does nothing.

The options on the hub's Combat & logs page (**WvW siege, gates and walls**,
**WvW guards and NPCs**) change what the meter shows, not what a saved log holds. They do decide
whether a WvW fight is saved at all: with one switched off, a fight in which your squad only
hit (and was only hit by) those targets saves no log. Hitting a gate with gadgets off, or
guards with NPCs off, leaves nothing behind; a fight with an enemy player in it is kept whole,
gates and guards included.

## WvW, PvE and PvP

axidps is built for WvW. On a WvW map its logs are WvW logs, as arcdps writes them.

On any other map axidps still records, by the rules above, but it doesn't detect bosses yet:

- A log covers a stretch of squad combat, not one boss encounter, and isn't named or filed by
  boss.
- Its header marks it as a map log, not a boss, so Elite Insights reads it as a general log:
  no encounter mechanics, phases or success.
- The 5-squad-member rule still applies, so solo golem runs and most fractal groups are
  discarded.

For raid, strike and fractal logs, keep arcdps for now. Boss encounter logs are planned for a
later release.

## PvP matches

In a PvP match (not the Heart of the Mists lobby), a fight is the whole match:

- Your team counts with your squad: a teammate entering combat starts the fight, and the meter
  lists your team.
- Leaving combat doesn't end it, since dying and running back are part of a match. It ends when
  you leave the map, or after a minute with no activity from your team, at the last activity.
- It is kept however few of your team were seen, so solo-queue matches are saved too.
- The log is a map log. As in WvW logs, only your squad (or party) is named; teammates and
  enemies are listed by their specialization.

To hide every window but the hub during a match, make a profile with no windows and turn on its
PvP button (see [Profiles](overlay.md#profiles)). If you had **Hide in PvP matches** on, AxiDPS
made that profile for you.

## What the logs hold

- **Healing.** Logs carry healing rows in the format the arcdps healing stats addon writes.
  They include the heals squadmates shared with you over the relay (see
  [Healing and sharing](healing.md)).
- **Condition damage.** The game reports exact condition ticks only for your own. For other
  players, logs carry axidps's estimates (as arcdps logs carry arcdps's), and the exact ticks
  of squadmates who share them over the relay.

## Elite Insights and uploaders

Point Elite Insights, AxiBridge or your log uploader at AxiDPS's log folder
(`Documents\Guild Wars 2\axidps\logs`, or the one you chose in the hub). **Open folder** in the
hub shows it. AxiBridge reads the `zevtc` subfolder and finds each fight's `.axlog` beside it in
`axlog`. A tool that only looks in one folder, not its subfolders, should point at
`axidps\logs\zevtc`. axidps needs nothing else from them.

If you also run arcdps, it keeps writing its own logs to `arcdps.cbtlogs`; axidps's go to its own
folder, so an uploader pointed at one folder never uploads the same fight twice.

## Multiboxing

Each game client writes its own event stream, so a second client doesn't replace the first.
axidps reads every running client and writes **every client's logs**.

The live meter, the relay and the overlay's numbers follow one client at a time: the first one
running. When it closes, the next one takes over.

## Running core by hand

These are for development and testing; the launcher doesn't use them. `axidps-core` takes:

| Option | What it does |
| --- | --- |
| `--log-dir <folder>` | Write logs (`.zevtc` and `.axlog`) here. Given `Documents/Guild Wars 2/axidps/logs` (what the launcher passes), the `.zevtc` goes to its `zevtc` subfolder and the `.axlog` to `axlog`. |
| `--trigger squad\|any` | `squad` (the default): only squad members start a fight. `any`: every agent counts as a squad member. |
| `--min-squad <n>` | Keep a log only if at least this many squad members were seen (default 5). |
| `--min-duration-s <n>` | Keep a log only if it lasted at least this long (default 10). |
| `--no-relay` | Don't connect to the relay. |
| `--ring <path>` | Read only this event ring. |

For example, `axidps-core --trigger any --min-squad 0` logs every fight, even solo. Run
`axidps-core --help` for the rest. Quit the launcher first, so only one core runs.
