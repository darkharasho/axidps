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

### A folder per game mode

Turn on **Folder per game mode** on the hub's Combat & logs page to keep WvW, PvE and PvP logs
apart. Each fight then saves in a folder named after its game mode, inside the log folder:

| File | Folder (inside `Documents\Guild Wars 2\axidps\logs`) |
| --- | --- |
| `.zevtc` | `WvW\zevtc`, `PvE\zevtc`, `PvP\zevtc` |
| `.axlog` | `WvW\axlog`, `PvE\axlog`, `PvP\axlog` |

A folder you chose gets `WvW`, `PvE` and `PvP` folders with both files in each. Armistice Bastion
counts as WvW, and the Heart of the Mists lobby as PvE. Logs saved before you turned it on stay
where they are, and every one of them still shows among past fights. Point your uploader at the
log folder itself and have it look in subfolders (AxiBridge does), or at one mode's folder.

### Which logs are saved

**Save WvW logs**, **Save PvE logs** and **Save PvP logs** on the hub's Combat & logs page pick
which game modes save logs. All three are on by default. With one off, fights in that mode still
show in the meter while they last and after they end, but save no log and aren't listed among
past fights.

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
  log each. The log ends at the last such hit, and the next one starts a new fight. By default
  only enemy players count; turn on **WvW guards and NPCs** and hitting guards counts too;
- you change maps;
- axidps stops (for an update, or when the launcher quits): it finishes the fight in progress
  first.

A fight is kept only if it lasted at least **10 s**. Outside boss fights it also needs at least
**5 squad members** seen in it, and fights with fewer are discarded. Boss logs (see
[Boss logs](#boss-logs)) and PvP matches (see [PvP matches](#pvp-matches)) are kept with any
number, so a solo run counts.

On a WvW map you can also ask for a number of enemies (**Enemies for a log** on the hub's Combat &
Logs page, 1 to 50; off by default), as arcdps's WvW option does: a fight in which your squad
fought fewer enemy players saves no log, so small skirmishes don't fill the folder. An enemy
player counts once they hit, or were hit by, someone in your squad (a pet's or minion's hit counts
for its owner; a blocked or evaded hit counts too), and counts once even if they left view and
came back. The meter still shows such a fight while it lasts and after it ends; with no log, it
isn't listed among past fights. Outside WvW the setting does nothing.

The options on the hub's Combat & logs page (**WvW siege, gates and walls**,
**WvW guards and NPCs**, both off by default) change what the meter shows, not what a saved log
holds. They also decide what counts as fighting right now, which is what plugins wait for before
showing enemy specializations or notices. They do decide whether a WvW fight is saved at all:
with one switched off, a fight in which your squad only hit (and was only hit by) those targets
saves no log. Hitting a gate with gadgets off, or
guards with NPCs off, leaves nothing behind; a fight with an enemy player in it is kept whole,
gates and guards included.

A window's own [Counts](overlay.md#what-a-window-counts-in-wvw) choice changes only that window, never
which fights are saved.

## WvW, PvE and PvP

On a WvW map, logs are WvW logs, as arcdps writes them. On any other PvE map AxiDPS records
squad combat by the rules above, and for the bosses it knows it writes one log per encounter.

### Boss logs

When a listed boss enters combat, or your squad hits it, AxiDPS starts a boss log. A map log
that was recording is closed first, so the boss gets a log of its own. A boss log:

- carries the encounter's id in its header, so Elite Insights and dps.report name it, work out
  its phases and mechanics, and judge success;
- is named after the encounter in the fight list, with " CM" added when the boss's health says
  it was a challenge mode;
- is kept at any squad size, even solo (the 10 s minimum still applies);
- shows " · Kill" or " · Fail" at the end of its line in the fight list, after the time and
  duration. For encounters the game judges by a weekly or daily reward, a pull that isn't a
  kill shows no label. Plugins can read the same outcome as `result` (see
  [Fight feeds](../plugins/api/fight-feeds.md)).

A boss log ends when:

- the boss dies: 3 s later, as a kill. Encounters the game judges by a reward (Spirit Race,
  Bandit Trio, Soulless Horror, the Shattered Observatory bosses and others) are won when the
  reward arrives, not at a death. A few bosses are beaten without dying (Ai, Kanaxai,
  Cerus and Deimos, Eparch and Minister Li): the kill is the moment the game marks the boss
  beaten, counted once the boss has stopped fighting for a few seconds. The log ends 3 s after
  the kill, or after the boss's last attack if that came later;
- your squad is out of combat for 10 s: a wipe, ending when the squad last left combat;
- the boss leaves combat or despawns after your squad has left combat: also a wipe, ending when
  the squad last left;
- the boss leaves combat or despawns for 5 s while your squad is still fighting: a reset. Some
  bosses fight alongside others (Gree, Reeg and Ereg with Greer, the Icebrood Construct with
  Fraenir); while one of those is still in combat the boss hasn't reset;
- you pull another boss once this one is dead or gone (a won fight, or a repeat kill that gets
  no reward): the log ends there and the next boss gets its own;
- 180 s pass with nothing happening;
- you change maps, or AxiDPS stops, as for any fight.

A log you started yourself (the log hotkey, or a plugin's log control) on a boss map is cut when
a boss is pulled, with end reason "encounter", and the boss gets its own log from there.

Non-boss PvE fights stay map logs and still need 5 squad members. Folder and file names are the
same as before.

### The meter on a boss

While a boss log records, once your squad has hit the boss, the meter shows the boss view:
damage to other targets (adds, golems, anything else) isn't counted, except the bosses that
fight alongside it (as above, from Elite Insights' main phase), and neither are the
columns built from strikes, like crowd control, downs and kills. Damage you take still counts.
Before the first hit on the boss, everything counts, since some encounters never get hit.

### What's covered

- Raids, wings 1 to 8.
- Strikes, Kaineng Overlook included.
- Challenge mode fractal bosses, Ai and Kanaxai included, and the Lonely Tower bosses (Cerus
  and Deimos, and Eparch).
- The ten training golems in the Special Forces Training Area.

### What's left out

- **Conjured Amalgamate and Harvest Temple.** Their boss is a gadget, and its id isn't the same
  from pull to pull.
- **Convergences, and full-instance logs** (Deepstone, Captain Mai Trin, whole raid wings).
  Elite Insights reads these by instance, with no boss id to write.
- **Open world and story bosses.**

These are recorded as map logs, as before.

Boss ids and encounter rules come from Elite Insights
([baaron4/GW2-Elite-Insights-Parser](https://github.com/baaron4/GW2-Elite-Insights-Parser), MIT).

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
