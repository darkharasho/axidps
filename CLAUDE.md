# axidps

## Usability: think like Apple, look like axidps

Take Apple's approach to usability (the Human Interface Guidelines way of thinking), not its look. The sidebar hub redesign (#77, v1.1.0) worked because of how it behaves: one clear place for each thing, plain names, and settings you can find. New UI should work that well. Visually it stays axidps: our own theme, icons, layout and components. Don't copy Apple's visual styling, controls, icons or wording.

What to take from Apple:

- **Clarity.** Each area has one obvious home with a plain name and a short line saying what it does. Don't cram unrelated controls onto one page.
- **Deference.** The game and the content come first. The interface stays quiet and stays out of the way.
- **Progressive disclosure.** Common options up front, rarely used ones tucked under Advanced.
- **Sensible defaults.** Things work without configuration. Changes take effect straight away, with no Save or Apply step.
- **Direct feedback.** Show the result live (like the Appearance sample or the screen in miniature) instead of explaining it.
- **Findable.** Anything a user can set can be reached by settings search and by the obvious path.
- **Consistency.** The same kind of choice always uses the same kind of control. Reuse existing hub components before making new ones.
- **Forgiving.** Destructive actions (Remove, Reset) are clearly marked and confirmed, and navigation can always go Back.
- **Plain wording.** Short, sentence-case labels, and no jargon where a plain word works. Sentence case covers everything: rows, buttons ("Make an editable copy"), sidebar names ("Software update") and sheet titles. Only names keep their capitals (AxiDPS, WvW, arcdps, Details). The product is "AxiDPS" in UI text.

## Feedback bar: good for everyone, or good for one player?

Every request comes from one person, but each setting we add is one more for everyone to read past. Before building a request, decide which of these it is:

1. **Good for everyone.** Most players would want it or never notice it, e.g. a bug fix, a clearer label, or a better default. Build it into core with no setting, or change the default.
2. **Good for a group.** One kind of player wants it (commanders, healers, WvW roamers, raiders), and it fits an option or list we already have. Add it as one more choice in that existing control, not as a new toggle. Put it under Advanced if few will look for it. Example: a whole-row bar becomes a third choice in Row bars next to Full and Line.
3. **Good for one player.** It's a personal workflow, a one-off layout, or a stat only one build cares about. Don't add it to core. Point the player at a plugin (the plugin API, or a skill like `axidps-plugin`), or say no kindly.

Signs a request belongs in core:
- More than one player has asked for it, or it closes a gap with arcdps (axidps may do more than arcdps, never less).
- It works in every window that has the same kind of thing. A column setting applies to every table, not just the one the player was looking at.
- It needs no new kind of control and no new page.

Signs it doesn't:
- It needs a new toggle that only makes sense with the player's own setup.
- It does the same job as an existing setting in a slightly different way.
- It can already be built as a plugin with today's permissions.

When unsure, pick the smaller step: extend an existing choice rather than add a setting, and add a setting rather than a new page. This is our own yardstick, not something to quote to players. When replying, never mention "the feedback bar" or these groups. Just answer plainly: "that's coming", "that one works better as a plugin", or "probably not, here's why".
