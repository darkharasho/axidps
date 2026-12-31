// The hub's pure rules: tab names, size, the window list (ordering, hidden split, joined groups),
// the Show button's reason and the held-back notice, reordering, selection fallback, the hub's fit in the
// atlas and the drawn scroll bars' geometry. No DOM here, so it is testable.
// Plain browser JS; a global in the page, module.exports in Node.
const axidpsHub = (() => {
  const TABS = [["windows", "Windows"], ["plugins", "Plugins"], ["options", "Options"]];
  const TAB_OF = {windows: "windows", tables: "windows", store: "plugins", plugins: "plugins",
    appearance: "options", settings: "options", updates: "options", options: "options"};
  const KINDS = ["builtin", "custom", "plugin"];

  const tabFor = name => Object.prototype.hasOwnProperty.call(TAB_OF, name) ? TAB_OF[name] : "windows";

  const HUB_MIN_H = 360;
  const hubSize = ([sw, sh]) => [Math.max(480, Math.min(1040, sw - 80)), Math.max(HUB_MIN_H, Math.min(680, sh - 80))];
  // The hub packs last in the atlas, so it never pushes another window out: it takes what height is
  // left below where it lands (`room`), down to its smallest; below that a window has to give way.
  const hubFit = ([w, h], room) => [w, Math.max(HUB_MIN_H, Math.min(h, Math.floor(room)))];
  // Where the hub goes on a screen [sw, sh] at size [w, h]: centred, or where it was dragged to
  // (`moved`, this session), kept on screen.
  const hubAt = ([sw, sh], [w, h], moved) => {
    const clamp = (v, max) => Math.max(0, Math.min(Math.round(v), Math.max(0, max)));
    if (!moved) return [clamp((sw - w) / 2, sw - w), clamp((sh - h) / 2, sh - h)];
    return [clamp(moved[0], sw - w), clamp(moved[1], sh - h)];
  };

  // A plugin page popped out (session only): a narrow window over the game, first at the right edge,
  // vertically centred, as tall as its page up to most of the screen. popSize gives [width, max height].
  const POP_W = 400, POP_EDGE = 24;
  const popSize = ([sw, sh]) => [Math.min(POP_W, sw - 16), Math.max(HUB_MIN_H, Math.round(sh * 0.85))];
  const popAt = ([sw, sh], [w, h], moved) => moved ? hubAt([sw, sh], [w, h], moved)
    : hubAt([sw, sh], [w, h], [sw - w - POP_EDGE, (sh - h) / 2]);
  // Where the popped hub goes this report. Until it is dragged it keeps the top it first got on this
  // screen (`anchor`), so a page that grows or shrinks doesn't move its title bar under the cursor.
  const popPlace = (sc, size, moved, anchor) => {
    if (moved) return {at: popAt(sc, size, moved), anchor};
    if (anchor && anchor.sc[0] === sc[0] && anchor.sc[1] === sc[1])
      return {at: hubAt(sc, size, [sc[0] - size[0] - POP_EDGE, anchor.y]), anchor};
    const at = popAt(sc, size, null);
    return {at, anchor: {sc: [sc[0], sc[1]], y: at[1]}};
  };
  // Where a window just opened at rect `r` ({x, y, w, h}) goes so it isn't hidden under another
  // open window (`others`, rects): null when it covers none. Else the nearest spot beside a window
  // (or beside those spots' windows) that is on `screen` ([w, h]) and covers no window; spots that
  // also cover no game UI area (`zones`, rects) first. Null when no spot fits.
  const WIN_GAP = 6;
  const hits = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
  const openSpot = (r, others, zones, [sw, sh]) => {
    if (!others.some(o => hits(r, o))) return null;
    const beside = c => others.filter(o => hits(c, o)).flatMap(o => [
      {x: o.x + o.w + WIN_GAP, y: c.y}, {x: o.x - r.w - WIN_GAP, y: c.y},
      {x: c.x, y: o.y + o.h + WIN_GAP}, {x: c.x, y: o.y - r.h - WIN_GAP}]
      .map(p => ({x: p.x, y: p.y, w: r.w, h: r.h})));
    let cand = beside(r);
    cand = cand.concat(cand.flatMap(beside));
    const best = cand
      .filter(c => c.x >= 0 && c.y >= 0 && c.x + c.w <= sw && c.y + c.h <= sh && !others.some(o => hits(c, o)))
      .map(c => [Math.hypot(c.x - r.x, c.y - r.y) + (zones.some(z => hits(c, z)) ? 1e5 : 0), c])
      .sort((a, b) => a[0] - b[0])[0];
    return best ? [Math.round(best[1].x), Math.round(best[1].y)] : null;
  };

  // Where plugin notices show (saved.noticeAt): under the game's target bar (the default), at the
  // top right (left of the event tracker), above the skill bar, or above the minimap. The notices'
  // top left [x, y] for a stack `size` ([w, h]) on `screen` ([w, h]), clear of the game's UI
  // areas (`zones`, {id, x, y, w, h}) when they are known; kept on the screen.
  const NOTICE_AT = [["top", "Under the target"], ["topRight", "Top right"], ["bottom", "Above the skill bar"],
    ["bottomRight", "Above the minimap"]];
  const NOTICE_GAP = 12;
  function noticeSpot(at, zones, [sw, sh], [w, h]) {
    const z = id => (Array.isArray(zones) ? zones : []).find(v => v && v.id === id && v.w > 0 && v.h > 0);
    const g = NOTICE_GAP, mid = Math.round((sw - w) / 2);
    let x, y;
    if (at === "topRight") {
      const t = z("tracker");
      [x, y] = [(t ? t.x : sw) - w - g, g];
    } else if (at === "bottom") {
      const s = z("skills");
      [x, y] = [s ? Math.round(s.x + (s.w - w) / 2) : mid, (s ? s.y : sh - 180) - h - g];
    } else if (at === "bottomRight") {
      const m = z("minimap");
      [x, y] = [sw - w - g, (m ? m.y : sh) - h - g];
    } else {
      const t = z("target");
      [x, y] = [mid, t ? t.y + t.h + g : 96];
    }
    return [Math.round(Math.max(0, Math.min(x, sw - w))), Math.round(Math.max(0, Math.min(y, sh - h)))];
  }

  // The page a popped hub shows, while it is still listed, on and asking for Pop out; else null.
  const popPage = (pages, fullId) =>
    (Array.isArray(pages) ? pages : []).find(p => p && p.fullId === fullId && p.on && p.popout) || null;

  // Stable sort by kind: builtin, custom, plugin; `wins` order kept within a kind.
  const byKind = list => KINDS.flatMap(k => list.filter(x => x.kind === k));

  const row = (it, joinedTo, depth) => ({id: it.id, name: it.name,
    note: joinedTo ? "Joined to " + joinedTo : it.note, kind: it.kind, open: it.open, joinedTo, depth});

  function windowList(items, groups) {
    const open = byKind(items.filter(x => x.open));
    const hidden = byKind(items.filter(x => !x.open)).map(x => row(x, null, 0));
    const byKey = new Map(open.map(x => [x.key, x]));
    // Per group: its open members in grid order (lowest r, then c); the first is the head.
    const chains = [];
    for (const g of groups || []) {
      const cells = (g.cells || []).filter(c => byKey.has(c.k)).sort((a, b) => a.r - b.r || a.c - b.c);
      if (cells.length > 1) chains.push(cells.map(c => byKey.get(c.k)));
    }
    const follower = new Set(), after = new Map();
    for (const ch of chains) { after.set(ch[0], ch.slice(1)); ch.slice(1).forEach(x => follower.add(x)); }
    const onScreen = [];
    for (const it of open) {
      if (follower.has(it)) continue;
      onScreen.push(row(it, null, 0));
      for (const m of after.get(it) || []) onScreen.push(row(m, it.name, 1));
    }
    return {onScreen, hidden};
  }

  function showBlock({open, openCount, cap, atlasFull}) {
    if (open) return "";
    if (openCount >= cap) return `axidps can show ${cap} windows at once. Hide one first.`;
    if (atlasFull) return "No room for more windows";
    return "";
  }

  // The line under the Hidden list: why windows the player wants open are held back, or "" once
  // nothing is (overCap: how many are over the cap; refused: a Show was just turned down at the cap).
  function notice({overCap, overAtlas, refused, cap}) {
    if (overAtlas) return "No room for more windows; close one first";
    if (overCap > 0 || refused) return `axidps can show ${cap} windows at once. Hide one first.`;
    return "";
  }

  // Another addon stopping one of ours: the hub's notes, one per clash the player hasn't
  // dismissed (ok: the dismissed keys). st is the host's {on, off, can}: the addons stopping ours
  // (the DLL reports one only while the player has our feature on), those the DLL turns off at the
  // next game start, and whether it can. A note whose addon is turning off says so, dismissed or not.
  const CLASHES = [
    [1, "cta", "Commander Tag Accessibility",
      "Commander Tag Accessibility is loaded, so AxiDPS isn't restyling icons. " +
      "Turn one of them off in Nexus to use the other."],
    [2, "outline", "arcdps Player Outline",
      "arcdps Player Outline is loaded, so the AxiDPS outline and markers are off. " +
      "Remove one of them to use the other."],
  ];
  function clashNotes(st, ok) {
    const s = typeof st === "number" ? {on: st} : (st || {});
    const on = Number(s.on) >>> 0, off = Number(s.off) >>> 0, can = s.can === true;
    const done = Array.isArray(ok) ? ok : [];
    return CLASHES.filter(([bit, key]) => (on & bit) && ((off & bit) || !done.includes(key)))
      .map(([bit, key, name, text]) => (off & bit)
        ? {key, bit, name, off: true, can, text: `${name} turns off at the next game start, so the AxiDPS one works.`}
        : {key, bit, name, off: false, can, text});
  }
  // The bits to ask the DLL to turn off once the player flips `bit` (st as above).
  function clashOffAsk(st, bit) {
    const off = Number(st && st.off) >>> 0;
    return (off ^ bit) & CLASHES.reduce((a, [b]) => a | b, 0);
  }

  // A merged window's head: its cell in the lowest row, then the lowest column.
  const groupHead = cells => (cells || []).slice().sort((a, b) => a.r - b.r || a.c - b.c)[0] || null;

  // Drawn scroll bars (the overlay's engine paints none). view/content: the area's and its
  // content's heights; top: scrollTop; track: the bar's length. The thumb is in proportion, at
  // least `min` px; null when everything fits.
  function scrollThumb({view, content, top, track, min = 40}) {
    if (!(content > view + 0.5) || !(track > 0)) return null;
    const size = Math.round(Math.min(track, Math.max(min, track * view / content)));
    const room = track - size, max = content - view;
    return {size, pos: Math.round(room * Math.max(0, Math.min(1, top / max)))};
  }
  // The scrollTop for a thumb of `size` dragged to `pos` px down the track.
  function scrollForThumb({view, content, track, size, pos}) {
    const room = track - size, max = Math.max(0, content - view);
    return room > 0 ? Math.round(Math.max(0, Math.min(max, pos / room * max))) : 0;
  }
  // A press on the track at `at` px, outside the thumb: one page (less 40px of overlap) toward it.
  function pageScroll({view, content, top, at, thumb}) {
    const max = Math.max(0, content - view), step = Math.max(1, view - 40);
    if (at < thumb.pos) return Math.max(0, top - step);
    if (at >= thumb.pos + thumb.size) return Math.min(max, top + step);
    return top;
  }

  function moveItem(arr, from, to) {
    const out = arr.slice();
    if (!(from >= 0 && from < out.length && to >= 0 && to < out.length)) return out;
    out.splice(to, 0, out.splice(from, 1)[0]);
    return out;
  }

  // A search box's match: every word of the query appears in one of the texts (any case).
  function textMatch(query, texts) {
    const words = String(query || "").toLowerCase().split(/\s+/).filter(Boolean);
    const hay = texts.map(t => String(t || "").toLowerCase());
    return words.every(w => hay.some(h => h.includes(w)));
  }

  // Where a dragged row lands in its list: `mids` are the rows' midpoints where they sat before
  // the drag, `from` the dragged row's index, `y` its centre now. It takes the place of every
  // other row whose midpoint it has passed.
  function dropSlot(mids, from, y) {
    let n = 0;
    mids.forEach((m, i) => { if (i !== from && m < y) n++; });
    return n;
  }

  const selected = (id, rows) =>
    rows.onScreen.concat(rows.hidden).some(r => r.id === id) ? id : "meter";

  // One plugin list: the Store's cards (already filtered by the query) merged with the installed
  // plugins. Store rows come first, in store order, taking toggle/reason/reload from the installed
  // plugin with the same id; installed plugins with no store card follow, in `installed` order, as
  // local (or bundled) rows, filtered here by name and author. counts ignore `filter`.
  // Each row also carries what the plugin page and the row's thumbnail need: icon (a glyph name),
  // thumbnail (its media key or null), media, tags, repo, `can` (what it can do, without the
  // network line), network (hosts) and have (the installed version, store rows).
  const NO_MEDIA = {thumbnail: null, screenshots: [], cursors: [], readme: null, readmeImages: {}};
  // `tag` narrows the rows to plugins carrying that tag (any case); `tags` lists every tag with its
  // count over all rows, and `tag` comes back as applied, in its listed spelling ("" when none).
  function pluginRows(storeCards, installed, filter, query, storeReady, tag) {
    const q = String(query || "").trim().toLowerCase();
    const have = new Map((installed || []).map(i => [i.id, i]));
    const inStore = new Set((storeCards || []).map(c => c.id));
    const base = {toggle: null, reason: "", reload: false};
    const fromStore = (storeCards || []).map(c => {
      const i = have.get(c.id), k = i ? i.card : null;
      return Object.assign({id: c.id, title: c.title, author: c.author, local: false, description: c.description,
        version: c.version, trust: c.trust, uses: c.uses, store: c.action,
        remove: c.action === "update" || c.action === "installed" || c.action === "revoked",
        // Installed: on this computer, or installed from the store, whether or not it can be turned on.
        installed: !!i || c.action === "update" || c.action === "installed" || c.action === "revoked",
        note: c.note, bad: c.bad, busy: c.busy, unchecked: c.trust === "unverified",
        icon: c.icon || "plug", media: c.media || NO_MEDIA, thumbnail: (c.media && c.media.thumbnail) || null,
        tags: c.tags || [], repo: c.repo || "", can: c.can || c.uses, network: c.network || [], have: c.have || "",
        hidden: c.hidden === true, preview: c.preview === true,
        popularity: c.popularity > 0 ? Math.floor(c.popularity) : 0, listed: typeof c.listed === "string" ? c.listed : "",
        // The Marketplace's: its sections, No code, its theme files and the trust label.
        sections: Array.isArray(c.sections) && c.sections.length ? c.sections : ["plugins"], noCode: c.noCode === true,
        themes: Array.isArray(c.themes) ? c.themes : [], trustLabel: c.trustLabel || null, contents: c.contents || null}, base,
      k ? {toggle: k.action, reason: k.reason, reload: k.reload} : {}, {dev: !!k && k.label === "DEV"});
    });
    const locals = (installed || []).filter(i => !inStore.has(i.id)).map(i => {
      const k = i.card, author = i.bundled ? "axidps" : k.author;
      const uses = (k.lines || []).map(text => ({text, deep: false}));
      return Object.assign({id: i.id, title: k.title, author, local: !i.bundled && storeReady !== false, description: "",
        version: k.version, trust: "", uses, store: null,
        remove: false, note: "", bad: false, busy: false, unchecked: false, installed: true,
        icon: "plug", media: NO_MEDIA, thumbnail: null, tags: [], repo: "", can: uses, network: [], have: k.version || "",
        popularity: 0, listed: "", sections: ["plugins"], noCode: false, themes: [], trustLabel: null, contents: null}, base,
      {toggle: k.action, reason: k.reason, reload: k.reload, dev: k.label === "DEV"});
    }).filter(r => !q || [r.title, r.author].some(v => String(v || "").toLowerCase().includes(q)));
    const all = fromStore.concat(locals);
    const counts = {all: all.length, installed: all.filter(r => r.installed).length,
      updates: all.filter(r => r.store === "update").length, dev: all.filter(r => r.dev).length};
    // Every tag on a listed plugin, with how many carry it (any case, first spelling kept), by name.
    const byTag = new Map();
    for (const r of all) for (const t of new Set((r.tags || []).map(String))) {
      const k = t.toLowerCase(), e = byTag.get(k);
      if (e) e.n++; else byTag.set(k, {tag: t, n: 1});
    }
    const tags = [...byTag.values()].sort((a, b) => a.tag.localeCompare(b.tag));
    // The tag filter applies on top of the status filter (a search can leave it with no rows).
    const tk = String(tag || "").trim().toLowerCase();
    const rows = (filter === "installed" ? all.filter(r => r.installed)
      : filter === "updates" ? all.filter(r => r.store === "update") : all)
      .filter(r => !tk || (r.tags || []).some(t => String(t).toLowerCase() === tk));
    return {rows, counts, tags, tag: tk ? (byTag.has(tk) ? byTag.get(tk).tag : String(tag).trim()) : ""};
  }

  // Marketplace order: by "newest" (listed, latest first, unlisted last) or else popularity (most first);
  // ties by title, then id. Returns a new array; local rows (store === null) follow, in their order.
  function sortRows(rows, by) {
    const list = Array.isArray(rows) ? rows : [];
    const key = by === "newest" ? r => String(r.listed || "") : r => Number(r.popularity) || 0;
    const byTitle = (a, b) => String(a.title || "").localeCompare(String(b.title || "")) || String(a.id || "").localeCompare(String(b.id || ""));
    const cmp = (a, b) => {
      const x = key(a), y = key(b);
      if (x !== y) return by === "newest" ? (x === "" ? 1 : y === "" ? -1 : x < y ? 1 : -1) : y - x;
      return byTitle(a, b);
    };
    return list.filter(r => r.store !== null).sort(cmp).concat(list.filter(r => r.store === null));
  }

  // One Marketplace visit for the hero: coming into the store from elsewhere (or opening the hub
  // onto it) starts one; a plugin's page reached from the store, and Back from it, stay in it.
  // st: {seen, in}; returns the next state and whether the hero kind flips (not on the first visit).
  function heroStep(st, page, opened) {
    const s = st || {};
    const inStore = page === "store" || /^store:/.test(page || "");
    const into = opened ? false : !!s.in;
    if (inStore) return {seen: true, in: true, flip: !into && !!s.seen};
    return {seen: !!s.seen, in: /^plugin:/.test(page || "") ? into : false, flip: false};
  }

  // The Marketplace hero: kind "newest" or "popular". A row you don't have and that isn't busy,
  // with a listing date (newest) or some installs (popular); reviewed ones first. null if none.
  function heroPick(rows, kind) {
    const newest = kind === "newest";
    const ok = (Array.isArray(rows) ? rows : []).filter(r => !r.installed && !r.busy
      && (newest ? !!r.listed : r.popularity > 0));
    const best = list => list.slice().sort((a, b) => {
      const x = newest ? a.listed : a.popularity, y = newest ? b.listed : b.popularity;
      return x === y ? String(a.title || "").localeCompare(String(b.title || "")) || String(a.id || "").localeCompare(String(b.id || "")) : x < y ? 1 : -1;
    })[0] || null;
    return best(ok.filter(r => r.trust === "verified" || r.trust === "approved")) || best(ok);
  }

  // The Options tab's left list: the built-in pages, then one per plugin hub page (hubPages) under
  // "Plugins". sel: the chosen id if it is still listed, else Look.
  // (Options > Windows is on the Windows page now; Notifications holds the plugins' notice switches.)
  const OPTION_PAGES = [["look", "Look"], ["profiles", "Profiles"], ["counted", "Counting and logs"],
    ["hotkeys", "Hotkeys"], ["notifications", "Notifications"], ["gw2api", "GW2 API keys"], ["addons", "arcdps & Nexus"], ["updates", "Updates"],
    ["theme", "Theme editor"]];
  function optionNav(pages, sel) {
    const items = OPTION_PAGES.map(([id, label]) => ({id, label}))
      .concat((Array.isArray(pages) ? pages : []).map(p => ({id: "p:" + p.fullId, label: p.title, group: "Plugins",
        icon: p.icon, on: !!p.on})));
    return {items, sel: items.some(i => i.id === sel) ? sel : "look"};
  }

  // The Hotkeys page: axidps's own keys, then each running plugin's hotkeys under its name.
  // b: pluginHost.bindings() (its own: true rows are axidps's); waiting: the hotkey the hub waits
  // for a key for; can: the DLL in the game watches for plugin hotkeys; ownCan: it takes axidps's
  // keys from the hub (false before it says, or an older one: they stay Alt+Shift+M, H and L).
  // keep: the row has no Clear (the hub's key: it can move, but never to none).
  const OWN_KEYS = [["axidps:hub", "Shift+Alt+M", "Open or close the hub"], ["axidps:hide", "Shift+Alt+H", "Hide or show the overlay"],
    ["axidps:edit", "Shift+Alt+L", "Arrange windows"]];
  // A key that has a default and isn't on it (and isn't waiting for a new one) can go back to it.
  const canReset = (r, waiting) => typeof r.def === "string" && !!r.def && r.key !== r.def && r.fullId !== waiting;
  function hotkeyRows(b, waiting, can, ownCan) {
    const all = Array.isArray(b && b.rows) ? b.rows : [];
    const rows = all.filter(r => !r.own);
    const mine = ownCan ? all.filter(r => r.own) : [];
    const groups = [{name: "AxiDPS", rows: mine.length
      ? mine.map(r => ({fullId: r.fullId, name: r.name, key: r.key, waiting: r.fullId === waiting, fixed: false,
        keep: r.fullId === "axidps:hub", def: r.def || "", reset: canReset(r, waiting)}))
      : OWN_KEYS.map(([fullId, key, name]) => ({fullId, name, key, fixed: true}))}];
    for (const r of rows) {
      let g = groups.find(x => x.plugin === r.plugin);
      if (!g) groups.push(g = {name: r.pluginName, plugin: r.plugin, rows: []});
      g.rows.push({fullId: r.fullId, name: r.name, key: r.key, waiting: r.fullId === waiting, fixed: false,
        def: r.def || "", reset: canReset(r, waiting)});
    }
    const msg = !rows.length ? "None of your plugins has hotkeys."
      : can ? "" : "The AxiDPS in the game is an older one that can't watch for plugin hotkeys. Restart the game to use them.";
    return {groups, msg};
  }
  // A key name as the hub shows it: Alt before Shift, as in Alt+Shift+M ("Shift+Alt+M" inside).
  function keyLabel(k) {
    return typeof k === "string" ? k.replace(/Shift\+Alt\+/, "Alt+Shift+") : "";
  }
  // The hub's line about its own key (k: the hub key's name).
  function hubKeyNote(k) {
    return keyLabel(k) || "Alt+Shift+M";
  }

  // The arcdps page: the host's state (axidps.addons: {can, dir, arcdps: {on, want} | null,
  // plugins: [{file, on, want}], error}, null until it answers) as rows. on: this session; want:
  // from the next game start. A plugin whose arcdps is switched off doesn't load either.
  // An arcdps plugin's plain name from its file: a known one's, else its words without the
  // arcdps_/d3d9_ prefix, sentence case (arcdps_healing_stats.dll -> Healing stats).
  const ADDON_NAMES = {healing_stats: "Healing stats", sct: "Scrolling combat text", mechanics: "Mechanics",
    boon_table: "Boon table", unofficial_extras: "Unofficial extras", player_outline: "Player outline",
    killproof_me: "Killproof.me", buildpad: "Buildpad", squad_ready: "Squad ready", food_reminder: "Food reminder",
    clears: "Clears", commanders_toolkit: "Commander's toolkit"};
  function addonName(file) {
    const base = String(file).replace(/\.dll$/i, "");
    const core = base.replace(/^(d3d9_|d3d11_|dxgi_)?(arcdps_)?/i, "").toLowerCase();
    if (!core) return base;
    if (ADDON_NAMES[core]) return ADDON_NAMES[core];
    const words = core.replace(/_+/g, " ").trim();
    return words.charAt(0).toUpperCase() + words.slice(1);
  }
  function addonRows(st) {
    if (!st || typeof st !== "object") return {msg: "Looking in the game folder…", rows: []};
    if (!st.dir) return {msg: "AxiDPS doesn't know which folder the game is in.", rows: []};
    const arc = st.arcdps && typeof st.arcdps === "object" ? st.arcdps : null;
    const nx = st.nexus && typeof st.nexus === "object" ? st.nexus : null;
    const plugins = Array.isArray(st.plugins) ? st.plugins.filter(p => p && typeof p.file === "string") : [];
    if (!arc && !nx && !plugins.length) return {msg: "There is no arcdps, Nexus or arcdps plugin in the game folder.", rows: []};
    const can = st.can === true;
    const next = (on, want) => want === on ? "" : want ? "On from the next game start." : "Off from the next game start.";
    const arcOff = !!arc && arc.want === false;
    const nexusOff = !!nx && nx.want === false && nx.arcdps === true;
    const rows = [];
    if (nx) rows.push({file: "nexus", label: "Nexus", want: nx.want !== false, can,
      note: next(nx.on !== false, nx.want !== false) || (nx.arcdps === true ? "Its addons, arcdps among them, load with it." : "Its addons load with it.")});
    if (arc) rows.push({file: "arcdps", label: "arcdps", want: arc.want !== false, can,
      note: next(arc.on !== false, arc.want !== false) || "Its plugins load with it."});
    for (const p of plugins) rows.push({file: p.file, label: addonName(p.file), fileName: p.file, want: p.want !== false, can,
      note: next(p.on !== false, p.want !== false) || (p.want === false ? ""
        : arcOff ? "Doesn't load while arcdps is off." : nexusOff ? "Doesn't load while Nexus is off." : "")});
    const msg = typeof st.error === "string" && st.error ? st.error
      : can ? "" : "The AxiDPS in the game is an older one that can't switch these. Restart the game to use them.";
    return {msg, rows};
  }

  // The GW2 API keys page from the host's state (null before it answers): one row per saved key
  // (never the key itself, only its first and last four characters), which one plugins get and why,
  // and the host's last error. The host picks the key: the account being played's, else the first.
  function gw2Keys(st) {
    if (!st || typeof st !== "object") return {loading: true, rows: [], note: "", msg: ""};
    const str = v => typeof v === "string" ? v : "";
    const rows = (Array.isArray(st.keys) ? st.keys : [])
      .filter(k => k && typeof k === "object" && Number.isInteger(k.id))
      .map(k => {
        const perms = Array.isArray(k.permissions) ? k.permissions.filter(p => typeof p === "string") : [];
        return {id: k.id, name: str(k.name), account: str(k.account), used: k.used === true,
          detail: [str(k.account), str(k.masked)].filter(Boolean).join(" · "), reads: perms.join(", ") || "nothing"};
      });
    const used = rows.find(r => r.used), me = str(st.account);
    const note = !rows.length ? "No keys yet. Plugins that use the GW2 API can't read your account."
      : rows.length === 1 ? "Plugins use this key, whichever account you play."
      : used && me && used.account.toLowerCase() === me.toLowerCase() ? `Plugins use the key for ${me}, the account you're playing.`
      : me ? `None of these keys is for ${me}, the account you're playing, so plugins use the first key.`
      : "Plugins use the first key until AxiDPS sees which account you play.";
    return {loading: false, rows, note, msg: str(st.error)};
  }
  // The host ask for adding a key (the clipboard's, named `name`), renaming key `id` or removing it.
  function gw2Ask(what, id, name) {
    const n = String(name == null ? "" : name).trim();
    if (what === "add") return {gw2api: {add: {name: n}}};
    if (!Number.isInteger(id)) return null;
    if (what === "rename") return {gw2api: {rename: {id, name: n}}};
    if (what === "remove") return {gw2api: {remove: {id}}};
    return null;
  }

  // ---- the sidebar hub (the redesign): pages, sidebar, history, settings search -----------------
  //
  // Page ids: a top or General page id ("windows", "hotkeys", ...), "win:<window id>",
  // "plugin:<plugin id>" (an installed plugin's page), "store:<plugin id>" (its store page) and
  // "theme:<My theme id>" (the theme editor, under Appearance).
  const TOP_PAGES = [["windows", "Windows"], ["appearance", "Appearance"], ["profiles", "Profiles"], ["store", "Marketplace"]];
  const GENERAL_PAGES = [["hotkeys", "Hotkeys"], ["combat", "Combat & logs"], ["notifications", "Notifications"],
    ["accounts", "Accounts"], ["addons", "Other addons"], ["updates", "Software update"]];
  const PAGE_TITLE = Object.fromEntries(TOP_PAGES.concat(GENERAL_PAGES));
  const own = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  // The theme editor's title: where it is, then the theme's name.
  const themePageTitle = label => `${PAGE_TITLE.appearance} › ${label}`;

  // A page id split into its kind and, for a window or plugin page, the id after the colon.
  function pageKind(page) {
    const s = String(page || "");
    const m = /^(win|plugin|store|theme):(.+)$/.exec(s);
    if (m) return {kind: m[1], id: m[2]};
    return own(PAGE_TITLE, s) ? {kind: "page", id: s} : {kind: "none", id: ""};
  }
  // The page the hub opens on next time, from the one it was on: a sidebar page as it is; a window's
  // page its Windows, a plugin's or store page the store (those may not be there yet at the start).
  function homePage(page) {
    const k = pageKind(page);
    return k.kind === "page" ? k.id : k.kind === "win" || k.kind === "none" ? "windows" : k.kind === "theme" ? "appearance" : "store";
  }
  // The sidebar item a page lights up: a window's page is under Windows, a store page under the store.
  function sidebarFor(page) {
    const k = pageKind(page);
    return k.kind === "win" ? "windows" : k.kind === "store" ? "store" : k.kind === "theme" ? "appearance"
      : k.kind === "none" ? "" : String(page);
  }
  // What the hub shows for `page` now (ctx: {windows, plugins, store, themes}, the listed window ids,
  // installed plugin ids, store plugin ids and My themes' ids; a theme that went away goes to Appearance). A window that went away falls back to Windows; a plugin that was
  // removed to its store page if the store still lists it, else the store; anything unknown to Windows.
  // ctx.packs: the installed packs ({id: "cursors" | "themes"}, plugin-host packOf): a pack has no
  // page of its own, so its page is where it's used (packTarget).
  function pageFallback(page, ctx) {
    const c = ctx || {}, has = (list, id) => Array.isArray(list) && list.includes(id);
    const k = pageKind(page);
    if (k.kind === "page") return k.id;
    if (k.kind === "win") return has(c.windows, k.id) ? page : "windows";
    if (k.kind === "plugin" && packTarget(page, c.packs) !== page) return packTarget(page, c.packs);
    if (k.kind === "plugin") return has(c.plugins, k.id) ? page : has(c.store, k.id) ? "store:" + k.id : "store";
    if (k.kind === "store") return has(c.store, k.id) || has(c.plugins, k.id) ? page : "store";
    if (k.kind === "theme") return has(c.themes, k.id) ? page : "appearance";
    return "windows";
  }
  // A pack (an installed plugin that only brings cursors or themes) has no page or sidebar entry of
  // its own: its page is where what it brings is picked, the Cursors page or Appearance. packs: {id:
  // "cursors" | "themes"}. Any other page comes back as it is.
  const PACK_PAGE = {cursors: "plugin:axidps.cursors", themes: "appearance"};
  function packTarget(page, packs) {
    const k = pageKind(page);
    if (k.kind !== "plugin" || !packs || typeof packs !== "object" || !own(packs, k.id)) return page;
    return own(PACK_PAGE, packs[k.id]) ? PACK_PAGE[packs[k.id]] : page;
  }
  // An old tab or Options page name (plugins and the demo still ask for those) as a page id.
  const OLD_PAGE = {windows: "windows", tables: "windows", store: "store", plugins: "store", appearance: "appearance",
    look: "appearance", settings: "appearance", options: "appearance", updates: "updates", profiles: "profiles",
    counted: "combat", hotkeys: "hotkeys", gw2api: "accounts", addons: "addons"};
  const pageFor = name => {
    const s = String(name || "");
    if (pageKind(s).kind !== "none") return s;
    return own(OLD_PAGE, s) ? OLD_PAGE[s] : "windows";
  };

  // A plugin's line under its name in the sidebar: its manifest summary, else the first clause of its
  // store description; at most SUMMARY_MAX characters, cut at a word with "…".
  const SUMMARY_MAX = 40;
  function pluginSummary(summary, description) {
    const clip = t => {
      if (t.length <= SUMMARY_MAX) return t;
      const cut = t.slice(0, SUMMARY_MAX - 1), sp = cut.lastIndexOf(" ");
      return (sp > SUMMARY_MAX / 2 ? cut.slice(0, sp) : cut).replace(/[\s,;:.-]+$/, "") + "…";
    };
    const s = typeof summary === "string" ? summary.replace(/\s+/g, " ").trim() : "";
    if (s) return clip(s);
    const d = typeof description === "string" ? description.replace(/\s+/g, " ").trim() : "";
    const first = d.split(/(?:[.;:!?(]|\s[-–—]\s)/)[0].trim();
    return clip(first);
  }

  // The sidebar's tiles, as the design mockup draws them: a Lucide icon (icons-lucide.js) on a colour.
  const PAGE_TILE = {windows: ["layout-dashboard", "#3d6fd9"], appearance: ["palette", "#9b59d0"],
    profiles: ["user-round", "#5b6b84"], store: ["shopping-bag", "#1f8fe0"], hotkeys: ["keyboard", "#5b6b84"],
    combat: ["swords", "#c0392b"], notifications: ["bell", "#d9534f"], accounts: ["key-round", "#c98a12"],
    addons: ["puzzle", "#4a8a5a"], updates: ["refresh-cw", "#5b6b84"]};
  // A plugin's glyph (plugin-host's ICONS) as the Lucide icon the hub draws for it.
  const GLYPH_LUCIDE = {chart: "bar-chart-3", users: "users", shield: "shield-check", swords: "swords",
    activity: "activity", "maximize-2": "maximize-2", "trash-2": "trash-2", x: "x", grid: "layout-grid",
    layers: "layers", sliders: "sliders-horizontal", plug: "plug", download: "download", columns: "columns-3",
    plus: "plus", history: "history", list: "list", alert: "alert-triangle", search: "search",
    bag: "shopping-bag", keyboard: "keyboard", bell: "bell", key: "key-round"};
  // The plugins that come with axidps keep the mockup's own icon and colour.
  const BUNDLED_TILE = {"axidps.perf": ["gauge", "#c98a12"], "axidps.cursors": ["mouse-pointer-2", "#1a92a8"],
    "axidps.outline": ["scan-face", "#c04a8f"]};
  // Other plugins: their accent ("#rrggbb") if they give one, else one of these picked by their id, so
  // a plugin keeps its colour. A plugin that is off is grey.
  const TILE_COLOURS = ["#3d7bf5", "#8957e5", "#2ea043", "#d1453b", "#c98a12", "#1a92a8", "#c04a8f", "#c8652a", "#5865f2"];
  const TILE_OFF = "#3a414d";
  const defaultHas = n => typeof axidpsLucide !== "undefined" && axidpsLucide.has(n);
  // pick: the icon the plugin chose (its manifest's `icon`, a Lucide name), first if the page has
  // it; icon: its window's glyph or its store listing's icon (a glyph name, or a Lucide name).
  // has(name): whether the page can draw Lucide icon `name` (icons-lucide.js).
  function pluginTile({id, icon, pick, accent, on} = {}, has = defaultHas) {
    const own = BUNDLED_TILE[id];
    const known = n => typeof n !== "string" || !n ? ""
      : Object.prototype.hasOwnProperty.call(GLYPH_LUCIDE, n) ? GLYPH_LUCIDE[n]
      : typeof has === "function" && has(n) ? n : "";
    const lucide = known(pick) || (own ? own[0] : "") || known(icon) || "plug";
    let colour = typeof accent === "string" && /^#[0-9a-fA-F]{6}$/.test(accent) ? accent.toLowerCase() : own ? own[1] : "";
    if (!colour) {
      let h = 0;
      for (const ch of String(id)) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
      colour = TILE_COLOURS[h % TILE_COLOURS.length];
    }
    return {icon: lucide, colour: on === false ? TILE_OFF : colour};
  }
  const pageTile = id => ({icon: PAGE_TILE[id][0], colour: PAGE_TILE[id][1]});

  // The sidebar: the top pages (the store with its update count), the installed plugins (on ones
  // first, each with its summary line and Off when off) and the General pages (Other addons with a dot
  // while a clash needs the player). plugins: [{id, title, summary, description, icon, on, dev}].
  // packs ({id: kind}, see packTarget) aren't listed: they live on the page they bring things to.
  function sidebar({plugins, updates, clash, packs} = {}) {
    const top = TOP_PAGES.map(([id, label]) => ({id, label, icon: id, tile: pageTile(id),
      badge: id === "store" && updates > 0 ? Number(updates) : 0}));
    const isPack = id => !!packs && typeof packs === "object" && own(packs, String(id));
    const list = (Array.isArray(plugins) ? plugins : []).filter(p => p && p.id != null && !isPack(p.id));
    const mine = list.filter(p => p.on).concat(list.filter(p => !p.on)).map(p => ({id: "plugin:" + p.id,
      label: String(p.title || p.id), sub: pluginSummary(p.summary, p.description), icon: p.icon || "plug",
      tile: pluginTile({id: p.id, icon: p.icon, pick: p.pick, accent: p.accent, on: !!p.on}), off: !p.on, dev: !!p.dev}));
    const general = GENERAL_PAGES.map(([id, label]) => ({id, label, icon: id, tile: pageTile(id), dot: id === "addons" && !!clash}));
    return [{title: "", items: top}].concat(mine.length ? [{title: "Plugins", items: mine}] : [], [{title: "General", items: general}]);
  }

  // Back and forward, as in a browser: going somewhere new drops what was ahead. h: {back, page, fwd}.
  // navBack/navForward skip pages `ok` turns down (a window or plugin that has gone since).
  const NAV_MAX = 50;
  const navStart = page => ({back: [], page: page || "windows", fwd: []});
  function navGo(h, page) {
    if (!page || page === h.page) return h;
    return {back: h.back.concat(h.page).slice(-NAV_MAX), page, fwd: []};
  }
  function navStep(h, from, to, ok) {
    const src = h[from].slice(), dst = h[to].concat(h.page);
    while (src.length) {
      const p = src.pop();
      if (!ok || ok(p)) return from === "back" ? {back: src, page: p, fwd: dst} : {back: dst, page: p, fwd: src};
    }
    return from === "back" ? {back: [], page: h.page, fwd: h.fwd} : {back: h.back, page: h.page, fwd: []};
  }
  const navBack = (h, ok) => navStep(h, "back", "fwd", ok);
  const navForward = (h, ok) => navStep(h, "fwd", "back", ok);

  // ---- settings search: every setting the hub has, by name, where it is and other words for it.
  // anchor: the row the page scrolls to and lights up. Plugins' and windows' entries come from
  // searchEntries, as they change.
  // Built-in plugins' pages that SETTINGS points at, by title.
  const BUILTIN_PLUGIN_TITLE = {"plugin:axidps.cursors": "Cursors"};
  const SETTINGS = [
    ["Theme", "appearance", "theme", "midnight glass terminal ember verdant frost contrast obsidian break colour color"],
    ["Get more themes", "appearance", "more-themes", "marketplace store theme packs download new"],
    ["My themes", "appearance", "my-themes", "make create new edit custom own theme editor colours"],
    ["Import theme", "appearance", "import-theme", "paste code file open share"],
    ["Make an editable copy", "appearance", "theme", "copy duplicate change edit customise customize built-in theme"],
    // The Cursors page's Get more cursors opens the Marketplace's Cursors section; search goes there
    // straight away (sec: the section it opens on, saved.storeSection), the Cursors page or not.
    ["Get more cursors", "store", "", "marketplace store cursor packs mouse pointer download new", "cursors"],
    ["Marketplace", "store", "", "marketplace store plugins themes cursors packs install get download add new"],
    // The Cursors plugin's page (built in): its settings live in its own frame, so no row to light.
    ["Cursor set", "plugin:axidps.cursors", "", "cursor set pack mouse pointer theme change"],
    ["Pointer colour", "plugin:axidps.cursors", "", "cursor mouse pointer color colour white gold"],
    ["Cursor size", "plugin:axidps.cursors", "", "cursor mouse pointer size bigger smaller large small px"],
    ["Sort the Marketplace", "store", "store-sort", "sort order popular popularity most used newest new recent"],
    ["Transparency", "appearance", "opacity", "see-through opacity alpha"],
    ["Blur behind", "appearance", "blur", "background soften"],
    ["Corners", "appearance", "corners", "round radius square"],
    ["Row bars", "appearance", "row-bars", "bar line fill whole row class colour color thick thin meter rows"],
    ["Text size", "appearance", "text-size", "font scale bigger smaller"],
    ["Compact", "appearance", "compact", "dense tight padding windows"],
    ["Show window names", "appearance", "names", "title bar"],
    ["Name size", "appearance", "name-size", "title font"],
    ["Name alignment", "appearance", "name-align", "title centre center left right"],
    ["Column headers", "appearance", "head-align", "header alignment align centre center left right table"],
    ["Fight state", "appearance", "fight-state", "combat light timer footer"],
    ["Clear trails around your character", "appearance", "trail-clear", "markers paths plugins cover character world fade"],
    ["Players per table", "windows", "players", "rows how many scroll"],
    ["Gap between snapped windows", "windows", "snap-gap", "snap spacing"],
    ["Join windows that touch", "windows", "join", "merge group"],
    ["Drag windows by their title bar", "windows", "drag-title", "move"],
    ["Hide with the world map", "windows", "worldmap", "map"],
    ["Click through windows", "windows", "click-through", "clickthrough pass mouse hold alt ctrl shift modifier lock"],
    ["Where Details opens", "windows", "details-place", "player breakdown beside"],
    ["Where notices show", "windows", "notice-place", "notifications plugin toast position place corner top bottom minimap skill bar"],
    ["Drag Details by its title bar", "windows", "details-drag", "player breakdown move"],
    ["Welcome tour", "updates", "tour", "intro show again"],
    ["Discord", "updates", "discord", "community help chat server join invite support"],
    ["New window", "windows", "new-window", "custom create add copy"],
    ["Arrange windows", "windows", "arrange", "move edit layout"],
    ["Profiles", "profiles", "profiles", "layout character switch"],
    ["Switch profile by game mode", "profiles", "profiles", "wvw pvp pve mode map profile layout automatic spvp match hide"],
    ["WvW siege, gates and walls", "combat", "wvw_gadgets", "count gadgets"],
    ["WvW guards and NPCs", "combat", "wvw_npcs", "count npc golems"],
    ["Share healing and condi damage", "combat", "relay", "squad heals condition arcdps healing stats addon"],
    ["Log folder", "combat", "logdir", "logs elite insights evtc uploader open choose paste where axibridge"],
    ["Save WvW logs", "combat", "log_wvw", "logs zevtc record off wvw mode"],
    ["Save PvE logs", "combat", "log_pve", "logs zevtc record off pve boss raid strike fractal mode"],
    ["Save PvP logs", "combat", "log_pvp", "logs zevtc record off pvp spvp match mode"],
    ["Folder per game mode", "combat", "log_mode_folders", "logs folders separate sort organize wvw pve pvp subfolder"],
    ["Keep a fight going", "combat", "regroup", "regroup wait split log end pause squad leaves combat"],
    ["Enemies for a log", "combat", "min-enemies", "minimum fewest enemy players wvw skirmish small fight save zevtc arcdps"],
    ["End when enemies stop", "combat", "enemy-gap", "split log end fight wvw enemy players squad still in combat arcdps"],
    ["Clear this fight", "combat", "clear-fight", "reset blank"],
    ["Restart the session", "combat", "clear-session", "reset clear whole session"],
    ["Hotkeys", "hotkeys", "", "keys keybind shortcut"],
    ["Plugin notices", "notifications", "notices", "toast message"],
    ["Plugin sounds", "notifications", "sounds", "audio"],
    ["Volume", "notifications", "volume", "sound loud audio"],
    ["GW2 API keys", "accounts", "gw2api", "api key token account"],
    ["GitHub sign-in", "accounts", "github", "sign out publish account themes"],
    ["Nexus", "addons", "nexus", "addon loader dll"],
    ["arcdps", "addons", "arcdps", "addon dll"],
    ["arcdps plugins", "addons", "arcdps-plugins", "addon dll"],
    ["Update plugins automatically", "updates", "auto-update", "automatic by themselves plugins"],
    ["Test builds", "updates", "test-builds", "beta prerelease"],
    // Developer tools sits under it, shown only in developer mode: its words land here.
    ["Developer mode", "updates", "dev-mode", "sideload developer pass tools devtools debugger"],
    ["Install AxiDPS updates", "updates", "check", "automatically check version new update"],
  ].map(([label, page, anchor, kw, sec]) => Object.assign({label, where: PAGE_TITLE[page] || BUILTIN_PLUGIN_TITLE[page], page, anchor, kw},
    sec ? {sec} : {}));
  // The settings each window has on its own page (searchEntries' windows[].sets): label, anchor, words.
  const WINDOW_SETTINGS = {
    wvw: ["Only in WvW", "wvw", "world vs world borderlands eternal armistice bastion hide pve map"],
    counts: ["Counts", "counts", "counts siege gates walls guards npc players only everything"],
    width: ["Width", "width", "size wider narrower resize fixed"],
    height: ["Height", "height", "size taller shorter resize fixed"],
    rows: ["Rows before scroll", "rows", "rows players scroll max maximum limit how many height taller shorter"],
    grow: ["Grows", "grow", "rows grow up down upward downward bottom top anchor edge empty rows"],
    look: ["Title bar", "look", "see-through transparent clear background hide title bar header"],
    pcts: ["Percentages", "pcts", "colour color red green tint percent uptime boons arcdps"],
    columns: ["Columns", "columns", "column order reorder move rearrange resize width rank # name header drag arrange reset"],
  };

  // The whole search list: SETTINGS, then the windows (each its own page), axidps's own hotkeys, the
  // installed plugins (their page, settings and hotkeys) and the store's other plugins.
  // windows: [{id, name, note, sets: [WINDOW_SETTINGS keys]}]; ownKeys: [{name, fullId}]; plugins: [{id, title, summary, description,
  // tags, fields: [label | {label, anchor}], keys: [{name, fullId}], pack: "cursors" | "themes"
  // for a pack}]; storeOnly: [{id, title, description, tags}]. A field given as just its label is
  // anchored by its place, "pf:<i>". A pack is found by its name and opens where it's used.
  function searchEntries({windows, ownKeys, plugins, storeOnly} = {}) {
    const out = SETTINGS.slice(), arr = v => Array.isArray(v) ? v : [];
    const key = (k, title) => ({label: String(k.name), where: "Hotkeys · " + title, page: "hotkeys",
      anchor: "hk:" + (k.fullId || ""), kw: "key shortcut keybind"});
    for (const w of arr(windows)) if (w && w.id != null) {
      out.push({label: String(w.name || w.id), where: "Windows" + (w.note ? " · " + w.note : ""), page: "win:" + w.id, anchor: "", kw: "window"});
      for (const k of arr(w.sets)) {
        const s = own(WINDOW_SETTINGS, k) ? WINDOW_SETTINGS[k] : null;
        if (s) out.push({label: s[0], where: "Windows · " + String(w.name || w.id), page: "win:" + w.id, anchor: s[1], kw: s[2]});
      }
    }
    for (const k of arr(ownKeys)) if (k && k.name) out.push(key(k, "AxiDPS"));
    // A pack is found by what it brings, too ("themes", "cursors").
    const SEC_WORDS = {plugins: "plugin", cursors: "cursor cursors pack", themes: "theme themes pack"};
    for (const p of arr(plugins)) {
      if (!p || p.id == null) continue;
      const title = String(p.title || p.id);
      if (own(PACK_PAGE, p.pack)) {
        const page = PACK_PAGE[p.pack];
        out.push({label: title, where: PAGE_TITLE[page] || BUILTIN_PLUGIN_TITLE[page], page, anchor: p.pack === "themes" ? "theme" : "",
          kw: [SEC_WORDS[p.pack], pluginSummary(p.summary, p.description)].concat(arr(p.tags)).join(" ")});
        continue;
      }
      out.push({label: title, where: "Plugins", page: "plugin:" + p.id, anchor: "",
        kw: ["plugin", pluginSummary(p.summary, p.description)].concat(arr(p.tags)).join(" ")});
      arr(p.fields).forEach((f, i) => {
        const label = f && typeof f === "object" ? f.label : f;
        if (label) out.push({label: String(label), where: title, page: "plugin:" + p.id,
          anchor: f && typeof f === "object" && f.anchor ? String(f.anchor) : "pf:" + i, kw: ""});
      });
      for (const k of arr(p.keys)) if (k && k.name) out.push(key(k, title));
    }
    for (const p of arr(storeOnly)) if (p && p.id != null)
      out.push({label: String(p.title || p.id), where: "Marketplace", page: "store:" + p.id, anchor: "",
        kw: ["install get", p.description || ""].concat(arr(p.sections && p.sections.length ? p.sections : ["plugins"])
          .map(x => SEC_WORDS[x] || ""), arr(p.tags)).join(" ")});
    return out;
  }
  // Fewest enemy players a WvW fight needs for its log to be saved (saved.core.min_enemies, 0-50;
  // 0, the default, is off). Core reads the same key (rules::min_enemies_from_ui_json).
  const MIN_ENEMIES_MAX = 50;
  function minEnemies(core) {
    const c = core || {}, v = Number(c.min_enemies);
    return c.min_enemies === undefined || c.min_enemies === null || typeof c.min_enemies === "string" || !Number.isFinite(v)
      ? 0 : Math.max(0, Math.min(MIN_ENEMIES_MAX, Math.round(v)));
  }
  // One press of the stepper from `n` (`d` +1 or -1): ones up to 10, fives above.
  const minEnemiesStep = (n, d) =>
    Math.max(0, Math.min(MIN_ENEMIES_MAX, d > 0 ? n + (n < 10 ? 1 : 5) : n - (n <= 10 ? 1 : 5)));
  const minEnemiesText = n => n > 0 ? String(n) : "Off";

  // Seconds after the last counted hit a WvW fight ends (saved.core.enemy_gap_s, 0-120, steps of 5;
  // 0 is off, default 30). Core reads the same key (rules::enemy_gap_ms_from_ui_json).
  const ENEMY_GAP_MAX = 120, ENEMY_GAP_DEFAULT = 30;
  function enemyGap(core) {
    const c = core || {}, v = Number(c.enemy_gap_s);
    return c.enemy_gap_s === undefined || c.enemy_gap_s === null || typeof c.enemy_gap_s === "string" || !Number.isFinite(v)
      ? ENEMY_GAP_DEFAULT : Math.max(0, Math.min(ENEMY_GAP_MAX, Math.round(v)));
  }
  const enemyGapStep = (n, d) => Math.max(0, Math.min(ENEMY_GAP_MAX, (d > 0 ? Math.floor(n / 5) + 1 : Math.ceil(n / 5) - 1) * 5));
  const enemyGapText = n => n > 0 ? n + " s" : "Off";

  // A folder path short enough for one row: its last `keep` folders after "…", either slash.
  function shortPath(p, keep = 3, max = 44) {
    const s = String(p || "");
    if (s.length <= max) return s;
    const sep = s.includes("\\") && !s.includes("/") ? "\\" : "/";
    const parts = s.split(/[\\/]/).filter(Boolean);
    return parts.length > keep ? "\u2026" + sep + parts.slice(-keep).join(sep) : s;
  }

  // The entries matching `query`: every word in the label, where it is or its other words (any case).
  // Best first: a label that starts with the query, then one with a word starting with it, then a label
  // holding it, then the rest; ties keep the list's order. At most `limit`.
  function searchSettings(query, entries, limit = 30) {
    const q = String(query || "").trim().toLowerCase();
    if (!q) return [];
    const words = q.split(/\s+/);
    const rank = e => {
      const l = e.label.toLowerCase();
      return l.startsWith(q) ? 0 : l.split(/[\s,&·]+/).some(w => w.startsWith(words[0])) ? 1 : l.includes(q) ? 2 : 3;
    };
    return (Array.isArray(entries) ? entries : [])
      .filter(e => e && textMatch(q, [e.label, e.where, e.kw]))
      .map((e, i) => [rank(e), i, e]).sort((a, b) => a[0] - b[0] || a[1] - b[1])
      .slice(0, Math.max(0, limit)).map(x => x[2]);
  }

  // ---- theme samples: Appearance's, and the Marketplace's theme cards and pack pages ------------
  //
  // A small meter drawn in a compiled theme (themes.js compile). Appearance's (ui.js lookSample)
  // reads the page's theme variables; a Marketplace one sits in a .mkpv that carries its own theme's
  // (themes.js scopeVars), so nothing of it reaches the rest of the hub. Every name in it is escaped.
  const esc = v => String(v == null ? "" : v).replace(/[&<>"']/g, c =>
    ({"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"})[c]);
  const themesLib = () => typeof axidpsThemes !== "undefined" ? axidpsThemes : require("./themes.js");
  const SAMPLE_ROWS = [["Morph", 1.24, 1], ["Break", 1.02, .82], ["Axi", .95, .76], ["Shadoww", .81, .65], ["Larvy", .64, .52]];
  const SAMPLE_COLOURS = ["#72c1d9", "#ffd166", "#b679d5", "#f68a87", "#52a76f"];
  // o: names (default on), title (the fight state in the title bar), align ("left" | "center" |
  // "right"), rows (Row bars: "fill" | "line" | "row"; default the theme's), compact, label (the
  // window name; default the theme's label), cls (more classes), bar(colour, percent): a row bar's
  // CSS background for the theme's glass or blood bars (ui.js rowBar).
  const plainBar = s => s.barColour === "class" && s.finish === "flat" && s.strength === themesLib().FLAT_STRENGTH;
  function themeSampleHtml(t, o = {}) {
    const names = o.names !== false, title = o.title === true;
    const align = {center: "center", right: "flex-end"}[o.align] || "flex-start";
    const style = o.rows || (t && t.s && t.s.rows) || "fill", whole = style === "row";
    const label = o.label !== undefined ? o.label : t && t.label;
    const bar = names ? `<div class="bar" style="justify-content:${align}"><b>${esc(label)}</b>` +
      (title ? `<span class="pvst">in combat 1:24</span>` : "") + `</div>` : "";
    const rows = SAMPLE_ROWS.map(([n, v, f], i) => {
      // A theme's own bar look (anything but flat class colour at the usual strength) shows here as
      // in the windows; Line stays the thin line.
      const fx = !plainBar(t.s) && style !== "line" && typeof o.bar === "function";
      const b = `<i${fx ? ` class="fx"` : ""} style="width:${f * 100}%;background:${fx ? o.bar(SAMPLE_COLOURS[i], 100) : SAMPLE_COLOURS[i]}"></i>`;
      return `<div class="pvr">${whole ? b : ""}<span class="pvn">${i + 1}</span>` +
        `<span class="pvname">${whole ? "" : b}<span>${n}</span></span><span>${v.toFixed(2)}M</span></div>`;
    }).join("");
    const foot = title ? "" : `<div class="foot hasfst"><span>5 players</span><span class="fst live"><em>1:24</em><i></i></span></div>`;
    return `<div class="pvwin${o.compact ? " compact" : ""}${style === "line" ? " rl" : ""}${o.cls ? " " + o.cls : ""}">` +
      `${bar}<div class="pvrows">${rows}</div>${foot}</div>`;
  }
  // The sample in its own theme's look, scoped to its .mkpv box (the title bar style and capitals as
  // classes, since the page's body classes are the player's theme's).
  function scopedSample(t, o = {}) {
    return `<div class="mkpv${o.big ? " big" : ""}" style="${esc(themesLib().scopeVars(t))}">` +
      themeSampleHtml(t, Object.assign({}, o, {cls: `tb-${t.s.bar}${t.s.caps ? " caps" : ""}`})) + `</div>`;
  }
  // A Marketplace item's download count (the store index's popularity): {n: "1,204" for a card,
  // long: "1,204 downloads" for its page and the card's tip}. Updates count too, as each one is a
  // download. null for a plugin that isn't in the store (installed from your computer).
  function downloads(card) {
    if (!card || card.local) return null;
    const v = Number(card.popularity);
    const k = Number.isFinite(v) && v > 0 ? Math.floor(v) : 0;
    const n = k.toLocaleString("en-US");
    return {n, long: `${n} download${k === 1 ? "" : "s"}`};
  }

  // A Marketplace theme card: the pack's first theme as a small meter (its colours, shape and font,
  // scoped to the card), the pack's name, author and how many themes, a dot per theme in its accent,
  // and the action. card: a pluginRows row; o: {bar(colour, percent, theme), action (HTML),
  // fontFamilies (an installed, enabled pack's fonts, themes.js packFamilies; else the theme's font
  // falls back to IBM Plex Sans, as the store doesn't carry fonts), compile (themes.js compile)}.
  function marketThemeCard(card, o = {}) {
    const compile = o.compile || themesLib().compile;
    const files = Array.isArray(card.themes) ? card.themes : [];
    const all = files.map(f => compile(f, o.fontFamilies || {})).filter(Boolean);
    const first = all[0], n = files.length;
    const bar = t => typeof o.bar === "function" ? (c, f) => o.bar(c, f, t) : null;
    const dots = all.length > 1 ? `<span class="mkdots">${all.map(t =>
      `<i style="background:${esc(t.t[12])}" data-tip="${esc(t.label)}"></i>`).join("")}</span>` : "";
    const id = esc(card.id);
    // Code (not No code) says how far it is trusted, as the Plugins list does; quietly, after the count.
    const trust = !card.noCode && card.trustLabel ? ` · <span class="mktrust">${esc(card.trustLabel)}</span>` : "";
    return `<div class="mkcard" data-s="${id}" data-p="${id}">` +
      (first ? scopedSample(first, {bar: bar(first)}) : `<div class="mkpv none"></div>`) +
      `<div class="mkinfo"><div class="lab"><b>${esc(card.title)}</b>` +
      `<small>${card.author ? esc(card.author) + " · " : ""}${n} theme${n === 1 ? "" : "s"}${trust}</small>${dots}</div>` +
      `<div class="ctl">${o.action || ""}</div></div></div>`;
  }

  // The windows "Use for all tables" (Line up the others) gives a width: every window that takes
  // one but Fights, whose Auto is its own width. wins: [{key, id, widthable}].
  function lineUpTargets(wins) {
    return (Array.isArray(wins) ? wins : []).filter(w => w && w.widthable && w.id !== "fights").map(w => w.key);
  }
  return {lineUpTargets, TABS, tabFor, addonRows, addonName, heroStep, themeSampleHtml, scopedSample, marketThemeCard, downloads,
    TOP_PAGES, GENERAL_PAGES, PAGE_TITLE, SETTINGS, WINDOW_SETTINGS, PAGE_TILE, GLYPH_LUCIDE, pluginTile, pageKind, themePageTitle, sidebarFor, homePage, pageFallback, PACK_PAGE, packTarget, pageFor, pluginSummary, sidebar,
    navStart, navGo, navBack, navForward, searchEntries, searchSettings, gw2Keys, gw2Ask, hotkeyRows, keyLabel, hubKeyNote, hubSize, hubFit, hubAt, windowList, showBlock, notice, clashNotes, clashOffAsk, groupHead, scrollThumb, scrollForThumb,
    pageScroll, moveItem, textMatch, dropSlot, selected, pluginRows, sortRows, heroPick, optionNav, popSize, popAt, popPlace, popPage, openSpot, NOTICE_AT, noticeSpot,
    minEnemies, minEnemiesStep, minEnemiesText, enemyGap, enemyGapStep, enemyGapText, shortPath};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsHub;
