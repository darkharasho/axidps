# Theming


The SDK sets the player's theme on your page as CSS variables and keeps them current. Use them
and your window matches every theme (`midnight glass terminal ember verdant frost contrast`, and any theme a player installs from a [theme pack](../README.md#theme-packs)).

Colours (the `look` event's `tokens`, set as `--<name>`):

| Variable | Use |
| --- | --- |
| `--bg`, `--bar` | Window and title bar background. |
| `--raise`, `--raise-hi` | Raised surfaces (rows, cards), and their hover. |
| `--btn`, `--btn-hi` | Buttons, and their hover. |
| `--line`, `--line-hi` | Borders and dividers, and a stronger one. |
| `--text`, `--title`, `--dim`, `--faint` | Body text, headings, secondary and faint text. |
| `--accent`, `--accent-hi`, `--accent-line`, `--accent-soft` | The accent colour, a lighter one, an accent border, and an accent tint. |
| `--good`, `--bad` | Good and bad numbers. |
| `--tip` | Tooltip background. |

The player's opacity setting is already applied to `--bg`, `--bar`, `--raise` and `--raise-hi`.
Your page's own background is transparent: the window around it draws the background.

Class colours (the `look` event's `prof`, set as `--prof-1` to `--prof-9`):

| Variable | Use |
| --- | --- |
| `--prof-1` … `--prof-9` | The class colours, in profession order: Guardian, Warrior, Engineer, Ranger, Thief, Elementalist, Mesmer, Necromancer, Revenant. |

A theme can change them. `axidpsKit.PROF` and `axidpsKit.profColor(id)` follow the theme too: the
same array is updated in place, so you can keep a reference to it. `prof` in the `look` event has
ten colours, `0` (unknown) to `9`. Without a theme setting they are the usual class colours.

Shape and type (the `look` event's `style`):

| Variable | Use |
| --- | --- |
| `--font` | The font stack. IBM Plex Sans, Fira Code and Lato are included. |
| `--fs` | Font size, with the player's text size applied. |
| `--r`, `--rs` | Window and control corner radius. |
| `--bw` | Border width. |
| `--rh`, `--bh` | Table row height and title bar height, for the text size and compact mode. |
| `--text-scale` | The text size as a factor (`1` is Normal). Multiply your own fixed sizes by it: `font-size: calc(16px * var(--text-scale))`. |

The SDK also adds the class `compact` to `<body>` in compact mode and `caps` for themes with
uppercase titles and headers. Compact mode is spacing only: it makes `--rh` and `--bh` smaller
but leaves the text at the player's text size, so use it for padding, not font sizes.

The `look` event's other fields: `theme` (the theme id), `style.bar` (`"fill"`, `"flat"` or
`"line"`), `style.rows` (`"fill"` or `"line"`, how meter rows draw their bars), `style.caps`,
`opacity` (0.2–1), `compact` (bool), `rows` (the most table rows the player wants shown,
1–50) and `textScale` (the Text size setting as a factor: `0.8`, `0.9`, `1`, `1.15`, `1.3` or
`1.5`, for Smallest, Small, Normal, Large, Larger and Largest). `style.fs`, `style.rh` and
`style.bh` stay the theme's own values; the CSS variables above have the text size and compact
mode applied.

A page in the hub (the `frame` event's `page`, shown on your plugin's page) keeps the hub's text size: its
`--text-scale` is `1` and `--fs` is the theme's, though `textScale` still reports the setting.

The SDK's base styles make the page transparent, set the font, turn off text selection, and make
`<body>` `inline-block` and as wide as its content, so the window fits it.
