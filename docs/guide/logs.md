# Logs

axidps writes every fight it keeps as an EVTC log (`.zevtc`), the format arcdps writes. You
don't set anything up: it goes in axidps's own log folder. Point Elite Insights or your log
uploader at that folder once.

## Where logs go

| System | Folder |
| --- | --- |
| Windows | `Documents\Guild Wars 2\axidps\logs` |
| Linux, Steam (Proton) | The same path inside the game's Proton prefix: `<Steam library>/steamapps/compatdata/1284210/pfx/drive_c/users/steamuser/Documents/Guild Wars 2/axidps/logs` |
| Linux, Lutris, Bottles or Wine | The same path inside the Wine prefix the game folder is in (`drive_c/users/<user>/Documents/...`) |

On Linux, axidps never writes logs to your own `~/Documents`. If it finds no prefix, it writes
no logs and waits for one (see [Troubleshooting](troubleshooting.md#no-logs-on-linux)).

AxiDPS makes the folder the first time it saves a log.

Older versions saved logs in arcdps's folder (`Documents\Guild Wars 2\addons\arcdps\arcdps.cbtlogs`).
Fights saved there still appear in Past fights; nothing is moved.

To save logs somewhere else, copy the folder's path, then in the hub go to **Combat & Logs** and
press **Paste Folder** (typing doesn't work in the overlay). AxiDPS makes the folder if
it's missing and switches to it right away, with no restart. **Use Default** goes back to the
folder above. Point your log uploader or Elite Insights at the new folder too.

On Windows, the tray icon's **Open fight logs folder** opens the folder logs go to.

Each log is named after the local time the fight ended, with `_axidps` at the end:
`20261128-203015_axidps.zevtc`. A name already taken gets `_2`, `_3` and so on. A log only
appears once it is complete, so a folder watcher never picks up half a file.

## When a fight starts and ends

A fight starts when a squad member (you count as one) enters combat, or when a squad member
still in combat hits or is hit by a strike or a condition tick.

It ends when:

- every squad member who was in combat has left combat and stayed out for 5 s by default (**Keep a fight going** on the hub's Combat & Logs page;
  0 ends it at once, as arcdps does). The log's end time is when the last one left;
- 20 s pass with no squad activity (strikes and condition ticks from or on squad members, or
  them entering or leaving combat);
- you change maps;
- axidps stops (for an update, or when the launcher quits): it finishes the fight in progress
  first.

A fight is kept only if it lasted at least **10 s** and at least **5 squad members** were seen
in it. Shorter fights, and fights with fewer squad members, are discarded.

On a WvW map you can also ask for a number of enemies (**Enemies for a log** on the hub's Combat &
Logs page, 1 to 50; off by default), as arcdps's WvW option does: a fight in which your squad
fought fewer enemy players saves no log, so small skirmishes don't fill the folder. An enemy
player counts once they hit, or were hit by, someone in your squad (a pet's or minion's hit counts
for its owner; a blocked or evaded hit counts too), and counts once even if they left view and
came back. The meter still shows such a fight while it lasts and after it ends; with no log, it
isn't listed among past fights. Outside WvW the setting does nothing.

The options on the hub's Combat & Logs page (**WvW siege, gates and walls**,
**WvW guards and NPCs**) change what the meter shows, not what a saved log holds. They do decide
whether a WvW fight is saved at all: with one switched off, a fight in which your squad only
hit (and was only hit by) those targets saves no log. Hitting a gate with gadgets off, or
guards with NPCs off, leaves nothing behind; a fight with an enemy player in it is kept whole,
gates and guards included.

## WvW and PvE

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

## What the logs hold

- **Healing.** Logs carry healing rows in the format the arcdps healing stats addon writes.
  They include the heals squadmates shared with you over the relay (see
  [Healing and sharing](healing.md)).
- **Condition damage.** The game reports exact condition ticks only for your own. For other
  players, logs carry axidps's estimates (as arcdps logs carry arcdps's), and the exact ticks
  of squadmates who share them over the relay.

## Elite Insights and uploaders

Point Elite Insights, or your log uploader, at the folder above (`Documents\Guild Wars 2\axidps\logs`,
or the folder you chose). An uploader that only watches `arcdps.cbtlogs` won't see axidps's logs
until you add this folder. axidps needs nothing else from them.

If you also run arcdps, it keeps writing its own logs to its own folder (`arcdps.cbtlogs`), so
each fight has one log from each, in separate folders. If you point axidps at `arcdps.cbtlogs`
in the hub, both go in that folder; axidps's name ends in `_axidps`, so the two never take each
other's name.

## Multiboxing

Each game client writes its own event stream, so a second client doesn't replace the first.
axidps reads every running client and writes **every client's logs**.

The live meter, the relay and the overlay's numbers follow one client at a time: the first one
running. When it closes, the next one takes over.

## Running core by hand

These are for development and testing; the launcher doesn't use them. `axidps-core` takes:

| Option | What it does |
| --- | --- |
| `--log-dir <folder>` | Write logs here instead of `Documents/Guild Wars 2/axidps/logs`. |
| `--trigger squad\|any` | `squad` (the default): only squad members start a fight. `any`: every agent counts as a squad member. |
| `--min-squad <n>` | Keep a log only if at least this many squad members were seen (default 5). |
| `--min-duration-s <n>` | Keep a log only if it lasted at least this long (default 10). |
| `--no-relay` | Don't connect to the relay. |
| `--ring <path>` | Read only this event ring. |

For example, `axidps-core --trigger any --min-squad 0` logs every fight, even solo. Run
`axidps-core --help` for the rest. Quit the launcher first, so only one core runs.
