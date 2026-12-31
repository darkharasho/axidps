# The overlay

The overlay draws axidps's windows over the game. You open them, move them and style them from
the **hub**.

The first time you're in the world after installing axidps, a short welcome tour plays: the
main windows come out of the axidps logo one at a time, each with a line on what it shows, and
the logo then moves to the axidps button's place. When it's over, [moving windows](#moving-windows)
starts, with a note at the top: drag your windows where you want them, then press **Done**. If
you're in a fight by then, it skips that step.

The tour waits until you're out of combat, with the hub and the world map closed. <kbd>Esc</kbd>
or a click skips it, and so does opening the hub or a window. If you open the world map or start
moving windows while it plays, or open a window in its first moments, it stops and plays again
later. If you used axidps before this tour came out, you see it once too. To see it again, open
the hub's **Software update** page and click **Show again** next to Welcome tour.

## Keys and the axidps button

| Key | What it does |
| --- | --- |
| <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>M</kbd> | Open or close the hub. If the overlay is hidden, it shows it first. |
| <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>H</kbd> | Hide or show the whole overlay. axidps remembers this the next time you play. |
| <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd> | Start or stop moving windows (see [Moving windows](#moving-windows)). |
| <kbd>Esc</kbd> | Close the hub, or stop moving windows. In the hub it first closes an open menu or a question. |
| <kbd>Enter</kbd> | In a question from the hub, press its main button (never **Remove** or **Reset**: click those). |

These are the keys axidps starts with. If another addon uses one, change it on the hub's
**Hotkeys** page (see [Hotkeys](#hotkeys)).

The **axidps button** sits beside the game's own menu icons at the top left. Click it to open
or close the hub. A green dot on it means you are in a fight. With Blish HUD or Nexus
running, it sits right of the target bar at the top centre instead, where their icons don't
reach. You can move it like any other window.

## The hub

The hub is one large window over the dimmed game. A click outside it, or <kbd>Esc</kbd>, closes
it. Drag it by its name (top left) to move it; double-click there, or click **Centre**, to put it
back in the middle.

A sidebar on the left lists its pages; the page you pick fills the rest. The arrows at the top
go back and forward through the pages you've opened, as in a browser, and **Arrange** starts
[moving windows](#moving-windows) from any page. The hub opens on the page you last had open,
even after a restart.

The hub keeps its own dark look whatever theme you pick; themes style your windows.

The sidebar has three parts:

- At the top: **Windows**, **Appearance**, **Profiles** and the **Marketplace**. A number on
  the Marketplace is how many of your plugins have an update.
- **Plugins**: each plugin you have, with a short line on what it does. A plugin that is off
  says **Off**. Click one for its page (see [A plugin's page](#a-plugins-page)). Cursor and
  theme packs aren't listed here: you use them on the Cursors page and in Appearance.
- **General**: **Hotkeys**, **Combat & logs**, **Notifications**, **Accounts**, **Other
  addons** and **Software update**. A dot on Other addons means another addon is stopping one of
  axidps's own (see [Switching arcdps, Nexus and plugins off](install.md#switching-arcdps-nexus-and-plugins-off)).

### Searching settings

Type in **Search settings** at the top of the sidebar to find a setting by name, or by another
word for it ("opacity" finds Transparency). While it has words in it, the page shows what
matches, each with the page it is on: the hub's own settings, your windows, every hotkey, your
plugins and their settings, and plugins in the store. Click a result, or press <kbd>Enter</kbd>
for the first one, to open its page with that setting lit up. <kbd>Esc</kbd> or the **×** empties
the search and brings the page back.

## Windows

The **Windows** page shows your screen in miniature, with the game's own UI (chat, skill bar,
minimap and the rest) and every window that's on it; click one to open its page. Under it are
**New window** and the windows in two lists, **On screen** and **Hidden**,
each with what it is (Built in, Your window, or its plugin). A row's switch shows or hides the
window; click the row for that window's page.

The game shows at most 16 windows at once. Two are kept for the hub and for moving windows, so
every other window, built-in or plugin, shares 14. Near the limit the Windows page says how
many more can show; past it, the hub says "axidps can show 14
windows at once. Hide one first."

Lower down, the settings for all windows:

| Setting | What it does |
| --- | --- |
| Players per table | Rows per table, 1 to 50 (default 15), for tables, the Details window, and windows set to Auto. Scroll the wheel over a table for the rest. |
| Gap between snapped windows | 0 to 32 px (default 6), in steps of 2. 0 puts snapped windows edge to edge. |
| Join windows that touch | See [Moving windows](#moving-windows). Off by default. |
| Hide with the world map | Windows go while the world map is open. The hub stays. |
| Click through windows | **Off** by default. Pick keys to hold (**Alt**, **Ctrl**, **Shift**, or two together) and clicks, the scroll wheel and hovering go past the windows to the game, as if they weren't there. Hold the keys to use a window. Arrange, the hub and the welcome tour always take clicks. |
| Where Details opens | Pick from the menu: **Beside** the window you clicked (on whichever side has room), always to its **Right** or **Left**, or **Where I last put it**. |
| Drag windows by their title bar (Advanced) | Move a window any time, not just while arranging. Needs window names shown. On for a new install; an install from before keeps its setting. |
| Drag Details by its title bar (Advanced) | The [Details](#details) breakdown stays where you drop it. |
| Where notices show (Notifications) | Where plugins' notices appear: **Under the target** (the default), **Top right**, **Above the skill bar** or **Above the minimap**. A bell on the screen in miniature marks the spot. |

### A window's page

Each window has its own page. At the top are its tile and its name: click the name (built-in and
your own windows) to type your own; clear it to go back to the usual one. Then:

- **Show on screen**: open or close it.
- **Only in WvW**: the window shows only on WvW maps (the borderlands, Eternal Battlegrounds, Edge of
  the Mists) and in Armistice Bastion, and hides everywhere else. It still shows while you arrange
  windows. Some plugins' WvW windows start with it on; switch it off to see them everywhere.
- **Counts** (under Advanced; tables and your own windows showing this fight): what the window
  counts in WvW. See [What a window counts in WvW](#what-a-window-counts-in-wvw).
- **Size**: tables, bars and number windows fit their columns (**Auto**), or take a width you set
  (**Fixed**, then − and +, or click the number to type one). **Use for all tables** gives every
  such window this width, so they line up. The Fights window takes a **Width** the same way, and a
  **Height**: with **Fixed**, its list of fights stays open and fills that height, so it can sit
  beside other windows at their size. **Grows** (every window, plugin windows too): **Down** keeps
  the window's top edge in place as it changes size; **Up** keeps its bottom edge in place, so the
  window grows and shrinks upwards, as arcdps's grow upwards does. A joined window grows up when
  every window in it does.
- **Window**: **Title bar** (it still shows while you arrange windows) and **See-through
  background**. A joined window shows the joined window's title bar and background.
- **Display**: **Rows before scroll** (built-in tables: how many players show before you scroll
  the wheel for the rest; **Auto** follows **Players per table**; a custom window has **How many
  rows** instead), **Rank numbers**, **Keep empty rows** (the window keeps its height as players
  leave), **Footer totals**, and on the Meter **Damage % share**: each damage cell adds its share
  of the damage of everyone the window lists, as arcdps's damage %: `1.2M (9%)`. With My subgroup
  only, it's the share of your subgroup. Off by default. Tables also have **Columns**: a built-in
  table lists the columns it shows by name, and once you've moved or resized one, **Reset** puts
  them back in their usual order and widths at once, with **Undo** in the note that follows; see
  [Moving and resizing columns](#columns). Some built-in tables can add an extra column. Which
  columns a built-in window shows can't be changed; click **Make an editable copy** for a window
  of your own with the same columns.
- **Advanced**: **Show fight state** (the footer light and fight time, or the title bar text; see
  [Fight state](#titles)), **Which totals** the footer shows (a check marks each one picked, up
  to 4; **More stats** lists stats the window has no column for, so the footer can total what
  the rows leave out), and **Compact title bar**, **Compact footer** and **Compact rows**, which follow
  Compact on Appearance until you change one here.
- A plugin's window has **Width** and **Height** (**Auto** fits the plugin's content, **Fixed**
  takes a size you set; with a fixed height, what doesn't fit scrolls), **Title bar**,
  **See-through background** and **Grows**, and a link to the plugin's page for what the plugin
  itself does. If the plugin supports it, a window that lists players also has **Rows before
  scroll** and **Compact rows**. Pop-ups keep their own size.

### What a window counts in WvW

**Combat & logs** decides whether damage to siege, gates, walls, guards and NPCs counts. A window
can choose for itself, under **Advanced** on its page:

- **Same as Combat & logs**: the usual.
- **Players only**: damage to enemy players (and their pets).
- **Everything**: siege, gates, walls, guards and NPCs too.

For example, to see who is helping with a tower or a keep lord: on the Meter's page choose **Make an
editable copy**, set the copy's **Counts** to **Everything**, and keep both on screen.

Good to know:

- Hits on your squad always count, whoever they come from. On Defense, or a window of blocks and
  evades, the choice mostly decides whether the fight keeps going at a place with no enemy players.
- Such a window has its own fight, so its time can differ from the others'. **Clear this fight**
  blanks it until its own next fight.
- A past fight shows the same saved numbers in every window. Which fights save a log is still up to
  **Combat & logs**.
- Details, Fight, Timeline, charts and plugins follow **Combat & logs**.
- Outside WvW and Armistice Bastion it changes nothing.

## Moving windows

Click **Arrange** at the top of the hub, or press
<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd>. The game dims and a **Moving windows** banner
shows at the top. Drag any window to move it. Windows snap to the screen's edges and centre lines
and to each other. Click **Done** or press <kbd>Esc</kbd> when you're finished; if you started
from the hub, it comes back.

**More** on the banner shows:

- A list of the windows, each with a switch to show or hide it, and where it is or which part
  of the game's UI it covers.
- **Show the game's UI**: shows where the game's own UI (minimap, skill bar, chat and the rest)
  is while you move windows.
- **Move off game UI**: moves every window that covers part of the game's UI to the nearest
  free spot.
- **Reset**: puts every window back in its default place.

A window you open that lands on another one moves beside it, so it isn't hidden underneath.

With **Join windows that touch** on (the Windows page), you can join two table windows into
one: drag one onto the other's edge, so their edges touch or overlap, and drop it. Windows that
are only near each other stay apart. Pull a table's header to take it out again. With **Drag
windows by their title bar** on as well, you can also do that without moving windows: drag that
table's title bar out of the joined window.

## The built-in windows

| Window | What it shows |
| --- | --- |
| **Meter** (titled axidps) | Damage and DPS per player. Columns: damage, DPS, down contribution, enemies downed, kills, deaths, damage taken. Open by default. |
| **Support** | Cleanses, strips and crowd control per player. |
| **Defense** | Damage taken, times downed and deaths per player. |
| **Healing** | Healing, barrier and healing per second per player. Switch on **Barrier per second** on its page for a BPS column. See [Healing and sharing](healing.md). |
| **Fight** | Squad totals for the current fight: duration, squad size, damage, squad DPS, down contribution, enemies downed, kills, strips, cleanses, your healing, damage taken, downed, deaths. |
| **Timeline** | Squad damage dealt and taken per second over the fight. |
| **Details** | One player's breakdown. See below. |

In the table windows:

- Click a column header to sort by it; click again to reverse.
- Columns move and resize while you arrange windows; see below.
- Scroll the mouse wheel over a table to see more players. **Players per table** on the Windows
  page sets how many rows show at once, and each table's **Rows before scroll** can set its own.
- Hover a column header for what it counts, and a name for the player's account.
- A dimmed number is incomplete: condition damage estimated for a player whose exact ticks
  nobody shares, or healing the game didn't report to you (see [Healing](healing.md)).

<a id="columns"></a>
### Moving and resizing columns

Every table, built in or your own, can have its columns in any order and at any width. This only
happens while you arrange windows (**Arrange**, or the move hotkey), so nothing moves by accident
in a fight:

- Each table's header row stays lit while the rest of the window is dimmed.
- Drag a header left or right to move its column. The others make room as you go. **#** and
  **Name** move too, so **#** can sit after the name.
- Drag the line at a header's right edge to make the column narrower or wider. Press that line
  twice to give the column its usual width back.
- A click on a header still sorts. Dragging anywhere else on the window still moves the window.
- In joined windows, each table's header works the same way.

Each window keeps its own order and widths. **Reset** under **Columns** on the window's page puts
them back (**Undo** brings your order back).

### Details

Click a player's row in any table to open **Details** beside that window. Click the same row
again, or its ✕, to close it. It opens on the stat you clicked. Its views are Damage, Power,
Condi, Taken, Healing, Heal in, Strips, Cleanses and Boons, each with a chart over the fight and
a table. Healing and Heal in switch between **By skill** and **By player**. Click a skill to mark
its casts on the chart. Boons shows each boon's uptime, and what the player generated for
themself, their subgroup and the squad.

To compare players side by side, click the pin on the Details title bar. That player's Details
stays open in a window of its own, which you can drag anywhere by its title bar. The next row you
click opens a new Details as usual. You can pin up to 4 players at once. Close a pinned window
with its ✕. Pinned windows close when AxiDPS restarts.

The game logs a few skills under more than one ID with the same name (Guardian spear's
Daybreaking Slash is one). Details shows them as one row, with every hit and cast counted.

Skill icons come from ArenaNet's API (`api.guildwars2.com`).

## Your own windows

Click **New window** on the Windows page and pick **Blank** or **Copy of** a window you have;
its page opens. You can have up to 16 of your own windows, with up to 16 columns each, enough
for every boon. A custom window's page:

| Setting | Choices |
| --- | --- |
| Name | At the top of the page: click it to type a name. |
| Each row is | A player, A subgroup (players added up, boon uptime averaged), Both (each subgroup, then its players), One total, A boon |
| Count | Squad, My subgroup, Just me, and **Only these classes** to filter by profession or spec |
| Over | This fight, Last 10s, Last 30s, Last 60s, Whole session |
| Show as | Table, Bars, One number, Chart. Bars shows every column on the bar, the first one and the rest in brackets, as arcdps does: Damage, DPS and Damage `%` read `278.9k (9,891/s, 20%)`. The bar's length follows the first column. |
| Columns | **+ Add a column** to search the stats; drag the grip to reorder. Each column shows its total, per second (`/s`) or share (`%`). **+ Every boon's uptime** adds them all at once. |
| Sort by | Any column or Name, Highest first or Lowest first |
| How many rows | How many players show at once: Auto (**Players per table** on the Windows page) or a number. Scroll the wheel over the window for the rest. |
| Boon headers | Short names (`Mgt`, `Qck`) or the boons' icons. Shown when a column is a boon. |
| Boon cells | Plain numbers, or **Bars**: each boon cell sits on a bar as long as its uptime (or its stacks out of 25, for Might and Stability), from red to green, as in arcdps's boon table. Shown when a column is a boon. |
| Percentages | Plain, or **Red to green**: each percentage is coloured by its value, red at 0% through orange and yellow to green at 100%, as in arcdps's boon table. Covers boon uptime and generation (a generation over 100% stays green) and columns shown as a share (`%`). Might and Stability count stacks, so they stay plain. With **Boon cells** on Bars, boon cells keep their bars and the colour goes on the other percentages. The colours come from your theme, so they read on every theme. Off by default; shown when a column is a percentage. |
| Name length | Full names, or cut to 1 to 12 letters. |

Some of these are under **Advanced** at the bottom of the page. Every stat you can pick, and
why it is allowed, is listed in [Custom window stats](../custom-windows-stats.md). Healing
columns include **Healing and barrier (HPS)** (healing and barrier given, per second in brackets)
and **Barrier (BPS)** (barrier given, per second in brackets). Click **Remove window…** at the
bottom of its page to delete a custom window.

## Appearance

The **Appearance** page sets how every meter window looks. A sample meter at the top shows the
look as you change it.

### Themes

Click a theme to use it. Each theme brings its own see-through level and blur, which you can
change afterwards. Themes from a theme pack show under the pack's name; **Get more themes**
opens the Marketplace's Themes section. A pack theme styles your windows only: the hub keeps
its own look. A theme pack has no switch and no page of its own; the **…** beside its name has
**Update** (when a newer version is ready) and **Remove**, which asks first. Removing the pack
whose theme you use goes back to Midnight. If a plugin that brings themes as well as windows is
turned off while you use its theme, the windows go back to Midnight, and the theme returns when
the plugin does.

You can make your own too: see [Make a theme](themes.md).

| Theme | Font | Notes |
| --- | --- | --- |
| Midnight | IBM Plex Sans | The default. Dark blue. |
| Glass | IBM Plex Sans | Very see-through, strong blur. |
| Terminal | Fira Code | Green on black, square corners, uppercase titles. |
| Ember | Lato | Warm and opaque, uppercase titles. |
| Verdant | IBM Plex Sans | Dark green. |
| Frost | Lato | A light theme. |
| Contrast | system font | Black and white with yellow, thick borders, opaque. |
| Obsidian | IBM Plex Sans | Dark volcanic glass with a lava edge. Glassy bars in each class colour. |
| Break | Fira Code | Black metal: pure black, a Cinzel title over a red-hot line, blood-red bars, bleached class icons. |

### Windows

| Setting | What it does |
| --- | --- |
| Transparency | 20% to 100%, in steps of 10. Further left is more see-through. |
| Blur behind | Off, Soft, Medium, Strong. Softens the game behind see-through windows. |
| Corners | Theme, Square, Slight (4 px), Round (8 px), Rounder (14 px). How round the window corners are. Picking a theme brings its own. |
| Row bars | Full, Line, Whole row. The bar in each player's class colour: Full fills the space behind the name, Line draws a thin line under it, Whole row runs behind the entire row, numbers included. Each theme keeps its own choice; until you pick, a theme uses its own style (Glass, Terminal and Frost use Line). |
| Text size | Smallest, Small, Normal, Large, Larger, Largest. Rows and columns grow or shrink with it. |
| Compact | Tighter rows, padding and title bars. The text keeps its size. A window can still be set its own way on its page. |

### Titles

| Setting | What it does |
| --- | --- |
| Show window names | Off: no title bar at all, just the rows. The names come back while you move windows. |
| Alignment | Left, Centre, Right (while names show) |
| Column headers | Left, Centre, Right (default). Where each column's name sits over its numbers, in every table. The Name column's stays on the left. |
| Fight state | **Footer light** (green in combat, red out of it, beside the fight time) or **Title text** |
| Name size (Advanced) | The same steps as Text size. |

### Game world

| Setting | What it does |
| --- | --- |
| Clear trails around your character | On by default. Trails that plugins draw in the world (a marker pack's paths, say) fade out within about 2 metres of your character, so they don't cover it. |

These apply to every axidps window. Plugin windows follow them unless they're see-through.

## Profiles

A profile is a set of windows to switch between, say one for healing and one for DPS: which
windows are open, where, and how each is set. The profile in use keeps every change. Tie a
character or a game mode (WvW, PvP, PvE) to one and it switches in by itself. Your own windows and every other setting are
shared by all profiles. The **Profiles** page lists them.

- **New profile from these windows** saves the windows as they are now. Click a profile's name
  to rename it. You can have up to 12.
- **Use** switches to a profile; the one in use says **In use**. **Undo** in the note that follows switches back.
- The person button ties the character you're playing to the profile: it switches in when you log
  in on it.
- The WvW, PvP and PvE buttons switch the profile in when you enter that game mode. A mode can be
  on one profile. When you leave it, your last chosen profile comes back. The Heart of the Mists
  counts as PvE. A profile tied to both a character and a mode switches in only for that
  character in that mode.
- To hide every window but the hub in PvP matches, make a profile with no windows and turn on its
  PvP button. If you had **Hide in PvP matches** on, AxiDPS made that profile for you.
- The copy button copies a code for the profile to the clipboard. Send it to someone; it carries
  the profile's windows, including the custom windows it shows.
- **Import** adds a profile from a code you copied. It gets a free name, and its custom windows
  are added to yours (there's room for 16).
- The bin button deletes a profile.

## Combat & logs

These apply to every window. One window can count something else: see
[What a window counts in WvW](#what-a-window-counts-in-wvw).

| Setting | What it does |
| --- | --- |
| WvW siege, gates and walls | Damage to gadgets in WvW and Armistice Bastion shows in the meter. Off: a fight with only gadgets in it saves no log, and siege fire doesn't count as fighting. Off by default. |
| WvW guards and NPCs | Guards, lords, supervisors and other NPCs in WvW, and the golems in Armistice Bastion. Off: a fight with only NPCs in it saves no log, and fighting guards doesn't count as fighting. Off by default. Critters (rabbits, mosquitoes and the like) never count, here or on any other map. |
| Share healing and condi damage | See [Healing and sharing](healing.md). On by default. |
| Keep a fight going (Fights) | 0 to 30 s (default 5). After the squad leaves combat, a fight waits this long for it to fight again before its log ends, so a short pause doesn't split it. 0 ends it at once, as arcdps does. |
| Enemies for a log (WvW fights) | Off, or 1 to 50 (default off). On a WvW map, a fight in which your squad fought fewer enemy players than this saves no log; the meter still shows it. See [Logs](logs.md#when-a-fight-starts-and-ends). |
| End when enemies stop (WvW fights) | Off, or 5 to 120 s (default 30). On a WvW map, a fight ends this long after your squad last hit, or was hit by, an enemy player, or anything else counted above, even while squad members are still in combat. With **WvW guards and NPCs** off (the default), fighting guards between fights doesn't hold a fight open. Off waits for the whole squad to leave combat. See [Logs](logs.md#when-a-fight-starts-and-ends). |
| Save WvW logs, Save PvE logs, Save PvP logs (Logs) | Which game modes save logs. All on by default. Off: fights there still show in the meter, but save no log. See [Logs](logs.md#which-logs-are-saved). |
| Folder (Logs) | Where logs are saved. **Open folder** shows it in your file manager; **Choose folder…**, **Paste folder** or **Use default** change it. See [Logs](logs.md). |
| Folder per game mode (Logs) | WvW, PvE and PvP logs each go in their own folder (`WvW`, `PvE`, `PvP`) inside the log folder. Off by default. See [Logs](logs.md#a-folder-per-game-mode). |
| Clear this fight | Blanks every window until the next fight starts. |
| Restart the session | Starts the "Whole session" span of every custom window over. |

## Hotkeys

The **Hotkeys** page lists axidps's own keys and the hotkeys plugins offer. Click a shortcut,
then press the keys; <kbd>Esc</kbd> keeps the old one and <kbd>Delete</kbd> clears it. A key
belongs to one hotkey at a time, so giving it to one takes it off another (a note at the bottom
says which). A key that isn't on its default has **Reset** beside it. The hub's key can move but can't be cleared. A bound key reaches
the game only when the plugin made its hotkey pass-through (like F for interact). Plugin
hotkeys, and axidps keys without <kbd>Ctrl</kbd> or <kbd>Alt</kbd>, don't fire while you type in
chat. A plugin's own page lists its hotkeys too.

## Notifications

Plugins can show a short notice on screen, with their name on it, and play a sound.
**Windows → Notifications → Where notices show** picks where the notices appear. On the **Notifications** page, **Plugin notices** and **Plugin sounds** turn either off
for every plugin, and **Volume** sets how loud. Below them, **Per plugin** lists the
plugins that are on and what each may do; a plugin's own switches are on its page. A plugin can
also copy text to your clipboard, but only right after you click it.

## Accounts

Some plugins read your account from the GW2 API. Save your API keys on the **Accounts** page:
copy a key from the ArenaNet account page and press **Paste key**. It's named after its account;
click a name to rename it. You can keep up to 16 keys, one per account. A key needs the `account` permission. Plugins get the key for the account
you're playing (marked "Plugins use this"), or the first key when none matches. They never get the
key itself, only a limited key that lasts an hour and can read just what their page says.

## Other addons

Switches for the loaders (Nexus, arcdps) and arcdps plugins. Each plugin shows by its plain name
(Healing stats), with its file name (`arcdps_healing_stats.dll`) under it. When another addon stops one of
axidps's own (a dot on Other addons in the sidebar), a note at the top says which and offers to
turn it off at the next game start. See
[Switching arcdps, Nexus and plugins off](install.md#switching-arcdps-nexus-and-plugins-off).

## Software update

The **Software update** page shows the axidps version, whether an update is waiting, and
whether core is connected. When a version waits for the game to close and can install while you
play, **Update now** installs it at once. It asks first: the fight in progress is cut in two, the
overlay is gone for a few seconds, and the in-game part updates the next time you start the game.
See [Update now](install.md#update-now).

| Setting | What it does |
| --- | --- |
| Install AxiDPS updates | New versions install when you close the game. On by default. See [Updates](install.md#updates). |
| Update plugins automatically | Updates store plugins when the new version asks for nothing new. Anything else waits for you to press **Update**. On by default. |
| Welcome tour | **Show again** plays the intro from your first start. |
| Discord | **Join** opens the AxiDPS Discord in your browser: ask questions, report bugs and hear about new versions first. |
| Test builds (Advanced) | Also update to pre-release versions before everyone else. They can have more bugs. |
| Developer mode (Advanced) | For plugin authors. See [Developer mode](../plugins/README.md#developer-mode). |

## Plugins

Plugins add windows, or settings pages in the hub. axidps comes with three:

| Plugin | What it does | On by default |
| --- | --- | --- |
| Performance | A window with the game's frame rate, ping and server tick rate | Yes (the window starts hidden) |
| Cursors | Your own mouse cursors. See [Cursors](cursors.md). | Yes |
| Character Outline | Outlines your character so you can find it in a crowd | No |

### The Marketplace

The **Marketplace** has three sections: **Plugins**, **Cursors** and **Themes**. Plugins are
windows and settings that run code. Cursors and Themes are packs of cursor images and looks.
A pack with only cursors or themes shows **No code** (themes only, cursors only, or both), because it runs nothing. A plugin
that brings themes or cursors as well as code shows under Plugins too, with its trust label.
Each section has three views. **Discover** shows a newest or popular item you don't have at
the top, then every item in the section as cards. **Installed** lists what you have in that section,
including the ones that come with axidps, and whether each is on. **Updates** lists the ones
with a new version, with **Update all**. Search the section by name, author, description or tag;
the round-arrow button checks the store for new plugins and versions. Click a plugin for its
store page: pictures, what it does, what it can see (**Basic**, **Reviewed access** and the
servers it **Connects to**) and how far it is trusted (**Reviewed** or **Not reviewed yet**).

**Sort** lists the most popular first, or the newest. Popular is based on how many players download each one.
Each card shows its download count under its button, and a store page shows it beside the trust
label. Updates count as downloads too, and the counts refresh once a day.

- **GET** installs a store plugin and turns it on. Installing is your OK for exactly what its
  page shows it can see.
- **UPDATE** installs a newer version.
- **REPLACE** swaps a plugin you added yourself for the store's version. Your copy is kept.
  In the list such a plugin shows **OPEN**; **REPLACE** is beside it on its store page.
- **OPEN** goes to the page of a plugin you have. For a cursor or theme pack it goes to where
  you use it: the Cursors page or Appearance. Packs are always on, so they have no switch.

Every plugin runs in a sandbox and gets only what you allowed. A few permissions are basic:
your fight, your squad and which map you're on work for any plugin. Anything more, like your
position or build, only loads once the plugin registry has reviewed the plugin. What each
permission means is in [Permissions and trust](../plugins/permissions.md). To install a plugin
by hand, see [Installing](../plugins/README.md#installing) in the plugin guide.

### A plugin's page

Each plugin you have has a page, from the sidebar's **Plugins**. Cursor and theme packs don't:
they have nothing to set, so they live on the Cursors page and in Appearance. From the top:

- Its tile, name and what it does, who made it, its version and how far it is trusted
  (**Reviewed**, **Not reviewed yet**, or **Comes with AxiDPS**), and a switch to turn it on or
  off. When a new version is ready, a strip under it says so, with **Update**.
- **Windows**: its windows, each with a switch to show or hide it. Click one for that window's
  page.
- **Settings**: what the plugin lets you set. A plugin with its own settings page shows it
  here too.
- **Hotkeys** (click a shortcut, then press the keys), and **Notifications**: whether this
  plugin may show notices and play sounds.
- **What it can see**: what it asked for, and any sites it connects to. Highlighted lines are
  access the plugin registry reviewed.
- **View in Marketplace**, its version, and **Remove plugin…**, which uninstalls it with its
  windows and settings.

A plugin that brings its own page into the hub opens on **View**: just that page, across the
hub's whole page area. **About**,
next to **View**, has everything listed above. The plugin's buttons and its switch sit on the
right of the same strip.

Some plugins have **Pop out** at the top: the hub shrinks to just that plugin's settings page,
at the side of the screen and not dimmed, so you can watch the game change while you set it.
Click the axidps button, or **All settings**, to get the full hub back.
