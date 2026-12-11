// The theme editor's page: pure string building plus one `handle` reducer, shared by the hub
// (ui.js wires the DOM) and the dps.axi.link website. html(state, G) draws the whole page with the
// hub's markup helpers G (group, row, seg, tog, disc); sample(file) is the meter in the theme;
// handle(state, action) is the one place every control goes through.
//
// state: {file, tab, advanced: {colours, bars}, problems (the check's, kept by handle), note,
//   host: {publish, online, status: {version, waiting, late (waiting over a day), problems (the
//   Marketplace's)} of a theme published before}, busy: "save" | "open" | undefined (a host dialog is pending),
//   use (the windows wear another theme: a Use this theme button by the sample),
//   pick: the colour picker open on a swatch ({path: "<kind>|<path>", hex, h, s, l}),
//   text: the field being typed in ({id: "hex" | "name", value, caret, orig}),
//   keep: the bars' colours from before Colour by changed ({stops, blood, barOne, meBarColour}),
//   fixShort: Fix it left problems it couldn't fix}.
// Controls carry data-ted (the action kind), data-path, and data-v on buttons; sliders carry their
// value and a data-num. The wiring passes {kind, path, value}.
// Text fields are drawn, not <input>s (the game hands keys to the page one at a time): a click on
// one sends textStart; while state.text is set the wiring sends every key as {kind: "key", value}
// and a click outside the picker and the field as {kind: "blur"}. Colours are picked in the page
// (Servo hands <input type=color> to the host, which has no picker), so the website and the game
// share one picker.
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
  const FONTS = [["IBM Plex Sans", "Plex"], ["Lato", "Lato"], ["Cinzel", "Cinzel"], ["Fira Code", "Fira"], ["system", "System"]];
  // Numbers `set` turns into numbers; true/false keys (on value, off value).
  const NUMERIC = ["size", "rowHeight", "corners", "controlCorners", "border", "titleHeight", "titleSpacing",
    "titleScale", "look.opacity", "look.blur"];
  const BOOL = {caps: [true, undefined], nameEdge: [undefined, false]};
  // The list effects: how many colours at most, and the first colour's token when switched on.
  const LISTS = {"effects.windowLight": [1, "accent"], "effects.edgeGlow": [3, "accent"], "effects.titleSeam": [2, "accent"]};

  // "#rgb" / "#rrggbb" (the # optional) as "#rrggbb", else null.
  const parseHex = v => {
    const m = /^#?([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.exec(String(v).trim());
    if (!m) return null;
    const x = m[1].length === 3 ? [...m[1]].map(c => c + c).join("") : m[1];
    return "#" + x.toLowerCase();
  };
  // "#rrggbb" <-> [hue 0-360, saturation 0-100, lightness 0-100] (the picker's sliders).
  const hexHsl = h => { const [a, b, c] = E.toHsl(h); return [a, b * 100, c * 100]; };
  const hslHex = ([h, s, l]) => E.fromHsl(((Number(h) % 360) + 360) % 360, Math.max(0, Math.min(100, s)) / 100, Math.max(0, Math.min(100, l)) / 100);
  // The theme's own colours, once each, to pick from.
  const themeColours = file => [...new Set(Object.values(isObj(file.colours) ? file.colours : {}).map(hexOf))];
  // One key in a typed field: the value and caret after it, and done ("commit" on Enter, "cancel"
  // on Esc). Characters `ok` refuses and any past `max` are dropped.
  const KEY_RE = /^[^\u0000-\u001f\u007f-\u009f\ud800-\udfff]$/;
  function typeKey(t, key, max, ok) {
    const v = String(t.value), c = Math.max(0, Math.min(v.length, Number(t.caret) || 0));
    const out = (value, caret, done = null) => ({value, caret, done});
    switch (key) {
      case "Backspace": return c ? out(v.slice(0, c - 1) + v.slice(c), c - 1) : out(v, c);
      case "Delete": return out(v.slice(0, c) + v.slice(c + 1), c);
      case "ArrowLeft": return out(v, Math.max(0, c - 1));
      case "ArrowRight": return out(v, Math.min(v.length, c + 1));
      case "Home": return out(v, 0);
      case "End": return out(v, v.length);
      case "Enter": return out(v, c, "commit");
      case "Escape": return out(v, c, "cancel");
    }
    if (typeof key !== "string" || !KEY_RE.test(key) || !ok(key) || [...v].length >= max) return out(v, c);
    return out(v.slice(0, c) + key + v.slice(c), c + 1);
  }
  // A theme's name: 1-32 characters with no < or > (the check's rule), trimmed.
  const labelOk = v => [...v].length >= 1 && [...v].length <= 32 && !/[<>]/.test(v);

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
  // A colour: its swatch and hex; a click opens the picker under it.
  // bare: the colour alone, no hex (the class colours' chips).
  const swatch = (state, kind, path, value, tip, bare) => {
    const h = hexOf(value), id = kind + "|" + path, open = !!state.pick && state.pick.path === id;
    return `<span class="tswrap"><button class="tsw${open ? " on" : ""}${bare ? " bare" : ""}" data-ted="pick" data-path="${esc(id)}" data-v="${h}"` +
      `${tip ? ` data-tip="${esc(tip)}"` : ""}><i style="background:${h}"></i>${bare ? "" : `<code>${h}</code>`}</button>${open ? picker(state) : ""}</span>`;
  };
  // A typed field: shown as text (a click types in it), or with the caret while state.text is it.
  function field(state, id, value, o = {}) {
    const t = state.text && state.text.id === id ? state.text : null;
    if (!t) return `<span class="field${o.cls || ""}" data-ted="textStart" data-path="${id}"${o.tip ? ` data-tip="${esc(o.tip)}"` : ""}>` +
      `${esc(value)}</span>`;
    return `<span class="field focus${o.bad ? " bad" : ""}${o.cls || ""}" data-tedfield="${id}">${esc(t.value.slice(0, t.caret))}` +
      `<i class="caret"></i>${esc(t.value.slice(t.caret))}</span>`;
  }
  // The colour picker: the hex (typed), hue, saturation and lightness, and the theme's own colours.
  function picker(state) {
    const p = state.pick, t = state.text && state.text.id === "hex" ? state.text : null;
    const track = {h: "linear-gradient(to right,#ff0000,#ffff00,#00ff00,#00ffff,#0000ff,#ff00ff,#ff0000)",
      s: `linear-gradient(to right,${hslHex([p.h, 0, p.l])},${hslHex([p.h, 100, p.l])})`,
      l: `linear-gradient(to right,#000000,${hslHex([p.h, p.s, 50])},#ffffff)`};
    const sl = (k, label, max, step) => `<label class="tpkrow"><span>${label}</span><span class="tpksl"><i class="trk" data-k="${k}" ` +
      `style="background:${track[k]}"></i><input type="range" min="0" max="${max}" step="${step}" value="${+p[k].toFixed(2)}" data-num ` +
      `data-ted="hsl" data-path="${k}"></span></label>`;
    const own = themeColours(state.file);
    return `<div class="tpk"><div class="tpkhd"><i style="background:${p.hex}"></i>` +
      field(state, "hex", p.hex, {bad: !!t && !parseHex(t.value), cls: " tpkhex", tip: "type a colour like #7aa2f7"}) + `</div>` +
      sl("h", "Hue", 360, 1) + sl("s", "Saturation", 100, 0.5) + sl("l", "Lightness", 100, 0.5) +
      `<div class="tpkown">${own.map(c => `<button data-ted="pickHex" data-v="${c}" data-tip="${c}" style="background:${c}"></button>`).join("")}</div></div>`;
  }
  // A slider: the hub's look (a thin track filled with the accent and a white knob) drawn under the
  // native slider, which stays on top, unseen, for the dragging and the keys. --f: how far along, 0-1.
  const slide = (kind, path, min, max, step, value, label) => {
    const f = max > min ? Math.max(0, Math.min(1, (Number(value) - min) / (max - min))) : 0;
    return `<span class="tsl" style="--f:${+f.toFixed(3)}"><i class="tslt"><u></u></i><input type="range" min="${min}" max="${max}" ` +
      `step="${step}" value="${value}" data-num data-ted="${kind}" data-path="${esc(path)}"><b>${esc(label)}</b></span>`;
  };
  const btn = (act, label, o = {}) => `<button${o.primary ? ' class="primary"' : ""} data-ted="${act}"` +
    `${o.path ? ` data-path="${esc(o.path)}"` : ""}${o.value ? ` data-v="${esc(o.value)}"` : ""}${o.tip ? ` data-tip="${esc(o.tip)}"` : ""}${o.dis ? " disabled" : ""}>${esc(label)}</button>`;
  const seg = (G, opts, v, kind, path) => G.seg(opts, v, `data-ted="${kind}" data-path="${esc(path)}"`);
  const tog = (G, on, path) => G.tog(on, `data-ted="set" data-path="${esc(path)}" data-v="toggle"`);
  const pct = x => Math.round(x * 100) + "%";

  // ---- the tabs -------------------------------------------------------------------------------
  function colours(state, G) {
    const f = state.file, c = k => G.row(E.NAMES[k], swatch(state, "set", "colours." + k, colourOf(f, k)));
    const rows = ks => ks.map(c);
    const adv = G.disc({disc: state.advanced || {}}, "colours", "Advanced",
      G.group("Surfaces", rows(["bar", "raise", "raise-hi", "btn", "btn-hi", "line", "line-hi"])) +
      G.group("Accent", rows(["accent-hi", "accent-line", "accent-soft"])) + G.group("Other", rows(["tip"])),
      "every colour by its own name");
    const quick = `<div class="tquick"><p>Pick a background and an accent, and AxiDPS fills in the other 17 so everything ` +
      `stays readable.</p>${btn("fill", "Fill in the rest")}</div>`;
    return G.group("", [quick]) + G.group("Main", rows(["bg", "accent", "good", "bad"])) +
      G.group("Text", rows(["title", "text", "dim", "faint"])) + adv;
  }
  function bars(state, G) {
    const f = state.file, m = E.barModel(f), s = T.compile(f).s;
    const me = m.meBar || (m.colour === "gradient" ? "bright" : "same");
    const accent = colourOf(f, "accent");
    const colourRows = m.colour === "one" ? [G.row("Bar colour", swatch(state, "bars", "barOne", m.barOne || accent))]
      : m.colour === "gradient" ? ["Start", "Middle", "Bright end"].map((l, i) => G.row(l, swatch(state, "bars", "stop." + i, m.stops[i]))) : [];
    const cc = s.prof;
    // The nine class colours, three across.
    const chips = `<div class="tchips">${T.CLASSES.map((p, i) =>
      `<div class="tchip">${swatch(state, "set", "classColours." + p, cc[i + 1], cap(p), true)}<span>${esc(cap(p))}</span></div>`).join("")}</div>`;
    const adv = G.disc({disc: state.advanced || {}}, "bars", "Advanced",
      G.group("Class colours", [chips, G.row("Colour-blind friendly set", btn("colourBlind", "Use"),
        {sub: "Swaps in colours that stay apart for red-green colour blindness"})],
      "Class colours also tint names and the class edge, when those are on.", `<span class="tedhx">${btn("classReset", "Reset")}</span>`));
    return G.group("Bar colour", [
      G.row("Colour by", seg(G, [["class", "Class"], ["one", "One colour"], ["gradient", "Gradient"]], m.colour, "bars", "colour")),
      ...colourRows,
      G.row("Finish", seg(G, [["flat", "Flat"], ["glass", "Glass"]], m.finish, "bars", "finish")),
      G.row("Strength", slide("bars", "strength", 0.2, 1, 0.01, Math.min(1, Math.max(0.2, s.strength)).toFixed(2), pct(s.strength)),
        {sub: "How solid the bars are behind the text"}),
      G.row("Shape", seg(G, [["fill", "Behind name"], ["line", "Line"], ["row", "Whole row"]], s.rows, "set", "rows"),
        {sub: "What new windows start with. Players can still change it."})]) +
      G.group("Your row", [
        G.row("Your bar", seg(G, [["same", "Like others"], ["bright", "Brighter"], ["own", "Own colour"]], me, "bars", "meBar")),
        me === "own" ? G.row("Your colour", swatch(state, "bars", "meBarColour", m.meBarColour || colourOf(f, "accent-line"))) : ""]) + adv;
  }
  function names(state, G) {
    const f = state.file, e = isObj(f.effects) ? f.effects : {};
    return G.group("Names", [
      G.row("Name colour", seg(G, [["", "Text"], ["class", "Class"]], f.names === "class" ? "class" : "", "set", "names")),
      G.row("Your name", seg(G, [["", "Text"], ["accent", "Accent"], ["accent-hi", "Bright"], ["good", "Green"]],
        typeof f.meName === "string" ? f.meName : "", "set", "meName")),
      G.row("Class edge", tog(G, f.nameEdge !== false, "nameEdge"), {sub: "A thin class-colour line before each name"})]) +
      G.group("Icons", [
        G.row("Spec icons", seg(G, [["", "Colour"], ["bleach", "Grey"], ["hidden", "Hidden"]], e.icons || "", "set", "effects.icons"))]);
  }
  function title(state, G) {
    const f = state.file, s = T.compile(f).s;
    const seam = isObj(f.effects) && Array.isArray(f.effects.titleSeam) ? f.effects.titleSeam : null;
    return G.group("", [
      G.row("Style", seg(G, [["flat", "Flat"], ["fill", "Filled"], ["line", "Accent line"]], s.bar, "set", "titleBar")),
      G.row("Font", seg(G, [["", "Same"]].concat(FONTS), f.titleFont || "", "set", "titleFont")),
      G.row("Capitals", tog(G, f.caps === true, "caps")),
      G.row("Letter spacing", slide("set", "titleSpacing", 0, 0.4, 0.02, typeof f.titleSpacing === "number" ? f.titleSpacing : 0,
        (typeof f.titleSpacing === "number" ? f.titleSpacing : 0).toFixed(2) + " em")),
      G.row("Size", slide("set", "titleScale", 0.8, 1.4, 0.05, typeof f.titleScale === "number" ? f.titleScale : 1,
        pct(typeof f.titleScale === "number" ? f.titleScale : 1))),
      G.row("Height", slide("set", "titleHeight", 22, 40, 1, s.bh, s.bh + " px"))]) +
      G.group("Seam", [G.row("Short line under the name", (seam ? swatch(state, "set", "effects.titleSeam.0", seam[0]) +
        swatch(state, "set", "effects.titleSeam.1", seam[1] || colourOf(f, "line")) : "") + tog(G, !!seam, "effects.titleSeam"),
      {sub: "Two colours: the line, and the bar's bottom border"})]);
  }
  function shape(state, G) {
    const f = state.file, s = T.compile(f).s, look = isObj(f.look) ? f.look : {};
    const op = typeof look.opacity === "number" ? look.opacity : 0.94, bl = typeof look.blur === "number" ? look.blur : 1;
    return G.group("", [
      G.row("Font", seg(G, FONTS, f.font || "IBM Plex Sans", "set", "font")),
      G.row("Text size", slide("set", "size", 10, 15, 0.5, s.fs, s.fs + " px")),
      G.row("Row height", slide("set", "rowHeight", 16, 26, 1, s.rh, s.rh + " px")),
      G.row("Window corners", slide("set", "corners", 0, 16, 1, s.r, s.r + " px")),
      G.row("Button corners", slide("set", "controlCorners", 0, 10, 1, s.rs, s.rs + " px")),
      G.row("Border", seg(G, [[0, "None"], [1, "Thin"], [2, "Thick"]], s.bw, "set", "border"))]) +
      G.group("Starting look", [
        G.row("Transparency", slide("set", "look.opacity", 0.2, 1, 0.02, op, pct(op))),
        G.row("Blur behind", seg(G, [[0, "Off"], [1, "Soft"], [2, "Medium"], [3, "Strong"]], bl, "set", "look.blur"))], "",
      `<small>Players can change these on Appearance</small>`);
  }
  // A list effect (window light, edge glow): a switch and its colours.
  function effects(state, G) {
    const f = state.file, e = isObj(f.effects) ? f.effects : {};
    const light = isHex(e.windowLight) ? e.windowLight : null;
    const glow = Array.isArray(e.edgeGlow) ? e.edgeGlow : null;
    return G.group("", [
      G.row("Window light", (light ? swatch(state, "set", "effects.windowLight", light) : "") + tog(G, !!light, "effects.windowLight"),
        {sub: "A soft glow from the top of each window"}),
      G.row("Edge glow", (glow ? glow.map((c, i) => swatch(state, "set", "effects.edgeGlow." + i, c) +
        btn("set", "×", {path: "effects.edgeGlow." + i, value: "remove", tip: "Remove this colour"})).join("") +
        (glow.length < 3 ? btn("set", "+", {path: "effects.edgeGlow", value: "add", tip: "Add a colour"}) : "") : "") +
        tog(G, !!glow, "effects.edgeGlow"),
        {sub: "A short line along the bottom edge, up to 3 colours"})]);
  }
  const TAB_HTML = {colours, bars, names, title, shape, effects};

  // ---- the sample -----------------------------------------------------------------------------
  const ROWS = [["Morph", "Firebrand", 1, 1.24], ["Break", "Deadeye", 5, 1.12], ["Axi", "Chronomancer", 7, 1.02, true],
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
    const total = ROWS.reduce((n, r) => n + r[3], 0);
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
      `<div class="bar"><b>Damage</b><em>WvW · 1:42</em></div><table class="tsrows"><thead><tr><th class="r">#</th>` +
      `<th class="l">Name</th><th class="r">Damage</th></tr></thead><tbody>${rows}</tbody></table>` +
      `<div class="tsft"><span>Squad ${total.toFixed(2)}M</span><span class="good">+ 12 downs</span></div></div></div>`;
  }

  // ---- the page -------------------------------------------------------------------------------
  // A tick: the hub's Lucide check when G draws icons (G.icon), else the character.
  const tick = (G, ink) => (G && G.icon ? G.icon("check", 13, ink) : "✓");
  function check(state, problems, G) {
    if (!problems.length) return `<div class="tedcheck ok"><i class="dot"></i><b>Readable everywhere</b>` +
      `<small>${state.host && state.host.publish ? "Ready to publish." : "Ready to share."}</small></div>`;
    return `<div class="tedcheck bad"><ul>${problems.map(p => `<li>${esc(E.plain(p))}</li>`).join("")}</ul>` +
      (state.fixShort ? `<p class="gfoot tedshort">${esc("Fix it couldn't fix everything. Try a different background.")}</p>` : "") +
      btn("fix", "Fix it", {primary: true}) + `</div>`;
  }
  const problemsIn = state => (Array.isArray(state.problems) ? state.problems : problemsOf(state.file, state.packFonts));
  const pubWhy = (state, problems) => {
    const h = state.host || {};
    return !h.publish ? "" : problems.length ? E.plain(problems[0]) : h.online === false ? "You're offline." : "";
  };
  // Copy code, Save file… and Publish… (when the host can). The hub puts them in its title bar
  // (state.barOut), the website at the top of the side pane.
  function toolbar(state, problems) {
    const p = problems || problemsIn(state), h = state.host || {}, tip = pubWhy(state, p);
    const pub = h.publish ? btn("publish", "Publish…", {primary: true, dis: !!tip, tip}) : "";
    return `<div class="tedbar">${btn("copy", "Copy code")}${btn("save", "Save file…", {dis: !!state.busy})}${pub}</div>`;
  }
  // Under the check: why Publish can't (a disabled button shows no tip in every browser), and where a
  // theme published before is.
  function barNotes(state, problems) {
    const h = state.host || {}, tip = pubWhy(state, problems);
    let out = tip ? `<p class="gfoot tedwhy">${esc("Publish isn't available. " + tip)}</p>` : "";
    const s = h.publish && h.status;
    if (s && s.version) {
      const bad = s.waiting && Array.isArray(s.problems) && s.problems.length;
      const say = bad ? `The Marketplace found a problem with version ${s.version}: ${s.problems[0]}`
        : s.waiting && s.late ? "Not in the Marketplace yet after a day. Open the sheet to see why."
        : `Version ${s.version} is ${s.waiting ? "waiting for" : "in"} the Marketplace.`;
      out += `<p class="gfoot tedpub">${esc(say)}</p>`;
    }
    return out;
  }
  function html(state, G) {
    const tab = TAB_HTML[state.tab] ? state.tab : "colours";
    const problems = problemsIn(state);
    // state.use: the windows wear another theme, so only the sample shows the changes.
    const use = state.use ? `<p class="gfoot tedhint">Your windows use another theme. ${btn("use", "Use this theme")}</p>` : "";
    const strip = `<div class="seg ttabs" data-tabs>${TABS.map(([id, l]) =>
      `<button data-ted="tab" data-v="${id}"${id === tab ? ' class="on"' : ""}>${esc(l)}</button>`).join("")}</div>`;
    const name = G.group("", [G.row("Name", field(state, "name", state.file.label || state.file.id || "",
      {cls: " tedname", tip: "click to rename"}))]);
    // "your windows change too" only in the game, while the windows wear this theme (the website has none: use unset).
    const caption = `<div class="tedcap"><b>Live sample</b>${state.use === false ? "<span>your windows change too</span>" : ""}</div>`;
    // Two panes: the form (tabs over a scrolling list) and the side (the actions unless the host has
    // them, the sample, the check).
    return `<div class="ted"><div class="tedcols"><div class="tedleft">${strip}<div class="tedscroll">${name}` +
      `${state.note ? `<p class="gfoot tednote">${esc(state.note)}</p>` : ""}${TAB_HTML[tab](state, G)}</div></div>` +
      `<div class="tedside">${state.barOut ? "" : toolbar(state, problems)}` +
      `<div class="tedright">${caption}${sample(state.file)}${use}${check(state, problems, G)}${barNotes(state, problems)}</div></div></div></div>`;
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
  // The Bars tab's change, and the colours kept for later: switching Colour by (or Your row) away
  // and back brings the gradient stops, the bar colour and your row's colour back.
  function barsPath(file, path, value, keep) {
    const m = E.barModel(file), next = Object.assign({}, m, {stops: m.stops.slice()}), k = Object.assign({}, keep);
    if (m.colour === "gradient") Object.assign(k, {stops: m.stops.slice(), blood: isObj(file.blood) ? file.blood : null});
    if (m.colour === "one" && m.barOne) k.barOne = m.barOne;
    if (m.meBar === "own" && m.meBarColour) k.meBarColour = m.meBarColour;
    if (/^stop\.\d$/.test(path)) next.stops[Number(path.slice(5))] = String(value).toLowerCase();
    else if (path === "strength") next.strength = value === null || value === "" ? null : Number(value);
    else next[path] = value;
    const back = path === "colour" && value !== m.colour;
    if (back && value === "gradient" && k.stops) next.stops = k.stops.slice();
    if (back && value === "one") next.barOne = k.barOne || null;
    if (path === "meBar" && value === "own" && m.meBar !== "own" && k.meBarColour) next.meBarColour = k.meBarColour;
    let out = E.setBars(file, next);
    if (back && value === "gradient" && k.blood && isObj(out.blood) &&
      ["from", "to", "end"].every(x => String(k.blood[x]).toLowerCase() === out.blood[x])) out = Object.assign({}, out, {blood: k.blood});
    return {file: out, keep: k};
  }
  // The text being typed ends: a name is kept (commit) if it's a good one; the picker closes with its hex.
  function endText(next, commit) {
    const t = next.text;
    if (!t) return next;
    next.text = null;
    if (t.id === "hex") next.pick = null;
    if (t.id === "name" && commit) {
      const v = String(t.value).trim();
      if (labelOk(v) && v !== next.file.label) next.file = E.set(next.file, "label", v);
    }
    return next;
  }
  // The state after `action`, and whether the file changed.
  function handle(state, action) {
    const a = action || {}, f = state.file;
    let next = Object.assign({}, state);
    const apply = (kind, path, value) => {
      if (kind === "bars") { const r = barsPath(next.file, path, value, next.keep); next.file = r.file; next.keep = r.keep; }
      else next.file = E.normalize(setPath(next.file, path, value));
    };
    // The picker's colour: on its control, and in its sliders (unless a slider moved) and hex field
    // (unless it is being typed).
    const pickTo = hex => {
      const [h, s, l] = hexHsl(hex);
      next.pick = Object.assign({}, next.pick, {hex}, a.kind === "hsl" ? {} : {h, s, l});
      const bar = next.pick.path.indexOf("|");
      apply(next.pick.path.slice(0, bar), next.pick.path.slice(bar + 1), hex);
      if (a.kind !== "key" && next.text && next.text.id === "hex") next.text = {id: "hex", value: hex, caret: hex.length, orig: next.text.orig};
    };
    switch (a.kind) {
      case "tab": if (TAB_HTML[a.value]) next.tab = a.value; break;
      case "advanced": next.advanced = Object.assign({}, state.advanced, {[a.value]: !(state.advanced || {})[a.value]}); break;
      case "pop": next.popOpen = state.popOpen === a.value ? null : a.value; break;
      case "set": next.popOpen = null; apply("set", a.path, a.value); break;
      case "bars": apply("bars", a.path, a.value); break;
      case "fill": {
        const c = E.fillIn(a.value && a.value.bg || colourOf(f, "bg"), a.value && a.value.accent || colourOf(f, "accent"));
        next.file = E.normalize(Object.assign({}, f, {colours: c}));
        break;
      }
      case "fix": next.file = E.fixIt(f); break;
      case "classReset": next.file = E.normalize(E.set(f, a.path || "classColours", undefined)); break;
      case "colourBlind":
        next.file = E.normalize(E.set(f, "classColours", Object.fromEntries(T.CLASSES.map((p, i) => [p, E.COLOUR_BLIND[i]]))));
        break;
      // A whole file back (Undo after a bulk change).
      case "replace": if (isObj(a.value)) next.file = a.value; break;
      // A swatch: the picker opens on it (closes if it was open on it).
      case "pick": {
        const again = !!state.pick && state.pick.path === a.path;
        next = endText(next, true);
        next.pick = null;
        if (again || typeof a.path !== "string" || !a.path.includes("|")) break;
        const hex = hexOf(a.value), [h, s, l] = hexHsl(hex);
        Object.assign(next, {pick: {path: a.path, hex, h, s, l}, text: {id: "hex", value: hex, caret: hex.length, orig: hex}, popOpen: null});
        break;
      }
      case "hsl": {
        if (!next.pick || !["h", "s", "l"].includes(a.path) || !Number.isFinite(Number(a.value))) break;
        const p = Object.assign({}, next.pick, {[a.path]: Number(a.value)});
        next.pick = p;
        pickTo(hslHex([p.h, p.s, p.l]));
        break;
      }
      case "pickHex": { const hx = next.pick && parseHex(a.value); if (hx) pickTo(hx); break; }
      case "textStart": {
        if (a.path !== "name" || (state.text && state.text.id === "name")) break;
        next = endText(next, true);
        next.pick = null;
        const v = String(next.file.label || "");
        next.text = {id: "name", value: v, caret: v.length, orig: v};
        break;
      }
      case "key": {
        const t = next.text;
        if (!t) break;
        const hex = t.id === "hex";
        const r = typeKey(t, a.value, hex ? 7 : 32, hex ? c => /^[#0-9a-fA-F]$/.test(c) : c => c !== "<" && c !== ">");
        if (r.done) { next = endText(next, r.done === "commit"); break; }
        next.text = Object.assign({}, t, {value: r.value, caret: r.caret});
        // Applied as characters go in (not while deleting, which passes through #rgb on the way).
        const hx = hex && r.value.length > t.value.length && parseHex(r.value);
        if (hx) pickTo(hx);
        break;
      }
      // A click outside the picker and the field: the picker closes, a typed name is kept.
      case "blur": next = endText(next, true); next.pick = null; break;
      default: return {state: next, changed: false};
    }
    const changed = !same(next.file, f);
    if (changed || !Array.isArray(state.problems)) next.problems = problemsOf(next.file, state.packFonts);
    if (a.kind === "fix") next.fixShort = next.problems.length > 0;
    else if (changed) next.fixShort = false;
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

  // ---- Publish --------------------------------------------------------------------------------
  // The Publish sheet. pub: {theme, label, version, first, phase: "ask" | "run" | "error" |
  // "waiting" | "live", step, done: [steps], code: {user, url} | null, error, check: the
  // Marketplace's look at its pull request ({state: "open" | "merged" | "closed", checked, problems}),
  // late: waiting more than a day}.
  // Steps are the host's: signIn, repo, upload, marketplace (first versions only), waiting, live.
  const STEPS = [["signIn", "Sign in to GitHub"], ["repo", "Make the theme's page on GitHub"],
    ["upload", "Upload version "], ["marketplace", "Add it to the Marketplace"]];
  function publishSheet(pub, G) {
    const p = pub || {}, label = String(p.label || p.theme || ""), v = String(p.version || "");
    const done = Array.isArray(p.done) ? p.done : [];
    const phase = p.phase || "ask";
    const steps = STEPS.filter(([id]) => id !== "marketplace" || p.first).map(([id, l]) => {
      const cls = done.includes(id) || phase === "waiting" || phase === "live" ? "done"
        : phase === "ask" || id !== p.step ? "todo" : phase === "error" ? "bad" : "now";
      return `<li class="${cls}"><span class="k">${cls === "done" ? tick(G, "bg") : cls === "bad" ? "!" : ""}</span>${esc(id === "upload" ? l + v : l)}</li>`;
    }).join("");
    const b = (act, l, primary) => `<button${primary ? ' class="primary"' : ""} data-pub="${act}">${esc(l)}</button>`;
    let title = `Publish “${label}”`, lead = `Puts ${label} in the Marketplace for everyone. It shows under your GitHub name.`;
    let mid = "", acts = "", after = "";
    if (phase === "ask") {
      if (!p.first) { title = `Publish version ${v}?`; lead = `Everyone who has ${label} gets this version.`; }
      acts = b("close", "Cancel") + b("go", "Publish", true);
    } else if (phase === "run") {
      const c = p.code && p.step === "signIn" ? p.code : null;
      if (c) {
        mid = `<p class="pubhow">Enter this code on GitHub to let AxiDPS publish for you. Signing in lets AxiDPS change your ` +
          `public repositories on GitHub. To send a new theme to the Marketplace, it usually makes a copy of the Marketplace ` +
          `list on your account.</p><div class="pubcode">${esc(c.user)}</div>` +
          `<div class="pubcopy">${b("code", "Copy code and open GitHub", true)}</div>`;
      }
      acts = b("cancel", "Cancel");
    } else if (phase === "error") {
      mid = `<p class="puberr">${esc(p.error)}</p>`;
      acts = b("close", "Close") + b("go", "Try again", true);
    } else if (phase === "waiting") {
      title = "Waiting for the Marketplace";
      lead = p.late ? "Not in the Marketplace yet after a day." : "Usually live within an hour.";
      const k = p.check || {};
      if (k.state === "closed") mid = `<p class="puberr">The Marketplace didn't take this version. Change what it found, then publish again.</p>`;
      else if (k.state === "open" && !k.checked) mid = `<p class="pubhow">The Marketplace is checking the theme.</p>`;
      else if (k.state === "open" && Array.isArray(k.problems) && k.problems.length) {
        mid = `<div class="puberr"><p>The Marketplace found a problem. Change it, then publish again.</p>` +
          `<ul>${k.problems.map(x => `<li>${esc(x)}</li>`).join("")}</ul></div>`;
      }
      // Publish again only helps when the Marketplace said no or found something to change.
      const wrong = k.state === "closed" || (k.state === "open" && k.checked && Array.isArray(k.problems) && k.problems.length > 0);
      acts = (wrong ? b("again", "Publish again") : "") + b("close", "Close", true);
      if (wrong) after = `<p class="pubafter">Publishing again later updates it.</p>`;
    } else if (phase === "live") {
      title = "Live";
      lead = `${label} version ${v} is in the Marketplace.`;
      acts = b("close", "Close") + b("show", "Show in Marketplace", true);
    }
    return `<div class="scrim" data-pub="outside"><div class="sheet pubsheet"><h3>${esc(title)}</h3><p>${esc(lead)}</p>${mid}` +
      `<ol class="pubsteps">${steps}</ol>${after}<div class="acts">${acts}</div></div></div>`;
  }
  // The sheet after one of the host's reports ({theme, step, done, code, error}).
  function publishUpdate(pub, msg) {
    if (!pub || !msg || msg.theme !== pub.theme) return pub;
    const step = typeof msg.step === "string" ? msg.step : pub.step;
    const phase = msg.error ? "error" : step === "live" ? "live" : step === "waiting" ? "waiting" : "run";
    // The host may publish past the asked version (one that's out already): its version wins.
    const version = typeof msg.version === "string" && msg.version ? msg.version : pub.version;
    return Object.assign({}, pub, {phase, step, version, done: Array.isArray(msg.done) ? msg.done : [],
      code: msg.code && typeof msg.code === "object" ? msg.code : null, error: msg.error ? String(msg.error) : null});
  }
  // saved.myThemes[id]: {plugin, version, pr, waiting, next (a version being published, kept until
  // it's done, so trying again doesn't skip a number)}.
  const pubOf = (saved, id) => (saved && saved.myThemes && isObj(saved.myThemes[id]) ? saved.myThemes[id] : null);
  function nextVersion(saved, id) {
    const e = pubOf(saved, id);
    if (e && typeof e.next === "string") return e.next;
    return e && typeof e.version === "string" ? E.bumpPatch(e.version) : "1.0.0";
  }
  // A first publish adds the theme to the Marketplace list; until its pull request is in, every
  // try does that again.
  function firstPublish(saved, id) {
    const e = pubOf(saved, id);
    return !e || !e.plugin || !!(e.waiting && e.pr);
  }
  const verParts = v => String(v).split(/[.+-]/).slice(0, 3).map(Number);
  function verAtLeast(a, b) {
    const x = verParts(a), y = verParts(b);
    for (let i = 0; i < 3; i++) if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) > (y[i] || 0);
    return true;
  }
  // The store payload lists `plugin` at `version` or newer.
  function liveIn(store, plugin, version) {
    const list = store && Array.isArray(store.plugins) ? store.plugins : [];
    const c = list.find(x => x && x.id === plugin);
    return !!c && typeof c.version === "string" && verAtLeast(c.version, version);
  }

  return {html, toolbar, sample, handle, debounce, TABS, hexHsl, hslHex, parseHex, publishSheet, publishUpdate, nextVersion,
    firstPublish, liveIn};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsThemeEditor;
