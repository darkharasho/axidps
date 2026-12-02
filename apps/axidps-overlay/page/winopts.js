// Each window's own display settings (saved.win, set in the Windows tab), checked on restore.
// FIELDS is every option a window can have, with what is kept of it: only what differs from the
// default, of the right type. An option set in ui.js (setWin) but missing here would be dropped at
// the next start (winopts.test.js checks ui.js against it).
const axidpsWinOpts = (() => {
  const COMPACT_PARTS = ["head", "foot", "rows"];
  const FIELDS = {
    rank: v => v === false ? false : undefined, // no rank numbers
    foot: v => v === false ? false : undefined, // no footer
    full: v => v === true ? true : undefined, // blank rows up to the row count
    bar: v => v === false ? false : undefined, // no title bar (Fights)
    clear: v => v === true ? true : undefined, // see-through background (Fights)
    share: v => v === true ? true : undefined, // damage with its % share of the rows counted (tables with Dmg)
    footKeys: v => Array.isArray(v) ? v.filter(x => typeof x === "string").slice(0, 6) : undefined,
    compact: v => {
      if (!v || typeof v !== "object" || Array.isArray(v)) return undefined;
      const c = {};
      for (const p of COMPACT_PARTS) if (typeof v[p] === "boolean") c[p] = v[p];
      return Object.keys(c).length ? c : undefined;
    },
  };

  // saved.win as read from ui.json: known options of the right types only.
  function normalize(v) {
    const out = {};
    if (!v || typeof v !== "object" || Array.isArray(v)) return out;
    for (const [k, o] of Object.entries(v)) {
      if (!o || typeof o !== "object" || Array.isArray(o)) continue;
      const e = {};
      for (const [f, keep] of Object.entries(FIELDS)) {
        const x = keep(o[f]);
        if (x !== undefined) e[f] = x;
      }
      if (Object.keys(e).length) out[k] = e;
    }
    return out;
  }

  return {normalize, FIELDS, COMPACT_PARTS};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsWinOpts;
