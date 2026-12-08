# Cursor sets: pick a set, every cursor matches

Status: design, for approval. Mockup: `.sai/mock/cursors.html` (not committed: it embeds the
game's own cursor images).

## Why

Today the Cursors page lists each game cursor axidps has seen, by its picture only, and the
player picks a file for each one, one at a time. That works, but it asks the player to do the
matching: work out which of 29 unnamed game cursors is "Talk", find the right file in a grid, and
repeat 24 times. A cursor pack such as Tyria cursors arrives with every file named after its
cursor, and the player still has to wire it up by hand.

We know which cursors Guild Wars 2 uses. The page should do the matching. Picking a cursor set
should change every cursor in the game at once, the way picking a theme changes the whole
overlay. This follows the project's usability rules (CLAUDE.md): one obvious choice, sensible
defaults, changes that apply straight away, direct feedback, and Undo.

## Goals

- Picking a set changes every cursor it covers, at once, with no per-cursor setup.
- Every cursor on screen comes from one place: the chosen set, or the game where the set has
  none. No mixing between sets.
- Players can still use their own cursor files, as a whole set made from a folder.
- Works well with many packs installed (dozens of sets).
- Existing setups keep looking the same after the update.

## Non-goals

- Choosing single cursors from different sets. The user decided against mixing: a set is all or
  nothing.
- A per-cursor size or hotspot. One size applies to every cursor.
- Drawing or editing cursors in axidps.
- Recognising a game cursor a patch redrew without an axidps update (see "When the game changes
  a cursor").

## Anti-goals (a failure even if it works)

- A player sees a cursor from a set they didn't pick.
- An update quietly changes how someone's game looks without a way back.
- The page grows a per-cursor editor again under another name.

## Constraints

- Plugin pages run in Servo in game; the page is plain HTML/JS like today
  (`apps/axidps-overlay/plugins/axidps.cursors/`).
- The `cursors` permission stays built-in only.
- The DLL side and the shared file (`axidps_overlay_shm::cursors`) don't change. The DLL still
  gets one replacement per game cursor id; the host works out those replacements from the set.
- Game cursor ids are FNV-1a 64 of width, height and BGRA pixels (`cursor_id`). They are stable
  until a patch redraws a cursor.
- The game's own cursor pictures (the local reference copies used to draw Tyria cursors) must
  never be committed. The table of ids and names may be: it holds hashes and names, no images.
- Sentence case and the hub's existing components (CLAUDE.md).

## Approaches considered

**How a file is matched to a cursor:**

1. **By file name (chosen).** A file named after a cursor (`Attack.cur`, `Interact off.png`) is
   that cursor. Tyria cursors already names its files this way, so it works today with no
   re-release, and a player's folder needs nothing but sensible names. Cost: the 24 names become
   part of the pack format and can't be renamed casually.
2. **A map in the pack manifest** (`"cursors": {"Attack": "cursors/a.cur"}`). Explicit, but
   every pack has to be re-released, and a player's own folder would need a manifest too.
3. **By picture,** comparing a pack's images to the game's. Works for any naming, but guesses,
   and a guess that's wrong breaks the "what you see is what you picked" promise.

**How sets and single cursors relate:**

1. **Whole sets only (chosen by the user).** Simple, predictable, nothing to reset.
2. Sets plus swapping single cursors from other packs, with a popover per cursor. Mocked up and
   dropped: it brought back the per-cursor work this redesign removes, and raised awkward
   questions about what a set switch keeps.

## The design

### Names and the built-in table

axidps has one list of 24 cursor names, in this order:

Pointer, Attack, Interact, Talk, Inspect, Spirit, Friendly, Interact off, Text,
Resize left-right, Resize up-down, Resize diagonal NE-SW, Resize diagonal NW-SE, Hand, Grab,
Grab off, Target, Target off, Spirit blue, Rotate, Rotate friendly, Split, Brush, Dropper.

And a built-in table from game cursor id to name, in the `axidps-cursors` crate. The game uses
29 cursors; 5 of them are second versions of a cursor that's already named, so several ids
share a name and a set's file replaces all of them:

| id | name | note |
|---|---|---|
| `64ee0a1310ad472b` | Pointer | |
| `0f5a70cd968590c8` | Pointer | a second gold pointer |
| `3806be9f46cb78b7` | Pointer | the plain white system arrow the game also uses (my call) |
| `c61bf5c62d2e6dd8` | Attack | |
| `c3d9512fc058cd50` | Interact | |
| `9dbd987cdb1de658` | Talk | |
| `374f02c42f5d4dae` | Inspect | |
| `ce9dcd8c8d1f79d6` | Inspect | a second version |
| `fce15d230aafad9b` | Spirit | |
| `52081c68b9837c9b` | Friendly | |
| `1f432632a79cb891` | Interact off | |
| `017b197969325416` | Text | |
| `8c7e288f86c7eae1` | Resize left-right | |
| `e62b1c2c6b83ba83` | Resize left-right | white system version (my call) |
| `46d9345379eb88d0` | Resize up-down | |
| `f357748950ff6400` | Resize up-down | white system version (my call) |
| `85621d6bfbbebbf9` | Resize diagonal NE-SW | |
| `2434298d898e1e0b` | Resize diagonal NW-SE | |
| `b7c29d80eda0e1c8` | Hand | |
| `fc0cdda62157dce6` | Grab | |
| `7c0dfbee4d037f70` | Grab off | |
| `6abd9409acb2cd74` | Target | |
| `e2a2c6039199d13a` | Target off | |
| `529949a89a54c2b5` | Spirit blue | |
| `ba0dac23fbe4e9b7` | Rotate | |
| `2243550f0a206bc6` | Rotate friendly | |
| `dd335997ef270f6f` | Split | |
| `1ff47adae94a662c` | Brush | |
| `65788bf3833ea81a` | Dropper | |

Mapping the white system cursors to the set's Pointer and Resize cursors means every cursor on
screen matches the set, rather than a stray Windows arrow showing up in some menus.

A game cursor whose id isn't in the table always stays the game's own.

### Reading a set's files

Matching a file name to a cursor ignores letter case, the extension, and spaces, hyphens and
underscores (`InteractOff.cur` and `interact-off.png` are both "Interact off").

- A file matching one of the 24 names is that cursor.
- `Pointer <word>` (for example `Pointer white.cur`) is an extra pointer colour called `<word>`.
- If **no** file matches any name, the set is a **pointer-only** set: every file is a pointer
  colour named after its file (`Ring White.cur` is the colour "Ring White"). This is how Ring
  cursors works without a re-release.
- Files that match nothing in a set that does match something are ignored.
- `.cur` files keep their hotspot. A `.png` has its hotspot at the top left (as today).

The plain `Pointer` file is the set's first colour. Its label is "Standard" (my call; the
mockup's "Gold" was invented).

### Where sets come from

- **Game's own**: always first; every cursor is the game's.
- **Packs**: every enabled plugin with a `cursors` list (no manifest change).
- **Your own sets**: each folder inside the cursors folder (`<config>/cursors/<name>/`) is a set
  named after the folder. "Add your own" picks a folder anywhere and copies its `.cur` and `.png`
  files into `<config>/cursors/<folder name>/` (a clash gets ` (2)` and so on), so the set
  survives the original folder moving. Loose files directly in `<config>/cursors/` aren't a set.

A set's id is its plugin id, or `folder:<name>` for own sets, or `game`.

### What's saved

The plugin's settings become:

```json
{"set": "darkharasho.tyria-cursors", "colours": {"darkharasho.tyria-cursors": "white"},
 "size": 48, "recent": ["darkharasho.tyria-cursors", "folder:My cursors"]}
```

- `colours`: the pointer colour picked per set, so going back to a set brings its colour back.
- `recent`: the last sets picked, newest first, at most 7.

The host turns `set` + `colours` + `size` into the per-id replacements the DLL gets, using the
table. The page no longer sends per-id choices.

If the saved set is gone (plugin turned off or removed, folder deleted), the game's own cursors
are used and the set's card is gone from the gallery. Nothing is rewritten: when the set comes
back, so do its cursors.

### The page

From top to bottom (see the mockup):

1. **Header**: "Cursors" and "Pick a cursor set, and every cursor in the game changes to match."
   The switch in the mockup is the hub's usual plugin on/off, if the hub page has one; this
   design adds no new switch.
2. **Cursor set**: a heading with "Search sets", "Add your own" and "Get more" (opens the
   Marketplace on cursor packs, as "Get more cursors" does today).
   - A gallery of cards. Each shows three of the set's cursors (pointer, attack, talk; the game's
     own where the set has none), its name and one line:
     "The standard cursors" (Game's own), "All 24 cursors", "22 of 24 cursors",
     "Pointer only", "Your files · 9 of 24", plus " · 6 colours" when a set has more than one
     pointer colour. The chosen card has a check and an accent border.
   - Collapsed, the gallery shows at most 8 cards: Game's own, then `recent`. If the chosen set
     isn't among them it takes the last place. Clicking a card never reorders the cards on
     screen; `recent` changes for next time.
   - "Show all N sets" (only when there are more than 8) shows every set: Game's own, then the
     rest by name. "Show fewer" goes back.
   - Search filters by name across all sets. No result: "No set called "x". Look in the
     Marketplace".
3. **Try it**: six spots (Pointer, Attack, Interact, Talk, Hand, Text) over a game-like
   background; hovering each shows that cursor from the chosen set, so the result is visible
   without going in game.
4. **Look**:
   - **Pointer**: the chosen set's pointer colours as swatches, the chosen one ringed. Subline:
     "White · 6 colours in this set". A set with one pointer shows no swatches and "This set has
     one pointer". Game's own: "The game's pointer".
   - **Size**: 32, 48, 64, 96 or 128 px for every cursor, a slider with a small and large
     preview of the pointer (48 to start with, as today).
5. **In this set**: a collapsed row "See every cursor" (subline "Cursors the set doesn't have
   stay the game's own", badge "All 24" or "22 of 24"). Open, a read-only grid of the 24
   cursors, each with its picture and where it comes from (set name, or "Game's own", dimmed).
6. **More**:
   - **Your own sets**: "Sets added from a folder. Name each file after its cursor, like
     Attack.cur, and it's found automatically", button "Open folder".
   - **Custom Cursors**: "Bring over a set from the Custom Cursors addon", button "Import"
     (shown only when a Custom Cursors setup is found, as today).

Picking a set applies at once and shows a toast "Switched to X." with **Undo**, which puts the
previous set back. Picking a colour or size applies at once with no toast.

### Custom Cursors import

Import still reads Custom Cursors' setup and matches each file to a game cursor id by its saved
picture (`import.rs`). It then looks the id up in the table and copies the file into
`<config>/cursors/Custom Cursors/<cursor name>.<ext>`, making a set called "Custom Cursors",
and picks that set. Files for ids not in the table are skipped and listed as "a cursor axidps
doesn't know yet". Custom Cursors' per-cursor size is dropped (one size for all); its hotspot is kept by
writing the file as a `.cur`, as in the move-over below. The first-run auto-import stays.

### Moving existing setups over

On first load with the new page, if the old per-id `choices` exist and there's no `set`:

- If picking a pack as the set gives exactly the cursors the player has now, that pack becomes
  the set (with the pointer colour they used). "Exactly" means every game cursor gets the same
  file as before, so a player who only took one pointer from a pack doesn't suddenly get the
  whole pack. Choosing the pack is only a shortcut; anything less exact takes the next path.
- Otherwise the chosen files are copied into `<config>/cursors/My cursors/`, each renamed to its
  cursor's name (by the table), and that folder becomes the set. Choices for ids not in the
  table are dropped. Where two ids that share a name had different files, the file on the
  first id in the table wins. Most common size wins.
- A choice with its own hotspot is written out as a `.cur` with that hotspot built in, so the
  click point doesn't move. (The same applies to the Custom Cursors import.)
- The old `choices` are kept in settings, untouched, so nothing is lost.

This keeps how each player's game looks today as closely as the new model allows.

### Pictures of the game's own cursors

The game's own pictures (Game's own card, cards and grid cells where a set has no file, "Try
it") come from the cursors axidps has seen, as today (`<config>/cursors.json`). A cursor not
seen yet on this install shows a neutral placeholder, like today's "?" (my call; no new capture
work).

### When the game changes a cursor

If a patch redraws a cursor its id changes, the new id isn't in the table, and that cursor
shows as the game's own until an axidps update adds the id. The table is plain data so adding an
id is a one-line change in a patch release. axidps should log unknown ids it sees (once each),
so they can be found.

## Docs

- `docs/guide/cursors.md` is rewritten for sets: picking a set, pointer colours, size, your own
  sets and the naming rule (with the 24 names), Custom Cursors import, what happens when a set
  is removed.
- `docs/plugins/README.md` "Cursor packs": name files after the 24 cursors, `Pointer <word>` for
  extra colours, and pointer-only packs.

## Left to the builder

- How the host and page split the work (the host knows files and the table; the page shows
  cards), and the exact state message, as long as the page never sends per-id choices.
- Thumbnail sizes, card layout details and styling within the hub's existing components.
- Tests: name matching, pointer-only detection, migration, import into a set, and the gallery's
  collapsed ordering.
