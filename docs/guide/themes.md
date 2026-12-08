# Make a theme

You can make your own theme and use it for every window. Your themes live under **My themes** on
the Appearance page in the hub. Changes save by themselves.

## Start a theme

- **New theme** makes a theme from Midnight and opens it.
- **Make an editable copy** on any theme card makes your own copy of it, so you can change it.
- A theme in My themes has **Edit** and a menu: **Duplicate**, **Copy code**, **Save file…** and
  **Delete…**. Delete asks first, and it can't be undone. If you delete the theme you're
  using, your windows go back to Midnight.

## The editor

The editor opens as **Appearance › your theme's name**. A sample at the top shows your changes
as you make them. If the theme is the one you're using, your windows change too. If it isn't,
**Use this theme** switches to it. **Back** goes to Appearance.

Each tab has one job:

- **Colours:** the background, accent, and the colours for good and bad. **Fill in the rest**
  works out the other colours from the ones you picked. **Advanced** has every colour.
- **Bars:** what colour the bars are (class colours, one colour or a gradient), glass or flat,
  how solid they are, where they sit in a row, and how your own row looks.
- **Names:** the colour of names, your own name, the edge on class names, and the spec icons.
- **Title bar:** the style, font, size and the line under it.
- **Shape:** the font, text and row size, corners, borders, and the starting see-through level
  and blur. Players can still change those two.
- **Effects:** a light on each window and a glow along the edge.

## The readability check

Under the sample, AxiDPS checks that text can be read and that things you need to tell apart
can be. It names each problem in plain words, like "Dim text is hard to read on the
background". **Fix it** changes the colours just enough to solve it.

A theme that doesn't pass still works. You can use it as it is. The check is there to help.

## Codes and files

- **Copy code** puts the theme on your clipboard as a short code that starts with
  `axidps-theme:1:`. Send it to someone and they can paste it in.
- **Save file…** writes the theme to a file you can send or keep.
- **Import theme…**, on the Appearance page, takes **Paste a code** or **Open a file…**. If you
  already have a theme with the same name, it asks you to **Replace** it or **Keep both**.

Your themes are files in the `my-themes` folder of your config folder:

- **Windows:** `%APPDATA%\axidps\my-themes\`
- **Linux:** `~/.config/axidps/my-themes/`

A theme that uses a font from a theme pack can't be imported, because the font stays with the
pack.
