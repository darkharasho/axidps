// Each window's own display settings (saved.win, set in the Windows tab), checked on restore.
// FIELDS is every option a window can have, with what is kept of it: only what differs from the
// default, of the right type. An option set in ui.js (setWin) but missing here would be dropped at
// the next start (winopts.test.js checks ui.js against it).
const axidpsWinOpts = (() => {
  const COMPACT_PARTS = ["head", "foot", "rows"];
  // A fixed height's bounds (the Fights window's Height), px.
  const MIN_H = 60, MAX_H = 1200;
  // Rows a table shows before it scrolls (ui.js MAX_ROWS).
  const MAX_ROWS = 50;
  // A column's id ("name", "rank", "damage", "boon:might|share"), how many a window keeps, and a
  // dragged width's bounds (px at Normal text; custom.js has the same).
  const COL_RE = /^[\w:|.-]{1,40}$/, MAX_COLS = 40, MIN_COL = 16, MAX_COL = 400;
  const FIELDS = {
    rank: v => v === false ? false : undefined, // no rank numbers
    foot: v => v === false ? false : undefined, // no footer
    full: v => v === true ? true : undefined, // blank rows up to the row count
    bar: v => v === false ? false : undefined, // no title bar
    clear: v => v === true ? true : undefined, // see-through background
    share: v => v === true ? true : undefined, // damage with its % share of the rows counted (tables with Dmg)
    up: v => v === true ? true : undefined, // rows grow up: the window keeps its bottom edge in place
    wvw: v => typeof v === "boolean" ? v : undefined, // Only in WvW (inWvw); false switches off a plugin window's manifest default
    counts: v => v === "players" || v === "all" ? v : undefined, // what it counts in WvW (counts.js); absent: as Combat & logs
    rows: v => Number.isFinite(v) ? Math.max(1, Math.min(MAX_ROWS, Math.round(v))) : undefined, // rows before scroll (built-in tables, plugin windows with rows)
    h: v => Number.isFinite(v) ? Math.max(MIN_H, Math.min(MAX_H, Math.round(v))) : undefined, // fixed height, px (Fights, plugin windows)
    footKeys: v => Array.isArray(v) ? v.filter(x => typeof x === "string").slice(0, 6) : undefined,
    // A table's columns as dragged in Arrange: their order ("rank", "name" and the stat columns'
    // ids) and widths (px at Normal text, built-in tables; a custom table keeps its in its spec).
    order: v => {
      if (!Array.isArray(v)) return undefined;
      const o = [...new Set(v.filter(x => typeof x === "string" && COL_RE.test(x)))].slice(0, MAX_COLS);
      return o.length ? o : undefined;
    },
    widths: v => {
      if (!v || typeof v !== "object" || Array.isArray(v)) return undefined;
      const o = {};
      for (const [k, n] of Object.entries(v).slice(0, MAX_COLS))
        if (COL_RE.test(k) && Number.isFinite(n)) o[k] = Math.max(MIN_COL, Math.min(MAX_COL, Math.round(n)));
      return Object.keys(o).length ? o : undefined;
    },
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

  // A table's columns in the order it shows them. stats: its stat columns' ids in their own order;
  // order: the order saved by dragging (winopts order), or none; rank: whether it shows "#".
  // keepStats: the stats keep their own order (a custom window, whose stats the drag reorders in
  // its spec), so only "#" and Name move. Else the stats follow the saved order, and one that's new
  // since (switched on later) goes after the column before it in its own order. "#" and Name go
  // after the column they followed when saved; first when that was nothing or is gone.
  function colOrder(stats, order, rank, keepStats) {
    const fixed = rank ? ["rank", "name"] : ["name"];
    if (!Array.isArray(order) || !order.length) return fixed.concat(stats);
    let out;
    if (keepStats) out = stats.slice();
    else {
      const have = new Set(stats);
      out = [...new Set(order.filter(id => have.has(id)))];
      stats.forEach((id, i) => {
        if (out.includes(id)) return;
        let j = i - 1;
        while (j >= 0 && !out.includes(stats[j])) j--;
        out.splice(j < 0 ? 0 : out.indexOf(stats[j]) + 1, 0, id);
      });
    }
    // "#" and Name, in the order they were saved, each after its saved predecessor.
    const placed = order.filter(id => fixed.includes(id));
    for (const f of fixed) if (!placed.includes(f)) placed.splice(f === "rank" ? 0 : placed.length, 0, f);
    for (const f of placed) {
      const at = order.indexOf(f);
      let prev = null;
      for (let j = at - 1; j >= 0; j--) if (out.includes(order[j])) { prev = order[j]; break; }
      // Not saved (# switched on since): "#" first, Name after "#".
      if (at < 0) prev = f === "name" && out.includes("rank") ? "rank" : null;
      out.splice(prev === null ? 0 : out.indexOf(prev) + 1, 0, f);
    }
    return out;
  }
  // `cols` with `id` moved to index `to` (in the list without it).
  function moveCol(cols, id, to) {
    const out = cols.filter(c => c !== id);
    out.splice(Math.max(0, Math.min(out.length, to)), 0, id);
    return out;
  }
  // The index `id` would move to with the pointer at x: past the middle of a neighbour, it swaps.
  // mids: each column's middle x, in the order shown.
  function colTarget(cols, mids, id, x) {
    const others = cols.map((c, i) => [c, mids[i]]).filter(([c]) => c !== id);
    return others.filter(([, m]) => x > m).length;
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

  // Is the game feed's map a PvP match? Its mode "pvp" (map types 2, 6 and 8), but not the Heart of
  // the Mists lobby (map 350). null when the feed doesn't say.
  const HEART_OF_THE_MISTS = 350;
  function inPvp(g) {
    if (!g || typeof g !== "object") return null;
    if (g.mode === "pvp") return g.map !== HEART_OF_THE_MISTS;
    if (typeof g.mode === "string") return false;
    return null;
  }

  // The game mode a profile can switch in for: "wvw" (as inWvw), "pvp" (a match, as inPvp) or
  // "pve" (everything else, the Heart of the Mists included). null when the feed doesn't say.
  function gameMode(g) {
    const w = inWvw(g), p = inPvp(g);
    if (w === true) return "wvw";
    if (p === true) return "pvp";
    return w !== null || p !== null ? "pve" : null;
  }

  return {inWvw, inPvp, gameMode, normalize, FIELDS, COMPACT_PARTS, MIN_H, MAX_H, posOk, topLeft, placeFor, reanchor,
    colOrder, moveCol, colTarget, MIN_COL, MAX_COL};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsWinOpts;
