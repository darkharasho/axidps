# Ash themes

A sample theme pack. It has no windows and no code: only a manifest and one theme file.

- `axidps-plugin.json` lists the theme in `themes`, sets `"api": 2` (which theme packs need) and has an empty `windows` list.
- `themes/ash.json` is a dark theme. It uses the built-in IBM Plex Sans font, blood-red row bars
  (`"bars": "blood"`) and a seam under the title bar (`effects.titleSeam`).

To make your own pack, copy this folder, change the `id` in the manifest and the `id` and `label`
in the theme, and edit the colours.

To ship fonts, put `.woff2` or `.ttf` files in the folder, list them in `fonts`, and name one as
the theme's `font` by its file name without the extension. A pack may have up to 8 themes and 4
fonts.

Check it with:

```
axidps plugin check docs/plugins/theme-example
```

`plugin check` prints `ok` when every theme passes. It prints `warning:` lines for things that are
ignored or adjusted (an unknown key, a number out of range), and a `problem:` line for each
problem that stops the pack from loading, such as a text colour that is too dim to read.

Preview it with `axidps plugin preview docs/plugins/theme-example`.
