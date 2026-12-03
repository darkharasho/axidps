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
later. If you used axidps before this tour came out, you see it once too. To see it again, open the hub's Options, then Windows, and
click **Show it again** next to Welcome tour.

## Keys and the axidps button

| Key | What it does |
| --- | --- |
| <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>M</kbd> | Open or close the hub. If the overlay is hidden, it shows it first. |
| <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>H</kbd> | Hide or show the whole overlay. axidps remembers this the next time you play. |
| <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd> | Start or stop moving windows (see [Moving windows](#moving-windows)). |
| <kbd>Esc</kbd> | Close the hub, or stop moving windows. |

These are the keys axidps starts with. If another addon uses one, move it in **Options →
Hotkeys** (see [The Plugins tab](#the-plugins-tab)).

The **axidps button** sits beside the game's own menu icons at the top left. Click it to open
or close the hub. A green dot on it means you are in a fight. With Blish HUD or Nexus
running, it sits right of the target bar at the top centre instead, where their icons don't
reach. You can move it like any other window.

## The hub

The hub is one large window over the dimmed game. A click outside it, or <kbd>Esc</kbd>, closes
it. Drag it by its name (top left) to move it; double-click there, or click **Centre**, to put it
back in the middle.

It has three tabs:

- **Windows**: every window, on screen or hidden, and the settings of the one you pick.
- **Plugins**: plugins from the store and from your computer.
- **Options**: how the windows look, what gets counted, plugin hotkeys, switches for arcdps, Nexus and arcdps
  plugins (see [Switching arcdps, Nexus and plugins off](install.md#switching-arcdps-nexus-and-plugins-off)),
  updates, and the pages of plugins that have one.

## Showing and hiding windows

In the hub's Windows tab, the list on the left has two parts, **On screen** and **Hidden**.
Click **Show** on a hidden window to open it. Click a window to see its settings on the right:

- **Show on screen** (or the **Show** / **Hide** button): open or close it.
- **Width**: tables, bars and number windows fit their columns (**Auto**), or take the width you
  set. **Use for all** gives every such window this width, so they line up.
- **Show fight state**: the footer light and fight time, or the title bar text (see
  [Fight state](#window-names-and-fight-state)).
- **Damage % share** (the Meter): each damage cell adds its share of the damage of everyone
  the window lists, as arcdps's damage %: `1.2M (9%)`. With My subgroup only, it's the share of
  your subgroup. Off by default.

The game shows at most 16 windows at once. Two are kept for the hub and for moving windows, so
every other window, built-in or plugin, shares 14. Past that, the hub says "axidps can show 14
windows at once. Hide one first."

At the bottom of the Windows tab:

- **Clear this fight** blanks every window until the next fight starts.
- **Clear session** starts the "Whole session" span of every custom window over.
- The axidps version and its update status.

## Moving windows

Click **Move windows on screen** in the hub's Windows tab, or press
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

With **Join windows that touch** on (Options > Windows), you can join two table windows into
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
| **Healing** | Healing, barrier and healing per second per player. Switch on **Barrier per second** in its settings for a BPS column. See [Healing and sharing](healing.md). |
| **Fight** | Squad totals for the current fight: duration, squad size, damage, squad DPS, down contribution, enemies downed, kills, strips, cleanses, your healing, damage taken, downed, deaths. |
| **Timeline** | Squad damage dealt and taken per second over the fight. |
| **Details** | One player's breakdown. See below. |

In the table windows:

- Click a column header to sort by it; click again to reverse.
- Scroll the mouse wheel over a table to see more players. **How many players to show**
  (Options > Windows, 1 to 50, default 15) sets how many rows show at once.
- Hover a column header for what it counts, and a name for the player's account.
- A dimmed number is incomplete: condition damage estimated for a player whose exact ticks
  nobody shares, or healing the game didn't report to you (see [Healing](healing.md)).

You can give a built-in window your own name: select it in the Windows tab and click its
**Name**. Clear the name to go back to the usual one. Its columns can't be changed; to change
them, click **Make a copy**: you get a custom window with the same columns.

### Details

Click a player's row in any table to open **Details** beside that window. Click the same row
again, or its ✕, to close it. It opens on the stat you clicked. Its views are Damage, Power,
Condi, Taken, Healing, Heal in, Strips, Cleanses and Boons, each with a chart over the fight and
a table. Healing and Heal in switch between **By skill** and **By player**. Click a skill to mark
its casts on the chart. Boons shows each boon's uptime, and what the player generated for
themself, their subgroup and the squad.

Skill icons come from ArenaNet's API (`api.guildwars2.com`).

## Your own windows

Click **+ New window** in the Windows tab and pick **Blank** or **Copy of** a window you have.
You can have up to 16 of your own windows, with up to 16 columns each, enough for every boon. A custom window's settings:

| Setting | Choices |
| --- | --- |
| Name | Click it to type a name. |
| Each row is | A player, A subgroup (players added up, boon uptime averaged), Both (each subgroup, then its players), One total, A boon |
| Who to count | Squad, My subgroup, Just me, and **Only these classes** to filter by profession or spec |
| Count over | This fight, Last 10s, Last 30s, Last 60s, Whole session |
| Show it as | Table, Bars, One number, Chart |
| Columns | **+ Add a column** to search the stats; drag the grip to reorder. Each column shows its total, per second (`/s`) or share (`%`). **+ Every boon's uptime** adds them all at once. |
| Sort by | Any column or Name, Highest first or Lowest first |
| How many rows | How many players show at once: Auto (Options > Windows > How many players to show) or a number. Scroll the wheel over the window for the rest. |
| Boon headers | Short names (`Mgt`, `Qck`) or the boons' icons. Shown when a column is a boon. |
| Boon cells | Plain numbers, or **Bars**: each boon cell sits on a bar as long as its uptime (or its stacks out of 25, for Might and Stability), from red to green, as in arcdps's boon table. Shown when a column is a boon. |
| Name length | Full names, or cut to 1 to 12 letters. |
| Column widths | Drag the divider at the right edge of a column's header to make it narrower or wider (not while arranging windows: there a drag moves the window). **Reset widths** goes back to the usual sizes. |

Every stat you can pick, and why it is allowed, is listed in
[Custom window stats](../custom-windows-stats.md). Healing columns include **Healing and barrier
(HPS)** (healing and barrier given, per second in brackets) and **Barrier (BPS)** (barrier given, per
second in brackets). Click **Remove** to delete a custom window.

## Profiles

Options > Profiles keeps sets of windows to switch between, say one for healing and one for
DPS: which windows are open, where, their widths and their own settings. Your own windows and
every other setting are shared by all profiles.

- **+ New profile from these windows** saves the windows as they are now. Click a profile's name
  to rename it. You can have up to 12.
- **Use** switches to a profile. The profile in use keeps every change you make.
- **Use for** your character ties that character to the profile: it switches when you log in on it.
- **Export** copies a code for the profile to the clipboard. Send it to someone; it carries the
  profile's windows, including the custom windows it shows.
- **Import** adds a profile from a code you copied. It gets a free name, and its custom windows
  are added to yours (there's room for 16).
- **Remove** deletes a profile.

## Look

Options > Look sets how every meter window looks.

### Themes

Click a theme to use it. Each theme brings its own see-through level and blur, which you can
change afterwards.

| Theme | Font | Notes |
| --- | --- | --- |
| Midnight | IBM Plex Sans | The default. Dark blue. |
| Glass | IBM Plex Sans | Very see-through, strong blur. |
| Terminal | Fira Code | Green on black, square corners, uppercase titles. |
| Ember | Lato | Warm and opaque, uppercase titles. |
| Verdant | IBM Plex Sans | Dark green. |
| Frost | Lato | A light theme. |
| Contrast | system font | Black and white with yellow, thick borders, opaque. |

### The other look settings

| Setting | What it does |
| --- | --- |
| How see-through | 100% down to 20%, in steps of 10. Lower is more see-through. |
| Blur | Off, Soft, Medium, Strong. Softens the game behind see-through windows. |
| Corners | Theme's, Square, Slight (4 px), Round (8 px), Rounder (14 px). How round the window corners are. Picking a theme brings its own. |
| Text size | Smallest, Small, Normal, Large, Larger, Largest. Rows and columns grow or shrink with it. |
| Compact windows | Tighter rows, padding and title bars. The text keeps its size. |

### Window names and fight state

| Setting | What it does |
| --- | --- |
| Show window names | Off: no title bar at all, just the rows. The names come back while you move windows. |
| Name size | The same steps as Text size. |
| Name alignment | Left, Centre, Right |
| Fight state | **Light in the footer** (green in combat, red out of it, beside the fight time) or **Text in the title bar** |

### Window layout

Options > Windows:

| Setting | What it does |
| --- | --- |
| How many players to show | Rows per table, 1 to 50. Scroll for the rest. |
| Gap between snapped windows | 0 to 32 px (default 6). 0 puts snapped windows edge to edge. |
| Join windows that touch | See [Moving windows](#moving-windows). Off by default. |
| Drag windows by their title bar | Move a window any time by dragging its title bar, without **Move windows on screen**. Needs window names shown. |

## Plugins

Plugins add windows, or pages in the hub's Options. axidps comes with three:

| Plugin | What it does | On by default |
| --- | --- | --- |
| Performance | A window with the game's frame rate, ping and server tick rate | Yes (the window starts hidden) |
| Cursors | Your own mouse cursors. See [Cursors](cursors.md). | Yes |
| Character Outline | Outlines your character so you can find it in a crowd | No |

### The Plugins tab

The Plugins tab lists the store's plugins and the ones on your computer together. Filter the
list with **Everything**, **Installed** or **Has an update**, or search it. **Refresh** checks the
store for new plugins and versions.

Each row shows what the plugin asks for and how far it is trusted. A plugin nobody has
reviewed says "Not checked yet. Nobody has looked at what this plugin does." Its buttons:

- **Install** installs a store plugin and turns it on. Installing is your OK for exactly what
  its row shows it asks for.
- **Update** installs a newer version.
- **Turn on** / **Turn off** switches a plugin you have.
- **Remove** uninstalls a store plugin, with its windows and settings.
- **Replace yours** swaps a plugin you added yourself for the store's version. Your copy is kept.

Some plugins read your account from the GW2 API. Save your API keys in **Options → GW2 API
key**: copy a key from the ArenaNet account page, give it a name if you like (otherwise it's named
after its account) and press **+ Paste key**. You can keep up to 16 keys, one per account; click a
name to rename it. A key needs the `account` permission. Plugins get the key for the account
you're playing (marked "Plugins use this"), or the first key when none matches. They never get the
key itself, only a limited key that lasts an hour and can read just what their card says.

**Options → Hotkeys** lists axidps's own keys and the hotkeys plugins offer: click **Set** and
press the key, or **Clear** to unbind one. A key belongs to one hotkey at a time, so giving it to
one takes it off another. The hub's key can move but can't be cleared. A bound key reaches
the game only when the plugin made its hotkey pass-through (like F for interact). Plugin hotkeys, and axidps keys without <kbd>Ctrl</kbd> or <kbd>Alt</kbd>,
don't fire while you type in chat.

Plugins can show a short notice at the top of the screen, with their name on it, and play a
sound. **Plugin notices** and **Plugin sounds** in the Plugins tab turn either off, and **Sound
volume** sets how loud. A plugin can also copy text to your clipboard, but only right after you
click it.

**Update plugins by themselves** (on by default) updates store plugins when the new version
asks for nothing new. Anything else waits for you to press **Update**.

Every plugin runs in a sandbox and gets only what you allowed. A few permissions are basic:
your fight, your squad and which map you're on work for any plugin. Anything more, like your
position or build, only loads once the plugin registry has reviewed the plugin. What each
permission means is in [Permissions and trust](../plugins/permissions.md). To install a plugin
by hand, see [Installing](../plugins/README.md#installing) in the plugin guide.

### Plugin windows and pages

A plugin's windows are listed in the Windows tab like the others. Their settings there include
two of axidps's own: **Show title bar** and **See-through background**, plus any the plugin
adds.

A plugin with a hub page lists it in Options, under **Plugins**, with an on/off switch at the
top. Some pages have **Pop out**: the hub shrinks to just that page, at the side of the screen
and not dimmed, so you can watch the game change while you set it. Click the axidps button, or
**Options**, to get the full hub back.
