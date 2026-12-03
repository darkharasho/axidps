# axidps

## Design language and usability

Take design and usability cues from Apple's apps and the Human Interface Guidelines. That approach is what made the sidebar hub redesign (#77, v1.1.0) work, and new UI should feel like it belongs next to it.

- **Clarity first.** One page per area, plain names, and a short line saying what something does. Prefer a sidebar with focused pages (System Settings style) over tabs that pile up controls.
- **Deference.** The content and the game come first. Keep chrome quiet: restrained colour, soft grouping, no borders or ornament that don't help.
- **Grouped settings.** Related options sit together in inset groups with a short heading and, where needed, a one-line footnote under the group. Rarely used options go under an Advanced disclosure, not on the main page.
- **Sensible defaults.** Things should work without configuration. Settings change things straight away; avoid Save/Apply steps.
- **Show, don't describe.** Live previews (like the Appearance sample or the screen in miniature) beat paragraphs of explanation.
- **Findable.** Anything a user can set should be reachable by settings search and by following the obvious path.
- **Consistent controls.** Switches for on/off, segmented controls for a few exclusive choices, menus for longer lists. Reuse existing hub components before making new ones.
- **Forgiving.** Destructive actions (Remove, Reset) are clearly marked and confirmed; navigation has Back and Forward.
- **Plain, short wording.** Sentence case labels, no jargon where a plain word works.

This is about taking cues, not cloning Apple: keep axidps's own look, icons and theme, and use no Apple assets or trademarks.
