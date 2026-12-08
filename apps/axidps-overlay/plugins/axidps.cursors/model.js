// Cursors: the pure parts of its hub page (settings, recent sets, gallery order, labels). Plain
// browser JS; a global in the page, module.exports in Node.
const cursorsModel = (() => {
  const SIZES = [32, 48, 64, 96, 128];
  const DEFAULT_SIZE = 48;
  const MAX_CARDS = 8;
  const MAX_RECENT = 7;

  const byName = (a, b) => String(a.name).localeCompare(String(b.name), undefined, {sensitivity: "base"});

  // The saved settings, cleaned. `choices` (old per-cursor picks) and `imported` pass through.
  function settingsOf(raw) {
    const r = raw && typeof raw === "object" ? raw : {};
    const colours = {};
    if (r.colours && typeof r.colours === "object" && !Array.isArray(r.colours)) {
      for (const [k, v] of Object.entries(r.colours)) if (typeof v === "string") colours[k] = v;
    }
    return {
      set: typeof r.set === "string" ? r.set : null,
      colours,
      size: SIZES.includes(r.size) ? r.size : DEFAULT_SIZE,
      recent: Array.isArray(r.recent) ? r.recent.filter(x => typeof x === "string").slice(0, MAX_RECENT) : [],
      choices: r.choices === undefined ? {} : r.choices,
      imported: r.imported === undefined ? false : r.imported,
    };
  }

  const hasChoices = s => Object.keys((s && s.choices) || {}).length > 0;

  // Old per-cursor picks exist and no set is chosen yet.
  function needsMigration(s) {
    return !s.set && hasChoices(s);
  }

  // Import Custom Cursors by itself once: nothing chosen, never imported, and a setup found.
  function shouldAutoImport(s, state) {
    return !!state && !!state.cc && state.cc.found === true && !s.imported && !s.set && !hasChoices(s);
  }

  function withPick(s, setId) {
    const recent = setId === "game" ? s.recent
      : [setId, ...s.recent.filter(x => x !== setId)].slice(0, MAX_RECENT);
    return Object.assign({}, s, {set: setId, recent});
  }

  function withColour(s, key) {
    return Object.assign({}, s, {colours: Object.assign({}, s.colours, {[s.set]: key})});
  }

  function cardLine(set) {
    if (set.kind === "game") return "The standard cursors";
    let line;
    if (set.pointerOnly) line = "Pointer only";
    else if (set.kind === "folder") line = "Your files · " + set.covers + " of 24";
    else if (set.covers === 24) line = "All 24 cursors";
    else line = set.covers + " of 24 cursors";
    return set.colours > 1 ? line + " · " + set.colours + " colours" : line;
  }

  // The cards to show: with a query, matches; with `all`, everything; else Game's own, the recent
  // sets that still exist and the chosen set (which takes the last place when full), then the
  // rest by name while there's room. So a newly installed pack shows up when there's room for it.
  function gallery(sets, shownRecent, chosen, opts) {
    const o = opts || {};
    const game = sets.find(s => s.id === "game");
    const rest = sets.filter(s => s.id !== "game");
    const q = String(o.query || "").trim().toLowerCase();
    if (q) {
      const hit = rest.filter(s => String(s.name).toLowerCase().includes(q)).sort(byName);
      const g = game && String(game.name).toLowerCase().includes(q) ? [game] : [];
      return [...g, ...hit];
    }
    if (o.all) return [...(game ? [game] : []), ...rest.sort(byName)];
    const byId = new Map(rest.map(s => [s.id, s]));
    const out = game ? [game] : [];
    const seen = new Set();
    for (const id of shownRecent || []) {
      if (byId.has(id) && !seen.has(id) && out.length < MAX_CARDS) { seen.add(id); out.push(byId.get(id)); }
    }
    const c = byId.get(chosen);
    if (c && !seen.has(c.id)) {
      seen.add(c.id);
      if (out.length < MAX_CARDS) out.push(c); else out[out.length - 1] = c;
    }
    for (const s of rest.slice().sort(byName)) {
      if (out.length >= MAX_CARDS) break;
      if (!seen.has(s.id)) { seen.add(s.id); out.push(s); }
    }
    return out;
  }

  // A set renamed from `from` to `to`: the pick, its pointer colour and its place in recent follow.
  function withRename(s, from, to) {
    const colours = Object.assign({}, s.colours);
    if (from in colours) { colours[to] = colours[from]; delete colours[from]; }
    return Object.assign({}, s, {
      set: s.set === from ? to : s.set,
      colours,
      recent: s.recent.map(x => x === from ? to : x),
    });
  }

  // A set's name as typed, or why it can't be one (null when fine).
  function nameProblem(name) {
    const n = String(name || "").trim();
    if (!n) return "Give the set a name";
    if (n.length > 60) return "That name is too long";
    if (/[\\/:*?"<>|]/.test(n) || /[\u0000-\u001f]/.test(n)) return 'A name can\'t have \\ / : * ? " < > |';
    if (n.startsWith(".")) return "A name can't start with a dot";
    return null;
  }

  function colourLine(chosen) {
    if (chosen.id === "game") return "The game's pointer";
    const cs = chosen.colours || [];
    if (cs.length <= 1) return "This set has one pointer";
    const cur = cs.find(c => c.key === chosen.colour) || cs[0];
    return cur.label + " · " + cs.length + " colours in this set";
  }

  function badge(set) {
    return set.covers === 24 ? "All 24" : set.covers + " of 24";
  }

  // What a pack card's menu offers: the host's `actions` it knows ("update", "remove"), in that order.
  function packActs(set) {
    const a = set && set.kind === "pack" && Array.isArray(set.actions) ? set.actions : [];
    return ["update", "remove"].filter(x => a.includes(x));
  }

  // Whether pack `id` is no longer among the sets (it was removed).
  function packGone(sets, id) {
    return Array.isArray(sets) && !sets.some(s => s && s.id === id);
  }

  return {SIZES, DEFAULT_SIZE, MAX_CARDS, MAX_RECENT, settingsOf, needsMigration, shouldAutoImport,
    withPick, withColour, withRename, nameProblem, cardLine, gallery, colourLine, badge, packActs, packGone};
})();
if (typeof window !== "undefined") window.cursorsModel = cursorsModel;
if (typeof module !== "undefined" && module.exports) module.exports = cursorsModel;
