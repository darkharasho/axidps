# Cursors

The built-in **Cursors** plugin swaps the game's mouse cursors for a whole cursor set. It is on by
default. Its page is in the hub: click **Cursors** under the sidebar's Plugins. Every change is
saved and applied at once.

## Picking a set

The page opens on a gallery of cursor sets. Each card shows three of the set's cursors, its name
and a short line, like "All 24 cursors" or "Pointer only". **Game's own** is always first, and it
is what you have until you pick something else.

Click a card and every cursor in the game changes to match. AxiDPS says "Switched to *name*."
and shows **Undo**, which puts the last set back.

- The gallery shows up to 8 sets: Game's own, then the ones you picked lately. Click **Show all
  *N* sets** to see every set, and **Show fewer** to go back.
- Type in **Search sets** to find a set by name. If nothing matches, it says "No set called
  "x". Look in the Marketplace".
- Under **Try it**, hover each spot (Pointer, Attack, Interact, Talk, Hand, Text) and your
  cursor turns into that one from the set you picked, so you can see it without finding it in
  game. It goes back as soon as you move off.
- A set that doesn't have a cursor leaves that one as the game's own. Open **See every cursor**
  to see all 24 and where each one comes from.

A set is all or nothing: you can't mix cursors from two sets.

## Pointer colour and size

Under **Look**:

- **Pointer:** some sets have more than one pointer colour. Click a swatch to pick one. AxiDPS
  remembers the colour for each set, so going back to a set brings its colour back. A set with
  one pointer says "This set has one pointer".
- **Size:** 32, 48, 64, 96 or 128 pixels, for every cursor (48 to start with).

Neither shows a message. They apply at once.

## Getting more sets

**Get more** opens the Marketplace's Cursors section, which lists cursor packs and plugins that
bring cursors. A cursor pack shows up in the gallery as a set under its own name as soon as it's
installed. A pack has no switch and no page of its own: this page is where you use it.

A pack's card has a **…** button with:

- **Update**, when a newer version is ready.
- **Remove**, which asks first. If the pack was your set, the game's own cursors come back.

A plugin that brings cursors as well as windows works the same way while it's on, but you turn
it off or remove it from its own page. If you do, its card leaves the gallery and the game's own
cursors come back. Your choice is not forgotten: turn the plugin back on and its set is picked
again.

## Your own sets

You can make a set from your own cursor files.

1. Put your files in a folder. Name each one after the cursor it replaces, like `Attack.cur`.
2. Click **Add your own** and choose that folder. AxiDPS copies its `.cur` and `.png` files
   into your cursors folder, so the set keeps working if you move the original. A file that
   clashes with another gets a name like `Name (2).cur`.
3. The folder's name becomes the set's name, and AxiDPS picks the set.

Your own sets have a **Custom** label on their card. To rename one, pick it, type a new name in
**Name** under **In this set**, and press Enter. Renaming changes its folder's name too.

Your cursors folder is here, and each folder inside it is a set. Click **Open folder** under
**Your own sets** to open it.

- **Windows:** `%APPDATA%\axidps\cursors\`
- **Linux:** `~/.config/axidps/cursors/`

Files directly in the cursors folder, outside any folder, aren't part of a set.

### Naming your files

AxiDPS finds each cursor by its file name. It ignores capital letters, spaces, `-` and `_`, so
`InteractOff.cur` and `interact-off.png` both mean "Interact off". These are the 24 names:

- Pointer
- Attack
- Interact
- Talk
- Inspect
- Spirit
- Friendly
- Interact off
- Text
- Resize left-right
- Resize up-down
- Resize diagonal NE-SW
- Resize diagonal NW-SE
- Hand
- Grab
- Grab off
- Target
- Target off
- Spirit blue
- Rotate
- Rotate friendly
- Split
- Brush
- Dropper

You don't need all 24. A cursor your set doesn't have stays the game's own. A file that matches
none of the names is ignored.

To add another pointer colour, name a file `Pointer <word>`, like `Pointer white.cur`. The word
is the colour's name. The plain `Pointer` file is the first colour, called "Standard".

A folder where no file matches any of the 24 names is a **pointer-only** set: every file is a
pointer colour, named after the file. `Ring White.cur` is the colour "Ring White". The other
cursors stay the game's own.

`.cur` files keep their hotspot (the click point). A `.png` has its hotspot at the top left.

## Importing Custom Cursors

If you used the Custom Cursors addon, AxiDPS can bring your setup over. When the game folder has
a Custom Cursors setup (`addons/CustomCursors/settings.json`), **Custom Cursors** appears under
**More** with an **Import** button.

The first time the page finds a setup, and you haven't picked a set yet, it imports by itself.
Click **Import** to do it again later.

Importing makes a set called "Custom Cursors" in your cursors folder and picks it. Each cursor
Custom Cursors used is matched to the game cursor it replaced, using the picture Custom Cursors
saved of it, and named after that cursor. Your hotspots are kept. Custom Cursors' own sizes are
not: one size now applies to every cursor, so pick it under **Look**.

It then says "Imported *N* cursors." and lists anything it skipped, with why. That can be a
cursor AxiDPS doesn't know yet, a missing or damaged saved picture, a file that isn't `.cur` or
`.png`, or a missing file.

## Coming from older versions

If you picked cursors one at a time in an earlier version, AxiDPS moves your setup over when it
starts, so your game looks almost the same. The one difference: the plain white system arrow and
the white resize cursors now follow your set too.

- If one pack gives you exactly the cursors you have now, that pack becomes your set.
- Otherwise your cursors are copied into a set called "My cursors".

Nothing is deleted. Your old choices stay saved.

## With Custom Cursors still installed

Custom Cursors is a Nexus addon: it runs when its `Custom_Cursors.dll` is in the game folder's
`addons` and AxiDPS loads Nexus (see
[Switching arcdps, Nexus and plugins off](install.md#switching-arcdps-nexus-and-plugins-off)).
While it runs, the page says:

> Custom Cursors is also running. Turn one of them off, or both will change the same cursors.

Turn off the Cursors plugin (the switch at the top of its page), or disable Custom Cursors.
