# Make a theme

You can make your own theme and use it for every window. Your themes live under **My themes** on
the Appearance page in the hub. Changes save by themselves.

## Start a theme

- **New theme** makes a theme from Midnight and opens it.
- **Make an editable copy** on any theme card makes your own copy of it, so you can change it.
- A theme in My themes has **Edit** and a menu: **Duplicate**, **Copy code**, **Save file…** and
  **Delete…**. Delete asks first, and it can't be undone. If you delete the theme you're
  using, your windows go back to Midnight.

You can also make a theme in your browser at
[dps.axi.link/theme-editor](https://dps.axi.link/theme-editor/) and import it in AxiDPS.

## The editor

The editor opens as **Appearance › your theme's name**. A sample beside the controls shows your
changes as you make them. If the theme is the one you're using, your windows change too. If it
isn't, **Use this theme** switches to it. **Back** goes to Appearance.

**Name** at the top renames the theme: click it, type, and press Enter. Names are up to 32
characters.

Click any colour to change it. You can type a colour like `#7aa2f7`, drag the hue, saturation and
lightness, or pick one of the theme's own colours. **Fill in the rest**, **Fix it**, **Use this
set** and **Reset** change many colours at once, so each one shows **Undo** for a few seconds.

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
background". **Fix it** changes the colours just enough to solve it. If it can't solve
everything, it says so; try a different background.

A theme that doesn't pass still works. You can use it as it is, but you can't publish it until it passes.

## Publish a theme

**Publish…** in the editor's toolbar puts your theme in the Marketplace, where anyone can find it
and install it. It shows under your GitHub name. A theme has to pass the readability check first.

1. **Sign in to GitHub.** AxiDPS shows a code. **Copy code and open GitHub** copies it and opens
   GitHub, where you paste it. You only do this once. Signing in lets AxiDPS change your public
   repositories on GitHub (a repository is a place on GitHub where files are kept): it makes and
   updates your themes' repositories with it. You can take that back any time at
   github.com/settings/applications.
2. **Make the theme's page on GitHub.** This makes a public repository on your account called
   `axidps-<theme-id>-theme`.
3. **Upload version 1.0.0.** The theme goes into that repository.
4. **Add it to the Marketplace.** The first time, this sends the Marketplace a request to list
   your theme. To send it, AxiDPS usually makes a copy of the Marketplace list on your account
   (a repository called `axidps-plugins`).
5. **Waiting for the Marketplace.** It's usually live within an hour. When it is, the sheet says
   **Live**, and **Show in Marketplace** takes you to it. If it still isn't in after a day, the
   editor says so; open **Publish…** to see why.

If you stop partway, or something goes wrong, **Publish** again picks up where it stopped. If the
Marketplace finds a problem, it says what, and you can change it and publish again.

A version that's already out is never changed. If your theme's repository already has that
version, AxiDPS publishes the next one instead (for example 1.0.4 when 1.0.3 is out), and the
sheet shows the number it used.

## Update a published theme

Change the theme, then **Publish…** again. It asks **Publish version 1.0.1?** Everyone who has
the theme gets the new version, and it's listed within the hour.

## Sign out of GitHub

The Accounts page shows who you're signed in to GitHub as. **Sign out** asks first. Your
published themes stay published. Publishing again signs you in again.

## Codes and files

- **Copy code** puts the theme on your clipboard as a short code that starts with
  `axidps-theme:1:`. Send it to someone and they can paste it in.
- **Save file…** writes the theme to a file you can send or keep.
- **Import theme…**, on the Appearance page, takes **Paste a code** or **Open a file…**. If it's
  a theme you already have (even one you've renamed since), it asks you to **Replace** it or
  **Keep both**.

Your themes are files in the `my-themes` folder of your config folder:

- **Windows:** `%APPDATA%\axidps\my-themes\`
- **Linux:** `~/.config/axidps/my-themes/`

A theme that uses a font from a theme pack can't be imported, because the font stays with the
pack.
