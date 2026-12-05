// Each window's own display settings (saved.win, set in the Windows tab), checked on restore.
// FIELDS is every option a window can have, with what is kept of it: only what differs from the
// default, of the right type. An option set in ui.js (setWin) but missing here would be dropped at
// the next start (winopts.test.js checks ui.js against it).
const axidpsWinOpts = (() => {
  const COMPACT_PARTS = ["head", "foot", "rows"];
  // A fixed height's bounds (the Fights window's Height), px.
  const MIN_H = 60, MAX_H = 1200;
  const FIELDS = {
    rank: v => v === false ? false : undefined, // no rank numbers
    foot: v => v === false ? false : undefined, // no footer
    full: v => v === true ? true : undefined, // blank rows up to the row count
    bar: v => v === false ? false : undefined, // no title bar (Fights)
    clear: v => v === true ? true : undefined, // see-through background (Fights)
    share: v => v === true ? true : undefined, // damage with its % share of the rows counted (tables with Dmg)
    up: v => v === true ? true : undefined, // rows grow up: the window keeps its bottom edge in place
    wvw: v => typeof v === "boolean" ? v : undefined, // Only in WvW (inWvw); false switches off a plugin window's manifest default
    h: v => Number.isFinite(v) ? Math.max(MIN_H, Math.min(MAX_H, Math.round(v))) : undefined, // fixed height, px (Fights)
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

  // A window's saved place (saved.pos[key]): [x, y], its top left; or [x, y, "b"], y its bottom
  // edge, for a window whose rows grow up (up: true), so it grows and shrinks upwards.
  const posOk = p => Array.isArray(p) && (p.length === 2 || (p.length === 3 && p[2] === "b")) &&
    Number.isFinite(p[0]) && Number.isFinite(p[1]);
  // Its top left on screen, `h` px tall (a bottom edge kept on screen: never above the top).
  const topLeft = (p, h) => p[2] === "b" ? [p[0], Math.max(0, p[1] - h)] : [p[0], p[1]];
  // The saved place for a window with its top left at [x, y], `h` px tall: by its bottom edge if up.
  const placeFor = ([x, y], h, up) => up ? [Math.round(x), Math.round(y + h), "b"] : [Math.round(x), Math.round(y)];
  // Does saved place `p` need saving again for `up`? A window growing up with no place yet takes
  // one (its default spot, held by the bottom edge); one growing down needs none.
  const reanchor = (p, up) => posOk(p) ? (p[2] === "b") !== up : up;

  // Is the game feed's map WvW? Its mode "wvw" (map types 9-15 and 19: the borderlands, Eternal Battlegrounds,
  // Edge of the Mists) and Armistice Bastion, the WvW lounge (type 18, map 1315). null when the feed
  // doesn't say (no game feed yet, or an older DLL without the type).
  const ARMISTICE = 1315;
  function inWvw(g) {
    if (!g || typeof g !== "object") return null;
    if (g.map === ARMISTICE || g.type === 18 || g.mode === "wvw") return true;
    if (typeof g.type === "number" || typeof g.mode === "string") return false;
    return null;
  }

  return {inWvw, normalize, FIELDS, COMPACT_PARTS, MIN_H, MAX_H, posOk, topLeft, placeFor, reanchor};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsWinOpts;
