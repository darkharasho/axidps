// The theme editor's page: pure string building plus one `handle` reducer, shared by the hub
// (ui.js wires the DOM) and the dps.axi.link website. html(state, G) draws the whole page with the
// hub's markup helpers G (group, row, seg, tog, disc); sample(file) is the meter in the theme;
// handle(state, action) is the one place every control goes through.
//
// state: {file, tab, advanced: {colours, bars}, problems (the check's, kept by handle), note,
//   host: {publish, online}, busy: "save" | "open" | undefined (a host dialog is pending),
//   use (the windows wear another theme: a Use this theme button by the sample)}.
// Controls carry data-ted (the action kind), data-path, and data-v on segmented buttons; sliders
// and colour inputs carry their value, sliders a data-num. The wiring passes {kind, path, value}.
// Plain browser JS; a global in the page, module.exports in Node.
const axidpsThemeEditor = (() => {
  const node = typeof require === "function";
  const T = node ? require("./themes.js") : axidpsThemes;
  const C = node ? require("./themecheck.js") : axidpsThemeCheck;
  const E = node ? require("./theme-edit.js") : axidpsThemeEdit;

  const esc = v => String(v == null ? "" : v).replace(/[&<>"']/g, c =>
    ({"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"})[c]);
  const isObj = v => !!v && typeof v === "object" && !Array.isArray(v);
  const isHex = v => typeof v === "string" && /^#[0-9a-fA-F]{6}$/.test(v);
  const cap = s => s.charAt(0).toUpperCase() + s.slice(1);
  const TABS = [["colours", "Colours"], ["bars", "Bars"], ["names", "Names"], ["title", "Title bar"],
    ["shape", "Shape"], ["effects", "Effects"]];
  const FONTS = [["IBM Plex Sans", "IBM Plex Sans"], ["Fira Code", "Fira Code"], ["Lato", "Lato"], ["Cinzel", "Cinzel"],
    ["system", "System"]];
  // Numbers `set` turns into numbers; true/false keys (on value, off value).
  const NUMERIC = ["size", "rowHeight", "corners", "controlCorners", "border", "titleHeight", "titleSpacing",
    "titleScale", "look.opacity", "look.blur"];
  const BOOL = {caps: [true, undefined], nameEdge: [undefined, false]};
  // The list effects: how many colours at most, and the first colour's token when switched on.
  const LISTS = {"effects.windowLight": [1, "accent"], "effects.edgeGlow": [3, "accent"], "effects.titleSeam": [2, "accent"]};

  const problemsOf = (file, packFonts) => {
    const r = C.check(JSON.stringify(file), packFonts || []);
    return r.ok ? [] : r.problems;
  };
  const colourOf = (file, k) => (file.colours && file.colours[k]) || "#000000";
  // "#rrggbb" for a swatch from a colour token (accent-soft is rgba).
  const hexOf = v => {
    if (isHex(v)) return v.toLowerCase();
    const m = /^rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/.exec(String(v));
    return m ? "#" + [m[1], m[2], m[3]].map(x => Number(x).toString(16).padStart(2, "0")).join("") : "#000000";
  };

  // ---- controls -------------------------------------------------------------------------------
  const swatch = (kind, path, value, tip) => {
    const h = hexOf(value);
    return `<label class="tsw"${tip ? ` data-tip="${esc(tip)}"` : ""}><input type="color" value="${h}" data-ted="${kind}" ` +
      `data-path="${esc(path)}"><i style="background:${h}"></i><code>${h}</code></label>`;
  };
  const slide = (kind, path, min, max, step, value, label) =>
    `<span class="tsl"><input type="range" min="${min}" max="${max}" step="${step}" value="${value}" data-num ` +
    `data-ted="${kind}" data-path="${esc(path)}"><b>${esc(label)}</b></span>`;
  const btn = (act, label, o = {}) => `<button${o.primary ? ' class="primary"' : ""} data-ted="${act}"` +
    `${o.path ? ` data-path="${esc(o.path)}"` : ""}${o.value ? ` data-v="${esc(o.value)}"` : ""}${o.tip ? ` data-tip="${esc(o.tip)}"` : ""}${o.dis ? " disabled" : ""}>${esc(label)}</button>`;
  // A long choice (the fonts) as the hub's pop-up menu, in a box the controls' handler reads.
  const pop = (G, state, opts, v, path) => `<div class="seg pop" data-ted="set" data-path="${esc(path)}">` +
    G.pop({popOpen: state.popOpen}, path, opts, v) + `</div>`;
  const seg = (G, opts, v, kind, path) => G.seg(opts, v, `data-ted="${kind}" data-path="${esc(path)}"`);
  const tog = (G, on, path) => G.tog(on, `data-ted="set" data-path="${esc(path)}" data-v="toggle"`);
  const pct = x => Math.round(x * 100) + "%";

  // ---- the tabs -------------------------------------------------------------------------------
  function colours(state, G) {
    const f = state.file, c = k => G.row(E.NAMES[k], swatch("set", "colours." + k, colourOf(f, k)));
    const rows = ks => ks.map(c);
    const adv = G.disc({disc: state.advanced || {}}, "colours", "Advanced",
      G.group("Surfaces", rows(["bar", "raise", "raise-hi", "btn", "btn-hi", "line", "line-hi"])) +
      G.group("Accent", rows(["accent-hi", "accent-line", "accent-soft"])) + G.group("Tooltip", rows(["tip"])));
    return `<p class="gfoot">Pick a background and an accent, and AxiDPS fills in the other 17 so everything stays readable.</p>` +
      `<div class="tedact">${btn("fill", "Fill in the rest", {primary: true})}</div>` +
      G.group("", rows(["bg", "accent", "good", "bad"])) + G.group("Text", rows(["title", "text", "dim", "faint"])) + adv;
  }
  function bars(state, G) {
    const f = state.file, m = E.barModel(f), s = T.compile(f).s;
    const me = m.meBar || (m.colour === "gradient" ? "bright" : "same");
    const accent = colourOf(f, "accent");
    const colourRows = m.colour === "one" ? [G.row("Bar colour", swatch("bars", "barOne", m.barOne || accent))]
      : m.colour === "gradient" ? ["Start", "Middle", "Bright end"].map((l, i) => G.row(l, swatch("bars", "stop." + i, m.stops[i]))) : [];
    const cc = s.prof;
    const classRows = T.CLASSES.map((p, i) => G.row(cap(p), swatch("set", "classColours." + p, cc[i + 1])));
    const adv = G.disc({disc: state.advanced || {}}, "bars", "Advanced",
      G.group("Class colours", classRows, "", `<span class="tedhx">${btn("classReset", "Reset")}</span>`) +
      G.group("", [G.row("Colour-blind friendly set", btn("colourBlind", "Use this set"),
        {sub: "Nine colours that stay apart for red-green colour blindness."})]));
    return G.group("", [
      G.row("Colour by", seg(G, [["class", "Class"], ["one", "One colour"], ["gradient", "Gradient"]], m.colour, "bars", "colour")),
      ...colourRows,
      G.row("Finish", seg(G, [["flat", "Flat"], ["glass", "Glass"]], m.finish, "bars", "finish")),
      G.row("Strength", slide("bars", "strength", 0.2, 1, 0.01, Math.min(1, Math.max(0.2, s.strength)).toFixed(2), pct(s.strength)),
        {sub: "How solid bars are behind text."}),
      G.row("Shape", seg(G, [["fill", "Behind name"], ["line", "Line"], ["row", "Whole row"]], s.rows, "set", "rows")),
      G.row("Your row", seg(G, [["same", "Like others"], ["bright", "Brighter"], ["own", "Own colour"]], me, "bars", "meBar") +
        (me === "own" ? swatch("bars", "meBarColour", m.meBarColour || colourOf(f, "accent-line")) : ""))]) + adv;
  }
  function names(state, G) {
    const f = state.file, e = isObj(f.effects) ? f.effects : {};
    return G.group("", [
      G.row("Name colour", seg(G, [["", "Text"], ["class", "Class"]], f.names === "class" ? "class" : "", "set", "names")),
      G.row("Your name", seg(G, [["", "Text"], ["accent", "Accent"], ["accent-hi", "Bright"], ["good", "Green"]],
        typeof f.meName === "string" ? f.meName : "", "set", "meName")),
      G.row("Class edge", tog(G, f.nameEdge !== false, "nameEdge")),
      G.row("Spec icons", seg(G, [["", "Colour"], ["bleach", "Grey"], ["hidden", "Hidden"]], e.icons || "", "set", "effects.icons"))]);
  }
  function title(state, G) {
    const f = state.file, s = T.compile(f).s;
    const seam = isObj(f.effects) && Array.isArray(f.effects.titleSeam) ? f.effects.titleSeam : null;
    return G.group("", [
      G.row("Style", seg(G, [["flat", "Flat"], ["fill", "Filled"], ["line", "Accent line"]], s.bar, "set", "titleBar")),
      G.row("Font", pop(G, state, [["", "Same as text"]].concat(FONTS), f.titleFont || "", "titleFont")),
      G.row("Capitals", tog(G, f.caps === true, "caps")),
      G.row("Letter spacing", slide("set", "titleSpacing", 0, 0.4, 0.02, typeof f.titleSpacing === "number" ? f.titleSpacing : 0,
        (typeof f.titleSpacing === "number" ? f.titleSpacing : 0).toFixed(2) + " em")),
      G.row("Size", slide("set", "titleScale", 0.8, 1.4, 0.05, typeof f.titleScale === "number" ? f.titleScale : 1,
        pct(typeof f.titleScale === "number" ? f.titleScale : 1))),
      G.row("Height", slide("set", "titleHeight", 22, 40, 1, s.bh, s.bh + " px")),
      G.row("Seam", tog(G, !!seam, "effects.titleSeam") + (seam ? swatch("set", "effects.titleSeam.0", seam[0]) +
        swatch("set", "effects.titleSeam.1", seam[1] || colourOf(f, "line")) : ""),
      {sub: "A short line under the window name."})]);
  }
  function shape(state, G) {
    const f = state.file, s = T.compile(f).s, look = isObj(f.look) ? f.look : {};
    const op = typeof look.opacity === "number" ? look.opacity : 0.94, bl = typeof look.blur === "number" ? look.blur : 1;
    return G.group("", [
      G.row("Font", pop(G, state, FONTS, f.font || "IBM Plex Sans", "font")),
      G.row("Text size", slide("set", "size", 10, 15, 0.5, s.fs, s.fs + " px")),
      G.row("Row height", slide("set", "rowHeight", 16, 26, 1, s.rh, s.rh + " px")),
      G.row("Window corners", slide("set", "corners", 0, 16, 1, s.r, s.r + " px")),
      G.row("Button corners", slide("set", "controlCorners", 0, 10, 1, s.rs, s.rs + " px")),
      G.row("Border", seg(G, [[0, "None"], [1, "Thin"], [2, "Thick"]], s.bw, "set", "border"))]) +
      G.group("Starting look", [
        G.row("Transparency", slide("set", "look.opacity", 0.2, 1, 0.02, op, pct(op)), {sub: "Players can still change it."}),
        G.row("Blur behind", slide("set", "look.blur", 0, 3, 1, bl, String(bl)))]);
  }
  // A list effect (window light, edge glow): a switch and its colours.
  function effects(state, G) {
    const f = state.file, e = isObj(f.effects) ? f.effects : {};
    const light = isHex(e.windowLight) ? e.windowLight : null;
    const glow = Array.isArray(e.edgeGlow) ? e.edgeGlow : null;
    return G.group("", [
      G.row("Window light", tog(G, !!light, "effects.windowLight") + (light ? swatch("set", "effects.windowLight", light) : ""),
        {sub: "A soft glow at the top of each window."}),
      G.row("Edge glow", tog(G, !!glow, "effects.edgeGlow") + (glow ? glow.map((c, i) => swatch("set", "effects.edgeGlow." + i, c) +
        btn("set", "×", {path: "effects.edgeGlow." + i, value: "remove", tip: "Remove this colour"})).join("") +
        (glow.length < 3 ? btn("set", "+", {path: "effects.edgeGlow", value: "add", tip: "Add a colour"}) : "") : ""),
        {sub: "A glow along the bottom edge of each window."})]);
  }
  const TAB_HTML = {colours, bars, names, title, shape, effects};

  // ---- the sample -----------------------------------------------------------------------------
  const ROWS = [["Kappa", "Firebrand", 1, 1.24], ["Break", "Deadeye", 5, 1.12], ["Axi", "Chronomancer", 7, 1.02, true],
    ["Shadoww", "Berserker", 2, 0.95], ["Larvy", "Reaper", 8, 0.86], ["Erik", "Soulbeast", 4, 0.78],
    ["Trail", "Scrapper", 3, 0.7], ["Pix", "Tempest", 6, 0.62], ["Vee", "Herald", 9, 0.55]];
  // The theme's variables for the sample, plus a reset of every effect variable the theme doesn't set
  // (and the text scale), so nothing of the player's live theme reaches it.
  function sampleVars(t) {
    const set = new Set(Object.keys(t.fx.vars));
    return T.scopeVars(t) + ";--title-scale:1;" + T.FX_VARS.filter(k => !set.has(k)).map(k => `${k}:initial`).join(";");
  }
  // The meter in the theme, drawn as the windows draw it: the real markup classes (td.name, img.spec,
  // --pc, tr.me), bars from rowBar, and the theme's fx classes on the window (index.html's .tsamp rules
  // mirror the body.fx-* ones).
  function sample(file) {
    const t = T.compile(file), s = t.s, style = s.rows, max = ROWS[0][3];
    const rows = ROWS.map(([name, spec, prof, v, me], i) => {
      const col = s.prof[prof], frac = Math.round((v / max) * 100), bar = T.rowBar(s, col, frac, style, !!me);
      const tr = style === "row" ? ` style="background:${esc(bar)}"` : "";
      const cell = style === "row" ? "none" : bar;
      return `<tr${me ? ' class="me"' : ""}${tr}><td class="r">${i + 1}</td>` +
        `<td class="l name" style="border-left-color:${col};--pc:${col};background:${esc(cell)}">` +
        `<img class="spec" src="icons/${encodeURIComponent(spec)}.png" alt="">${esc(name)}</td><td class="r">${v.toFixed(2)}M</td></tr>`;
    }).join("");
    return `<div class="mkpv big tedpv" style="${esc(sampleVars(t))}"><div class="pvwin tsamp tb-${s.bar}${s.caps ? " caps" : ""}` +
      `${t.fx.classes.length ? " " + t.fx.classes.join(" ") : ""}">` +
      `<div class="bar"><b>${esc(t.label)}</b></div><table class="tsrows"><tbody>${rows}</tbody></table></div></div>`;
  }

  // ---- the page -------------------------------------------------------------------------------
  function check(state, problems) {
    if (!problems.length) return `<div class="tedcheck"><span class="okay">✓ Easy to read</span></div>`;
    return `<div class="tedcheck bad"><ul>${problems.map(p => `<li>${esc(E.plain(p))}</li>`).join("")}</ul>` +
      btn("fix", "Fix it", {primary: true}) + `</div>`;
  }
  function toolbar(state, problems) {
    const h = state.host || {};
    let pub = "";
    if (h.publish) {
      const tip = problems.length ? E.plain(problems[0]) : h.online === false ? "You're offline." : "";
      pub = btn("publish", "Publish…", {dis: !!tip, tip});
    }
    return `<div class="tedbar">${btn("copy", "Copy code")}${btn("save", "Save file…", {dis: !!state.busy})}${pub}</div>`;
  }
  function html(state, G) {
    const tab = TAB_HTML[state.tab] ? state.tab : "colours";
    const problems = Array.isArray(state.problems) ? state.problems : problemsOf(state.file, state.packFonts);
    // state.use: the windows wear another theme, so only the sample shows the changes.
    const use = state.use ? `<p class="gfoot tedhint">Your windows use another theme. ${btn("use", "Use this theme")}</p>` : "";
    const strip = `<div class="seg ttabs" data-tabs>${TABS.map(([id, l]) =>
      `<button data-ted="tab" data-v="${id}"${id === tab ? ' class="on"' : ""}>${esc(l)}</button>`).join("")}</div>`;
    return `<div class="ted">${toolbar(state, problems)}<div class="tedcols"><div class="tedleft">${strip}` +
      `${state.note ? `<p class="gfoot tednote">${esc(state.note)}</p>` : ""}${TAB_HTML[tab](state, G)}</div>` +
      `<div class="tedright">${sample(state.file)}${use}${check(state, problems)}</div></div></div>`;
  }

  // ---- the reducer ----------------------------------------------------------------------------
  const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
  const lowHex = v => (isHex(v) ? v.toLowerCase() : v);
  // The file after `set` on `path`: bools and list effects (colours as arrays) have their own rules.
  function setPath(file, path, value, accent) {
    let v = value === "" ? undefined : value;
    if (NUMERIC.includes(path) && v !== undefined) v = Number(value);
    if (path === "colours.accent-soft" && isHex(v)) {
      const m = /,\s*([\d.]+)\s*\)\s*$/.exec(String(colourOf(file, "accent-soft")));
      const [r, g, b] = [1, 3, 5].map(i => parseInt(v.slice(i, i + 2), 16));
      v = `rgba(${r},${g},${b},${m ? m[1] : ".14"})`;
    }
    if (BOOL[path] && value === "toggle") {
      const on = file[path] === BOOL[path][0] || (BOOL[path][0] === undefined && file[path] !== BOOL[path][1]);
      return E.set(file, path, on ? BOOL[path][1] : BOOL[path][0]);
    }
    const m = /^(effects\.\w+?)(?:\.(\d))?$/.exec(path);
    if (m && LISTS[m[1]]) {
      const [max, first] = LISTS[m[1]], key = m[1].slice(8), cur = isObj(file.effects) ? file.effects[key] : undefined;
      const list = key === "windowLight" ? (cur ? [cur] : []) : Array.isArray(cur) ? cur.slice() : [];
      let out = list;
      if (value === "toggle") out = list.length ? [] : [lowHex(colourOf(file, first))];
      else if (value === "add") out = list.length < max ? list.concat(list[list.length - 1] || lowHex(colourOf(file, first))) : list;
      else if (value === "remove" && m[2] !== undefined) out = list.filter((_, i) => i !== Number(m[2]));
      else if (m[2] !== undefined && isHex(value)) { out = list.slice(); out[Math.min(Number(m[2]), out.length)] = lowHex(value); }
      else if (key === "windowLight" && isHex(value)) out = [lowHex(value)];
      return E.set(file, m[1], out.length ? (key === "windowLight" ? out[0] : out) : undefined);
    }
    if (path === "effects.icons" || path === "meName" || path === "names" || path === "titleFont") return E.set(file, path, v);
    return E.set(file, path, typeof v === "string" ? lowHex(v) : v);
  }
  function barsPath(file, path, value) {
    const m = E.barModel(file), next = Object.assign({}, m, {stops: m.stops.slice()});
    if (/^stop\.\d$/.test(path)) next.stops[Number(path.slice(5))] = String(value).toLowerCase();
    else if (path === "strength") next.strength = value === null || value === "" ? null : Number(value);
    else next[path] = value;
    if (path === "colour" && value === "one" && !next.barOne) next.barOne = null;
    return E.setBars(file, next);
  }
  // The state after `action`, and whether the file changed.
  function handle(state, action) {
    const a = action || {}, next = Object.assign({}, state), f = state.file;
    let file = f;
    switch (a.kind) {
      case "tab": if (TAB_HTML[a.value]) next.tab = a.value; return {state: next, changed: false};
      case "advanced": next.advanced = Object.assign({}, state.advanced, {[a.value]: !(state.advanced || {})[a.value]}); return {state: next, changed: false};
      case "pop": next.popOpen = state.popOpen === a.value ? null : a.value; return {state: next, changed: false};
      case "set": next.popOpen = null; file = E.normalize(setPath(f, a.path, a.value)); break;
      case "bars": file = barsPath(f, a.path, a.value); break;
      case "fill": {
        const c = E.fillIn(a.value && a.value.bg || colourOf(f, "bg"), a.value && a.value.accent || colourOf(f, "accent"));
        file = E.normalize(Object.assign({}, f, {colours: c}));
        break;
      }
      case "fix": file = E.fixIt(f); break;
      case "classReset": file = E.normalize(E.set(f, a.path || "classColours", undefined)); break;
      case "colourBlind":
        file = E.normalize(E.set(f, "classColours", Object.fromEntries(T.CLASSES.map((p, i) => [p, E.COLOUR_BLIND[i]]))));
        break;
      default: return {state: next, changed: false};
    }
    const changed = !same(file, f);
    next.file = file;
    if (changed || !Array.isArray(state.problems)) next.problems = problemsOf(file, state.packFonts);
    return {state: next, changed};
  }

  // fn(latest) `ms` after the last call; .flush() sends a pending call at once and cancels the
  // timer; .cancel() drops it; .pending() says whether one is waiting. `clock` ({now, set, clear}) is for tests.
  function debounce(fn, ms, clock) {
    const c = clock || {now: () => Date.now(), set: (f, t) => setTimeout(f, t), clear: t => clearTimeout(t)};
    let timer = null, has = false, last;
    const fire = () => { timer = null; if (!has) return; has = false; const v = last; last = undefined; fn(v); };
    const d = v => { last = v; has = true; if (timer) c.clear(timer); timer = c.set(fire, ms); };
    d.flush = () => { if (timer) { c.clear(timer); timer = null; } fire(); };
    d.pending = () => has;
    d.cancel = () => { if (timer) { c.clear(timer); timer = null; } has = false; last = undefined; };
    return d;
  }

  return {html, sample, handle, debounce, TABS};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsThemeEditor;
