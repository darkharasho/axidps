# Cursors

The built-in **Cursors** plugin swaps the game's mouse cursors for images you pick. It is on by
default. Its page is in the hub: click **Cursors** under the sidebar's Plugins. Every change is saved and
applied at once.

## Your cursor files

Cursor images live in your cursors folder:

- **Windows:** `%APPDATA%\axidps\cursors\`
- **Linux:** `~/.config/axidps/cursors/`

It takes `.cur` files (every image in them, with their hotspot) and `.png` files (one image,
the hotspot at the top left). Click **Open folder** on the Cursors page to open it, and
**Refresh** after you add files.

## Cursor packs

Plugins from the Marketplace can bring cursors too. **Get more cursors**, at the bottom of the page, opens the Marketplace's Cursors section, which lists packs that bring only cursors. While such a plugin is on, the file grid
lists its cursors under the plugin's name, after your own files. Its page in the hub says
"Adds *N* cursors". Turn the plugin off or remove it and any cursor you picked from it shows
"file missing", and the game's own cursor comes back.

## Picking a cursor

The page lists one row per game cursor axidps has seen. If it's empty, it says "Move the mouse
around in game; each cursor the game uses shows up here." axidps remembers the cursors it has
seen, so the list is there next time too.

Each row shows the game's cursor, then the file it uses now ("game's own" until you pick one).

1. Click the right-hand picture to open the file grid.
2. Pick a file, or **Game's own** to go back to the game's cursor.
3. Pick a size: 32, 48, 64, 96 or 128 (48 to start with).

A row whose file is gone says "file missing" in red. Put the file back, or pick another.

## Importing Custom Cursors

If you used the Custom Cursors addon, axidps can bring your setup over. When the game folder has
a Custom Cursors setup (`addons/CustomCursors/settings.json`), the page shows **Import from
Custom Cursors**.

The first time the page finds a setup, and you haven't picked any cursors yet, it imports by
itself. Click the button to import again later; if you have choices already, it asks "Replace
your current choices?" first.

Importing:

- copies each cursor file Custom Cursors uses into your cursors folder (a different file with
  the same name is kept, and the copy gets a name like `Name (2).cur`);
- matches each one to the game cursor it replaced, using the picture of that game cursor
  Custom Cursors saved;
- keeps Custom Cursors' size (the nearest of the five sizes) and its hotspot.

It then says "Imported *N* cursors." and lists anything it skipped, with why: no saved picture
of the game cursor it replaces, a damaged saved picture, not a `.cur` or `.png` file, or the
file missing.

## With Custom Cursors still installed

If Custom Cursors is still loaded (its `Custom_Cursors.dll` is in the game folder's `addons`),
the page says:

> Custom Cursors is also running. Turn one of them off, or both will change the same cursors.

Turn off the Cursors plugin (the switch at the top of its page), or disable Custom Cursors.
