// User-defined overlay windows ("custom windows"): the stat catalog, spec checks, migration from
// the old fixed tables, and copying. Plain browser JS; a global in the page, module.exports in Node.
const axidpsCustom = (() => {
  // Every stat a custom window can show: labels, tips and widths (px). The built-in tables read them too (ui.js).
  // count: whole-number display. heal: the game reports heals only for you. condi: includes
  // condition damage, estimated for players whose exact ticks nobody shares (p.condi_est > 0).
  // rate: the base keys a per-second stat is computed from.
  const STATS = {
    damage: {label: "Dmg", tip: "damage dealt (dimmed: condition damage estimated)", w: 62, condi: true},
    dps: {label: "DPS", tip: "damage per second (dimmed: condition damage estimated)", w: 52, rate: ["damage"], condi: true},
    power: {label: "Power", tip: "strike damage dealt", w: 58},
    condi: {label: "Condi", tip: "condition damage dealt (dimmed: estimated, for players not running axidps)", w: 52, condi: true},
    down_contrib: {label: "DnC", tip: "down contribution: damage that led to enemy downs", w: 52},
    downs: {label: "Dn", tip: "enemies downed", w: 30, count: true},
    kills: {label: "K", tip: "enemies killed", w: 30, count: true},
    deaths: {label: "D", tip: "deaths", w: 26, count: true},
    downed: {label: "Dn'd", tip: "times downed", w: 46, count: true},
    taken: {label: "Taken", tip: "damage taken", w: 52},
    cleanses: {label: "Cleanse", tip: "conditions cleansed from squad mates (one per removal, as Elite Insights counts)", w: 62, count: true},
    cleanses_self: {label: "Self cl", tip: "conditions cleansed from oneself (one per removal)", w: 56, count: true},
    cleanses_npc: {label: "Pet cl", tip: "conditions cleansed by the player's pets and minions (arcdps \"from npcs\")", w: 54, count: true},
    strips: {label: "Strip", tip: "boons stripped from enemies (one per removal, as Elite Insights counts)", w: 54, count: true},
    strips_npc: {label: "Pet str", tip: "boons stripped from enemies by the player's pets and minions (arcdps \"from npcs\")", w: 56, count: true},
    cc: {label: "CC", tip: "crowd control landed on others: stuns, knockdowns, pulls, fears and the like (one per hit)", w: 38, count: true},
    breakbar: {label: "Break", tip: "defiance bar (breakbar) damage", w: 52},
    blocked: {label: "Block", tip: "strikes on the player that were blocked", w: 46, count: true},
    evaded: {label: "Evade", tip: "strikes on the player that were evaded", w: 46, count: true},
    missed: {label: "Miss", tip: "strikes on the player that missed (the attacker was blinded)", w: 54, count: true},
    invulned: {label: "Invuln", tip: "strikes on the player that hit invulnerability", w: 50, count: true},
    interrupted: {label: "Intr'd", tip: "times the player was interrupted", w: 52, count: true},
    // sum: saves from before the core sent it have only the parts (baseValue adds them up).
    mitigated: {label: "Mit", tip: "strikes on the player that were blocked, evaded or hit invulnerability", w: 46, count: true,
      sum: ["blocked", "evaded", "invulned"]},
    healing: {label: "Heal", tip: "healing given (others: only what they gave you)", w: 56, heal: true},
    barrier: {label: "Barr", tip: "barrier given (others: only what they gave you)", w: 54, heal: true},
    hps: {label: "HPS", tip: "healing and barrier given per second (others: only to you)", w: 50, heal: true, rate: ["healing", "barrier"]},
    bps: {label: "BPS", tip: "barrier given per second (others: only to you)", w: 50, heal: true, rate: ["barrier"]},
    healing_in: {label: "Heal in", tip: "healing received (others: only what you gave them)", w: 58, heal: true},
    barrier_in: {label: "Barr in", tip: "barrier received (others: only what you gave them)", w: 58, heal: true},
    // Two numbers in one cell, as arcdps shows them: the total, and its rate in brackets. Sorted by
    // the total (pair.total, summed); pair.rate is the bracketed stat, pair.share adds the total's
    // share of everyone the window counts (the squad by default; arcdps's damage %). Only ever "total".
    dmg_dps: {label: "Dmg (DPS)", tip: "damage dealt, and per second in brackets", w: 98, condi: true, noAs: true,
      rate: ["damage"], pair: {total: ["damage"], rate: "dps"}},
    dmg_pct: {label: "Dmg (%)", tip: "damage dealt, and in brackets its share of the damage of everyone the window counts (the squad by default)", w: 92, condi: true, noAs: true,
      rate: ["damage"], pair: {total: ["damage"], share: true}},
    dmg_dps_pct: {label: "Dmg (DPS, %)", tip: "damage dealt, and in brackets per second and its share of the damage of everyone the window counts (the squad by default)", w: 132,
      condi: true, noAs: true, rate: ["damage"], pair: {total: ["damage"], rate: "dps", share: true}},
    heal_hps: {label: "Heal (HPS)", tip: "healing and barrier given, and per second in brackets (others: only to you)", w: 98,
      heal: true, noAs: true, rate: ["healing", "barrier"], pair: {total: ["healing", "barrier"], rate: "hps"}},
    barr_bps: {label: "Barr (BPS)", tip: "barrier given, and per second in brackets (others: only to you)", w: 98,
      heal: true, noAs: true, rate: ["barrier"], pair: {total: ["barrier"], rate: "bps"}},
  };
  // What the settings call each fight stat (the window's header is its short label).
  const NAMES = {damage: "Damage", dps: "Damage per second", power: "Strike damage", condi: "Condition damage",
    down_contrib: "Down contribution", downs: "Enemies downed", kills: "Kills", deaths: "Deaths", downed: "Times downed",
    taken: "Damage taken", cleanses: "Cleanses", cleanses_self: "Self-cleanses",
    cleanses_npc: "Pet and minion cleanses", strips: "Boon strips", strips_npc: "Pet and minion strips",
    cc: "Crowd control", breakbar: "Breakbar damage",
    blocked: "Strikes blocked", evaded: "Strikes evaded", missed: "Strikes missed (blind)",
    invulned: "Strikes invulned", interrupted: "Times interrupted", mitigated: "Mitigation",
    healing: "Healing", barrier: "Barrier", hps: "Healing per second", bps: "Barrier per second", healing_in: "Healing received",
    barrier_in: "Barrier received", dmg_dps: "Damage (DPS)",
    dmg_pct: "Damage (% share)", dmg_dps_pct: "Damage (DPS, % share)", heal_hps: "Healing and barrier (HPS)",
    barr_bps: "Barrier (BPS)"};
  // Column headers: short codes where the label is wider than the numbers under it.
  const HEADS = {power: "Pwr", condi: "Cnd", taken: "Tkn", cleanses: "Cln", cleanses_self: "SCln",
    cleanses_npc: "PCln", strips: "Strp", strips_npc: "PStr", healing_in: "Hl in", barrier_in: "Br in", downed: "Dnd", breakbar: "Brk",
    blocked: "Blk", evaded: "Evd", invulned: "Inv", interrupted: "Intr", mitigated: "Mit"};
  for (const k of Object.keys(STATS)) Object.assign(STATS[k], {name: NAMES[k], head: HEADS[k] || STATS[k].label});
  // The fight stats' summed keys (charts and the old tables use these).
  const FIGHT_KEYS = Object.keys(STATS).filter(k => !STATS[k].rate);

  // Boons: the feed's p.boons = {"<id>": [up, self, group, squad]}, ms cumulative over the fight
  // (stack-ms for intensity boons). Group and squad come per target already, averaged by the core
  // over this fight's other squad players as axilog does. Order as the core's SQUAD_BOONS.
  const SQUAD_BOONS = [740, 725, 1187, 30328, 717, 718, 726, 743, 1122, 719, 26980, 873, 5974];
  const INTENSITY = [740, 1122];
  const BOON_NAMES = {740: "Might", 725: "Fury", 1187: "Quickness", 30328: "Alacrity", 717: "Protection",
    718: "Regeneration", 726: "Vigor", 743: "Aegis", 1122: "Stability", 719: "Swiftness", 26980: "Resistance",
    873: "Resolution", 5974: "Superspeed"};
  // Three-letter boon codes for column headers (the tip has the full name).
  const BOON_SHORT = {740: "Mgt", 725: "Fur", 1187: "Qck", 30328: "Alc", 717: "Prt", 718: "Rgn", 726: "Vig",
    743: "Aeg", 1122: "Stb", 719: "Swf", 26980: "Res", 873: "Rsl", 5974: "Spd"};
  const MEASURES = ["up", "self", "group", "squad"];
  const MEASURE_NAME = {up: "uptime", self: "on themself", group: "given to group", squad: "given to squad"};
  const MEASURE_HEAD = {up: "", self: " sf", group: " gp", squad: " sq"};
  const MEASURE_TIP = {up: "uptime", self: "generation on themself", group: "generation on their subgroup, per player",
    squad: "generation on the squad, per player"};
  // Boon stats: kind "boon", one per boon and measure. noAs: always "total" (no per second, no share).
  for (const b of SQUAD_BOONS) for (const m of MEASURES) {
    const intensity = INTENSITY.includes(b);
    STATS[`boon:${b}:${m}`] = {kind: "boon", boon: b, measure: m, index: MEASURES.indexOf(m), intensity, noAs: true,
      label: BOON_NAMES[b] + (m === "up" ? "" : ` (${m})`), suffix: MEASURE_HEAD[m].trim(),
      name: `${BOON_NAMES[b]} ${MEASURE_NAME[m]}`, head: BOON_SHORT[b] + MEASURE_HEAD[m],
      tip: `${BOON_NAMES[b]} ${MEASURE_TIP[m]}${intensity ? ", in stacks" : ""}`, w: m === "up" ? 58 : 62};
  }
  // A boons window (rows "boons") picks measures only: its rows are the boons, each cell that
  // boon's value for the measure. These keys are valid only there.
  const BOON_MEASURE_KEYS = MEASURES.map(m => `boons:${m}`);
  const MEASURE_LABEL = {up: "Uptime", self: "Self", group: "Group", squad: "Squad"};
  const MEASURE_COL = {up: "Up", self: "Self", group: "Grp", squad: "Sqd"};
  for (const m of MEASURES) {
    STATS[`boons:${m}`] = {kind: "boons", measure: m, noAs: true, label: MEASURE_LABEL[m],
      name: MEASURE_LABEL[m] === "Uptime" ? "Uptime" : `Generation ${MEASURE_NAME[m]}`, head: MEASURE_COL[m],
      tip: `${MEASURE_TIP[m]} (stacks for Might and Stability)`, w: 52};
  }
  // A column's header text: its short label, with /s or % when it shows that.
  const headText = s => STATS[s.key].head + (s.as === "share" ? "%" : s.as === "per_s" && !STATS[s.key].rate ? "/s" : "");
  // The header's width (px) at Normal text: 10.5 px uppercase, semibold, letter-spaced .05em. An
  // estimate wide enough for the overlay's fonts (IBM Plex Sans, Lato, Fira Code).
  const headWidth = text => [...String(text).toUpperCase()].reduce((n, ch) =>
    n + (" '.,()I1".includes(ch) ? 4.5 : "MW%".includes(ch) ? 10.5 : 8), 0);
  // A column's width (px) at Normal text: room for its numbers (per second and % take 8 px more)
  // and for its header (6 px padding a side and 2 to spare), so headers never run into each other.
  // heads "icons": boon columns show the boon's icon (17 px) in place of the text.
  const colWidth = (s, heads) => Math.max(STATS[s.key].w + (s.as === "total" ? 0 : 8),
    heads === "icons" && STATS[s.key].kind === "boon" ? 32 : Math.ceil(headWidth(headText(s)) + 14));
  // A column's id in spec.widths: its stat and how it shows (a stat can show twice, total and %).
  const colId = s => `${s.key}|${s.as}`;
  // A name cut to max characters (null: whole). By code point, so no half characters.
  const shortName = (name, max) => {
    const a = [...String(name == null ? "" : name)];
    return max >= 1 && a.length > max ? a.slice(0, max).join("") : a.join("");
  };
  const isBoon = k => !!STATS[k] && STATS[k].kind === "boon";
  const isMeasure = k => !!STATS[k] && STATS[k].kind === "boons";
  // Summed keys, fight stats first: the history keeps and differences every one of them.
  const BASE_KEYS = Object.keys(STATS).filter(k => !STATS[k].rate && !isMeasure(k));
  // MAX_STATS: room for every squad boon in one window.
  const MAX_CUSTOM = 16, MAX_STATS = 16, NAME_MAX = 24, MAX_LIMIT = 50, MAX_FILTERS = 9;
  const SPANS = ["fight", "last:10", "last:30", "last:60", "session"];
  const LOOKS = ["table", "bars", "number", "chart"];
  const FILTER_RE = /^(spec:[A-Za-z ]{1,24}|prof:[1-9])$/;
  const AS = ["total", "per_s", "share"];
  const BASES = ["squad", "group", "me"];
  // groups: one row per subgroup; both: each subgroup's row, then its players.
  const ROWS = ["players", "groups", "both", "total", "boons"];
  const HEAD_KINDS = ["text", "icons"];
  // cells "bars": a table's boon cells sit on a bar as wide as the value, red to green (arcdps's boon table).
  const CELL_KINDS = ["plain", "bars"];
  // pcts "scale": a table's % cells (boon uptime and generation, % share columns) are coloured by
  // their value, red at 0% to green at 100% (arcdps's boon table). Off ("plain") by default.
  const PCT_KINDS = ["plain", "scale"];
  // A column's width (px at Normal text) when dragged in the window.
  // ICON_COL: a boon icon header's narrowest column, its icon (17 px) and 3 px a side.
  const MIN_COL = 16, MAX_COL = 400, ICON_COL = 24;
  // A boons window with no measure left.
  const BOON_DEFAULT = "boons:up";
  const ID_RE = /^c([1-9]|1[0-6])$/;

  const isObj = v => v !== null && typeof v === "object" && !Array.isArray(v);
  const idNum = id => String(id).replace(/\D/g, "") || "1";

  // boons: a boons window keeps only the measure keys (boons:<measure>); other windows drop them.
  function normStats(raw, boons) {
    const out = [];
    for (const s of Array.isArray(raw) ? raw : []) {
      if (out.length >= MAX_STATS) break;
      if (!isObj(s) || !Object.prototype.hasOwnProperty.call(STATS, s.key)) continue;
      if (boons !== isMeasure(s.key)) continue;
      const st = STATS[s.key];
      const as = st.noAs ? "total" : st.rate ? "per_s" : (AS.includes(s.as) ? s.as : "total");
      out.push({key: s.key, as});
    }
    return out.length ? out : [{key: boons ? BOON_DEFAULT : "damage", as: "total"}];
  }

  function normalizeSpec(raw, id) {
    if (!isObj(raw)) return null;
    let name = typeof raw.name === "string" ? raw.name.replace(/[\u0000-\u001f\u007f-\u009f]/g, "").trim().slice(0, NAME_MAX).trim() : "";
    if (!name) name = `Window ${idNum(id)}`;
    const rows = ROWS.includes(raw.rows) ? raw.rows : "players";
    // A boons window is a table (its rows are boons, not players); a chart has no boon stats
    // (uptime summed over players over time means nothing).
    const look = rows === "boons" ? "table" : LOOKS.includes(raw.look) ? raw.look : "table";
    let stats = normStats(raw.stats, rows === "boons");
    if (look === "chart") {
      stats = stats.filter(s => !isBoon(s.key));
      if (!stats.length) stats = [{key: "damage", as: "total"}];
    }
    const who = isObj(raw.who) ? raw.who : {};
    const filters = (Array.isArray(who.filters) ? who.filters : [])
      .filter(f => typeof f === "string" && FILTER_RE.test(f)).slice(0, MAX_FILTERS);
    const sort = isObj(raw.sort) ? raw.sort : {};
    // A boons window's default order (null) is SQUAD_BOONS order.
    const sortKey = sort.key === "name" || stats.some(s => s.key === sort.key) ? sort.key
      : rows === "boons" ? null : stats[0].key;
    const lim = Math.floor(Number(raw.limit));
    const nm = Math.floor(Number(raw.nameMax));
    // Widths only for the columns the window has (and its name column), whole px in range.
    const ids = new Set(["name", ...stats.map(colId)]);
    const widths = {};
    if (isObj(raw.widths)) for (const [k, v] of Object.entries(raw.widths)) {
      const n = Number(v);
      if (ids.has(k) && Number.isFinite(n)) widths[k] = Math.max(MIN_COL, Math.min(MAX_COL, Math.round(n)));
    }
    return {
      id, name, rows, stats,
      heads: HEAD_KINDS.includes(raw.heads) ? raw.heads : "text",
      cells: CELL_KINDS.includes(raw.cells) ? raw.cells : "plain",
      pcts: PCT_KINDS.includes(raw.pcts) ? raw.pcts : "plain",
      nameMax: nm >= 1 ? Math.min(nm, NAME_MAX) : null,
      widths,
      who: {base: BASES.includes(who.base) ? who.base : "squad", filters},
      span: SPANS.includes(raw.span) ? raw.span : "fight",
      look,
      sort: {key: sortKey, asc: sort.asc === true},
      limit: lim >= 1 ? Math.min(lim, MAX_LIMIT) : null,
    };
  }

  function normalizeAll(list) {
    if (!Array.isArray(list)) return [];
    const seen = new Set(), out = [];
    for (const raw of list) {
      if (out.length >= MAX_CUSTOM) break;
      const id = isObj(raw) ? raw.id : null;
      if (typeof id !== "string" || !ID_RE.test(id) || seen.has(id)) continue;
      const spec = normalizeSpec(raw, id);
      if (!spec) continue;
      seen.add(id);
      out.push(spec);
    }
    return out;
  }

  // Turns the old fixed tables into custom windows, once (saved.custom absent). Mutates saved;
  // leaves tables/cfg alone. Returns whether it changed anything.
  function migrateTables(saved) {
    if (!isObj(saved) || saved.custom !== undefined) return false;
    const custom = [];
    for (const t of Array.isArray(saved.tables) ? saved.tables : []) {
      if (!isObj(t) || typeof t.id !== "string" || !/^t\d+$/.test(t.id)) continue;
      const cfg = isObj(saved.cfg) && isObj(saved.cfg[t.id]) ? saved.cfg[t.id] : {};
      const id = "c" + t.id.slice(1);
      let keys = (Array.isArray(cfg.cols) ? cfg.cols : []).filter(k => Object.prototype.hasOwnProperty.call(STATS, k));
      if (!keys.length) keys = ["damage", "dps"];
      const spec = normalizeSpec({
        name: t.title,
        stats: keys.map(key => ({key})),
        who: {base: cfg.groupOnly ? "group" : "squad"},
        sort: {key: cfg.sortKey, asc: cfg.sortAsc},
      }, id);
      if (!ID_RE.test(id) || custom.length >= MAX_CUSTOM || custom.some(c => c.id === id)) continue;
      custom.push(spec);
      if (isObj(saved.pos) && saved.pos[t.id] !== undefined) saved.pos[id] = saved.pos[t.id];
      if (isObj(saved.open) && saved.open[t.id] !== undefined) saved.open[id] = saved.open[t.id];
    }
    saved.custom = custom;
    return true;
  }

  // A custom copy of a built-in table: {title, cols, cfg}; cfg.cols (the player's choice) wins.
  function specFromBuiltin({title, cols, cfg}, id) {
    cfg = cfg || {};
    const keys = Array.isArray(cfg.cols) ? cfg.cols : (cols || []);
    return normalizeSpec({
      name: `Copy of ${title}`,
      stats: keys.map(key => ({key})),
      who: {base: cfg.groupOnly ? "group" : "squad"},
      sort: {key: cfg.sortKey, asc: cfg.sortAsc},
    }, id);
  }

  // Who a window covers: the base (squad = everyone, group = my group, me = just me), then any-of filters.
  function filterWho(players, who) {
    const list = Array.isArray(players) ? players : [];
    const base = who && who.base;
    const me = list.find(p => p.me);
    let out = list;
    if (base === "me") out = me ? [me] : [];
    else if (base === "group" && me) out = list.filter(p => p.group === me.group);
    const filters = (who && Array.isArray(who.filters)) ? who.filters : [];
    if (!filters.length) return out;
    return out.filter(p => filters.some(f => {
      const i = f.indexOf(":"), kind = f.slice(0, i), val = f.slice(i + 1);
      return kind === "spec" ? p.spec === val : kind === "prof" ? p.prof === Number(val) : false;
    }));
  }

  // A player's ms for a boon stat: the flattened key (history views), else the feed's p.boons.
  function boonMs(p, key) {
    const st = STATS[key];
    if (p.boons) {
      const b = p.boons[st.boon];
      return Array.isArray(b) ? Number(b[st.index]) || 0 : 0;
    }
    return typeof p[key] === "number" ? p[key] : 0;
  }

  // A boon stat's value over a span of spanMs: % of the span for duration boons, average stacks
  // for intensity boons (the feed's group and squad are already per target). Never negative,
  // never NaN.
  function boonRate(key, ms, spanMs) {
    const st = STATS[key];
    const n = Number(ms), span = Number(spanMs);
    if (!st || !(span > 0) || !(n > 0)) return 0;
    const v = n / span;
    return st.intensity ? v : v * 100;
  }

  // A boon value's text: "–" for no number, stacks with 1 decimal, else % with 0 decimals.
  function formatBoon(key, v) {
    if (v == null || !Number.isFinite(v)) return "\u2013";
    return STATS[key] && STATS[key].intensity ? v.toFixed(1) : `${Math.round(v)}%`;
  }

  // A boon cell's bar (cells "bars"): frac 0-1 of a full cell (100%, or 25 stacks for Might and
  // Stability; generation can pass 100%), hue 0 (red) to 120 (green) by the same fraction.
  // null for no number or a stat that is not a boon.
  const BAR_STACKS = 25;
  function boonBar(key, v) {
    const st = STATS[key];
    if (!st || st.kind !== "boon" || v == null || !Number.isFinite(v)) return null;
    const frac = Math.max(0, Math.min(1, v / (st.intensity ? BAR_STACKS : 100)));
    return {frac, hue: Math.round(frac * 120)};
  }

  // A % cell's value as 0-1 of 100% (clamped: generation can pass 100%): a boon's uptime or
  // generation, or a column shown as a share (as "share"). null for a cell that is no % (stacks of
  // Might and Stability, totals, rates, a pair's bracketed share) or has no number.
  function pctFrac(key, as, v) {
    const st = STATS[key];
    if (!st || v == null || !Number.isFinite(v)) return null;
    const pct = st.kind === "boon" ? !st.intensity : !st.kind && !st.pair && as === "share";
    return pct ? Math.max(0, Math.min(1, v / 100)) : null;
  }

  // The colour of a % cell's text (pcts "scale") at frac 0-1: from the theme's bad colour (0) to
  // its good colour (1), the hue going the short way round (red, orange, yellow, green), then made
  // lighter on a dark background or darker on a light one until it reads (contrast 4.5:1 or more).
  // bad, good and bg: "#rrggbb". Returns "#rrggbb".
  const hexRgb = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16) / 255);
  function rgbHsl([r, g, b]) {
    const mx = Math.max(r, g, b), mn = Math.min(r, g, b), l = (mx + mn) / 2, d = mx - mn;
    if (!d) return [0, 0, l];
    const s = d / (1 - Math.abs(2 * l - 1));
    const h = mx === r ? ((g - b) / d + 6) % 6 : mx === g ? (b - r) / d + 2 : (r - g) / d + 4;
    return [h * 60, s, l];
  }
  function hslRgb(h, s, l) {
    const c = (1 - Math.abs(2 * l - 1)) * s, x = c * (1 - Math.abs((h / 60) % 2 - 1)), m = l - c / 2;
    const [r, g, b] = h < 60 ? [c, x, 0] : h < 120 ? [x, c, 0] : h < 180 ? [0, c, x] : h < 240 ? [0, x, c] : h < 300 ? [x, 0, c] : [c, 0, x];
    return [r + m, g + m, b + m];
  }
  const lum = rgb => {
    const [r, g, b] = rgb.map(v => v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const contrast = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  const PCT_CONTRAST = 4.5;
  function pctInk(frac, bad, good, bg) {
    const f = Math.max(0, Math.min(1, Number(frac) || 0));
    const [hb, sb, lb] = rgbHsl(hexRgb(bad)), [hg, sg, lg] = rgbHsl(hexRgb(good)), back = hexRgb(bg);
    const turn = ((hg - hb + 540) % 360) - 180;
    const h = ((hb + turn * f) % 360 + 360) % 360, s = sb + (sg - sb) * f;
    let l = lb + (lg - lb) * f;
    const dark = lum(back) < 0.18;
    for (let i = 0; i < 50 && contrast(hslRgb(h, s, l), back) < PCT_CONTRAST; i++) l = dark ? Math.min(1, l + 0.02) : Math.max(0, l - 0.02);
    return "#" + hslRgb(h, s, l).map(v => Math.round(Math.max(0, Math.min(1, v)) * 255).toString(16).padStart(2, "0")).join("");
  }

  // A player's value for a catalog key. Totals for base keys; rates are per second; boons as a
  // rate of the span (boonRate).
  // live (fight span): dps/hps come from the feed. Otherwise rate keys summed over seconds.
  // A player's summed value for a base key, or for a `sum` stat its parts' total when the feed
  // (an older save) lacks it.
  function baseValue(p, key) {
    const v = p[key];
    if (typeof v === "number") return v;
    const st = STATS[key];
    if (st && st.sum) return st.sum.reduce((a, k) => a + (Number(p[k]) || 0), 0);
    return Number(v) || 0;
  }

  function statValue(p, key, seconds, live) {
    const st = STATS[key];
    if (!st) return 0;
    if (st.kind === "boon") return boonRate(key, boonMs(p, key), seconds * 1000);
    if (st.pair) return st.pair.total.reduce((a, k) => a + statValue(p, k, seconds, live), 0);
    if (!st.rate) return baseValue(p, key);
    if (live) return Number(p[key]) || 0;
    if (!(seconds > 0)) return 0;
    return st.rate.reduce((a, k) => a + (Number(p[k]) || 0), 0) / seconds;
  }

  function totalPlayer(list) {
    // Heal stats are full only if every player's are.
    // Condition damage is estimated in part if anyone's is.
    const t = {name: "Total", account: "", prof: 0, heal_full: list.length > 0 && list.every(p => p.heal_full),
      condi_est: list.reduce((a, p) => a + (Number(p.condi_est) || 0), 0)};
    for (const k of Object.keys(STATS)) if (!isBoon(k)) t[k] = list.reduce((a, p) => a + baseValue(p, k), 0);
    return t;
  }

  // A boon stat over several players: uptime averaged, generation summed.
  // (The rate is linear in ms, so the rate of the summed ms is the sum of the rates.)
  function boonOver(players, key, seconds) {
    let ms = 0;
    for (const p of players) ms += Math.max(0, boonMs(p, key));
    const v = boonRate(key, ms, seconds * 1000);
    return STATS[key].measure === "up" ? (players.length ? v / players.length : 0) : v;
  }

  // One row standing for several players: fight stats summed (live dps/hps/bps too), boons as
  // boonOver (uptime averaged, generation summed).
  function aggregateRow(list, spec, seconds, live, build) {
    const t = totalPlayer(list);
    if (live) for (const k of ["dps", "hps", "bps"]) t[k] = list.reduce((a, p) => a + (Number(p[k]) || 0), 0);
    const r = build(t);
    spec.stats.forEach((s, i) => { if (isBoon(s.key)) r.values[i] = boonOver(list, s.key, seconds); });
    return r;
  }

  // rows "boons": one row per boon (SQUAD_BOONS order unless sorted) with a nonzero value for the
  // window's players, one column per measure picked. Each row's keys are its cells' boon stats
  // (for formatBoon). sort: a measure, "name" (the boon's) or null; limit applies.
  function boonRows(spec, view, maxRows) {
    const matched = filterWho(view.players, spec.who);
    const cols = spec.stats.filter(s => isMeasure(s.key)).map(s => STATS[s.key].measure);
    let rows = [];
    for (const b of SQUAD_BOONS) {
      const keys = cols.map(m => `boon:${b}:${m}`);
      const values = keys.map(k => boonOver(matched, k, view.seconds));
      if (values.every(v => !v)) continue;
      rows.push({p: {name: BOON_NAMES[b], boon: b, intensity: INTENSITY.includes(b)}, keys, values});
    }
    const dir = spec.sort.asc ? 1 : -1;
    const idx = spec.stats.findIndex(s => s.key === spec.sort.key);
    if (spec.sort.key === "name") rows.sort((a, b) => dir * a.p.name.localeCompare(b.p.name));
    else if (idx >= 0) rows.sort((a, b) => dir * ((a.values[idx] || 0) - (b.values[idx] || 0)));
    const lim = spec.limit || maxRows;
    if (lim >= 1) rows = rows.slice(0, lim);
    return {rows, cols, footer: `${rows.length} boons`};
  }

  // Rows and footer for a spec over a view ({players, seconds, live}). limit null -> maxRows.
  // rows "boons" also returns cols (see boonRows).
  function computeRows(spec, view, fmt, maxRows) {
    if (spec.rows === "boons") return boonRows(spec, view, maxRows);
    const seconds = view.seconds, live = !!view.live;
    const matched = filterWho(view.players, spec.who);
    const raw = (p, key) => statValue(p, key, seconds, live);
    const sums = spec.stats.map(s => matched.reduce((a, p) => a + raw(p, s.key), 0));
    const valueOf = (p, s, i) => {
      const v = raw(p, s.key);
      if (STATS[s.key].rate || s.as === "total") return v;
      if (s.as === "per_s") return seconds > 0 ? v / seconds : 0;
      return sums[i] > 0 ? v / sums[i] * 100 : null;
    };
    // shares: a pair.share stat's value as a % of its column's sum (null when the sum is zero).
    const shareOf = (v, i) => sums[i] > 0 ? v / sums[i] * 100 : null;
    const build = p => {
      const values = spec.stats.map((s, i) => valueOf(p, s, i));
      return {p, values, shares: spec.stats.map((s, i) => STATS[s.key].pair && STATS[s.key].pair.share ? shareOf(values[i], i) : undefined)};
    };
    let rows;
    const idx = spec.stats.findIndex(s => s.key === spec.sort.key);
    const dir = spec.sort.asc ? 1 : -1;
    const byValue = (a, b) => dir * ((a.values[idx] || 0) - (b.values[idx] || 0));
    const sortPlayers = list => {
      if (spec.sort.key === "name") list.sort((a, b) => dir * String(a.p.name || "").localeCompare(String(b.p.name || "")));
      else if (idx >= 0) list.sort(byValue);
      return list;
    };
    if (spec.rows === "total") {
      // Boons over the players: uptime averaged, generation summed (the ms sum is not a rate).
      rows = [aggregateRow(matched, spec, seconds, live, build)];
    } else {
      if (spec.rows === "groups" || spec.rows === "both") {
        // Subgroups (0: not in one) sorted like players; by name means by group number.
        const groups = new Map();
        for (const p of matched) {
          const g = Math.max(0, Math.floor(Number(p.group)) || 0);
          if (!groups.has(g)) groups.set(g, []);
          groups.get(g).push(p);
        }
        const grows = [...groups].map(([g, list]) => {
          const r = aggregateRow(list, spec, seconds, live, build);
          Object.assign(r.p, {name: g ? `Group ${g}` : "No group", group: g, subgroup: true});
          r.members = list;
          return r;
        });
        if (spec.sort.key === "name") grows.sort((a, b) => dir * (a.p.group - b.p.group));
        else if (idx >= 0) grows.sort(byValue);
        // rank: a player's place in its subgroup (rows "both"), a subgroup's among subgroups.
        grows.forEach((r, i) => { r.rank = i + 1; });
        rows = spec.rows === "groups" ? grows
          : grows.flatMap(gr => [gr, ...sortPlayers(gr.members.map(build)).map((r, i) => Object.assign(r, {rank: i + 1}))]);
        for (const r of grows) delete r.members;
      } else {
        rows = sortPlayers(matched.map(build));
      }
      const lim = spec.limit || maxRows;
      if (lim >= 1) rows = rows.slice(0, lim);
    }
    const parts = [`${matched.length} players`];
    let shown = 0;
    const totalled = new Set(); // a stat shown twice (total and %) is totalled once
    spec.stats.forEach((s, i) => {
      if (shown >= 2 || STATS[s.key].count || isBoon(s.key) || totalled.has(s.key)) return;
      totalled.add(s.key);
      shown++;
      const pr = STATS[s.key].pair;
      parts.push(`${fmt(sums[i])} ${STATS[pr ? pr.total[0] : s.key].label.toLowerCase()}`);
    });
    return {rows, footer: parts.join(" \u00b7 ")};
  }

  // What a list window shows: every row (computeRows with no cut), `page` of them at once from
  // `offset` (kept in range), the rest by wheel. page: the window's row count, else autoRows.
  function pageRows(spec, view, fmt, offset, autoRows) {
    const r = computeRows(Object.assign({}, spec, {limit: null}), view, fmt, 0);
    const page = spec.limit || autoRows;
    const at = Math.max(0, Math.min(offset || 0, r.rows.length - page));
    return Object.assign(r, {page, offset: at, shown: r.rows.slice(at, at + page)});
  }

  // History of the live feed for spans other than "fight": a 60 s ring of snapshots (last:N), the
  // session (summed finished fights) and 1 s chart series. The clock is fight.duration_ms, never
  // wall time. Players are keyed by account || name; only identity fields and BASE_KEYS are kept
  // (boon keys from p.boons, see boonMs). A snapshot entry is {id, v, b}: v the fight keys
  // (Float64Array, NF), b the boon keys (Float32Array, or null for a player with no boons; missing
  // keys read as 0). The ring keeps the first snapshot of each fight second, plus the newest.
  // Worst case, 50 players with every boon: about 62 x 50 x (15 x 8 + 52 x 4) bytes = 1 MB of
  // ring, plus charts tracking at most CHART_KEYS base keys at once (12 keys x 50 players x
  // 3600 s x 4 bytes = 8.6 MB): under 10 MB.
  const IDENT = ["name", "account", "prof", "elite", "spec", "group", "me", "heal_full", "condi_est"];
  const RING_MS = 60000, SERIES_CAP = 3600, NK = BASE_KEYS.length, NF = FIGHT_KEYS.length, CHART_KEYS = 12;
  const NB = NK - NF;
  const val = (e, i) => i < NF ? e.v[i] : e.b ? e.b[i - NF] : 0;
  const secOf = ms => Math.floor(ms / 1000);
  const hasBoons = p => isObj(p.boons) ? Object.keys(p.boons).length > 0
    : BASE_KEYS.some((k, i) => i >= NF && typeof p[k] === "number");
  const NO_VALS = new Map();
  const pkey = p => String(p.account || p.name || "");

  function createHistory() {
    let ring = [];              // [{ms, map: Map<key, {id, v: Float64Array}>}], oldest first
    let cur = null;             // newest snapshot of the current fight
    let curAdded = true;        // current fight already in the session (or none)
    let base = null;            // session baseline inside the current fight (after clearSession)
    let session = new Map(), sessionMs = 0;
    let prevState = null, prevMs = 0;
    let tracked = new Set();
    let cache = new Map();      // view per span until the next push or clear; callers must not mutate it
    // Series: one sample per whole fight second. sample.vals: Map<key, Float32Array by slot>, each
    // player's gain since the previous sample (0 when absent in either). prev: the previous
    // sample's totals per key (Float64Array by slot, NaN = absent). gen: bumped when past samples
    // change (start over, a key dropped), so cached series are computed again.
    let samples = [], slots = new Map(), slotId = [], prev = new Map(), gen = 0;

    const snapOf = (f) => {
      const map = new Map();
      for (const p of Array.isArray(f.players) ? f.players : []) {
        if (!p) continue;
        const k = pkey(p);
        if (!k) continue;
        const id = {};
        for (const n of IDENT) id[n] = p[n];
        const v = new Float64Array(NF);
        for (let i = 0; i < NF; i++) v[i] = baseValue(p, BASE_KEYS[i]);
        let b = null;
        if (hasBoons(p)) {
          b = new Float32Array(NB);
          for (let i = 0; i < NB; i++) b[i] = boonMs(p, BASE_KEYS[NF + i]);
        }
        map.set(k, {id, v, b});
      }
      return {ms: Number(f.fight.duration_ms) || 0, map};
    };

    function addToSession() {
      if (!cur || curAdded) return;
      for (const [k, e] of cur.map) {
        const b = base && base.map.get(k);
        let s = session.get(k);
        if (!s) session.set(k, s = {id: e.id, v: new Float64Array(NK)});
        s.id = e.id;
        for (let i = 0; i < NK; i++) s.v[i] += Math.max(0, val(e, i) - (b ? val(b, i) : 0));
      }
      sessionMs += Math.max(0, cur.ms - (base ? base.ms : 0));
      curAdded = true;
    }

    function clearSeries() { samples = []; slots = new Map(); slotId = []; prev = new Map(); gen++; }

    function sample(snap) {
      const sec = Math.floor(snap.ms / 1000);
      const last = samples[samples.length - 1];
      if (last && sec <= last.s) return;
      const vals = new Map();
      if (tracked.size) {
        for (const [k, e] of snap.map) {
          let j = slots.get(k);
          if (j === undefined) { j = slotId.length; slots.set(k, j); slotId.push(e.id); }
          else slotId[j] = e.id;
        }
        for (const key of tracked) {
          const ki = BASE_KEYS.indexOf(key);
          const now = new Float64Array(slotId.length).fill(NaN);
          for (const [k, e] of snap.map) now[slots.get(k)] = val(e, ki);
          const was = last ? prev.get(key) : null;
          if (was) {
            const d = new Float32Array(slotId.length);
            for (let j = 0; j < was.length; j++) {
              const x = now[j] - was[j];
              if (x > 0) d[j] = x;
            }
            vals.set(key, d);
          }
          prev.set(key, now);
        }
      }
      // Seconds the feed skipped gain nothing (the gain lands on this second), so there is one
      // sample per second.
      if (last) for (let s = Math.max(last.s + 1, sec - SERIES_CAP); s < sec; s++) samples.push({s, vals: NO_VALS});
      samples.push({s: sec, vals});
      if (samples.length > SERIES_CAP + 1) samples.splice(0, samples.length - SERIES_CAP - 1);
    }

    function push(f) {
      cache = new Map();
      const state = f ? f.state : null;
      const fight = !!(f && f.fight);
      if (!fight) {
        if (prevState === "fight") addToSession();
        prevState = state;
        return;
      }
      const snap = snapOf(f);
      if (state === "fight" && (prevState !== "fight" || snap.ms < prevMs)) {
        addToSession();
        ring = []; cur = null; base = null; curAdded = false; clearSeries();
      }
      const newest = ring[ring.length - 1];
      if (newest && newest.ms === snap.ms) ring[ring.length - 1] = snap;
      else if (!newest || snap.ms > newest.ms) {
        // The newest goes once a later one arrives, unless it is its second's first.
        const before = ring[ring.length - 2];
        if (newest && before && secOf(before.ms) === secOf(newest.ms)) ring.pop();
        ring.push(snap);
      }
      let drop = -1;
      for (let i = 0; i < ring.length && ring[i].ms <= snap.ms - RING_MS; i++) drop = i;
      if (drop > 0) ring.splice(0, drop);
      if (state === "fight" || prevState === "fight") cur = snap;
      if (state === "fight") sample(snap);
      else if (prevState === "fight") addToSession();
      prevState = state; prevMs = snap.ms;
    }

    // A view's player: the fight keys, and its boons as the feed nests them (only boons with a
    // value), never below 0.
    const player = (id, v) => {
      const p = Object.assign({}, id);
      for (let i = 0; i < NK; i++) p[BASE_KEYS[i]] = Math.max(0, v[i]);
      return p;
    };
    const withRates = (players, seconds) => {
      for (const p of players) {
        p.dps = seconds > 0 ? p.damage / seconds : 0;
        p.hps = seconds > 0 ? (p.healing + p.barrier) / seconds : 0;
        p.bps = seconds > 0 ? p.barrier / seconds : 0;
      }
      return {players, seconds};
    };

    function viewLast(n) {
      const now = ring[ring.length - 1];
      if (!now) return {players: [], seconds: 0};
      const target = now.ms - n * 1000;
      let refIdx = -1;
      for (let i = ring.length - 1; i >= 0; i--) if (ring[i].ms <= target) { refIdx = i; break; }
      const ref = refIdx >= 0 ? ring[refIdx] : null;
      const out = [], d = new Float64Array(NK);
      for (const [k, e] of now.map) {
        let r = ref && ref.map.get(k);
        // Not at the reference (joined or came back): the first snapshot inside the span.
        if (!r) for (let i = refIdx + 1; i < ring.length; i++) { r = ring[i].map.get(k); if (r) break; }
        for (let i = 0; i < NF; i++) d[i] = e.v[i] - r.v[i];
        if (e.b && r.b) for (let i = 0; i < NB; i++) d[NF + i] = e.b[i] - r.b[i];
        else if (e.b || r.b) for (let i = NF; i < NK; i++) d[i] = val(e, i) - val(r, i);
        else d.fill(0, NF);
        out.push(player(e.id, d));
      }
      // The span is the time the reference covers: the ring keeps each second's first snapshot,
      // so it can be up to a second over N, and every rate divides by it. No snapshot N s back
      // (the ring started mid-fight, or the fight is younger): the time the ring covers.
      return withRates(out, ref ? (now.ms - ref.ms) / 1000 : Math.min(n, (now.ms - ring[0].ms) / 1000));
    }

    function viewSession() {
      const live = cur && !curAdded;
      const acc = new Map();
      for (const [k, s] of session) acc.set(k, {id: s.id, v: Float64Array.from(s.v)});
      if (live) for (const [k, e] of cur.map) {
        const b = base && base.map.get(k);
        let a = acc.get(k);
        if (!a) acc.set(k, a = {id: e.id, v: new Float64Array(NK)});
        a.id = e.id;
        for (let i = 0; i < NK; i++) a.v[i] += Math.max(0, val(e, i) - (b ? val(b, i) : 0));
      }
      const ms = sessionMs + (live ? Math.max(0, cur.ms - (base ? base.ms : 0)) : 0);
      return withRates([...acc.values()].map(a => player(a.id, a.v)), ms / 1000);
    }

    function view(span) {
      if (cache.has(span)) return cache.get(span);
      const m = /^last:(\d+)$/.exec(String(span));
      const v = span === "session" ? viewSession() : m ? viewLast(Number(m[1])) : null;
      cache.set(span, v);
      return v;
    }

    // The base keys open charts use, in order. Keys already tracked stay; new ones are added up
    // to CHART_KEYS, the rest are not tracked. Returns the tracked set.
    function track(keys) {
      const want = [...new Set([...(keys || [])].filter(k => BASE_KEYS.includes(k)))];
      const next = new Set(want.filter(k => tracked.has(k)));
      for (const k of want) if (next.size < CHART_KEYS) next.add(k);
      for (const k of tracked) if (!next.has(k)) {
        prev.delete(k);
        for (const s of samples) s.vals.delete(k);
        gen++;
      }
      tracked = next;
      return tracked;
    }

    // Per-second lines over "who" (whoFn picks from the players seen). keys: one entry per line,
    // a base key or an array of them (summed). memo: an object the caller keeps per window; while
    // keys, "who" and the history stay the same, only new seconds are added. The returned arrays
    // belong to memo: don't mutate them.
    function series(keys, whoFn, memo) {
      const groups = (keys || []).map(k => Array.isArray(k) ? k : [k]);
      const players = slotId.map(id => Object.assign({}, id));
      const kept = new Set(typeof whoFn === "function" ? whoFn(players) : players);
      const idx = [];
      players.forEach((p, j) => { if (kept.has(p)) idx.push(j); });
      const n = Math.max(0, samples.length - 1);
      const first = samples.length ? samples[0].s : 0, end = first + n;
      // Line value i: the gain at samples[i + 1], second first + i + 1.
      const at = (i, g) => {
        const vals = samples[i + 1].vals;
        let sum = 0;
        for (const key of g) {
          const d = vals.get(key);
          if (d) for (const j of idx) { const x = d[j]; if (x > 0) sum += x; }
        }
        return sum;
      };
      const m = memo && typeof memo === "object" ? memo : {};
      const sig = JSON.stringify(groups) + "|" + idx.join();
      if (m.values && m.gen === gen && m.sig === sig && m.first <= first && m.end <= end) {
        const drop = Math.min(first - m.first, m.end - m.first);
        if (drop > 0) for (const a of m.values) a.splice(0, drop);
        for (let s = Math.max(m.end, first) + 1; s <= end; s++) {
          const i = s - first - 1;
          m.values.forEach((a, g) => a.push(at(i, groups[g])));
        }
      } else {
        m.values = groups.map(g => {
          const a = new Array(n);
          for (let i = 0; i < n; i++) a[i] = at(i, g);
          return a;
        });
      }
      m.gen = gen; m.sig = sig; m.first = first; m.end = end;
      return {t0: first * 1000, step: 1000, values: m.values};
    }

    function bytes() {
      let n = 0;
      for (const s of ring) for (const e of s.map.values()) n += e.v.byteLength + (e.b ? e.b.byteLength : 0);
      n += session.size * NK * 8;
      for (const a of prev.values()) n += a.byteLength;
      for (const s of samples) for (const a of s.vals.values()) n += a.byteLength;
      return n;
    }

    return {
      push, view, track, series, bytes,
      isTracked: k => tracked.has(k),
      clear() { ring = []; clearSeries(); cache = new Map(); },
      clearSession() {
        cache = new Map();
        session = new Map(); sessionMs = 0;
        base = cur && !curAdded ? cur : null;
      },
    };
  }

  const blankSpec = id => normalizeSpec({}, id);

  // One key in a name field (the DLL forwards them while the field has focus): a character to
  // insert at the caret, or an editing key. done: "commit" (Enter), "cancel" (Escape) or null.
  // Characters are single UTF-16 units (the DLL drops the rest); the value stays <= NAME_MAX.
  const KEY_RE = /^[^\u0000-\u001f\u007f-\u009f\ud800-\udfff]$/;
  function applyKey(field, key) {
    const value = String(field.value);
    let caret = Math.max(0, Math.min(value.length, Math.floor(Number(field.caret)) || 0));
    const out = (v, c, done = null) => ({value: v, caret: c, done});
    switch (key) {
      case "Backspace": return caret ? out(value.slice(0, caret - 1) + value.slice(caret), caret - 1) : out(value, caret);
      case "Delete": return out(value.slice(0, caret) + value.slice(caret + 1), caret);
      case "ArrowLeft": return out(value, Math.max(0, caret - 1));
      case "ArrowRight": return out(value, Math.min(value.length, caret + 1));
      case "Home": return out(value, 0);
      case "End": return out(value, value.length);
      case "Enter": return out(value, caret, "commit");
      case "Escape": return out(value, caret, "cancel");
    }
    if (typeof key !== "string" || !KEY_RE.test(key) || value.length >= NAME_MAX) return out(value, caret);
    return out(value.slice(0, caret) + key + value.slice(caret), caret + 1);
  }

  // saved.names: a built-in window's own name, by window key (`ok(k)`: a built-in that takes one).
  // Trimmed and cut to NAME_MAX; empty means its usual name, so it isn't kept.
  function normalizeNames(names, ok) {
    const out = {};
    if (!names || typeof names !== "object" || Array.isArray(names)) return out;
    for (const [k, v] of Object.entries(names)) {
      if (!ok(k) || typeof v !== "string") continue;
      const n = v.trim().slice(0, NAME_MAX);
      if (n) out[k] = n;
    }
    return out;
  }

  // Copy window `fromKey`'s display settings (header/footer, width, fight state, and its view when
  // `cfg`) to window `toId` in saved. Deep copies; maps are replaced, not mutated, like the page does.
  function copyState(saved, fromKey, toId, opts) {
    const clone = v => JSON.parse(JSON.stringify(v));
    const maps = ["win", "width", "noFight"];
    if (opts && opts.cfg) maps.push("cfg");
    for (const m of maps) {
      const src = saved[m];
      if (!src || src[fromKey] === undefined) continue;
      saved[m] = Object.assign({}, src, {[toId]: clone(src[fromKey])});
    }
  }
  // Forget everything kept for window `id`, so a later window reusing the id starts fresh.
  function dropState(saved, id) {
    for (const m of ["pos", "cfg", "open", "win", "width", "noFight"]) {
      const src = saved[m];
      if (!src || !(id in src)) continue;
      const n = Object.assign({}, src);
      delete n[id];
      saved[m] = n;
    }
  }

  return {copyState, dropState, STATS, BASE_KEYS, FIGHT_KEYS, BOON_MEASURE_KEYS, CHART_KEYS, MAX_CUSTOM, MAX_STATS, NAME_MAX, SPANS, LOOKS, SQUAD_BOONS,
    MIN_COL, MAX_COL, ICON_COL, colId, shortName,
    filterWho, statValue, baseValue, computeRows, pageRows, normalizeSpec, normalizeAll, normalizeNames, migrateTables, specFromBuiltin, blankSpec, createHistory, applyKey,
    boonRate, formatBoon, boonBar, pctFrac, pctInk, PCT_CONTRAST, headText, headWidth, colWidth};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsCustom;
