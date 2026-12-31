// axidps in-game window manager and built-in windows. See index.html for the host contract.
"use strict";

// The helpers plugins get too (sdk/axidps.js, loaded before this file): number and time
// formatting, HTML escaping, profession colours.
const {fmt, esc, PROF} = axidpsKit;
// Rows a player table shows at most (Settings; any value up to a full squad), the rest by wheel.
const MAX_ROWS = 50;
function maxRows() { return Math.max(1, Math.min(MAX_ROWS, Math.round(Number(saved.rows) || 15))); }
// Text size (Settings): the meter windows' text as a factor of the theme's (1 = Normal). Compact
// mode is spacing only; rows, bars and widths follow both (sdk/axidps.js, axidpsText).
const textScale = () => axidpsText.size(saved.textSize) / 100;
// A table column's width, and a text-sized box's (a name column, a body, a chart), in px.
// Sizes in window `w` (its compact rows, Windows tab; else Settings' Compact windows).
const colW = (n, w) => axidpsText.col(n, textScale(), compactOf(w).rows);
const boxW = (n, w) => axidpsText.box(n, textScale(), compactOf(w).rows);
// colW's inverse: a column's width at Normal text from its width now (what spec.widths keep).
const colUnits = (px, w) => Math.round((px - (compactOf(w).rows ? 8 : 12)) / textScale() + 12);
// What a window's layout depends on besides its own content: its compact rows, its rank column
// and the text size.
const sizeKey = w => (compactOf(w).rows ? "c" : "") + (rankOn(w) ? "" : "n") + axidpsText.size(saved.textSize);
// A chart's label font, and its left (value labels) and bottom (time labels) margins, for the text size.
const chartFont = () => Math.round(10 * textScale() * 10) / 10 + "px " + theme.s.font;
const chartPads = () => [Math.round(40 * textScale()), Math.round(16 * textScale())];


// ---- themes --------------------------------------------------------------------------------

// A theme is a full style: every colour token index.html uses (the glyph and chart inks read them
// too), the shape and type (s), the look it starts with (opacity, blur), which the hub can change
// afterwards, and its effects (fx). The built-in themes are theme files (themes.js BUILTIN, the same
// JSON a content pack ships) compiled by axidpsThemes.compile:
//   s.font: CSS font stack (IBM Plex Sans, Fira Code and Lato are bundled in fonts/)
//   s.fs: font size, s.r: window corner radius, s.rs: control radius, s.bw: border width,
//   s.rh: table row height, s.bh: title bar height (px)
//   s.bar: title bar "fill" | "flat" (window colour) | "line" (accent underline)
//   s.rows: meter row bars "fill" (behind the name) | "line" (thin bar under it)
//   s.caps: uppercase titles and headers
//   s.tfont: the window names' font, when not s.font (Cinzel is bundled for this)
//   s.barColour ("class" | "one" | "gradient"), s.barOne, s.finish ("flat" | "glass"), s.strength,
//     s.meBar ("same" | "bright" | "own"), s.meBarColour: the row bar look in Full and Whole row
//     (themes.js rowBar); s.names ("text" | "class"); s.prof: the class colours, 0-9 (profCol)
//   fx: {classes, vars}, the theme's other touches (window light, edge glow, title seam, icon tint,
//     blood stops) as body classes and CSS variables for index.html's fx-* rules (applyTheme)
//   look: [opacity 0.2-1, backdrop blur 0-3]
const TOKENS = axidpsThemes.TOKENS;
// The tokens that are window surfaces: the opacity setting applies to them.
const SURFACES = ["bg", "bar", "raise", "raise-hi"];
const THEMES = axidpsThemes.BUILTIN.map(f => axidpsThemes.compile(f));
const OPACITY = [1, 0.9, 0.8, 0.7, 0.6, 0.5, 0.4, 0.3, 0.2];
const STEP = 100 / (OPACITY.length - 1); // each step's share of the slider width
const BLUR = ["Off", "Soft", "Medium", "Strong"];
let theme = THEMES[0];
// Content packs' fonts, as the host last sent them (axidps.packFonts: [{plugin, family, data}]),
// checked once on arrival (themes.js checkFonts). packFontGen counts the lists: the look sent to
// plugin frames is compared by it and the fonts' names, never by the font data itself.
let packFontList = [], packFontGen = 0;
// Every theme to pick from (themes.js allThemes): [{theme, pack: {id, name} | null}], the built-ins
// first, then each enabled pack's. Made again when the plugin list or the pack fonts change.
let themeList = null, themeListOf = [];
// My themes, as the host last sent them (axidps.myThemes: [{file, problems}]); a new list each time.
let myThemeList = [];
function allThemes() {
  if (!themeList || themeListOf[0] !== pluginHost.list || themeListOf[1] !== packFontList || themeListOf[2] !== myThemeList) {
    themeList = axidpsThemes.allThemes(pluginHost.list, packFontList, myThemeList);
    themeListOf = [pluginHost.list, packFontList, myThemeList];
  }
  return themeList;
}
// A saved theme id as it is kept: a built-in's, or a pack's ("<pluginId>/<themeId>") even while
// that pack is off or gone, so its theme comes back with it, or a My theme's ("my/<id>"). Anything
// else is Midnight.
const savedThemeId = id => typeof id === "string" &&
  (THEMES.some(t => t.id === id) || /^([a-z0-9.-]{3,48}|my)\/[a-z0-9-]{1,32}$/.test(id)) ? id : THEMES[0].id;
// The token values applyTheme last set on :root (opacity applied); plugin frames get the same.
let lookTokens = {};
// A theme token's value, e.g. T("accent").
function T(k) { return theme.t[TOKENS.indexOf(k)]; }
// "#rrggbb" at opacity a, as rgba().
function alpha(hex, a) {
  if (a >= 1 || hex[0] !== "#") return hex;
  const n = parseInt(hex.slice(1), 16);
  return `rgba(${n >> 16},${(n >> 8) & 255},${n & 255},${a})`;
}
// Apply the saved theme and look (saved.theme, saved.opacity, saved.blur). A pack theme whose pack
// is off or gone draws as Midnight; saved.theme stays, for when the pack is back.
function applyTheme() {
  theme = axidpsThemes.resolveTheme(saved.theme, pluginHost.list, packFontList, myThemeList);
  const op = Math.max(0.2, Math.min(1, Number(saved.opacity) || 1));
  const root = document.documentElement.style;
  lookTokens = {};
  TOKENS.forEach((k, i) => {
    lookTokens[k] = SURFACES.includes(k) ? alpha(theme.t[i], op) : theme.t[i];
    root.setProperty("--" + k, lookTokens[k]);
  });
  const st = theme.s;
  root.setProperty("--font", st.font);
  for (const k of ["fs", "rs", "bw", "rh", "bh"]) root.setProperty("--" + k, st[k] + "px");
  root.setProperty("--r", cornerR() + "px");
  // The same as --th-*, for what the hub shows in the theme's look (Appearance's sample): inside the
  // hub the plain names are the hub's own colours.
  TOKENS.forEach(k => root.setProperty("--th-" + k, lookTokens[k]));
  root.setProperty("--th-font", st.font);
  for (const k of ["fs", "rs", "bw"]) root.setProperty("--th-" + k, st[k] + "px");
  root.setProperty("--th-r", cornerR() + "px");
  applyText();
  // The hub stays readable whatever the windows' opacity.
  root.setProperty("--bg-modal", alpha(T("bg"), Math.max(op, 0.9)));
  root.setProperty("--nav-modal", alpha(T("raise"), Math.max(op, 0.9)));
  const b = document.body.classList;
  b.toggle("bar-flat", st.bar === "flat");
  b.toggle("bar-line", st.bar === "line");
  b.toggle("caps", !!st.caps);
  // The theme's effects, the last theme's cleared.
  axidpsThemes.applyFx(theme.fx, document.body, root);
  root.setProperty("--tfont", st.tfont || st.font);
  // Fonts load asynchronously: lay out and report again once they have (the last call's two only:
  // the theme editor applies the theme on every frame of a drag).
  clearTimeout(fontRender[0]); clearTimeout(fontRender[1]);
  fontRender = [setTimeout(renderAll, 300), setTimeout(renderAll, 1500)];
}
let fontRender = [0, 0];
// The text size and compact mode for the meter windows (index.html: `.win:not(.bare)` reads these;
// the hub, Arrange's banner and the axidps button are bare and keep their sizes).
let appliedText = "";
// Both sizes are set (--m-* normal, --mc-* compact): each window picks its own per part (.c-head,
// .c-foot, .c-rows; compactOf).
function applyText() {
  const s = textScale(), t = titleScale();
  const sizes = [false, true].map(c => {
    const m = axidpsText.metrics(theme.s, s, c);
    // A larger window name makes room for itself in the title bar.
    m.bh = Math.max(m.bh, Math.ceil(((theme.s && theme.s.fs) || 12) * s * t * 1.3) + (c ? 6 : 10));
    return m;
  });
  const key = JSON.stringify([s, sizes, t]);
  if (key === appliedText) return;
  appliedText = key;
  const root = document.documentElement.style;
  root.setProperty("--text-scale", String(s));
  root.setProperty("--title-scale", String(t));
  for (const k of ["rh", "bh", "hh", "fh", "tbh"]) {
    root.setProperty("--m-" + k, sizes[0][k] + "px");
    root.setProperty("--mc-" + k, sizes[1][k] + "px");
  }
}
// The window corner radius (Options > Look > Corners): the theme's unless one is picked.
const CORNERS = [["theme", "Theme"], [0, "Square"], [4, "Slight"], [8, "Round"], [14, "Rounder"]];
const cornerR = () => Number.isFinite(saved.corners) ? saved.corners : theme.s.r;
// The bar behind each player's name (Options > Look > Row bars), picked per theme: saved.rowBars
// maps a theme id to "fill", "line" or "row" (the bar behind the whole row). A theme nobody picked
// for draws its own (Glass, Terminal and Frost draw a thin line under the name).
const ROW_BARS = [["fill", "Full"], ["line", "Line"], ["row", "Whole row"]];
const rowStyle = () => saved.rowBars[theme.id] || theme.s.rows;
// Pick a theme: it brings its own look (corners too).
function pickTheme(id) {
  const t = (allThemes().find(e => e.theme.id === id) || allThemes()[0]).theme;
  Object.assign(saved, {theme: t.id, opacity: t.look[0], blur: t.look[1], corners: "theme"});
  applyTheme();
  save();
  renderAll();
  demoSync({theme: t.id});
}
// A plugin the store removed: when the theme in use was its, the default theme (the first) again.
function packRemoved(id) {
  if (typeof saved.theme === "string" && saved.theme.startsWith(id + "/")) pickTheme(THEMES[0].id);
}
// The browser demo only (no host): keep `?page=` / `?theme=` in the address up to date, so a reload
// on save (`axidps plugin preview`) comes back to the same view, and tell the workbench around it
// (workbench.html) what changed. `vals`: {page, theme}.
// Where the demo's messages to the workbench may go: its own origin; any, from a file (no origin).
const demoTarget = () => (location.protocol === "file:" ? "*" : location.origin);
function demoSync(vals) {
  // (Not HOSTED itself: this can run before that line has.)
  if (/(?:^#|&)t=[0-9a-f]+/.test(location.hash) || !/(?:^\?|&)demo(?:[&=]|$)/.test(location.search)) return;
  const q = new URLSearchParams(location.search);
  for (const [k, v] of Object.entries(vals)) if (v) q.set(k, v);
  history.replaceState(null, "", "?" + q.toString().replace(/=(?=&|$)/g, ""));
  if (window.parent !== window) window.parent.postMessage({axidpsDemo: vals}, demoTarget());
}
// The backdrop blur to ask the DLL for (none behind opaque windows).
function blurLevel() {
  return (Number(saved.opacity) || 1) < 1 ? Math.max(0, Math.min(3, saved.blur | 0)) : 0;
}

// Glyphs from the axi design language (axi-design/icons, rule 12): 24 canvas, 3px stroke,
// mitered, butt caps, 0/45/90 degree angles, no curves. "chart" is drawn here to the same rules.
const GLYPHS = {
  chart: ["M5.5 20.5 L5.5 13.5", "M12 20.5 L12 8.5", "M18.5 20.5 L18.5 3.5"],
  users: ["M9 2.5 L13 6.5 L9 10.5 L5 6.5 Z", "M1.5 20.5 L1.5 18.5 L5.5 14.5 L12.5 14.5 L16.5 18.5 L16.5 20.5",
    "M17 5.5 L20 8.5 L17 11.5", "M17 14.5 L19.5 14.5 L22.5 17.5 L22.5 20.5"],
  shield: ["M5.5 3.5 L18.5 3.5 L18.5 14.5 L12 21 L5.5 14.5 Z"],
  swords: ["M3.5 6.5 L16.5 19.5", "M20.5 6.5 L7.5 19.5", "M12.5 18.5 L15.5 15.5", "M8.5 15.5 L11.5 18.5"],
  activity: ["M2.5 12 L6 12 L9.5 15.5 L15.5 9.5 L18 12 L21.5 12"],
  "maximize-2": ["M14.5 3.5 L20.5 3.5 L20.5 9.5", "M9.5 20.5 L3.5 20.5 L3.5 14.5", "M20.5 3.5 L3.5 20.5"],
  "trash-2": ["M2.5 6.5 L21.5 6.5", "M5.5 6.5 L5.5 21.5 L18.5 21.5 L18.5 6.5", "M9.5 6.5 L9.5 2.5 L14.5 2.5 L14.5 6.5"],
  x: ["M5.5 5.5 L18.5 18.5", "M18.5 5.5 L5.5 18.5"],
  grid: ["M3.5 3.5 L10.5 3.5 L10.5 10.5 L3.5 10.5 Z", "M13.5 3.5 L20.5 3.5 L20.5 10.5 L13.5 10.5 Z",
    "M3.5 13.5 L10.5 13.5 L10.5 20.5 L3.5 20.5 Z", "M13.5 13.5 L20.5 13.5 L20.5 20.5 L13.5 20.5 Z"],
  layers: ["M12 3.5 L20.5 8 L12 12.5 L3.5 8 Z", "M3.5 12.5 L12 17 L20.5 12.5", "M3.5 16.5 L12 21 L20.5 16.5"],
  sliders: ["M3.5 6.5 L20.5 6.5", "M3.5 17.5 L20.5 17.5", "M8.5 3.5 L8.5 9.5", "M15.5 14.5 L15.5 20.5"],
  plug: ["M8.5 2.5 L8.5 7.5", "M15.5 2.5 L15.5 7.5", "M4.5 7.5 L19.5 7.5 L19.5 12.5 L14.5 17.5 L9.5 17.5 L4.5 12.5 Z",
    "M12 17.5 L12 21.5"],
  download: ["M12 2.5 L12 15.5", "M6.5 10 L12 15.5 L17.5 10", "M3.5 20.5 L20.5 20.5"],
  columns: ["M3.5 3.5 L20.5 3.5 L20.5 20.5 L3.5 20.5 Z", "M9.5 3.5 L9.5 20.5", "M14.5 3.5 L14.5 20.5"],
  plus: ["M12 3.5 L12 20.5", "M3.5 12 L20.5 12"],
  history: ["M12 2.5 L21.5 12 L12 21.5 L2.5 12 Z", "M12 7.5 L12 12 L15 15"],
  "chev-l": ["M15 4.5 L7.5 12 L15 19.5"],
  "chev-r": ["M9 4.5 L16.5 12 L9 19.5"],
  list: ["M3.5 6.5 L20.5 6.5", "M3.5 12 L20.5 12", "M3.5 17.5 L20.5 17.5"],
  alert: ["M12 3 L21.5 20.5 L2.5 20.5 Z", "M12 9 L12 14.5", "M12 16.5 L12 18.5"],
  // The hub's sidebar (Marketplace, Hotkeys, Notifications, Accounts) and its search field.
  search: ["M3.5 3.5 L14.5 3.5 L14.5 14.5 L3.5 14.5 Z", "M14.5 14.5 L20.5 20.5"],
  bag: ["M4.5 7.5 L19.5 7.5 L19.5 20.5 L4.5 20.5 Z", "M8.5 7.5 L8.5 3.5 L15.5 3.5 L15.5 7.5"],
  keyboard: ["M2.5 6.5 L21.5 6.5 L21.5 17.5 L2.5 17.5 Z", "M6 10 L8 10", "M11 10 L13 10", "M16 10 L18 10", "M7.5 14 L16.5 14"],
  bell: ["M6.5 16.5 L6.5 9.5 L10 6 L14 6 L17.5 9.5 L17.5 16.5", "M3.5 16.5 L20.5 16.5", "M10 20.5 L14 20.5"],
  key: ["M2.5 9.5 L9.5 9.5 L9.5 16.5 L2.5 16.5 Z", "M9.5 13 L21.5 13", "M17.5 13 L17.5 17.5", "M20.5 13 L20.5 16.5"],
};
// Glyphs are drawn on canvases, not inline SVG: Servo rasterises new SVG asynchronously, so the
// first frame after one is inserted paints its window white. A canvas draws synchronously.
// ink: a theme token name (dim, accent, ...), resolved when drawn, so a theme change repaints, or a
// "#rrggbb" colour. name "lucide:<icon>" draws a Lucide icon (icons-lucide.js), as the design mockup does,
// with strokes `weight` wide on its 24-unit grid (Lucide's own is 2).
function icon(name, size, ink = "dim", weight) {
  return `<canvas class="ico" data-g="${name}" data-ink="${ink}"${weight ? ` data-w="${Number(weight)}"` : ""}` +
    ` width="${size}" height="${size}"></canvas>`;
}
// The hub has its own colours (the design mockup's, index.html's .win[data-id="hub"]), whatever the
// theme: a token there is read from the page's style, not the theme.
function inkColour(cv, ink) {
  if (/^#[0-9a-f]{3,8}$/i.test(ink)) return ink;
  if (cv.closest('.win[data-id="hub"]')) {
    const v = getComputedStyle(cv).getPropertyValue("--" + ink).trim();
    if (v) return v;
  }
  return T(ink);
}
// Draw every glyph canvas under root whose glyph or ink changed.
function paintIcons(root) {
  root.querySelectorAll("canvas.ico").forEach(cv => {
    const key = cv.dataset.g + cv.dataset.ink + theme.id;
    if (cv.dataset.drawn === key) return;
    cv.dataset.drawn = key;
    const g = cv.getContext("2d"), k = cv.width / 24;
    const colour = inkColour(cv, cv.dataset.ink);
    g.clearRect(0, 0, cv.width, cv.height);
    if (cv.dataset.g.startsWith("lucide:")) {
      axidpsLucide.draw(g, cv.dataset.g.slice(7), cv.width, colour, Number(cv.dataset.w) || 2);
      return;
    }
    if (!GLYPHS[cv.dataset.g]) return;
    g.save(); g.scale(k, k);
    g.strokeStyle = colour; g.lineWidth = 3; g.lineJoin = "miter"; g.lineCap = "butt";
    for (const d of GLYPHS[cv.dataset.g]) {
      g.beginPath();
      for (const [, op, x, y] of d.matchAll(/([MLZ])\s*(?:([-\d.]+)\s+([-\d.]+))?/g)) {
        if (op === "M") g.moveTo(+x, +y); else if (op === "L") g.lineTo(+x, +y); else g.closePath();
      }
      g.stroke();
    }
    g.restore();
  });
}

// ---- state ---------------------------------------------------------------------------------

// The settings search's anchor for a plugin setting (window fullId, setting key).
const pfAnchor = (fullId, key) => "pf:" + fullId + "/" + key;
// A plugin card's settings panel (pluginHost.panelModel): per window, the host's two window
// options and then the plugin's declared settings. Everything from the manifest goes through esc().
function plugPanel(sections, {winOpts = true} = {}) {
  const tog = on => `<span class="tog${on ? " on" : ""}"><i></i></span>`;
  const opt = (attrs, label, note, on) =>
    `<div class="opt" ${attrs}><div>${esc(label)}${note ? `<small>${esc(note)}</small>` : ""}</div>${tog(on)}</div>`;
  return `<div class="pset">` + sections.map(sec => {
    const full = `data-full="${esc(sec.fullId)}"`;
    return (sections.length > 1 ? `<h4>${esc(sec.title)}</h4>` : "") +
      (winOpts ? opt(`data-pwin="bar" ${full}`, "Title bar", "Shows while you arrange windows either way.", sec.opts.bar) +
        opt(`data-pwin="clear" ${full}`, "See-through background", "", sec.opts.clear) : "") +
      sec.fields.map(f => {
        const at = `${full} data-k="${esc(f.key)}"`, anchor = `data-anchor="${esc(pfAnchor(sec.fullId, f.key))}"`;
        if (f.type === "toggle") return opt(`data-ptog ${at} ${anchor}`, f.label, "", f.value === true);
        if (f.type === "choice") return `<div class="opt" ${anchor}><div>${esc(f.label)}</div><div class="seg" data-pseg ${at}>` +
          f.options.map(o => `<button data-v="${esc(o)}"${o === f.value ? ' class="on"' : ""}>${esc(o)}</button>`).join("") +
          `</div></div>`;
        return `<div class="opt" ${anchor}><div>${esc(f.label)}</div><div class="step" ${at}>` +
          `<button data-d="${-f.step}">&minus;</button><b>${esc(String(f.value))}</b>` +
          `<button data-d="${f.step}">+</button></div></div>`;
      }).join("");
  }).join("") + `</div>`;
}
// A click inside a settings panel: true if it was one (handled or not).
function plugSettingClick(e) {
  const t = e.target;
  if (!t.closest(".pset")) return false;
  const pw = t.closest("[data-pwin]");
  const sec = pw || t.closest("[data-k]");
  if (!sec) return true;
  const full = sec.dataset.full;
  const p = pluginHost.list.find(x => x && typeof x === "object" && full.startsWith(String(x.id) + "/"));
  const panel = p ? pluginHost.panelModel(p, saved).find(s => s.fullId === full) : null;
  if (!panel) return true;
  if (pw) {
    const name = pw.dataset.pwin;
    pluginHost.setWindowOpt(full, name, !panel.opts[name]);
  } else {
    const f = panel.fields.find(x => x.key === sec.dataset.k);
    if (!f) return true;
    if (f.type === "toggle") pluginHost.setSetting(full, f.key, !f.value);
    else if (f.type === "choice") {
      const b = t.closest("[data-v]");
      if (b) pluginHost.setSetting(full, f.key, b.dataset.v);
    } else {
      const b = t.closest("[data-d]");
      if (b) pluginHost.setSetting(full, f.key, f.value + Number(b.dataset.d));
    }
  }
  renderAll();
  return true;
}
// Holds the last fight up until a new one has numbers (hold.js).
const hold = axidpsHold.create();
// The extra meters core runs for windows that count something else in WvW (counts.js).
const counts = axidpsCounts.create();
const ui = {
  live: null,          // core's live feed
  popShown: {},        // plugin pop-ups their plugin showed (window.show), by window key
  mapOpen: false,      // the world map is open (the game feed): pop-ups stay hidden
  inWvw: true,         // on a WvW map or Armistice Bastion (the game feed; true until it says): Only in WvW windows show
  inPvp: false,        // in a PvP match (the game feed): Hide in PvP matches (at the profile limit) hides the windows
  mode: null,          // the game mode, "wvw" | "pvp" | "pve" (the game feed; null until it says): profiles switch by it
  combat: false,       // the player is in combat (the game feed): the first-run intro waits
  inWorld: false,      // the player is in the world (the game feed)
  cleared: false,      // Clear fight (hub): blank until the next fight starts
  footMore: false,     // Which totals (hub): every stat listed, not just the window's own
  screen: [2560, 1440],
  hubMoved: null,      // where the hub was dragged to (this session; null = centred), and when
  hubMovedAt: 0,
  popout: null,        // a plugin page popped out of the hub (session only): {fullId, moved: null | [x, y], anchor}
  popMovedAt: 0,       // when the popped hub was last dropped (its double-click), apart from the full hub's
  editing: false,      // the DLL's edit mode, as reported by the host
  editSeq: 0,          // our edit requests: odd = on, even = off
  arrangeHint: false,  // Arrange opened by the first-run intro: its banner says what to do
  session: {},         // open state of windows that always start closed (the hub, Details)
  detailFrom: "",      // the window whose player click opened Details (it sits beside it)
  update: null,        // the launcher's self-update status (host, from update-status.json)
  logDirCore: "",      // the folder core saves .zevtc logs to, from the live feed ("" until it says)
  zones: [],           // the game's own UI (host, from MumbleLink): [{id, label, x, y, w, h}]
  notice: "",          // the hub's Windows tab note (a window that could not open)
  clash: {on: 0, off: 0, can: false}, // addons stopping ours, and those turning off (host)
  addons: null,        // arcdps, Nexus and arcdps's plugins in the game folder, and their switches (host; axidpsHub.addonRows)
  addonsAsked: false,  // the host has been asked for them
  capRefused: false,   // a Show was turned down at the cap (the note stays until there is room)
  pub: null,           // the theme editor's Publish sheet while it's open (axidpsThemeEditor.publishSheet)
  ghLogin: undefined,  // who is signed in to GitHub (host): a login, null, or undefined until it says
  ghMsg: "",           // Accounts' note after signing out of GitHub
  text: null,          // the hub's focused name field: {id, value, caret, orig}; keys come from the DLL
  intro: null,         // the first-run intro while it runs: {timer, t0, at (held on that ms)}
};
// Persisted by the host in ~/.config/axidps/ui.json.
// pos/open/cfg are keyed by window key (w.key: a plugin window's full id `<plugin>/<window>`,
// else its id); plugins: {<plugin id>: {enabled, granted}}; dev: developer mode and devtools: its
// developer-tools server (the host reads both at start); pwin: {<plugin window full id>: {bar,
// clear}}, the host's own options for that window. myThemes: {<My theme id>: {plugin, version, pr,
// waiting, since (when it started waiting, ms), next}}, what Publish made of it (axidpsThemeEditor.nextVersion).
let saved = {v: 1, pos: {}, open: {}, cfg: {}, theme: "midnight", opacity: 0.94, blur: 1, rows: 15, core: {}, app: {},
  tables: [], custom: [], hideZones: false, compact: false, textSize: 100, plugins: {}, pwin: {}, dev: false, devtools: false, storeAutoUpdate: true, storeSort: "popular",
  merge: false, groups: [], snapGap: 6, fightAt: "foot", titles: true, titleSize: 100, titleAlign: "left", headAlign: "right", corners: "theme", rowBars: {}, width: {}, noFight: {}, names: {},
  // dragFree: on for a new install (testers kept trying to drag by the title bar); restore keeps
  // an existing install's choice, and one saved before it was on by default stays off.
  win: {}, dragFree: true, dragDetails: false, mapHide: true, pvpHide: false, trailClear: true, detailAt: "beside", noticeAt: "top", clickKeys: "", profiles: [], profile: "", profileHome: "", profileAuto: false,
  clashOk: [], introVersion: axidpsIntro.VERSION, pins: []};
// ---- each window's own display settings (Windows tab) ----
// saved.win: {<window key>: {rank: false (no rank numbers), foot: false (no footer), footKeys:
// [footer parts: "players" or stat keys], full: true (blank rows up to the row count), compact:
// {head, foot, rows} (each true/false; absent: Settings' Compact windows), bar: false (no title
// bar), clear: true (see-through), share: true (Dmg cells add their % share of the players counted),
// up: true (rows grow up: the bottom edge stays put, posOf), wvw: true/false (Only in WvW: hidden on
// other maps, wvwHidden; false only against a plugin window's manifest default), counts:
// "players"/"all" (what it counts in WvW, counts.js; absent: as Combat & logs), h: px (a fixed height: Fights)}}. Only
// what differs from the defaults is kept. Every option needs an entry in winopts.js too, or restore
// drops it.
const winSet = w => (w && saved.win && saved.win[w.key]) || {};
function setWin(w, patch) {
  const next = Object.assign({}, winSet(w), patch);
  for (const k of Object.keys(next)) if (next[k] === undefined) delete next[k];
  saved.win = Object.assign({}, saved.win);
  if (Object.keys(next).length) saved.win[w.key] = next; else delete saved.win[w.key];
  save(); renderAll();
}
const COMPACT_PARTS = [["head", "Title bar"], ["foot", "Footer"], ["rows", "Rows"]];
function compactOf(w) {
  const c = winSet(w).compact, all = !!saved.compact, out = {};
  for (const [k] of COMPACT_PARTS) out[k] = c && typeof c[k] === "boolean" ? c[k] : all;
  return out;
}
const rankOn = w => winSet(w).rank !== false;
const footOn = w => winSet(w).foot !== false;
const fullOn = w => winSet(w).full === true;
// Rows a table shows before it scrolls: its own (Rows before scroll, built-in tables), else
// Players per table. A custom window has its own (How many rows, spec.limit).
const rowsOf = w => winSet(w).rows || maxRows();
// Damage % share (tables with a Dmg column): `1.2M (9%)`, as arcdps's damage %.
const SHARE_W = 40;
const shareOn = w => !!(w && w.def && w.def.table && winSet(w).share === true && colsOf(w).includes("damage"));
// Normalized saved.win (restore): winopts.js.
const normalizeWin = axidpsWinOpts.normalize;
// The gap the DLL keeps between snapped windows (Options), in px.
const MAX_GAP = 32;
const snapGap = () => Math.max(0, Math.min(MAX_GAP, Math.round(Number(saved.snapGap ?? 6)) || 0));
// Window names (Options): their size as a share of the text size, and where they sit.
const TITLE_ALIGN = [["left", "Left"], ["center", "Centre"], ["right", "Right"]];
// Column headers (Options, beside the names' alignment): every table's, but the Name column's.
const HEAD_ALIGN = TITLE_ALIGN;
const FIGHT_AT = [["foot", "Footer light"], ["title", "Title text"]];
const titleScale = () => axidpsText.size(saved.titleSize) / 100;
// Where text size v sits along the text size slider, in %.
const TS_STEP = 5;
const tsPct = v => (v - axidpsText.MIN) / (axidpsText.MAX - axidpsText.MIN) * 100;
const wins = [];
// The live feed's history, for custom windows' spans other than "fight" and their charts
// (custom.js). Not `history`: that is the page's window.history.
const spanHistory = axidpsCustom.createHistory();
// Bumped when the chart history starts over (Clear fight, a new fight): charts compute again.
let chartGen = 0;

// Every page -> host message goes through `toHost`: the host puts a per-run token in the page URL's
// fragment, read once here and cleared, and accepts only messages prefixed with it. Plugin frames
// share this webview's console but cannot see the token, so they cannot forge host messages.
// Run by the host (it passes the token), else the browser demo.
const HOSTED = /(?:^#|&)t=[0-9a-f]+/.test(location.hash);
const toHost = (() => {
  const m = /(?:^#|&)t=([0-9a-f]+)/.exec(location.hash);
  const prefix = "axidps:" + (m ? m[1] : "") + ":";
  if (m) history.replaceState(null, "", location.pathname + location.search);
  return text => console.log(prefix + text);
})();
// The browser demo answers some messages itself (demoHost, set in the ?demo block); true when it did.
let demoHost = null;
function send(obj) { if (!HOSTED && demoHost && demoHost(obj)) return; toHost(JSON.stringify(obj)); }
// index.html?test (the harness): plugin windows' status and error counts go to the host log.
const TEST = /(?:^\?|&)test(?:[&=]|$)/.test(location.search);
// index.html?demo&onscreen (the workbench): each window drawn where the game would show it, not at
// its atlas spot, so the page looks like the screen. Never with a host (it cuts from the atlas).
const ON_SCREEN = !HOSTED && /(?:^\?|&)onscreen(?:[&=]|$)/.test(location.search);

let saveTimer = 0;
function save() {
  syncProfile();
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => send({save: saved}), 300);
}
// Save now (before the host restarts).
function saveNow() {
  syncProfile();
  clearTimeout(saveTimer);
  send({save: saved});
}
// Developer mode switches at the host's next start: save it, then tell the host, which restarts.
function setDev(on) {
  saved.dev = !!on;
  // Developer tools go off with developer mode, so turning it on again never starts them.
  if (!saved.dev) saved.devtools = false;
  saveNow();
  send({dev: saved.dev});
  renderAll();
}
// Developer tools (developer mode only) switch at the host's next start, as developer mode does.
// Off unless asked for: while Servo's developer-tools server runs, it keeps every script the page
// runs, and the host's calls carry the live and combat feeds, so the overlay grows all session.
function setDevtools(on) {
  saved.devtools = !!on;
  saveNow();
  send({devtools: saved.devtools});
  renderAll();
}

// ---- window profiles (Options > Profiles; profiles.js) ----------------------------------------
const PF = axidpsProfiles;
const normalizeProfiles = PF.normalize;
const activeProfile = () => (saved.profiles || []).find(p => p.id === saved.profile) || null;
// The active profile keeps up with the layout as it changes.
function syncProfile() {
  const p = activeProfile();
  if (p) p.layout = PF.snapshot(saved);
}
// Switch to profile `id`: its windows, places, widths and settings.
function switchProfile(id) {
  const p = (saved.profiles || []).find(x => x.id === id);
  if (!p || p.id === saved.profile) return;
  dropUndo(); // an Undo from the last profile would write into this one
  syncProfile(); // the one being left keeps its last changes
  PF.apply(saved, p);
  saved.profile = p.id;
  refit();
  for (const w of wins) { w.offset = 0; w.colKey = ""; w.layout = ""; w.drawn = ""; }
  save(); renderAll();
}
function newProfile() {
  const list = saved.profiles || [];
  const p = PF.create(list, saved, list.length ? "Profile" : "Main");
  if (!p) return;
  saved.profiles = list.concat(p);
  saved.profile = p.id;
  saved.profileHome = p.id;
  saved.profileAuto = false;
  save(); renderAll();
}
// Use (the Profiles page, or the toast's Undo): profile `id` by hand. It becomes the home profile
// to come back to, unless it lists a game mode (PF.useManually).
function useProfile(id) {
  switchProfile(id);
  if (saved.profile !== id) return;
  const r = PF.useManually(saved.profiles || [], id, saved.profileHome);
  saved.profileHome = r.home;
  saved.profileAuto = r.auto;
  save();
}
// Export: the profile as a code on the clipboard (the host answers profileCopied).
const MAX_CODE = 65536;
function exportProfile(id) {
  syncProfile();
  const code = PF.exportCode(saved, id);
  if (!code) return;
  if (code.length > MAX_CODE) { ui.pfMsg = "That profile is too big to copy."; renderAll(); return; }
  ui.copyFor = "profile";
  send({copyText: code});
}
// Import: the host reads the clipboard and answers profilePasted. It adds the profile (and its
// custom windows) without switching to it.
function importProfile(text) {
  if (typeof text !== "string" || !text.trim()) { ui.pfMsg = "There's no profile code on the clipboard. Copy one first."; renderAll(); return; }
  const C = axidpsCustom, r = PF.importCode(saved, text, C.MAX_CUSTOM);
  if (r.error) { ui.pfMsg = r.error; renderAll(); return; }
  for (const spec of r.custom) {
    C.dropState(saved, spec.id); // nothing left over from an earlier window with this id
    PF.dropId(saved, spec.id);   // (in the other profiles either)
    const n = C.normalizeSpec(spec, spec.id);
    if (n) saved.custom.push(n);
  }
  saved.cfg = Object.assign({}, saved.cfg, r.cfg);
  saved.profiles = (saved.profiles || []).concat(r.profile);
  ui.pfMsg = `Added ${r.profile.name}.`;
  syncCustom(); save(); renderAll();
}
function removeProfile(id) {
  saved.profiles = (saved.profiles || []).filter(p => p.id !== id);
  if (saved.profile === id) saved.profile = "";
  if (saved.profileHome === id) saved.profileHome = "";
  migratePvp(); // the room it frees may let Hide in PvP matches become a profile
  save(); renderAll();
}
// Hide in PvP matches (saved.pvpHide) becomes a PvP profile with no windows (PF.migratePvpHide).
// Waits for the plugin list, so plugin windows are closed in it too.
function migratePvp() {
  const keys = wins.filter(w => w !== hub && !w.def.session && !w.def.editOnly).map(w => w.key);
  if (!PF.migratePvpHide(saved, keys)) return false;
  ui.pfKey = ""; // the new profile may apply right away
  save(); renderAll();
  profileAuto();
  return true;
}
// The character being played (the feed's own row), for profiles that switch by character.
// "" while a past fight is shown (PF.liveChar).
const myChar = () => PF.liveChar(ui.live);
// Switch by character and game mode (PF.decide), once per change of either. Not while arranging:
// the change applies when arranging ends (edit(false) calls this again).
function profileAuto() {
  if (ui.editing) return;
  const char = myChar(), key = PF.autoKey(char, ui.mode);
  if (!key || key === ui.pfKey) return;
  ui.pfKey = key;
  const r = PF.decide(saved.profiles || [], {char, mode: ui.mode, active: saved.profile,
    home: saved.profileHome, auto: saved.profileAuto === true});
  if (!r) return;
  saved.profileHome = r.home;
  saved.profileAuto = r.auto;
  switchProfile(r.id);
  save();
}

// ---- window manager ------------------------------------------------------------------------

// def: {id, key (saved under; default id), title, open (default), editOnly, ed (interactive in edit mode),
//       bare (no title bar), session (always starts closed), modal (dims the game, takes all
//       input; a click outside or Esc closes it), fixed (always at its default spot),
//       tools: [{id, tip, label or icon (a Lucide name)}], cfg: defaults, at([sw, sh], el) -> default [x, y],
//       mount(w), render(w), tool(w, id), closed() (called as it is closed)}
function defineWindow(def) {
  const el = document.createElement("div");
  el.className = "win" + (def.ed ? " ed" : "") + (def.bare ? " bare" : "") + (def.modal ? " modal" : "") + (def.group ? " group" : "");
  el.dataset.id = def.id;
  const tools = (def.tools || []).map(t =>
    `<button data-tool="${t.id}" data-tip="${esc(t.tip)}">${t.icon ? icon(t.icon, 12, "dim") : esc(t.label)}</button>`).join("");
  el.innerHTML = (def.bare ? "" : `<div class="bar"><b>${esc(def.title)}</b><span class="state"></span>` +
    `<div class="tools">${tools}</div></div>`) + `<div class="body"></div><div class="tip"></div>` +
    `<div class="edit"><b>${esc(def.blurb ? def.blurb[0] : def.title)}</b><small>drag to move</small></div>`;
  toAtlas(el);
  const w = {def, el, id: def.id, key: def.key || def.id, bar: el.querySelector(".bar"), tools: el.querySelector(".tools"),
    state: el.querySelector(".state"), body: el.querySelector(".body"), tip: el.querySelector(".tip"),
    offset: 0};
  Object.defineProperty(w, "cfg", {get() {
    return saved.cfg[w.key] = Object.assign({}, def.cfg || {}, saved.cfg[w.key] || {});
  }});
  // Windows open and close only from the hub (Windows tab).
  el.querySelectorAll("[data-tool]").forEach(b => b.onclick = () => def.tool && def.tool(w, b.dataset.tool));
  if (def.mount) def.mount(w);
  paintIcons(el);
  wins.push(w);
  return w;
}
// Into the atlas, before the hub: the hub packs last, so opening it never pushes a window out of
// the atlas (it shrinks to the room left instead, `hubFitH`).
function toAtlas(el) {
  const atlas = document.getElementById("atlas");
  atlas.insertBefore(el, [...atlas.children].find(c => c !== el && c.classList.contains("modal")) || null);
  atlasSizes.observe(el);
}
// Each window keeps its own spot in the atlas while it fits there (atlas.js), so one window
// changing size moves no other. A size change reports at once, before the frame with it is
// painted: the host cuts each window out where the page last said it is.
const atlasSlots = new Map();
const atlasSizes = new ResizeObserver(() => report());
function packAtlas() {
  const els = [...document.getElementById("atlas").children].filter(el => !el.classList.contains("closed"));
  if (ON_SCREEN) {
    for (const el of els) {
      const w = wins.find(v => v.el === el);
      if (!w) continue;
      const [x, y] = posOf(w);
      el.style.left = Math.round(x) + "px";
      el.style.top = Math.round(y) + "px";
    }
    return;
  }
  const items = els.map(el => {
    const r = el.getBoundingClientRect();
    return {id: el, w: Math.ceil(r.width), h: Math.ceil(r.height), hub: el === hub.el};
  });
  const slots = axidpsAtlas.pack(items, atlasSlots, ATLAS, ATLAS, 4);
  atlasSlots.clear();
  for (const [el, s] of slots) {
    atlasSlots.set(el, s);
    if (el.style.left !== s.x + "px") el.style.left = s.x + "px";
    if (el.style.top !== s.y + "px") el.style.top = s.y + "px";
  }
}
function removeWindow(w) {
  dropUndo();
  w.el.remove();
  delete ui.popShown[w.key];
  const i = wins.indexOf(w);
  if (i >= 0) wins.splice(i, 1);
  if (!w.def.group) refit(); // the room it took is free: windows left out of the atlas get another try
}

// Open by the player's choice or the window's default, before the window cap.
function wantsOpen(w) {
  // The first-run intro (intro.js) is the only window while it runs, and only then.
  if (ui.intro || w.id === "intro") return !!ui.intro && w.id === "intro";
  if (w.def.editOnly) return ui.editing;
  // A plugin pop-up: its plugin shows it; the player's switch (saved.open) only allows it.
  if (w.def.popup) return pluginHost.popupOpen({shown: !!ui.popShown[w.key], on: saved.open[w.key] !== false,
    hub: isOpen(hub), editing: ui.editing, mapOpen: ui.mapOpen});
  if (w.def.session) return !!ui.session[w.id] && !ui.editing;
  const o = saved.open[w.key];
  return o === undefined ? !!w.def.open : o;
}
function isOpen(w) { return wantsOpen(w) && !w.overCap && !w.overAtlas; }
// The DLL's window table holds 16 windows. The hub and the Arrange window always get a slot (they
// are never refused, so the player can always reach the hub); every other window shares the rest.
const MAX_OPEN = 16;
const CAP = MAX_OPEN - 2;
// Pop-ups don't count: they show only while the hub and Arrange are closed, so the hub's slot is free.
const capped = w => !w.def.session && !w.def.editOnly && !w.inGroup && !w.def.popup;
// A plugin pop-up, as the Windows tab lists it: on unless the player switched it off.
const listedOpen = w => w.def.popup ? saved.open[w.key] !== false : isOpen(w);
// A pop-up's plugin shows or hides it (window.show/hide).
function setPopup(w, on) {
  // Switched off in the Windows tab: a show does nothing (and isn't kept for later).
  if (on && w && saved.open[w.key] === false) on = false;
  if (!w || !w.def.popup || !!ui.popShown[w.key] === !!on) return;
  ui.popShown[w.key] = !!on;
  // Gone, it frees its room in the atlas: a window it pushed out gets another try.
  if (!on) refit();
  renderAll();
}
const popupState = w => ({on: saved.open[w.key] !== false, shown: !!ui.popShown[w.key]});
// Windows open without a setOpen (defaults, a restored layout, plugin windows) past the cap count
// as closed, the later ones first, and the hub says so. The line is worked out again on every
// render, so it goes once nothing is held back (a window removed, a plugin off, a rescan).
function applyCap() {
  const over = pluginHost.overCap(wins.filter(capped), w => wantsOpen(w) && !w.overAtlas, CAP);
  for (const w of wins) w.overCap = over.includes(w);
  if (ui.capRefused && wins.filter(x => capped(x) && isOpen(x)).length < CAP) ui.capRefused = false;
  ui.notice = axidpsHub.notice({overCap: over.length, overAtlas: wins.some(w => w.overAtlas && wantsOpen(w)),
    refused: !!ui.capRefused, cap: CAP});
}
// The atlas (2048x2048, the shared frame's size) holds every open window side by side; a window
// that doesn't fit there can't be shown. Like the cap: the first window that falls outside counts
// as closed (the later ones move up into its place) and the hub says why; checked after each
// layout (`report`), and again from scratch when the player opens or closes a window or the plugin
// list changes.
const ATLAS = 2048;
function refit() {
  for (const w of wins) w.overAtlas = false;
}
const outside = w => {
  // Drawn at screen positions (wider than the atlas), nothing is in the atlas to overflow it.
  if (ON_SCREEN) return false;
  const r = w.el.getBoundingClientRect();
  return Math.floor(r.left) + Math.ceil(r.width) > ATLAS || Math.floor(r.top) + Math.ceil(r.height) > ATLAS;
};
function overflowing() {
  const shown = wins.filter(w => isOpen(w) && capped(w));
  const out = shown.find(outside);
  if (out || !isOpen(hub) || !outside(hub)) return out;
  // The hub is at its smallest and still doesn't fit below the rest: the last window gives way.
  const at = w => { const r = w.el.getBoundingClientRect(); return [r.top, r.left]; };
  return shown.sort((a, b) => at(b)[0] - at(a)[0] || at(b)[1] - at(a)[1])[0];
}
// The height the hub's page can take where it lands in the atlas (its border aside).
let hubFitH = 0;
function hubRoom() {
  const page = hub.el.querySelector(".hub");
  return ATLAS - Math.floor(hub.el.getBoundingClientRect().top) - (hub.el.offsetHeight - page.offsetHeight);
}
const hubSizeNow = sc => { const [w, h] = axidpsHub.hubSize(sc); return [w, hubFitH ? Math.min(h, hubFitH) : h]; };
// `how`: "player" (a click, a hotkey) or "auto" (axidps or a plugin opening it by itself: a toast,
// window.toggle), for the first-run intro (axidpsIntro.endOnOpen).
function setOpen(w, on, how = "player") {
  // The player opening a window during the tour ends it; after its first moments that counts as
  // seen (the tour's last caption says to open the hub), so it doesn't come back over it.
  const ends = on && ui.intro ? axidpsIntro.endOnOpen(how, introAt()) : null;
  if (ends) endIntro(ends);
  if (on && capped(w) && !isOpen(w) && wins.filter(x => capped(x) && isOpen(x)).length >= CAP) {
    ui.capRefused = true;
    renderAll();
    return;
  }
  ui.capRefused = false;
  refit();
  // The hub's plugin buttons (Update, Remove) need the store's view of each plugin.
  if (on && w.id === "hub") pluginHost.storeOpen();
  // Closed, the hub drops an open menu: it would keep taking the player's keys. Opened, it asks
  // again for what its page shows (as arriving there does).
  if (w === hub && !on) { ui.popout = null; hub.popOpen = null; tedSave.flush(); }
  if (w === hub && on && !isOpen(w) && w.nav) { hubPageAsk(w.nav.page); heroVisit(w.nav.page, true); }
  if (w === hub && on && !isOpen(w)) { pubRefresh(true); pubCheckAll(); }
  if (w.def.session) ui.session[w.id] = on;
  else { saved.open[w.key] = on; save(); }
  // Closed (by hand too): a plugin window opened beside another lets go of it first.
  if (!on && w.def.closed) w.def.closed();
  if (w.def.popup) {
    if (!on) delete ui.popShown[w.key];
    pluginHost.popupChanged(w);
  }
  renderAll();
  if (on) clearOthers(w);
  // The hub closed: a tour waiting for it may start now (the game feed only says when the game changes).
  if (w === hub && !on) introWhenReady();
}
// A window the player just opened that landed on another open window (its default spot, taken by
// a window they moved there) moves beside it, so it isn't hidden underneath. Measured once drawn.
function clearOthers(w) {
  if (!isOpen(w) || !movable().includes(w)) return;
  // A plugin window opened beside another (window.toggle) stays beside it, over whatever is there.
  if (w.def.beside && w.def.beside()) return;
  const others = movable().filter(o => o !== w && isOpen(o)).map(o => rectOf(o));
  const at = axidpsHub.openSpot(rectOf(w), others, ui.zones, ui.screen);
  if (!at) return;
  saved.pos[w.key] = at;
  save();
  renderAll();
}
// Pop a plugin's options page out: the hub shrinks to just that page, not modal, so the game stays
// in view and clickable. Its frame stays where it is, so the page never reloads.
function popOut(fullId) {
  ui.popout = {fullId, moved: null, anchor: null};
  const id = String(fullId).split("/")[0];
  if (hub.nav && hub.nav.page !== "plugin:" + id) hub.nav = axidpsHub.navGo(hub.nav, "plugin:" + id);
  renderAll();
  scheduleReport();
}
// Back to the full hub, on the same page.
// A plugin window's window.toggle named one of its hub pages: the hub opens on the plugin's page
// (not while arranging, as the hub's button does).
function openPluginHubPage(id) {
  if (ui.editing) return;
  ui.popout = null; // the full hub
  if (!isOpen(hub)) setOpen(hub, true);
  if (!hub.nav || hub.nav.page !== "plugin:" + id) hubGo(hub, "plugin:" + id);
  else renderAll();
}
function popIn() {
  ui.popout = null;
  renderAll();
  scheduleReport();
}
// The popped page went away (its plugin turned off, failed or removed), or the hub closed: back
// to the full hub.
function syncPopout() {
  if (!ui.popout) return;
  const pages = pluginHost.hubPages(pluginHost.list, saved, {hosted: HOSTED});
  if (!isOpen(hub) || !axidpsHub.popPage(pages, ui.popout.fullId)) ui.popout = null;
}
// saved.pos[key]: [x, y], the window's top left; or [x, y, "b"], y its bottom edge, for a window
// whose rows grow up (growsUp): it grows and shrinks upwards, its bottom staying put (winopts.js).
// A move saves the top left; report() turns it into the bottom edge (and back) as the option says.
function posOf(w) {
  if (w.def.fixed) return w.def.at(ui.screen, w.el);
  if (w.inGroup && groups.has(w.inGroup)) return memberPos(w);
  const p = saved.pos[w.key];
  if (axidpsWinOpts.posOk(p)) return axidpsWinOpts.topLeft(p, heightOf(w));
  return w.def.at ? w.def.at(ui.screen, w.el) : [80, 80];
}
// Its height on screen: as laid out, else (closed) as last reported.
const heightOf = w => w.el.offsetHeight || w.lastH || 0;
// Grows up (its page's Grows: Up): any window the player places, plugin windows too. A joined
// window grows up when every window in it does.
const growable = w => !!w && !w.def.fixed && !w.def.session && !w.def.bare && !w.def.group && !w.def.editOnly;
function growsUp(w) {
  if (!w || w.def.fixed || w.def.session) return false;
  if (w.def.group) {
    const ms = (w.cells || []).filter(x => !x.ghost).map(x => memberWin(x.k)).filter(Boolean);
    return ms.length > 0 && ms.every(m => growable(m) && winSet(m).up === true);
  }
  return growable(w) && winSet(w).up === true;
}
// Keeps `w`'s saved place in the form its option asks for (top left, or bottom edge), where it is
// on screen now. A window growing up that has no place yet takes its default spot's bottom edge.
// True if saved.pos changed.
function syncAnchor(w) {
  const up = growsUp(w);
  if (!axidpsWinOpts.reanchor(saved.pos[w.key], up)) return false;
  saved.pos[w.key] = axidpsWinOpts.placeFor(posOf(w), heightOf(w), up);
  return true;
}
// Default spot for a window next to the meter: `col` windows to the right (by the widths of
// `after`), `dy` below the meter's top; kept on screen.
function besideMeter(after, dy) {
  const m = wins.find(w => w.id === "meter");
  const [mx, my] = posOf(m);
  let x = mx + m.el.offsetWidth + 6;
  for (const id of after) { const w = wins.find(v => v.id === id); x += (w ? w.el.offsetWidth : 0) + 6; }
  const [sw, sh] = ui.screen;
  return [Math.max(0, Math.min(x, sw - 340)), Math.max(0, Math.min(my + dy, sh - 200))];
}
// ---- the game's own UI ----------------------------------------------------------------------

const overlap = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
function rectOf(w, at = posOf(w)) {
  return {x: at[0], y: at[1], w: w.el.offsetWidth, h: w.el.offsetHeight};
}
// The game UI areas an open window covers.
function covers(w) {
  if (!isOpen(w)) return [];
  const r = rectOf(w);
  return ui.zones.filter(z => overlap(r, z));
}
// Windows the player arranges (not the edit-mode tools or the hub).
const movable = () => wins.filter(w => !w.def.editOnly && !w.def.fixed && !w.def.session && !w.inGroup);
// Move `w` to the nearest spot that covers no game UI (and preferably no other window): next to
// each covered area, then next to the areas those spots cover. Returns false if none fits.
function unblock(w) {
  const r = rectOf(w), [sw, sh] = ui.screen;
  const fits = c => c.x >= 0 && c.y >= 0 && c.x + r.w <= sw && c.y + r.h <= sh;
  const around = c => ui.zones.filter(z => overlap(c, z)).flatMap(z => [
    {x: z.x - r.w, y: c.y}, {x: z.x + z.w, y: c.y}, {x: c.x, y: z.y - r.h}, {x: c.x, y: z.y + z.h}]
    .map(p => ({x: p.x, y: p.y, w: r.w, h: r.h})));
  let cand = around(r);
  cand = cand.concat(cand.flatMap(around));
  const others = movable().filter(o => o !== w && isOpen(o)).map(o => rectOf(o));
  const best = cand.filter(c => fits(c) && !ui.zones.some(z => overlap(c, z)))
    .map(c => [Math.hypot(c.x - r.x, c.y - r.y) + (others.some(o => overlap(c, o)) ? 1e5 : 0), c])
    .sort((a, b) => a[0] - b[0])[0];
  if (!best) return false;
  saved.pos[w.key] = [Math.round(best[1].x), Math.round(best[1].y)];
  return true;
}

// Ask the DLL to enter/leave edit mode: any change of editSeq with the wanted parity. Always a
// change, so a request the DLL missed (its first table after a restart) can be repeated.
function requestEdit(on) {
  if (ui.editing === on) return;
  ui.editSeq += (ui.editSeq & 1) === (on ? 1 : 0) ? 2 : 1;
  scheduleReport();
}

// A fight update changes the data windows, not the hub: the hub redraws then only when what it
// shows from the feed changed, or every few seconds for anything that went by without a render.
let liveOnly = false, hubLiveKey = "", hubLiveAt = 0;
const hubFeedKey = () => JSON.stringify([!!ui.live, ui.logDirCore, myChar()]);
function hubLiveDue() {
  const key = hubFeedKey(), now = Date.now();
  if (key === hubLiveKey && now - hubLiveAt < 5000) return false;
  hubLiveKey = key; hubLiveAt = now;
  return true;
}
function renderLive() {
  liveOnly = true;
  try { renderAll(); } finally { liveOnly = false; }
}
function renderAll() {
  if (!liveOnly) { hubLiveKey = hubFeedKey(); hubLiveAt = Date.now(); }
  syncPopout();
  // Plugin notices make way for the hub (they would take its window slot).
  if (ui.session.toasts && isOpen(hub)) ui.session.toasts = false;
  if (ui.text && !isOpen(hub)) endText(true); // the hub closed: keep what was typed
  // A plugin page's field: only while that page shows in the hub (keys come only then).
  if (ui.text && ui.text.plugin && (ui.popout || !pluginHost.typingShown())) endText(true);
  syncNames();
  layoutGroups();
  applyCap();
  syncMeters();
  document.body.classList.toggle("editing", ui.editing);
  document.body.classList.toggle("compact", !!saved.compact);
  document.body.classList.toggle("notitle", saved.titles === false);
  for (const [k] of TITLE_ALIGN) document.body.classList.toggle("title-" + k, (saved.titleAlign || "left") === k);
  for (const [k] of HEAD_ALIGN) document.body.classList.toggle("head-" + k, (saved.headAlign || "right") === k);
  applyText();
  hub.el.classList.toggle("moved", !!ui.hubMoved); // its Centre button
  hub.el.classList.toggle("popped", !!ui.popout);
  trackCharts();
  for (const w of wins) {
    const open = isOpen(w);
    w.el.classList.toggle("closed", !open);
    if (!w.def.bare) {
      const c = compactOf(w);
      for (const [k] of COMPACT_PARTS) w.el.classList.toggle("c-" + k, c[k]);
      w.el.classList.toggle("norank", !rankOn(w));
      w.el.classList.toggle("nofoot", !footOn(w));
      winLook(w);
    }
    if (open && w.def.render && !(liveOnly && w === hub && !hubLiveDue())) { w.def.render(w); fitWidth(w); paintIcons(w.el); }
  }
  toPlugins();
  scheduleReport();
}

// ---- what plugin frames follow ---------------------------------------------------------------

// The feed as a window sees it: Clear fight applied (cleared, no players or timeline).
function feedView() {
  const d = ui.live;
  if (!d) return null;
  if (!ui.cleared) return Object.assign({}, d, {cleared: false});
  return Object.assign({}, d, {cleared: true, players: [],
    timeline: {bucket_ms: (d.timeline && d.timeline.bucket_ms) || 1000, out: [], in: []}, healing: {out: [], in: []}});
}
// The theme and display settings (plugin `look`).
function lookOf() {
  // fonts: the pack fonts the theme uses, as data: URLs the frame adds as @font-face.
  return {theme: theme.id, tokens: Object.assign({}, lookTokens), style: Object.assign({}, theme.s),
    fonts: axidpsThemes.themeFonts(theme, packFontList), opacity: Math.max(0.2, Math.min(1, Number(saved.opacity) || 1)), compact: !!saved.compact, rows: maxRows(),
    textScale: textScale(), prof: theme.s.prof};
}
const sentToPlugins = {look: "", edit: false, live: undefined, cleared: false};
// A plugin window's fixed width and height (plugin-host fixedSize; 0 for Auto).
function fixedSize(fullId) {
  const w = wins.find(v => v.key === fullId);
  return w ? {w: widthOf(w), h: fixedH(w)} : {w: 0, h: 0};
}
// A plugin window's own rows and compact (plugin-host winLook), for windows with rows; else null.
function pluginWinLook(fullId) {
  const w = wins.find(v => v.key === fullId);
  return w && pluginRows(w) ? {rows: rowsOf(w), compact: compactOf(w).rows} : null;
}
// Forward what changed since the last render to the frames.
function toPlugins() {
  // Compared without the fonts' data (it can be a megabyte): their names and packFontGen stand for it.
  const s = sentToPlugins, l = lookOf(), fonts = l.fonts;
  // Each rows window's own rows and compact count too: changing one sends the look again.
  const rowLooks = wins.filter(pluginRows).map(w => [w.key, pluginWinLook(w.key)]);
  const look = JSON.stringify(Object.assign({}, l, {fonts: fonts.map(f => f.family)})) + "|" + packFontGen + "|" + JSON.stringify(rowLooks);
  if (look !== s.look) {
    s.look = look;
    pluginHost.look(Object.assign(JSON.parse(JSON.stringify(Object.assign({}, l, {fonts: []}))),
      {fonts: fonts.map(f => ({family: f.family, data: f.data}))}));
  }
  if (ui.editing !== s.edit) { s.edit = ui.editing; pluginHost.edit(ui.editing); }
  if (ui.live !== s.live || ui.cleared !== s.cleared) {
    s.live = ui.live; s.cleared = ui.cleared;
    pluginHost.fight(feedView());
  }
  pluginHost.sync();
}

let reportTimer = 0, lastReport = "";
function scheduleReport() {
  if (!reportTimer) reportTimer = setTimeout(report, 0);
}
// Tell the host which windows exist, where they are in the atlas and on screen.
function report() {
  if (reportTimer) { clearTimeout(reportTimer); reportTimer = 0; }
  packAtlas();
  if (isOpen(hub)) {
    // Popped, the hub may grow to most of the screen (popSize), not just the full hub's height.
    const size = ui.popout ? axidpsHub.popSize(ui.screen) : axidpsHub.hubSize(ui.screen);
    const fit = axidpsHub.hubFit(size, hubRoom())[1];
    if (fit !== hubFitH) { hubFitH = fit; renderAll(); return; }
  }
  // Not while a join is previewed or a table pulled: that layout is only for the moment, and a
  // window hidden for it would stay hidden. refit() checks again once it settles.
  const over = mdrag || mpull ? null : overflowing();
  if (over) {
    over.overAtlas = true;
    renderAll(); // lays out again and reports (or finds the next one that doesn't fit)
    return;
  }
  const windows = [];
  // A popped hub is not modal: the game isn't dimmed, and Esc and clicks outside go to it. It keeps
  // its own rounded, blurred backdrop.
  const modalNow = w => !!w.def.modal && !(w === hub && ui.popout);
  // The world map open (Options: Hide with the world map), or a PvP match (Hide in PvP matches):
  // only the hub and Arrange stay, so the map is clear and takes the clicks.
  const mapHides = mapHidden() || pvpHidden();
  let anchored = false;
  for (const w of wins) {
    if (!isOpen(w) || w.inGroup) continue;
    if (mapHides && w !== hub && !w.def.editOnly) continue;
    if (wvwHidden(w)) continue;
    const r = w.el.getBoundingClientRect();
    if (r.height) w.lastH = w.el.offsetHeight;
    if (w !== hub && !w.def.editOnly && syncAnchor(w)) anchored = true;
    const [sx, sy] = posOf(w);
    // Bare windows, and plugin windows set transparent, get no rounded blurred backdrop.
    const flat = (w.def.bare && !w.def.modal) || w.clear === true;
    // In Arrange a table's header row is live (FLAG_LIVE, its rect as the drag zone): its columns
    // move and resize there, and the rest of the window still moves it.
    const head = ui.editing && !w.def.group && colTable(w) ? w.body.querySelector("thead") : null;
    const hr = head && head.getBoundingClientRect();
    const live = hr && hr.height ? [Math.floor(hr.left - r.left), Math.floor(hr.top - r.top), Math.ceil(hr.width), Math.ceil(hr.height)] : null;
    // No drag zone: windows are locked in place and move only in edit mode (Arrange).
    const entry = {name: w.id, ax: Math.floor(r.left), ay: Math.floor(r.top),
      w: Math.ceil(r.width), h: Math.ceil(r.height), sx: Math.round(sx), sy: Math.round(sy),
      // A merged window drags by its bar; a press elsewhere pulls a table off. A torn-off table
      // takes the drag over from its grab point until the DLL reports it (FLAG_GRAB).
      drag: w.grab ? [w.grab[0], w.grab[1], 0, 0]
        : live ? live
        : w.def.group && ui.editing ? [0, 0, Math.ceil(r.width), w.bar.offsetHeight]
        : w === hub ? hubGrip(r) : freeDrag(w) ? barGrip(w, r) : [0, 0, 0, 0],
      r: flat ? 0 : w === hub ? HUB_R : cornerR(),
      blur: flat ? 0 : w.def.modal ? Math.max(2, blurLevel()) : blurLevel(),
      flags: (w.def.ed ? 1 : 0) | (modalNow(w) ? 2 : 0) | (w.def.group ? FLAG_GROUP : 0) | (w.grab ? FLAG_GRAB : 0)
        | (w.def.popup ? FLAG_PASS : 0) | (pullAsk && pullAsk.on && pullAsk.g === w ? FLAG_PULL : 0)
        // The hub (popped too) and the tour take clicks even with Click through windows on.
        | (w === hub || w.def.modal ? FLAG_CLICK : 0) | (live && !w.grab ? FLAG_LIVE : 0)};
    // A merged window with an empty cell (an L shape) goes as its tables, square-cornered, so
    // nothing is drawn in the gap. In Arrange it stays one window: its bar moves it.
    const parts = w.def.group && !ui.editing ? groupPieces(w, r) : null;
    if (!parts) { windows.push(entry); continue; }
    parts.forEach((p, i) => windows.push(Object.assign({}, entry, {name: w.id + "." + i,
      ax: entry.ax + p.x, ay: entry.ay + p.y, w: p.w, h: p.h, sx: entry.sx + p.x, sy: entry.sy + p.y, r: 0})));
  }
  // The world markers' sprite sheet: never drawn as a window (FLAG_WORLD), so off screen.
  if (worldEl && !worldEl.classList.contains("closed") && !mapHides && !ui.intro) {
    const r = worldEl.getBoundingClientRect();
    windows.push({name: "world", ax: Math.floor(r.left), ay: Math.floor(r.top), w: Math.ceil(r.width),
      h: Math.ceil(r.height), sx: -30000, sy: -30000, drag: [0, 0, 0, 0], r: 0, blur: 0, flags: FLAG_WORLD});
  }
  // Never more than the DLL's table holds; the interactive and modal windows go first, and the hub
  // (popped, it isn't modal), and the world sprites.
  if (windows.length > MAX_OPEN) {
    const keep = x => (x.flags & 3) || x.name === "hub" || (x.flags & (FLAG_WORLD | FLAG_PASS));
    const first = windows.filter(keep), rest = windows.filter(x => !keep(x));
    windows.splice(0, windows.length, ...first.concat(rest).slice(0, MAX_OPEN));
  }
  if (anchored) save();
  const msg = JSON.stringify({windows, edit_seq: ui.editSeq, hide_zones: !!saved.hideZones,
    // A sheet or an open menu takes Enter and Esc too (hubKey), so the DLL hands them over.
    text_focus: (!!ui.text || !!hub.ask || !!ui.pub || !!hub.popOpen || !!(ted && (ted.state.popOpen || ted.state.text || ted.state.pick))) && isOpen(hub), snap_gap: snapGap(), click_keys: saved.clickKeys || ""});
  if (msg !== lastReport) { lastReport = msg; toHost(msg); }
}

// The world map is open and Options hides the windows with it (not while arranging them).
const mapHidden = () => ui.mapOpen && saved.mapHide !== false && !ui.editing;
// In a PvP match with the old Hide in PvP matches on (not while arranging them). It became a PvP
// profile (migratePvp); this only still hides while the profile limit leaves no room for it.
const pvpHidden = () => ui.inPvp && saved.pvpHide === true && !ui.editing;
// A window set Only in WvW, off WvW maps (not while arranging, so it can still be placed). A merged
// window hides when all its tables are set so.
function wvwHidden(w) {
  if (ui.inWvw || ui.editing) return false;
  if (!w.def.group) return wvwOn(w);
  const ms = (w.cells || []).filter(x => !x.ghost).map(x => memberWin(x.k)).filter(Boolean);
  return ms.length > 0 && ms.every(wvwOn);
}
// Only in WvW: the player's choice, else the plugin manifest's default (def.wvw).
function wvwOn(w) {
  const v = winSet(w).wvw;
  return typeof v === "boolean" ? v : w.def.wvw === true;
}

// Outside Arrange a window drags by its title bar when Options says so (Drag windows; Details also
// with Drag Details). The bar's buttons stay clickable: the zone stops where they start.
function freeDrag(w) {
  if (ui.editing || !w.bar || !w.bar.offsetHeight) return false;
  if (w.id === "details") return !!(saved.dragFree || saved.dragDetails);
  // A pinned Details always drags by its title bar: it floats where the player puts it.
  if (w.def.pinned) return true;
  return !!saved.dragFree && (w.def.group || movable().includes(w));
}
function barGrip(w, r) {
  const b = w.bar.getBoundingClientRect();
  const t = w.tools && w.tools.children.length ? w.tools.getBoundingClientRect().left : b.right;
  return [Math.max(0, Math.round(b.left - r.left)), Math.max(0, Math.round(b.top - r.top)),
    Math.max(0, Math.round(t - b.left)), Math.round(b.height)];
}
function groupPieces(g, r) {
  const cs = g.cells.filter(x => !x.ghost);
  const rows = new Set(cs.map(x => x.r)).size, cols = new Set(cs.map(x => x.c)).size;
  const rects = cs.map(x => memberWin(x.k)).filter(Boolean).map(m => {
    const b = m.el.getBoundingClientRect();
    return {x: b.left - r.left, y: b.top - r.top, w: b.width, h: b.height};
  });
  return XM.pieces({w: Math.ceil(r.width), h: Math.ceil(r.height)}, rects, cs.length >= rows * cols);
}

// ---- merged windows (Settings: Merge windows that snap together) ---------------------------
//
// saved.groups: [{id, cells: [{k, r, c}]}], k a member window's key. A merged window is a window
// of its own ("g<id>") whose grid holds its members' elements; each member's bar is its table's
// header. Only the merged window reaches the DLL (FLAG_GROUP, its bar the drag zone): in Arrange a
// press on a table pulls it, and past TEAR px it tears off into its own window (FLAG_GRAB hands
// the drag over). Outside Arrange, with Drag windows on, a table's title bar pulls it too: the
// press goes to the page as usual, and once it moves the page asks the DLL to make it a pull
// (FLAG_PULL), so clicks in the tables still work. While a window is dragged in Arrange the DLL
// reports where (`dragging`), and the window it would join opens a slot for it; dropping there
// merges (only in Arrange: a table pulled off outside it never joins another).
const FLAG_GROUP = 4, FLAG_GRAB = 8, FLAG_WORLD = 16, FLAG_PASS = 32, FLAG_PULL = 64, FLAG_CLICK = 128, FLAG_LIVE = 256;

// ---- world markers' sprite sheet (plugins with `world`) -------------------------------------
//
// pluginHost.syncWorld hands the looks of every world plugin's markers here; each is drawn once
// into #world (an atlas element like a window, reported with FLAG_WORLD), and its rect in the
// sheet goes back, so the DLL can draw it over the world where the marker's anchor is.
let worldEl = null, worldKey = "";
function worldSheet(looks) {
  if (!worldEl) {
    worldEl = document.createElement("div");
    worldEl.id = "world";
    worldEl.className = "win world closed";
    document.getElementById("atlas").appendChild(worldEl);
  }
  const key = JSON.stringify(looks);
  if (key !== worldKey) {
    worldKey = key;
    worldEl.classList.toggle("closed", looks.length === 0);
    worldEl.innerHTML = looks.map(l => {
      const s = l.size, c = l.color;
      const shape = l.shape === "ring"
        ? `width:${s}px;height:${s}px;border-radius:50%;border:${Math.max(2, Math.round(s / 7))}px solid ${c};box-sizing:border-box`
        : l.shape === "square" ? `width:${s}px;height:${s}px;border-radius:2px;background:${c}`
        : l.shape === "diamond" ? `width:${Math.round(s * 0.7)}px;height:${Math.round(s * 0.7)}px;margin:${Math.round(s * 0.15)}px;transform:rotate(45deg);background:${c}`
        : `width:${s}px;height:${s}px;border-radius:50%;background:${c}`;
      const label = l.label ? `<b style="color:${l.labelColor}">${esc(l.label)}</b>` : "";
      return `<div class="ws"><i style="${shape}"></i>${label}</div>`;
    }).join("");
    scheduleReport();
  }
  return [...worldEl.children].map(el => [el.offsetLeft, el.offsetTop, el.offsetWidth, el.offsetHeight]);
}
const XM = axidpsMerge;
const mergeable = w => !!w && !w.def.group && (w.def.table || w.def.custom);
const groups = new Map(); // id -> group window
const groupOf = w => w && w.inGroup ? groups.get(w.inGroup) : null;
const memberWin = k => wins.find(w => w.key === k);
// The drag in progress: {name, key (of the dock), d (dock), gid (target), temp (made for the preview)}.
let mdrag = null, mpull = null, sawDragging = false;
// Outside Arrange: a left press held on a merged table's title bar, {g, x, y, on}; on once it has
// moved, when the group is reported with FLAG_PULL.
let pullAsk = null;

// A frame-by-frame tween (Servo has no Element.animate): fn(frame) -> style props, set each frame
// and cleared at the end. A new tween on the same element cancels the last.
function play(el, frames, ms, fn, done) {
  if (el._tw) el._tw();
  let raf = 0, t0 = 0, keys = [];
  const set = st => { keys = Object.keys(st); Object.assign(el.style, st); };
  const end = () => { cancelAnimationFrame(raf); el._tw = null; for (const k of keys) el.style[k] = ""; if (done) done(); };
  const step = t => {
    if (!t0) t0 = t;
    const f = Math.min(1, (t - t0) / ms) * (frames.length - 1), i = Math.floor(f), a = frames[i], b = frames[Math.min(i + 1, frames.length - 1)];
    const q = f - i;
    set(fn({p: a.p + (b.p - a.p) * q, v: a.v + (b.v - a.v) * q}));
    if (f >= frames.length - 1) { end(); return; }
    raf = requestAnimationFrame(step);
  };
  el._tw = () => { cancelAnimationFrame(raf); el._tw = null; for (const k of keys) el.style[k] = ""; };
  set(fn(frames[0]));
  raf = requestAnimationFrame(step);
}
const spring = (el, fn, done) => play(el, XM.SPR, XM.SPR_MS, fn, done);
const glide = (el, fn, done) => play(el, XM.GL, XM.GL_MS, fn, done);
const ORIGIN = {left: "right center", right: "left center", top: "center bottom", bottom: "center top"};

function groupWindow(id) {
  const w = defineWindow({id: "g" + id, title: "", group: true, open: true,
    mount(w) { w.body.innerHTML = `<div class="mgrid"></div>`; w.grid = w.body.firstChild; },
    render(w) {
      const titles = w.cells.filter(x => !x.ghost).map(x => memberWin(x.k)).filter(Boolean).map(m => m.def.title);
      w.bar.querySelector("b").textContent = titles.join(" + ");
      w.el.querySelector(":scope > .edit b").textContent = titles.join(" + ");
      seamFeet(w);
    }});
  w.gid = id;
  w.cells = [];
  groups.set(id, w);
  return w;
}

// Where each column's bottom member sits in its group, for the edge seam (index.html .cell.seam):
// one gradient across the group's middle, cut into a piece per column. Set only when changed.
function seamFeet(g) {
  if (!document.body.classList.contains("fx-edge")) return;
  // Side-by-side bottom panes whose bottoms line up are one run with one glow; a stack that ends
  // higher or lower starts its own run, so uneven stacks get a glow per bottom edge.
  const feet = [...g.grid.querySelectorAll(":scope > .win.cell.seam")]
    .map(el => ({ el, x: el.offsetLeft, r: el.offsetLeft + el.offsetWidth, b: el.offsetTop + el.offsetHeight }))
    .sort((a, b) => a.x - b.x);
  const runs = [];
  for (const f of feet) {
    const run = runs[runs.length - 1];
    if (run && Math.abs(run[0].b - f.b) <= 1) run.push(f);
    else runs.push([f]);
  }
  for (const run of runs) {
    const x0 = run[0].x, gw = run[run.length - 1].r - x0 + "px";
    for (const f of run) {
      const gx = f.x - x0 + "px";
      if (f.el.style.getPropertyValue("--gx") !== gx) f.el.style.setProperty("--gx", gx);
      if (f.el.style.getPropertyValue("--gw") !== gw) f.el.style.setProperty("--gw", gw);
    }
  }
}

// Put a group's members (and a preview's ghost) into its grid.
function layGroup(g, cells) {
  g.cells = cells;
  const keep = new Set();
  for (const x of cells) {
    let el;
    if (x.ghost) {
      el = g.grid.querySelector(".ghost") || g.grid.appendChild(Object.assign(document.createElement("div"), {className: "ghost"}));
      el.style.width = x.w + "px"; el.style.height = x.h + "px";
      const n = (dr, dc) => cells.some(y => !y.ghost && y.r === x.r + dr && y.c === x.c + dc);
      el.className = "ghost" + (n(0, -1) ? " e-l" : "") + (n(0, 1) ? " e-r" : "") + (n(-1, 0) ? " e-t" : "") + (n(1, 0) ? " e-b" : "");
      const hint = mdrag && mdrag.gid === g.gid && mdrag.title ? "Let go to join " + esc(mdrag.title) : "";
      if (el.dataset.hint !== hint) { el.dataset.hint = hint; el.innerHTML = hint ? `<span class="joinhint">${hint}</span>` : ""; }
    } else {
      const m = memberWin(x.k);
      if (!m) continue;
      m.inGroup = g.gid;
      el = m.el;
      if (el.parentNode !== g.grid) g.grid.appendChild(el);
      // Its atlas spot (packAtlas) goes: in the grid, left/top would shift it off its cell, out
      // of the box the DLL draws (a window joined live vanished).
      if (el.style.left || el.style.top) { el.style.left = ""; el.style.top = ""; }
      atlasSlots.delete(el);
      el.classList.add("cell");
      // The lowest member of its column carries a piece of the merged window's edge seam.
      el.classList.toggle("seam", !cells.some(y => !y.ghost && y.c === x.c && y.r > x.r));
      el.querySelector(".edit small").textContent = "drag to pull off";
    }
    el.style.gridArea = `${x.r + 1} / ${x.c + 1}`;
    keep.add(el);
  }
  for (const el of [...g.grid.children]) if (!keep.has(el)) release(el);
}
// A member element leaves its group's grid for the atlas.
function release(el) {
  if (el.classList.contains("ghost")) { el.remove(); return; }
  const m = wins.find(w => w.el === el);
  el.classList.remove("cell", "seam");
  el.style.gridArea = "";
  el.style.removeProperty("--gx"); el.style.removeProperty("--gw");
  const s = el.querySelector(".edit small");
  if (s) s.textContent = "drag to move";
  toAtlas(el);
  if (m) m.inGroup = 0;
}
// A member's screen position: its group's, plus where it sits in the group.
function memberPos(m) {
  const g = groupOf(m), [gx, gy] = posOf(g), a = g.el.getBoundingClientRect(), b = m.el.getBoundingClientRect();
  return [gx + b.left - a.left, gy + b.top - a.top];
}
// Every member gets its own place where it sits now, and the group goes.
function dissolve(g) {
  for (const x of g.cells) {
    const m = !x.ghost && memberWin(x.k);
    if (m && m.inGroup === g.gid) saved.pos[m.key] = memberPos(m).map(Math.round);
  }
  for (const el of [...g.grid.children]) release(el);
  groups.delete(g.gid);
  delete saved.pos[g.key]; delete saved.open[g.key];
  removeWindow(g);
  refit(); // the layout changed: windows left out of the atlas get another try
}

// Make the group windows match saved.groups (and the option), before each render.
function layoutGroups() {
  if (!saved.merge) {
    if (mdrag) endPreview();
    for (const g of [...groups.values()]) dissolve(g);
    saved.groups = [];
    return;
  }
  // Members closed from the hub leave; a group left with one dissolves.
  const ok = k => { const m = memberWin(k); return mergeable(m) && wantsOpen(m); };
  const before = JSON.stringify(saved.groups || []);
  for (const g of saved.groups || []) if (Array.isArray(g.cells)) g.cells = g.cells.filter(x => x && ok(x.k));
  const live = XM.normalizeGroups(saved.groups, ok);
  for (const g of [...groups.values()]) {
    if (mdrag && mdrag.temp && mdrag.gid === g.gid) continue;
    if (!live.some(x => x.id === g.gid)) dissolve(g);
  }
  for (const s of live) {
    const g = groups.get(s.id) || groupWindow(s.id);
    if (!(mdrag && mdrag.gid === s.id)) layGroup(g, s.cells);
  }
  saved.groups = live;
  if (JSON.stringify(live) !== before) save();
}

// ---- dragging: where the dragged window would join ----

function blockOf(w) {
  if (w.def.group) return w.cells.filter(x => !x.ghost).map(x => ({k: x.k, r: x.r, c: x.c}));
  return [{k: w.key, r: 0, c: 0}];
}
// A window's (or group's) tables in screen space, for dockAt.
function targetOf(t) {
  const [px, py] = posOf(t), a = t.el.getBoundingClientRect();
  const scr = r => ({x: px + r.left - a.left, y: py + r.top - a.top, w: r.width, h: r.height});
  if (!t.def.group) return {id: t.id, cells: [{k: t.key, r: 0, c: 0}], rects: {[t.key]: scr(t.el.getBoundingClientRect())}, grid: null};
  const rects = {};
  for (const x of t.cells) { const m = !x.ghost && memberWin(x.k); if (m) rects[x.k] = scr(m.el.getBoundingClientRect()); }
  // Track sizes from the members (each column as wide as its widest table).
  const real = t.cells.filter(x => !x.ghost && rects[x.k]), gr = t.grid.getBoundingClientRect();
  const nc = Math.max(0, ...real.map(x => x.c + 1)), nr = Math.max(0, ...real.map(x => x.r + 1));
  const cols = Array.from({length: nc}, (_, c) => Math.max(0, ...real.filter(x => x.c === c).map(x => rects[x.k].w)));
  const rows = Array.from({length: nr}, (_, r) => Math.max(0, ...real.filter(x => x.r === r).map(x => rects[x.k].h)));
  return {id: t.id, cells: real.map(x => ({k: x.k, r: x.r, c: x.c})), rects, grid: Object.assign(scr(gr), {cols, rows})};
}
// Element rects before a change, to animate from.
const rectsIn = el => new Map([...el.querySelectorAll(".mgrid > *")].map(e => [e, e.getBoundingClientRect()]));
// After a change: members slide from where they were, a new slot opens from the edge it joins,
// the window's size follows. `hero`: elements that spring and squash instead (attach, detach).
function animateGroup(g, before, side, hero, boxBefore) {
  for (const el of g.grid.children) {
    const b = before.get(el), a = el.getBoundingClientRect();
    const horiz = side ? side === "left" || side === "right" : true;
    if (!b) {
      if (el.classList.contains("ghost")) {
        const h = side === "left" || side === "right" || side === "fill" || !side;
        glide(el, ({p}) => ({transform: h ? `scaleX(${Math.max(0, p)})` : `scaleY(${Math.max(0, p)})`, transformOrigin: ORIGIN[side] || "center"}));
      }
      continue;
    }
    const dx = b.left - a.left, dy = b.top - a.top, isHero = hero && hero.has(el);
    if (Math.abs(dx) + Math.abs(dy) < 1 && !isHero) continue;
    (isHero ? spring : glide)(el, ({p, v}) => ({
      transform: `translate(${dx * (1 - p)}px,${dy * (1 - p)}px)${isHero ? " " + XM.squish(horiz, v, 0.12) : ""}`,
      transformOrigin: isHero ? ORIGIN[side] || "center" : "", zIndex: isHero ? "6" : "2"}));
  }
  const a = g.el.getBoundingClientRect();
  if (boxBefore && (Math.abs(a.width - boxBefore.width) >= 1 || Math.abs(a.height - boxBefore.height) >= 1)) {
    // The border is outside the content box: tween the content size.
    const bw = a.width - g.el.clientWidth, bh = a.height - g.el.clientHeight;
    glide(g.el, ({p}) => {
      scheduleReport(); // the DLL's quad follows the size each frame
      return {width: boxBefore.width - bw + (a.width - boxBefore.width) * p + "px",
        height: boxBefore.height - bh + (a.height - boxBefore.height) * p + "px", boxSizing: "content-box"};
    }, scheduleReport);
  }
}

// Undo the preview: the ghost goes; a group made only for it gives its one window back.
const clearJoinMark = () => document.querySelectorAll(".jointarget").forEach(e => e.classList.remove("jointarget"));
function endPreview() {
  const d = mdrag;
  mdrag = null;
  clearJoinMark();
  const dragged = d && wins.find(w => w.id === d.name);
  if (dragged) dragged.el.classList.remove("docking");
  refit();
  const g = d && d.gid && groups.get(d.gid);
  if (!g) return;
  const before = rectsIn(g.el), box = g.el.getBoundingClientRect();
  if (d.temp) { dissolveTemp(g); return; }
  const s = (saved.groups || []).find(x => x.id === g.gid);
  if (s) layGroup(g, s.cells);
  animateGroup(g, before, d.d && d.d.side, null, box);
}
// A preview's one-window group: the window goes back where it was, unmoved.
function dissolveTemp(g) {
  for (const el of [...g.grid.children]) release(el);
  groups.delete(g.gid);
  delete saved.pos[g.key]; delete saved.open[g.key];
  removeWindow(g);
  renderAll();
}
const nextGroupId = () => Math.max(0, ...(saved.groups || []).map(g => g.id), ...groups.keys()) + 1;

function onDragging(name, x, y, gx, gy) {
  const w = wins.find(v => v.id === name);
  if (w && w.grab) { w.grab = null; mpull = null; scheduleReport(); } // the DLL took the hand-off
  if (!saved.merge || !ui.editing || !w || !(mergeable(w) || w.def.group) || w.inGroup) return;
  const px = x + gx, py = y + gy;
  // The dragged window on screen: it joins as one of its edges meets a table's (XM.dockAt).
  const wr = w.el.getBoundingClientRect(), rect = {x, y, w: wr.width, h: wr.height};
  // Inside the open slot (with a little slack), or the window lying mostly over it: stay.
  if (mdrag && mdrag.name === name && mdrag.gid) {
    const g = groups.get(mdrag.gid), gh = g && g.grid.querySelector(".ghost");
    if (gh) {
      const [ox, oy] = posOf(g), a = g.el.getBoundingClientRect(), r = gh.getBoundingClientRect();
      const sx = ox + r.left - a.left, sy = oy + r.top - a.top;
      if (px > sx - 14 && px < sx + r.width + 14 && py > sy - 14 && py < sy + r.height + 14) return;
      const ix = Math.min(x + rect.w, sx + r.width) - Math.max(x, sx), iy = Math.min(y + rect.h, sy + r.height) - Math.max(y, sy);
      if (ix > 0 && iy > 0 && ix * iy >= 0.4 * r.width * r.height) return;
    }
  }
  const targets = wins.filter(t => t !== w && isOpen(t) && !t.inGroup && (t.def.group ? !(mdrag && mdrag.temp && mdrag.gid === t.gid) : mergeable(t)))
    .map(targetOf);
  // A preview's own group stands for its one window.
  if (mdrag && mdrag.temp && groups.get(mdrag.gid)) {
    const g = groups.get(mdrag.gid), k = g.cells.find(c => !c.ghost).k, m = memberWin(k);
    targets.push({id: m.id, cells: [{k, r: 0, c: 0}], rects: {[k]: targetOf(g).rects[k]}, grid: null});
  }
  let d = XM.dockAt(px, py, targets, XM.BAND, rect);
  const tw = d && wins.find(v => v.id === d.id);
  const block = blockOf(w);
  const key = d ? `${d.id}|${d.k || d.r + "," + d.c}|${d.side}` : "";
  if (mdrag && mdrag.name === name && mdrag.key === key) return;
  // Leaving the slot: close it first.
  const sameTemp = mdrag && mdrag.temp && tw && !tw.def.group && groupOf(tw) && groupOf(tw).gid === mdrag.gid;
  if (mdrag && !sameTemp) endPreview();
  if (!d) { mdrag = null; return; }
  let g = tw.def.group ? tw : groupOf(tw), temp = false;
  if (!g) {
    // A plain window: a group of one for the preview, where the window is.
    const at = posOf(tw);
    g = groupWindow(nextGroupId());
    saved.pos[g.key] = at.map(Math.round);
    layGroup(g, [{k: tw.key, r: 0, c: 0}]);
    // Placed so the window's table stays exactly where it was (the merged window's bar above it).
    const a = g.el.getBoundingClientRect(), b = tw.el.getBoundingClientRect();
    saved.pos[g.key] = [Math.round(at[0] - (b.left - a.left)), Math.round(at[1] - (b.top - a.top))];
    temp = true;
  } else if (sameTemp) temp = true;
  const real = g.cells.filter(c => !c.ghost);
  const cell = d.side === "fill" ? {r: d.r, c: d.c} : real.find(c => c.k === d.k);
  const bw = w.el.getBoundingClientRect();
  const ghost = XM.compact(block).map(b => Object.assign({}, b, {k: "ghost:" + b.k, ghost: true}));
  // One ghost cell for the whole block, sized like the dragged window.
  const plan = cell && XM.place(real, cell.r, cell.c, d.side, ghost);
  if (!plan) { w.el.classList.remove("docking"); if (temp) dissolveTemp(g); mdrag = null; return; }
  const ghosts = plan.filter(c => c.ghost), g0 = ghosts[0];
  const r0 = Math.min(...ghosts.map(c => c.r)), c0 = Math.min(...ghosts.map(c => c.c));
  const cells = plan.filter(c => !c.ghost).concat([{k: "ghost", ghost: true, r: r0, c: c0, w: bw.width, h: bw.height,
    rs: Math.max(...ghosts.map(c => c.r)) - r0 + 1, cs: Math.max(...ghosts.map(c => c.c)) - c0 + 1}]);
  // The hint names the group's head as the hub's list does (its name, not its title bar's text).
  const hc = axidpsHub.groupHead(real), head = hc && memberWin(hc.k);
  const title = head ? String((head.def.blurb && head.def.blurb[0]) || head.def.title || "") : "";
  mdrag = {name, key, d, gid: g.gid, temp, plan, block, title};
  clearJoinMark();
  g.el.classList.add("jointarget");
  const before = rectsIn(g.el), box = g.el.getBoundingClientRect();
  layGroup(g, cells);
  const gh = g.grid.querySelector(".ghost");
  if (gh && g0) gh.style.gridArea = `${r0 + 1} / ${c0 + 1} / span ${cells.at(-1).rs} / span ${cells.at(-1).cs}`;
  w.el.classList.add("docking");
  renderAll();
  animateGroup(g, before, d.side, null, box);
}

// Without drag progress (an older DLL): run the drop through onDragging from the dropped window's
// edges, just inside each. Its own rect is still used, so only a window touching or overlapping a
// table's edge joins (a window snapped a 6px gap away does not).
function dockOnDrop(w) {
  if (!saved.merge || !ui.editing || !w || !(mergeable(w) || w.def.group) || w.inGroup) return;
  const W = w.el.offsetWidth, H = w.el.offsetHeight, [x, y] = posOf(w);
  for (const [gx, gy] of [[6, H / 2], [W - 6, H / 2], [W / 2, 6], [W / 2, H - 6]]) {
    onDragging(w.id, x, y, Math.round(gx), Math.round(gy));
    if (mdrag) return;
  }
}

// The drop: with a slot open, the window (or group) joins; otherwise nothing changes here.
function onDropped(w) {
  if (!mdrag || !w || mdrag.name !== w.id) { if (mdrag) endPreview(); return false; }
  const d = mdrag, g = groups.get(d.gid);
  mdrag = null;
  clearJoinMark();
  w.el.classList.remove("docking");
  if (!g) return false;
  // Where the dropped tables were on screen, to fly in from.
  const [dx0, dy0] = posOf(w), wa = w.el.getBoundingClientRect();
  const from = new Map();
  const ms = w.def.group ? w.cells.filter(x => !x.ghost).map(x => memberWin(x.k)) : [w];
  for (const m of ms) { const r = m.el.getBoundingClientRect(); from.set(m.key, [dx0 + r.left - wa.left, dy0 + r.top - wa.top, r.width, r.height]); }
  const cells = d.plan.map(c => c.ghost ? {k: c.k.slice(6), r: c.r, c: c.c} : {k: c.k, r: c.r, c: c.c});
  if (w.def.group) {
    for (const el of [...w.grid.children]) release(el);
    groups.delete(w.gid);
    delete saved.pos[w.key]; delete saved.open[w.key];
    removeWindow(w);
  }
  saved.groups = (saved.groups || []).filter(x => x.id !== g.gid && (!w.gid || x.id !== w.gid)).concat([{id: g.gid, cells}]);
  layGroup(g, cells);
  refit();
  renderAll();
  // The absorbed tables spring in from where they were dropped, squashing against the edge.
  const [gx, gy] = posOf(g), ga = g.el.getBoundingClientRect();
  const hero = new Set(ms.map(m => m.el)), before = new Map();
  for (const m of ms) {
    const f = from.get(m.key), r = m.el.getBoundingClientRect();
    before.set(m.el, {left: r.left + (f[0] - (gx + r.left - ga.left)), top: r.top + (f[1] - (gy + r.top - ga.top))});
  }
  for (const el of g.grid.children) if (!before.has(el)) before.set(el, el.getBoundingClientRect());
  const side = d.d.side === "fill" ? null : d.d.side;
  animateGroup(g, before, side, hero, null);
  spring(g.grid, ({p}) => ({transform: `scale(${1 + 0.008 * Math.sin(Math.min(1, p) * Math.PI)})`}));
  save();
  return true;
}

// ---- pulling a table off a merged window ----

function pullXf(dx, dy) {
  const d = Math.hypot(dx, dy) || 1, f = Math.min(d, XM.TEAR) / XM.TEAR, m = 0.35 * d * (1 - 0.3 * f);
  const ux = dx / d, uy = dy / d, st = 1 + 0.08 * f, h = Math.abs(ux) > Math.abs(uy);
  return {transform: `translate(${ux * m}px,${uy * m}px) ${h ? `scale(${st},${2 - st})` : `scale(${2 - st},${st})`}`,
    transformOrigin: h ? (ux > 0 ? "left center" : "right center") : (uy > 0 ? "center top" : "center bottom"), h};
}
function onPull(name, x, y) {
  // Outside Arrange an L-shaped group goes to the DLL as pieces ("g1.0", groupPieces), each with
  // its own origin: the pull's points are the piece's, kept from the first one (a stretched table
  // moves its piece).
  let g = wins.find(v => v.id === name), off = [0, 0];
  const pc = XM.pieceOf(name);
  if (!g && pc && !mpull) {
    g = wins.find(v => v.id === pc.id);
    const ps = g && g.def.group && !ui.editing ? groupPieces(g, g.el.getBoundingClientRect()) : null;
    const p = ps && ps[pc.i];
    if (!p) return;
    off = [p.x, p.y];
  } else if (!g && pc && mpull) g = mpull.g, off = mpull.off;
  if (!g || !g.def.group || !(ui.editing || XM.freePull(ui.editing, saved.dragFree))) return;
  x += off[0]; y += off[1];
  if (mpull && mpull.col) { mpull.col.move(mpull.a.left + x); return; }
  if (!mpull) {
    const a = g.el.getBoundingClientRect();
    // In Arrange, a press on a table's header moves or resizes its column instead of pulling it.
    if (ui.editing) {
      const m = g.cells.map(c => !c.ghost && memberWin(c.k)).filter(Boolean).find(v => colTable(v) && headAt(v, a.left + x, a.top + y));
      if (m) {
        const h = headAt(m, a.left + x, a.top + y);
        mpull = {g, off, a, m: null, col: colPress(m, h.id, h.grip, a.left + x), sortW: m, sortK: h.grip ? null : h.th.dataset.k, x0: x};
        return;
      }
    }
    const m = g.cells.map(c => !c.ghost && memberWin(c.k)).filter(Boolean).find(m => {
      const r = m.el.getBoundingClientRect();
      return x >= r.left - a.left && x < r.right - a.left && y >= r.top - a.top && y < r.bottom - a.top;
    });
    mpull = {g, m, x0: x, y0: y, off};
    if (m && m.el._tw) m.el._tw();
    return;
  }
  const p = mpull;
  if (!p.m || p.torn) return;
  const dx = x - p.x0, dy = y - p.y0, t = pullXf(dx, dy);
  p.dx = dx; p.dy = dy;
  p.m.el.style.transform = t.transform; p.m.el.style.transformOrigin = t.transformOrigin; p.m.el.style.zIndex = "6";
  if (Math.hypot(dx, dy) <= XM.TEAR) return;
  // Torn off: its own window under the pointer, the drag handed to it.
  p.torn = true;
  const m = p.m, [ox, oy] = posOf(g), r = m.el.getBoundingClientRect();
  const before = rectsIn(g.el), box = g.el.getBoundingClientRect();
  m.el.style.transform = ""; m.el.style.transformOrigin = ""; m.el.style.zIndex = "";
  const gxy = [Math.round(r.width / 2), 12];
  const s = saved.groups.find(v => v.id === g.gid);
  s.cells = XM.removeKey(s.cells, m.key);
  // Where the others sit now, before the grid closes the gap.
  const stay = s.cells.map(c => memberWin(c.k)).filter(Boolean).map(o => [o, memberPos(o).map(Math.round)]);
  release(m.el);
  saved.pos[m.key] = [Math.round(ox + x - gxy[0]), Math.round(oy + y - gxy[1])];
  m.grab = gxy;
  if (s.cells.length < 2) {
    saved.groups = saved.groups.filter(v => v !== s);
    dissolve(g);
    for (const [o, at] of stay) saved.pos[o.key] = at;
  } else {
    layGroup(g, s.cells);
    animateGroup(g, before, null, null, box);
  }
  refit();
  save();
  renderAll();
  const side = t.h ? (dx > 0 ? "left" : "right") : (dy > 0 ? "top" : "bottom");
  spring(m.el, ({v}) => ({transform: XM.squish(side === "left" || side === "right", v, 0.12), transformOrigin: ORIGIN[side]}));
  if (m.bar) glide(m.bar, ({p}) => ({opacity: String(Math.min(1, p * 1.5))}));
}
function onPullEnd() {
  const p = mpull;
  mpull = null;
  if (p && p.col) {
    p.col.end();
    // No drag: a click on the header, which sorts.
    if (p.sortK && !p.sortW.colMoved) sortCol(p.sortW, p.sortK);
    return;
  }
  if (pullAsk) { pullAsk = null; scheduleReport(); }
  if (p) refit();
  for (const w of wins) if (w.grab) { w.grab = null; scheduleReport(); }
  if (!p || !p.m || p.torn) return;
  // Back into place with the spring, from however far it was stretched.
  const el = p.m.el, dx = p.dx || 0, dy = p.dy || 0;
  el.style.zIndex = "";
  spring(el, ({p: k}) => { const t = pullXf(dx * (1 - k), dy * (1 - k)); return {transform: t.transform, transformOrigin: t.transformOrigin}; });
}

// Drag windows, outside Arrange: a left press on a merged table's title bar (not its buttons) that
// moves past a few px asks the DLL to pull that table (FLAG_PULL). The DLL then ends the press off
// every window and sends `pull` from the press point, as in Arrange.
addEventListener("pointerdown", e => {
  if (pullAsk) { pullAsk = null; scheduleReport(); }
  if (e.button || ui.editing) return;
  const m = wins.find(v => v.inGroup && v.bar && v.bar.contains(e.target));
  const g = groupOf(m);
  if (!g || !XM.freePull(ui.editing, saved.dragFree) || (m.tools && m.tools.contains(e.target))) return;
  pullAsk = {g, x: e.clientX, y: e.clientY, on: false};
}, true);
addEventListener("pointermove", e => {
  const a = pullAsk;
  if (!a || a.on || Math.hypot(e.clientX - a.x, e.clientY - a.y) < 4) return;
  a.on = true;
  scheduleReport();
}, true);
for (const t of ["pointerup", "pointercancel"]) addEventListener(t, () => {
  if (!pullAsk) return;
  const on = pullAsk.on;
  pullAsk = null;
  if (on) scheduleReport();
}, true);

// Tooltips for [data-tip], drawn inside the hovered window (only window rects reach the game).
addEventListener("mouseover", e => {
  const el = e.target.closest && e.target.closest("[data-tip]");
  const winEl = e.target.closest && e.target.closest(".win");
  // Only tips that show are touched: a style write per window on every hover restyles them all.
  for (const w of wins) if (w.el !== winEl && w.tip.style.display !== "none") w.tip.style.display = "none";
  if (!winEl) return;
  const tip = winEl.querySelector(".tip");
  if (!el || !el.dataset.tip) { if (tip.style.display !== "none") tip.style.display = "none"; return; }
  if (tip.textContent !== el.dataset.tip) tip.textContent = el.dataset.tip;
  tip.style.display = "block";
  placeTip(winEl, tip, e.clientX, e.clientY);
});
// Above the pointer, so the cursor never covers it; below only when the window has no room above.
function placeTip(winEl, tip, mx, my) {
  const wr = winEl.getBoundingClientRect();
  const tw = tip.offsetWidth, h = tip.offsetHeight;
  let x = mx - wr.left - tw / 2, y = my - wr.top - h - 10;
  x = Math.max(2, Math.min(x, wr.width - tw - 4));
  if (y < 2) y = Math.min(my - wr.top + 20, wr.height - h - 2);
  tip.style.left = x + "px"; tip.style.top = Math.max(2, y) + "px";
}
addEventListener("mousemove", e => {
  const winEl = e.target.closest && e.target.closest(".win");
  const tip = winEl && winEl.querySelector(".tip");
  if (tip && tip.style.display === "block") placeTip(winEl, tip, e.clientX, e.clientY);
});
addEventListener("wheel", e => {
  const winEl = e.target.closest && e.target.closest(".win");
  const w = wins.find(w => w.el === winEl);
  if (!w || e.target.closest(".dside")) return;
  w.tip.style.display = "none";
  w.offset += e.deltaY > 0 ? 3 : -3;
  if (w.def.render) w.def.render(w);
}, {passive: true});

// ---- player tables (meter, support, defense) -----------------------------------------------

// The feed with Clear fight marked, for the kit's texts.
const statusView = w => ui.live && Object.assign({}, feedOf(w), {cleared: clearedOf(w)});
// Where the fight state shows (Options): a light and the fight time at the right of the footer
// (green in combat, red out of it, grey with no core or after Clear fight), or the old text in
// the title bar. A window without a footer (a big number) keeps the text.
// Each window can turn its fight state off (Windows tab). A merged window shows it once, among the
// members that have it on: on its bottom-right one with a footer (or, with the state in the title
// bar, its top-left one); the other members show none.
const mainFoot = w => footOn(w) ? w.body.querySelector(".foot") : null;
const fightOn = k => !(saved.noFight && saved.noFight[k]);
function showsFightState(w) {
  if (!fightOn(w.key)) return false;
  const g = groupOf(w);
  if (!g) return true;
  const atFoot = saved.fightAt !== "title";
  const on = g.cells.filter(x => !x.ghost && fightOn(x.k));
  const cells = on.filter(x => memberWin(x.k) && (!atFoot || mainFoot(memberWin(x.k))));
  if (!cells.length) return !!on.length && on[0].k === w.key;
  const pick = cells.reduce((a, b) => atFoot
    ? (b.r > a.r || (b.r === a.r && b.c > a.c) ? b : a)
    : (b.r < a.r || (b.r === a.r && b.c < a.c) ? b : a));
  return pick.k === w.key;
}
function fightState(w) {
  const s = axidpsKit.fightStatus(statusView(w));
  const shown = showsFightState(w);
  const foot = shown && saved.fightAt !== "title" && mainFoot(w);
  let fst = w.body.querySelector(".foot > .fst");
  if (fst && fst.parentNode !== foot) { fst.parentNode.classList.remove("hasfst"); fst.remove(); fst = null; }
  if (!shown) { w.state.className = "state"; w.state.textContent = ""; return; }
  if (foot) {
    if (!fst) {
      fst = foot.appendChild(Object.assign(document.createElement("span"), {className: "fst"}));
      fst.innerHTML = `<em></em><i></i>`;
      foot.classList.add("hasfst");
    }
    const live = statusView(w), time = live && !live.cleared && live.state !== "idle"
      ? axidpsKit.clock(live.fight && live.fight.duration_ms) : "";
    const cls = "fst " + (s.live ? "live" : s.past ? "past" : live && !live.cleared ? "idle" : "none");
    if (fst.className !== cls) fst.className = cls;
    if (fst.dataset.tip !== s.text) fst.dataset.tip = s.text;
    const em = fst.firstChild;
    if (em.textContent !== time) em.textContent = time;
    w.state.className = "state";
    w.state.textContent = "";
    return;
  }
  w.state.className = "state" + (s.live ? " live" : "");
  w.state.textContent = s.text;
}
// A window's width override (Windows tab), on the windows whose rows can stretch: tables, bars,
// big numbers and Fights. Their own width otherwise.
// A plugin window (not a pop-up) takes a width and a height too: the host sizes its frame.
const sizedPlugin = w => !!w && !!w.def.plugin && !w.def.popup;
// A plugin window that draws player rows (manifest "rows": true): Rows before scroll and Compact rows.
const pluginRows = w => sizedPlugin(w) && w.def.rows === true;
const widthable = w => !!(w.def.table || (w.def.custom && w.def.spec && w.def.spec.look !== "chart") || w.id === "fights" || sizedPlugin(w));
const MIN_W = 140, MAX_W = 1200;
function widthOf(w) {
  const v = saved.width && saved.width[w.key];
  return widthable(w) && Number.isFinite(v) ? Math.max(MIN_W, Math.min(MAX_W, Math.round(v))) : 0;
}
// A window's fixed height (saved.win h; only Fights takes one), px, or 0 for its own.
const heightable = w => !!w && (w.id === "fights" || sizedPlugin(w));
const MIN_H = axidpsWinOpts.MIN_H, MAX_H = axidpsWinOpts.MAX_H;
function fixedH(w) {
  const v = winSet(w).h;
  return heightable(w) && Number.isFinite(v) ? Math.max(MIN_H, Math.min(MAX_H, Math.round(v))) : 0;
}
function fitWidth(w) {
  const v = widthOf(w);
  if (v) { if (w.body.style.width !== v + "px") { w.natW = w.natW || w.body.style.width; w.body.style.width = v + "px"; } }
  else if (w.natW !== undefined) {
    // Back to its own width: lay it out again (its build sets the width).
    w.natW = undefined; w.colKey = ""; w.layout = ""; w.drawn = "";
    if (w.def.render) w.def.render(w);
  }
}
// Counts: a window of player rows over the current fight can count something else in WvW than Combat
// & logs says. Charts can't: they draw from the history every window shares.
const canCount = w => !!w && !!(w.def.table || (w.def.custom && w.def.spec.span === "fight" && w.def.spec.look !== "chart"));
const countsOf = w => canCount(w) && winSet(w).counts || "";
const countOpts = m => ({same: axidpsCounts.sameAs(m, coreOpt("wvw_gadgets"), coreOpt("wvw_npcs")), inWvw: ui.inWvw, cleared: ui.cleared});
// The feed window `w` draws, and whether Clear fight holds it empty. No window: the ordinary ones.
// (While the intro draws its copies of the windows, its made-up feed is all there is.)
function feedOf(w) { const m = ui.introFeed ? "" : countsOf(w); return counts.view(m, ui.live, countOpts(m)); }
function clearedOf(w) { const m = ui.introFeed ? "" : countsOf(w); return counts.cleared(m, ui.live, countOpts(m)); }
// The extra meters the open windows need (saved.meters, read by core from ui.json). A window only
// hidden for now (the world map, Only in WvW, PvP) still counts, so its numbers aren't lost.
function syncMeters() {
  if (ui.intro) return;
  const open = wins.filter(isOpen).map(countsOf);
  const want = axidpsCounts.MODES.map(([m]) => m).filter(m => m && open.includes(m));
  if (want.join() === (saved.meters || []).join()) return;
  if (want.length) saved.meters = want; else delete saved.meters;
  save();
}
function players(w) {
  const d = feedOf(w);
  return d && !clearedOf(w) ? (d.players || []) : [];
}
function emptyText(w) { return axidpsKit.emptyText(statusView(w)); }

const int = n => String(n || 0);
// The footer's totals over `ps`: the window's own text (fallback) until its parts are picked in the
// Windows tab (saved.win footKeys: "players" or stat keys). valueOf(p, key): a player's value.
const FOOT_PLAYERS = "players";
function footText(w, ps, valueOf, fallback) {
  const keys = winSet(w).footKeys;
  if (!keys) return fallback();
  return keys.map(k => k === FOOT_PLAYERS ? `${ps.length} player${ps.length === 1 ? "" : "s"}`
    : STATS[k] && !/^boon/.test(STATS[k].kind || "") ? `${statText(k, ps.reduce((a, p) => a + (Number(valueOf(p, k)) || 0), 0))} ${STATS[k].label.toLowerCase()}`
    : "").filter(Boolean).join(" \u00b7 ");
}
// Blank rows up to `page` (Keep every row): `cells` cells each; the first says why when none show.
function blankRows(w, n, page, cells) {
  if (!fullOn(w) || n >= page) return "";
  let out = "";
  for (let i = n; i < page; i++) out += `<tr class="blank"><td colspan="${cells}">${i === 0 ? esc(emptyText(w)) : "&nbsp;"}</td></tr>`;
  return out;
}
function clearFight() {
  ui.cleared = true;
  hold.drop();
  counts.clear();
  spanHistory.clear(); chartGen++;
  for (const x of wins) x.offset = 0;
  renderAll();
}
const sumOf = (ps, k) => ps.reduce((s, p) => s + (p[k] || 0), 0);

// Every column a player table can show (Tables tab), the custom window catalog (custom.js): label,
// tip, width (px); count: whole numbers. heal: the game reports heals only for you, so anyone
// else's value is just what passed between you.
const STATS = axidpsCustom.STATS;
// A player's value of catalog stat `st` is incomplete (shown dimmed): heals the game reports only
// for you, or condition damage the model estimated (nobody shares this player's exact ticks).
const partial = (st, p) => !!st && ((st.heal && !p.heal_full) || (st.condi && (p.condi_est || 0) > 0));
// A table cell's text for a catalog stat's value.
const statText = (k, v) => (STATS[k].count ? int : fmt)(v);
// The columns a table shows: the player's choice from the old Tables tab (cfg.cols; the hub can
// only reset it now), else its defaults.
// A built-in table's columns: its own, then the optional ones (def.extra) switched on in its
// settings (cfg.extra). Old saved columns (cfg.cols) replace both.
function colsOf(w) {
  const c = (w.cfg.cols || []).filter(k => STATS[k]);
  if (c.length) return c;
  const on = Array.isArray(w.cfg.extra) ? w.cfg.extra : [];
  return w.def.cols.concat((w.def.extra || []).filter(k => on.includes(k) && STATS[k]));
}

// A row's bar, `frac` percent long in its profession colour (theme rows style). In a bars window
// Whole row paints the strip and Full and Line the name, as in tables. The theme's bar colour, finish, strength and
// your-row look draw Full and Whole row (themes.js rowBar); Line stays the plain line.
// th, style: another theme and its row bars (a Marketplace sample, in that theme's look); me: your own row.
function rowBar(col, frac, th = theme, style = rowStyle(), me = false) {
  return axidpsThemes.rowBar(th.s, col, frac, style, me);
}
// A profession's colour in a theme (the class colours it sets, else the defaults).
const profCol = (prof, th = theme) => {
  const list = th.s.prof || PROF;
  return list[prof] || list[0];
};
// A table row's bar: Whole row puts it on the <tr> (painted across every cell, rank to last
// column) and leaves the name cell bare; Full and Line keep it on the name cell.
const rowAttr = (col, frac, me) => rowStyle() === "row" ? ` style="background:${rowBar(col, frac, theme, rowStyle(), me)}"` : "";
const nameBar = (col, frac, me) => rowStyle() === "row" ? "none" : rowBar(col, frac, theme, rowStyle(), me);
// A table's name cell: the profession colour bar, the spec icon and the name.
function nameCell(p, frac) {
  const col = profCol(p.prof);
  return `<td class="l name" data-tip="${esc(p.account)}" style="border-left-color:${col};--pc:${col};background:${nameBar(col, frac, p.me)}">` +
    `${p.spec ? `<img class="spec" src="icons/${encodeURIComponent(p.spec)}.png" alt="">` : ""}${esc(p.name)}</td>`;
}

// ---- table columns: their order and widths, dragged in Arrange ----
//
// In Arrange a table's header row stays live (FLAG_LIVE: the DLL hands the page presses there,
// and the rest of the window still moves it): drag a header to move its column, drag its right
// edge to resize it, press that edge twice to give the column back its own width. A click still
// sorts. Outside Arrange the headers only sort, so nothing moves by accident. A merged window's
// tables get the same through its pull (onPull). The order is kept per window (winopts order),
// the widths too (a custom window's in its spec, as before).
const colTable = w => !!(w && (w.def.table || (w.def.custom && w.def.spec && w.def.spec.look === "table")));
// Its stat columns' ids in their own order.
const statIds = w => w.def.custom ? w.def.spec.stats.map(axidpsCustom.colId) : colsOf(w);
// Its columns in the order shown (while a header is dragged, where it would land).
const colsShown = w => w.colPreview || axidpsWinOpts.colOrder(statIds(w), winSet(w).order, rankOn(w), !!w.def.custom);
const colsKey = w => colsShown(w).join() + "/" + JSON.stringify(winSet(w).widths || {}) + "/" + (w.colDragging || "");
const customKey = w => JSON.stringify(w.def.spec) + "/" + sizeKey(w) + "/" + colsKey(w);
// A row's cells (by column id) in the window's column order.
const layRow = (order, cells) => order.map(id => cells[id] || "").join("");
// A header's text and grip go in a positioned box (.ch): Servo never makes a th the grip's
// containing block (#115). "#" keeps its width, so it has no grip.
function colHead(w, html, id, ic) {
  const grip = id === "rank" ? "" : `<i class="cgrip" data-col="${esc(id)}" data-tip="drag to resize, press twice for its own width"></i>`;
  return `<div class="ch${ic ? " ic" : ""}${w.colDragging === id ? " cdrag" : ""}">${html}${grip}</div>`;
}
// A click on a header: sort by it (again: the other way). Names A-Z first, numbers highest first.
function sortCol(w, key) {
  if (!key || w.colMoved) return;
  if (w.def.custom) {
    const cur = w.def.spec.sort;
    updateSpec(w.id, {sort: cur.key === key ? {key, asc: !cur.asc} : {key, asc: key === "name"}});
    return;
  }
  const c = w.cfg;
  if (c.sortKey === key) c.sortAsc = !c.sortAsc; else { c.sortKey = key; c.sortAsc = key === "name"; }
  save(); w.def.render(w);
}
const redraw = w => { if (w.def.render) w.def.render(w); };
// The header cell under client point (x, y), and whether it's on its grip: {th, id, grip} or null.
function headAt(w, x, y) {
  for (const th of w.body.querySelectorAll("thead th[data-col]")) {
    const r = th.getBoundingClientRect();
    if (x < r.left || x >= r.right || y < r.top || y >= r.bottom) continue;
    const g = th.querySelector(".cgrip");
    return {th, id: th.dataset.col, grip: !!g && x >= r.right - 10};
  }
  return null;
}
// A press on a header in Arrange: a move or a resize, fed client x (pointer events, or a merged
// window's pull). Returns {move(x), end()}.
function colPress(w, id, grip, x0) {
  return grip ? colResize(w, id, x0) : colMove(w, id, x0);
}
function colMove(w, id, x0) {
  const start = colsShown(w).slice();
  let moved = false;
  return {
    move(x) {
      if (!moved && Math.abs(x - x0) < 4) return;
      if (!moved) { moved = true; w.colDragging = id; redraw(w); }
      const cur = colsShown(w), ths = [...w.body.querySelectorAll("thead th[data-col]")];
      const mids = cur.map(c => {
        const th = ths.find(t => t.dataset.col === c), r = th && th.getBoundingClientRect();
        return r ? (r.left + r.right) / 2 : 0;
      });
      const next = axidpsWinOpts.moveCol(cur, id, axidpsWinOpts.colTarget(cur, mids, id, x));
      if (next.join() !== cur.join()) { w.colPreview = next; redraw(w); }
    },
    end() {
      const fin = w.colPreview;
      w.colPreview = null; w.colDragging = null;
      // The click that follows a drag doesn't sort.
      if (moved) { w.colMoved = true; setTimeout(() => { w.colMoved = false; }, 0); }
      if (moved && fin && fin.join() !== start.join()) setOrder(w, fin);
      else if (moved) redraw(w);
    },
  };
}
// The window's column order from now on: a custom window's stats take it too (its editor lists
// them so); kept only where it differs from the usual (# and Name first).
function setOrder(w, order) {
  if (w.def.custom) {
    const ids = order.filter(id => id !== "rank" && id !== "name");
    const stats = w.def.spec.stats.slice().sort((a, b) => ids.indexOf(axidpsCustom.colId(a)) - ids.indexOf(axidpsCustom.colId(b)));
    if (stats.some((s, i) => s !== w.def.spec.stats[i])) updateSpec(w.id, {stats});
  }
  const usual = axidpsWinOpts.colOrder(statIds(w), null, rankOn(w));
  setWin(w, {order: order.join() === usual.join() ? undefined : order});
}
// Dragging a header's right edge: the column follows the pointer, the window's width too; on
// release its width (at Normal text) is kept. Two presses without a drag: its own width again.
let lastGrip = null;
function colResize(w, id, x0) {
  const col = [...w.body.querySelectorAll("col[data-col]")].find(c => c.dataset.col === id);
  const th = [...w.body.querySelectorAll("thead th[data-col]")].find(t => t.dataset.col === id);
  if (!col) return {move() {}, end() {}};
  const w0 = parseFloat(col.style.width) || col.getBoundingClientRect().width;
  const body0 = parseFloat(w.body.style.width) || w.body.getBoundingClientRect().width;
  const ic = !!(th && th.querySelector(".ch.ic"));
  const min = colW(ic ? axidpsCustom.ICON_COL : axidpsCustom.MIN_COL, w), max = colW(axidpsCustom.MAX_COL, w);
  const g = th && th.querySelector(".cgrip");
  if (g) g.classList.add("drag");
  let px = w0;
  return {
    move(x) {
      px = Math.max(min, Math.min(max, Math.round(w0 + x - x0)));
      col.style.width = px + "px";
      w.body.style.width = (body0 + px - w0) + "px";
    },
    end() {
      if (g) g.classList.remove("drag");
      w.colMoved = true; setTimeout(() => { w.colMoved = false; }, 0);
      const now = Date.now();
      if (px === w0) {
        const twice = lastGrip && lastGrip.w === w && lastGrip.id === id && now - lastGrip.t < 450;
        lastGrip = twice ? null : {w, id, t: now};
        if (twice) setWidth(w, id, undefined);
        return;
      }
      lastGrip = null;
      setWidth(w, id, colUnits(px, w));
    },
  };
}
// A column's width (px at Normal text), or undefined: its own again.
function setWidth(w, id, units) {
  if (w.def.custom) {
    const ws = Object.assign({}, w.def.spec.widths);
    if (units === undefined) delete ws[id]; else ws[id] = units;
    updateSpec(w.id, {widths: ws});
    return;
  }
  const ws = Object.assign({}, winSet(w).widths);
  if (units === undefined) delete ws[id]; else ws[id] = units;
  setWin(w, {widths: Object.keys(ws).length ? ws : undefined});
}
// Its columns back as they come: the usual order and widths.
function resetCols(w) {
  if (w.def.custom && w.def.spec.widths && Object.keys(w.def.spec.widths).length) updateSpec(w.id, {widths: {}});
  setWin(w, {order: undefined, widths: undefined});
}
const colsChanged = w => !!(winSet(w).order || winSet(w).widths || (w.def.custom && w.def.spec.widths && Object.keys(w.def.spec.widths).length));
// A table's header presses (a window on its own; a merged one's come by its pull): only in Arrange.
function wireHeads(w) {
  const thead = w.body.querySelector("thead");
  if (!thead) return;
  thead.onpointerdown = e => {
    if (e.button || !ui.editing || w.inGroup) return;
    const h = headAt(w, e.clientX, e.clientY);
    if (!h) return;
    const op = colPress(w, h.id, h.grip, e.clientX);
    // The header is the column's, not the window's: the press never moves the window.
    e.stopPropagation();
    if (h.grip) e.preventDefault();
    const move = ev => op.move(ev.clientX);
    const end = () => {
      document.removeEventListener("pointermove", move);
      document.removeEventListener("pointerup", end);
      document.removeEventListener("pointercancel", end);
      op.end();
    };
    document.addEventListener("pointermove", move);
    document.addEventListener("pointerup", end);
    document.addEventListener("pointercancel", end);
  };
}
// What a table's layout depends on: its columns (their order and widths), compact mode, the text
// size and Arrange (its header's grips).
const tableKey = w => colsOf(w).join() + "/" + sizeKey(w) + (shareOn(w) ? "/share" : "") + "/" + colsKey(w);
// def: {cols: default column keys, nameW: name column width, sum(ps): footer, rows(ps): which
// players it lists (default all), note(): an extra line under the footer ({who, state, warn,
// tip} or null: none)}; the rank and
// name columns are added automatically. "My subgroup only" (cfg.groupOnly) was set in the old
// Tables tab; the hub's Defaults clears it.
function tableWindow(def) {
  const build = w => {
    // The text size (Settings) widens or narrows every column with its text; compact trims padding.
    // Widths dragged in Arrange (winopts widths, at Normal text) over each column's own.
    const share = shareOn(w), ws = winSet(w).widths || {};
    const cols = colsOf(w).map(c => Object.assign({k: c}, STATS[c],
      {w: colW(ws[c] || STATS[c].w + (share && c === "damage" ? SHARE_W : 0), w)}));
    w.colKey = tableKey(w);
    const px = {rank: colW(28, w), name: ws.name ? colW(ws.name, w) : boxW(def.nameW, w)};
    for (const c of cols) px[c.k] = c.w;
    const order = colsShown(w);
    w.body.style.width = order.reduce((n, id) => n + (px[id] || 0), 0) + "px";
    const heads = {rank: `<th data-col="rank">${colHead(w, "#", "rank")}</th>`,
      name: `<th class="l" data-k="name" data-col="name">${colHead(w, "Name", "name")}</th>`};
    for (const c of cols) heads[c.k] = `<th data-k="${c.k}" data-col="${c.k}" data-tip="${esc(c.tip)}">${colHead(w, esc(c.label), c.k)}</th>`;
    w.body.innerHTML = `<table class="ctab"><colgroup>` +
      order.map(id => `<col data-col="${esc(id)}" style="width:${px[id] || 0}px">`).join("") + `</colgroup><thead><tr>` +
      order.map(id => heads[id] || "").join("") +
      `</tr></thead><tbody></tbody></table><div class="empty"></div>` +
      `<div class="foot"><span class="sum"></span><span class="scroll"></span>` +
      (def.note ? `<span class="shr"><i></i><em></em></span>` : "") + `</div>`;
    // A click on a player opens their breakdown beside this window (again: closes it).
    w.body.querySelector("tbody").onclick = e => {
      const tr = e.target.closest("tr[data-acct]");
      if (tr && !ui.editing) openDetails(tr.dataset.acct, w, statOfClick(e, w));
    };
    w.body.querySelectorAll("th[data-k]").forEach(th => th.onclick = e => {
      if (!e.target.closest(".cgrip")) sortCol(w, th.dataset.k);
    });
    wireHeads(w);
  };
  return defineWindow(Object.assign({}, def, {
    table: true,
    mount: build,
    render(w) {
      if (tableKey(w) !== w.colKey) build(w);
      const cols = colsOf(w).map(k => Object.assign({k}, STATS[k]));
      const c = w.cfg;
      const k = c.sortKey === "name" || cols.some(x => x.k === c.sortKey) ? c.sortKey : cols[0].k;
      fightState(w);
      let ps = def.rows ? def.rows(players(w)) : players(w);
      const me = ps.find(p => p.me);
      if (c.groupOnly && me) ps = ps.filter(p => p.group === me.group);
      ps = ps.slice().sort((a, b) => {
        const x = a[k], y = b[k];
        const d = typeof x === "string" ? String(x).localeCompare(String(y)) : (x || 0) - (y || 0);
        return c.sortAsc ? d : -d;
      });
      const rows = rowsOf(w);
      w.offset = Math.max(0, Math.min(w.offset, ps.length - rows));
      const top = Math.max(1, ...ps.map(p => p[k] || 0).filter(v => typeof v === "number"));
      const shown = ps.slice(w.offset, w.offset + rows);
      const rk = rankOn(w), order = colsShown(w);
      // Damage % share: of everyone the window lists (My subgroup only: the subgroup).
      const dmgSum = shareOn(w) ? sumOf(ps, "damage") : 0;
      const cellText = (key, p) => key === "damage" && dmgSum > 0
        ? `${statText(key, p.damage)} (${fmt(Math.max(0, p.damage || 0) / dmgSum * 100)}%)` : statText(key, p[key]);
      w.body.querySelector("tbody").innerHTML = shown.map((p, i) => {
        const frac = (typeof p[k] === "number" ? Math.max(0, p[k]) / top * 100 : 0).toFixed(1);
        const cells = {rank: `<td>${w.offset + i + 1}</td>`, name: nameCell(p, frac)};
        for (const cc of cols) cells[cc.k] = `<td data-k="${cc.k}"${partial(STATS[cc.k], p) ? ' class="part"' : ""}>${cellText(cc.k, p)}</td>`;
        return `<tr class="p${p.me ? " me" : ""}" data-acct="${esc(p.account)}"${rowAttr(profCol(p.prof), frac, p.me)}>${layRow(order, cells)}</tr>`;
      }).join("") + blankRows(w, shown.length, rows, cols.length + (rk ? 2 : 1));
      const empty = w.body.querySelector(".empty");
      empty.style.display = shown.length || fullOn(w) ? "none" : "block";
      empty.textContent = emptyText(w);
      w.body.querySelector(".sum").textContent = ps.length ? footText(w, ps, (p, key) => axidpsCustom.statValue(p, key, 0, true), () => def.sum(ps, cols)) : "";
      w.body.querySelector(".scroll").textContent = ps.length > rows
        ? `${w.offset + 1}-${Math.min(ps.length, w.offset + rows)} of ${ps.length} (wheel)` : "";
      if (def.note) {
        // The sharing mark: a light and a short label in the footer; who's sharing in its tooltip.
        const n = def.note(), el = w.body.querySelector(".shr");
        el.style.display = n ? "" : "none";
        el.className = "shr" + (n ? " " + n.light : "");
        el.dataset.tip = n ? n.tip : "";
        el.lastChild.textContent = n ? n.who : "";
      }
      w.body.querySelectorAll("th[data-k]").forEach(th => th.classList.toggle("sort", th.dataset.k === k));
    },
  }));
}

// A chart's per-second values: each bucket averaged with the two before and after it, so a peak
// stays where it happened. Before the fight there was nothing (zeros); after the last bucket
// nothing is known yet, so the live edge averages what there is. The Timeline and Details charts
// share it, so the same damage peaks at the same height in both.
const SMOOTH_HALF = 1;
function smoothRate(series, bucketMs) {
  const n = series.length;
  return series.map((_, i) => {
    const end = Math.min(n, i + SMOOTH_HALF + 1);
    let sum = 0;
    for (let j = Math.max(0, i - SMOOTH_HALF); j < end; j++) sum += Number(series[j]) || 0;
    return sum / (end - (i - SMOOTH_HALF)) * 1000 / (bucketMs || 1000);
  });
}

tableWindow({
  id: "meter", blurb: ["Meter", "damage and DPS", "chart"], title: "Meter", open: true, nameW: 198,
  cfg: {sortKey: "damage", sortAsc: false, groupOnly: false},
  at: () => [60, 220],
  cols: ["damage", "dps", "down_contrib", "downs", "kills", "deaths", "taken"],
  sum: ps => `${ps.length} players · ${fmt(sumOf(ps, "damage"))} dmg · ${fmt(sumOf(ps, "dps"))} dps`,
});

tableWindow({
  id: "support", blurb: ["Support", "cleanses and strips", "users"], title: "Support", nameW: 158,
  cfg: {sortKey: "cleanses", sortAsc: false, groupOnly: false},
  at: () => besideMeter([], 0),
  cols: ["cleanses", "strips", "cc"],
  sum: ps => `${fmt(sumOf(ps, "cleanses"))} cleansed · ${fmt(sumOf(ps, "strips"))} stripped`,
});

tableWindow({
  id: "defense", blurb: ["Defense", "damage taken", "shield"], title: "Defense", nameW: 170,
  cfg: {sortKey: "taken", sortAsc: false, groupOnly: false},
  // Below the Support window (its height depends on the rows shown).
  at: () => {
    const sup = wins.find(v => v.id === "support");
    return besideMeter([], sup && isOpen(sup) ? sup.el.offsetHeight + 6 : 0);
  },
  cols: ["taken", "downed", "deaths"],
  sum: ps => `${fmt(sumOf(ps, "taken"))} taken · ${sumOf(ps, "downed")} downs · ${sumOf(ps, "deaths")} deaths`,
});

// Healing: the whole squad, per fight like damage. Squadmates running axidps share their heals
// and show in full; for anyone else only what passed between you is known (shown faint).
tableWindow({
  id: "healing", blurb: ["Healing", "healing and barrier by player", "plus"], title: "Healing", nameW: 170,
  cfg: {sortKey: "healing", sortAsc: false, groupOnly: false},
  at: () => besideMeter(["support", "fight"], 0),
  cols: ["healing", "barrier", "hps"],
  // Optional: barrier per second (a switch in the window's settings).
  extra: ["bps"],
  rows: ps => healingRows(ps, ui.live && ui.live.relay),
  sum: ps => `${fmt(sumOf(ps, "healing"))} healing · ${fmt(sumOf(ps, "barrier"))} barrier · ${ps.length} player${ps.length === 1 ? "" : "s"}`,
  // Who in the group runs axidps (hover: names, and who is sending right now).
  note: () => sharingLine(ui.live && ui.live.relay, ui.live && ui.live.players),
});

// Fight: squad totals for the current fight.
defineWindow({
  id: "fight", blurb: ["Fight", "squad totals", "swords"], title: "Fight",
  at: () => besideMeter(["support"], 0),
  mount(w) { w.body.innerHTML = `<div class="fcard"></div>`; },
  render(w) {
    fightState(w);
    const ps = players();
    const dur = ui.live && !ui.cleared && ui.live.fight ? ui.live.fight.duration_ms : 0;
    const me = ps.find(p => p.me) || {};
    const rows = [["Duration", axidpsKit.clock(dur)], ["Squad", ps.length],
      ["Damage", fmt(sumOf(ps, "damage"))], ["Squad DPS", fmt(sumOf(ps, "dps"))],
      ["Down contribution", fmt(sumOf(ps, "down_contrib"))],
      ["Enemies downed", sumOf(ps, "downs")], ["Kills", sumOf(ps, "kills")],
      ["Strips", sumOf(ps, "strips")], ["Cleanses", sumOf(ps, "cleanses")],
      ["Your healing", fmt((me.healing || 0) + (me.barrier || 0))],
      ["Damage taken", fmt(sumOf(ps, "taken"))], ["Downed", sumOf(ps, "downed")],
      ["Deaths", sumOf(ps, "deaths")]];
    w.body.firstChild.innerHTML = rows.map(([k, v]) => `<span>${esc(k)}</span><b>${esc(String(v))}</b>`).join("");
  },
});

// Timeline: squad damage per second over the fight, dealt and taken, as a 5 s rolling average.
defineWindow({
  id: "timeline", blurb: ["Timeline", "damage over time", "activity"], title: "Timeline",
  // Under the meter.
  at: ([sw, sh]) => {
    const m = wins.find(v => v.id === "meter"), [mx, my] = posOf(m);
    return [Math.max(0, Math.min(mx, sw - 430)), Math.max(0, Math.min(my + m.el.offsetHeight + 6, sh - 200))];
  },
  mount(w) {
    w.body.innerHTML = `<canvas class="chart" width="${boxW(420, w)}" height="${boxW(150, w)}"></canvas>` +
      `<div class="foot"><span><b class="good">dealt</b> · <b class="bad">taken</b> per second</span><span class="peak"></span></div>`;
    w.sizeKey = sizeKey(w);
  },
  render(w) {
    if (w.sizeKey !== sizeKey(w)) w.def.mount(w);
    fightState(w);
    const tl = ui.live && !ui.cleared ? ui.live.timeline : null;
    const key = `${JSON.stringify(tl)}|${theme.id}|${theme.s.font}|${sizeKey(w)}|${ui.cleared}`;
    if (w.drawn === key) return;
    w.drawn = key;
    const cv = w.body.querySelector("canvas"), g = cv.getContext("2d");
    const W = cv.width, H = cv.height, [padL, padB] = chartPads(), padT = 6, padR = 6;
    g.clearRect(0, 0, W, H);
    const bucket = (tl && tl.bucket_ms) || 1000;
    const out = smoothRate((tl && tl.out) || [], bucket), inc = smoothRate((tl && tl.in) || [], bucket);
    const n = Math.max(out.length, inc.length);
    const top = Math.max(1, ...out, ...inc);
    const x = i => padL + (n <= 1 ? 0 : i / (n - 1) * (W - padL - padR));
    const y = v => H - padB - v / top * (H - padB - padT);
    g.strokeStyle = T("line"); g.lineWidth = 1;
    g.font = chartFont(); g.fillStyle = T("text");
    for (const f of [0, 0.5, 1]) {
      const yy = Math.round(y(top * f)) + 0.5;
      g.beginPath(); g.moveTo(padL, yy); g.lineTo(W - padR, yy); g.stroke();
      if (n > 1) g.fillText(fmt(top * f), 2, yy + 3);
    }
    if (n > 1) {
      g.fillText("0:00", padL, H - 3);
      const end = axidpsKit.clock(n * bucket);
      g.fillText(end, W - padR - g.measureText(end).width, H - 3);
    }
    const line = (a, col) => {
      if (a.length < 2) return;
      g.strokeStyle = col; g.lineWidth = 1.5; g.beginPath();
      a.forEach((v, i) => i ? g.lineTo(x(i), y(v)) : g.moveTo(x(i), y(v)));
      g.stroke();
    };
    line(inc, T("bad"));
    line(out, T("good"));
    if (n < 2) {
      g.fillStyle = T("dim"); g.textAlign = "center";
      g.fillText(emptyText(), W / 2, H / 2); g.textAlign = "start";
    }
    w.body.querySelector(".peak").textContent = n > 1 ? `peak ${fmt(Math.max(...out))} dealt` : "";
  },
});

// ---- details: one player's breakdown, opened by clicking a row ------------------------------

// Not a window of its own: a click on a player's number in any window opens the breakdown of that
// stat (damage, healing, strips, boons, ...) beside that window; the same click again, or its ✕,
// closes it. It is never saved open and has no hub card. The core adds the breakdown of
// saved.detail (an account) to the feed; it reads the choice from ui.json, so the first numbers
// follow a second or two after the click.
const DETAIL_VIEWS = [
  ["damage", "Damage"], ["power", "Power"], ["condi", "Condi"], ["taken", "Taken"],
  ["healing", "Healing"], ["healing_in", "Heal in"], ["strips", "Strips"], ["cleanses", "Cleanses"], ["boons", "Boons"],
];
// Which view a stat opens (boon stats: "boons"; anything else: damage).
const STAT_VIEW = {damage: "damage", dps: "damage", down_contrib: "damage", downs: "damage", kills: "damage",
  power: "power", condi: "condi", taken: "taken", deaths: "taken", downed: "taken",
  healing: "healing", barrier: "healing", hps: "healing", bps: "healing", healing_in: "healing_in", barrier_in: "healing_in",
  strips: "strips", cleanses: "cleanses"};
function viewOfStat(k) {
  if (STAT_VIEW[k]) return STAT_VIEW[k];
  const st = STATS[k];
  return st && (st.kind === "boon" || st.kind === "boons") ? "boons" : "damage";
}
// The stat a click names: the cell's data-k, else the window's sort or first column.
function statOfClick(e, w) {
  const c = e.target.closest("[data-k]");
  if (c && c.dataset.k) return c.dataset.k;
  if (w.def.spec) return w.def.spec.sort && STATS[w.def.spec.sort.key] ? w.def.spec.sort.key : w.def.spec.stats[0].key;
  return (w.cfg.sortKey && STATS[w.cfg.sortKey]) ? w.cfg.sortKey : (w.def.cols || ["damage"])[0];
}
// Where Details opens (Options): beside the window it came from (whichever side fits), always on
// its right or left, or where it was last dragged. Dragged while open, it stays there until closed.
const DETAIL_AT = [["beside", "Beside"], ["right", "Right"], ["left", "Left"], ["last", "Where I last put it"]];
// Click through windows (Windows > Layout): the keys held to use a window ("": off). The host
// turns them into table flags; the DLL lets the mouse through to the game until they're held.
const CLICK_KEYS = [["", "Off"], ["alt", "Hold Alt"], ["ctrl", "Hold Ctrl"], ["shift", "Hold Shift"],
  ["alt+shift", "Hold Alt+Shift"], ["ctrl+shift", "Hold Ctrl+Shift"], ["ctrl+alt", "Hold Ctrl+Alt"]];
function openDetails(account, from, stat) {
  const w = wins.find(v => v.id === "details");
  if (!account) return;
  const view = viewOfStat(stat || "damage");
  if (isOpen(w) && saved.detail === account && ui.detailFrom === (from && from.id) && w.cfg.view === view) {
    closeDetails();
    return;
  }
  ui.detailFrom = from ? from.id : "";
  w.cfg.view = view;
  w.cfg.by = "skill";
  w.sort = null;
  saved.detail = account;
  saved.detail_skill = 0;
  saveNow();
  w.offset = 0;
  w.drawn = "";
  if (!isOpen(w)) setOpen(w, true); else renderAll();
}
function closeDetails() {
  const w = wins.find(v => v.id === "details");
  ui.detailMoved = null;
  saved.detail = "";
  saved.detail_skill = 0;
  saveNow();
  setOpen(w, false);
}
// Pinned Details: Pin on the Details title bar keeps that player's breakdown in a window of its
// own, where the player drags it, and the next click opens a fresh Details as before. saved.pins
// lists them ({id, account, skill, pos}; ui.json carries it, and core sends each one's breakdown in
// the feed's `pins`, in this order). They last until closed or AxiDPS restarts. Their places are
// kept here, not in saved.pos, so profiles (which switch saved.pos) leave them where they are.
const MAX_PINS = 4;
const pinOf = w => w && w.def.pinned ? (saved.pins || []).find(p => p.id === w.def.pinned) || null : null;
const detailsWins = () => wins.filter(w => w.id === "details" || w.def.pinned);
// A Details window's player (its account), its picked skill, and its breakdown in the feed.
function detAcct(w) {
  if (!w.def.pinned) return saved.detail || "";
  const p = pinOf(w);
  return p ? p.account : "";
}
function detSkill(w) {
  if (!w.def.pinned) return saved.detail_skill || 0;
  const p = pinOf(w);
  return p ? p.skill || 0 : 0;
}
function detData(w) {
  if (!ui.live || ui.cleared) return null;
  const want = detAcct(w);
  const i = w.def.pinned ? (saved.pins || []).findIndex(p => p.id === w.def.pinned) : -1;
  const d = !w.def.pinned ? ui.live.detail : i >= 0 && Array.isArray(ui.live.pins) ? ui.live.pins[i] : null;
  return d && d.account === want ? d : null;
}
// Pin the open Details: a pinned window takes its place (same spot, view and skill) and the
// Details that follows clicks closes, ready for the next one.
function pinDetails() {
  const w = wins.find(v => v.id === "details");
  if (!w || !isOpen(w) || !saved.detail) return;
  saved.pins = (saved.pins || []).filter(p => wins.some(v => v.def.pinned === p.id));
  if (saved.pins.length >= MAX_PINS) return;
  ui.pinSeq = (ui.pinSeq || 0) + 1;
  const id = "details:" + ui.pinSeq;
  saved.pins.push({id, account: saved.detail, skill: saved.detail_skill || 0, pos: posOf(w).slice(0, 2).map(Math.round)});
  saved.cfg[id] = {view: w.cfg.view, by: w.cfg.by};
  const pw = defineWindow(detailsDef(id));
  pw.sort = w.sort;
  closeDetails();
  setOpen(pw, true);
}
// Close a pinned Details: it goes for good.
function unpinDetails(w) {
  saved.pins = (saved.pins || []).filter(p => p.id !== w.def.pinned);
  delete saved.cfg[w.key];
  setOpen(w, false);
  removeWindow(w);
  delete ui.session[w.id];
  saveNow();
  renderAll();
}
// Beside the window it was opened from: to its right if it fits on screen, else to its left;
// level with its top, kept on screen. The middle of the screen when that window is gone.
// The skill panel counts while hidden too, so the side is chosen as if it were open: hovering a
// skill never moves the window. On the left the panel opens on the window's left (.dleft), away
// from the source window, and the window grows leftwards with its main part staying put.
function besideSource([sw, sh], el) {
  const src = wins.find(v => v.id === ui.detailFrom);
  const dw = el.offsetWidth || 600, dh = el.offsetHeight || 480;
  const kept = ui.detailMoved || (saved.detailAt === "last" && saved.detailPos);
  if (kept) {
    el.classList.remove("dleft");
    return [Math.max(0, Math.min(Math.round(kept[0]), sw - dw)), Math.max(0, Math.min(Math.round(kept[1]), sh - dh))];
  }
  if (!src || !isOpen(src)) {
    el.classList.remove("dleft");
    return [Math.max(0, Math.round(sw / 2 - dw / 2)), Math.max(0, Math.round(sh / 2 - dh / 2))];
  }
  const side = el.querySelector(".dside");
  const extra = side && !side.classList.contains("on") ? parseFloat(side.style.width) || 0 : 0;
  const at = besideWin(src, {el}, [sw, sh], dw + extra, saved.detailAt);
  el.classList.toggle("dleft", at.left);
  return at;
}
// Window `w` beside the open window `src` (as besideSource; a plugin window opened by another).
// `full`: the width that must fit to open on the right (default: the window's). The result's
// .left says it went to the left.
function besideWin(src, w, [sw, sh], full, side) {
  const el = w.el;
  const dw = el.offsetWidth || 600, dh = el.offsetHeight || 480;
  const [x, y] = posOf(src), gap = 6;
  const right = x + src.el.offsetWidth + gap;
  // side "right"/"left": that side (kept on screen); else whichever fits, the right first.
  const onLeft = side === "left" ? true : side === "right" ? false
    : !(right + (full || dw) <= sw || x - (full || dw) - gap < 0);
  const nx = onLeft ? x - dw - gap : right;
  const at = [Math.max(0, Math.min(Math.round(nx), sw - dw)), Math.max(0, Math.min(Math.round(y), sh - dh))];
  at.left = onLeft;
  return at;
}

// Skill and buff icons, from ArenaNet's API (the host lets the page reach only api.guildwars2.com
// for this, and render.guildwars2.com for the images). Conditions and boons are not skills there:
// their icons are listed here (as the API's skill facts give them).
const RENDER = "https://render.guildwars2.com/file/";
// Boons and conditions use the gw2-class-icons SVGs, shipped beside the page in icons/buffs/ (the
// packaging scripts copy them); anything else (Superspeed) stays on ArenaNet's render server.
const BUFF_SVGS = {
  720: "blind", 721: "crippled", 722: "chilled", 723: "poison", 725: "fury", 726: "vigor",
  727: "immobile", 736: "bleeding", 737: "burning", 738: "vulnerability", 740: "might", 742: "weakness",
  743: "aegis", 791: "fear", 861: "confusion", 19426: "torment", 26766: "slow", 27705: "taunt",
  1187: "quickness", 30328: "alacrity", 717: "protection", 718: "regeneration", 1122: "stability", 719: "swiftness",
  26980: "resistance", 873: "resolution",
};
const BUFF_ICONS = {
  5974: "E04392C3D8ED985125973AEB99D8460C483263F9/103458.png",
};
// id -> icon URL, or "" (none known); missing: not asked yet. Asked in batches.
const skillIcons = new Map([
  ...Object.entries(BUFF_ICONS).map(([id, f]) => [Number(id), RENDER + f]),
  ...Object.entries(BUFF_SVGS).map(([id, n]) => [Number(id), `icons/buffs/${n}.svg`]),
]);
const iconWanted = new Set();
let iconTimer = 0, iconFails = 0;
function skillIcon(id) {
  id = Number(id);
  if (!(id > 0)) return "";
  if (skillIcons.has(id)) return skillIcons.get(id);
  if (iconFails < 3) {
    iconWanted.add(id);
    if (!iconTimer) iconTimer = setTimeout(fetchIcons, 150);
  }
  return "";
}
async function fetchIcons() {
  iconTimer = 0;
  const ids = [...iconWanted].slice(0, 200);
  for (const id of ids) iconWanted.delete(id);
  if (!ids.length) return;
  try {
    const r = await fetch(`https://api.guildwars2.com/v2/skills?ids=${ids.join(",")}`);
    const list = r.ok || r.status === 206 ? await r.json() : r.status === 404 ? [] : null;
    if (!Array.isArray(list)) throw new Error(`status ${r.status}`);
    for (const id of ids) skillIcons.set(id, "");
    for (const s of list) {
      if (s && Number(s.id) > 0 && typeof s.icon === "string" && s.icon.startsWith(RENDER)) skillIcons.set(Number(s.id), s.icon);
    }
    iconFails = 0;
  } catch (e) {
    // Offline or refused: ask again later, up to three times in a row.
    iconFails += 1;
    for (const id of ids) iconWanted.add(id);
  }
  for (const w of detailsWins()) if (isOpen(w)) { w.drawnTable = ""; w.def.render(w); }
  if (iconWanted.size && iconFails < 3) iconTimer = setTimeout(fetchIcons, iconFails ? 5000 : 150);
}
const iconImg = id => {
  const u = skillIcon(id);
  return u ? `<img class="sk" src="${esc(u)}" alt="">` : `<i class="sk"></i>`;
};

// One view of the feed's breakdown: the chart's series and colour, the table's columns and rows,
// the footer, and the empty text. p: the player's row (boons come from it).
// A squad member's spec by account (for a feed row without one).
function specOf(account) {
  const p = account && players().find(x => x.account === account);
  return p && typeof p.spec === "string" ? p.spec : "";
}
function detailView(view, by, d, p) {
  const sum = a => a.reduce((n, v) => n + (Number(v) || 0), 0);
  const share = (v, t) => t ? (v / t * 100).toFixed(1) + "%" : "–";
  const dmgRows = list => {
    const total = sum(list.map(s => s.damage));
    return {total, rows: list.map(s => ({icon: s.id, name: s.name || `Skill ${s.id}`, v: s.damage, stat: s,
      keys: [s.damage, s.damage, s.hits, s.hits ? s.damage / s.hits : 0],
      cells: [fmt(s.damage), share(s.damage, total), int(s.hits), fmt(s.hits ? s.damage / s.hits : 0)]}))};
  };
  const dmgHead = ["Damage", "Share", "Hits", "Per hit"];
  const minus = (a, b) => a.map((v, i) => Math.max(0, v - (b[i] || 0)));
  if (view === "damage" || view === "power" || view === "condi") {
    const all = d ? d.skills_out : [];
    const list = view === "damage" ? all : all.filter(s => !!s.condi === (view === "condi"));
    const {total, rows} = dmgRows(list);
    for (const r of rows) r.panel = {kind: "dmg", total, casts: true};
    const series = !d ? [] : view === "damage" ? d.out : view === "condi" ? (d.out_condi || []) : minus(d.out, d.out_condi || []);
    const est = view !== "power" && p && (p.condi_est || 0) > 0;
    return {series, col: T("good"), head: dmgHead, rows, pick: "out", sum: `${fmt(total)} ${view === "damage" ? "" : view + " "}dealt` +
      (est ? " · condition damage estimated" : ""), empty: `No ${view === "damage" ? "damage" : view + " damage"} dealt this fight`};
  }
  if (view === "taken") {
    const {total, rows} = dmgRows(d ? d.skills_in : []);
    for (const r of rows) r.panel = {kind: "dmg", total, casts: false};
    const downs = d ? d.states.filter(s => s[1] === "down").length : 0;
    const deaths = d ? d.states.filter(s => s[1] === "dead").length : 0;
    return {series: d ? d.in : [], col: T("bad"), head: dmgHead, rows,
      sum: `${fmt(total)} taken · ${downs} down${downs === 1 ? "" : "s"} · ${deaths} death${deaths === 1 ? "" : "s"}`,
      empty: "No damage taken this fight"};
  }
  if (view === "healing" || view === "healing_in") {
    const out = view === "healing";
    const partial = d && out && !d.heal_full;
    if (by === "player") {
      const list = d ? (out ? d.heal_targets : d.heal_sources) || [] : [];
      const total = sum(list.map(h => h.healing + h.barrier));
      return {series: d ? (out ? d.heal_out : d.heal_in) || [] : [], col: T("accent"), byToggle: true,
        head: ["Healing", "Barrier", "Share"], nameHead: out ? "Healed" : "Healed by",
        rows: list.map(h => ({prof: h.prof, spec: h.spec || specOf(h.account), name: h.name || h.account || "Unknown",
          v: h.healing + h.barrier,
          keys: [h.healing, h.barrier, h.healing + h.barrier],
          cells: [fmt(h.healing), fmt(h.barrier), share(h.healing + h.barrier, total)]})),
        sum: `${fmt(total)} ${out ? "given" : "received"}` + (partial ? " · only what passed between you" : ""),
        empty: out ? "No healing given this fight" : "No healing received this fight"};
    }
    const list = d ? (out ? d.heals : d.heals_in) || [] : [];
    const total = sum(list.map(h => h.healing + h.barrier));
    return {series: d ? (out ? d.heal_out : d.heal_in) || [] : [], col: T("accent"), byToggle: true,
      head: ["Healing", "Barrier", "Share", "Hits"], pick: out ? "heal" : null,
      rows: list.map(h => ({icon: h.id, name: h.name || `Skill ${h.id}`, v: h.healing + h.barrier, stat: h,
        panel: {kind: "heal", total, casts: out},
        keys: [h.healing, h.barrier, h.healing + h.barrier, h.hits],
        cells: [fmt(h.healing), fmt(h.barrier), share(h.healing + h.barrier, total), int(h.hits)]})),
      sum: `${fmt(total)} ${out ? "given" : "received"}` + (partial ? " · only what passed between you" : ""),
      empty: out ? "No healing given this fight" : "No healing received this fight"};
  }
  if (view === "strips" || view === "cleanses") {
    const strips = view === "strips";
    const list = d ? (strips ? d.strips : d.cleanses) || [] : [];
    const total = sum(list.map(x => x.count));
    return {series: d ? (strips ? d.strip_series : d.cleanse_series) || [] : [], col: T("accent"), perSecond: false,
      head: ["Count", "Share"], nameHead: strips ? "Boon" : "Condition",
      rows: list.map(x => ({icon: x.id, name: x.name || `Buff ${x.id}`, v: x.count, keys: [x.count, x.count], cells: [int(x.count), share(x.count, total)]})),
      sum: `${int(total)} ${strips ? "stripped" : "cleansed"}`,
      empty: strips ? "No boons stripped this fight" : "No conditions cleansed this fight"};
  }
  // Boons: the row's uptime and generation, per boon.
  const C = axidpsCustom, f = ui.live && ui.live.fight, span = f ? Number(f.duration_ms) || 0 : 0;
  const rows = [];
  for (const b of C.SQUAD_BOONS) {
    const ms = p && p.boons && p.boons[b];
    if (!Array.isArray(ms) || !ms.some(v => v > 0)) continue;
    const vals = ["up", "self", "group", "squad"].map((m, i) => C.boonRate(`boon:${b}:${m}`, ms[i], span));
    rows.push({icon: b, name: STATS[`boon:${b}:up`].label, v: vals[0], keys: vals,
      cells: vals.map((v, i) => C.formatBoon(`boon:${b}:${["up", "self", "group", "squad"][i]}`, v))});
  }
  // The chart: the picked boon's uptime each second (render fills it in once the core sends it).
  return {series: [], perSecond: false, pick: "boon", col: T("accent"), head: ["Uptime", "Self", "Group", "Squad"], nameHead: "Boon", rows,
    sum: "generation per player of the subgroup and squad", empty: "No boons this fight"};
}

// ---- past fights ------------------------------------------------------------------------------
// Core lists the fights in its saved logs (fights.js). Picking one (the hub's Windows tab, or the
// Fights window) shows it in every window until Live is picked again or a new fight starts.
const viewingPast = () => !!(ui.live && ui.live.past != null);
function showFight(id) {
  id = id == null ? null : id;
  if ((saved.past == null ? null : saved.past) === id) return;
  saved.past = id;
  ui.pastSeen = false;
  // Clear fight hid the last fight; picking one shows what was picked.
  ui.cleared = false;
  counts.show();
  saveNow();
  renderAll();
}
// The stop shown now: the past fight core shows, else the one asked for (core reads it within a
// second), else live.
const fightNow = () => viewingPast() ? ui.live.past : saved.past == null ? null : saved.past;
// The live numbers' line: their fight's name and state ("EBG: Garrison · in combat 1:23").
function liveLine() {
  const d = ui.live;
  if (!d) return "waiting for core";
  if (d.past != null) {
    const st = d.live === "fight" ? "in combat" : d.live === "last" ? "last fight" : "out of combat";
    return st;
  }
  const s = axidpsKit.fightStatus(statusView()).text;
  return d.fight && d.fight.name ? d.fight.name + " · " + s : s;
}
const stopTitle = id => id == null ? "Live" : axidpsFights.title(axidpsFights.find(ui.live, id));
// A picked fight core is still reading from its log says so.
const stopSub = id => id == null ? liveLine()
  : axidpsFights.sub(axidpsFights.find(ui.live, id)) + (ui.live && ui.live.loading === id ? " · loading" : "");
// ◀ the shown fight ▶ (and, with `list`, its list button).
function fightNavHtml(list) {
  const cur = fightNow(), stops = axidpsFights.stops(ui.live), i = Math.max(0, stops.indexOf(cur));
  const btn = (dir, g, tip, off) => `<button class="fstep" data-fstep="${dir}"${off ? " disabled" : ""} data-tip="${tip}">${icon(g, 12)}</button>`;
  return `<div class="fnav${cur != null ? " past" : ""}">` + btn(-1, "chev-l", "Older fight", i >= stops.length - 1) +
    `<span class="nm"><b>${esc(stopTitle(cur))}</b><small>${esc(stopSub(cur))}</small></span>` +
    btn(1, "chev-r", "Newer fight", i <= 0) +
    (list ? `<button class="fstep" data-flist data-tip="Pick a fight">${icon("list", 12)}</button>` : "") + `</div>`;
}
function fightListHtml() {
  const cur = fightNow();
  return axidpsFights.stops(ui.live).map(id => `<button class="frow${id === cur ? " on" : ""}" data-fpick="${id == null ? "live" : id}">` +
    `<b>${esc(stopTitle(id))}</b><small>${esc(stopSub(id))}</small></button>`).join("");
}
// A click on a fight picker's parts; true if it was one.
function fightClick(e, w) {
  const t = e.target;
  const st = t.closest("[data-fstep]");
  if (st) { if (!st.disabled) showFight(axidpsFights.step(ui.live, fightNow(), Number(st.dataset.fstep))); return true; }
  const pk = t.closest("[data-fpick]");
  if (pk) { showFight(pk.dataset.fpick === "live" ? null : Number(pk.dataset.fpick)); if (w) w.listOpen = false; renderAll(); return true; }
  if (t.closest("[data-flist]")) { if (w) { w.listOpen = !w.listOpen; renderAll(); } return true; }
  return false;
}

// A window's own look (saved.win): bar: false hides its title bar, clear: true drops its
// background, as plugin windows can (theirs are saved.pwin, set by the plugin host). A window
// joined to others shows the joined window's bar and background.
const lookable = w => !!w && !w.def.plugin && !w.def.fixed && !w.def.session && !w.def.bare && !w.def.group && !w.def.editOnly;
function winLook(w) {
  if (!lookable(w)) return;
  const o = w.inGroup ? {} : winSet(w), cl = w.el.classList;
  cl.toggle("nobar", o.bar === false);
  cl.toggle("clear", o.clear === true);
  w.clear = o.clear === true;
}
// Fights: step back and forth through the past fights, or pick one from its list. Its page sets a
// Width (as tables' widths) and a Height (saved.win h): with a height the list stays open and fills
// it, so the window can sit beside others at their size.
defineWindow({
  id: "fights", blurb: ["Fights", "look back at past fights", "history"], title: "Fights",
  at: ([sw]) => [Math.max(0, Math.round(sw / 2 - 160)), 60],
  mount(w) {
    w.body.innerHTML = `<div class="fwin"><div class="fnavs"></div><div class="flist"></div></div>`;
    w.body.onclick = e => fightClick(e, w);
    w.sizeKey = sizeKey(w);
  },
  render(w) {
    if (w.sizeKey !== sizeKey(w)) w.def.mount(w);
    const fixH = fixedH(w), box = w.body.querySelector(".fwin");
    // Its own width (300) until one is set; then the body's (fitWidth) and the box fills it.
    const bw = widthOf(w) ? "" : boxW(300, w) + "px";
    if (box.style.width !== bw) box.style.width = bw;
    if (!widthOf(w) && w.body.style.width) w.body.style.width = "";
    const bh = fixH ? fixH + "px" : "";
    if (box.style.height !== bh) box.style.height = bh;
    box.classList.toggle("fixh", !!fixH);
    const nav = fightNavHtml(!fixH), list = fixH || w.listOpen ? fightListHtml() : "";
    const a = w.body.querySelector(".fnavs"), b = w.body.querySelector(".flist");
    if (a._html !== nav) { a._html = nav; a.innerHTML = nav; paintIcons(a); }
    if (b._html !== list) { b._html = list; b.innerHTML = list; }
    b.style.display = list ? "" : "none";
  },
});

// The Details window (id "details", it follows clicks) and each pinned one ("details:<n>",
// `pinned` its id in saved.pins): the same window, reading its own player (detAcct, detData).
const detailsDef = pinned => ({
  id: pinned || "details", title: "Details", session: true, fixed: true, pinned: pinned || "",
  cfg: {view: "damage", by: "skill"},
  tools: pinned ? [{id: "close", tip: "Close", label: "✕"}]
    : [{id: "pin", tip: "Pin: keep this player here; the next click opens a new Details", icon: "lucide:pin"},
      {id: "close", tip: "Close", label: "✕"}],
  tool(w, id) {
    if (id === "pin") pinDetails();
    else if (id === "close") { if (pinned) unpinDetails(w); else closeDetails(); }
  },
  // A pinned one sits where it was pinned or last dropped (kept on screen).
  at: pinned ? ([sw, sh], el) => {
    const p = (saved.pins || []).find(x => x.id === pinned), dw = el.offsetWidth || 600, dh = el.offsetHeight || 480;
    const [x, y] = p && Array.isArray(p.pos) ? p.pos : [sw / 2 - dw / 2, sh / 2 - dh / 2];
    return [Math.max(0, Math.min(Math.round(x), sw - dw)), Math.max(0, Math.min(Math.round(y), sh - dh))];
  } : besideSource,
  mount(w) {
    w.body.style.width = "";
    w.body.innerHTML = `<div class="dmain" style="width:${boxW(620, w)}px"><div class="dhead"><span class="who"></span><div class="seg by">` +
      `<button data-by="skill">By skill</button><button data-by="player">By player</button></div></div>` +
      `<div class="seg views">` + DETAIL_VIEWS.map(([k, label]) => `<button data-view="${k}">${label}</button>`).join("") + `</div>` +
      `<canvas class="chart" width="${boxW(620, w)}" height="${boxW(140, w)}"></canvas>` +
      `<table class="dtab"></table><div class="empty"></div>` +
      `<div class="foot"><span class="sum"></span><span class="scroll"></span></div></div>` +
      `<div class="dside" style="width:${boxW(210, w)}px"><div class="din"><div class="dtop"></div><div class="dscroll"></div></div></div>`;
    w.body.querySelectorAll("[data-view]").forEach(b => b.onclick = () => {
      w.cfg.view = b.dataset.view; w.offset = 0; w.drawn = ""; w.drawnTable = ""; w.pin = 0; w.hover = 0; pickSkill(w, 0); save(); w.def.render(w);
    });
    // The table is rebuilt whole when the view changes (colgroup, header and rows in one write, as
    // the player tables do): rewriting its parts one by one left the old view's rows on screen in
    // game. So its handlers sit on the table, which stays.
    const table = w.body.querySelector(".dtab"), side = w.body.querySelector(".dside");
    w.layoutKey = "";
    table.onclick = e => {
      // A header click sorts by that column (again: the other way); the name column sorts A-Z first.
      const th = e.target.closest("th[data-col]");
      if (th) {
        const col = Number(th.dataset.col), cur = w.sort || {};
        w.sort = cur.col === col ? {col, asc: !cur.asc} : {col, asc: col < 0};
        w.offset = 0; w.drawnTable = ""; w.def.render(w);
        return;
      }
      // A skill row click marks its casts and its damage per second on the chart (again: clears).
      // The skill panel (beside the rows, on the side away from the source window) also opens;
      // clicking the same row again closes both.
      const tr = e.target.closest("tbody tr[data-panel], tbody tr[data-skill]");
      if (!tr) return;
      const id = Number(tr.dataset.panel || tr.dataset.skill);
      // A boon stays charted (clicking it again keeps it).
      if (w.cfg.view === "boons") pickSkill(w, id);
      else if (tr.dataset.skill) pickSkill(w, detSkill(w) === id ? 0 : id);
      else w.pin = w.pin === id ? 0 : id;
      w.hover = 0;
      w.drawn = ""; w.drawnTable = ""; w.def.render(w);
    };
    // Hovering a skill row shows its panel until the pointer leaves the rows (or the panel).
    table.onmouseover = e => {
      const tr = e.target.closest("tbody tr[data-panel]");
      const id = tr ? Number(tr.dataset.panel) : 0;
      if (id && id !== w.hover) { w.hover = id; w.def.render(w); }
    };
    const leave = e => {
      if (e.relatedTarget && (table.contains(e.relatedTarget) || side.contains(e.relatedTarget))) return;
      if (w.hover) { w.hover = 0; w.def.render(w); }
    };
    table.onmouseleave = leave;
    side.onmouseleave = leave;
    w.body.querySelectorAll("[data-by]").forEach(b => b.onclick = () => {
      w.cfg.by = b.dataset.by; w.offset = 0; w.drawnTable = ""; w.drawn = ""; w.pin = 0; w.hover = 0; pickSkill(w, 0); save(); w.def.render(w);
    });
    w.sizeKey = sizeKey(w);
  },
  render(w) {
    if (w.sizeKey !== sizeKey(w)) w.def.mount(w);
    fightState(w);
    const want = detAcct(w);
    const d = detData(w);
    // Pin: only with a player open, and while fewer than MAX_PINS are pinned.
    const pinBtn = w.tools && w.tools.querySelector('[data-tool="pin"]');
    if (pinBtn) {
      const full = (saved.pins || []).length >= MAX_PINS;
      pinBtn.disabled = !want || full;
      pinBtn.dataset.tip = full ? `Up to ${MAX_PINS} pinned at once: close one first`
        : "Pin: keep this player here; the next click opens a new Details";
    }
    const view = DETAIL_VIEWS.some(([k]) => k === w.cfg.view) ? w.cfg.view : "damage";
    const by = w.cfg.by === "player" ? "player" : "skill";
    w.body.querySelectorAll("[data-view]").forEach(b => b.classList.toggle("on", b.dataset.view === view));
    w.body.querySelectorAll("[data-by]").forEach(b => b.classList.toggle("on", b.dataset.by === by));
    const p = players().find(x => x.account === want);
    const name = d ? d.name : p ? p.name : want;
    const spec = d ? d.spec : p && p.spec;
    // The player's profession colour paints the name, the bars and the chart (else the view's).
    const prof = d && d.prof !== undefined ? d.prof : p ? p.prof : undefined;
    const cls = prof !== undefined && PROF[prof] ? profCol(prof) : null;
    w.body.querySelector(".who").innerHTML = (spec ? `<img class="spec" src="icons/${encodeURIComponent(spec)}.png" alt="">` : "") +
      `<b${cls ? ` style="color:${cls}"` : ""}>${esc(name)}</b><small>${esc(want)}</small>`;
    const v = detailView(view, by, d, p);
    if (cls) v.col = cls;
    w.body.querySelector(".seg.by").style.visibility = v.byToggle ? "visible" : "hidden";
    // The table: columns per view (rebuilt when the view changes).
    const layout = `${view}|${by}|${sizeKey(w)}`;
    const relayout = w.layoutKey !== layout;
    if (relayout) {
      if (w.layoutKey && w.layoutKey.split("|")[0] !== view) w.sort = null;
      w.layoutKey = layout;
    }
    // Sorted by the clicked column; the feed's order (largest first) until one is clicked.
    const so = w.sort;
    const rows = !so ? v.rows : v.rows.slice().sort((a, b) => {
      const d = so.col < 0 ? String(a.name).localeCompare(String(b.name))
        : (Number(a.keys && a.keys[so.col]) || 0) - (Number(b.keys && b.keys[so.col]) || 0);
      return so.asc ? d : -d;
    });
    let pick = v.pick && rows.some(r => r.icon === detSkill(w)) ? detSkill(w) : 0;
    // Boons always chart one: the first until another is clicked.
    if (v.pick === "boon" && !pick && rows.length) { pick = rows[0].icon; pickSkill(w, pick); }
    const boonUp = v.pick === "boon" && d && d.boon && d.boon.id === pick ? d.boon.up || [] : null;
    if (v.pick === "boon") {
      // Uptime in % per second; Might and Stability as average stacks.
      const stacks = [740, 1122].includes(pick), bucket = (d && d.bucket_ms) || 1000;
      v.series = boonUp ? boonUp.map(ms => stacks ? ms / 1000 : Math.min(100, ms / bucket * 100)) : [];
    }
    w.offset = Math.max(0, Math.min(w.offset, rows.length - rowsOf(w)));
    const shown = rows.slice(w.offset, w.offset + rowsOf(w));
    const top = Math.max(1, ...rows.map(r => r.v));
    const html = shown.map(r => {
      const frac = (Math.max(0, r.v) / top * 100).toFixed(1);
      const col = r.prof !== undefined ? profCol(r.prof) : v.col;
      const lead = r.icon !== undefined ? iconImg(r.icon)
        : r.spec ? `<img class="sk spec" src="icons/${encodeURIComponent(r.spec)}.png" alt="">` : "";
      const sel = v.pick && r.icon !== undefined;
      const on = v.pick ? sel && r.icon === pick : r.panel && r.icon === w.pin;
      return `<tr class="p${on ? " sel" : ""}"${sel ? ` data-skill="${r.icon}"` : ""}${r.panel ? ` data-panel="${r.icon}"` : ""}${rowAttr(col, frac)}>` +
        `<td class="l name" style="border-left-color:${col};--pc:${col};background:${nameBar(col, frac, false)}">` +
        `${lead}${esc(r.name)}</td>` + r.cells.map(c => `<td>${esc(c)}</td>`).join("") + `</tr>`;
    }).join("");
    if (relayout) {
      w.drawnTable = html;
      w.body.querySelector(".dtab").innerHTML = `<colgroup><col>` +
        v.head.map(() => `<col style="width:${colW(78, w)}px">`).join("") + `</colgroup>` +
        `<thead><tr><th class="l" data-col="-1">${esc(v.nameHead || "Skill")}</th>` +
        v.head.map((h, i) => `<th data-col="${i}">${esc(h)}</th>`).join("") + `</tr></thead><tbody>${html}</tbody>`;
    } else if (w.drawnTable !== html) { w.drawnTable = html; w.body.querySelector(".dtab tbody").innerHTML = html; }
    w.body.querySelectorAll("th[data-col]").forEach(th => th.classList.toggle("sort", !!so && Number(th.dataset.col) === so.col));
    const empty = w.body.querySelector(".empty");
    empty.style.display = shown.length ? "none" : "block";
    empty.textContent = !want ? "Click a player's number in a window" : !d ? (ui.live && ui.live.state === "idle"
      ? emptyText() : "Loading…") : v.empty;
    const pickRow = pick && rows.find(r => r.icon === pick);
    const nCasts = pick && d && Array.isArray(d.casts) ? d.casts.filter(c => c[1] === pick).length : 0;
    w.body.querySelector(".sum").textContent = !d ? "" : v.pick === "boon"
      ? (pickRow ? `${pickRow.name}: ${[740, 1122].includes(pick) ? "average stacks" : "uptime %"} per second · click a boon to chart it` : v.sum)
      : pickRow
      ? `${pickRow.name}: ${nCasts ? `${int(nCasts)} cast${nCasts === 1 ? "" : "s"}` : "no casts (it comes from another skill or a trait)"}`
      : v.sum + (v.pick ? " · click a skill for its casts" : "");
    w.body.querySelector(".scroll").textContent = v.rows.length > rowsOf(w)
      ? `${w.offset + 1}-${Math.min(v.rows.length, w.offset + rowsOf(w))} of ${v.rows.length} (wheel)` : "";
    // The skill panel: the hovered row's, else the clicked one's.
    const shownId = w.hover || (v.pick ? pick : w.pin) || 0;
    const prow = shownId && rows.find(r => r.icon === shownId && r.panel);
    const side = w.body.querySelector(".dside");
    const ph = prow ? skillPanel(prow, d) : "";
    if (w.drawnPanel !== ph) {
      w.drawnPanel = ph;
      side.classList.toggle("on", !!prow);
      if (prow) {
        side.style.setProperty("--cls", v.col);
        const [top, body] = ph.split("\u0000");
        side.querySelector(".dtop").innerHTML = top;
        side.querySelector(".dscroll").innerHTML = body;
      }
      scheduleReport();
    }
    const cv = w.body.querySelector("canvas");
    cv.style.display = v.series ? "block" : "none";
    if (v.series) drawDetail(w, d, v.series, v.col, view, v.perSecond !== false,
      pick && v.pick !== "boon" ? {id: pick, of: v.pick} : null);
  },
});
defineWindow(detailsDef(""));
// The Details skill panel for row `r`: its header and its scrolling stats, split by a NUL.
function skillPanel(r, d) {
  const s = r.stat || {}, p = r.panel;
  const f = ui.live && ui.live.fight, secs = f ? (Number(f.duration_ms) || 0) / 1000 : 0;
  const amount = p.kind === "heal" ? (s.healing || 0) + (s.barrier || 0) : s.damage || 0;
  const pct = (n, of) => of ? (n / of * 100).toFixed(1) + "%" : "–";
  const kv = list => `<div class="kv">` + list.map(([k, v]) => `<span>${esc(k)}</span><b>${esc(v)}</b>`).join("") + `</div>`;
  const sec = t => `<div class="sec">${esc(t)}</div>`;
  const bar = (label, n, of) => `<div class="cbl">${esc(label)} ${pct(n, of)}</div>` +
    `<div class="cb"><div style="width:${of ? Math.min(100, n / of * 100).toFixed(1) : 0}%"></div></div>`;
  const top = `<h4>${iconImg(r.icon)}<span>${esc(r.name)}</span></h4><div class="dbig">${fmt(amount)}` +
    ` <small>· ${pct(amount, p.total)}${secs > 0 ? ` · ${fmt(amount / secs)}/s` : ""}</small></div>`;
  const hits = s.hits || 0;
  let body = "";
  if (p.casts && !s.condi) {
    const n = d && Array.isArray(d.casts) ? d.casts.filter(c => c[1] === r.icon).length : 0;
    body += sec("Casts") + kv(n ? [["Activations", int(n)], ["Hits per cast", (hits / n).toFixed(1)]]
      : [["Activations", "none"]]);
  }
  if (p.kind === "heal") {
    body += sec("Hits") + kv([["Hits", int(hits)], ["Healing", fmt(s.healing || 0)], ["Barrier", fmt(s.barrier || 0)],
      ["Per hit", fmt(hits ? amount / hits : 0)]]);
    return top + "\u0000" + body;
  }
  body += sec(s.condi ? "Ticks" : "Hits") + kv([[s.condi ? "Ticks" : "Hits", int(hits)], ["Min", fmt(s.min || 0)],
    ["Avg", fmt(hits ? amount / hits : 0)], ["Max", fmt(s.max || 0)]]);
  if (!s.condi) {
    body += bar("Crit", s.crit || 0, hits) + bar("Glance", s.glance || 0, hits);
    const avoided = [["Blocked", s.block], ["Evaded", s.evade], ["Missed (blind)", s.miss], ["Absorbed", s.absorb],
      ["Interrupts", s.interrupt]];
    body += sec("Avoided") + kv(avoided.map(([k, n]) => [k, int(n)]).concat([["On barrier", fmt(s.barrier || 0)]]));
  }
  return top + "\u0000" + body;
}
// The chart: the view's amount per second (smoothRate, as the Timeline), downs and deaths marked.
function drawDetail(w, d, series, col, view, perSecond, pick) {
  // The selected skill: its amount per bucket (once the core sends it) and its cast starts.
  const sk = pick && d && d.skill && d.skill.id === pick.id ? d.skill[pick.of] || [] : null;
  const casts = pick && d && Array.isArray(d.casts) ? d.casts.filter(c => c[1] === pick.id).map(c => c[0]) : [];
  const key = `${JSON.stringify(series)}|${d ? JSON.stringify(d.states) : ""}|${view}|${theme.id}|${theme.s.font}|${sizeKey(w)}` +
    `|${pick ? pick.id : ""}|${JSON.stringify(sk)}|${casts.length}`;
  if (w.drawn === key) return;
  w.drawn = key;
  const cv = w.body.querySelector("canvas"), g = cv.getContext("2d");
  const W = cv.width, H = cv.height, [padL, padB] = chartPads(), padT = 8, padR = 8;
  g.clearRect(0, 0, W, H);
  const bucket = (d && d.bucket_ms) || 1000;
  const a = smoothRate(series, perSecond ? bucket : 1000);
  const bars = sk ? sk.map(v => (Number(v) || 0) * 1000 / bucket) : [];
  const n = a.length, top = Math.max(1, ...a, ...bars);
  const x = i => padL + (n <= 1 ? 0 : i / (n - 1) * (W - padL - padR));
  const y = v => H - padB - v / top * (H - padB - padT);
  g.strokeStyle = T("line"); g.lineWidth = 1;
  g.font = chartFont(); g.fillStyle = T("text");
  for (const f of [0, 0.5, 1]) {
    const yy = Math.round(y(top * f)) + 0.5;
    g.beginPath(); g.moveTo(padL, yy); g.lineTo(W - padR, yy); g.stroke();
    if (n > 1) g.fillText(perSecond ? fmt(top * f) : (top * f).toFixed(top < 10 ? 1 : 0), 2, yy + 3);
  }
  if (n < 2) {
    g.fillStyle = T("dim"); g.textAlign = "center";
    g.fillText(d ? "Not enough of the fight yet" : "", W / 2, H / 2); g.textAlign = "start";
    return;
  }
  g.fillText("0:00", padL, H - 3);
  const end = axidpsKit.clock(n * bucket);
  g.fillText(end, W - padR - g.measureText(end).width, H - 3);
  // Downs (dashed) and deaths (solid) across the chart.
  for (const [at, st] of d.states) {
    if (st === "up") continue;
    const xx = Math.round(x(Math.min(n - 1, at / bucket))) + 0.5;
    g.strokeStyle = st === "dead" ? T("bad") : T("dim");
    g.setLineDash(st === "dead" ? [] : [3, 3]);
    g.beginPath(); g.moveTo(xx, padT); g.lineTo(xx, H - padB); g.stroke();
  }
  g.setLineDash([]);
  g.fillStyle = alpha(col, pick ? 0.08 : 0.18);
  g.beginPath(); g.moveTo(x(0), y(0));
  a.forEach((v, i) => g.lineTo(x(i), y(v)));
  g.lineTo(x(n - 1), y(0)); g.closePath(); g.fill();
  g.strokeStyle = pick ? alpha(col, 0.45) : col; g.lineWidth = 1.5; g.beginPath();
  a.forEach((v, i) => i ? g.lineTo(x(i), y(v)) : g.moveTo(x(i), y(v)));
  g.stroke();
  if (!pick) return;
  // The skill's own amount each second, as bars (not smoothed), under its cast marks.
  const bw = Math.max(1, (W - padL - padR) / Math.max(1, n - 1) - 1);
  g.fillStyle = col;
  bars.forEach((v, i) => {
    if (v <= 0 || i >= n) return;
    const yy = y(v);
    g.fillRect(Math.round(x(i) - bw / 2), yy, Math.max(1, Math.round(bw)), H - padB - yy);
  });
  // A cast: a tick along the top.
  g.strokeStyle = T("title"); g.lineWidth = 1;
  for (const at of casts) {
    const xx = Math.round(x(Math.min(n - 1, at / bucket))) + 0.5;
    g.beginPath(); g.moveTo(xx, padT); g.lineTo(xx, padT + 7); g.stroke();
  }
}
// The skill the Details chart marks (saved: the core sends its numbers per second).
function pickSkill(w, id) {
  if (detSkill(w) === id) return;
  const p = pinOf(w);
  if (p) p.skill = id;
  else if (!w.def.pinned) saved.detail_skill = id;
  saveNow();
}

// ---- custom windows (saved.custom: the player's specs; see custom.js) ------------------------

const NO_VIEW = {players: [], seconds: 0};
// The base keys a stat is counted from (dps: damage; hps: healing and barrier).
const baseOf = k => STATS[k].rate || [k];
// A custom window cell's text: a share in % ("–" when the sum is zero), counted totals as whole
// numbers, everything else with fmt.
// A boon stat reads as % (stacks for Might and Stability); key is the boon's own key in a boons
// window, whose cells are measures.
// A pair stat (Dmg (DPS)) shows its rate in brackets: player p over `view`; a pair.share stat also
// its share (the row's shares, from computeRows).
function customText(s, v, key, p, view, share) {
  if (STATS[s.key].kind === "boon" || STATS[s.key].kind === "boons") return axidpsCustom.formatBoon(key || s.key, v);
  const pr = STATS[s.key].pair;
  if (pr) {
    const extra = [];
    if (pr.rate && p && view) extra.push(fmt(axidpsCustom.statValue(p, pr.rate, view.seconds, !!view.live)));
    if (pr.share) extra.push(share == null ? "–" : fmt(share) + "%");
    return extra.length ? `${fmt(v)} (${extra.join(", ")})` : fmt(v);
  }
  if (s.as === "share") return v == null ? "–" : fmt(v) + "%";
  return STATS[s.key].count && s.as === "total" ? int(v) : fmt(v);
}
// A bars window's value: every stat, the first and the rest in brackets as arcdps writes them,
// "278.9k (9,891/s, 20%)". A per second stat says so (no column header to). A pair (Damage (DPS,
// %)) gives its total and each bracketed number as parts of their own, and a number already on
// the bar is not shown again: Damage, DPS and Damage (% share) read "245k (483/s, 85%)", not
// "245k (483/s, 245k (85%))". Parts are told apart by the stat they show, never by their text.
function barText(stats, r, p, view) {
  const parts = [], seen = new Set();
  const add = (id, text) => { if (!seen.has(id)) { seen.add(id); parts.push(text); } };
  // A rate stat is its base per second (DPS: damage), whichever column brings it.
  const perS = key => `${STATS[key] && STATS[key].rate ? STATS[key].rate.join("+") : key}:per_s`;
  stats.forEach((s, j) => {
    const t = customText(s, r.values[j], null, p, view, r.shares && r.shares[j]);
    const pr = STATS[s.key] && STATS[s.key].pair;
    const m = pr && /^(.*?) \((.*)\)$/.exec(t);
    if (!m) {
      const rate = j && s.as === "per_s" && r.values[j] != null ? "/s" : "";
      return add(s.as === "per_s" ? perS(s.key) : `${s.key}:${s.as}`, t + rate);
    }
    const total = pr.total.join("+"), extra = m[2].split(", ");
    add(`${total}:total`, m[1]);
    if (pr.rate) add(perS(pr.rate), extra[0] === "–" ? extra[0] : extra[0] + "/s");
    if (pr.share) add(`${total}:share`, extra[extra.length - 1]);
  });
  return parts.length < 2 ? parts[0] : `${parts[0]} (${parts.slice(1).join(", ")})`;
}
// A boon cell's bar (spec.cells "bars"): as wide as its value, red to green, a shade lighter at
// its end. A 1 px gap at the right and top and bottom keeps neighbouring full cells apart.
// The td's attributes for it ("" for plain cells, no number, zero or a stat that is not a boon).
function boonCellAttrs(spec, key, v) {
  const b = spec.cells === "bars" ? axidpsCustom.boonBar(key, v) : null;
  if (!b || !b.frac) return "";
  const pct = (b.frac * 100).toFixed(1);
  return ` class="bb" style="background:linear-gradient(to right, hsl(${b.hue} 62% 30% / .8), hsl(${b.hue} 70% 42% / .85))` +
    ` left center / calc(${pct}% - 1px) calc(100% - 2px) no-repeat"`;
}
// A % cell's colour (spec.pcts "scale"): red at 0% to green at 100%, in the theme's own bad and
// good colours, kept readable on its background. "" when off or the cell is no %.
function pctAttrs(spec, key, as, v) {
  const f = spec.pcts === "scale" ? axidpsCustom.pctFrac(key, as, v) : null;
  return f == null ? "" : ` style="color:${axidpsCustom.pctInk(f, T("bad"), T("good"), T("bg"))}"`;
}
// The table has a % column for spec.pcts to colour.
const hasPcts = spec => spec.rows === "boons" || spec.stats.some(s => axidpsCustom.pctFrac(s.key, s.as, 0) !== null);
const statHead = s => axidpsCustom.headText(s);
const statTip = s => STATS[s.key].tip + (s.as === "share" ? " (% of everyone shown)" :
  s.as === "per_s" && !STATS[s.key].rate ? " per second" : "");
// The numbers a spec's span covers: the live feed (fight), else the history; nothing after Clear fight.
function customView(spec, w) {
  if (spec.span === "fight" || viewingPast()) {
    const d = feedOf(w), f = d && d.fight;
    return {players: players(w), seconds: f ? (Number(f.duration_ms) || 0) / 1000 : 0, live: true};
  }
  if (ui.cleared) return NO_VIEW;
  return spanHistory.view(spec.span) || NO_VIEW;
}
// Chart line colours: the theme's accent, good and bad, then fixed inks.
const CHART_INKS = ["accent", "good", "bad", "#e0af68", "#bb9af7", "#7dcfff", "#ff9e64", "dim"];
const chartInk = i => { const c = CHART_INKS[i % CHART_INKS.length]; return c[0] === "#" ? c : T(c); };
// A chart's lines: per stat, the per-second values summed over "who", as a 5 s rolling average
// (the Timeline's). Computed again only when a new whole fight second arrives, the spec changes or
// the history starts over; series() then adds only the new seconds (w.series keeps its lines).
function chartData(w, spec) {
  const f = ui.live && ui.live.fight;
  const key = JSON.stringify(spec) + "|" + (f ? Math.floor((Number(f.duration_ms) || 0) / 1000) : -1) + "|" + chartGen;
  if (w.chartKey === key) return w.chart;
  w.series = w.series || {};
  const ser = spanHistory.series(spec.stats.map(s => baseOf(s.key)), ps => axidpsCustom.filterWho(ps, spec.who), w.series);
  const n = ser.values.length ? ser.values[0].length : 0;
  // fight and session: the whole fight; last:N the last N seconds.
  const m = /^last:(\d+)$/.exec(spec.span);
  const from = m ? Math.max(0, n - Number(m[1])) : 0;
  const smooth = a => {
    const out = new Array(n - from);
    const start = Math.max(0, from - 4);
    let sum = 0;
    for (let i = start; i < n; i++) {
      sum += a[i];
      if (i - 5 >= start) sum -= a[i - 5];
      if (i >= from) out[i - from] = sum / Math.min(i + 1, 5) * 1000 / ser.step;
    }
    return out;
  };
  const lines = ser.values.map(smooth);
  w.chartKey = key;
  w.chart = {t0: ser.t0 + from * ser.step, step: ser.step, lines};
  return w.chart;
}
// The chart look, drawn like the Timeline plugin: three grid lines with values, the start and end
// times, one 1.5 px line per stat.
function drawChart(w, spec) {
  // A past fight keeps no per-second history of its own: no lines.
  const data = ui.cleared || viewingPast() ? null : chartData(w, spec);
  // A stat past the history's chart stat cap has no line.
  const capped = spec.stats.some(s => baseOf(s.key).some(k => !spanHistory.isTracked(k)));
  const drawKey = `${w.chartKey}|${ui.cleared}|${viewingPast()}|${theme.id}|${theme.s.font}|${capped}`;
  if (w.drawn === drawKey) return;
  w.drawn = drawKey;
  const cv = w.body.querySelector("canvas"), g = cv.getContext("2d");
  const W = cv.width, H = cv.height, [padL, padB] = chartPads(), padT = 6, padR = 6;
  g.clearRect(0, 0, W, H);
  const lines = data ? data.lines : [];
  const n = lines.length ? lines[0].length : 0;
  let top = 1;
  for (const a of lines) for (const v of a) if (v > top) top = v;
  const x = i => padL + (n <= 1 ? 0 : i / (n - 1) * (W - padL - padR));
  const y = v => H - padB - v / top * (H - padB - padT);
  g.strokeStyle = T("line"); g.lineWidth = 1;
  g.font = chartFont(); g.fillStyle = T("text");
  for (const fr of [0, 0.5, 1]) {
    const yy = Math.round(y(top * fr)) + 0.5;
    g.beginPath(); g.moveTo(padL, yy); g.lineTo(W - padR, yy); g.stroke();
    if (n > 1) g.fillText(fmt(top * fr), 2, yy + 3);
  }
  if (n > 1) {
    g.fillText(axidpsKit.clock(data.t0), padL, H - 3);
    const end = axidpsKit.clock(data.t0 + n * data.step);
    g.fillText(end, W - padR - g.measureText(end).width, H - 3);
  }
  // The first stat on top.
  for (let k = lines.length - 1; k >= 0; k--) {
    const a = lines[k];
    if (a.length < 2) continue;
    g.strokeStyle = chartInk(k); g.lineWidth = 1.5; g.beginPath();
    a.forEach((v, i) => i ? g.lineTo(x(i), y(v)) : g.moveTo(x(i), y(v)));
    g.stroke();
  }
  if (n < 2) {
    g.fillStyle = T("dim"); g.textAlign = "center";
    g.fillText(emptyText(), W / 2, H / 2);
    g.textAlign = "start";
  }
  const st = STATS[spec.stats[0].key];
  w.body.querySelector(".peak").textContent = capped ? `chart stat limit (${axidpsCustom.CHART_KEYS}) reached`
    : n > 1 ? `peak ${fmt(Math.max(...lines[0]))} ${st.label.toLowerCase()}${st.rate ? "" : "/s"}` : "";
}

// A custom window's body for its look (again whenever the spec, compact mode or the text size changes).
function buildCustom(w) {
  const spec = w.def.spec;
  // A click on a player (not the Total row) opens their breakdown beside this window.
  w.body.onclick = e => {
    const r = e.target.closest("[data-acct]");
    if (r && r.dataset.acct && !ui.editing) openDetails(r.dataset.acct, w, statOfClick(e, w));
  };
  w.layout = customKey(w);
  w.drawn = "";
  const foot = `<div class="foot"><span class="sum"></span><span class="scroll"></span></div>`;
  if (spec.look === "table") {
    const C = axidpsCustom, ws = spec.widths || {};
    // Widths are kept at Normal text (spec.widths, set by dragging a header's right edge).
    const cols = spec.stats.map(s => {
      const id = C.colId(s);
      // An icon header's column is never narrower than its icon, which would cut the icon off.
      const ic = spec.heads === "icons" && STATS[s.key].kind === "boon";
      return {s, id, ic, w: colW(Math.max(ws[id] || C.colWidth(s, spec.heads), ic ? C.ICON_COL : 0), w)};
    });
    const px = {rank: colW(28, w), name: ws.name ? colW(ws.name, w) : boxW(170, w)};
    const heads = {rank: `<th data-col="rank">${colHead(w, "#", "rank")}</th>`,
      name: `<th class="l" data-k="name" data-col="name">${colHead(w, "Name", "name")}</th>`};
    for (const c of cols) {
      px[c.id] = c.w;
      heads[c.id] = `<th data-k="${c.s.key}" data-col="${esc(c.id)}" data-tip="${esc(statTip(c.s))}">${colHead(w, headCell(c.s, spec.heads), c.id, c.ic)}</th>`;
    }
    const order = colsShown(w);
    w.body.style.width = order.reduce((n, id) => n + (px[id] || 0), 0) + "px";
    w.body.innerHTML = `<table class="ctab"><colgroup>` +
      order.map(id => `<col data-col="${esc(id)}" style="width:${px[id] || 0}px">`).join("") + `</colgroup><thead><tr>` +
      order.map(id => heads[id] || "").join("") +
      `</tr></thead><tbody></tbody></table><div class="empty"></div>` + foot;
    w.body.querySelectorAll("th[data-k]").forEach(th => th.onclick = e => {
      if (!e.target.closest(".cgrip")) sortCol(w, th.dataset.k);
    });
    wireHeads(w);
  } else if (spec.look === "bars") {
    // Every stat shows on the bar (the first, the rest in brackets): wider for each one after it.
    w.body.style.width = boxW(250 + 80 * (spec.stats.length - 1), w) + "px";
    w.body.innerHTML = `<div class="cbars"></div><div class="empty"></div>` + foot;
  } else if (spec.look === "number") {
    w.body.style.width = boxW(180, w) + "px";
    w.body.innerHTML = `<div class="big"><b></b><small></small></div>`;
  } else {
    w.body.style.width = "";
    w.body.innerHTML = `<canvas class="chart" width="${boxW(420, w)}" height="${boxW(150, w)}"></canvas>` +
      `<div class="foot"><span>${spec.stats.map((s, i) =>
        `<b style="color:${esc(chartInk(i))}">${esc(STATS[s.key].label)}</b>`).join(" · ")} per second</span>` +
      `<span class="peak"></span></div>`;
  }
}
// A column's header: its short text, or with heads "icons" a boon's icon (and the measure after it).
function headCell(s, heads) {
  const st = STATS[s.key], u = heads === "icons" && st.kind === "boon" ? skillIcon(st.boon) : "";
  if (!u) return esc(statHead(s));
  return `<img class="bh" src="${esc(u)}" alt="">${st.suffix ? `<span>${esc(st.suffix)}</span>` : ""}`;
}
// A subgroup row's name: "Group 3", or "G3" when names are cut short.
const groupName = (p, max) => !p.group ? (max && max < 8 ? "–" : p.name) : max && max < 7 ? `G${p.group}` : p.name;
const SPAN_TEXT = {fight: "this fight", session: "this session"};
const spanText = sp => SPAN_TEXT[sp] || `last ${sp.slice(5)} s`;

function renderCustom(w) {
  const spec = w.def.spec;
  if (w.layout !== customKey(w)) buildCustom(w);
  const rk = rankOn(w);
  fightState(w);
  if (spec.look === "chart") return drawChart(w, spec);
  const view = customView(spec, w);
  if (spec.look === "number") {
    const s = spec.stats[0];
    const any = axidpsCustom.filterWho(view.players, spec.who).length > 0;
    const {rows} = axidpsCustom.computeRows(Object.assign({}, spec, {rows: "total"}), view, fmt, 0);
    w.body.querySelector(".big b").textContent = any ? customText(s, rows[0].values[0], null, rows[0].p, view, rows[0].shares && rows[0].shares[0]) : "–";
    w.body.querySelector(".big small").textContent = any ? `${STATS[s.key].name} · ${spanText(spec.span)}` : emptyText(w);
    return;
  }
  // limit: how many rows show at once; else Settings' Rows shown. The rest by wheel.
  const {rows, footer, page, offset, shown} = axidpsCustom.pageRows(spec, view, fmt, w.offset, maxRows());
  w.offset = offset;
  // The name bar follows the sorted stat (the first one when sorted by name).
  const si = Math.max(0, spec.stats.findIndex(s => s.key === spec.sort.key));
  const bi = spec.look === "bars" ? 0 : si;
  let top = 1;
  for (const r of rows) if ((r.values[bi] || 0) > top) top = r.values[bi];
  const frac = r => (Math.max(0, r.values[bi] || 0) / top * 100).toFixed(1);
  const part = (s, p) => partial(STATS[s.key], p);
  // A player's or subgroup's cell: dimmed when partial, a boon on its bar (spec.cells "bars"), else
  // a % coloured by its value (spec.pcts "scale").
  const cell = (s, j, r, p) => `<td data-k="${esc(s.key)}"${part(s, p) ? ' class="part"'
    : boonCellAttrs(spec, s.key, r.values[j]) || pctAttrs(spec, s.key, s.as, r.values[j])}>` +
    `${esc(customText(s, r.values[j], null, p, view, r.shares && r.shares[j]))}</td>`;
  if (spec.look === "bars") {
    const s = spec.stats[0];
    let blanks = "";
    if (fullOn(w)) for (let i = shown.length; i < page; i++) blanks += `<div class="bl blank">${i === 0 ? esc(emptyText(w)) : "&nbsp;"}</div>`;
    w.body.querySelector(".cbars").innerHTML = shown.map((r, i) => {
      // Whole row paints the strip; Full (Behind name) and Line paint the name, as in tables.
      const p = r.p, col = profCol(p.prof);
      const bar = rowBar(col, frac(r), theme, rowStyle(), p.me), whole = rowStyle() === "row";
      return `<div class="bl${p.me ? " me" : ""}" data-acct="${esc(p.account)}" data-tip="${esc(p.account)}" style="border-left-color:${col};--pc:${col};${whole ? `background:${bar}` : ""}">` +
        `${rk ? `<span class="rk">${p.subgroup && spec.rows === "both" ? "" : r.rank || w.offset + i + 1}</span>` : ""}` +
        `<span class="n"${whole ? "" : ` style="background:${bar}"`}>` +
        `${p.spec ? `<img class="spec" src="icons/${encodeURIComponent(p.spec)}.png" alt="">` : ""}` +
        `${esc(p.subgroup ? groupName(p, spec.nameMax) : axidpsCustom.shortName(p.name, spec.nameMax))}</span>` +
        `<span class="v${part(s, p) ? " part" : ""}">${esc(barText(spec.stats, r, p, view))}</span></div>`;
    }).join("") + blanks;
  } else {
    const order = colsShown(w), ids = spec.stats.map(axidpsCustom.colId);
    // A row's cells by column id, laid out in the window's column order.
    const row = (rank, name, stat) => {
      const cells = {rank: `<td>${rank}</td>`, name};
      spec.stats.forEach((s, j) => { cells[ids[j]] = stat(s, j); });
      return layRow(order, cells);
    };
    w.body.querySelector("tbody").innerHTML = shown.map((r, i) => {
      const p = r.p;
      // A boons window's rows are boons: the boon's icon and name, one cell per measure.
      if (spec.rows === "boons") {
        const u = skillIcon(p.boon);
        return `<tr class="p">` + row(w.offset + i + 1, `<td class="l name">` +
          `${u ? `<img src="${esc(u)}" alt="">` : ""}${esc(axidpsCustom.shortName(p.name, spec.nameMax))}</td>`,
          (s, j) => `<td${boonCellAttrs(spec, r.keys[j], r.values[j]) || pctAttrs(spec, r.keys[j], "total", r.values[j])}>` +
            `${esc(customText(s, r.values[j], r.keys[j]))}</td>`) + `</tr>`;
      }
      // A subgroup's row (rows "groups" or "both"): no player to open, no rank.
      if (p.subgroup) {
        return `<tr class="p grp">` + row(spec.rows === "groups" ? r.rank : "",
          `<td class="l name" data-tip="${esc(p.name)}">${esc(groupName(p, spec.nameMax))}</td>`, (s, j) => cell(s, j, r, p)) + `</tr>`;
      }
      const shortP = spec.nameMax ? Object.assign({}, p, {name: axidpsCustom.shortName(p.name, spec.nameMax)}) : p;
      return `<tr class="p${p.me ? " me" : ""}${spec.rows === "both" ? " in" : ""}" data-acct="${esc(p.account)}"${rowAttr(profCol(p.prof), frac(r), p.me)}>` +
        row(r.rank || w.offset + i + 1, nameCell(shortP, frac(r)), (s, j) => cell(s, j, r, p)) + `</tr>`;
    }).join("") + blankRows(w, shown.length, page, spec.stats.length + (rk ? 2 : 1));
    w.body.querySelectorAll("th[data-k]").forEach(th => th.classList.toggle("sort", th.dataset.k === spec.sort.key));
  }
  const empty = w.body.querySelector(".empty");
  empty.style.display = shown.length || fullOn(w) ? "none" : "block";
  empty.textContent = emptyText(w);
  const who = spec.rows === "boons" ? [] : axidpsCustom.filterWho(view.players, spec.who);
  w.body.querySelector(".sum").textContent = !rows.length ? "" : spec.rows === "boons" ? footer
    : footText(w, who, (p, k) => axidpsCustom.statValue(p, k, view.seconds, !!view.live), () => footer);
  w.body.querySelector(".scroll").textContent = rows.length > page
    ? `${w.offset + 1}-${Math.min(rows.length, w.offset + page)} of ${rows.length} (wheel)` : "";
}

// A custom window for a spec: w.def.spec is the spec it draws (syncCustom swaps it).
function customWindow(spec) {
  const n = wins.filter(x => x.def.custom).length;
  return defineWindow({
    id: spec.id, title: spec.name, blurb: [spec.name, "your window", "columns"], custom: true, spec,
    open: true,
    at: () => besideMeter(["support"], 140 + 26 * n),
    mount: buildCustom,
    render: renderCustom,
  });
}
// Make the windows match saved.custom (after a restore, an add, an edit or a removal): new ones
// are made, a renamed one's title changes in place, a changed spec rebuilds its body.
function syncCustom() {
  const list = saved.custom;
  for (const spec of list) {
    const w = wins.find(x => x.def.custom && x.id === spec.id);
    if (!w) { customWindow(spec); continue; }
    if (w.def.title !== spec.name) {
      w.def.title = spec.name; w.def.blurb[0] = spec.name;
      w.el.querySelector(".bar b").textContent = spec.name;
      w.el.querySelector(".edit b").textContent = spec.name;
    }
    w.def.spec = spec;
  }
  for (const w of wins.filter(x => x.def.custom && !list.some(s => s.id === x.id))) removeWindow(w);
}
// Built-in windows with a title bar can take a name of their own (saved.names, by key): players
// who name their windows no longer have to remake each built-in as a custom one to do it.
const renamable = w => !!w && !w.def.custom && !w.def.plugin && !w.def.group && !w.def.bare &&
  !w.def.session && !w.def.editOnly;
const nameOf = w => w.def.blurb ? w.def.blurb[0] : w.def.title;
// Its titles to match saved.names (its usual ones kept to go back to).
function syncNames() {
  for (const w of wins) {
    if (!renamable(w)) continue;
    if (!w.def.usual) w.def.usual = [w.def.title, nameOf(w)];
    const own = saved.names && saved.names[w.key];
    const title = own || w.def.usual[0], name = own || w.def.usual[1];
    if (w.def.title !== title) { w.def.title = title; w.el.querySelector(".bar b").textContent = title; }
    if (nameOf(w) !== name) {
      if (w.def.blurb) w.def.blurb[0] = name;
      w.el.querySelector(".edit b").textContent = name;
    }
  }
}
// A new custom window: blank (from null), a copy of a built-in table, or a copy of a custom one.
function addCustom(from) {
  const list = saved.custom, C = axidpsCustom;
  if (list.length >= C.MAX_CUSTOM) return;
  let id = "";
  for (let i = 1; i <= C.MAX_CUSTOM && !id; i++) if (!list.some(s => s.id === "c" + i)) id = "c" + i;
  let spec;
  if (from && from.def.custom) {
    const src = JSON.parse(JSON.stringify(from.def.spec));
    spec = C.normalizeSpec(Object.assign(src, {name: ("Copy of " + src.name).slice(0, C.NAME_MAX)}), id);
  } else if (from && from.def.table) {
    spec = C.specFromBuiltin({title: nameOf(from), cols: colsOf(from), cfg: from.cfg}, id);
  } else spec = C.blankSpec(id);
  C.dropState(saved, id);
  PF.dropId(saved, id); // an older window's place in another profile isn't this one's
  if (from) C.copyState(saved, from.key, id, {cfg: !!from.def.custom});
  saved.open[id] = true;
  list.push(spec);
  // The hub goes to the new window's page.
  if (hub.nav) hub.nav = axidpsHub.navGo(hub.nav, "win:" + id);
  refit(); syncCustom(); save(); renderAll();
}
function removeCustom(id) {
  saved.custom = saved.custom.filter(s => s.id !== id);
  axidpsCustom.dropState(saved, id);
  PF.dropId(saved, id); // gone from every profile, not just the active layout
  refit(); syncCustom(); save(); renderAll();
}
// Change a custom window's spec: patch is merged, then checked like a saved one.
function updateSpec(id, patch) {
  const i = saved.custom.findIndex(s => s.id === id);
  if (i < 0) return;
  const next = axidpsCustom.normalizeSpec(Object.assign({}, saved.custom[i], patch), id);
  if (!next) return;
  saved.custom[i] = next;
  syncCustom(); save(); renderAll();
  return next;
}
// The hub's name field: focus enters on a click in it (caret at the end) and leaves on Enter
// (commit), Esc (cancel), a click elsewhere or the hub closing (commit).
// The Store tab's search box uses the same field (id STORE_SEARCH): it filters as you type, Esc
// puts back what was there, and Enter or a click elsewhere keeps it.
// The column picker's search (COL_SEARCH) works the same way, except that Enter adds the first
// match that isn't a column yet and starts a new search.
// The sidebar's settings search (HUB_SEARCH) too, except that Enter opens the first result and Esc
// empties it (the sidebar's pages come back).
const STORE_SEARCH = "store-search", COL_SEARCH = "col-search", HUB_SEARCH = "hub-search";
const SEARCH_QUERY = {[STORE_SEARCH]: "storeQuery", [COL_SEARCH]: "colQuery", [HUB_SEARCH]: "findQuery"};
function startText(id) {
  if (SEARCH_QUERY[id]) {
    if (ui.text && ui.text.id === id) return;
    if (ui.text) endText(true);
    const v = hub[SEARCH_QUERY[id]] || "";
    ui.text = {id, value: v, caret: v.length, orig: v};
    renderAll();
    return;
  }
  if (id.startsWith(PF_TEXT)) {
    if (ui.text && ui.text.id === id) return;
    if (ui.text) endText(true);
    const p = (saved.profiles || []).find(x => x.id === id.slice(PF_TEXT.length));
    if (!p) return;
    ui.text = {id, value: p.name, caret: p.name.length, orig: p.name};
    renderAll();
    return;
  }
  if (id === GK_NEW || id.startsWith(GK_TEXT)) {
    if (ui.text && ui.text.id === id) return;
    if (ui.text) endText(true);
    const k = id === GK_NEW ? null : axidpsHub.gw2Keys(ui.gw2key).rows.find(r => GK_TEXT + r.id === id);
    if (id !== GK_NEW && !k) return;
    const v = k ? k.name : ui.gw2name || "";
    ui.text = {id, value: v, caret: v.length, orig: v};
    renderAll();
    return;
  }
  if (id.startsWith(WD_TEXT) || id.startsWith(HT_TEXT)) {
    if (ui.text && ui.text.id === id) return;
    if (ui.text) endText(true);
    const wd = id.startsWith(WD_TEXT), x = wins.find(v => v.key === id.slice((wd ? WD_TEXT : HT_TEXT).length));
    const v = x ? String((wd ? widthOf(x) : fixedH(x)) || "") : "";
    ui.text = {id, value: v, caret: v.length, orig: v, digits: true};
    renderAll();
    return;
  }
  const b = winById(id), spec = renamable(b) ? {name: nameOf(b)} : saved.custom.find(s => s.id === id);
  if (!spec || (ui.text && ui.text.id === id)) return;
  if (ui.text) endText(true);
  ui.text = {id, value: spec.name, caret: spec.name.length, orig: spec.name};
  renderAll();
}
// A field of a plugin's hub page (plugin-host's `typing`): the page edits it, axidps only
// forwards the keys. `on`: the page's field took focus; false if it can't type now.
function pluginTyping(on) {
  if (!on) {
    if (ui.text && ui.text.plugin) { ui.text = null; renderAll(); }
    return false;
  }
  if (!isOpen(hub) || ui.popout) return false;
  if (ui.text && !ui.text.plugin) endText(true);
  ui.text = {id: "plugin", plugin: true, value: "", caret: 0, orig: ""};
  renderAll();
  return true;
}
function endText(commit) {
  const t = ui.text;
  if (!t) return;
  ui.text = null;
  if (t.plugin) { pluginHost.endTyping(); renderAll(); return; }
  if (SEARCH_QUERY[t.id]) {
    if (!commit) hub[SEARCH_QUERY[t.id]] = t.id === HUB_SEARCH ? "" : t.orig;
    renderAll();
    return;
  }
  if (t.id.startsWith(WD_TEXT)) {
    if (commit && t.value !== t.orig) typedWidth(t.id.slice(WD_TEXT.length), t.value);
    renderAll();
    return;
  }
  if (t.id.startsWith(HT_TEXT)) {
    if (commit && t.value !== t.orig) typedHeight(t.id.slice(HT_TEXT.length), t.value);
    renderAll();
    return;
  }
  if (t.id === GK_NEW) {
    if (commit) ui.gw2name = t.value.trim().slice(0, 40);
    renderAll();
    return;
  }
  if (t.id.startsWith(GK_TEXT)) {
    // The host saves the name (empty: the account's) and answers with the list.
    const ask = commit && t.value.trim() !== t.orig ? axidpsHub.gw2Ask("rename", Number(t.id.slice(GK_TEXT.length)), t.value) : null;
    if (ask) send(ask);
    renderAll();
    return;
  }
  if (t.id.startsWith(PF_TEXT)) {
    const n = PF.cleanName(commit ? t.value : t.orig);
    const p = (saved.profiles || []).find(x => x.id === t.id.slice(PF_TEXT.length));
    if (p && n) { p.name = n; save(); }
    renderAll();
    return;
  }
  const b = winById(t.id);
  if (renamable(b)) {
    // Empty, or its usual name: back to that.
    const n = commit ? t.value.trim() : t.orig;
    saved.names = Object.assign({}, saved.names);
    if (!n || n === b.def.usual[1]) delete saved.names[b.key]; else saved.names[b.key] = n;
    save(); renderAll();
    return;
  }
  if (commit && t.value !== t.orig) updateSpec(t.id, {name: t.value}); // empty: the default name
  else renderAll();
}
// A sheet's main button that loses something: drawn as danger, and Enter doesn't press it.
const DESTRUCTIVE = /^(remove|uninstall|replace|delete|reset)\b/i;
// Enter and Esc for the hub's sheet (Enter: its main button, unless it loses something; Esc: Cancel) and an open pop-up
// menu (either closes it). True when the key was the hub's.
function hubKey(k) {
  // The Publish sheet: Esc closes it (stopping a run); Enter does nothing (publishing is public).
  if (ui.pub && !hub.ask) {
    if (k === "Escape") pubClose();
    return k === "Enter" || k === "Escape";
  }
  if (hub.ask) {
    if (k !== "Enter" && k !== "Escape") return true;
    if (k === "Enter" && (DESTRUCTIVE.test(hub.ask.ok) || hub.ask.noEnter)) return true;
    const a = hub.ask;
    hub.ask = null;
    renderAll();
    if (k === "Enter") a.yes(); else if (a.cancel) a.cancel();
    return true;
  }
  if (hub.popOpen) {
    if (k === "Enter" || k === "Escape") { hub.popOpen = null; renderAll(); }
    return true;
  }
  // The theme editor's typed fields (a colour's hex, the name) take every key; Enter and Esc end them.
  if (ted && (ted.state.text || ted.state.pick)) {
    tedAct({kind: ted.state.text ? "key" : "blur", value: k});
    return true;
  }
  if (ted && ted.state.popOpen) {
    if (k === "Enter" || k === "Escape") { ted.state = Object.assign({}, ted.state, {popOpen: null}); renderAll(); }
    return true;
  }
  return false;
}
function textKey(k) {
  if (!ui.text) return;
  // A number field takes digits (and the editing keys) only, up to four.
  if (ui.text.digits && typeof k === "string" && k.length === 1 && (!/\d/.test(k) || ui.text.value.length >= 4)) return;
  const r = axidpsCustom.applyKey(ui.text, k);
  const spec = r.done === "commit" && ui.text.id === COL_SEARCH ? saved.custom.find(s => s.id === hub.addCol) : null;
  const add = spec && spec.stats.length < axidpsCustom.MAX_STATS ? firstPick(spec, r.value) : null;
  if (add) {
    ui.text = Object.assign({}, ui.text, {value: "", caret: 0, orig: ""});
    hub.colQuery = "";
    updateSpec(spec.id, {stats: spec.stats.concat({key: add, as: "total"})});
    return;
  }
  if (r.done === "commit" && ui.text.id === HUB_SEARCH) {
    const first = axidpsHub.searchSettings(r.value, hubFindEntries(hub), 1)[0];
    endText(true);
    if (first) hubFind(hub, first);
    return;
  }
  if (r.done) { endText(r.done === "commit"); return; }
  ui.text = Object.assign({}, ui.text, {value: r.value, caret: r.caret});
  if (SEARCH_QUERY[ui.text.id]) hub[SEARCH_QUERY[ui.text.id]] = r.value;
  renderAll();
}
// The hub's question before something that can't be taken back: `text`, a `ok` button that runs
// `yes`, and Cancel (or Esc, or a click outside the question).
// `no` (with its button label `noLabel`) makes the second button an answer of its own; Esc and a
// click outside still cancel everything.
// A text that starts with a question ("Remove the key Main? Plugins …") shows it as the sheet's title.
// An answer that removes something (Remove, Uninstall, Replace) is red.
// text: "Question? The rest." (split at the first "?"), or {title, body} when the title itself may
// hold a "?" (a theme's or profile's name).
function hubConfirm(text, ok, yes, no, noLabel, cancel) {
  const tb = text && typeof text === "object" ? {title: String(text.title), body: String(text.body || "")} : {};
  hub.ask = {text: tb.title !== undefined ? "" : String(text), ...tb, ok: String(ok), yes, no: typeof no === "function" ? no : null, noLabel: String(noLabel || "Cancel"),
    cancel: typeof cancel === "function" ? cancel : null};
  renderAll();
}
// A short note at the bottom of the hub that goes by itself ("Switched to Raids"). With `undo`
// it has an Undo button and stays longer; Undo runs it once and the note goes.
// Let go of a toast's Undo (the toast itself stays) when what it would put back is gone.
function dropUndo() {
  hubToast.undo = null;
  const u = hub && hub.body && hub.body.querySelector(".htoast .hundo");
  if (u) u.style.display = "none";
}
function hubToast(msg, undo) {
  const t = hub.body && hub.body.querySelector(".htoast");
  if (!t) return;
  t.querySelector("span").textContent = String(msg);
  const u = t.querySelector(".hundo");
  hubToast.undo = typeof undo === "function" ? undo : null;
  u.style.display = hubToast.undo ? "" : "none";
  t.classList.add("show");
  clearTimeout(hubToast.t);
  const hide = () => { t.classList.remove("show"); hubToast.undo = null; scheduleReport(); };
  u.onclick = () => { const f = hubToast.undo; hide(); if (f) f(); };
  hubToast.t = setTimeout(hide, hubToast.undo ? 5000 : 2200);
  scheduleReport();
}
const nameField = spec => {
  const t = ui.text && ui.text.id === spec.id ? ui.text : null;
  if (!t) return `<span class="field" data-cact="name">${esc(spec.name)}</span>`;
  return `<span class="field focus" data-cact="name">${esc(t.value.slice(0, t.caret))}<i class="caret"></i>` +
    `${esc(t.value.slice(t.caret))}</span>`;
};
// The history keeps chart series only for the stats an open chart window draws, up to its cap
// (axidpsCustom.CHART_KEYS base keys): stats past it are not tracked and their windows say so.
function trackCharts() {
  const keys = new Set();
  for (const w of wins) {
    if (!w.def.custom || w.def.spec.look !== "chart" || !isOpen(w)) continue;
    for (const s of w.def.spec.stats) for (const b of baseOf(s.key)) keys.add(b);
  }
  spanHistory.track(keys);
}

// Shown only in edit mode; interactive there (the DLL drags every other window by any point).
defineWindow({
  id: "layout", title: "Moving windows", editOnly: true, ed: true, fixed: true, bare: true,
  at: ([sw]) => [Math.round(sw / 2 - 260), 16],
  mount(w) {
    w.body.innerHTML = `<div class="lay banner" style="width:520px"><div class="bn"><b class="bt">Moving windows</b>` +
      `<span class="bh"></span><span class="grow"></span>` +
      `<button data-act="more" data-tip="show the other controls">More</button>` +
      `<button class="primary" data-act="done">Done</button></div>` +
      `<div class="ahint" style="display:none"></div>` +
      `<div class="more"><div class="list"></div>` +
      `<label data-act="zones" class="zl"><span class="tog"><i></i></span>Show the game's UI<small></small></label>` +
      `<div class="row"><button data-act="unblock" data-tip="move windows off the minimap, skill bar, chat and the rest">` +
      `Move off game UI</button><span class="grow"></span>` +
      `<button data-act="reset" data-tip="put every window back in its default place">Reset</button></div></div></div>`;
    const q = sel => w.body.querySelector(sel);
    q('[data-act="done"]').onclick = () => requestEdit(false);
    q('[data-act="more"]').onclick = () => { w.more = !w.more; renderAll(); };
    q('[data-act="reset"]').onclick = () => { saved.pos = {}; save(); renderAll(); };
    q('[data-act="zones"]').onclick = () => { saved.hideZones = !saved.hideZones; save(); renderAll(); };
    q('[data-act="unblock"]').onclick = () => {
      let moved = 0;
      for (const x of movable()) if (covers(x).length && unblock(x)) moved++;
      if (moved) { save(); renderAll(); }
    };
    q(".list").onclick = e => {
      const l = e.target.closest("label[data-w]");
      const t = l && wins.find(x => x.id === l.dataset.w);
      if (t) setOpen(t, !isOpen(t));
    };
  },
  render(w) {
    w.body.querySelector(".bh").innerHTML = "<b>Drag</b> a window to move it" + (saved.merge ? " · <b>Drop</b> a table on another to join them" : "");
    const ah = w.body.querySelector(".ahint");
    ah.style.display = ui.arrangeHint ? "" : "none";
    ah.innerHTML = ui.arrangeHint
      ? esc("Drag your windows where you want them, then press Done. %KEY% brings this back.").replace("%KEY%", `<kbd>${esc(ownKeyText("axidps:edit", "Alt+Shift+L"))}</kbd>`) : "";
    w.body.querySelector(".more").style.display = w.more ? "" : "none";
    w.body.querySelector('[data-act="more"]').classList.toggle("on", !!w.more);
    // Pop-ups aren't arranged: axidps places them, and their plugin shows them.
    w.body.querySelector(".list").innerHTML = wins.filter(x => x.def.blurb && !x.def.popup).map(x => {
      const c = covers(x);
      const note = !isOpen(x) ? "hidden" : c.length ? "covers " + c.map(z => z.label.replace(/ \(.*/, "")).join(", ")
        : posOf(x).join(", ");
      return `<label data-w="${x.id}" class="${isOpen(x) ? "on" : ""}"><span class="tog"><i></i></span>` +
        `${esc(x.def.blurb[0])}<small${c.length ? ' class="bad"' : ""}>${esc(note)}</small></label>`;
    }).join("");
    const zl = w.body.querySelector(".zl");
    zl.querySelector(".tog").classList.toggle("on", !saved.hideZones);
    zl.querySelector("small").textContent = ui.zones.length ? `${ui.zones.length} areas` : "not known yet";
    w.body.querySelector('[data-act="unblock"]').disabled = !movable().some(x => covers(x).length);
  },
});

// ---- the axidps button and hub -------------------------------------------------------------

// The button is a bare glyph drawn to sit with GW2's own menu icons (light, embossed, shadowed),
// beside them at the top left by default; moved in edit mode. A click opens the hub.
// How opaque the button's glyph is at rest (GW2's own menu icons are dimmed until hovered).
const LAUNCHER_REST_ALPHA = 0.6;
// Drawn in a 32x32 space, scaled to the canvas. `colors` [top, bottom]: the glyph's gradient in
// place of the game-icon cream (the first-run intro's big logo).
function paintLauncher(cv, hot, live, colors) {
  const g = cv.getContext("2d"), W = cv.width;
  g.setTransform(1, 0, 0, 1, 0, 0);
  g.clearRect(0, 0, W, W);
  g.setTransform(W / 32, 0, 0, W / 32, 0, 0);
  // Meter bars: an axis and three horizontal bars (x, top, right; height 5).
  const bars = [[6.5, 5, 21], [6.5, 13, 28], [6.5, 21, 16]];
  const meter = (dx, dy) => {
    g.beginPath();
    g.rect(3 + dx, 3 + dy, 2.5, 26);
    for (const [l0, t0, r0] of bars) {
      const l = l0 + dx, t = t0 + dy, r = r0 + dx, b = t + 5;
      g.moveTo(l, t); g.lineTo(r - 1.5, t); g.quadraticCurveTo(r, t, r, t + 1.5);
      g.lineTo(r, b - 1.5); g.quadraticCurveTo(r, b, r - 1.5, b); g.lineTo(l, b); g.closePath();
    }
  };
  // A sword in the bottom-right corner, its point up and to the left.
  const poly = (pts, dx, dy) => {
    g.moveTo(pts[0][0] + dx, pts[0][1] + dy);
    for (const [x, y] of pts.slice(1)) g.lineTo(x + dx, y + dy);
    g.closePath();
  };
  const SWORD = [
    [[16.0, 16.0], [19.4, 16.8], [25.1, 22.5], [22.5, 25.1], [16.8, 19.4]],    // blade
    [[27.3, 20.3], [29.0, 22.0], [22.0, 29.0], [20.3, 27.3]],    // crossguard
    [[26.3, 24.6], [30.0, 28.3], [28.3, 30.0], [24.6, 26.3]],     // grip
  ];
  const sword = (dx, dy) => { g.beginPath(); for (const p of SWORD) poly(p, dx, dy); };
  const ink = (top, bottom) => {
    const grad = g.createLinearGradient(0, 3, 0, 30);
    grad.addColorStop(0, top); grad.addColorStop(1, bottom);
    return grad;
  };
  const light = colors ? ink(colors[0], colors[1]) : ink(hot ? "#fffbf0" : "#eee6d2", hot ? "#d9cfb6" : "#aaa089");
  // At rest the glyph is as faint as the game's menu icons; hovered (or the hub open) it lights
  // up as they do. The cut below and the live dot ignore this.
  const glyph = hot ? 1 : LAUNCHER_REST_ALPHA;
  g.globalAlpha = glyph;
  meter(1, 1.5); g.fillStyle = "rgba(0,0,0,.5)"; g.fill();
  meter(0, 0); g.lineWidth = 2; g.strokeStyle = "rgba(24,20,14,.85)"; g.stroke();
  g.fillStyle = light; g.fill();
  // Cut the meter away around the sword so the two read apart.
  g.save(); g.globalCompositeOperation = "destination-out"; g.globalAlpha = 1;
  sword(0, 0); g.lineWidth = 5; g.lineJoin = "round"; g.stroke(); g.fill();
  g.restore();
  sword(1, 1.5); g.fillStyle = "rgba(0,0,0,.5)"; g.fill();
  sword(0, 0); g.lineWidth = 2; g.lineJoin = "miter"; g.strokeStyle = "rgba(24,20,14,.85)"; g.stroke();
  g.fillStyle = light; g.fill();
  g.globalAlpha = 1;
  if (live) {
    g.beginPath(); g.arc(27, 6, 3.5, 0, Math.PI * 2);
    g.fillStyle = "#16130e"; g.fill();
    g.beginPath(); g.arc(27, 6, 2.5, 0, Math.PI * 2);
    g.fillStyle = "#8fdc5c"; g.fill();
  }
}
// The axidps button's place, sized like the game's menu icons: one every 30 px at "normal" interface
// size, their glyphs about 20 tall and centred 15 down. Ours is drawn 24 square (the meter is 26 of
// its 32), so it reads the same size. `k` is the interface scale (menu zone 330 wide at normal);
// x, y is the 30-wide slot's top left, `g` the glyph's.
function launcherSlot() {
  const m = ui.zones.find(z => z.id === "menu");
  const k = m ? m.w / 330 : 1, size = Math.round(30 * k), glyph = Math.round(24 * k);
  // Blish HUD and Nexus put their own icons in the slot after the menu, so with either running the
  // button goes just right of the target bar at the top centre, where their rows never reach.
  const t = ui.zones.find(z => z.id === "target");
  const x = t && ui.zones.some(z => z.id === "blish" || z.id === "nexus") ? Math.round(t.x + t.w + 8 * k) : Math.round(m ? m.w : 330);
  const g = [x + Math.round((size - glyph) / 2), Math.round(15 * k - glyph / 2)];
  return {x, y: 0, size, glyph, g};
}
const launcher = defineWindow({
  id: "launcher", title: "axidps button", open: true, bare: true,
  // The slot after the game's last menu icon (the menu zone ends where it starts).
  at: () => { const s = launcherSlot(); return [s.x, s.y]; },
  mount(w) {
    w.body.innerHTML = `<div class="launch"><canvas></canvas></div>`;
    const b = w.body.firstChild;
    // Popped out, the button brings the full hub back rather than closing it.
    b.onclick = () => { if (!ui.editing) { if (ui.popout) popIn(); else setOpen(hub, !isOpen(hub)); } };
    b.onmouseenter = () => { w.hot = true; w.def.render(w); };
    b.onmouseleave = () => { w.hot = false; w.def.render(w); };
  },
  render(w) {
    const live = !!(ui.live && ui.live.state === "fight" && !ui.cleared);
    const hot = !!w.hot || isOpen(hub);
    const {size, glyph, g} = launcherSlot();
    const key = `${hot}${live}${size}${glyph}`;
    if (w.drawn === key) return;
    w.drawn = key;
    const b = w.body.firstChild, cv = b.querySelector("canvas");
    b.style.width = b.style.height = size + "px";
    b.style.paddingTop = g[1] + "px";
    cv.width = cv.height = glyph;
    paintLauncher(cv, hot, live);
  },
});

// Plugins' notices (axidps.toast): a stack where Windows > Notifications puts it (saved.noticeAt;
// under the game's target bar by default), in
// axidps's own look with the plugin's name on each, so a plugin can't pass one off as the game's
// or axidps's. At most 3 at once; each stays a few seconds, or until clicked. Not while the hub
// is open (it would take the hub's window slot) or while arranging.
const TOAST_MAX = 3, TOAST_MS = {info: 5000, good: 5000, bad: 8000};
const toasts = defineWindow({
  id: "toasts", title: "Plugin notices", session: true, fixed: true, bare: true,
  at: (screen, el) => {
    const sc = Array.isArray(screen) && screen[0] > 0 && screen[1] > 0 ? screen : [innerWidth, innerHeight];
    const r = el ? el.getBoundingClientRect() : null;
    return axidpsHub.noticeSpot(saved.noticeAt, ui.zones, sc, [r && r.width ? Math.ceil(r.width) : 340, r ? Math.ceil(r.height) : 60]);
  },
  mount(w) {
    w.body.innerHTML = `<div class="toasts"></div>`;
    w.body.onclick = e => {
      const t = e.target.closest("[data-toast]");
      if (!t) return;
      ui.toasts = (ui.toasts || []).filter(x => x.id !== Number(t.dataset.toast));
      syncToasts();
    };
  },
  render(w) {
    const key = JSON.stringify((ui.toasts || []).map(t => t.id));
    if (w.drawn === key) return;
    w.drawn = key;
    putHtml(w.body.firstChild, (ui.toasts || []).map(t =>
      `<div class="toast ${t.kind}" data-toast="${t.id}"><b>${esc(t.plugin)}</b><span>${esc(t.text)}</span></div>`).join(""));
  },
});
function showToast(t) {
  const now = Date.now();
  ui.toastN = (ui.toastN || 0) + 1;
  ui.toasts = (ui.toasts || []).concat([Object.assign({id: ui.toastN, until: now + (TOAST_MS[t.kind] || 5000)}, t)]).slice(-TOAST_MAX);
  syncToasts();
}
// Drop the notices whose time is up, open or close the window, and wake for the next to go.
function syncToasts() {
  const now = Date.now();
  ui.toasts = (ui.toasts || []).filter(t => t.until > now);
  const on = ui.toasts.length > 0 && !isOpen(hub);
  if (!!ui.session.toasts !== on) setOpen(toasts, on, "auto");
  else if (on) renderAll();
  clearTimeout(ui.toastTimer);
  if (ui.toasts.length) ui.toastTimer = setTimeout(syncToasts, Math.max(50, Math.min(...ui.toasts.map(t => t.until)) - now));
}

const BUILD = window.AXIDPS_BUILD || "dev";
// Core settings (saved.core, read by axidps core from ui.json): [key, label, detail, default].
const CORE_OPTS = [
  ["wvw_gadgets", "WvW siege, gates and walls", "Off: a fight with only these in it saves no log.", false],
  ["wvw_npcs", "WvW guards and NPCs", "Also the golems in Armistice Bastion.", false],
  ["relay", "Share healing and condi damage", "Squad members running AxiDPS see each other's exact numbers. arcdps healing stats users see your healing, and you see theirs.", true],
];
// Logs: which game modes save one, and a folder per mode (saved.core; core reads the same keys,
// rules::log_modes_from_ui_json and rules::mode_folders_from_ui_json). Same shape as CORE_OPTS.
const LOG_OPTS = [
  ["log_wvw", "Save WvW logs", "", true],
  ["log_pve", "Save PvE logs", "Boss fights, and squad fights outside WvW.", true],
  ["log_pvp", "Save PvP logs", "One log per match.", true],
  ["log_mode_folders", "Folder per game mode", "WvW, PvE and PvP logs each go in their own folder inside this one.", false],
];
const logOptRow = ([k, label, detail]) => G.row(label, G.tog(false), {attrs: `data-opt="${k}"`, anchor: k, sub: detail});
// The log folder to show and open: the hub's own choice at once, else where core says it saves.
function logDirAt() {
  return ((saved.core || {}).log_dir || "").trim() || ui.logDirCore || "";
}

// Seconds a fight waits for the squad to come back (saved.core.regroup_s, 0-30, default 5).
function regroupS() {
  const v = Number((saved.core || {}).regroup_s);
  return (saved.core || {}).regroup_s === undefined || !Number.isFinite(v) ? 5 : Math.max(0, Math.min(30, Math.round(v)));
}
function coreOpt(k) {
  const o = CORE_OPTS.concat(LOG_OPTS).find(x => x[0] === k), c = saved.core || {};
  return c[k] === undefined ? o[3] : !!c[k];
}

// How loud plugin sounds play, in percent (saved.pluginVolume; 60 unless set).
function pluginVolume() {
  return typeof saved.pluginVolume === "number" ? Math.max(0, Math.min(100, Math.round(saved.pluginVolume))) : 60;
}

// Install updates automatically (saved.app.autoUpdate, read by the launcher): on unless set false.
function autoUpdate() { return !(saved.app && saved.app.autoUpdate === false); }
// Also take test builds (saved.app.betaUpdates, read by the launcher): off unless set true.
// A pre-release install gets them either way until it reaches a stable version.
function betaUpdates() { return !!(saved.app && saved.app.betaUpdates === true); }

// A theme's preview card: its own colours, font, title bar and row bars. Its menu (a chevron in the
// corner) has Make an editable copy; a My themes card (`e.mine`) has Edit under its name, and its
// menu Duplicate, Copy code, Save file… and Delete….
function themeCard(e) {
  const t = e.theme, c = k => t.t[TOKENS.indexOf(k)], id = esc(t.id), mid = "th:" + t.id;
  const items = e.mine ? [["dup", "Duplicate"], ["code", "Copy code"], ["file", "Save file…", ui.thBusy], ["del", "Delete…"]]
    : [["copy", "Make an editable copy"]];
  const open = hub.popOpen === mid;
  const tip = e.mine ? `copy, save or delete ${t.label}` : `make an editable copy of ${t.label}`;
  const menu = `<div class="seg pop thpop${open ? " open" : ""}"><button class="popbtn${open ? " on" : ""}" data-popopen="${esc(mid)}" ` +
    `data-tip="${esc(tip)}">${icon("lucide:more-horizontal", 13, "dim")}</button>` +
    (open ? `<div class="gmenu">${items.map(([a, l, dis]) => `<button data-thact="${a}" data-th="${id}"` +
      `${a === "del" ? ' class="danger"' : ""}${dis ? " disabled" : ""}><span class="ck"></span>${esc(l)}</button>`).join("")}</div>` : "") + `</div>`;
  return `<div class="th" data-theme="${id}">${menu}<div class="sw2" style="background:${c("bg")}">` +
    `<i style="background:${c("accent")};width:60%"></i><i style="background:${c("dim")};opacity:.6;width:85%"></i>` +
    `<i style="background:${c("dim")};opacity:.4;width:45%"></i></div>${esc(t.label)}` +
    (e.mine ? `<button class="thedit" data-thact="edit" data-th="${id}">Edit</button>` : "") + `</div>`;
}

// What a theme pack's menu offers: Update while the store has a newer version, Remove when the store
// installed it (the Marketplace's own), nothing while it works on it or for a plugin that isn't a pack.
function packMenuActs(w, id) {
  const r = (w.storeRows || []).find(x => x.id === id);
  if (!r || r.busy || !isPack(id)) return [];
  return [r.store === "update" && "update", r.remove && "remove"].filter(Boolean);
}
// Appearance's theme cards: the built-ins, then a group per pack under the pack's name, with its
// menu (… : Update, Remove) when it has one, then My themes with a New theme card, and the last
// theme action's result (ui.thMsg) under them.
function themesHtml(all, w) {
  const grid = (list, extra) => `<div class="themes">${list.map(themeCard).join("")}${extra || ""}</div>`;
  const packs = [];
  for (const e of all) if (e.pack && !e.mine && !packs.some(p => p.id === e.pack.id)) packs.push(e.pack);
  const menu = p => {
    const acts = packMenuActs(w, p.id), id = "pk:" + p.id, open = w.popOpen === id;
    if (!acts.length) return "";
    return `<div class="seg pop pkmenu"><button class="popbtn${open ? " on" : ""}" data-popopen="${esc(id)}" ` +
      `data-tip="update or remove ${esc(p.name)}">${icon("lucide:more-horizontal", 15, "text")}</button>` +
      (open ? `<div class="gmenu">${acts.map(a => `<button data-packact="${a}" data-pk="${esc(p.id)}"${a === "remove" ? ' class="danger"' : ""}>` +
        `<span class="ck"></span>${a === "update" ? "Update" : "Remove"}</button>`).join("")}</div>` : "") + `</div>`;
  };
  const plus = `<div class="th thnew" data-thnew data-tip="start from Midnight"><div class="sw2">${icon("lucide:plus", 18, "dim")}</div>New theme</div>`;
  return grid(all.filter(e => !e.pack)) + packs.map(p => `<h4 class="gh"><span>${esc(p.name)}</span>${menu(p)}</h4>` +
    grid(all.filter(e => e.pack && !e.mine && e.pack.id === p.id))).join("") +
    `<h4 class="gh" data-anchor="my-themes"><span>My themes</span></h4>` + grid(all.filter(e => e.mine), plus) +
    (ui.thMsg ? `<p class="note">${esc(ui.thMsg)}</p>` : "");
}

// ---- My themes: copies, new themes, codes, files, import and delete --------------------------
// Each My theme is a theme file the host keeps in the config folder ({"myTheme": …}); the host
// answers every change with the whole list again (axidps.myThemes).
const TE = axidpsThemeEdit;
const myFiles = () => myThemeList.map(m => m.file);
// The theme editor's page for a My theme (theme:<id>). Until the hub has that page this does nothing.
function openThemeEditor(id) {
  const p = "theme:" + id;
  if (hubPageOk(hub, p)) hubGo(hub, p);
}
// Save a new My theme; its editor opens once the host's list has it.
function addMyTheme(file, msg) {
  ui.thMsg = msg || "";
  ui.thOpenNext = file.id;
  send({myTheme: {save: file}});
  renderAll();
}
function themeAction(act, id) {
  const e = allThemes().find(x => x.theme.id === id);
  if (!e) return;
  hub.popOpen = null;
  ui.thMsg = "";
  const f = e.file, label = e.theme.label;
  if (act === "edit") { openThemeEditor(f.id); renderAll(); return; }
  if (act === "copy" || act === "dup") {
    const r = TE.editableCopy(f, myFiles());
    addMyTheme(r.file, r.note || `Made ${r.file.label}.`);
    return;
  }
  if (act === "code") {
    ui.copyFor = "theme";
    send({copyText: TE.toCode(f)});
    renderAll();
    return;
  }
  if (act === "file") {
    if (ui.thBusy) return;
    thBusyOn();
    send({themeFile: {save: f}});
    renderAll();
    return;
  }
  if (act === "del") {
    hubConfirm({title: `Delete ${label}?`, body: "This can't be undone."}, "Delete", () => {
      if (ted && ted.id === f.id) { tedSave.cancel(); ted = null; }
      send({myTheme: {remove: f.id}});
      delete tedLastSent[f.id];
      myThemeList = myThemeList.filter(m => m.file.id !== f.id);
      if (saved.theme === id) pickTheme("midnight"); else renderAll();
    });
    return;
  }
  renderAll();
}
function newMyTheme() {
  hub.popOpen = null;
  const f = TE.newTheme(myFiles());
  addMyTheme(f, `Made ${f.label}.`);
}
// Import theme…: a sheet to paste a code or open a file. `msg`: why the last try didn't work.
function importTheme(msg) {
  if (ui.thBusy) return;
  ui.thMsg = "";
  hubConfirm(`Import a theme? ${msg || "Paste a theme code someone sent you, or open a theme file."}`, "Paste a code",
    () => send({themePaste: true}),
    () => { thBusyOn(); send({themeFile: "open"}); renderAll(); }, "Open a file…");
  // The host reads the clipboard only right after a click, so Enter doesn't press Paste a code.
  hub.ask.noEnter = true;
}
// A host dialog is open (Save file…, Open a file…): their buttons wait. If the host never answers,
// they come back after a minute.
let thBusyTimer = 0;
function thBusyOn() {
  ui.thBusy = true;
  clearTimeout(thBusyTimer);
  thBusyTimer = setTimeout(() => { if (ui.thBusy) { ui.thBusy = false; renderAll(); } }, 60000);
}
// A theme from a code or a file: added to My themes; one with the same id as a My theme asks
// Replace (same id) or Keep both (a free id and label, never overwriting).
function importedTheme(r) {
  if (r.error) { importTheme(TE.importMessage(r.error)); return; }
  const f = r.file, have = myFiles().find(x => x.id === f.id);
  if (!have) { addMyTheme(f, `Added ${f.label} to My themes.`); return; }
  hubConfirm({title: `Replace ${have.label}?`, body: "You already have this theme in My themes. Replace it, or keep both."}, "Replace",
    () => {
      ui.thMsg = `Replaced ${have.label}.`;
      send({myTheme: {save: f}});
      renderAll();
    },
    () => {
      const l = myFiles(), both = Object.assign({}, f, {id: TE.freeId(l, f.id), label: TE.freeLabel(l, f.label)});
      addMyTheme(both, `Added ${both.label} to My themes.`);
    }, "Keep both");
}

// ---- the theme editor: a hub page of its own (theme:<id>, Appearance › <name>) ----------------
// axidpsThemeEditor draws it and its `handle` takes every control. Changes save 400 ms after the
// last one (and at once on Back, leaving the page or closing the hub); while the theme is the one
// in use the player's windows follow along, at most once a frame.
const TED = axidpsThemeEditor;
let ted = null; // {id, state, live: a slider or colour picker is being dragged}
// lastSent: the file last saved per id, until the host's list carries it (a list sent before the
// save arrived must not bring the older file back).
let tedLastSent = {};
const tedSave = TED.debounce(file => { tedLastSent[file.id] = file; send({myTheme: {save: file}}); }, 400);
let tedFrame = 0;
const tedInUse = () => !!ted && saved.theme === "my/" + ted.id;
// The editor for My theme `id`, from the list (null if it isn't there).
function tedOpen(id) {
  if (ted && ted.id === id) return ted;
  tedLeave();
  const m = myThemeList.find(x => String(x.file.id) === id);
  if (!m) return null;
  // The host's problems for the file come with it, so the first draw doesn't check it again.
  ted = {id, live: false, state: {file: m.file, tab: "colours", advanced: {}, host: {publish: false},
    problems: Array.isArray(m.problems) ? m.problems : undefined}};
  return ted;
}
// Leaving the editor: what's waiting is saved now.
function tedLeave() {
  if (ted && (ted.state.text || ted.state.pick)) {
    // A name being typed is kept.
    const r = TED.handle(ted.state, {kind: "blur"});
    if (r.changed) { tedKeep(r.state.file); tedSave(r.state.file); }
  }
  tedSave.flush();
  ted = null;
}
// The list keeps the file being edited: the theme cards and the windows (resolveTheme) use it.
function tedKeep(file) {
  myThemeList = myThemeList.map(m => (String(m.file.id) === ted.id ? Object.assign({}, m, {file, problems: ted.state.problems || []}) : m));
}
// The editor's changes that touch many colours at once: a note with Undo (the file before).
const TED_BULK = {fill: "Filled in the other colours.", colourBlind: "Using the colour-blind friendly set.",
  classReset: "Class colours are back to the usual ones.", fix: "Made it easier to read."};
function tedUndo(id, file) {
  if (ted && ted.id === id) { tedAct({kind: "replace", value: file}); return; }
  // The editor was left: the file goes back all the same.
  tedLastSent[id] = file;
  send({myTheme: {save: file}});
  myThemeList = myThemeList.map(m => (String(m.file.id) === id ? Object.assign({}, m, {file}) : m));
  if (saved.theme === "my/" + id) applyTheme();
  renderAll();
}
function tedAct(a, live) {
  if (!ted) return;
  const f = ted.state.file;
  // The editor's field takes the typing from any other hub field.
  if ((a.kind === "pick" || a.kind === "textStart") && ui.text) endText(true);
  if (a.kind === "copy") { ui.thMsg = ""; ui.copyFor = "theme"; send({copyText: TE.toCode(f)}); renderAll(); return; }
  if (a.kind === "save") {
    if (ui.thBusy) return;
    tedSave.flush();
    ui.thMsg = "";
    thBusyOn();
    send({themeFile: {save: f}});
    renderAll();
    return;
  }
  if (a.kind === "use") { tedSave.flush(); pickTheme("my/" + ted.id); return; }
  if (a.kind === "publish") { openPublish(ted.id); return; }
  const r = TED.handle(ted.state, a);
  ted.state = r.state;
  ted.live = !!live;
  if (r.changed && TED_BULK[a.kind]) { const id = ted.id; hubToast(TED_BULK[a.kind], () => tedUndo(id, f)); }
  if (r.changed) {
    ui.thMsg = "";
    tedKeep(r.state.file);
    tedSave(r.state.file);
    // While dragging, the page and the restyle share one frame.
    if (live) {
      if (!tedFrame) tedFrame = requestAnimationFrame(() => { tedFrame = 0; if (tedInUse()) applyTheme(); renderAll(); });
      return;
    }
    if (tedInUse() && !tedFrame) tedFrame = requestAnimationFrame(() => { tedFrame = 0; applyTheme(); });
  }
  renderAll();
}
// The page (renderAll): whole, or while a slider or colour picker is dragged everything but the
// controls (replacing those would drop the drag): the toolbar, the sample, the check and the
// sliders' numbers.
function renderTed(w) {
  const el = w.body.querySelector(".tedhost");
  const k = axidpsHub.pageKind(w.nav.page);
  const top = w.body.querySelector(".hub .top");
  if (k.kind !== "theme" || ui.popout || !tedOpen(k.id)) {
    if (ted) tedLeave();
    putHtml(el, "");
    putHtml(top.querySelector(".tedtop"), "");
    top.classList.remove("tedon");
    return;
  }
  // Copy code, Save file… and Publish… sit in the hub's title bar, as in the mockup (barOut).
  const st = Object.assign({}, ted.state, {busy: ui.thBusy ? "save" : undefined, note: ui.thMsg || ted.state.note, barOut: true,
    use: !tedInUse(), host: {publish: HOSTED || !!demoHost, online: storeOnline(), status: pubStatus(ted.id)}});
  putHtml(top.querySelector(".tedtop"), TED.toolbar(st));
  top.classList.add("tedon");
  const html = TED.html(st, G);
  if (!ted.live || !el.firstElementChild) {
    putHtml(el, html);
    // A picker just opened low on the page scrolls into view.
    const pk = ted.state.pick && ted.state.pick.path, box = pk && pk !== el._pickShown && el.querySelector(".tpk");
    el._pickShown = pk || null;
    if (box && box.scrollIntoView) box.scrollIntoView({block: "nearest"});
    return;
  }
  const tpl = document.createElement("template");
  tpl.innerHTML = html;
  for (const sel of [".tedbar", ".tedright", ".tednote", ".tpkhd"]) {
    const from = tpl.content.querySelector(sel), to = el.querySelector(sel);
    if (from && to && to.innerHTML !== from.innerHTML) to.replaceWith(from);
  }
  // Each slider's number and its drawn fill (--f on the .tsl).
  tpl.content.querySelectorAll(".tsl input[data-path]").forEach(i => {
    const cur = el.querySelector(`.tsl input[data-path="${CSS.escape(i.dataset.path)}"]`);
    if (!cur) return;
    const b = cur.nextElementSibling;
    if (b) b.textContent = i.nextElementSibling ? i.nextElementSibling.textContent : "";
    cur.parentElement.setAttribute("style", i.parentElement.getAttribute("style") || "");
  });
  tpl.content.querySelectorAll(".tsw[data-path]").forEach(nw => {
    const sw = el.querySelector(`.tsw[data-path="${CSS.escape(nw.dataset.path)}"]`);
    if (!sw) return;
    sw.dataset.v = nw.dataset.v;
    sw.querySelector("i").style.background = nw.querySelector("i").style.background;
    const c = sw.querySelector("code"), nc = nw.querySelector("code");
    if (c && nc) c.textContent = nc.textContent;
  });
  // The picker's tracks follow the colour (its sliders stay, so the drag goes on).
  tpl.content.querySelectorAll(".tpk .trk[data-k]").forEach(nt => {
    const t = el.querySelector(`.tpk .trk[data-k="${nt.dataset.k}"]`);
    if (t) t.style.background = nt.style.background;
  });
  el._html = null;
}
// The editor's clicks: data-ted names the action, data-path what it changes, data-v (on the
// control or the button inside it) the value. Advanced (G.disc) and the font menu (G.pop) are the
// editor's own, not the hub's.
function tedClick(e) {
  const t = e.target;
  const d = t.closest("[data-gdisc]");
  if (d) { e.stopPropagation(); tedAct({kind: "advanced", value: d.dataset.gdisc}); return; }
  const po = t.closest("[data-popopen]");
  if (po) { tedAct({kind: "pop", value: po.dataset.popopen}); return; }
  const el = t.closest("[data-ted]");
  if (!el || el.tagName === "INPUT" || el.disabled) return;
  const v = el.hasAttribute("data-v") ? el : t.closest("[data-v]");
  if (el.classList.contains("seg") && (!v || !el.contains(v))) return;
  tedAct({kind: el.dataset.ted, path: el.dataset.path, value: v ? v.dataset.v : undefined});
}
// Sliders (the picker's too): live while dragged, the whole page again when let go.
function tedInput(e, done) {
  const i = e.target;
  if (!i.matches || !i.matches("input[data-ted]")) return;
  tedAct({kind: i.dataset.ted, path: i.dataset.path, value: i.hasAttribute("data-num") ? Number(i.value) : i.value}, !done);
}

// ---- Publish: the theme editor's Publish sheet ----------------------------------------------
// ui.pub is the sheet (axidpsThemeEditor.publishSheet draws it); the host does the GitHub work
// ({publish: ...}) and reports each step (axidps.publish). saved.myThemes keeps what each theme
// was published as, and whether it's still waiting for the Marketplace: while one is, the store
// list is fetched again every 10 minutes (for a day; after that only when the hub opens) until it
// lists that version. A first version's pull request is looked at every 2 minutes while the sheet
// shows it, and when the hub opens (at most every 2 minutes), so one main has moved past is
// brought up to date even with the sheet closed.
const GITHUB_DEVICE = "https://github.com/login/device";
const PUB_REFRESH_MS = 10 * 60000, PUB_CHECK_MS = 2 * 60000, PUB_LATE_MS = 24 * 3600000;
let pubRefreshed = 0, pubLooked = 0;
// The Marketplace's last look at each theme's pull request, by theme id (this session only).
const pubChecks = {};
const pubSaved = id => (saved.myThemes && saved.myThemes[id] && typeof saved.myThemes[id] === "object" ? saved.myThemes[id] : null);
function pubKeep(id, e) { saved.myThemes = Object.assign({}, saved.myThemes, {[id]: e}); save(); }
// Waiting for more than a day.
const pubLate = e => !!(e && e.waiting && typeof e.since === "number" && Date.now() - e.since > PUB_LATE_MS);
function pubStatus(id) {
  const e = pubSaved(id), k = pubChecks[id];
  if (!e || !e.plugin || !e.version) return null;
  const problems = e.waiting && k && k.state === "open" && k.checked && Array.isArray(k.problems) ? k.problems : [];
  return {version: e.version, waiting: !!e.waiting, late: pubLate(e), problems};
}
const storeOnline = () => !(pluginHost.store && pluginHost.store.state === "offline");
const pubFile = id => (ted && ted.id === id ? ted.state.file : (myThemeList.find(x => String(x.file.id) === id) || {}).file);
// Publish…: a theme still waiting shows where it is; otherwise the sheet asks first.
function openPublish(id) {
  const f = pubFile(id);
  if (!f) return;
  const e = pubSaved(id), base = {theme: id, label: f.label || id, code: null, error: null, check: null};
  if (e && e.waiting && e.plugin && typeof e.next !== "string") {
    ui.pub = Object.assign(base, {version: e.version, first: !!e.pr, phase: "waiting", step: "waiting", done: [],
      late: pubLate(e), check: pubChecks[id] || null});
    pubCheck();
  } else pubAsk(base);
  renderAll();
}
function pubAsk(base) {
  ui.pub = Object.assign({}, base, {version: TED.nextVersion(saved, base.theme), first: TED.firstPublish(saved, base.theme),
    phase: "ask", step: "signIn", done: [], code: null, error: null, check: null});
}
// Publish (and Try again): the version is kept as `next` until the run ends, so a try that stops
// is finished by the next one under the same number.
function pubGo() {
  const p = ui.pub, f = p && pubFile(p.theme);
  if (!f) return;
  if (ted && ted.id === p.theme) tedSave.flush();
  pubKeep(p.theme, Object.assign({}, pubSaved(p.theme), {next: p.version}));
  ui.pub = Object.assign({}, p, {phase: "run", step: "signIn", done: [], code: null, error: null});
  send({publish: {start: {file: f, version: p.version, first: p.first}}});
  renderAll();
}
// Sign-in is waiting for the player to enter the code on GitHub: only Cancel or Esc stop it.
const pubSigningIn = () => !!ui.pub && ui.pub.phase === "run" && ui.pub.step === "signIn";
// Closing the sheet while it runs stops the run (Publish again carries on from where it got to).
function pubClose() {
  if (ui.pub && ui.pub.phase === "run") send({publish: "cancel"});
  ui.pub = null;
  renderAll();
}
function pubClick(e) {
  const b = e.target.closest("[data-pub]");
  if (!b || !ui.pub) return;
  const act = b.dataset.pub;
  if (act === "outside") { if (e.target === b && !pubSigningIn()) pubClose(); return; }
  if (act === "close" || act === "cancel") { pubClose(); return; }
  if (act === "go") { pubGo(); return; }
  if (act === "again") { pubAsk(ui.pub); renderAll(); return; }
  if (act === "code" && ui.pub.code) {
    ui.copyFor = "publish";
    send({copyText: String(ui.pub.code.user)});
    send({openUrl: GITHUB_DEVICE});
    return;
  }
  if (act === "show") {
    const e2 = pubSaved(ui.pub.theme);
    ui.pub = null;
    if (e2 && e2.plugin) openPluginPage(hub, e2.plugin); else renderAll();
  }
}
function pubReport(msg) {
  if (!msg || typeof msg !== "object") return;
  const id = String(msg.theme || ""), o = msg.outcome;
  if (ui.pub) ui.pub = TED.publishUpdate(ui.pub, msg);
  // The host decided the version (past one that's out already): a try that stops carries on at it.
  const s0 = pubSaved(id);
  if (!o && s0 && typeof s0.next === "string" && typeof msg.version === "string" && msg.version && msg.version !== s0.next)
    pubKeep(id, Object.assign({}, s0, {next: msg.version}));
  if (o && typeof o === "object" && typeof o.plugin === "string" && typeof o.version === "string" && pubSaved(id)) {
    // Listed: the Marketplace list has this version already (the sheet says Live).
    const e = Object.assign({}, pubSaved(id), {plugin: o.plugin, version: o.version, pr: typeof o.pr === "number" ? o.pr : null,
      waiting: o.listed !== true, since: Date.now()});
    delete e.next;
    delete pubChecks[id];
    pubKeep(id, e);
    pubRefresh(true);
    pubLive();
  }
  renderAll();
}
function pubChecked(r) {
  if (!r || typeof r !== "object") return;
  const hit = Object.entries(saved.myThemes || {}).find(([, e]) => e && e.plugin === r.plugin && e.pr);
  if (!hit) return;
  const [id, e] = hit;
  pubChecks[id] = r;
  if (ui.pub && ui.pub.theme === id) ui.pub = Object.assign({}, ui.pub, {check: r});
  // In: the store list catches up with it within the hour.
  if (r.state === "merged") pubKeep(id, Object.assign({}, e, {pr: null}));
  renderAll();
}
// The waiting themes the store list now has at their version are live.
function pubLive() {
  let any = false;
  const all = Object.assign({}, saved.myThemes);
  for (const [id, e] of Object.entries(all)) {
    if (!e || !e.waiting || !e.plugin || !TED.liveIn(pluginHost.store, e.plugin, e.version)) continue;
    all[id] = Object.assign({}, e, {waiting: false, pr: null});
    any = true;
    if (ui.pub && ui.pub.theme === id && ui.pub.phase === "waiting") ui.pub = Object.assign({}, ui.pub, {phase: "live", step: "live"});
  }
  if (any) { saved.myThemes = all; save(); }
}
// Waiting themes; after a day, only the hub opening (`now`) looks again.
const pubWaiting = now => Object.values(saved.myThemes || {}).some(e => e && e.waiting && (now || !pubLate(e)));
// The store list again (at most every 10 minutes unless `now`) while a theme waits for it.
function pubRefresh(now) {
  if (!pubWaiting(now) || (!now && Date.now() - pubRefreshed < PUB_REFRESH_MS)) return;
  pubRefreshed = Date.now();
  send({store: "refresh"});
}
function pubCheck() {
  const e = ui.pub && pubSaved(ui.pub.theme);
  if (!e || !e.plugin || !e.pr) return;
  pubLooked = Date.now();
  send({publish: {check: {plugin: e.plugin, pr: e.pr}}});
}
// Every waiting pull request, when the hub opens (at most every 2 minutes).
function pubCheckAll() {
  if (Date.now() - pubLooked < PUB_CHECK_MS) return;
  const open = Object.values(saved.myThemes || {}).filter(e => e && e.waiting && e.plugin && e.pr);
  if (!open.length) return;
  pubLooked = Date.now();
  for (const e of open) send({publish: {check: {plugin: e.plugin, pr: e.pr}}});
}
setInterval(() => {
  pubRefresh(false);
  if (ui.pub && ui.pub.phase === "waiting" && isOpen(hub) && Date.now() - pubLooked >= PUB_CHECK_MS) pubCheck();
}, 30000);
// Accounts' GitHub row: who publishing signs in as, and Sign out.
function githubHtml() {
  if (ui.ghLogin) return `<div class="gl">${G.row(`Signed in to GitHub as ${ui.ghLogin}`, `<button data-ghout>Sign out</button>`,
    {sub: "Publishing your themes uses this account."})}</div>`;
  return `<div class="gl">${G.row("Not signed in to GitHub", "", {sub: "Publishing a theme from the theme editor signs you in."})}</div>`;
}

// ---- the Custom windows tab (the builder): a card per window --------------------------------

// Profession names for the "+ spec…" filters (ids 1-9, the kit's PROF colour order).
const PROF_NAMES = ["", "Guardian", "Warrior", "Engineer", "Ranger", "Thief", "Elementalist", "Mesmer",
  "Necromancer", "Revenant"];
const FILTER_MAX = 9;
const filterLabel = f => f.startsWith("prof:") ? (PROF_NAMES[Number(f.slice(5))] || f) : f.slice(5);
const SEG_TEXT = {
  rows: [["players", "A player"], ["groups", "A subgroup"], ["both", "Both"], ["total", "One total"], ["boons", "A boon"]],
  heads: [["text", "Short names"], ["icons", "Icons"]],
  cells: [["plain", "Plain"], ["bars", "Bars"]],
  pcts: [["plain", "Plain"], ["scale", "Red to green"]],
  who: [["squad", "Squad"], ["group", "My subgroup"], ["me", "Just me"]],
  span: [["fight", "This fight"], ["last:10", "Last 10s"], ["last:30", "Last 30s"], ["last:60", "Last 60s"], ["session", "Whole session"]],
  look: [["table", "Table"], ["bars", "Bars"], ["number", "One number"], ["chart", "Chart"]],
  dir: [["desc", "Highest first"], ["asc", "Lowest first"]],
};
const AS_TEXT = {total: "total", per_s: "/s", share: "%"};
// The as toggle's next value: total, /s, % (no % for a number: it would always read 100%).
const nextAs = (as, look) => {
  const order = look === "number" ? ["total", "per_s"] : ["total", "per_s", "share"];
  return order[(order.indexOf(as) + 1) % order.length];
};
// The filters a card offers: every profession, the specs in the current feed, and its own.
function filterChoices(spec) {
  const out = PROF_NAMES.slice(1).map((_, i) => "prof:" + (i + 1));
  const specs = [...new Set(players().map(p => p.spec).filter(x => typeof x === "string" && /^[A-Za-z ]{1,24}$/.test(x)))].sort();
  for (const f of specs.map(x => "spec:" + x).concat(spec.who.filters)) if (!out.includes(f)) out.push(f);
  return out;
}
// only: the values offered (default: all of them).
const seg = (f, cur, only) => `<div class="seg" data-f="${f}">` + SEG_TEXT[f].filter(([v]) => !only || only.includes(v)).map(([v, t]) =>
  `<button data-cact="set" data-v="${v}"${v === cur ? ' class="on"' : ""}>${t}</button>`).join("") + `</div>`;
// anchor: the row settings search lights up.
const crow = (label, body, anchor) => `<div class="crow"${anchor ? ` data-anchor="${esc(anchor)}"` : ""}><span>${label}</span><div>${body}</div></div>`;
const HEAL_KEY = k => /^heal/.test(k) || k === "hps" || k === "bps" || k === "barrier";

// Column or subgroup choices a built-in table kept from before custom windows (they can no longer
// be made, only reset).
const builtinChanged = t => { const c = t.cfg; return Array.isArray(c.cols) || !!c.groupOnly; };
// The column picker's choices for a search: fight stats (or a boons window's measures) by name or
// header, and squad boons by name (or by a measure's name, which shows every boon). Boon stats are
// not offered to charts (summing uptime over players over time means nothing).
const BOON_MEAS = [["up", "Uptime"], ["self", "Self"], ["group", "Group"], ["squad", "Squad"]];
function pickerMatches(spec, query) {
  const C = axidpsCustom, match = texts => axidpsHub.textMatch(query, texts);
  if (spec.rows === "boons") return {fight: C.BOON_MEASURE_KEYS.filter(k => match([STATS[k].name])), boons: []};
  const fight = Object.keys(STATS).filter(k => !STATS[k].kind && !(STATS[k].pair && spec.look === "chart") &&
    match([STATS[k].name, STATS[k].head, STATS[k].label]));
  const boons = spec.look === "chart" ? [] : C.SQUAD_BOONS.filter(b =>
    match([STATS[`boon:${b}:up`].label, "boons", ...BOON_MEAS.map(x => x[1])]));
  return {fight, boons};
}
// Enter in the picker's search: the first match that isn't a column yet.
function firstPick(spec, query) {
  const m = pickerMatches(spec, query), has = k => spec.stats.some(s => s.key === k);
  return m.fight.concat(...m.boons.map(b => BOON_MEAS.map(x => `boon:${b}:${x[0]}`))).find(k => !has(k)) || null;
}
// A custom window's settings, in two columns: the left says what it counts, the right what it shows.
function customSettings(spec, full, filterOpen, note, addOpen) {
  const C = axidpsCustom, n = spec.stats.length, chart = spec.look === "chart", boons = spec.rows === "boons";
  const colsFull = n >= C.MAX_STATS;
  // Each column by its full name, with the header it shows in the window beside it.
  const rows = spec.stats.map((s, i) => {
    const as = STATS[s.key].rate || STATS[s.key].noAs || chart ? "" :
      `<button data-cact="as" class="as" data-tip="total, per second or % of everyone shown">${AS_TEXT[s.as]}</button>`;
    return `<div class="crw" data-k="${esc(s.key)}" data-i="${i}" data-tip="${esc(statTip(s))}">` +
      `<button class="grip" data-cact="grip" aria-label="Move" data-tip="drag to reorder">&#8942;&#8942;</button>` +
      `<span class="nm">${esc(STATS[s.key].name)}</span><span class="hd">${esc(statHead(s))}</span>${as}` +
      `<button data-cact="rm" aria-label="Remove"${n > 1 ? "" : " disabled"}>&times;</button></div>`;
  }).join("");
  // One click adds a column; one already shown is ticked.
  const has = k => spec.stats.some(s => s.key === k);
  const pick = (k, text, sub) => has(k)
    ? `<button class="pk on" disabled data-tip="already a column"><span>&#10003; ${esc(text)}</span>${sub ? `<i>${esc(sub)}</i>` : ""}</button>`
    : `<button class="pk" data-cact="add" data-k="${esc(k)}" data-tip="${esc(STATS[k].tip)}"${colsFull ? " disabled" : ""}>` +
      `<span>${esc(text)}</span>${sub ? `<i>${esc(sub)}</i>` : ""}</button>`;
  let adder;
  if (!addOpen) {
    adder = `<button class="addslot" data-cact="addopen"${colsFull ? ` disabled data-tip="A window shows up to ${C.MAX_STATS} tracked stats. Remove one to add another."` : ""}>` +
      `+ Add a stat</button>`;
  } else {
    const t = ui.text && ui.text.id === COL_SEARCH ? ui.text : null, query = t ? t.value : (hub.colQuery || "");
    const m = pickerMatches(spec, query);
    let body = "";
    if (boons) {
      // A boons window's rows are the boons; its columns are the measures.
      if (m.fight.length) body = `<div class="pgrid">` + m.fight.map(k => pick(k, STATS[k].name)).join("") + `</div>`;
    } else {
      if (m.fight.length) body = `<span class="grp">Fight</span><div class="pgrid">` +
        m.fight.map(k => pick(k, STATS[k].name, STATS[k].head)).join("") + `</div>`;
      const ups = C.SQUAD_BOONS.filter(b => !has(`boon:${b}:up`));
      if (m.boons.length) body += `<span class="grp">Boons</span><span class="bhint">uptime, or how much each player gives to themself, their group or the squad</span>` +
        (ups.length ? `<button class="pk" data-cact="addups" data-tip="add the uptime of every boon not shown yet"${colsFull ? " disabled" : ""}>` +
          `<span>+ Every boon's uptime</span></button>` : "") +
        `<div class="bgrid">` + m.boons.map(b => `<span class="bn">${esc(STATS[`boon:${b}:up`].label)}</span>` +
          BOON_MEAS.map(([x, text]) => pick(`boon:${b}:${x}`, text)).join("")).join("") + `</div>`;
    }
    if (!body) body = `<p class="note">No stats match “${esc(query.trim())}”.</p>`;
    const field = t
      ? `<span class="field focus search" data-cact="colsearch">${esc(t.value.slice(0, t.caret))}<i class="caret"></i>${esc(t.value.slice(t.caret))}</span>`
      : `<span class="field search${query ? "" : " empty"}" data-cact="colsearch">${esc(query || "Search stats")}</span>`;
    adder = `<div class="cpick"><div class="ph"><b>Add a stat</b>${field}<span>${n} of ${C.MAX_STATS}</span>` +
      `<button data-cact="addopen">Done</button></div>` +
      (colsFull ? `<p class="note">A window shows up to ${C.MAX_STATS} tracked stats. Remove one to add another.</p>` : "") + body + `</div>`;
  }
  const fl = spec.who.filters;
  const filters = (filterOpen ? filterChoices(spec) : fl).map(f => {
    const on = fl.includes(f);
    return `<span class="chip${on ? " on" : ""}"><button data-cact="filter" data-v="${esc(f)}"` +
      `${!on && fl.length >= FILTER_MAX ? " disabled" : ""}>${on ? "" : "+ "}${esc(filterLabel(f))}` +
      `${on ? " &times;" : ""}</button></span>`;
  }).join("") + `<span class="chip"><button data-cact="filters"${filterOpen ? ' class="on"' : ""}>` +
    `${filterOpen ? "Done" : "Only these classes"}</button></span>`;
  const sortKeys = ["name", ...new Set(spec.stats.map(s => s.key))];
  const sortBtns = sortKeys.map(k => `<button data-cact="sortkey" data-v="${esc(k)}"${spec.sort.key === k ? ' class="on"' : ""}>` +
    `${k === "name" ? "Name" : esc(STATS[k].label)}</button>`).join("");
  const dir = `<div class="seg" data-f="dir">` + SEG_TEXT.dir.map(([v, t]) =>
    `<button data-cact="sortdir" data-v="${v}"${(v === "asc") === !!spec.sort.asc ? ' class="on"' : ""}>${t}</button>`).join("") + `</div>`;
  const heal = spec.stats.some(s => HEAL_KEY(s.key));
  const table = spec.look === "table", named = spec.look !== "number" && spec.look !== "chart" && spec.rows !== "total";
  const hasBoon = spec.stats.some(s => STATS[s.key].kind === "boon");
  const boonCells = spec.stats.some(s => STATS[s.key].kind === "boon" || STATS[s.key].kind === "boons");
  const look = (table && hasBoon ? crow("Boon headers", seg("heads", spec.heads)) : "") +
    (table && boonCells ? crow("Boon cells", seg("cells", spec.cells)) : "") +
    (table && hasPcts(spec) ? crow("Percentages", seg("pcts", spec.pcts), "pcts") : "") +
    (named ? crow("Name length", `<div class="step"><button data-cact="names-" aria-label="Shorter">&minus;</button>` +
      `<b>${spec.nameMax ? `${spec.nameMax} letters` : "Full"}</b><button data-cact="names+" aria-label="Longer"` +
      `${spec.nameMax ? "" : " disabled"}>+</button></div>`) : "");
  // The name is in the page's head (renderWindows).
  const left = 
    crow("Each row is", seg("rows", spec.rows)) +
    crow("Count", seg("who", spec.who.base) + `<div class="chips">${filters}</div>`) +
    crow("Over", seg("span", spec.span)) +
    // A boons window is a table.
    crow("Show as", seg("look", spec.look, boons ? ["table"] : null));
  const right = crow("Tracked stats", `<div class="clist">${rows}${adder}</div>` +
      (heal ? `<p class="note">The game reports healing only for you and squadmates who share it, so other rows may read low.</p>` : "")) +
    (note ? `<div class="cnote">${esc(note)}</div>` : "") +
    crow("Sort by", `<div class="chips sortk">${sortBtns}</div>` + dir) +
    crow("How many rows", `<div class="step"><button data-cact="limit-" aria-label="Fewer">&minus;</button>` +
      `<b>${spec.limit || "Auto"}</b><button data-cact="limit+" aria-label="More">+</button></div>`) + look;
  // The window's page shows them as groups: what it counts, its columns, and the rest under Advanced.
  return {data: left, cols: right, look};
}
// ---- the Windows tab: every window in a list, the selected one's settings beside it -------------

// What windowList sorts: one item per window that has a blurb.
function pluginOf(x) {
  return pluginHost.list.find(p => p && typeof p === "object" && String(x.key).startsWith(String(p.id) + "/"));
}
function windowItems() {
  return wins.filter(x => x.def.blurb).map(x => {
    const kind = x.def.custom ? "custom" : x.def.plugin ? "plugin" : "builtin";
    const b1 = String(x.def.blurb[1] || "");
    const p = kind === "plugin" ? pluginOf(x) : null;
    const note = kind === "custom" ? "Your window"
      : kind === "plugin" ? (x.def.popup ? "Pop-up · " : "Plugin · ") + String(p ? p.name || p.id : x.def.blurb[0])
      : b1.charAt(0).toUpperCase() + b1.slice(1);
    return {id: x.id, key: x.key, name: x.def.blurb[0], note, kind, open: listedOpen(x)};
  });
}
const winById = id => wins.find(x => x.id === id);
// A toggle row; with `tip` (why it can't be switched on) it is drawn disabled and the tip says why.
const toggleHtml = (attrs, label, note, on, tip) =>
  `<div class="opt${tip ? " dis" : ""}" ${attrs}${tip ? ` data-tip="${esc(tip)}"` : ""}><div>${esc(label)}${note ? `<small>${esc(note)}</small>` : ""}</div>` +
  `<span class="tog${on ? " on" : ""}"><i></i></span></div>`;
// The width override of a window that can take one: Auto or Fixed, and the width (− and + by 10,
// or click it to type one); Use for all tables gives every such window this width.
function widthHtml(x) {
  if (!widthable(x)) return "";
  const v = widthOf(x);
  const seg = `<div class="seg"><button data-wd="auto"${v ? "" : ' class="on"'}>Auto</button><button data-wd="fix"${v ? ' class="on"' : ""}>Fixed</button></div>`;
  const step = v ? `<div class="step"><button data-wd="-10">&minus;</button>${widthField(x, v)}<button data-wd="10">+</button></div>` : "";
  return G.row("Width", seg + step, {sub: x.id === "fights" ? "Auto is its usual width." : sizedPlugin(x) ? "Auto fits what it shows." : "Auto fits the columns.", anchor: "width"}) +
    (v ? G.row("Line up the others", `<button data-wd="all" data-tip="this width for every table, bars and number window">Use for all tables</button>`) : "");
}
// The height of a window that can take one (Fights): Auto or Fixed, and the height (− and + by 10,
// or click it to type one), as the width.
function heightHtml(x) {
  if (!heightable(x)) return "";
  const v = fixedH(x);
  const seg = `<div class="seg"><button data-ht="auto"${v ? "" : ' class="on"'}>Auto</button><button data-ht="fix"${v ? ' class="on"' : ""}>Fixed</button></div>`;
  const step = v ? `<div class="step"><button data-ht="-10">&minus;</button>${heightField(x, v)}<button data-ht="10">+</button></div>` : "";
  const sub = x.id !== "fights" ? "Auto fits what it shows." : v ? "The list of fights stays open and fills it." : "Auto opens the list of fights when you ask.";
  return G.row("Height", seg + step, {sub, anchor: "height"});
}
const PF_TEXT = "pf:";
// The Profiles page: one row per profile (name, Use, WvW/PvP/PvE, this character, Remove) and New profile.
const PF_MODE_ICON = {wvw: "castle", pvp: "swords", pve: "trees"};
function profilesHtml() {
  const list = saved.profiles || [], me = myChar();
  const field = p => {
    const t = ui.text && ui.text.id === PF_TEXT + p.id ? ui.text : null;
    return t ? `<span class="field focus" data-pfname="${esc(p.id)}">${esc(t.value.slice(0, t.caret))}<i class="caret"></i>${esc(t.value.slice(t.caret))}</span>`
      : `<span class="field" data-pfname="${esc(p.id)}" data-tip="click to rename">${esc(p.name)}</span>`;
  };
  const nb = (attrs, name, tip, ink = "dim") => `<button class="nb" ${attrs} data-tip="${esc(tip)}">${icon("lucide:" + name, 15, ink)}</button>`;
  const rows = list.map(p => {
    const on = p.id === saved.profile, mine = !!me && p.chars.includes(me);
    const modes = PF.MODES.map(m => {
      const has = (p.modes || []).includes(m), n = PF.MODE_NAME[m];
      return nb(`data-pfmode="${esc(p.id)}:${m}"`, PF_MODE_ICON[m],
        has ? `switches in for ${n}; click to stop` : `switch to this profile in ${n}`, has ? "accent" : "dim");
    }).join("");
    return G.row(field(p),
      modes + (me ? nb(`data-pfchar="${esc(p.id)}"`, "user-round", mine ? `switches in for ${me}; click to stop` : `switch to this profile when you play ${me}`,
        mine ? "accent" : "dim") : "") +
      nb(`data-pfexp="${esc(p.id)}"`, "copy", "copy a code for this profile to send someone") +
      nb(`data-pfdel="${esc(p.id)}"`, "trash-2", "remove") +
      (on ? G.ok("In use") : `<button data-pfuse="${esc(p.id)}">Use</button>`),
      {labelHtml: true, sub: PF.describe(p)});
  });
  return `<div class="gl">${rows.length ? rows.join("") : G.row("No profiles yet", "", {sub: "Save these windows as a profile to switch between layouts."})}</div>` +
    `<div class="pfacts"><button data-pfnew${list.length >= PF.MAX ? ` disabled data-tip="You can have ${PF.MAX} profiles."` : ""}>` +
    `${icon("lucide:plus", 15, "text")}New profile from these windows</button>` +
    `<button data-pfimp data-tip="add a profile from a code someone sent you (copy it first)">Import</button></div>` +
    (ui.pfMsg ? `<p class="note">${esc(ui.pfMsg)}</p>` : "");
}
// The GW2 API keys page: the name for the next key and Paste key at the top, then one row per
// saved key (its name to click and rename, account, masked key, whether plugins use it, Remove).
const GK_TEXT = "gk:", GK_NEW = "gk-new";
function gw2KeysHtml() {
  const m = axidpsHub.gw2Keys(ui.gw2key);
  const typing = (id, attrs) => {
    const t = ui.text && ui.text.id === id ? ui.text : null;
    return t ? `<span class="field focus" ${attrs}>${esc(t.value.slice(0, t.caret))}<i class="caret"></i>${esc(t.value.slice(t.caret))}</span>` : null;
  };
  if (m.loading) return `<div class="gl">${G.row("Looking…", "")}</div>`;
  if (!m.rows.length) return `<div class="gl">${G.row("No keys yet", "", {sub: m.note})}</div>`;
  const rows = m.rows.map(r => G.row(typing(GK_TEXT + r.id, `data-gw2name="${r.id}"`) ||
      `<span class="field" data-gw2name="${r.id}" data-tip="click to rename">${esc(r.name)}</span>`,
    (r.used ? G.ok("Plugins use this") : "") +
      `<button class="nb" data-gw2del="${r.id}" data-tip="remove"${ui.gw2busy ? " disabled" : ""}>${icon("lucide:minus-circle", 15, "dim")}</button>`,
    {labelHtml: true, lead: G.mini("#c98a12", "key-round"), ind: true, sub: r.detail, tip: "It can read: " + r.reads}));
  return `<div class="gl">${rows.join("")}</div>` + (m.rows.length > 1 ? `<p class="gfoot">${esc(m.note)}</p>` : "");
}
// The width's number: a click types one in (Enter keeps it, Esc puts the old one back).
const WD_TEXT = "wd:";
function widthField(x, v) {
  const t = ui.text && ui.text.id === WD_TEXT + x.key ? ui.text : null;
  if (!t) return `<b class="field num" data-wdtext data-tip="click to type a width">${v || "auto"}</b>`;
  return `<b class="field num focus" data-wdtext>${esc(t.value.slice(0, t.caret))}<i class="caret"></i>${esc(t.value.slice(t.caret))}</b>`;
}
// Which way a window grows as it changes size (saved.win up): Down keeps its top edge in place,
// Up its bottom edge, as arcdps's grow upwards.
const GROW = [["down", "Down"], ["up", "Up"]];
function growHtml(x) {
  if (!growable(x)) return "";
  return G.row("Grows", G.seg(GROW, winSet(x).up === true ? "up" : "down", "data-grow"),
    {sub: "Up keeps the bottom edge in place as the window changes size.", anchor: "grow"});
}
// A window's title bar and background (plugin windows have theirs in their Window box).
const lookHtml = x => lookable(x) ?
  toggleHtml('data-ws="bar" data-anchor="look"', "Title bar", "Shows while you arrange windows either way.", winSet(x).bar !== false) +
  toggleHtml('data-ws="clear"', "See-through background", "", winSet(x).clear === true) : "";
// A window page's Size box: width, height and which way it grows.
const sizeHtml = x => widthHtml(x) + heightHtml(x) + growHtml(x);
// The height's number, typed as the width's.
const HT_TEXT = "ht:";
function heightField(x, v) {
  const t = ui.text && ui.text.id === HT_TEXT + x.key ? ui.text : null;
  if (!t) return `<b class="field num" data-httext data-tip="click to type a height">${v || "auto"}</b>`;
  return `<b class="field num focus" data-httext>${esc(t.value.slice(0, t.caret))}<i class="caret"></i>${esc(t.value.slice(t.caret))}</b>`;
}
// A typed height: digits only, kept inside MIN_H..MAX_H; empty or "auto" goes back to auto.
function typedHeight(key, text) {
  const x = wins.find(v => v.key === key), s = String(text).trim().toLowerCase();
  if (!x) return;
  if (!s || s === "auto") setWin(x, {h: undefined});
  else if (/^\d+$/.test(s)) setWin(x, {h: Math.max(MIN_H, Math.min(MAX_H, Number(s)))});
}
// A click on a height control for window `x`: Fixed starts at its height now.
function heightAct(x, how) {
  const cur = fixedH(x) || Math.round(((x.body.querySelector(".fwin") || x.body).getBoundingClientRect().height)) || 160;
  if (how === "auto") setWin(x, {h: undefined});
  else if (how === "fix") setWin(x, {h: Math.max(MIN_H, Math.min(MAX_H, Math.max(cur, 160)))});
  else setWin(x, {h: Math.max(MIN_H, Math.min(MAX_H, cur + Number(how)))});
}
// A typed width: digits only, kept inside MIN_W..MAX_W; empty or "auto" goes back to auto.
function typedWidth(key, text) {
  const s = String(text).trim().toLowerCase();
  saved.width = Object.assign({}, saved.width);
  if (!s || s === "auto") delete saved.width[key];
  else if (/^\d+$/.test(s)) saved.width[key] = Math.max(MIN_W, Math.min(MAX_W, Number(s)));
  save();
}
// A click on a width control for window `x`.
function widthAct(x, how) {
  saved.width = Object.assign({}, saved.width);
  const cur = widthOf(x) || Math.round(x.body.getBoundingClientRect().width) || 300;
  if (how === "auto") delete saved.width[x.key];
  else if (how === "fix") saved.width[x.key] = Math.max(MIN_W, Math.min(MAX_W, cur));
  else if (how === "all") {
    for (const k of axidpsHub.lineUpTargets(wins.map(v => ({key: v.key, id: v.id, widthable: widthable(v)})))) saved.width[k] = cur;
  }
  else saved.width[x.key] = Math.max(MIN_W, Math.min(MAX_W, cur + Number(how)));
  save(); renderAll();
}
// A window with player rows (a table, or a custom table or bars): rank numbers, blank rows and
// footer totals apply to it.
const rowsWin = w => !!(w.def.table || (w.def.custom && w.def.spec && (w.def.spec.look === "table" || w.def.spec.look === "bars")));
// A stat a footer can total: a tracked one (not a pair or a boon).
const footable = k => !!STATS[k] && !STATS[k].pair && !/^boon/.test(STATS[k].kind || "");
// The footer totals offered first: players and the window's own stats.
function footOwn(w) {
  const keys = w.def.custom ? w.def.spec.stats.map(s => s.key) : colsOf(w);
  return [FOOT_PLAYERS].concat([...new Set(keys)].filter(footable));
}
// Every total its footer can show, in order: its own, then any other stat (a total needn't be a
// column, so the footer can carry what the rows leave out).
function footChoices(w) {
  const own = footOwn(w);
  return own.concat(Object.keys(STATS).filter(k => footable(k) && !own.includes(k)));
}
// The footer parts a window shows now (its pick, else its own text's: players and its stats).
const footNow = w => winSet(w).footKeys || null;
// A pick in a set (Which totals): a check when it's picked. check: false for an action chip (Usual).
const chip = (attrs, label, on, tip, check = true) => `<button class="chip${on ? " on" : ""}${check ? " pick" : ""}" ${attrs}` +
  `${tip ? ` data-tip="${esc(tip)}"` : ""}>${check ? icon(on ? "lucide:check" : "lucide:plus", 12, on ? "accent" : "faint") : ""}${esc(label)}</button>`;
// The selected window's display settings: rank numbers, empty rows, footer totals and the damage
// share (main), then which totals and compact parts (adv, under Advanced).
function displayParts(x) {
  const out = {main: "", adv: ""};
  if (x.def.bare || x.def.session) return out;
  if (pluginRows(x)) out.main += rowsStep(x);
  if (rowsWin(x) && !(x.def.custom && x.def.spec.rows === "total")) {
    // A custom window sets its rows with How many rows.
    if (x.def.table) out.main += rowsStep(x);
    out.main += toggleHtml('data-ws="rank"', "Rank numbers", "", rankOn(x)) +
      toggleHtml('data-ws="full"', "Keep empty rows", "The window keeps its height as players leave.", fullOn(x));
  }
  // Columns are arranged in the window itself (Arrange); here they only go back as they came. A
  // built-in table also lists its columns by their full names (it has no Columns group of its own).
  if (colTable(x)) {
    const ch = colsChanged(x);
    const extra = x.def.table && !Array.isArray(x.cfg.cols) ? (x.def.extra || []) : [];
    const names = x.def.table ? colsOf(x).filter(k => STATS[k] && !extra.includes(k)).map(k => STATS[k].name || STATS[k].label) : [];
    const how = "Drag a header in Arrange to move a column, or its edge to resize it.";
    out.main += `<div class="opt" data-anchor="columns"><div>Columns<small>${esc(names.length ? names.join(", ") + ". " + how : how)}</small></div>` +
      (ch ? `<button data-ws="resetcols" data-tip="the usual order and widths">Reset</button>` : "") + `</div>`;
  }
  const hasFoot = rowsWin(x) || ["timeline"].includes(x.id) || (x.def.custom && x.def.spec.look === "chart");
  if (hasFoot) out.main += toggleHtml('data-ws="foot"', "Footer totals", "", footOn(x));
  if (x.def.table && colsOf(x).includes("damage"))
    out.main += toggleHtml('data-ws="share"', "Damage % share", "Adds each player's share, as 1.2M (9%).", shareOn(x));
  if (hasFoot && footOn(x) && rowsWin(x) && !(x.def.custom && x.def.spec.rows === "boons")) {
    const pick = footNow(x);
    // Its own stats and any picked one; the rest under More stats.
    const own = footOwn(x), all = footChoices(x);
    const shown = ui.footMore ? all : all.filter(k => own.includes(k) || (!!pick && pick.includes(k)));
    out.adv += `<div class="opt chips"><div>Which totals<small>${pick ? "Pick up to 4. A total needn't be a column." : "Its usual totals until you pick."}</small></div><div class="chipset">` +
      shown.map(k => chip(`data-fk="${esc(k)}"`, k === FOOT_PLAYERS ? "Players" : STATS[k].name || STATS[k].label, !!pick && pick.includes(k))).join("") +
      (shown.length < all.length || ui.footMore ? chip('data-fkmore="1"', ui.footMore ? "Fewer" : "More stats", false,
        ui.footMore ? "only this window's stats" : "totals for stats the window doesn't show", false) : "") +
      (pick ? chip('data-fk=""', "Usual", false, "back to its usual totals", false) : "") + `</div></div>`;
  }
  if (canCount(x)) {
    const cur = countsOf(x);
    out.adv = `<div class="opt" data-anchor="counts"><div>Counts<small>WvW damage to siege, gates, walls, guards and NPCs. Hits on your squad always count.</small></div>` +
      `<div class="seg">${axidpsCounts.MODES.map(([m, t]) => `<button data-counts="${m}"${m === cur ? ' class="on"' : ""}>${esc(t)}</button>`).join("")}</div></div>` + out.adv;
  }
  const c = compactOf(x), own = !!winSet(x).compact;
  const parts = COMPACT_PARTS.filter(([k]) => k === "head" || (k === "foot" ? hasFoot : !x.def.plugin || pluginRows(x)));
  // Compact, part by part: toggles, as Compact on Appearance until one is changed here.
  out.adv += parts.map(([k, label], i) => toggleHtml(`data-cp="${k}"`, "Compact " + label.toLowerCase(),
    i === 0 && !own ? "Follows Compact on Appearance until you change it here." : "", c[k])).join("") +
    (own ? `<div class="opt"><div>Compact<small>Set for this window.</small></div>` +
      `<button data-cp="" data-tip="follow Compact on Appearance again">Like appearance</button></div>` : "");
  return out;
}
// Rows before scroll (built-in tables and plugin windows with rows): − and +, Auto at the start.
const rowsStep = x => `<div class="opt" data-anchor="rows"><div>Rows before scroll<small>Auto follows Players per table.</small></div>` +
  `<div class="step"><button data-ws="rows-" aria-label="Fewer">&minus;</button><b>${winSet(x).rows || "Auto"}</b>` +
  `<button data-ws="rows+" aria-label="More">+</button></div></div>`;
const displayHtml = x => { const d = displayParts(x); return d.main + d.adv; };
// A plugin's tile: its manifest's icon and accent if it chose them, else hub-model's pick.
// icon: its window glyph or store listing icon.
function plugTile(id, icon, on = true) {
  const p = pluginHost.list.find(x => x && typeof x === "object" && String(x.id) === String(id));
  return axidpsHub.pluginTile({id: String(id), icon, pick: p && typeof p.icon === "string" ? p.icon : "", accent: accentOf(id), on});
}
// A plugin's own colour (its manifest's accent, "#rrggbb"), or "" (hub-model picks one from its id).
function accentOf(id) {
  const p = pluginHost.list.find(x => x && typeof x === "object" && String(x.id) === String(id));
  return p && typeof p.accent === "string" ? p.accent : "";
}
// A hotkey as keycaps: click, then press the keys (Esc keeps the old one, Delete clears it).
// r: a hub-model hotkeyRows row.
// r.reset: it isn't on its default, so a Reset puts it back.
const keycapHtml = r => (r.reset ? `<button class="quiet hkreset" data-hkreset="${esc(r.fullId)}" data-def="${esc(r.def)}" ` +
    `data-tip="back to ${esc(axidpsHub.keyLabel(r.def))}">Reset</button>` : "") + keycapOnly(r);
const keycapOnly = r => r.fixed ? `<span class="kc fixed">${G.keys(r.key)}</span>`
  : r.waiting ? `<button class="kc rec" data-hkset="${esc(r.fullId)}" data-tip="Esc keeps the old one">Type a shortcut…</button>`
  : r.key ? `<button class="kc" data-hkset="${esc(r.fullId)}" data-tip="click to change">${G.keys(r.key)}</button>`
  : `<button class="kc none" data-hkset="${esc(r.fullId)}">Add shortcut</button>`;
// A window's tile (its kind's, or its plugin's) and the colour its box has on the screen in miniature.
function winTile(v) {
  if (v && v.def.custom) return {icon: "layers", colour: "#2b6f6b", line: "#3fb4ab"};
  if (v && v.def.plugin) {
    const p = pluginOf(v), row = p && (hub.storeRows || []).find(r => r.id === String(p.id));
    const t = plugTile(p ? String(p.id) : "", row ? row.icon : "");
    return Object.assign(t, {line: t.colour});
  }
  return {icon: "table-2", colour: "#3a4a6b", line: "#7aa2f7"};
}
// What a window is, under its name: Built in, Your window or its plugin's name.
function winKind(v) {
  if (v && v.def.custom) return "Your window";
  if (v && v.def.plugin) { const p = pluginOf(v); return p ? String(p.name || p.id) : "Plugin"; }
  return "Built in";
}
const winIcon = open => `<span class="ic">${open ? '<i style="width:90%"></i><i style="width:62%"></i><i style="width:42%"></i>' : ""}</span>`;
const ADD_TIP = "a blank window, or a copy of one you have";
// A click in the Windows page's Layout groups (once Options > Windows).
function layoutClick(e) {
  const t = e.target;
  const st = t.closest("[data-rows]");
  if (st) { saved.rows = Math.max(1, Math.min(MAX_ROWS, maxRows() + Number(st.dataset.rows))); save(); renderAll(); return; }
  const gp = t.closest("[data-gap]");
  if (gp) { saved.snapGap = Math.max(0, Math.min(MAX_GAP, snapGap() + Number(gp.dataset.gap))); save(); renderAll(); return; }
  if (t.closest("[data-merge]")) { saved.merge = !saved.merge; save(); renderAll(); return; }
  if (t.closest("[data-dragfree]")) { saved.dragFree = !saved.dragFree; save(); renderAll(); return; }
  if (t.closest("[data-maphide]")) { saved.mapHide = saved.mapHide === false; save(); renderAll(); return; }
  if (t.closest("[data-dragdetails]")) { saved.dragDetails = !saved.dragDetails; save(); renderAll(); }
}
// The screen in miniature: the game's UI areas (faint) and every open window, each a link to its page.
function miniScreen(items) {
  const [sw, sh] = ui.screen, name = new Map(items.map(i => [i.id, i]));
  const pc = (v, t) => (Math.max(0, Math.min(1, v / t)) * 100).toFixed(2) + "%";
  const box = r => `left:${pc(r.x, sw)};top:${pc(r.y, sh)};width:${pc(r.w, sw)};height:${pc(r.h, sh)}`;
  // A window is drawn at least big enough for its name (an empty one out of combat is little more
  // than its title bar). Windows in the right or lower half are anchored by that edge, so the
  // extra size grows inwards and the box stays on the screen.
  const winBox = r => {
    const x = Math.max(0, Math.min(r.x, sw - r.w)), y = Math.max(0, Math.min(r.y, sh - r.h));
    const h = x + r.w / 2 > sw / 2 ? `right:${pc(sw - x - r.w, sw)}` : `left:${pc(x, sw)}`;
    const v = y + r.h / 2 > sh / 2 ? `bottom:${pc(sh - y - r.h, sh)}` : `top:${pc(y, sh)}`;
    return `${h};${v};width:${pc(r.w, sw)};height:${pc(r.h, sh)}`;
  };
  const zones = (ui.zones || []).filter(z => z && z.w > 0 && z.h > 0).map(z =>
    `<i class="mz" style="${box(z)}">${esc(String(z.label || "").toLowerCase())}</i>`).join("");
  const shown = movable().filter(v => isOpen(v) && name.has(v.id)).map(v => {
    const it = name.get(v.id), k = winTile(v).line;
    return `<div class="mw" data-page="win:${esc(v.id)}" data-tip="${esc(it.name)}" style="${winBox(rectOf(v))};border-color:${k}">` +
      `<b style="background:${alpha(k, 0.35)}">${esc(it.name)}</b>` +
      [80, 62, 45].map(f => `<i style="width:${f}%;background:${alpha(k, 0.45)}"></i>`).join("") + `</div>`;
  }).join("");
  // Where plugin notices show (Notifications, below): a bell at the spot, the size of one notice.
  const [nx, ny] = axidpsHub.noticeSpot(saved.noticeAt, ui.zones, [sw, sh], [340, 60]);
  const bell = `<i class="mn" data-tip="plugin notices show here" style="${box({x: nx, y: ny, w: 340, h: 60})}">` +
    `${icon("lucide:bell", 11, "dim")}</i>`;
  return `<div class="mscreen"><div style="padding-top:${(sh / sw * 100).toFixed(2)}%"></div>${zones}${bell}${shown}</div>`;
}
// The Windows page (the screen, the windows on it and hidden, Layout) or a window's own page
// (win:<id>). Each part is drawn again only when its markup changes (the feed redraws the hub
// many times a second).
function renderWindows(w) {
  const C = axidpsCustom, full = saved.custom.length >= C.MAX_CUSTOM;
  if (full) w.addMenu = false;
  const items = windowItems();
  const rows = axidpsHub.windowList(items, saved.merge ? saved.groups : []);
  const k = axidpsHub.pageKind(w.nav.page);
  const x = k.kind === "win" ? winById(k.id) : null;
  const openCount = wins.filter(v => capped(v) && isOpen(v)).length;
  const atlasFull = wins.some(v => v.overAtlas);
  const blockOf = open => axidpsHub.showBlock({open, openCount, cap: CAP, atlasFull});
  const put = (el, html) => { if (el._html !== html) { el._html = html; el.innerHTML = html; } };
  const q = sel => w.body.querySelector(sel);
  q(".wov").style.display = x ? "none" : "";
  q(".wdet").style.display = x ? "" : "none";

  if (!x) {
    put(q(".wmini"), miniScreen(items));
    // Only near the limit: how many more can show.
    q(".wcount").textContent = openCount >= CAP - 2 ? (openCount >= CAP ? `${CAP} windows can show at once.` : `${CAP - openCount} more can show.`) : "";
    const add = q('[data-act="addtable"]');
    add.disabled = full;
    add.dataset.tip = full ? `You can have ${C.MAX_CUSTOM} of your own windows. Remove one first.` : ADD_TIP;
    add.classList.toggle("on", !!w.addMenu);
    const tables = wins.filter(v => v.def.table);
    // New window: a sheet with Blank and a copy of each window you could start from.
    const choice = (attrs, ic, label) => `<button ${attrs}>${icon("lucide:" + ic, 15, "text")}${esc(label)}</button>`;
    put(q(".addmenu"), w.addMenu ? `<div class="scrim" data-cact="addcancel"><div class="sheet" data-cact="sheet"><h3>New window</h3>` +
      `<p>Start from scratch, or copy one you have.</p><div class="choice">` + choice('data-cact="addblank"', "file-plus-2", "Blank") +
      tables.map(t => choice(`data-cact="addfrom" data-v="${esc(t.id)}"`, "copy", "Copy of " + t.def.blurb[0])).join("") +
      saved.custom.map(sp => choice(`data-cact="addfrom" data-v="${esc(sp.id)}"`, "copy", "Copy of " + sp.name)).join("") +
      `</div><div class="acts"><button data-cact="addcancel">Cancel</button></div></div></div>` : "");
    // A row per window: its tile, what it is, its switch; the row itself opens the window's page.
    const row = r => {
      const hid = !r.open, why = hid ? blockOf(false) : "", v = winById(r.id), t = winTile(v);
      return `<div class="gr go ind wrow${hid ? " hid" : ""}${r.depth ? " joined" : ""}${why ? " dis" : ""}" data-page="win:${esc(r.id)}">` +
        G.mini(t.colour, t.icon) + `<div class="gla">${esc(r.name)}<small>${esc(winKind(v))}</small></div><div class="gctl">` +
        (hid ? `<span class="tog" data-show="${esc(r.id)}"${why ? ` data-tip="${esc(why)}"` : ""}><i></i></span>`
          : `<span class="tog on" data-hide="${esc(r.id)}"><i></i></span>`) +
        `${icon("lucide:chevron-right", 15, "faint")}</div></div>`;
    };
    put(q(".wlists"), `<h4 class="gh"><span>On screen</span></h4><div class="gl">` +
      (rows.onScreen.map(row).join("") || `<div class="gr"><div class="gla"><small>No windows on screen.</small></div></div>`) + `</div>` +
      (rows.hidden.length ? `<h4 class="gh"><span>Hidden</span></h4><div class="gl">${rows.hidden.map(row).join("")}</div>` : "") +
      `<p class="gfoot win-note"${ui.notice ? "" : ' style="display:none"'}>${esc(ui.notice)}</p>`);
    return;
  }

  // A window's page.
  const ws = q(".ws"), head = q(".ws .head"), grid = q(".ws .grid");
  ws.dataset.c = x.id;
  const open = listedOpen(x), it = items.find(v => v.id === x.id) || {name: x.id, note: "", kind: "builtin"}, why = blockOf(open);
  const p = it.kind === "plugin" ? pluginOf(x) : null;
  const canCopy = !!(x.def.table || x.def.custom);
  // The head: the window's tile, its name (click to rename, when it can be) and what it is.
  const t = winTile(x);
  const nameEl = renamable(x) || x.def.custom
    ? nameField(x.def.custom ? {id: x.def.spec.id, name: x.def.spec.name} : {id: x.id, name: nameOf(x)}).replace('class="field', 'class="field namefield').replace('data-cact="name"',
      `data-cact="name" data-tip="${esc(x.def.custom ? "click to rename" : `click to rename; empty: its usual name, ${x.def.usual[1]}`)}"`)
    : `<h2>${esc(it.name)}</h2>`;
  const kindSub = x.def.custom ? "Your window"
    : p ? `From <a data-page="plugin:${esc(String(p.id))}">${esc(String(p.name || p.id))}</a>` : "Built-in window";
  put(head, `<div class="hero-row">${G.mini(t.colour, t.icon, 56)}<div class="grow">${nameEl}<div class="meta">${kindSub}</div></div></div>`);
  // Groups of the old settings rows (.opt), drawn as grouped lists.
  const box = (title, html) => html ? (title ? `<h4 class="gh"><span>${esc(title)}</span></h4>` : `<div class="gsp"></div>`) +
    `<div class="gl gopt">${html}</div>` : "";
  const blocked = !open && !!why;
  const show = `<div class="gsp"></div><div class="gl"><div class="gr${blocked ? " dis" : ""}" data-act="toggle"${blocked ? ` data-tip="${esc(why)}"` : ""}>` +
    `<div class="gla">Show on screen</div><div class="gctl">${G.tog(open)}</div></div>` +
    `<div class="gr" data-ws="wvw" data-anchor="wvw"><div class="gla">Only in WvW<small>Hidden on other maps. Armistice Bastion counts as WvW.</small></div>` +
    `<div class="gctl">${G.tog(wvwOn(x))}</div></div></div>`;
  const fight = toggleHtml('data-tog="fight"', "Show fight state", "The footer light and fight time, or the title-bar text. " +
    "A merged window shows it once.", fightOn(x.key));
  const disp = displayParts(x);
  const copyBtn = canCopy ? `<div class="wacts"><button data-cact="copy"${full ? ` disabled data-tip="You can have ${C.MAX_CUSTOM} of your own windows. Remove one first."` : ""}>` +
    `${icon("lucide:copy", 15, "text")}Make an editable copy</button></div>` : "";
  let body = show;
  if (x.def.plugin) {
    // How it sits on screen here; what the plugin does is on the plugin's page.
    const sec = p ? pluginHost.panelModel(p, saved).filter(sc => sc.fullId === x.key) : [];
    // Laid out as a built-in window's: Size, Window, Display, then the plugin's own page and Advanced.
    body += box("Size", sizeHtml(x)) +
      box("Window", sec.length ? plugPanel(sec.map(sc => Object.assign({}, sc, {fields: []}))) : "") + box("Display", disp.main);
    if (p) body += G.group("", [G.row(`${String(p.name || p.id)} settings`, "", {go: true, ind: true, lead: G.mini(t.colour, t.icon),
      attrs: `data-page="plugin:${esc(String(p.id))}"`, sub: "What it shows, hotkeys and permissions"})],
      "A window's page sets how it sits on screen. What a plugin does is set on the plugin's page.");
    if (disp.adv) body += G.disc(w, "adv:" + x.id, "Advanced", box("", disp.adv));
  } else if (x.def.custom) {
    const cs = customSettings(x.def.spec, full, w.filterOpen === x.id,
      w.cardNote && w.cardNote.id === x.id ? w.cardNote.text : "", w.addCol === x.id);
    body += box("Data", cs.data) + box("Columns", cs.cols) + box("Size", sizeHtml(x)) + box("Window", lookHtml(x)) + box("Display", disp.main) +
      G.disc(w, "adv:" + x.id, "Advanced", box("", (cs.look || "") + fight + disp.adv)) +
      `<div class="wacts"><button class="danger" data-cact="del">${icon("lucide:trash-2", 15, "bad")}Remove window…</button></div>`;
  } else {
    body += box("Size", sizeHtml(x)) + box("Window", lookHtml(x)) + box("Display", disp.main);
    if (x.def.table) {
      const extra = Array.isArray(x.cfg.cols) ? [] : (x.def.extra || []).filter(k => STATS[k]);
      body += (extra.length ? `<div class="gsp"></div><div class="gl gopt">` +
        extra.map(k => toggleHtml(`data-extra="${k}"`, STATS[k].name, `Adds a ${STATS[k].name.toLowerCase()} column: ${STATS[k].tip}.`,
          colsOf(x).includes(k))).join("") + `</div>` : "") +
        `<p class="gfoot">To choose which stats a built-in window shows, make an editable copy.</p>` + copyBtn +
        (builtinChanged(x) ? `<div class="wacts"><button data-cact="defaults" data-tip="its default stats, for the whole squad">Use the defaults</button></div>` : "");
    }
    body += G.disc(w, "adv:" + x.id, "Advanced", box("", fight + disp.adv));
  }
  put(grid, body);
}
// A click on a card's control (data-cact) or the Add a window menu.
function builderAct(hw, b) {
  const act = b.dataset.cact, v = b.dataset.v;
  if (act === "addcancel") {
    // Cancel, or a click on the dimmed page around the sheet (the sheet itself is data-cact="sheet").
    hw.addMenu = false; renderAll(); return;
  }
  if (act === "addblank" || act === "addfrom") {
    hw.addMenu = false;
    const from = act === "addfrom" ? wins.find(x => x.id === v) : null;
    if (act === "addfrom" && !from) return;
    addCustom(from);
    return;
  }
  const card = b.closest("[data-c]");
  const t = card && wins.find(x => x.id === card.dataset.c);
  if (!t) return;
  hw.cardNote = null;
  if (act === "copy") { addCustom(t); return; }
  if (act === "name" && renamable(t)) return startText(t.id);
  if (act === "defaults" && t.def.table) {
    const c = t.cfg, was = {cols: c.cols, groupOnly: c.groupOnly};
    delete c.cols; delete c.groupOnly;
    t.offset = 0; save(); renderAll();
    hubToast("Back to its default stats", () => {
      for (const [k, v] of Object.entries(was)) if (v !== undefined) t.cfg[k] = v;
      save(); renderAll();
    });
    return;
  }
  if (!t.def.custom) return;
  const spec = t.def.spec, id = spec.id;
  const stats = spec.stats.map(s => Object.assign({}, s));
  const note = text => { hw.cardNote = {id, text}; hw.builderKey = ""; hw.def.render(hw); };
  const chip = b.closest("[data-i]"), i = chip ? Number(chip.dataset.i) : -1;
  switch (act) {
    case "name": return startText(id);
    case "del":
      // Asked first, as the mockup's Remove window… does.
      return hubConfirm(`Remove “${spec.name}”? Its columns and settings go with it.`, "Remove", () => {
        if (hw.filterOpen === id) hw.filterOpen = "";
        if (hw.addCol === id) hw.addCol = "";
        removeCustom(id);
        if (hw.nav && hw.nav.page === "win:" + id) hubGo(hw, "windows");
      });
    case "set": {
      const f = b.closest("[data-f]").dataset.f;
      if (f === "who") return updateSpec(id, {who: {base: v, filters: spec.who.filters}});
      const next = updateSpec(id, {[f]: v});
      // Say what the change took away.
      const lost = next && spec.stats.length && spec.stats.some(s => !next.stats.some(x => x.key === s.key));
      if (next && lost && f === "rows" && v === "boons") note("Boons windows show only Uptime, Self, Group and Squad; your other stats were dropped.");
      else if (next && lost && f === "rows" && spec.rows === "boons") note("Those measures are for boons windows only, so they were dropped.");
      else if (next && lost && f === "look" && v === "chart") note("Charts do not show boon stats (uptime summed over players means nothing), so they were dropped.");
      return;
    }
    case "addopen":
      hw.addCol = hw.addCol === id ? "" : id;
      hw.colQuery = "";
      if (ui.text && ui.text.id === COL_SEARCH) ui.text = null;
      // Open: the search has focus, so typing narrows the list at once.
      if (hw.addCol) return startText(COL_SEARCH);
      return hw.def.render(hw);
    case "colsearch": return startText(COL_SEARCH);
    case "move": {
      const from = Number(b.dataset.from), to = Number(b.dataset.to);
      if (!(from >= 0 && to >= 0) || from === to) return;
      return updateSpec(id, {stats: axidpsHub.moveItem(stats, from, to)});
    }
    case "filters":
      hw.filterOpen = hw.filterOpen === id ? "" : id;
      return hw.def.render(hw);
    case "filter": {
      const fl = spec.who.filters;
      const next = fl.includes(v) ? fl.filter(x => x !== v) : fl.length < FILTER_MAX ? fl.concat(v) : fl;
      return updateSpec(id, {who: {base: spec.who.base, filters: next}});
    }
    case "add": {
      const k = b.closest("[data-k]").dataset.k;
      if (stats.length >= axidpsCustom.MAX_STATS || stats.some(s => s.key === k)) return;
      return updateSpec(id, {stats: stats.concat({key: k, as: "total"})});
    }
    case "addups": {
      const add = axidpsCustom.SQUAD_BOONS.map(b => `boon:${b}:up`).filter(k => !stats.some(s => s.key === k))
        .slice(0, Math.max(0, axidpsCustom.MAX_STATS - stats.length));
      if (!add.length) return;
      const next = updateSpec(id, {stats: stats.concat(add.map(key => ({key, as: "total"})))});
      if (next && add.length < axidpsCustom.SQUAD_BOONS.filter(b => !spec.stats.some(s => s.key === `boon:${b}:up`)).length)
        note(`A window shows up to ${axidpsCustom.MAX_STATS} tracked stats, so not every boon fit.`);
      return;
    }
    // Names: Full, then from 12 letters down to 1; + past the longest name is Full again.
    case "names-": return updateSpec(id, {nameMax: spec.nameMax ? Math.max(1, spec.nameMax - 1) : 12});
    case "names+": return updateSpec(id, {nameMax: !spec.nameMax || spec.nameMax >= 12 ? null : spec.nameMax + 1});
    case "rm":
      if (stats.length < 2 || i < 0) return;
      stats.splice(i, 1);
      return updateSpec(id, {stats});
    case "as":
      if (i < 0) return;
      stats[i].as = nextAs(stats[i].as, spec.look);
      return updateSpec(id, {stats});
    case "sortkey": {
      const key = v === "name" || spec.stats.some(s => s.key === v) ? v : spec.sort.key;
      if (key === spec.sort.key) return;
      return updateSpec(id, {sort: {key, asc: key === "name"}});
    }
    case "sortdir": return updateSpec(id, {sort: {key: spec.sort.key, asc: v === "asc"}});
    // From auto, the steps start at Settings' Rows shown; below 1 is auto again.
    case "limit+": return updateSpec(id, {limit: Math.min(MAX_ROWS, (spec.limit || maxRows()) + 1)});
    case "limit-": {
      const cur = spec.limit || maxRows();
      return updateSpec(id, {limit: spec.limit === 1 || cur <= 1 ? null : cur - 1});
    }
  }
}

const PLUGIN_FILTERS = [["all", "Everything"], ["installed", "Installed"], ["updates", "Has an update"]];
const PLUGIN_BUTTON = {install: "Install", update: "Update", replace: "Replace yours"};
const PLUGIN_TRUST = {verified: "v", approved: "v", unverified: "u", revoked: "r"};
const TRUST_TEXT = {approved: "Permissions approved"};
const SIDELOADED = "Loaded from your plugins folder with your developer pass, because developer mode is on. " +
  "It isn't a store build and nobody else gets it this way.";
const APPROVED = "darkharasho approved what this plugin can do. This version's code hasn't been read.";
const filterOf = f => PLUGIN_FILTERS.some(x => x[0] === f) ? f : "all";
// The store's three views, as the mockup names them.
const STORE_SEGS = [["all", "Discover"], ["installed", "Installed"], ["updates", "Updates"]];
// A listing's one action, as the mockup's pill: GET, UPDATE, REPLACE or OPEN (its page). Your own
// copy loaded with a developer pass is on purpose: OPEN (Replace is on the store page).
// A Marketplace card's download count, under its button; its page's, beside the trust badge.
function cardDownloads(r) {
  const d = axidpsHub.downloads(r);
  return d ? `<span class="sdl" data-tip="${esc(d.long)}">${icon("lucide:download", 11)}${esc(d.n)}</span>` : "";
}
function pageDownloads(r) {
  const d = axidpsHub.downloads(r);
  return d ? `<span class="trust sdl">${icon("lucide:download", 12)}${esc(d.long)}</span>` : "";
}
function storePill(r) {
  if (r.busy) return `<button class="gpill" disabled>…</button>`;
  if (r.store === "install") return `<button class="gpill" data-sact="install">GET</button>`;
  if (r.store === "update") return `<button class="gpill up" data-sact="update">UPDATE</button>`;
  if (r.store === "replace" && !(r.dev && r.installed)) return `<button class="gpill" data-sact="replace" data-tip="replace the copy you added yourself">REPLACE</button>`;
  if (r.installed) return `<button class="gpill" data-page="plugin:${esc(r.id)}">OPEN</button>`;
  return r.reason ? `<span class="val">${esc(r.reason)}</span>` : "";
}
// A store page's pills: the listing's one, then OPEN for one you have when that isn't it (your own
// copy's page is where you turn it on), and REPLACE for your dev copy, whose pill is OPEN.
function storePagePills(r) {
  const one = storePill(r);
  if (r.busy || !r.installed) return one;
  if (r.store === "replace" && r.dev)
    return one + `<button class="gpill" data-sact="replace" data-tip="replace the copy you added yourself">REPLACE</button>`;
  return ["update", "replace"].includes(r.store) ? one + `<button class="gpill" data-page="plugin:${esc(r.id)}">OPEN</button>` : one;
}
// "#rrggbb" darkened toward black by f (0..1), for the store's hero gradient.
function shade(hex, f) {
  const n = parseInt(String(hex).slice(1), 16);
  if (!/^#[0-9a-f]{6}$/i.test(hex)) return "#1b1f28";
  const c = v => Math.round(v * (1 - f)).toString(16).padStart(2, "0");
  return "#" + c(n >> 16) + c((n >> 8) & 255) + c(n & 255);
}
const UNCHECKED = "Not checked yet. Nobody has looked at what this plugin does.";
const NO_CODE_TIP = "No windows and no code: it only adds looks, and it can't see anything in the game.";
// A plugin's buttons, as on its Plugins row: Update/Install, Turn on/off (or why it can't be on),
// Remove, and Reload in developer mode. The Windows tab shows the same ones for a plugin's window.
// The Options tab's plugin pages (pluginHost.hubPages), by window fullId. Each is made once, in the
// hub's .hpages, and never rebuilt: its .hframe holds the plugin's frame (pluginHost mounts it
// there), so switching pages or re-rendering the hub doesn't reload it. Only .ohead and .oset are
// redrawn.
const hubPageEls = new Map();
function hubPageEl(root, fullId) {
  let el = hubPageEls.get(fullId);
  if (el) return el;
  el = document.createElement("div");
  el.className = "opage hpage";
  el.dataset.op = "p:" + fullId;
  el.innerHTML = `<div class="ohead"></div><div class="oset"></div><div class="hframe"></div>`;
  el.style.display = "none";
  root.querySelector(".hpages").appendChild(el);
  hubPageEls.set(fullId, el);
  return el;
}
// Show or hide an Options page. Servo can keep a stale style for a page that was hidden when it
// was added (computed display "block" under an inline "display: none"), and setting the same
// value again changes nothing, so the next plugin's page showed under the current one. When the
// computed display disagrees, clear the value and set it again; that makes Servo restyle it.
let stalePageWarned = false;
function showPage(el, on) {
  const want = on ? "" : "none";
  el.style.display = want;
  if ((getComputedStyle(el).display === "none") === on) {
    if (!stalePageWarned) { stalePageWarned = true; console.warn(`hub page ${el.dataset.op}: stale style, restyled`); }
    el.style.display = on ? "none" : "";
    void el.offsetHeight;
    el.style.display = want;
  }
}
const putHtml = (el, html) => { if (el._html !== html) { el._html = html; el.innerHTML = html; } };
// The Options tab: the left list (axidpsHub.optionNav) and the chosen page. A plugin page's header
// has its title, what it does and asks for, and its on/off switch (the card's Turn on / Turn off);
// under it, while on, the window's declared settings, then the plugin's own page.
function renderOptions(w) {
  const pages = pluginHost.hubPages(pluginHost.list, saved, {hosted: HOSTED});
  // The page shown: the sidebar picked it (w.opt); one that has gone falls back to Appearance.
  const nav = axidpsHub.optionNav(pages, w.opt);
  w.opt = nav.sel;
  const listed = new Set(pages.map(p => p.fullId));
  for (const [id, el] of hubPageEls) {
    if (listed.has(id)) continue;
    if (el.querySelector("iframe")) {
      // Its frame should have gone with the plugin; keep the page rather than orphan it.
      if (!el._warned) { el._warned = true; console.warn(`hub page ${id}: not listed but still framed`); }
      continue;
    }
    el.remove();
    hubPageEls.delete(id);
  }
  for (const pg of pages) {
    const el = hubPageEl(w.body, pg.fullId);
    const st = pg.on ? pluginHost.hubStatusOf(pg.fullId) : null;
    const sw = pg.action ? `<span class="tog${pg.on ? " on" : ""}" data-pact="${pg.action}" ` +
      `data-tip="${pg.on ? "turn it off" : "turn it on"}"><i></i></span>` : `<span class="have off">${esc(pg.reason)}</span>`;
    const pop = pg.popout && !ui.popout
      ? `<button class="quiet pop" data-pop data-tip="see the game change while you set it">Pop out</button>` : "";
    putHtml(el.querySelector(".ohead"), `<div class="otop" data-p="${esc(pg.id)}"><h3>${esc(pg.title)}</h3>${pop}${sw}</div>` +
      (pg.description ? `<p class="odesc">${esc(pg.description)}</p>` : "") +
      (pg.lines.length ? `<p class="olines">${pg.lines.map(l => esc(l)).join(" · ")}</p>` : "") +
      (st ? `<p class="ostat${st.bad ? " bad" : st.dev ? " dev" : ""}"${st.tip ? ` data-tip="${esc(st.tip)}"` : ""}>${esc(st.text)}</p>` : ""));
    const p = pg.on ? pluginHost.list.find(x => x && x.id === pg.id) : null;
    const sec = p ? pluginHost.panelModel(p, saved).filter(x => x.fullId === pg.fullId && x.fields.length) : [];
    putHtml(el.querySelector(".oset"), sec.length ? plugPanel(sec, {winOpts: false}) : "");
  }
  // An installed plugin's page: its own parts around its Options pages (all of them, in their frames).
  // (A page whose plugin is off has no frame, so it isn't shown.)
  const pp = w.plug ? pluginPageHtml(w, w.plug, pages) : {top: "", bot: ""};
  // Its hub pages show on the View tab only; About has the rest.
  const mine = w.plug ? new Set(pages.filter(pg => String(pg.id) === w.plug && pg.on && pp.tab !== "about").map(pg => "p:" + pg.fullId)) : null;
  w.plugView = pp.tab === "view";
  putHtml(w.body.querySelector(".plugtop"), pp.top);
  putHtml(w.body.querySelector(".plugbot"), pp.bot);
  const optpage = w.body.querySelector('section[data-tab="options"] .optpage');
  optpage.classList.toggle("plugmode", !!mine);
  // A plugin's View uses the page's whole width.
  optpage.classList.toggle("plugwide", w.plugView);
  // Several hub pages: each under its title. One: no title, the strip already names the plugin.
  optpage.classList.toggle("plugone", !!(mine && mine.size === 1));
  // The theme editor fills the page's whole width and height: its two panes scroll on their own.
  optpage.parentElement.classList.toggle("tedmode", !mine && nav.sel === "theme");
  w.body.querySelectorAll('section[data-tab="options"] .opage').forEach(el => {
    showPage(el, mine ? mine.has(el.dataset.op) : el.dataset.op === nav.sel);
  });
  // Notifications: each plugin's own switches, a link to its page.
  const packs = pluginHost.packs();
  const rows = (w.storeRows || []).filter(r => r.installed && r.toggle === "disable" && !Object.prototype.hasOwnProperty.call(packs, r.id));
  putHtml(w.body.querySelector(".notif-plugs"), rows.length ? G.group("Per plugin", rows.map(r => {
    const m = (saved.pluginMute || {})[r.id] || {};
    const what = [!m.toast && "Notices", !m.sound && "Sounds"].filter(Boolean).join(", ") || "Off";
    const t = plugTile(r.id, r.icon);
    return G.row(r.title, `<span class="val">${esc(what)}</span>`, {go: true, ind: true, lead: G.mini(t.colour, t.icon),
      attrs: `data-page="plugin:${esc(r.id)}" data-flash="notif:${esc(r.id)}"`});
  })) : "");
}

// Appearance's sample: a small meter drawn with the look as it is now (the theme's colours, see-through
// level, corners, font and text size come in through the page's CSS variables; names and the fight
// state follow their settings here). Not a .win, so tooltips and the wheel leave it alone.
// The bar sits behind the name (Full, Line) or the whole row (Whole row), as in the windows.
// (hub-model themeSampleHtml draws it; the Marketplace's samples are the same meter in a pack's theme.)
function lookSample() {
  return axidpsHub.themeSampleHtml(theme, {names: saved.titles !== false, title: saved.fightAt === "title",
    align: saved.titleAlign, rows: rowStyle(), compact: !!saved.compact, label: "Meter", bar: (c, f) => rowBar(c, f)});
}
// A Marketplace sample's row bars: the theme's own look and Row bars.
const packBar = (c, f, t) => rowBar(c, f, t, t.s.rows);
// The fonts a pack's theme samples can use: its own while it is installed and on (packFonts), else
// none, so a theme naming a pack font draws in IBM Plex Sans (themes.js compile's fallback).
const packFamiliesOf = id => axidpsThemes.packFamilies(id, packFontList);

// An installed plugin's page, around its Options pages (if it has any): {top, bot}.
// top: its header (glyph, name, summary, who made it and how far it is trusted, Update, Pop out,
// the on/off switch), its windows and its windows' settings. bot: its hotkeys, its notices and
// sounds, what it can see, the store link and details, and Remove.
// The icon beside each line of What it can see (plugin-host usesOf's perm).
const PERM_ICON = {fight: "swords", "fight-live": "swords", combat: "swords", squad: "users", combo: "users", position: "crosshair", world: "globe",
  game: "map", wvw: "castle", gw2api: "key-round", logs: "list", files: "download", build: "hammer", enemies: "eye",
  textures: "palette", outline: "scan-face", cursors: "mouse-pointer-2", net: "globe", channels: "radio"};
// A plugin's trust as the mockup shows it after its version: Comes with AxiDPS, Reviewed, or Not reviewed yet.
function trustHtml(r, p) {
  if (p && p.bundled) return `<span class="trust t-in">${icon("lucide:package-check", 12, "accent")}Comes with AxiDPS</span>`;
  // A No code pack: what it brings, in place of whether its code was read (it has none).
  if (r.noCode && r.trust !== "revoked" && r.trustLabel)
    return `<span class="trust t-ok" data-tip="${esc(NO_CODE_TIP)}">${icon("lucide:shield-check", 12, "good")}${esc(r.trustLabel)}</span>`;
  if (r.trust === "verified" || r.trust === "approved")
    return `<span class="trust t-ok" data-tip="${esc(TRUST_TIP[r.trust] || "")}">${icon("lucide:shield-check", 12, "good")}Reviewed</span>`;
  if (r.trust === "revoked") return `<span class="trust t-bad" data-tip="${esc(TRUST_TIP.revoked)}">${icon("lucide:shield-alert", 12, "bad")}Revoked</span>`;
  if (r.trust) return `<span class="trust t-warn" data-tip="${esc(TRUST_TIP.unverified || "")}">${icon("lucide:shield-alert", 12, "#e0af68")}Not reviewed yet</span>`;
  return r.local ? `<span class="trust t-in">Yours</span>` : "";
}
function pluginPageHtml(w, id, pages) {
  const r = (w.storeRows || []).find(x => x.id === id) || plugRow(id);
  const p = pluginHost.list.find(x => x && typeof x === "object" && String(x.id) === id);
  if (!r || !p) return {top: "", bot: ""};
  const on = r.toggle === "disable";
  const box = (title, html, foot) => html ? (title ? `<h4 class="gh"><span>${esc(title)}</span></h4>` : "") +
    `<div class="gl gopt">${html}</div>` + (foot ? `<p class="gfoot">${esc(foot)}</p>` : "") : "";
  const tile = plugTile(id, r.icon, on);
  // One line under the name: its summary, else the store description's first sentence.
  const desc = String(r.description || "").trim();
  const blurb = String(p.summary || "").trim() || (desc.match(/^.*?[.!?](?=\s|$)/) || [desc])[0];
  const who = p.bundled ? "AxiDPS" : r.local ? "Installed from your computer" : r.author;
  const meta = [who ? esc(who) : "", esc(r.have || r.version || "")].filter(Boolean).join(" · ");
  const mineHub = pages.filter(pg => String(pg.id) === id);
  const pop = mineHub.find(pg => pg.popout && pg.on);
  // A plugin with its own hub page gets two tabs: View (just that page, as wide as the hub lets it
  // be) and About (everything else). Its buttons move from the header to the strip with the tabs.
  const tab = on && mineHub.some(pg => pg.on) ? ((w.ptab || {})[id] || "view") : null;
  const acts = r.busy ? `<button disabled>Working…</button>` :
    (r.reload ? `<button data-pact="reload" data-tip="reload its windows">Reload</button>` : "") +
    (PLUGIN_BUTTON[r.store] && r.store !== "update" ? `<button data-sact="${r.store}" class="primary">${esc(PLUGIN_BUTTON[r.store])}</button>` : "") +
    (pop ? `<button data-popid="${esc(pop.fullId)}" data-tip="see the game change while you set it">` +
      `${icon("lucide:picture-in-picture-2", 15, "text")}Pop out</button>` : "") +
    (r.reason ? `<span class="have off">${esc(r.reason)}</span>`
      : r.toggle ? G.tog(on, `data-pact="${r.toggle}" data-tip="${on ? "turn it off" : "turn it on"}"`) : "");
  let top = `<div class="phead plhead" data-p="${esc(id)}">${G.mini(tile.colour, tile.icon, 56)}` +
    `<div class="pht"><h2>${esc(r.title)}</h2>${blurb ? `<div class="plsum">${esc(blurb)}</div>` : ""}` +
    `<div class="pmeta">${r.dev ? DEV_PILL : ""}${meta}${meta ? " · " : ""}${trustHtml(r, p)}</div></div>` +
    (tab ? "" : `<span class="sa">${acts}</span>`) + `</div>`;
  // A new version: its strip, with Update (on both tabs).
  const upd = r.store === "update" && !r.busy ? `<div class="upd" data-p="${esc(id)}">${icon("lucide:arrow-down-circle", 16, "accent")}` +
    `<div class="grow">Version ${esc(r.version)} is ready.<small>${esc(r.note && r.note !== r.reason ? r.note : "Update when you like.")}</small></div>` +
    `<button class="primary" data-sact="update">Update</button></div>` : "";
  top += upd +
    (r.note && r.note !== r.reason && r.store !== "update" ? `<p class="pnote${r.bad ? " bad" : ""}">${esc(r.note)}</p>` : "") +
    (!on && !r.reason ? `<p class="gfoot poff">${esc(blurb ? blurb + " " : "")}Turn it on to use its windows and settings.</p>` : "");
  // Windows and settings go under the plugin's own hub pages (bot), so its content comes first.
  let mid = "";
  if (on) {
    const wins_ = windowItems().filter(i => i.kind === "plugin" && (pluginOf(winById(i.id)) || {}).id === p.id);
    if (wins_.length) mid += G.group("Windows", wins_.map(i => G.row(i.name,
      (i.open ? `<span class="tog on" data-hide="${esc(i.id)}"><i></i></span>` : `<span class="tog" data-show="${esc(i.id)}"><i></i></span>`),
      {go: true, ind: true, lead: G.mini(tile.colour, tile.icon), sub: i.open ? "On screen" : "Hidden", attrs: `data-page="win:${esc(i.id)}"`})));
    // A cursor pack: its files are picked on the Cursors page, beside the player's own.
    const nCur = Array.isArray(p.cursors) ? p.cursors.length : 0;
    if (nCur) mid += G.group("Cursors", [G.row(`Adds ${nCur} cursor${nCur === 1 ? "" : "s"}`, "",
      {go: true, attrs: `data-page="plugin:axidps.cursors"`, sub: "Pick them on the Cursors page."})]);
    const hubIds = new Set(mineHub.map(pg => pg.fullId));
    const sec = pluginHost.panelModel(p, saved).filter(sc => sc.fields.length && !hubIds.has(sc.fullId));
    mid += box("Settings", sec.length ? plugPanel(sec, {winOpts: false}) : "");
  }
  let bot = mid;
  if (on) {
    const hm = axidpsHub.hotkeyRows(pluginHost.bindings(), pluginHost.binding, pluginHost.canHotkeys === true, pluginHost.canOwnKeys === true);
    const g = hm.groups.find(x => x.plugin === p.id);
    if (g) bot += G.group("Hotkeys", g.rows.map(hr => G.row(hr.name, keycapHtml(hr), {anchor: "hk:" + hr.fullId})),
      "Also listed in Hotkeys with every other key.");
    const m = (saved.pluginMute || {})[id] || {};
    const allN = saved.pluginNotices !== false, allS = saved.pluginSounds !== false;
    bot += G.group("Notifications", [
      G.row("Notices", G.tog(allN && !m.toast), {attrs: `data-pmute="toast" data-p="${esc(id)}"`, dis: !allN, anchor: "notif:" + id,
        sub: allN ? "A short note on screen." : "Plugin notices are off in Notifications."}),
      G.row("Sounds", G.tog(allS && !m.sound), {attrs: `data-pmute="sound" data-p="${esc(id)}"`, dis: !allS,
        sub: allS ? "" : "Plugin sounds are off in Notifications."}),
    ]);
  }
  // What it can see: each line with its icon; reviewed (deeper) access in the accent colour.
  const permTile = (u, deep) => `<span class="mini ptl${deep ? " deep" : ""}">${icon("lucide:" + (PERM_ICON[u.perm] || "circle-dot"), 14, deep ? "accent" : "dim")}</span>`;
  // From its manifest (each line knows its permission, for the icon), else the store card's lines.
  const uses = pluginHost.usesOf(p);
  const can = (uses.length ? uses : r.can || []).filter(u => u.perm !== "net").map(u => G.row(u.deep ? `<span class="deep">${esc(u.text)}</span>` : esc(u.text),
    u.deep ? `<span class="trust t-in">Reviewed access</span>` : "", {labelHtml: true, ind: true, lead: permTile(u, u.deep)}));
  const net = (r.network && r.network.length ? r.network : Array.isArray(p.network) ? p.network.filter(h => typeof h === "string") : []).map(h => G.row(h, `<span class="val">Connects to</span>`, {ind: true, lead: permTile({perm: "net"}, false)}));
  bot += G.group("What it can see", can.concat(net).length ? can.concat(net) : [G.row(Array.isArray(p.windows) && p.windows.length ? "Nothing beyond its own window" : "Nothing", "")],
    (uses.length ? uses : r.can || []).some(u => u.deep) ? "Highlighted access loads only because the plugin registry reviewed it." : "");
  const inStore = !p.bundled && !r.local && (w.storeIds || []).includes(id) && r.trust;
  bot += G.group("", [
    inStore ? G.row("View in Marketplace", "", {go: true, attrs: `data-page="store:${esc(id)}"`}) : "",
    G.row("Version", `<span class="val" data-tip="${esc(id)}">${esc(r.have || r.version || "")}</span>`),
  ]);
  if (r.remove) bot += `<div class="wacts" data-p="${esc(id)}"><button class="danger" data-sact="uninstall">` +
    `${icon("lucide:trash-2", 15, "bad")}Remove plugin…</button></div>`;
  else if (p.bundled) bot += `<p class="gfoot pbund">Comes with AxiDPS. Turn it off if you don't use it.</p>`;
  if (!tab) return {top, bot};
  // (The toolbar above already names the plugin.)
  const strip = `<div class="pstrip" data-p="${esc(id)}">` +
    `<span class="seg ptabs">${[["view", "View"], ["about", "About"]].map(([k, l]) =>
      `<button data-ptab="${k}"${k === tab ? ` class="on"` : ""}>${l}</button>`).join("")}</span>` +
    `<span class="grow"></span><span class="sa">${acts}</span></div>`;
  return tab === "view" ? {top: strip + upd, bot: "", tab} : {top: strip + top, bot, tab};
}

function plugActs(r) {
  if (r.busy) return `<button disabled>Working…</button>`;
  const btn = (attr, act, label, cls) => `<button data-${attr}="${act}"${cls ? ` class="${cls}"` : ""}>${esc(label)}</button>`;
  const acts = [];
  if (r.reload) acts.push(`<button data-pact="reload" data-tip="reload its windows">Reload</button>`);
  if (PLUGIN_BUTTON[r.store]) acts.push(btn("sact", r.store, PLUGIN_BUTTON[r.store], "primary"));
  if (r.reason) acts.push(`<span class="have off">${esc(r.reason)}</span>`);
  else if (r.toggle) acts.push(btn("pact", r.toggle, r.toggle === "enable" ? "Turn on" : "Turn off", r.toggle === "enable" && !r.store ? "primary" : "quiet"));
  if (r.remove) acts.push(btn("sact", "uninstall", "Remove", "quiet"));
  return acts.join("");
}
// One installed plugin's row model (as the Plugins tab's), or null.
function plugRow(id) {
  const list = pluginHost.list.filter(p => p && typeof p === "object");
  const installed = list.map(p => ({id: String(p.id), card: pluginHost.cardModel(p, saved), bundled: p.bundled === true}));
  const sm = pluginHost.storeModel(pluginHost.store, "", list, "all");
  return axidpsHub.pluginRows(sm.listed, installed, "all", "", sm.state === "ok").rows.find(r => r.id === String(id)) || null;
}
// A click on a plugin button (data-pact / data-sact) inside an element carrying data-p. True if handled.
function plugActClick(e) {
  const pb = e.target.closest("[data-pact]"), sb = e.target.closest("[data-sact]");
  const b = pb || sb, holder = b && b.closest("[data-p]");
  if (!holder) return false;
  if (b.disabled) return true;
  const id = holder.dataset.p;
  if (pb) {
    if (pb.dataset.pact === "enable") pluginHost.enable(id);
    else if (pb.dataset.pact === "disable") pluginHost.disable(id);
    else if (pb.dataset.pact === "reload") pluginHost.reload(id);
  } else pluginHost.storeAct(id, sb.dataset.sact);
  return true;
}

// ---- store media: thumbnails, screenshots and READMEs, fetched by the host --------------------
//
// The page never touches the network: it asks the host for one item at a time
// ({"store": {"media": <plugin id>, "key": <media key>}}) and the host answers with
// axidps.storeMedia({id, key, data | text | error}). Answers are kept here for the session, by
// plugin and key; a listing's new version drops its plugin's (the keys stay the same names).
// st: "wait" (asked), "ok" (data: a data:image URL, or text: the README) or "bad" (error).
const storeMedia = new Map();
const mediaVer = new Map();
let mediaGen = 0, mediaPaint = 0;
const mediaId = (id, key) => id + "\n" + key;
const MAX_README = 256 * 1024;
function mediaGet(id, key) { return key ? storeMedia.get(mediaId(id, key)) || null : null; }
function mediaAsk(id, key) {
  if (!key) return null;
  const k = mediaId(id, key);
  let m = storeMedia.get(k);
  if (m) return m;
  storeMedia.set(k, m = {st: "wait"});
  if (HOSTED) send({store: {media: id, key}});
  else demoMedia(id, key);
  return m;
}
// Failed items of one plugin are asked again (the plugin page opening).
function mediaRetry(id) {
  for (const [k, m] of storeMedia) if (m.st === "bad" && k.startsWith(id + "\n")) storeMedia.delete(k);
}
function mediaAnswer(r) {
  if (!r || typeof r !== "object" || typeof r.id !== "string" || typeof r.key !== "string") return;
  const m = storeMedia.get(mediaId(r.id, r.key));
  if (!m || m.st !== "wait") return; // only what was asked, once
  if (typeof r.error === "string") Object.assign(m, {st: "bad", error: r.error.slice(0, 200) || "Didn't load"});
  else if (typeof r.data === "string" && axidpsReadme.DATA_IMAGE.test(r.data)) Object.assign(m, {st: "ok", data: r.data});
  else if (typeof r.text === "string") Object.assign(m, {st: "ok", text: r.text.slice(0, MAX_README)});
  else Object.assign(m, {st: "bad", error: "Didn't load"});
  mediaGen++;
  // Answers come in bunches (a page's screenshots): one redraw for them.
  if (!mediaPaint) mediaPaint = setTimeout(() => { mediaPaint = 0; renderAll(); }, 16);
}
// A new store payload: forget the media of listings whose version changed.
function mediaSync(payload) {
  const items = payload && Array.isArray(payload.plugins) ? payload.plugins : [];
  for (const x of items) {
    if (!x || typeof x.id !== "string") continue;
    const v = String(x.version || "");
    if (mediaVer.has(x.id) && mediaVer.get(x.id) !== v) {
      for (const k of [...storeMedia.keys()]) if (k.startsWith(x.id + "\n")) storeMedia.delete(k);
      mediaGen++;
    }
    mediaVer.set(x.id, v);
  }
}
// The browser demo's host: pluginHost.sampleMedia, with images painted here, a little late.
function demoMedia(id, key) {
  setTimeout(() => {
    const r = pluginHost.sampleMedia(id, key);
    if (!r) { mediaAnswer({id, key, error: "Not in this listing"}); return; }
    if (!r.draw) { mediaAnswer(r); return; }
    const {w, h, hue, label} = r.draw, cv = document.createElement("canvas");
    cv.width = w; cv.height = h;
    const g = cv.getContext("2d"), gr = g.createLinearGradient(0, 0, w, h);
    if (r.draw.cursor) {
      // A cursor: a pointer arrow with a dark outline, on nothing.
      g.beginPath();
      [[14, 8], [14, 52], [26, 41], [34, 58], [41, 55], [33, 38], [49, 38]].forEach(([x, y], i) => i ? g.lineTo(x, y) : g.moveTo(x, y));
      g.closePath();
      g.fillStyle = `hsl(${hue} 70% 62%)`; g.fill();
      g.lineWidth = 3; g.strokeStyle = "#0b0d11"; g.stroke();
      mediaAnswer({id, key, data: cv.toDataURL("image/png")});
      return;
    }
    gr.addColorStop(0, `hsl(${hue} 45% 30%)`); gr.addColorStop(1, `hsl(${hue + 30} 50% 14%)`);
    g.fillStyle = gr; g.fillRect(0, 0, w, h);
    g.fillStyle = `hsla(${hue} 60% 75% / .18)`;
    for (let i = 0; i < 5; i++) g.fillRect(w * .06, h * (.18 + i * .14), w * (.5 - i * .06), h * .07);
    g.fillRect(w * .62, h * .18, w * .32, h * .62);
    if (label) {
      g.fillStyle = "rgba(255,255,255,.85)"; g.font = `600 ${Math.round(h / 12)}px sans-serif`;
      g.fillText(label, w * .06, h * .9);
    }
    mediaAnswer({id, key, data: cv.toDataURL("image/png")});
  }, 250 + Math.random() * 600);
}

// A row's 16:9 thumbnail: the listing's image once the host has sent it, else the plugin's glyph on a
// tinted tile, so rows line up. A thumbnail not asked for yet carries data-thumb (askThumbs).
function plugThumb(r) {
  const cls = "sthumb";
  const m = mediaGet(r.id, r.thumbnail);
  if (m && m.st === "ok" && m.data) return `<span class="${cls} img"><img src="${esc(m.data)}" alt=""></span>`;
  const ask = r.thumbnail && !m ? ` data-thumb="${esc(r.thumbnail)}"` : "";
  return `<span class="${cls}${m && m.st === "wait" ? " wait" : ""}"${ask}>${icon(r.icon || "plug", 26, "accent")}</span>`;
}
// Ask for the thumbnails of the rows in view (and a little past it), while the list shows.
function askThumbs(w) {
  if (w.tab !== "plugins" || w.storeOpen) return;
  const main = w.body.querySelector(".pmain");
  if (!main || !main.offsetParent) return;
  const mb = main.getBoundingClientRect();
  for (const el of main.querySelectorAll("[data-thumb]")) {
    const b = el.getBoundingClientRect(), row = el.closest("[data-s]");
    if (!row || b.bottom < mb.top - 200 || b.top > mb.bottom + 200) continue;
    const key = el.dataset.thumb;
    el.removeAttribute("data-thumb");
    mediaAsk(row.dataset.s, key);
  }
}
// A row's pills: trust (its tip says what it means), installed or update, and the listing's tags.
const TRUST_PILL = {verified: "Verified", approved: "Permissions approved", unverified: "Unverified", revoked: "Revoked"};
const TRUST_TIP = {verified: "Approved for this exact version and its files. Someone read this version's code.",
  approved: APPROVED, unverified: UNCHECKED, revoked: "Revoked: it doesn't load. The plugin says why."};
// A sideloaded plugin (loaded with a developer pass, developer mode only) leads with a loud pill.
const DEV_PILL = `<span class="pill dev" data-tip="${esc(SIDELOADED)}">Sideloaded · developer pass</span>`;
function plugPills(r) {
  const out = r.dev ? [DEV_PILL] : [];
  if (r.trust) out.push(`<span class="pill t${PLUGIN_TRUST[r.trust] || "u"}" data-tip="${esc(TRUST_TIP[r.trust] || "")}">` +
    `${esc(TRUST_PILL[r.trust] || r.trust)}</span>`);
  if (r.store === "update") out.push(`<span class="pill up">Update${r.version ? " " + esc(r.version) : ""}</span>`);
  else if (r.installed) out.push(`<span class="pill have">Installed</span>`);
  if (r.hidden) out.push(`<span class="pill tag" data-tip="Only the store's testers see this plugin">Testers</span>`);
  if (r.preview) out.push(`<span class="pill tag" data-tip="A preview version: only the store's testers are offered it">Preview</span>`);
  for (const t of r.tags || []) out.push(`<span class="pill tag">${esc(t)}</span>`);
  return out.join("");
}
// A row's version: "have → new" while an update waits, else the version.
const plugVer = r => r.store === "update" && r.have && r.have !== r.version
  ? `${esc(r.have)} → <b>${esc(r.version)}</b>` : esc(r.version || "");
// A row keeps only its main action: Install, Update or Replace yours, else Turn on for an installed
// plugin that is off (or why it can't be on). Turn off, Remove and Reload are on its page.
function plugRowAct(r) {
  if (r.busy) return `<button disabled>Working…</button>`;
  if (PLUGIN_BUTTON[r.store]) return `<button data-sact="${r.store}" class="primary">${esc(PLUGIN_BUTTON[r.store])}</button>`;
  if (r.installed) return `<button data-page="plugin:${esc(r.id)}" data-tip="${isPack(r.id) ? "where you pick it" : "its page: on or off, settings, Remove"}">Open</button>`;
  return "";
}
// A pack (plugin-host packOf): no page or switch of its own; Open goes where it's used.
const isPack = id => Object.prototype.hasOwnProperty.call(pluginHost.packs(), id);
// The store page's buttons: Install, Update or Replace yours, and Open for one you have (its page
// has the rest: on or off, its settings, Remove).
function storeActs(r) {
  if (r.busy) return `<button disabled>Working…</button>`;
  return (PLUGIN_BUTTON[r.store] ? `<button data-sact="${r.store}" class="primary">${esc(PLUGIN_BUTTON[r.store])}</button>` : "") +
    (r.installed ? `<button data-page="plugin:${esc(r.id)}">Open</button>` : "");
}
// The tag chips under the filters: one per tag on a listed plugin, with its count; a click picks
// it (on top of the filter above) or, on the picked one, clears it.
function plugTagsHtml(tags, picked) {
  if (!tags.length) return "";
  return `<div class="pfh">Tags</div><div class="ptags">` + tags.map(({tag, n}) =>
    `<span class="ptag${picked === tag ? " on" : ""}" data-stag="${esc(tag)}">${esc(tag)} <i>${n}</i></span>`).join("") + `</div>`;
}

// The Marketplace's sections (saved.storeSection), and what each one lists, for its messages.
const MARKET_SECTIONS = [["plugins", "Plugins"], ["cursors", "Cursors"], ["themes", "Themes"]];
const MARKET_WHAT = {plugins: "plugins", cursors: "cursor packs", themes: "theme packs"};
// A cursor pack's cursors (at most `n`): each thumbnail once the host has sent it. Asked for as
// they show (a pack has at most 6).
function cursorsHtml(r, n, big) {
  const keys = (r.media && r.media.cursors || []).slice(0, n);
  if (!keys.length) return `<div class="mkcurs${big ? " big" : ""} none">${icon("lucide:mouse-pointer", big ? 28 : 22, "faint")}</div>`;
  return `<div class="mkcurs${big ? " big" : ""}">` + keys.map(k => {
    const m = mediaAsk(r.id, k);
    if (m.st === "ok" && m.data) return `<span class="ct"><img src="${esc(m.data)}" alt=""></span>`;
    if (m.st === "bad") return `<span class="ct bad" data-tip="${esc(m.error)}">${icon("alert", 14, "bad")}</span>`;
    return `<span class="ct wait"></span>`;
  }).join("") + `</div>`;
}

// The Plugins tab: one list of everything, from the store and from this computer. A filter column on
// the left (with counts), the search box and Refresh above the rows, and one row per plugin with a
// trust bar at its left edge. Returns the number of updates over everything, for the tab's pill.
function renderPlugins(w) {
  const t = ui.text && ui.text.id === STORE_SEARCH ? ui.text : null;
  const query = t ? t.value : (w.storeQuery || "");
  const list = pluginHost.list.filter(p => p && typeof p === "object");
  // The Marketplace's section (saved.storeSection): Plugins, Cursors or Themes.
  const sec = MARKET_SECTIONS.some(x => x[0] === saved.storeSection) ? saved.storeSection : "plugins";
  const sm = pluginHost.storeModel(pluginHost.store, query, list, "all", sec);
  const installed = list.map(p => ({id: String(p.id), card: pluginHost.cardModel(p, saved), bundled: p.bundled === true}));
  const ready = sm.state === "ok";
  // The pill counts and the tag chips are over everything: no search, no filter, every section.
  const every = axidpsHub.pluginRows(pluginHost.storeModel(pluginHost.store, "", list, "all").listed,
    installed, "all", "", ready);
  // A picked tag no listed plugin carries any more is dropped.
  const tk = String(w.storeTag || "").toLowerCase();
  if (tk && !every.tags.some(x => x.tag.toLowerCase() === tk)) w.storeTag = "";
  const pmAll = axidpsHub.pluginRows(sm.listed, installed, w.storeFilter, query, ready, w.storeTag);
  // This section's rows (a plugin only on this computer is in Plugins).
  const pm = Object.assign({}, pmAll, {rows: axidpsHub.sortRows(pmAll.rows.filter(r => (r.sections || ["plugins"]).includes(sec)), saved.storeSort)});
  // The sidebar's badge: updates over everything. The Updates button: this section's, as its list.
  const nUpdates = every.counts.updates;
  const secUpdates = every.rows.filter(r => (r.sections || ["plugins"]).includes(sec) && r.store === "update").length;
  w.devCount = every.counts.dev;
  // The sidebar lists the installed ones; page titles and fallbacks look them up.
  w.storeRows = every.rows;
  w.storeIds = every.rows.map(r => r.id);
  // The plugin page, while one is open and still listed.
  const open = w.storeOpen ? every.rows.find(r => r.id === w.storeOpen) || null : null;
  if (w.storeOpen && !open) w.storeOpen = null;
  w.body.querySelector('section[data-tab="plugins"]').classList.toggle("page", !!open);
  // With no rows, say why for this filter and search (storeModel's own words).
  const what = MARKET_WHAT[sec];
  // (storeModel's own words are about plugins: Cursors and Themes say theirs, unless the store can't be reached.)
  const sm2 = pm.rows.length ? null : pluginHost.storeModel(pluginHost.store, query, list, filterOf(w.storeFilter), sec);
  const empty = !sm2 ? "" : (sec === "plugins" || sm2.state !== "ok" ? sm2.message : "")
    || (query.trim() ? `No ${what} match “${query.trim()}”.`
      : pm.tag ? `No ${what} tagged “${pm.tag}” here.`
      : filterOf(w.storeFilter) === "installed" ? (sec === "plugins" ? "Nothing installed yet." : `No ${what} installed yet.`)
      : filterOf(w.storeFilter) === "updates" ? "Everything is up to date." : `No ${what} here yet.`);
  const filter = filterOf(w.storeFilter);
  w.body.querySelector("[data-storeauto] .tog").classList.toggle("on", saved.storeAutoUpdate !== false);
  w.body.querySelector("[data-plugnotices] .tog").classList.toggle("on", saved.pluginNotices !== false);
  w.body.querySelector("[data-plugsounds] .tog").classList.toggle("on", saved.pluginSounds !== false);
  w.body.querySelector(".plugvol").style.display = saved.pluginSounds === false ? "none" : "";

  const key = JSON.stringify([pm, every.tags, filter, empty, sm.message, sm.state, sm.tester, t, nUpdates, mediaGen, open, w.storeShot,
    sec, secUpdates, packFontGen, saved.storeSort, w.popOpen, heroKind]);
  if (w.storeKey === key) { askThumbs(w); return nUpdates; }
  w.storeKey = key;
  // The search box, Discover / Installed / Updates and Refresh, as the mockup's.
  const field = t ? `<span class="field focus search" data-search>${esc(t.value.slice(0, t.caret))}<i class="caret"></i>` +
      `${esc(t.value.slice(t.caret))}</span>`
    : `<span class="field search${query ? "" : " empty"}" data-search>${esc(query || "Search " + MARKET_SECTIONS.find(x => x[0] === sec)[1].toLowerCase())}</span>`;
  // Plugins | Cursors | Themes over the search.
  putHtml(w.body.querySelector(".mksecs"), G.seg(MARKET_SECTIONS, sec, "data-ssecs"));
  putHtml(w.body.querySelector(".ssearch"), `<div class="sbox" data-search>${icon("lucide:search", 14, "faint")}${field}</div>` +
    `<div class="seg">${STORE_SEGS.map(([f, label]) => `<button data-sfilter="${f}"${filter === f ? ' class="on"' : ""}>` +
      `${label}${f === "updates" && secUpdates ? ` (${secUpdates})` : ""}</button>`).join("")}</div>` +
    `<div class="seg pop" data-storesort data-anchor="store-sort"><span class="sortlab">Sort</span>` +
    `${G.pop(w, "storesort", [["popular", "Popular"], ["newest", "Newest"]], saved.storeSort)}</div>` +
    `<button class="nb" data-sact="refresh" data-tip="check the store for new plugins and versions">${icon("lucide:refresh-cw", 15, "dim")}</button>`);
  const msg = w.body.querySelector(".store-msg");
  // Can't reach the store at all: Discover says so itself, with Try again and what's installed.
  const unreachable = filter === "all" && !query && pluginHost.store && !ready && !sm.cards.length && sm.state !== "loading";
  const text = unreachable ? "" : !pm.rows.length && filter !== "updates" ? empty : sm.state !== "ok" && sm.cards.length ? sm.message
    : sm.tester ? "Tester: you see hidden plugins and previews." : "";
  msg.textContent = text;
  msg.style.display = text ? "" : "none";
  const bundled = id => pluginHost.list.some(x => x && typeof x === "object" && String(x.id) === id && x.bundled === true);
  const tileOf = r => plugTile(r.id, r.icon, r.installed ? r.toggle === "disable" : true);
  let html = "";
  if (unreachable) {
    const mine = every.rows.filter(r => r.installed && !bundled(r.id));
    html += `<div class="empty">${icon("lucide:globe", 34, "faint")}<div>${esc(sm.message || empty)}</div>` +
      `<button data-sact="refresh">Try again</button></div>` +
      (mine.length ? G.group("Installed", mine.map(r => { const tl = tileOf(r), on = r.toggle === "disable";
        return G.row(`<b>${esc(r.title)}</b>`, "", {labelHtml: true, ind: true, go: true, lead: G.mini(tl.colour, tl.icon),
          sub: [r.have || r.version, isPack(r.id) ? "" : on ? "On" : "Off"].filter(Boolean).join(" · "), attrs: `data-p="${esc(r.id)}"`}); })) : "");
  } else if (filter === "all" && sec === "themes") {
    // Theme packs: a card each, its first theme drawn as a small meter in its own look.
    const rows = pm.rows.filter(r => !bundled(r.id));
    html += rows.length ? `<h4 class="gh"><span>${query.trim() ? "Results" : "Theme packs"}</span></h4><div class="mkgrid">` +
      rows.map(r => axidpsHub.marketThemeCard(r, {bar: packBar, action: storePill(r) + cardDownloads(r), fontFamilies: packFamiliesOf(r.id)})).join("") +
      `</div>` : "";
  } else if (filter === "all" && sec === "cursors") {
    // Cursor packs: a card each with its cursors.
    const rows = pm.rows.filter(r => !bundled(r.id));
    html += rows.length ? `<h4 class="gh"><span>${query.trim() ? "Results" : "Cursor packs"}</span></h4><div class="mkgrid">` +
      rows.map(r => { const n = r.contents ? r.contents.cursors : r.media.cursors.length;
        return `<div class="mkcard cur" data-s="${esc(r.id)}" data-p="${esc(r.id)}">${cursorsHtml(r, 6)}` +
          `<div class="mkinfo"><div class="lab"><b>${esc(r.title)}</b><small>${r.author ? esc(r.author) + " · " : ""}` +
          `${n} cursor${n === 1 ? "" : "s"}${!r.noCode && r.trustLabel ? ` · <span class="mktrust">${esc(r.trustLabel)}</span>` : ""}` +
          `</small></div><div class="ctl">${storePill(r)}${cardDownloads(r)}</div></div></div>`; }).join("") +
      `</div>` : "";
  } else if (filter === "all") {
    const rows = pm.rows.filter(r => !bundled(r.id));
    // The hero alternates between the newest and the most popular plugin you don't have (heroKind);
    // when there is none of that kind, the other kind's. Not while searching or with a tag picked.
    const other = heroKind === "newest" ? "popular" : "newest";
    const searching = query.trim() || pm.tag;
    let shown = heroKind, h = searching ? null : axidpsHub.heroPick(rows, heroKind);
    if (!h && !searching) { h = axidpsHub.heroPick(rows, other); shown = other; }
    if (h) {
      const c = tileOf(h).colour;
      html += `<div class="shero" data-s="${esc(h.id)}" data-p="${esc(h.id)}" ` +
        `style="background:linear-gradient(120deg, ${c} 0%, ${shade(c, 0.45)} 70%, ${shade(c, 0.72)} 100%)">` +
        `<span class="mini" style="width:72px;height:72px;border-radius:18px;background:rgba(0,0,0,.25)">` +
        `${icon("lucide:" + tileOf(h).icon, 36, "#ffffff", 1.9)}</span><div class="grow"><div class="eyebrow">${shown === "newest" ? "Newest" : "Popular"} plugin</div>` +
        `<h3>${esc(h.title)}</h3>${h.description ? `<p>${esc(h.description)}</p>` : ""}${storePill(h)}</div></div>`;
    }
    html += rows.length ? `<h4 class="gh"><span>${query.trim() ? "Results" : "All plugins"}</span></h4><div class="sgrid">` +
      rows.map(r => { const tl = tileOf(r); return `<div class="scard" data-s="${esc(r.id)}" data-p="${esc(r.id)}">${G.mini(tl.colour, tl.icon, 46)}` +
        `<div class="lab"><b>${esc(r.title)}</b>${r.description ? `<p>${esc(r.description)}</p>` : ""}</div><div class="ctl">${storePill(r)}${cardDownloads(r)}</div></div>`; }).join("") +
      `</div>` : "";
  } else if (filter === "installed") {
    html += pm.rows.length ? G.group("", pm.rows.map(r => { const tl = tileOf(r), on = r.toggle === "disable";
      return G.row(`<b>${esc(r.title)}</b>`, storePill(r), {labelHtml: true, ind: true, lead: G.mini(tl.colour, tl.icon),
        sub: [axidpsHub.pluginSummary(r.summary, r.description), r.have || r.version, isPack(r.id) ? "" : on ? "On" : "Off"].filter(Boolean).join(" · "),
        attrs: `data-p="${esc(r.id)}"`}); })) : "";
  } else {
    html += pm.rows.length
      ? G.group("", pm.rows.map(r => { const tl = tileOf(r);
        return G.row(`<b>${esc(r.title)}</b>`, storePill(r), {labelHtml: true, ind: true, lead: G.mini(tl.colour, tl.icon),
          sub: r.have && r.have !== r.version ? `${r.have} → ${r.version}` : r.version, attrs: `data-p="${esc(r.id)}"`}); })) +
        `<div class="wacts"><button class="primary" data-supdall>Update all</button></div>`
      : `<div class="empty">${icon("lucide:check-circle-2", 34, "faint")}<div>Everything is up to date.</div></div>`;
    html += `<p class="gfoot">Updates that ask for nothing new install by themselves. Change that in ` +
      `<a data-page="updates">Software update</a>.</p>`;
  }
  putHtml(w.body.querySelector(".srows"), html);
  paintIcons(w.body.querySelector(".srows"));
  renderPluginPage(w, open);
  askThumbs(w);
  return nUpdates;
}

// ---- the plugin page: a row clicked takes over the list's pane (the filter column stays) --------
//
// Back (or Esc, or a filter) returns to the list where it was scrolled to. The page has the header
// (glyph, name, author, trust, version, buttons), the screenshots (a big one and a strip to pick
// from), the README, and a sidebar: trust, what it can do (deeper permissions in the accent
// colour), the hosts it talks to and the details. Its media is asked for when it opens.
// The page is a hub page of its own (store:<id>, or the plugin's sidebar page while it has no
// Options page); hubShow opens and closes it as the player goes there and back.
function openPluginPage(w, id) {
  const main = w.body.querySelector(".pmain");
  w.storeScroll = main ? main.scrollTop : 0;
  hubGo(w, w.nav.page === "plugin:" + id ? w.nav.page : "store:" + id);
  const c = w.body.querySelector(".pcontent");
  if (c) c.scrollTop = 0;
  scrollBars(w.body);
}
function closePluginPage(w) {
  if (!w.storeOpen) return;
  hubGo(w, "store");
  const main = w.body.querySelector(".pmain");
  if (main) main.scrollTop = w.storeScroll || 0;
  scrollBars(w.body);
  askThumbs(w);
}
function shotHtml(r, key, cls) {
  const m = mediaAsk(r.id, key);
  if (m.st === "ok" && m.data) return `<span class="${cls} img"><img src="${esc(m.data)}" alt=""></span>`;
  if (m.st === "bad") return `<span class="${cls} bad"${cls === "gt" ? ` data-tip="${esc(m.error)}"` : ""}>` +
    `${cls === "gt" ? icon("alert", 16, "bad") : `<em>Couldn't load this screenshot: ${esc(m.error)}</em>`}</span>`;
  return `<span class="${cls} wait">${cls === "gt" ? icon(r.icon || "plug", 18, "accent") : "<em>Loading the screenshot…</em>"}</span>`;
}
// The store page's screenshots, `w.storeShot` the one shown big.
function galleryHtml(w, r) {
  const keys = r.media.screenshots, n = keys.length;
  if (!n) return "";
  const at = shotIndex(w, n);
  const arrows = n > 1 ? `<button class="sarrow prev" data-shotstep="-1" data-tip="previous screenshot">${icon("lucide:chevron-left", 20, "text")}</button>` +
    `<button class="sarrow next" data-shotstep="1" data-tip="next screenshot">${icon("lucide:chevron-right", 20, "text")}</button>` : "";
  const strip = n > 1 ? `<div class="sstrip">${keys.map((k, i) =>
    `<span data-shot="${i}"${i === at ? ' class="on"' : ""}>${shotHtml(r, k, "gt")}</span>`).join("")}</div>` : "";
  keys.forEach(k => mediaAsk(r.id, k));
  return `<div class="sgallery"><div class="sbig" data-shotview data-tip="see it bigger">${shotHtml(r, keys[at], "shot")}${arrows}</div>${strip}</div>`;
}
// The full-size viewer: open while `w.shotView` and a store page with screenshots is showing.
function renderShotView(w) {
  const v = w.body.querySelector(".shotview");
  const r = w.storeOpen && (w.storeRows || []).find(x => x.id === w.storeOpen);
  const keys = r ? r.media.screenshots : [];
  if (!keys.length || !/^(store|plugin):/.test(w.nav.page || "")) w.shotView = false;
  v.classList.toggle("on", !!w.shotView);
  if (!w.shotView) { v._key = ""; return; }
  const at = shotIndex(w, keys.length);
  const m = mediaAsk(r.id, keys[at]);
  const key = JSON.stringify([r.id, keys[at], m.st, keys.length, at]);
  if (v._key === key) return;
  v._key = key;
  putHtml(v.querySelector(".svimg"), m.st === "ok" && m.data ? `<img src="${esc(m.data)}" alt="">`
    : `<em>${m.st === "bad" ? "Couldn't load this screenshot: " + esc(m.error) : "Loading the screenshot…"}</em>`);
  for (const b of v.querySelectorAll(".sarrow")) b.style.display = keys.length > 1 ? "" : "none";
  v.querySelector(".svn").textContent = `${at + 1} of ${keys.length}`;
}
// `w.storeShot` kept inside 0..n-1.
function shotIndex(w, n) { return Math.min(Math.max(0, w.storeShot || 0), Math.max(0, n - 1)); }
// Step `d` screenshots on from the one shown, wrapping round at either end.
function stepShot(w, d) {
  const r = (w.storeRows || []).find(x => x.id === w.storeOpen);
  const n = r ? r.media.screenshots.length : 0;
  if (n) w.storeShot = (shotIndex(w, n) + d + n) % n;
  renderAll();
}
function readmeHtml(r) {
  const key = r.media.readme;
  if (!key) return r.description ? `<p>${esc(r.description)}</p><p class="rnote">This plugin has no README.</p>`
    : `<p class="rnote">This plugin has no README.</p>`;
  const m = mediaAsk(r.id, key);
  if (m.st === "wait") return `<p class="rnote">Loading the README…</p>`;
  if (m.st === "bad") return `<p class="rnote bad">Couldn't load the README: ${esc(m.error)}</p>`;
  return axidpsReadme.render(m.text || "", {image: src => {
    const k = Object.prototype.hasOwnProperty.call(r.media.readmeImages, src) ? r.media.readmeImages[src] : null;
    if (!k) return null;
    const im = mediaAsk(r.id, k);
    return im.st === "ok" ? im.data : null;
  }});
}
function renderPluginPage(w, r) {
  const el = w.body.querySelector(".ppage");
  if (!r) return;
  const p = pluginHost.list.find(x => x && typeof x === "object" && String(x.id) === r.id) || null;
  const tl = plugTile(r.id, r.icon);
  const who = r.local ? "Installed from your computer" : r.author;
  const head = `<div class="hero-row">${G.mini(tl.colour, tl.icon, 72)}<div class="grow"><h2 class="hbig">${esc(r.title)}</h2>` +
    `<div class="meta">${[who, ...(r.tags || [])].filter(Boolean).map(esc).join(" · ")}</div>` +
    `<div class="sacts" data-p="${esc(r.id)}">${storePagePills(r)}${r.dev ? DEV_PILL : ""}${trustHtml(r, p)}${pageDownloads(r)}</div></div></div>` +
    (r.note && r.note !== r.reason ? `<p class="pnote${r.bad ? " bad" : ""}">${esc(r.note)}</p>` : "");
  // The screenshots: one big (press it for the viewer), arrows to step through them, and a row of
  // small ones to pick from. Every screenshot is asked for as the page opens.
  const shots = galleryHtml(w, r);
  const desc = r.description ? `<p class="sdesc">${esc(r.description)}</p>` : "";
  const pack = r.noCode || !(r.sections || ["plugins"]).includes("plugins");
  const readme = r.media.readme ? G.disc(w, "readme:" + r.id, pack ? "About this pack" : "About this plugin", `<div class="readme">${readmeHtml(r)}</div>`) : "";
  // A theme pack's themes, each a meter in that theme (its fonts once the pack is installed and on).
  const fams = packFamiliesOf(r.id), on = !!p && r.toggle === "disable";
  const themes = (r.themes || []).map(f => axidpsThemes.compile(f, fams)).filter(Boolean);
  const fontNote = r.contents && r.contents.fonts > 0 && !Object.keys(fams).length
    ? "The pack's own fonts show once it's installed and on." : "";
  const themesHtml = themes.length ? `<h4 class="gh"><span>Themes</span></h4><div class="mkthemes">` +
    themes.map(t => `<div class="mkth">${axidpsHub.scopedSample(t, {big: true, bar: (c, f) => packBar(c, f, t)})}` +
      `<span>${esc(t.label)}</span></div>`).join("") + `</div>` +
    (on ? `<p class="gfoot">Pick one in <a data-page="appearance">Appearance</a>.${fontNote ? " " + esc(fontNote) : ""}</p>`
      : fontNote ? `<p class="gfoot">${esc(fontNote)}</p>` : "") : "";
  // A cursor pack's cursors, bigger.
  const cursHtml = (r.sections || []).includes("cursors") ? `<h4 class="gh"><span>Cursors</span></h4>${cursorsHtml(r, 6, true)}` +
    (on ? `<p class="gfoot">Pick them on the <a data-page="plugin:axidps.cursors">Cursors</a> page.</p>` : "") : "";
  // What it can see: basic access, the access the registry reviewed, and the servers it connects to.
  const line = u => `<div>${icon("lucide:" + (PERM_ICON[u.perm] || "circle-dot"), 13, "dim")}<span>${esc(u.text)}</span></div>`;
  const uses = (r.can || []).filter(u => u.perm !== "net");
  const list = (arr, none) => arr.length ? arr.join("") : `<div class="none">${none}</div>`;
  // A No code pack sees nothing: one plain line instead of the three boxes.
  const access = r.noCode ? G.group("What it can see", [G.row("Nothing", "", {sub: NO_CODE_TIP})]) :
    `<h4 class="gh"><span>What it can see</span></h4><div class="access">` +
    `<div class="acard"><h5>${icon("lucide:eye", 14, "text")}Basic</h5>${list(uses.filter(u => !u.deep).map(line), "Nothing")}</div>` +
    `<div class="acard"><h5 class="deep">${icon("lucide:shield-check", 14, "accent")}Reviewed access</h5>${list(uses.filter(u => u.deep).map(line), "None asked for")}</div>` +
    `<div class="acard"><h5>${icon("lucide:globe", 14, "text")}Connects to</h5>${list((r.network || []).map(h =>
      `<div>${icon("lucide:globe", 13, "dim")}<span>${esc(h)}</span></div>`), "No servers")}</div></div>` +
    `<p class="gfoot">Installing is your OK for exactly this. A newer version that asks for more waits for you.</p>`;
  const info = G.group("Information", [
    G.row("Version", `<span class="val">${esc(r.store === "update" && r.have ? `${r.have} → ${r.version}` : r.version || r.have || "")}` +
      `${r.preview ? " · Preview" : ""}</span>`),
    r.author ? G.row("Author", `<span class="val">${esc(r.author)}</span>`) : "",
    G.row("Trust", trustHtml(r, p) || `<span class="val">—</span>`, {tip: r.trust ? TRUST_TIP[r.trust] || "" : ""}),
    r.repo ? G.row("Repository", `<span class="val">${esc(r.repo)}</span>`, {tip: "github.com/" + r.repo}) : "",
  ]);
  const pkey = JSON.stringify([r, mediaGen, !!w.disc["readme:" + r.id], w.storeShot || 0, packFontGen, on]);
  if (w.pageKey === pkey) return;
  w.pageKey = pkey;
  if (!el.querySelector(".pcontent")) el.innerHTML = `<div class="pcontent opane"><div class="spage"></div></div>`;
  putHtml(el.querySelector(".pcontent .spage"), head + shots + desc + themesHtml + cursHtml + readme + access + info);
  paintIcons(el);
}

// ---- the hub's scroll bars, drawn here: the overlay's engine (Servo) paints none --------------
//
// Each scrolling area gets a bar beside it (in its parent, so a list inside a scrolling pane scrolls
// and clips with it): a 12px track, shown whenever the content is taller than the area, and a thumb
// of at least 40px (axidpsHub.scrollThumb). Drag the thumb to scroll; press the track to move a
// page. The wheel scrolls the area as before; the bar follows its scroll events.
const SCROLLERS = ".cw .plist, .pfilters, .pmain, .pcontent, .pside, .opane, .ted .tedscroll";
const SB_W = 12;
function placeBar(sc) {
  const bar = sc._sb;
  if (!bar) return;
  // The bar is 3px inside the area's edges; the thumb runs inside its 1px border.
  const h = Math.max(0, sc.clientHeight - 6);
  const t = sc.offsetParent && axidpsHub.scrollThumb({view: sc.clientHeight, content: sc.scrollHeight, top: sc.scrollTop,
    track: Math.max(0, h - 2)});
  const key = t ? [sc.offsetLeft + sc.offsetWidth - SB_W - 3, sc.offsetTop + 3, h, t.size, t.pos].join() : "";
  if (bar._key === key) return;
  bar._key = key;
  bar.style.display = t ? "" : "none";
  if (!t) return;
  const [x, y] = key.split(",").map(Number);
  bar.style.left = x + "px"; bar.style.top = y + "px"; bar.style.height = h + "px";
  const th = bar.firstChild;
  th.style.top = t.pos + "px"; th.style.height = t.size + "px";
}
function scrollBars(root) {
  for (const sc of root.querySelectorAll(SCROLLERS)) {
    const parent = sc.parentNode;
    if (!sc._sb || sc._sb.parentNode !== parent) {
      const bar = document.createElement("div");
      bar.className = "sb";
      bar.innerHTML = "<i></i>";
      bar._sc = sc;
      sc._sb = bar;
      sc.classList.add("sbs");
      parent.classList.add("sbp");
      parent.appendChild(bar);
    }
    placeBar(sc);
  }
}
function scrollBarEvents(root) {
  root.addEventListener("scroll", e => { if (e.target && e.target._sb) placeBar(e.target); }, true);
  // The engine scrolls after the wheel event; catch up in case its scroll event comes late.
  root.addEventListener("wheel", () => setTimeout(() => scrollBars(root), 30), {passive: true});
  root.addEventListener("pointerdown", e => {
    const bar = e.target.closest && e.target.closest(".sb");
    if (!bar || e.button || !bar._sc) return;
    e.preventDefault();
    const sc = bar._sc, H = axidpsHub;
    const dims = () => ({view: sc.clientHeight, content: sc.scrollHeight, track: bar.clientHeight});
    const t = H.scrollThumb(Object.assign(dims(), {top: sc.scrollTop}));
    if (!t) return;
    const top0 = bar.getBoundingClientRect().top + bar.clientTop, at = e.clientY - top0;
    if (e.target !== bar.firstChild) {
      sc.scrollTop = H.pageScroll(Object.assign(dims(), {top: sc.scrollTop, at, thumb: t}));
      placeBar(sc);
      return;
    }
    const grab = at - t.pos;
    bar.classList.add("drag");
    const move = ev => {
      sc.scrollTop = H.scrollForThumb(Object.assign(dims(), {size: t.size, pos: ev.clientY - top0 - grab}));
      placeBar(sc);
    };
    const end = () => {
      document.removeEventListener("pointermove", move);
      document.removeEventListener("pointerup", end);
      document.removeEventListener("pointercancel", end);
      bar.classList.remove("drag");
    };
    document.addEventListener("pointermove", move);
    document.addEventListener("pointerup", end);
    document.addEventListener("pointercancel", end);
  });
}

// ---- the sidebar hub: pages, the sidebar and the toolbar (hub-model.js has the rules) ----------
//
// The hub shows one page at a time (hub.nav.page, with back and forward). For now each page is
// one of the old tab sections: OPT_PAGE names the Options page a sidebar page opens; the store, a
// plugin without an Options page and Notifications show the Plugins section; Windows and each
// window's page (win:<id>) the Windows section.
const OPT_PAGE = {appearance: "look", profiles: "profiles", hotkeys: "hotkeys", combat: "counted", accounts: "gw2api",
  addons: "addons", updates: "updates", notifications: "notifications"};
// The hub's corners (the design mockup's), for its window and the DLL's backdrop behind it.
const HUB_R = 14;
// Go to `page` (a hub-model page id): history, then what that page needs asked for.
// A pack's page is where it's used (hub-model packTarget): the Cursors page or Appearance.
function hubGo(w, page) {
  if (!w.nav) w.nav = axidpsHub.navStart();
  w.nav = axidpsHub.navGo(w.nav, axidpsHub.packTarget(page, pluginHost.packs()));
  hubArrive(w);
}
// What a page asks the host for each time it is shown: Accounts their state, Other addons a fresh scan.
function hubPageAsk(p) {
  if (p === "accounts") { ui.gw2asked = true; send({gw2api: "state"}); send({github: "status"}); }
  if (p === "addons") { ui.addonsAsked = true; send({addons: "scan"}); }
}
// back: it came by Back, so the page slides in from the other side.
// The Marketplace's hero alternates (session only): the first visit shows the newest plugin, the
// next the most popular, and so on. A visit is coming into the Marketplace from elsewhere; going
// to a plugin's page and back, or between sections, is the same visit.
let heroKind = "newest", heroNext = "popular", heroState = null;
function heroVisit(p, opened) {
  heroState = axidpsHub.heroStep(heroState, p, opened);
  if (heroState.flip) { heroKind = heroNext; heroNext = heroNext === "newest" ? "popular" : "newest"; }
}
function hubArrive(w, back) {
  if (pluginHost.binding) pluginHost.bindStart(null);
  const p = w.nav.page;
  if (ted && p !== "theme:" + ted.id) tedLeave();
  heroVisit(p, false);
  demoSync({page: p});
  const home = axidpsHub.homePage(p);
  if (saved.hubPage !== home) { saved.hubPage = home; save(); }
  if (p === "store" || p === "windows" || /^(store|plugin):/.test(p)) pluginHost.storeOpen();
  hubPageAsk(p);
  w.popOpen = null;
  renderAll(); scheduleReport();
  const pane = w.body.querySelector("section.on .opane");
  if (pane) pane.scrollTop = 0;
  // A short slide and fade as the page comes in (index.html's hubNavIn / hubNavBack).
  const m = w.body.querySelector(".hcol > main");
  if (m) { m.classList.remove("navin", "navback"); void m.offsetWidth; m.classList.add(back ? "navback" : "navin"); }
}
// Is `page` still there (a window or plugin can go while it is in the history)?
const hubCtx = w => ({windows: windowItems().map(i => i.id),
  plugins: pluginHost.list.filter(p => p && typeof p === "object").map(p => String(p.id)), store: w.storeIds || [],
  packs: pluginHost.packs(), themes: myThemeList.map(m => String(m.file.id))});
function hubPageOk(w, page) {
  return axidpsHub.pageFallback(page, hubCtx(w)) === page;
}
// Shows the page on its section: w.tab, the Options page (w.opt) and the open store page (w.storeOpen).
function hubShow(w, pages) {
  if (!w.nav) w.nav = axidpsHub.navStart();
  if (ui.popout) { w.tab = "options"; w.opt = "p:" + ui.popout.fullId; w.plug = null; return; }
  let p = w.nav.page;
  if (!hubPageOk(w, p)) {
    p = axidpsHub.pageFallback(p, hubCtx(w));
    w.nav = Object.assign({}, w.nav, {page: p});
  }
  const k = axidpsHub.pageKind(p);
  let tab = "options", open = null;
  if (p === "windows" || k.kind === "win") tab = "windows";
  else if (p === "store") tab = "plugins";
  else if (k.kind === "store") { tab = "plugins"; open = k.id; }
  else if (k.kind === "plugin") {
    const pg = pages.find(x => x && String(x.id) === k.id);
    if (pg) w.opt = "p:" + pg.fullId;
  } else if (k.kind === "theme") w.opt = "theme";
  else if (OPT_PAGE[p]) w.opt = OPT_PAGE[p];
  w.plug = k.kind === "plugin" ? k.id : null;
  w.tab = tab;
  if (open !== (w.storeOpen || null)) {
    if (open) { w.storeShot = 0; w.pageKey = null; mediaRetry(open); }
    w.shotView = false;
    w.storeOpen = open;
  }
}
// The toolbar's title for the page.
function hubTitle(w) {
  const p = w.nav.page, k = axidpsHub.pageKind(p);
  if (k.kind === "page") return axidpsHub.PAGE_TITLE[p];
  if (k.kind === "win") { const it = windowItems().find(i => i.id === k.id); return it ? it.name : ""; }
  if (k.kind === "theme") {
    const m = ted && ted.id === k.id ? ted.state.file : (myThemeList.find(x => String(x.file.id) === k.id) || {}).file;
    return axidpsHub.themePageTitle(m && m.label || k.id);
  }
  const row = (w.storeRows || []).find(r => r.id === k.id);
  const pl = pluginHost.list.find(x => x && String(x.id) === k.id);
  return (row && row.title) || (pl && String(pl.name || pl.id)) || "";
}
// The sidebar: hub-model's list, with a glyph per item (a plugin's own when it is one of ours).
function sidebarHtml(w) {
  const rows = (w.storeRows || []).filter(r => r.installed);
  const sec = axidpsHub.sidebar({
    plugins: rows.map(r => ({id: r.id, title: r.title, summary: r.summary || "", description: r.description,
      icon: r.icon, pick: (pluginHost.list.find(x => x && typeof x === "object" && String(x.id) === r.id) || {}).icon,
      accent: accentOf(r.id), on: r.toggle === "disable", dev: r.dev})),
    packs: pluginHost.packs(), updates: w.nUpd || 0, clash: axidpsHub.clashNotes(ui.clash, saved.clashOk).length > 0});
  const act = axidpsHub.sidebarFor(w.nav.page);
  return sec.map(s => (s.title ? `<div class="sh">${esc(s.title)}</div>` : "") + s.items.map(i => {
    const on = i.id === act;
    // Each item's tile: hub-model's Lucide icon, white on the page's or plugin's colour (always "#rrggbb").
    const tile = i.tile || {icon: "plug", colour: "#3a414d"};
    return `<div class="si${on ? " on" : ""}${i.off ? " off" : ""}${i.sub ? " two" : ""}" data-page="${esc(i.id)}"` +
      `${i.sub ? ` data-tip="${esc(i.sub)}"` : ""}><span class="sic" style="background:${tile.colour}">` +
      `${icon("lucide:" + tile.icon, i.sub ? 14 : 13, "#ffffff", 2.2)}</span>` +
      `<span class="sl">${esc(i.label)}${i.sub ? `<small>${esc(i.sub)}</small>` : ""}</span>` +
      (i.dev ? `<span class="sdev">DEV</span>` : "") + (i.off ? `<span class="soff">Off</span>` : "") +
      (i.badge ? `<span class="sbadge">${i.badge}</span>` : "") + (i.dot ? `<span class="sdot"></span>` : "") + `</div>`;
  }).join("")).join("");
}

// ---- settings search: the field at the top of the sidebar; while it holds words the sidebar lists
// what matches (hub-model's index) instead of the pages, and a result opens its page with the row lit.
//
// Everything there is to find now: the hub's own settings, the windows, axidps's and the plugins'
// hotkeys, the installed plugins with the settings their pages show, and the store's other plugins.
function hubFindEntries(w) {
  const rows = w.storeRows || [];
  const binds = pluginHost.bindings();
  const hm = axidpsHub.hotkeyRows(binds, null, true, pluginHost.canOwnKeys === true);
  const hubIds = new Set(pluginHost.hubPages(pluginHost.list, saved, {hosted: HOSTED}).map(pg => pg.fullId));
  const packs = pluginHost.packs();
  const plugins = rows.filter(r => r.installed).map(r => {
    if (Object.prototype.hasOwnProperty.call(packs, r.id))
      return {id: r.id, title: r.title, summary: r.summary || "", description: r.description, tags: r.tags, pack: packs[r.id]};
    const p = pluginHost.list.find(x => x && typeof x === "object" && String(x.id) === r.id);
    const on = r.toggle === "disable" && p;
    const fields = on ? pluginHost.panelModel(p, saved).filter(sc => !hubIds.has(sc.fullId))
      .flatMap(sc => sc.fields.map(f => ({label: f.label, anchor: pfAnchor(sc.fullId, f.key)}))) : [];
    const g = on ? hm.groups.find(x => x.plugin === r.id) : null;
    return {id: r.id, title: r.title, summary: r.summary || "", description: r.description, tags: r.tags,
      fields, keys: g ? g.rows : []};
  });
  return axidpsHub.searchEntries({
    windows: windowItems().map(i => {
      const x = winById(i.id);
      return {id: i.id, name: i.name, note: i.note,
        sets: x ? ["wvw", canCount(x) && "counts", widthable(x) && "width", heightable(x) && "height", growable(x) && "grow", (x.def.table || pluginRows(x)) && "rows", (lookable(x) || sizedPlugin(x)) && "look",
          x.def.custom && x.def.spec.look === "table" && hasPcts(x.def.spec) && "pcts", colTable(x) && "columns"].filter(Boolean) : []};
    }),
    ownKeys: hm.groups[0] ? hm.groups[0].rows : [],
    plugins,
    storeOnly: rows.filter(r => !r.installed).map(r => ({id: r.id, title: r.title, description: r.description, tags: r.tags,
      sections: r.sections})),
  });
}
// The field: typing (caret), the words kept, or its placeholder; × empties it.
function findFieldHtml(w) {
  const t = ui.text && ui.text.id === HUB_SEARCH ? ui.text : null, q = t ? t.value : w.findQuery || "";
  const text = t ? `${esc(t.value.slice(0, t.caret))}<i class="caret"></i>${esc(t.value.slice(t.caret))}`
    : q ? esc(q) : `<span class="ph">Search settings</span>`;
  return `<div class="ffield${t ? " focus" : ""}" data-find>${icon("lucide:search", 14, "faint")}<span class="fft">${text}</span>` +
    (q ? `<button class="ffx" data-findclear data-tip="clear (Esc)">${icon("lucide:x", 12, "dim")}</button>` : "") + `</div>`;
}
// What matches, in the page's place (the Search page): the setting and where it is; the first is
// what Enter opens.
function findResultsHtml(w) {
  const res = w.findRes = axidpsHub.searchSettings(w.findQuery, hubFindEntries(w));
  if (!res.length) return `<div class="empty">${icon("lucide:search-x", 34, "faint")}<div>No settings match “${esc(w.findQuery.trim())}”.</div></div>`;
  return `<div class="gsp"></div><div class="gl sres">` + res.map((e, i) => G.row(`<b>${esc(e.label)}</b>`, "",
    {labelHtml: true, go: true, sub: e.where || "", attrs: `data-findi="${i}"${i ? "" : ' data-first="1"'}`})).join("") + `</div>`;
}
// Opens a result: the search empties, its page opens and the row it names scrolls into view, lit a
// moment (a page with no row just opens).
function hubFind(w, e) {
  w.findQuery = "";
  // Get more cursors: the Marketplace on its Cursors section.
  if (e.sec) { saved.storeSection = e.sec; save(); }
  w.flash = e.anchor ? {anchor: e.anchor, at: Date.now()} : null;
  // A row on a plugin's page (a setting, a hotkey, its notices) is on its About tab.
  const pk = e.anchor ? axidpsHub.pageKind(e.page) : null;
  if (pk && pk.kind === "plugin") w.ptab = Object.assign({}, w.ptab, {[pk.id]: "about"});
  if (e.page === w.nav.page) renderAll(); else hubGo(w, e.page);
  flashRow(w);
}
const FLASH_MS = 1800;
function flashRow(w) {
  const f = w.flash;
  if (!f) return;
  w.flash = null;
  const sel = `[data-anchor="${f.anchor.replace(/["\\]/g, "\\$&")}"]`;
  const all = [...w.body.querySelectorAll("section.on " + sel)];
  const el = all.find(x => x.getClientRects().length > 0);
  if (!el) {
    // Under a closed disclosure (Advanced): open it, then light the row.
    // (A window page's rows aren't in the page at all until its Advanced opens.)
    const adv = all.map(x => x.closest(".advbody")).find(Boolean);
    const d = adv ? adv.previousElementSibling : all.length ? null : w.body.querySelector('section.on [data-gdisc^="adv:"]');
    if (d && d.dataset.gdisc && !w.disc[d.dataset.gdisc]) { w.disc[d.dataset.gdisc] = true; w.flash = f; renderAll(); flashRow(w); }
    return;
  }
  const pane = el.closest(".opane");
  if (pane) {
    const pr = pane.getBoundingClientRect(), er = el.getBoundingClientRect();
    pane.scrollTop += er.top - pr.top - Math.max(0, (pr.height - er.height) / 3);
  }
  el.classList.add("flash");
  clearTimeout(w.flashT);
  w.flashT = setTimeout(() => el.classList.remove("flash"), FLASH_MS);
}

// ---- grouped lists: the parts the sidebar hub's pages are made of ---------------------------
//
// A group is a rounded box of rows under a small heading, with an optional one-line footnote under
// it; a row has its label (and a line under it) on the left and its control on the right. A row with
// `go` is a link: the whole row is clickable and ends in a chevron. Everything passed in as text is
// escaped here; `ctl` and `lead` are HTML from the helpers below. attrs are the row's data attributes.
const G = {
  // A Lucide icon (theme-editor.js's ticks).
  icon: (name, size, ink) => icon("lucide:" + name, size, ink),
  // A group without a title gets the mockup's gap above it instead.
  group: (title, rows, foot, extra) => (title ? `<h4 class="gh"><span>${esc(title)}</span>${extra || ""}</h4>` : `<div class="gsp"></div>`) +
    `<div class="gl">${rows.filter(Boolean).join("")}</div>` + (foot ? `<p class="gfoot">${esc(foot)}</p>` : ""),
  // o.lead: a tile before the label (o.ind lines the dividers up after it); o.labelHtml: the label is
  // markup the caller made safe.
  row: (label, ctl, o = {}) => `<div class="gr${o.go ? " go" : ""}${o.dis ? " dis" : ""}${o.ind ? " ind" : ""}"${o.attrs ? " " + o.attrs : ""}` +
    `${o.anchor ? ` data-anchor="${esc(o.anchor)}"` : ""}${o.tip ? ` data-tip="${esc(o.tip)}"` : ""}>${o.lead || ""}` +
    `<div class="gla">${o.labelHtml ? label : esc(label)}${o.sub ? `<small>${esc(o.sub)}</small>` : ""}</div>` +
    `<div class="gctl">${ctl || ""}${o.go ? icon("lucide:chevron-right", 15, "faint") : ""}</div></div>`,
  // A small tile: a Lucide icon, white on `colour` (hub-model's "#rrggbb").
  mini: (colour, name, size = 26) => `<span class="mini" style="background:${colour};width:${size}px;height:${size}px">` +
    `${icon("lucide:" + name, Math.round(size * 0.54), "#ffffff", 2.2)}</span>`,
  // A key as keycaps (Alt, Shift, M).
  keys: k => axidpsHub.keyLabel(k).split(/\+(?=.)/).map(x => `<kbd>${esc(x)}</kbd>`).join(""),
  // "✓ text" in green.
  ok: text => `<span class="okay">${icon("lucide:check", 13, "good")}${esc(text)}</span>`,
  tog: (on, attrs) => `<span class="tog${on ? " on" : ""}"${attrs ? " " + attrs : ""}><i></i></span>`,
  // opts: [[value, label]]; the button for `v` is lit. attrs go on the box, data-v on each button.
  seg: (opts, v, attrs) => `<div class="seg"${attrs ? " " + attrs : ""}>${opts.map(([o, l]) =>
    `<button data-v="${esc(o)}"${String(o) === String(v) ? ' class="on"' : ""}>${esc(l)}</button>`).join("")}</div>`,
  // A pop-up menu for a choice with more options than a segmented control holds: a button with the
  // choice now; open (w.popOpen === id), the list under it with a check by the current one. Its box
  // is a .seg.pop[data-look], so picking goes through the segmented controls' handler.
  pop: (w, id, opts, v) => {
    const cur = opts.find(([o]) => String(o) === String(v)) || opts[0];
    const open = w.popOpen === id;
    return `<button class="popbtn${open ? " on" : ""}" data-popopen="${esc(id)}">${esc(cur[1])}${icon("lucide:chevrons-up-down", 13, "dim")}</button>` +
      (open ? `<div class="gmenu">${opts.map(([o, l]) => `<button data-v="${esc(String(o))}"${String(o) === String(cur[0]) ? ' class="on"' : ""}>` +
        `<span class="ck">${String(o) === String(cur[0]) ? icon("lucide:check", 13, "accent") : ""}</span>${esc(l)}</button>`).join("")}</div>` : "");
  },
  // A value between − and + buttons (data-d: the step each way).
  step: (value, d, attrs) => `<div class="step gstep"${attrs ? " " + attrs : ""}><button data-d="${-d}">&minus;</button>` +
    `<b>${esc(String(value))}</b><button data-d="${d}">+</button></div>`,
  // Advanced and the like: a heading that opens the rows under it (w.disc[id] keeps it open this session);
  // sub: a quiet line after the heading.
  disc: (w, id, label, body, sub) => {
    const open = !!(w.disc && w.disc[id]);
    return `<div class="gdisc${open ? " open" : ""}" data-gdisc="${esc(id)}">${icon("lucide:chevron-right", 15, "dim")}<span>${esc(label)}</span>` +
      `${sub ? `<small>${esc(sub)}</small>` : ""}</div>` +
      (open ? body : "");
  },
};

// The hub drags by its name at the top of the sidebar, so it can be moved off whatever the player
// wants to watch while changing settings; window-local [x, y, w, h].
function hubGrip(r) {
  if (ui.popout) {
    // Popped: it drags by the page's title.
    const t = hub.body.querySelector(".ptitle"), top = hub.body.querySelector(".top");
    if (!t || !top) return [0, 0, 0, 0];
    const b = t.getBoundingClientRect(), bar = top.getBoundingClientRect();
    return [Math.max(0, Math.round(b.left - r.left)), Math.max(0, Math.round(bar.top - r.top)),
      Math.max(0, Math.round(b.width)), Math.round(bar.height)];
  }
  const b = hub.body.querySelector(".hside .brand");
  if (!b) return [0, 0, 0, 0];
  const t = b.getBoundingClientRect();
  return [Math.max(0, Math.round(t.left - r.left)), Math.max(0, Math.round(t.top - r.top)),
    Math.round(t.width), Math.round(t.height)];
}
// The DLL dropped the hub at screen (x, y). A drop where it already was soon after the last one
// is a double-click: back to the middle. Kept for this session only.
function hubDropped(x, y) {
  const now = Date.now(), [hx, hy] = posOf(hub);
  const still = Math.abs(x - hx) < 3 && Math.abs(y - hy) < 3;
  if (ui.popout) {
    // Popped: its own spot (back to the right edge on a double-click); the full hub's stays put.
    const p = ui.popout;
    p.moved = still && now - ui.popMovedAt < 450 ? null : still && !p.moved ? null : [Math.round(x), Math.round(y)];
    if (!p.moved) p.anchor = null;   // back at the right edge: centred again for the page's height now
    ui.popMovedAt = now;
    renderAll();
    return;
  }
  ui.hubMoved = still && now - ui.hubMovedAt < 450 ? null : still && !ui.hubMoved ? null : [Math.round(x), Math.round(y)];
  ui.hubMovedAt = now;
  renderAll();
}

// Everything in one place: a full window over the dimmed game, centred (or where it was dragged),
// closed by a click outside it or Esc.
const hub = defineWindow({
  id: "hub", title: "AxiDPS", session: true, bare: true, modal: true, fixed: true,
  // Centred, or where it was dragged by its name (`hubGrip`) this session.
  at: sc => {
    if (!ui.popout) return axidpsHub.hubAt(sc, hubSizeNow(sc), ui.hubMoved);
    const p = ui.popout, r = axidpsHub.popPlace(sc, [hub.el.offsetWidth, hub.el.offsetHeight], p.moved, p.anchor);
    p.anchor = r.anchor;
    return r.at;
  },
  mount(w) {
    w.tab = "windows";
    // Where it was last time (saved.hubPage), as System Settings does.
    w.nav = axidpsHub.navStart(axidpsHub.homePage(saved.hubPage));
    w.disc = {};
    w.body.innerHTML = `<div class="hub">` +
      // The sidebar: the name (the drag grip) and the pages (sidebarHtml)
      `<aside class="hside"><div class="brand" data-tip="drag to move · double-click to centre"><span class="logo"><canvas width="18" height="18"></canvas></span>` +
      `<b>AxiDPS</b><small>${esc(BUILD)}</small></div>` +
      `<div class="sfind"></div><div class="snav"></div></aside>` +
      `<div class="hcol"><div class="top">` +
      `<button class="nb" data-nav="back" data-tip="back">${icon("lucide:chevron-left", 15, "dim")}</button>` +
      `<button class="nb" data-nav="fwd" data-tip="forward">${icon("lucide:chevron-right", 15, "dim")}</button>` +
      `<b class="ptitle" data-tip="drag to move · double-click to put it back"></b>` +
      `<span class="grow"></span><span class="tedtop"></span><span class="devn"></span>` +
      `<button class="tb recentre" data-act="recentre" data-tip="put it back in the middle">Centre</button>` +
      `<button class="tb unpop" data-act="unpop" data-tip="back to the whole hub">All settings</button>` +
      `<button class="tb arrange" data-act="arrange" data-tip="move windows on screen (Esc or Done to finish)">` +
      `${icon("lucide:move", 15, "text")}Arrange</button>` +
      `<span class="kbd hubkey" data-tip="opens and closes the hub">Alt+Shift+M</span>` +
      `<button class="nb x" data-act="close" data-tip="close (Esc)">${icon("lucide:x", 15, "dim")}</button></div>` +
      `<main>` +
      // Windows: the screen in miniature, the windows (On screen, Hidden) and Layout; or one window's page
      `<section data-tab="windows" class="wsec"><div class="wov opane"><div class="gpage">` +
      `<div class="wmini"></div>` +
      `<div class="wbtns"><button data-act="addtable" data-tip="${ADD_TIP}">${icon("lucide:plus", 15, "text")}New window</button>` +
      `<span class="grow"></span><small class="wcount"></small></div><div class="addmenu"></div>` +
      `<div class="wlists"></div>` +
      // Layout (once Options > Windows): how windows sit and snap, and Details
      `<div class="lay wlay">` +
      G.group("Layout", [
        G.row("Players per table", `<div class="step"><button data-rows="-1">&minus;</button><b class="rows-n"></b>` +
          `<button data-rows="1">+</button></div>`, {sub: "Scroll a table for the rest.", anchor: "players"}),
        G.row("Gap between snapped windows", `<div class="step"><button data-gap="-2">&minus;</button><b class="gap-n"></b>` +
          `<button data-gap="2">+</button></div>`, {anchor: "snap-gap"}),
        G.row("Join windows that touch", G.tog(false), {attrs: "data-merge", anchor: "join",
          sub: "Drop one table against another to make one window."}),
        G.row("Hide with the world map", G.tog(false), {attrs: "data-maphide", anchor: "worldmap"}),
        G.row("Click through windows", `<div class="seg pop" data-look="clickKeys"></div>`, {anchor: "click-through",
          sub: "Clicks go past the windows to the game. Hold the keys to use one."}),
        G.row("Where Details opens", `<div class="seg pop" data-look="detailAt"></div>`, {anchor: "details-place"}),
      ]) +
      `<div class="gdisc" data-gdisc="layout-adv">${icon("lucide:chevron-right", 15, "dim")}<span>Advanced</span></div>` +
      `<div class="advbody">` +
      G.group("", [
        G.row("Drag windows by their title bar", G.tog(false), {attrs: "data-dragfree", anchor: "drag-title",
          sub: "Move a window any time, not just in Arrange. Needs window names shown."}),
        G.row("Drag Details by its title bar", G.tog(false), {attrs: "data-dragdetails", anchor: "details-drag",
          sub: "The breakdown that opens when you click a player stays where you drop it."}),
      ]) + `</div>` +
      G.group("Notifications", [
        G.row("Where notices show", `<div class="seg pop" data-look="noticeAt"></div>`, {anchor: "notice-place",
          sub: "Plugins' short notes. The bell on the screen above marks the spot."}),
      ]) +
      `</div></div></div>` +
      `<div class="wdet opane"><div class="gpage ws"><div class="head"></div><div class="grid"></div></div></div></section>` +
      // Plugins: a filter column (left), and the search, Refresh and one list of plugins (right)
      `<section data-tab="plugins" class="psec"><div class="pmain"><div class="spage"><div class="mksecs"></div><div class="ssearch"></div>` +
      `<p class="note store-msg"></p><div class="srows"></div></div></div><div class="ppage"></div></section>` +
      // Options
      `<section data-tab="options" class="psec">` +
      `<div class="opane"><div class="optpage">` +
      // Appearance: a sample meter in the look picked, the themes, then the windows' and names' look
      `<div class="opage" data-op="look"><div class="lookpv"></div>` +
      `<h4 class="gh" data-anchor="theme"><span>Theme</span></h4><div class="themelist"></div>` +
      // More themes come in packs from the store (its Themes section, saved.storeSection).
      G.group("", [G.row("Get more themes", "", {go: true, attrs: `data-page="store" data-storesec="themes"`,
        anchor: "more-themes"}),
        // Import theme…: a sheet to paste a theme code or open a theme file (importTheme).
        G.row("Import theme…", "", {go: true, attrs: "data-thimport", anchor: "import-theme",
          sub: "Add a theme someone sent you, from a code or a file."})]) +
      G.group("Windows", [
        G.row("Transparency", `<div class="slide" data-slide="opacity" data-tip="drag, or click a spot"><u></u><em></em></div>` +
          `<b class="slide-n val"></b>`, {anchor: "opacity"}),
        G.row("Blur behind", `<div class="seg" data-look="blur">${BLUR.map((b, i) => `<button data-v="${i}">${b}</button>`).join("")}</div>`,
          {anchor: "blur"}),
        G.row("Corners", `<div class="seg" data-look="corners">${CORNERS.map(([v, label]) =>
          `<button data-v="${v}"${v === "theme" ? "" : ` data-tip="${v}px"`}>${label}</button>`).join("")}</div>`, {anchor: "corners"}),
        G.row("Row bars", `<div class="seg" data-look="rowBars">${ROW_BARS.map(([v, label]) =>
          `<button data-v="${v}">${label}</button>`).join("")}</div>`, {anchor: "row-bars",
          sub: "The class-colour bar: behind the name, a line under it, or the whole row. Each theme keeps its own."}),
        G.row(`Text size<small class="tslide-n"></small>`, `<div class="aa"><small>A</small>` +
          `<div class="slide tslide" data-tip="drag, or click a spot"><u></u><em></em></div><big>A</big></div>`,
          {anchor: "text-size", labelHtml: true}),
        G.row("Compact", G.tog(false), {attrs: "data-compact", anchor: "compact",
          sub: "Tighter rows and title bars. Text keeps its size."}),
      ]) +
      G.group("Titles", [
        G.row("Show window names", G.tog(false), {attrs: "data-titles", anchor: "names",
          sub: "Off: names show only while you arrange."}),
        G.row("Alignment", `<div class="seg" data-look="titleAlign">${TITLE_ALIGN.map(([v, label]) =>
          `<button data-v="${v}">${label}</button>`).join("")}</div>`, {anchor: "name-align"}),
        G.row("Column headers", `<div class="seg" data-look="headAlign">${HEAD_ALIGN.map(([v, label]) =>
          `<button data-v="${v}">${label}</button>`).join("")}</div>`, {anchor: "head-align",
          sub: "Where each column's name sits over its numbers. Name stays on the left."}),
        G.row("Fight state", `<div class="seg" data-look="fightAt">${FIGHT_AT.map(([v, label]) =>
          `<button data-v="${v}">${label}</button>`).join("")}</div>`, {anchor: "fight-state"}),
      ], "These apply to every AxiDPS window. Plugin windows follow them unless they're see-through.") +
      G.group("Game world", [
        G.row("Clear trails around your character", G.tog(false), {attrs: "data-trailclear", anchor: "trail-clear",
          sub: "Plugins' trails fade out where you stand, so they don't cover your character."}),
      ]) +
      `<div class="gdisc" data-gdisc="look-adv">${icon("lucide:chevron-right", 15, "dim")}<span>Advanced</span></div>` +
      `<div class="advbody">` +
      G.group("", [G.row("Name size", `<div class="seg" data-look="titleSize">${axidpsText.SIZES.map(([v, label]) =>
        `<button data-v="${v}" data-tip="${v}%">${label}</button>`).join("")}</div>`, {anchor: "name-size"})]) +
      `</div></div>` +
      // The theme editor (theme:<id>): renderTed draws it.
      `<div class="opage" data-op="theme"><div class="tedhost"></div></div>` +
      // Profiles
      `<div class="opage" data-op="profiles"><div class="gsp"></div><div class="profs" data-anchor="profiles"></div>` +
      `<p class="gfoot">A profile keeps which windows show, where, and how they look. Tie one to a character or a game mode to switch in when you play it.</p></div>` +
      // Combat & logs
      `<div class="opage" data-op="counted">` +
      G.group("What gets counted", CORE_OPTS.map(([k, label, detail]) => G.row(label, G.tog(false), {attrs: `data-opt="${k}"`, anchor: k, sub: detail}))) +
      G.group("Fights", [
        G.row("Keep a fight going", `<div class="step"><button data-regroup="-1">&minus;</button><b class="regroup-n"></b>` +
          `<button data-regroup="1">+</button></div>`, {anchor: "regroup",
          sub: "After the squad leaves combat, so a short pause doesn't split the fight."}),
      ]) +
      G.group("WvW fights", [
        G.row("Enemies for a log", `<div class="step"><button data-minenemies="-1">&minus;</button><b class="minenemies-n"></b>` +
          `<button data-minenemies="1">+</button></div>`, {anchor: "min-enemies",
          sub: "A fight with fewer enemy players saves no log. The meter still shows it."}),
        G.row("End when enemies stop", `<div class="step"><button data-enemygap="-1">&minus;</button><b class="enemygap-n"></b>` +
          `<button data-enemygap="1">+</button></div>`, {anchor: "enemy-gap",
          sub: "The fight ends this long after the squad last fought an enemy. Off waits for the whole squad to leave combat."}),
      ]) +
      G.group("Logs", [
        ...LOG_OPTS.slice(0, 3).map(logOptRow),
        G.row("Folder", `<span class="val mono logdir-state"></span>`, {anchor: "logdir"}),
        G.row("", `<button data-logdir="open" data-tip="show the log folder in your file manager">Open folder</button>` +
          `<button data-logdir="choose" data-tip="pick a folder for logs">Choose folder\u2026</button>` +
          `<button data-logdir="paste" data-tip="paste a folder's path you copied">Paste folder</button>` +
          `<button data-logdir="default">Use default</button>`),
        logOptRow(LOG_OPTS[3]),
      ], "A fight that saves no log still shows in the meter. Log uploaders and Elite Insights need to look in the same folder.") +
      `<p class="note logdir-msg"></p>` +
      G.group("Right now", [
        G.row("Clear this fight", `<button data-act="clear">Clear</button>`, {anchor: "clear-fight",
          sub: "Blanks every window until the next fight starts."}),
        G.row("Restart the session", `<button data-act="clearsession">Restart</button>`, {anchor: "clear-session",
          sub: "Session totals start again from zero."}),
      ]) + `</div>` +
      // Hotkeys
      `<div class="opage" data-op="hotkeys"><p class="note hk-msg"></p><div class="hks"></div>` +
      `<p class="gfoot hkfoot">Click a shortcut, then press the keys. Esc keeps the old one, Delete clears it. A key belongs to ` +
      `one action at a time. Plugin keys don't fire while you type in chat.</p></div>` +
      // Accounts
      `<div class="opage" data-op="gw2api"><h4 class="gh"><span>GW2 API keys</span></h4>` +
      `<p class="note gw2-msg"></p><div class="gw2keys" data-anchor="gw2api"></div>` +
      `<div class="wacts"><button data-gw2add>${icon("lucide:key-round", 15, "text")}Paste key</button></div>` +
      `<p class="gfoot">Plugins get the key for the account you're playing, never the key itself: just a one-hour key that ` +
      `reads what their page says. A key needs the account permission.</p>` +
      `<h4 class="gh"><span>GitHub</span></h4><div class="ghacct" data-anchor="github"></div><p class="note gh-msg"></p></div>` +
      // Other addons: another addon stopping one of ours (axidpsHub.clashNotes), then the switches
      `<div class="opage" data-op="addons"><div class="clash"></div>` +
      `<p class="note addons-msg"></p><div class="addons"></div></div>` +
      // Notifications
      `<div class="opage" data-op="notifications">` +
      G.group("", [
        G.row("Plugin notices", G.tog(false), {attrs: "data-plugnotices", anchor: "notices",
          sub: "A short note on screen, with the plugin's name. Windows sets where."}),
        G.row("Plugin sounds", G.tog(false), {attrs: "data-plugsounds", anchor: "sounds"}),
        `<div class="gr plugvol" data-anchor="volume"><div class="gla">Volume</div><div class="gctl">` +
          `${icon("lucide:volume-1", 15, "dim")}<div class="slide vslide" data-tip="drag, or click a spot"><u></u><em></em></div>` +
          `${icon("lucide:volume-2", 15, "dim")}</div></div>`,
      ]) +
      `<div class="notif-plugs"></div>` +
      `<p class="gfoot">A plugin can also copy text to your clipboard, but only right after you click it.</p></div>` +
      // Software update: the version and its state, plugin updates, then automatic updates, test builds and developer mode
      `<div class="opage" data-op="updates"><div class="uphero"><span class="big upbig"></span>` +
      `<div class="grow"><h2>AxiDPS ${esc(BUILD)}</h2><div class="meta upmeta"></div></div>` +
      `<button class="primary upnow" data-updatenow>Update now</button></div>` +
      `<p class="gfoot upfoot"></p>` +
      G.group("Automatic updates", [
        G.row("Install AxiDPS updates", G.tog(false), {attrs: "data-autoupdate", anchor: "check",
          sub: "Off: new versions wait until you install them."}),
        G.row("Update plugins automatically", G.tog(false), {attrs: "data-storeauto", anchor: "auto-update",
          sub: "Only when the new version asks for nothing new."})]) +
      G.group("", [G.row("Welcome tour", `<button data-act="intro">Show again</button>`, {anchor: "tour",
        sub: "A quick look at what AxiDPS does."}),
        G.row("Discord", `<button data-act="discord">Join</button>`, {anchor: "discord",
          sub: "Ask questions, report bugs and hear about new versions first."})]) +
      `<div class="gdisc" data-gdisc="updates-adv">${icon("lucide:chevron-right", 15, "dim")}<span>Advanced</span></div>` +
      `<div class="advbody">` +
      G.group("", [
        G.row("Test builds", G.tog(false), {attrs: "data-betaupdates", anchor: "test-builds",
          sub: "Get new versions before everyone else."}),
        G.row("Developer mode", G.tog(false), {attrs: "data-dev", anchor: "dev-mode",
          sub: "Sideload plugins with a developer pass. The overlay restarts to switch it."}),
        G.row("Developer tools", G.tog(false), {attrs: "data-devtools", anchor: "dev-tools",
          sub: "Firefox's debugger for your plugins. It uses more memory over time, so turn it off when you're done. The overlay restarts to switch it."}),
      ]) +
      `<p class="gfoot dev-note">Developer tools: open about:debugging in Firefox, add 127.0.0.1:6080</p></div></div>` +
      // An installed plugin's page: its header, windows and settings (plugtop), its Options pages
      // with their frames (hpages, never moved, so a frame never reloads), then the rest (plugbot)
      `<div class="plugtop"></div><div class="hpages"></div><div class="plugbot"></div></div></div></section>` +
      `<section data-tab="search" class="ssec"><div class="opane"><div class="optpage fres"></div></div></section>` +
      // A store screenshot, full size, over the page: arrows step through them, X or a click
      // outside the picture (or Esc) closes it.
      `<div class="shotview"><div class="svimg"></div>` +
      `<button class="sarrow prev" data-svstep="-1" data-tip="previous screenshot">${icon("lucide:chevron-left", 24, "text")}</button>` +
      `<button class="sarrow next" data-svstep="1" data-tip="next screenshot">${icon("lucide:chevron-right", 24, "text")}</button>` +
      `<div class="svbar"><span class="svn"></span><button data-svclose data-tip="close (Esc)">${icon("lucide:x", 16, "text")}</button></div></div>` +
      `<div class="ask"><div><h3></h3><p></p><div class="acts"><button data-ask="no">Cancel</button>` +
      `<button data-ask="yes" class="primary"></button></div></div></div><div class="pubhost"></div>` +
      `</main><div class="htoast">${icon("lucide:check-circle-2", 15, "good")}<span></span>` +
      `<button class="hundo" style="display:none">Undo</button></div></div>`;
    const q = sel => w.body.querySelector(sel);
    scrollBarEvents(w.body);
    // The AxiDPS logo at the top of the sidebar, as the axidps button draws it (lit).
    paintLauncher(q(".hside .brand canvas"), true, false);
    // Appearance's sample gets smaller once the page scrolls (it stays in sight: sticky).
    q('section[data-tab="options"] .opane').addEventListener("scroll", e => {
      const pv = q(".lookpv");
      // Apart, so shrinking (which moves the scroll) can't flip it straight back. A page with too
      // little to scroll keeps it full size: shrinking would leave it nothing to scroll, and flicker.
      const el = e.target, room = el.scrollHeight - el.clientHeight - (pv && pv.classList.contains("small") ? 0 : 80);
      if (pv && el.scrollTop > 60 && room > 60) pv.classList.add("small");
      else if (pv && e.target.scrollTop < 8) pv.classList.remove("small");
    });
    // Thumbnails are asked for as their rows scroll into view.
    q(".pmain").addEventListener("scroll", () => askThumbs(w));
    // A click anywhere in the hub but the focused name field ends the typing (keeps it) first.
    w.body.addEventListener("click", e => {
      const f = ui.text && e.target.closest && e.target.closest('[data-cact="name"]');
      const card = f && f.closest("[data-c]");
      const search = ui.text && e.target.closest && (ui.text.id === STORE_SEARCH ? e.target.closest("[data-search]")
        : ui.text.id === HUB_SEARCH ? e.target.closest("[data-find]") && !e.target.closest("[data-findclear]")
        : ui.text.id === COL_SEARCH && e.target.closest(".cpick") && !e.target.closest('[data-cact="addopen"]'));
      const wdf = ui.text && e.target.closest && (ui.text.id.startsWith(WD_TEXT) ? e.target.closest("[data-wdtext]")
        : ui.text.id.startsWith(HT_TEXT) ? e.target.closest("[data-httext]")
        : ui.text.id.startsWith(PF_TEXT) ? e.target.closest(`[data-pfname="${ui.text.id.slice(PF_TEXT.length)}"]`)
        : ui.text.id === GK_NEW ? e.target.closest("[data-gw2new]")
        : ui.text.id.startsWith(GK_TEXT) && e.target.closest(`[data-gw2name="${ui.text.id.slice(GK_TEXT.length)}"]`));
      if (ui.text && !search && !wdf && !(card && card.dataset.c === ui.text.id)) endText(true);
    }, true);
    // An open pop-up menu (G.pop) closes on a click anywhere else.
    w.body.addEventListener("mousedown", e => {
      if (w.popOpen && !(e.target.closest && e.target.closest(".seg.pop"))) { w.popOpen = null; renderAll(); }
      // The theme editor's font menu the same way.
      if (ted && ted.state.popOpen && !(e.target.closest && e.target.closest(".tedhost .seg.pop"))) {
        ted.state = Object.assign({}, ted.state, {popOpen: null});
        renderAll();
      }
      // Its colour picker and typed name: a click outside them (and the swatches) closes the picker
      // and keeps the name.
      if (ted && (ted.state.pick || ted.state.text) && !(e.target.closest && e.target.closest(".tedhost .tpk, .tedhost .tsw, [data-tedfield]")))
        tedAct({kind: "blur"});
    }, true);
    // The sidebar, and any button that names a page (data-page), go there; back and forward skip
    // pages that have gone since. A disclosure (G.disc) opens and closes.
    w.body.addEventListener("click", e => {
      // The settings search: its field takes the typing, × empties it, a result opens.
      if (e.target.closest("[data-findclear]")) { if (ui.text && ui.text.id === HUB_SEARCH) ui.text = null; w.findQuery = ""; renderAll(); return; }
      if (e.target.closest("[data-find]")) { startText(HUB_SEARCH); return; }
      const fr = e.target.closest("[data-findi]");
      if (fr) { const hit = (w.findRes || [])[Number(fr.dataset.findi)]; if (hit) hubFind(w, hit); return; }
      const pg = e.target.closest("[data-page]");
      const ctl = pg && e.target.closest("button, .tog, .seg, .step");
      // Get more themes / cursors: the store opens on that section (saved.storeSection).
      if (pg && pg.dataset.storesec && !(ctl && ctl !== pg && pg.contains(ctl))) { saved.storeSection = pg.dataset.storesec; save(); }
      if (pg && !(ctl && ctl !== pg && pg.contains(ctl))) {
        if (pg.dataset.flash) hubFind(w, {page: pg.dataset.page, anchor: pg.dataset.flash}); else hubGo(w, pg.dataset.page);
        return;
      }
      const nb = e.target.closest("[data-nav]");
      if (nb) {
        // A pack's page in the history goes where the pack is used.
        const packs = pluginHost.packs(), ok = p => hubPageOk(w, axidpsHub.packTarget(p, packs));
        w.nav = nb.dataset.nav === "back" ? axidpsHub.navBack(w.nav, ok) : axidpsHub.navForward(w.nav, ok);
        w.nav = Object.assign({}, w.nav, {page: axidpsHub.packTarget(w.nav.page, packs)});
        hubArrive(w, nb.dataset.nav === "back");
        return;
      }
      const d = e.target.closest("[data-gdisc]");
      if (d) { w.disc[d.dataset.gdisc] = !w.disc[d.dataset.gdisc]; renderAll(); }
    });
    q(".shotview").onclick = e => {
      const s = e.target.closest("[data-svstep]");
      if (s) { stepShot(w, Number(s.dataset.svstep)); return; }
      if (!e.target.closest("[data-svclose]") && e.target.closest(".svimg img")) return;
      w.shotView = false;
      renderAll();
    };
    q(".pubhost").onclick = pubClick;
    q(".ask").onclick = e => {
      const b = e.target.closest("[data-ask]");
      if (!b && e.target.closest(".ask > div")) return;
      const a = w.ask;
      w.ask = null;
      renderAll();
      if (a && b && b.dataset.ask === "yes") a.yes();
      else if (a && b && a.no) a.no();
      else if (a && a.cancel) a.cancel();
    };
    q('section[data-tab="plugins"]').onclick = e => {
      if (e.target.closest("[data-search]")) { startText(STORE_SEARCH); return; }
      // Plugins | Cursors | Themes: kept for next time (saved.storeSection), at once.
      const po = e.target.closest("[data-storesort] [data-popopen]");
      if (po) { w.popOpen = w.popOpen === po.dataset.popopen ? null : po.dataset.popopen; renderAll(); return; }
      const so = e.target.closest("[data-storesort] [data-v]");
      if (so) { saved.storeSort = so.dataset.v === "newest" ? "newest" : "popular"; w.popOpen = null; save(); renderAll(); return; }
      const ss = e.target.closest("[data-ssecs] [data-v]");
      if (ss) { saved.storeSection = ss.dataset.v; save(); if (w.storeOpen) closePluginPage(w); else renderAll(); return; }
      const f = e.target.closest("[data-sfilter]");
      if (f) { w.storeFilter = f.dataset.sfilter; if (w.storeOpen) closePluginPage(w); else renderAll(); return; }
      const tg = e.target.closest("[data-stag]");
      if (tg) {
        w.storeTag = w.storeTag === tg.dataset.stag && !w.storeOpen ? "" : tg.dataset.stag;
        if (w.storeOpen) closePluginPage(w); else renderAll();
        return;
      }
      if (e.target.closest("[data-pback]")) { closePluginPage(w); return; }
      const step = e.target.closest("[data-shotstep]");
      if (step) { stepShot(w, Number(step.dataset.shotstep)); return; }
      const shot = e.target.closest("[data-shot]");
      if (shot) { w.storeShot = Number(shot.dataset.shot); renderAll(); return; }
      if (e.target.closest("[data-shotview]")) { w.shotView = true; renderAll(); return; }
      if (plugActClick(e)) return;
      if (e.target.closest("[data-supdall]")) {
        for (const r of (w.storeRows || []).filter(x => x.store === "update" && !x.busy)) pluginHost.storeAct(r.id, "update");
        hubToast("Updating everything");
        return;
      }
      const row = e.target.closest(".scard[data-s], .shero[data-s], .mkcard[data-s]");
      if (row && !e.target.closest("button")) { openPluginPage(w, row.dataset.s); return; }
      const b = e.target.closest("[data-sact]");
      if (b && !b.disabled && b.dataset.sact === "refresh") pluginHost.storeRefresh();
    };
    const arrange = () => { ui.session.hub = false; ui.fromHub = true; refit(); requestEdit(true); renderAll(); };
    q('[data-act="arrange"]').onclick = arrange;
    q('[data-act="close"]').onclick = () => setOpen(w, false);
    q('[data-act="unpop"]').onclick = popIn;
    q('[data-act="recentre"]').onclick = () => { ui.hubMoved = null; renderAll(); };
    q('[data-act="intro"]').onclick = () => startIntro();
    // The host opens our invite in the browser; the page never names the link.
    q('[data-act="discord"]').onclick = () => send({openDiscord: true});
    q(".clash").onclick = e => {
      const off = e.target.closest("[data-clashoff]");
      if (off) {
        // The DLL keeps the ask and reports it back; the note follows its report.
        send({clashOff: axidpsHub.clashOffAsk(ui.clash, Number(off.dataset.clashoff))});
        return;
      }
      const b = e.target.closest("[data-clashok]");
      if (!b) return;
      saved.clashOk = (saved.clashOk || []).filter(k => k !== b.dataset.clashok).concat(b.dataset.clashok);
      save(); renderAll();
    };
    q('[data-act="clear"]').onclick = () => { clearFight(); hubToast("Windows blank until the next fight"); };
    q('[data-act="clearsession"]').onclick = () => { spanHistory.clearSession(); renderAll(); hubToast("Session totals start again from zero"); };
    q('[data-act="addtable"]').onclick = () => { w.addMenu = !w.addMenu; w.def.render(w); };
    // Reordering a custom window's columns: press a grip and the row lifts and follows the pointer
    // (up and down, inside the list); the others slide aside and a dashed slot shows where it will
    // land. Letting go glides it into the slot, then the order is saved. Esc-like cancels (the list
    // redrawn under it, a lost pointer) glide it back.
    let colDrag = null;
    q('section[data-tab="windows"]').addEventListener("pointerdown", e => {
      const grip = e.target.closest && e.target.closest(".grip");
      const row = grip && grip.closest(".crw");
      if (!row || e.button || colDrag) return;
      const list = row.parentNode, rows = [...list.querySelectorAll(".crw")];
      const from = rows.indexOf(row);
      if (from < 0) return;
      const box = rows.map(r => r.getBoundingClientRect()), lb = list.getBoundingClientRect();
      const mids = box.map(r => r.top + r.height / 2);
      // Rows can differ in height; a row moves by the dragged row's height plus the gap.
      const gap = rows.length > 1 ? box[1].top - box[0].bottom : 4, shift = box[from].height + gap;
      const lo = box[0].top - box[from].top, hi = box[rows.length - 1].bottom - box[from].bottom;
      const y0 = e.clientY;
      let to = from, dy = 0;
      const slot = document.createElement("div");
      slot.className = "cslot";
      slot.style.height = box[from].height + "px";
      list.prepend(slot); // first, so the rows paint over it
      // Where the slot sits for a drop at `i`: the top the dragged row will have there.
      const slotTop = i => i <= from ? box[i].top : box[i].bottom - box[from].height;
      const place = () => {
        rows.forEach((r, i) => {
          if (i === from) return;
          const s = from < to && i > from && i <= to ? -shift : from > to && i >= to && i < from ? shift : 0;
          r.style.transform = s ? `translateY(${s}px)` : "";
        });
        slot.style.transform = `translateY(${slotTop(to) - lb.top}px)`;
      };
      colDrag = {row};
      row.classList.add("lift"); list.classList.add("dragging");
      place();
      const move = ev => {
        if (!row.isConnected) return end(ev);
        dy = Math.max(lo, Math.min(hi, ev.clientY - y0));
        row.style.transform = `translateY(${dy}px)`;
        const next = axidpsHub.dropSlot(mids, from, mids[from] + dy);
        if (next !== to) { to = next; place(); }
      };
      const end = ev => {
        document.removeEventListener("pointermove", move);
        document.removeEventListener("pointerup", end);
        document.removeEventListener("pointercancel", end);
        const drop = ev.type === "pointerup" && row.isConnected ? to : from;
        // Glide into the slot (or back home), then save; the redraw puts every row where it now is.
        row.classList.add("settle");
        row.style.transform = `translateY(${slotTop(drop) - box[from].top}px)`;
        if (drop === from) for (const r of rows) if (r !== row) r.style.transform = "";
        setTimeout(() => {
          colDrag = null;
          slot.remove();
          list.classList.remove("dragging");
          for (const r of rows) { r.classList.remove("lift", "settle"); r.style.transform = ""; }
          if (drop !== from && row.isConnected) {
            builderAct(w, {dataset: {cact: "move", from: String(from), to: String(drop)}, closest: sel => grip.closest(sel)});
          }
        }, 140);
      };
      document.addEventListener("pointermove", move);
      document.addEventListener("pointerup", end);
      document.addEventListener("pointercancel", end);
      e.preventDefault();
    });
    q('section[data-tab="windows"]').onclick = e => {
      if (plugSettingClick(e)) return;
      if (plugActClick(e)) return;
      if (fightClick(e)) return;
      const t = e.target;
      const pq = t.closest("[data-pfquick]");
      if (pq) { switchProfile(pq.dataset.pfquick); return; }
      const sh = t.closest("[data-show]");
      if (sh) { const x = winById(sh.dataset.show); if (x && !sh.disabled && !sh.closest(".dis")) setOpen(x, true); return; }
      const hd = t.closest("[data-hide]");
      if (hd) { const x = winById(hd.dataset.hide); if (x) setOpen(x, false); return; }
      if (t.closest(".lay")) { layoutClick(e); return; }
      const b = t.closest("[data-cact]");
      if (b) { if (!b.disabled) builderAct(w, b); return; }
      const wk = axidpsHub.pageKind(w.nav.page);
      const x = wk.kind === "win" ? winById(wk.id) : null;
      if (!x) return;
      if (t.closest("[data-wdtext]")) { startText(WD_TEXT + x.key); return; }
      if (t.closest("[data-httext]")) { startText(HT_TEXT + x.key); return; }
      const ct = t.closest("[data-counts]");
      if (ct) { setWin(x, {counts: ct.dataset.counts || undefined}); return; }
      const ws = t.closest("[data-ws]");
      if (ws) {
        const k = ws.dataset.ws;
        if (k === "rank") setWin(x, {rank: rankOn(x) ? false : undefined});
        else if (k === "full") setWin(x, {full: fullOn(x) ? undefined : true});
        else if (k === "rows+") setWin(x, {rows: Math.min(MAX_ROWS, rowsOf(x) + 1)});
        else if (k === "rows-") setWin(x, {rows: winSet(x).rows === 1 || rowsOf(x) <= 1 ? undefined : rowsOf(x) - 1});
        else if (k === "foot") setWin(x, {foot: footOn(x) ? false : undefined});
        else if (k === "bar") setWin(x, {bar: winSet(x).bar === false ? undefined : false});
        else if (k === "clear") setWin(x, {clear: winSet(x).clear === true ? undefined : true});
        else if (k === "wvw") setWin(x, {wvw: !wvwOn(x) === (x.def.wvw === true) ? undefined : !wvwOn(x)});
        else if (k === "share") setWin(x, {share: shareOn(x) ? undefined : true});
        else if (k === "resetcols" && colsChanged(x)) {
          // At once, with Undo (the order and widths it had).
          const was = {order: winSet(x).order, widths: winSet(x).widths};
          const sw = x.def.custom && x.def.spec.widths ? Object.assign({}, x.def.spec.widths) : null;
          resetCols(x);
          hubToast("Columns are back in their usual order", () => {
            if (sw && Object.keys(sw).length) updateSpec(x.id, {widths: sw});
            setWin(x, was);
          });
        }
        return;
      }
      if (t.closest("[data-fkmore]")) { ui.footMore = !ui.footMore; renderAll(); return; }
      const fk = t.closest("[data-fk]");
      if (fk) {
        const k = fk.dataset.fk, cur = footNow(x) || [];
        if (!k) return setWin(x, {footKeys: undefined});
        const next = cur.includes(k) ? cur.filter(v => v !== k) : cur.length < 4 ? cur.concat(k) : cur;
        // In the order of the choices; none picked is the usual totals again.
        const order = footChoices(x);
        setWin(x, {footKeys: next.length ? order.filter(v => next.includes(v)) : undefined});
        return;
      }
      const cp = t.closest("[data-cp]");
      if (cp) {
        const k = cp.dataset.cp;
        if (!k) return setWin(x, {compact: undefined});
        const c = compactOf(x);
        setWin(x, {compact: Object.assign({}, winSet(x).compact, {[k]: !c[k]})});
        return;
      }
      const wd = t.closest("[data-wd]");
      if (wd) { if (!wd.disabled) widthAct(x, wd.dataset.wd); return; }
      const ht = t.closest("[data-ht]");
      if (ht) { if (!ht.disabled) heightAct(x, ht.dataset.ht); return; }
      const gw = t.closest("[data-grow] [data-v]");
      if (gw) { setWin(x, {up: gw.dataset.v === "up" ? true : undefined}); return; }
      const ex = t.closest("[data-extra]");
      if (ex) {
        const k = ex.dataset.extra, on = Array.isArray(x.cfg.extra) ? x.cfg.extra : [];
        x.cfg.extra = on.includes(k) ? on.filter(v => v !== k) : on.concat(k);
        save(); renderAll(); return;
      }
      if (t.closest('[data-tog="fight"]')) {
        saved.noFight = Object.assign({}, saved.noFight);
        if (fightOn(x.key)) saved.noFight[x.key] = true; else delete saved.noFight[x.key];
        save(); renderAll(); return;
      }
      const act = t.closest("[data-act]");
      if (act && act.dataset.act === "toggle" && !act.disabled && !act.classList.contains("dis")) setOpen(x, !listedOpen(x));
    };
    // The theme cards: a card picks its theme; a pack's menu offers Update or Remove (asked first), as
    // the Marketplace does; a My theme's menu, Edit and New theme act on My themes.
    q(".themelist").onclick = e => {
      const po = e.target.closest("[data-popopen]");
      if (po) { w.popOpen = w.popOpen === po.dataset.popopen ? null : po.dataset.popopen; renderAll(); return; }
      const pa = e.target.closest("[data-packact]");
      if (pa) {
        w.popOpen = null;
        if (packMenuActs(w, pa.dataset.pk).includes(pa.dataset.packact))
          pluginHost.storeAct(pa.dataset.pk, pa.dataset.packact === "remove" ? "uninstall" : "update");
        renderAll();
        return;
      }
      const a = e.target.closest("[data-thact]");
      if (a) { if (!a.disabled) themeAction(a.dataset.thact, a.dataset.th); return; }
      if (e.target.closest(".gmenu")) return;
      if (e.target.closest("[data-thnew]")) { newMyTheme(); return; }
      const t = e.target.closest("[data-theme]");
      if (t) pickTheme(t.dataset.theme);
    };
    q("[data-thimport]").onclick = () => importTheme();
    const th = q(".tedhost");
    th.onclick = tedClick;
    q(".top .tedtop").onclick = tedClick;
    th.addEventListener("input", e => tedInput(e, false));
    th.addEventListener("change", e => tedInput(e, true));
    w.body.querySelectorAll(".seg").forEach(sg => sg.onclick = e => {
      const po = e.target.closest("[data-popopen]");
      if (po) { w.popOpen = w.popOpen === po.dataset.popopen ? null : po.dataset.popopen; renderAll(); return; }
      const b = e.target.closest("[data-v]");
      if (!b || !sg.dataset.look) return;
      w.popOpen = null;
      if (sg.dataset.look === "rowBars") saved.rowBars = {...saved.rowBars, [theme.id]: b.dataset.v};
      else saved[sg.dataset.look] = /^\d+$/.test(b.dataset.v) ? Number(b.dataset.v) : b.dataset.v;
      applyTheme(); save(); renderAll();
    });
    // The text size slider: 5% steps from 80% to 150%.
    const tslide = q(".tslide");
    const tsAt = e => {
      const r = tslide.getBoundingClientRect(), T = axidpsText;
      const v = Math.round((T.MIN + (e.clientX - r.left) / r.width * (T.MAX - T.MIN)) / TS_STEP) * TS_STEP;
      const n = Math.max(T.MIN, Math.min(T.MAX, v));
      if (saved.textSize === n) return;
      saved.textSize = n;
      save(); renderAll();
    };
    tslide.onmousedown = e => {
      tsAt(e);
      const mv = ev => tsAt(ev);
      const up = () => { document.removeEventListener("mousemove", mv); document.removeEventListener("mouseup", up); };
      document.addEventListener("mousemove", mv);
      document.addEventListener("mouseup", up);
    };
    // The opacity slider: a click or a drag lands on the nearest step.
    const slide = q(".slide");
    const slideAt = e => {
      const r = slide.getBoundingClientRect();
      // Less see-through to the right (OPACITY runs from 100% down).
      const i = OPACITY.length - 1 - Math.max(0, Math.min(OPACITY.length - 1, Math.round((e.clientX - r.left) / r.width * (OPACITY.length - 1))));
      if (saved.opacity === OPACITY[i]) return;
      saved.opacity = OPACITY[i];
      applyTheme(); save(); renderAll();
    };
    slide.onmousedown = e => {
      slideAt(e);
      const mv = ev => slideAt(ev);
      const up = () => { document.removeEventListener("mousemove", mv); document.removeEventListener("mouseup", up); };
      document.addEventListener("mousemove", mv);
      document.addEventListener("mouseup", up);
    };
    // The plugin sound volume: a click or a drag, in steps of 5; the player hears it on letting go.
    const vslide = q(".vslide");
    const volAt = e => {
      const r = vslide.getBoundingClientRect();
      const v = Math.round(Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * 20) * 5;
      if (v === pluginVolume()) return;
      saved.pluginVolume = v; save(); renderAll();
    };
    vslide.onmousedown = e => {
      volAt(e);
      const mv = ev => volAt(ev);
      const up = () => {
        document.removeEventListener("mousemove", mv); document.removeEventListener("mouseup", up);
        toHost(JSON.stringify({sound: {plugin: "", name: "ping", volume: pluginVolume()}}));
      };
      document.addEventListener("mousemove", mv);
      document.addEventListener("mouseup", up);
    };
    q('section[data-tab="options"]').onclick = e => {
      const ld = e.target.closest("[data-logdir]");
      if (ld) {
        ui.logDirMsg = "";
        const at = logDirAt();
        if (ld.dataset.logdir === "paste") send({logDir: "paste"});
        else if (ld.dataset.logdir === "choose") send({logDir: "choose", from: at});
        else if (ld.dataset.logdir === "open") { if (at) send({logDirOpen: at}); }
        else { saved.core = Object.assign({}, saved.core, {log_dir: ""}); save(); }
        renderAll(); return;
      }
      const rg = e.target.closest("[data-regroup]");
      if (rg) {
        const n = Math.max(0, Math.min(30, regroupS() + Number(rg.dataset.regroup)));
        saved.core = Object.assign({}, saved.core, {regroup_s: n}); save(); renderAll(); return;
      }
      const me = e.target.closest("[data-minenemies]");
      if (me) {
        const n = axidpsHub.minEnemiesStep(axidpsHub.minEnemies(saved.core), Number(me.dataset.minenemies));
        saved.core = Object.assign({}, saved.core, {min_enemies: n}); save(); renderAll(); return;
      }
      const eg = e.target.closest("[data-enemygap]");
      if (eg) {
        const n = axidpsHub.enemyGapStep(axidpsHub.enemyGap(saved.core), Number(eg.dataset.enemygap));
        saved.core = Object.assign({}, saved.core, {enemy_gap_s: n}); save(); renderAll(); return;
      }
      if (e.target.closest("[data-ghout]")) {
        hubConfirm("Sign out of GitHub? Your published themes stay published.", "Sign out", () => {
          ui.ghMsg = "Signed out. To take back AxiDPS's access on GitHub too, go to github.com/settings/applications.";
          send({github: "signout"});
          renderAll();
        });
        return;
      }
      const gk = e.target.closest("[data-gw2new],[data-gw2name],[data-gw2add],[data-gw2del]");
      if (gk) {
        const d = gk.dataset;
        if (gk.hasAttribute("data-gw2new")) return startText(GK_NEW);
        if (d.gw2name) return startText(GK_TEXT + d.gw2name);
        if (gk.disabled) return;
        if (gk.hasAttribute("data-gw2add")) { ui.gw2busy = true; renderAll(); send(axidpsHub.gw2Ask("add", null, ui.gw2name)); return; }
        const k = axidpsHub.gw2Keys(ui.gw2key).rows.find(r => String(r.id) === d.gw2del);
        if (k) hubConfirm(`Remove the key ${k.name}? Plugins that use it lose access until you add it again.`, "Remove", () => {
          ui.gw2busy = true; renderAll(); send(axidpsHub.gw2Ask("remove", k.id));
        });
        return;
      }
      const hr = e.target.closest("[data-hkreset]");
      if (hr) {
        const hubKey = (pluginHost.bindings().rows.find(r => r.fullId === "axidps:hub") || {}).key;
        if (hr.dataset.hkreset !== "axidps:hub" && hubKey === hr.dataset.def) hubToast(`${axidpsHub.keyLabel(hr.dataset.def)} opens the hub now. Change that first.`);
        else pluginHost.bind(hr.dataset.hkreset, hr.dataset.def);
        return;
      }
      const hk = e.target.closest("[data-hkset], [data-hkclear]");
      if (hk) {
        if (hk.dataset.hkclear) pluginHost.bind(hk.dataset.hkclear, "");
        else pluginHost.bindStart(pluginHost.binding === hk.dataset.hkset ? null : hk.dataset.hkset);
        return;
      }
      const sw = e.target.closest("[data-addon]");
      if (sw) {
        if (!sw.classList.contains("dis")) send({addons: {file: sw.dataset.addon, on: sw.dataset.want !== "1"}});
        return;
      }
      if (e.target.closest("[data-storeauto]")) { saved.storeAutoUpdate = saved.storeAutoUpdate === false; save(); renderAll(); return; }
      if (e.target.closest("[data-plugnotices]")) { saved.pluginNotices = saved.pluginNotices === false; save(); renderAll(); return; }
      if (e.target.closest("[data-plugsounds]")) { saved.pluginSounds = saved.pluginSounds === false; save(); renderAll(); return; }
      // A plugin's page: its own notices and sounds, its windows' Show and Hide, Pop out.
      const pm = e.target.closest("[data-pmute]");
      if (pm) {
        if (!pm.classList.contains("dis")) { saved.pluginMute = pluginHost.muteToggle(saved, pm.dataset.p, pm.dataset.pmute); save(); renderAll(); }
        return;
      }
      const sh = e.target.closest("[data-show]");
      if (sh) { const x = winById(sh.dataset.show); if (x && !sh.disabled && !sh.closest(".dis")) setOpen(x, true); return; }
      const hd = e.target.closest("[data-hide]");
      if (hd) { const x = winById(hd.dataset.hide); if (x) setOpen(x, false); return; }
      // A plugin page's View and About tabs, remembered per plugin while AxiDPS runs.
      const pt = e.target.closest("[data-ptab]"), ptp = pt && pt.closest("[data-p]");
      if (ptp) { w.ptab = Object.assign({}, w.ptab, {[ptp.dataset.p]: pt.dataset.ptab}); renderAll(); return; }
      const popid = e.target.closest("[data-popid]");
      if (popid) { popOut(popid.dataset.popid); return; }
      const pop = e.target.closest("[data-pop]"), pageEl = pop && pop.closest(".hpage");
      if (pageEl) { popOut(pageEl.dataset.op.replace(/^p:/, "")); return; }
      if (plugActClick(e)) return;
      if (plugSettingClick(e)) return;
      // Update now: installs the waiting version while the game runs, after the warning. The host
      // asks the launcher, which installs only if it still can (see canUpdateNow).
      if (e.target.closest("[data-updatenow]")) {
        if (canUpdateNow(ui.update)) hubConfirm(UPDATE_NOW_ASK, "Update now", () => send({updateNow: true}));
        return;
      }
      if (e.target.closest("[data-autoupdate]")) {
        saved.app = Object.assign({}, saved.app, {autoUpdate: !autoUpdate()});
        save(); renderAll(); return;
      }
      if (e.target.closest("[data-betaupdates]")) {
        saved.app = Object.assign({}, saved.app, {betaUpdates: !betaUpdates()});
        save(); renderAll(); return;
      }
      if (e.target.closest("[data-trailclear]")) {
        // Read by the host from each save (trailClear: false turns it off).
        saved.trailClear = saved.trailClear === false;
        save(); renderAll(); return;
      }
      if (e.target.closest("[data-compact]")) {
        // Every window follows it again (each can be set its own way after, in Windows).
        saved.compact = !saved.compact;
        saved.win = Object.assign({}, saved.win);
        for (const [k, v] of Object.entries(saved.win)) {
          if (!v.compact) continue;
          const n = Object.assign({}, v); delete n.compact;
          if (Object.keys(n).length) saved.win[k] = n; else delete saved.win[k];
        }
        save(); renderAll(); return;
      }
      if (e.target.closest("[data-titles]")) { saved.titles = saved.titles === false; save(); renderAll(); return; }
      const pf = e.target.closest("[data-pfname],[data-pfuse],[data-pfdel],[data-pfchar],[data-pfmode],[data-pfnew],[data-pfexp],[data-pfimp]");
      if (pf) {
        const d = pf.dataset;
        if (d.pfname) return startText(PF_TEXT + d.pfname);
        if (d.pfuse) {
          const before = saved.profile;
          useProfile(d.pfuse);
          const pf = (saved.profiles || []).find(x => x.id === d.pfuse);
          const back = (saved.profiles || []).find(x => x.id === before);
          if (pf && saved.profile === pf.id) hubToast("Switched to " + pf.name, back ? () => useProfile(back.id) : null);
          return;
        }
        if (d.pfexp) return exportProfile(d.pfexp);
        if (d.pfmode) {
          const [id, m] = d.pfmode.split(":");
          saved.profiles = PF.toggleMode(saved.profiles || [], id, m);
          save(); renderAll();
          ui.pfKey = ""; // a mode just listed applies at once
          profileAuto();
          return;
        }
        if (pf.hasAttribute("data-pfimp")) { ui.pfMsg = ""; send({profilePaste: true}); return; }
        if (d.pfchar && myChar()) { saved.profiles = PF.toggleChar(saved.profiles || [], d.pfchar, myChar()); save(); renderAll(); return; }
        if (d.pfdel) {
          const p = (saved.profiles || []).find(x => x.id === d.pfdel);
          if (p) hubConfirm(`Remove the profile ${p.name}? Your windows stay as they are now.`, "Remove", () => removeProfile(p.id));
          return;
        }
        if (pf.hasAttribute("data-pfnew") && !pf.disabled) return newProfile();
        return;
      }
      if (e.target.closest("[data-dev]")) { setDev(!saved.dev); return; }
      if (e.target.closest("[data-devtools]")) { setDevtools(!saved.devtools); return; }
      const o = e.target.closest("[data-opt]");
      if (!o) return;
      saved.core = Object.assign({}, saved.core, {[o.dataset.opt]: !coreOpt(o.dataset.opt)});
      save(); renderAll();
    };
  },
  render(w) {
    const [hw, hh] = hubSizeNow(ui.screen);
    const hubEl = w.body.querySelector(".hub");
    const binds = pluginHost.bindings();
    const hubRow = pluginHost.canOwnKeys === true && binds.rows.find(r => r.fullId === "axidps:hub");
    w.body.querySelector(".hubkey").textContent = axidpsHub.hubKeyNote(hubRow ? hubRow.key : "");
    const hubPages = pluginHost.hubPages(pluginHost.list, saved, {hosted: HOSTED});
    const pg = ui.popout && axidpsHub.popPage(hubPages, ui.popout.fullId);
    hubShow(w, hubPages);
    if (pg) {
      // Popped: narrow, as tall as the page up to most of the screen (and the atlas room), scrolling past.
      const [pw, ph] = axidpsHub.popSize(ui.screen);
      hubEl.style.width = pw + "px";
      hubEl.style.height = "auto";
      hubEl.style.maxHeight = Math.min(ph, hubFitH || Infinity) + "px";
    } else {
      hubEl.style.width = hw + "px";
      hubEl.style.height = hh + "px";
      hubEl.style.maxHeight = "";
    }
    w.body.querySelector(".ptitle").textContent = pg ? pg.title : hubTitle(w);
    const notes = axidpsHub.clashNotes(ui.clash, saved.clashOk);
    // Another addon stopping one of ours: a banner on Other addons, its name in bold. With the
    // button to turn it off, the note's second sentence (what to do by hand) goes.
    putHtml(w.body.querySelector(".clash"), notes.map(n => {
      const rest = n.text.startsWith(n.name) ? n.text.slice(n.name.length) : " " + n.text;
      const said = n.can && !n.off ? rest.replace(/(\.)\s.*$/, "$1") : rest;
      return `<div class="banner">${icon("lucide:alert-triangle", 15, "#e0af68")}<div><p><b>${esc(n.name)}</b>${esc(said)}</p><div class="acts">` +
        (n.off ? `<button data-clashoff="${n.bit}" data-tip="keep it on">Undo</button>`
          : (n.can ? `<button data-clashoff="${n.bit}" data-tip="turn it off when the game next starts, so the AxiDPS one works">Turn it off next start</button>` : "") +
            `<button class="link" data-clashok="${esc(n.key)}" data-tip="don't show this again">Keep both</button>`) +
        `</div></div></div>`;
    }).join(""));
    w.body.querySelector('[data-act="close"]').dataset.tip = pg ? "close" : "close (Esc)";
    const finding = !!(w.findQuery || "").trim() && !ui.popout;
    w.body.querySelectorAll("section").forEach(sc => sc.classList.toggle("on", sc.dataset.tab === (finding ? "search" : w.tab)));
    if (finding) w.body.querySelector(".ptitle").textContent = "Search";
    if (w.tab === "windows") renderWindows(w);
    renderOptions(w);
    renderTed(w);
    w.nUpd = renderPlugins(w);
    putHtml(w.body.querySelector(".sfind"), findFieldHtml(w));
    putHtml(w.body.querySelector(".snav"), sidebarHtml(w));
    putHtml(w.body.querySelector(".fres"), finding ? findResultsHtml(w) : "");
    w.body.querySelector('[data-nav="back"]').disabled = !w.nav.back.length;
    w.body.querySelector('[data-nav="fwd"]').disabled = !w.nav.fwd.length;
    const devn = w.body.querySelector(".hub .top .devn");
    devn.textContent = w.devCount === 1 ? "1 plugin sideloaded" : w.devCount + " plugins sideloaded";
    devn.dataset.tip = "loaded with your developer pass (developer mode): not store builds";
    devn.style.display = w.devCount ? "" : "none";
    renderShotView(w);
    putHtml(w.body.querySelector(".pubhost"), ui.pub ? TED.publishSheet(ui.pub, G) : "");
    const ask = w.body.querySelector(".ask");
    ask.classList.toggle("on", !!w.ask);
    if (w.ask) {
      const m = w.ask.title !== undefined ? (w.ask.body ? [, w.ask.title, w.ask.body] : null)
        : /^([^?]+\?)\s+(.+)$/s.exec(w.ask.text);
      ask.querySelector("h3").textContent = m ? m[1] : w.ask.title !== undefined ? w.ask.title : w.ask.text;
      ask.querySelector("p").textContent = m ? m[2] : "";
      ask.querySelector("p").style.display = m ? "" : "none";
      const yes = ask.querySelector('[data-ask="yes"]');
      yes.textContent = w.ask.ok;
      yes.className = DESTRUCTIVE.test(w.ask.ok) ? "danger" : "primary";
      ask.querySelector('[data-ask="no"]').textContent = w.ask.noLabel;
    }
    // The theme cards again when the packs' themes change (a pack turned on or off, installed or removed).
    const tl = w.body.querySelector(".themelist"), tall = allThemes();
    const tkey = JSON.stringify([tall.map(e => [e.theme.id, e.theme.label, e.theme.t, e.pack && e.pack.name,
      e.pack && !e.mine && packMenuActs(w, e.pack.id)]), w.popOpen, !!ui.thBusy, ui.thMsg || ""]);
    if (tl.dataset.key !== tkey) { tl.innerHTML = themesHtml(tall, w); tl.dataset.key = tkey; }
    w.body.querySelectorAll(".th").forEach(t => t.classList.toggle("on", t.dataset.theme === theme.id));
    w.body.querySelector("[data-thimport]").classList.toggle("dis", !!ui.thBusy);
    // A theme's own opacity may sit between the buttons (Midnight's 94%): light the nearest.
    const op = Number(saved.opacity) || 1;
    const near = OPACITY.reduce((x, y) => Math.abs(y - op) < Math.abs(x - op) ? y : x);
    const oi = OPACITY.indexOf(near);
    const sl = w.body.querySelector(".slide");
    sl.querySelector("em").style.width = sl.querySelector("u").style.left = (OPACITY.length - 1 - oi) * STEP + "%";
    w.body.querySelector(".slide-n").textContent = Math.round(near * 100) + "%";
    w.body.querySelectorAll('.seg[data-look="blur"] button').forEach(b =>
      b.classList.toggle("on", Number(b.dataset.v) === (saved.blur | 0)));
    const tsv = axidpsText.size(saved.textSize), ts = w.body.querySelector(".tslide");
    ts.querySelector("em").style.width = tsPct(tsv) + "%";
    ts.querySelector("u").style.left = tsPct(tsv) + "%";
    const tsz = axidpsText.SIZES.find(([v]) => v === tsv);
    w.body.querySelector(".tslide-n").textContent = tsz ? tsz[1] : tsv + "%";
    w.body.querySelector('[data-anchor="name-align"]').style.display = saved.titles !== false ? "" : "none";
    const lkadv = !!w.disc["look-adv"];
    w.body.querySelector('[data-gdisc="look-adv"]').classList.toggle("open", lkadv);
    w.body.querySelector('[data-gdisc="look-adv"] + .advbody').style.display = lkadv ? "" : "none";
    w.body.querySelectorAll('.seg[data-look="titleSize"] button').forEach(b =>
      b.classList.toggle("on", Number(b.dataset.v) === axidpsText.size(saved.titleSize)));
    w.body.querySelectorAll('.seg[data-look="corners"] button').forEach(b =>
      b.classList.toggle("on", b.dataset.v === String(Number.isFinite(saved.corners) ? saved.corners : "theme")));
    w.body.querySelectorAll('.seg[data-look="rowBars"] button').forEach(b =>
      b.classList.toggle("on", b.dataset.v === rowStyle()));
    w.body.querySelectorAll('.seg[data-look="titleAlign"] button').forEach(b =>
      b.classList.toggle("on", b.dataset.v === (saved.titleAlign || "left")));
    w.body.querySelectorAll('.seg[data-look="headAlign"] button').forEach(b =>
      b.classList.toggle("on", b.dataset.v === (saved.headAlign || "right")));
    w.body.querySelectorAll('.seg[data-look="fightAt"] button').forEach(b =>
      b.classList.toggle("on", b.dataset.v === (saved.fightAt === "title" ? "title" : "foot")));
    w.body.querySelector("[data-titles] .tog").classList.toggle("on", saved.titles !== false);
    w.body.querySelector(".gap-n").textContent = snapGap() + " px";
    w.body.querySelectorAll("[data-opt]").forEach(o =>
      o.querySelector(".tog").classList.toggle("on", coreOpt(o.dataset.opt)));
    w.body.querySelector(".regroup-n").textContent = regroupS() + " s";
    w.body.querySelector(".minenemies-n").textContent = axidpsHub.minEnemiesText(axidpsHub.minEnemies(saved.core));
    w.body.querySelector(".enemygap-n").textContent = axidpsHub.enemyGapText(axidpsHub.enemyGap(saved.core));
    w.body.querySelector(".rows-n").textContent = maxRows();
    w.body.querySelector("[data-compact] .tog").classList.toggle("on", !!saved.compact);
    w.body.querySelector("[data-trailclear] .tog").classList.toggle("on", saved.trailClear !== false);
    w.body.querySelector("[data-merge] .tog").classList.toggle("on", !!saved.merge);
    w.body.querySelector("[data-dragfree] .tog").classList.toggle("on", !!saved.dragFree);
    putHtml(w.body.querySelector(".profs"), profilesHtml());
    if (w.opt === "addons" && !ui.addonsAsked) { ui.addonsAsked = true; send({addons: "scan"}); }
    const hm = axidpsHub.hotkeyRows(binds, pluginHost.binding, pluginHost.canHotkeys === true, pluginHost.canOwnKeys === true);
    // A warning goes on top; "None of your plugins has hotkeys." after AxiDPS's own keys.
    const none = hm.groups.length === 1 && hm.msg === "None of your plugins has hotkeys.";
    const hmsg = w.body.querySelector(".hk-msg");
    hmsg.textContent = none ? "" : hm.msg;
    hmsg.style.display = hm.msg && !none ? "" : "none";
    // Each hotkey as keycaps: click, then press the keys (Esc keeps the old one, Delete clears it).
    const kcap = keycapHtml;
    putHtml(w.body.querySelector(".hks"), hm.groups.map((g, gi) => {
      const row = g.plugin && (w.storeRows || []).find(x => x.id === g.plugin);
      const t = g.plugin ? plugTile(g.plugin, row && row.icon) : null;
      return `<h4 class="gh">${t ? G.mini(t.colour, t.icon, 20) : ""}<span>${esc(g.name)}</span></h4>` +
        `<div class="gl">${g.rows.map(r => G.row(r.name, kcap(r), {anchor: "hk:" + r.fullId})).join("")}</div>` +
        (gi === 0 ? `<p class="gfoot">The hub's key can move but always has one.</p>` : "");
    }).join("") + (none ? `<p class="gfoot">${esc(hm.msg)}</p>` : ""));
    if (w.opt === "gw2api" && !ui.gw2asked) { ui.gw2asked = true; send({gw2api: "state"}); }
    putHtml(w.body.querySelector(".gw2keys"), gw2KeysHtml());
    putHtml(w.body.querySelector(".ghacct"), githubHtml());
    const ghm = w.body.querySelector(".gh-msg");
    ghm.textContent = ui.ghMsg;
    ghm.style.display = ui.ghMsg ? "" : "none";
    const logDir = (saved.core || {}).log_dir || "", at = logDirAt();
    const ld = w.body.querySelector(".logdir-state");
    ld.textContent = at ? axidpsHub.shortPath(at) : "Guild Wars 2\\axidps\\logs";
    ld.dataset.tip = (at ? at + "\n" : "") + (logDir ? "Use default goes back to Guild Wars 2\\axidps\\logs" : "the default. Logs go in its zevtc folder and AxiDPS's own .axlog files in its axlog folder. Point AxiBridge or your log uploader here");
    w.body.querySelector('[data-logdir="open"]').style.display = at ? "" : "none";
    w.body.querySelector('[data-logdir="default"]').style.display = logDir ? "" : "none";
    const lm = w.body.querySelector(".logdir-msg");
    lm.textContent = ui.logDirMsg || "";
    lm.style.display = ui.logDirMsg ? "" : "none";
    const gm = w.body.querySelector(".gw2-msg"), gmsg = axidpsHub.gw2Keys(ui.gw2key).msg;
    gm.textContent = gmsg;
    gm.style.display = gmsg ? "" : "none";
    const ad = axidpsHub.addonRows(ui.addons);
    const am = w.body.querySelector(".addons-msg");
    am.textContent = ad.msg;
    am.style.display = ad.msg ? "" : "none";
    // Loaders (Nexus, arcdps), then arcdps's plugins.
    const loaders = ad.rows.filter(r => r.file === "nexus" || r.file === "arcdps"), plugs = ad.rows.filter(r => !loaders.includes(r));
    const arow = r => G.row(r.label, G.tog(r.want), {attrs: `data-addon="${esc(r.file)}" data-want="${r.want ? 1 : 0}"`,
      dis: !r.can, sub: [r.fileName, r.note].filter(Boolean).join(" · "), anchor: loaders.includes(r) ? r.file : r === plugs[0] ? "arcdps-plugins" : ""});
    const afoot = "Changes take effect at the next game start.";
    putHtml(w.body.querySelector(".addons"), (loaders.length ? G.group("Loaders", loaders.map(arow), plugs.length ? "" : afoot) : "") +
      (plugs.length ? G.group("arcdps plugins", plugs.map(arow), afoot) : ""));
    w.body.querySelector("[data-dragdetails] .tog").classList.toggle("on", !!(saved.dragDetails || saved.dragFree));
    w.body.querySelector("[data-maphide] .tog").classList.toggle("on", saved.mapHide !== false);
    // Click through, Where Details opens, Where notices show: pop-up menus (G.pop).
    putHtml(w.body.querySelector('.seg.pop[data-look="clickKeys"]'), G.pop(w, "clickKeys", CLICK_KEYS, saved.clickKeys || ""));
    putHtml(w.body.querySelector('.seg.pop[data-look="detailAt"]'), G.pop(w, "detailAt", DETAIL_AT, saved.detailAt || "beside"));
    putHtml(w.body.querySelector('.seg.pop[data-look="noticeAt"]'), G.pop(w, "noticeAt", axidpsHub.NOTICE_AT,
      axidpsHub.NOTICE_AT.some(([v]) => v === saved.noticeAt) ? saved.noticeAt : axidpsHub.NOTICE_AT[0][0]));
    w.body.querySelectorAll(".gl").forEach(g => g.classList.toggle("menuopen", !!g.querySelector(".gmenu")));
    // A menu that would run past the bottom of its page opens upward.
    w.body.querySelectorAll(".gmenu").forEach(m => {
      const pane = m.closest(".opane"), r = m.getBoundingClientRect(), b = m.parentElement.getBoundingClientRect();
      if (pane && r.bottom > pane.getBoundingClientRect().bottom && b.top - r.height - 4 > pane.getBoundingClientRect().top) m.classList.add("up");
    });
    const ladv = !!w.disc["layout-adv"];
    w.body.querySelector('[data-gdisc="layout-adv"]').classList.toggle("open", ladv);
    w.body.querySelector('[data-gdisc="layout-adv"] + .advbody').style.display = ladv ? "" : "none";
    w.body.querySelector("[data-dev] .tog").classList.toggle("on", saved.dev === true);
    w.body.querySelector("[data-devtools]").style.display = saved.dev === true ? "" : "none";
    w.body.querySelector("[data-devtools] .tog").classList.toggle("on", saved.devtools === true);
    w.body.querySelector(".dev-note").style.display = saved.dev === true && saved.devtools === true ? "" : "none";
    w.body.querySelector("[data-autoupdate] .tog").classList.toggle("on", autoUpdate());
    w.body.querySelector("[data-betaupdates] .tog").classList.toggle("on", betaUpdates());
    // Software update's card: a check when up to date, an arrow when a version is on its way.
    const ut = updateText(ui.update), coming = updateComing(ui.update);
    putHtml(w.body.querySelector(".upbig"), icon("lucide:" + (coming ? "arrow-down-circle" : "check"), 28, "#ffffff", 1.9));
    w.body.querySelector(".upmeta").textContent = [ut || "Checks when the game starts", ui.live ? "" : "Core not connected"].filter(Boolean).join(" · ");
    const note = updateNote(ui.update, autoUpdate());
    w.body.querySelector(".upfoot").textContent = note;
    w.body.querySelector(".upfoot").style.display = note ? "" : "none";
    w.body.querySelector(".upnow").style.display = canUpdateNow(ui.update) ? "" : "none";
    const vs = w.body.querySelector(".vslide");
    vs.querySelector("em").style.width = vs.querySelector("u").style.left = pluginVolume() + "%";
    putHtml(w.body.querySelector(".lookpv"), lookSample());
    const adv = !!w.disc["updates-adv"];
    w.body.querySelector('[data-gdisc="updates-adv"]').classList.toggle("open", adv);
    w.body.querySelector('[data-gdisc="updates-adv"] + .advbody').style.display = adv ? "" : "none";
    scrollBars(w.body);
  },
});

// ---- first-run intro (intro.js) ----------------------------------------------------------

// Shown once on a fresh install, the first time the player is in the world: the game dims, the
// logo blooms in the middle, and the main windows peel off it one at a time with a line each (with
// a made-up fight in them); those that aren't open fold back, and the logo flies to the axidps
// button. Esc or a click skips it; Options > Windows shows it again. While it runs it is the only
// window, so it has the atlas to itself.
const INTRO_TOUR = ["meter", "support", "fight", "timeline"];
const intro = defineWindow({
  id: "intro", title: "Welcome", session: true, bare: true, modal: true, fixed: true,
  at: () => [0, 0],
  mount(w) {
    w.clear = true; // flat: no rounded, blurred backdrop (the DLL dims the whole game for it)
    w.body.innerHTML = `<div class="intro"><div class="halo"></div><div class="word">AxiDPS<small>Welcome. Here's what you get.</small></div>` +
      `<div class="iwins"></div><canvas class="logo accent"></canvas><canvas class="logo rest" width="32" height="32"></canvas>` +
      `<div class="ring"></div><div class="skip">Esc or click to skip</div></div>`;
    w.body.onclick = () => skipIntro();
  },
});
const introCap = ([title, text]) => {
  const c = document.createElement("div");
  c.className = "icap";
  c.innerHTML = `<h4>${esc(title)}</h4><p>${esc(text).replace("%KEY%", `<kbd>${esc(hubKeyText())}</kbd>`)}</p>`;
  return c;
};
// The hub's hotkey as the player has it (as the hub's own note says it).
function hubKeyText() { return ownKeyText("axidps:hub", "Alt+Shift+M"); }
// One of axidps's own hotkeys as the player has it, `fallback` when it isn't known or is unbound.
function ownKeyText(fullId, fallback) {
  const row = pluginHost.canOwnKeys === true && pluginHost.bindings().rows.find(r => r.fullId === fullId);
  return axidpsHub.keyLabel(row ? row.key : "") || fallback;
}
// The tour's windows as they look with the made-up fight in them, copied (canvases too) for the
// intro to move, each where it opens: all drawn at once first, so a window placed beside another
// (besideMeter) is placed by that one's real width even when neither is open. One that isn't open
// and still lands on another moves beside it (as on opening it).
function introCopies(tour) {
  const keep = {live: ui.live, cleared: ui.cleared}, closed = tour.map(w => w.el.classList.contains("closed"));
  ui.live = axidpsIntro.feed(); ui.cleared = false; ui.introFeed = true;
  try {
    for (const w of tour) {
      w.el.classList.remove("closed");
      w.drawn = undefined;
      w.def.render(w); fitWidth(w); paintIcons(w.el);
    }
    const placed = [];
    return tour.map(w => {
      const stays = isOpen(w);
      let r = rectOf(w);
      const moved = !stays && axidpsHub.openSpot(r, placed, ui.zones, ui.screen);
      if (moved) r = Object.assign({}, r, {x: moved[0], y: moved[1]});
      placed.push(r);
      const c = w.el.cloneNode(true);
      const from = w.el.querySelectorAll("canvas"), to = c.querySelectorAll("canvas");
      from.forEach((cv, i) => { if (to[i] && cv.width && cv.height) to[i].getContext("2d").drawImage(cv, 0, 0); });
      c.classList.add("iwin");
      c.removeAttribute("data-id");
      return {id: w.id, el: c, x: Math.round(r.x), y: Math.round(r.y), w: Math.ceil(r.w), h: Math.ceil(r.h), stays};
    });
  } finally {
    tour.forEach((w, i) => { if (closed[i]) w.el.classList.add("closed"); w.drawn = undefined; });
    ui.live = keep.live; ui.cleared = keep.cleared; ui.introFeed = false;
  }
}
function startIntro() {
  if (ui.intro || ui.editing) return;
  if (isOpen(hub)) setOpen(hub, false);
  if (introTimer) { clearTimeout(introTimer); introTimer = 0; } // after the hub: closing it arms one
  const tour = introCopies(INTRO_TOUR.map(id => wins.find(w => w.id === id)).filter(Boolean));
  ui.intro = {timer: 0, t0: 0, at: null};
  renderAll();
  const root = intro.body.querySelector(".intro"), box = root.querySelector(".iwins");
  box.innerHTML = "";
  const [sw, sh] = ui.screen;
  intro.el.style.width = Math.min(sw, ATLAS) + "px";
  intro.el.style.height = Math.min(sh, ATLAS) + "px";
  const parts = tour.map(t => {
    const ghost = document.createElement("div"); ghost.className = "ighost";
    const cap = introCap(axidpsIntro.CAPTIONS[t.id]);
    box.append(t.el, ghost, cap);
    t.cap = [Math.ceil(cap.offsetWidth), Math.ceil(cap.offsetHeight)];
    return {el: t.el, ghost, cap};
  });
  const button = introCap(axidpsIntro.BUTTON);
  box.append(button);
  const slot = launcherSlot();
  const plan = axidpsIntro.layout({screen: ui.screen, slot: [slot.g[0], slot.g[1], slot.glyph],
    button: [Math.ceil(button.offsetWidth), Math.ceil(button.offsetHeight)],
    wins: tour.map(t => ({id: t.id, x: t.x, y: t.y, w: t.w, h: t.h, stays: t.stays, cap: t.cap}))});
  const sched = axidpsIntro.schedule(plan);
  intro.el.style.width = plan.stage.w + "px";
  intro.el.style.height = plan.stage.h + "px";
  plan.wins.forEach((w, i) => { parts[i].el.style.left = w.x + "px"; parts[i].el.style.top = w.y + "px"; });
  plan.wins.forEach((w, i) => { parts[i].cap.style.left = w.capAt[0] + "px"; parts[i].cap.style.top = w.capAt[1] + "px"; });
  button.style.left = plan.buttonAt[0] + "px"; button.style.top = plan.buttonAt[1] + "px";
  const accent = root.querySelector(".logo.accent"), rest = root.querySelector(".logo.rest");
  accent.width = accent.height = plan.big;
  paintLauncher(accent, true, false, [T("accent-hi"), T("accent")]);
  paintLauncher(rest, false, false);
  const halo = root.querySelector(".halo"), word = root.querySelector(".word"), ring = root.querySelector(".ring"), skip = root.querySelector(".skip");
  const H = plan.halo * 2;
  Object.assign(halo.style, {width: H + "px", height: H + "px", left: plan.centre[0] - plan.halo + "px", top: plan.centre[1] - plan.halo + "px"});
  Object.assign(word.style, {left: plan.centre[0] - 300 + "px", top: plan.centre[1] + plan.big * 0.62 + "px"});
  Object.assign(ring.style, {left: plan.slot.c[0] - 16 + "px", top: plan.slot.c[1] - 16 + "px"});
  Object.assign(skip.style, {left: plan.centre[0] - 300 + "px", top: plan.centre[1] + plan.big * 0.62 + 80 + "px"});
  const px = n => Math.round(n * 10) / 10 + "px";
  const put = (el, st) => { for (const k in st) if (el.style[k] !== st[k]) el.style[k] = st[k]; };
  const apply = f => {
    const {logo} = f;
    const at = n => `translate(${px(logo.x - logo.size / 2)}, ${px(logo.y - logo.size / 2)}) scale(${(logo.size / n).toFixed(4)})`;
    put(accent, {transform: at(plan.big), opacity: (logo.opacity * logo.accent).toFixed(3)});
    put(rest, {transform: at(32), opacity: (logo.opacity * (1 - logo.accent)).toFixed(3)});
    put(halo, {opacity: f.halo.opacity.toFixed(3), transform: `scale(${f.halo.scale.toFixed(4)})`});
    put(word, {opacity: f.word.opacity.toFixed(3), transform: `translateY(${px(f.word.dy)})`});
    f.wins.forEach((m, i) => {
      const p = parts[i], g = m.ghost;
      put(p.ghost, g ? {display: "block", left: px(g.x), top: px(g.y), width: px(g.w), height: px(g.h), borderRadius: px(g.r),
        opacity: g.opacity.toFixed(3)} : {display: "none"});
      put(p.el, {opacity: m.win.opacity.toFixed(3), transform: m.win.scale === 1 ? "none" : `scale(${m.win.scale.toFixed(4)})`,
        filter: m.win.blur > 0.05 ? `blur(${m.win.blur.toFixed(2)}px)` : "none", visibility: m.win.opacity > 0 ? "visible" : "hidden"});
      put(p.cap, {opacity: f.caps[i].opacity.toFixed(3), transform: `translateY(${px(f.caps[i].dy)})`,
        visibility: f.caps[i].opacity > 0 ? "visible" : "hidden"});
    });
    put(skip, {opacity: f.skip.opacity.toFixed(3)});
    put(ring, {opacity: f.ring.opacity.toFixed(3), transform: `scale(${f.ring.scale.toFixed(4)})`});
    put(button, {opacity: f.button.opacity.toFixed(3), transform: `translateY(${px(f.button.dy)})`,
      visibility: f.button.opacity > 0 ? "visible" : "hidden"});
  };
  apply(axidpsIntro.frame(plan, sched, 0));
  // ~60 frames a second, on a timer: each one is a big window read back and sent to the game, so
  // not as fast as the host can go (and Servo slows requestAnimationFrame down for callbacks that
  // skip a frame).
  const step = () => {
    if (!ui.intro) return;
    const now = performance.now();
    if (!ui.intro.t0) ui.intro.t0 = now;
    // `at`: held on one moment (screenshots, tools/overlay-fake-dll.py).
    const f = axidpsIntro.frame(plan, sched, ui.intro.at != null ? ui.intro.at : now - ui.intro.t0);
    apply(f);
    // Finished (not skipped): it counts as seen, then Arrange opens so a new player can place the
    // windows. Ending first matters: entering Arrange ends a running tour unseen.
    // Not in combat: the player is busy, and Arrange would take the mouse.
    if (f.done) {
      endIntro({seen: true});
      if (axidpsIntro.arrangeAtEnd(ui.combat)) { ui.arrangeHint = true; requestEdit(true); }
      return;
    }
    ui.intro.timer = setTimeout(step, Math.max(1, 16 - (performance.now() - now)));
  };
  ui.intro.timer = setTimeout(step, 0);
}
// Over: the windows come back as they were. It counts as seen (and isn't shown again by itself)
// only when `seen`: the tour finished, the player skipped it on purpose, or opened a window after
// its first moments. Opening the map or Arrange (or a window in its first moments) ends it unseen,
// so it runs again. A second call does nothing.
function endIntro({seen}) {
  if (introTimer) { clearTimeout(introTimer); introTimer = 0; }
  if (!ui.intro) return;
  if (seen && saved.introVersion !== axidpsIntro.VERSION) { saved.introVersion = axidpsIntro.VERSION; save(); }
  clearTimeout(ui.intro.timer);
  ui.intro = null;
  intro.body.querySelector(".iwins").innerHTML = "";
  for (const w of wins) if (INTRO_TOUR.includes(w.id)) w.drawn = undefined;
  renderAll();
}
// A click or Esc skips the tour on purpose, but not in its first moments (the click that opened
// the game, a stray Esc): those are ignored.
function skipIntro() {
  if (!ui.intro) return;
  if (introAt() < axidpsIntro.SKIP_AFTER) return;
  endIntro({seen: true});
}
// How far into the running tour we are, ms (0 when none runs).
function introAt() {
  if (!ui.intro) return 0;
  return ui.intro.at != null ? ui.intro.at : ui.intro.t0 ? performance.now() - ui.intro.t0 : 0;
}
// When the tour is due (axidpsIntro.due), it starts a moment after the player is in the world
// with nothing else going on (axidpsIntro.mayArm: no map, Arrange, hub or fight). Anything of
// those before it fires cancels it; it arms again once they're over.
let introTimer = 0;
function introMayArm() {
  return axidpsIntro.mayArm({due: axidpsIntro.due(saved.introVersion, false), inWorld: ui.inWorld,
    mapOpen: ui.mapOpen, editing: ui.editing, running: !!ui.intro, hubOpen: isOpen(hub), combat: ui.combat});
}
function introWhenReady() {
  if (!introMayArm()) {
    if (introTimer) { clearTimeout(introTimer); introTimer = 0; }
    return;
  }
  if (!introTimer) introTimer = setTimeout(() => { introTimer = 0; if (introMayArm()) startIntro(); }, 2500);
}

// ---- host calls ----------------------------------------------------------------------------

applyTheme();

window.axidps = {
  // Core's combat feed (axidps-combat.json), for `combat` plugins only; `null` when it's gone.
  combat(d) { pluginHost.combat(d); },
  // The player's pose (the DLL's MumbleLink copy), for `position` plugins only.
  pose(p) { pluginHost.pose(p); },
  // What the game is doing (map, mode, combat; no positions), for `game` plugins only.
  game(g) {
    pluginHost.game(g);
    const wv = axidpsWinOpts.inWvw(g);
    if (wv !== null && wv !== ui.inWvw) { ui.inWvw = wv; renderAll(); }
    const pv = axidpsWinOpts.inPvp(g);
    if (pv !== null && pv !== ui.inPvp) { ui.inPvp = pv; renderAll(); }
    const gm = axidpsWinOpts.gameMode(g);
    if (gm !== null) ui.mode = gm;
    profileAuto();
    const m = !!(g && g.map_open);
    if (m !== ui.mapOpen) { ui.mapOpen = m; if (m && ui.intro) endIntro({seen: false}); renderAll(); }
    ui.combat = !!(g && g.combat);
    ui.inWorld = !!(g && g.in_world);
    introWhenReady();
  },
  // The player's build (the DLL's copy; null without a character), for `build` plugins only.
  build(b) { pluginHost.build(b); },
  update(feed) {
    // Where core saves the .zevtc logs right now (the Logs page shows it and Open folder opens it).
    if (feed && typeof feed.log_dir === "string") ui.logDirCore = feed.log_dir;
    // The extra meters go to the windows that asked for them, not to plugins or the history.
    const meters = feed && feed.meters;
    if (meters) delete feed.meters;
    // The last fight stays up until a new one has numbers of its own (hold.js).
    const d = hold.view(feed);
    counts.update(meters, d);
    // A past fight (the fight picker) is shown in every window but is not part of the history.
    const past = !!(d && d.past != null), was = ui.live && ui.live.past != null ? ui.live.past : null;
    const fightStart = !past && d && d.state === "fight" && !(ui.live && was == null && ui.live.state === "fight");
    if (fightStart || (past ? d.past : null) !== was) chartGen++;
    if (!past) spanHistory.push(d);
    if (ui.cleared && fightStart) ui.cleared = false;
    ui.live = d;
    if (past && d.past === saved.past) ui.pastSeen = true;
    if (axidpsFights.stale(d, saved.past == null ? null : saved.past, ui.pastSeen)) {
      saved.past = null; ui.pastSeen = false; saveNow();
    }
    profileAuto();
    renderLive();
  },
  restore(s) {
    let migrated = false;
    if (s && s.v === 1) {
      // Fight, Timeline and Healing were bundled plugins: their saved keys move back to these ids.
      const before = JSON.stringify(s);
      pluginHost.migrateSaved(s);
      migrated = JSON.stringify(s) !== before;
      const t = THEMES.find(x => x.id === s.theme) || THEMES[0];
      saved = {v: 1, pos: s.pos || {}, open: s.open || {}, cfg: s.cfg || {}, theme: savedThemeId(s.theme),
        opacity: s.opacity ?? t.look[0], blur: s.blur ?? t.look[1], core: s.core || {}, app: s.app || {},
        tables: Array.isArray(s.tables) ? s.tables : [], custom: s.custom, hideZones: !!s.hideZones, compact: !!s.compact,
        textSize: axidpsText.size(s.textSize),
        plugins: s.plugins && typeof s.plugins === "object" && !Array.isArray(s.plugins) ? s.plugins : {},
        pwin: s.pwin && typeof s.pwin === "object" && !Array.isArray(s.pwin) ? s.pwin : {},
        dev: s.dev === true, devtools: s.devtools === true, storeAutoUpdate: s.storeAutoUpdate !== false,
        // Kept so core's combat feed doesn't blink off; plugin-host syncs it as plugins load.
        combat_feed: s.combat_feed === true, position_feed: s.position_feed === true,
        // Kept so core's extra meters don't restart; syncMeters follows the open windows.
        meters: Array.isArray(s.meters) ? axidpsCounts.MODES.map(([m]) => m).filter(m => m && s.meters.includes(m)) : [],
        merge: s.merge === true, groups: Array.isArray(s.groups) ? s.groups : [],
        snapGap: Number.isFinite(s.snapGap) ? s.snapGap : 6, fightAt: s.fightAt === "title" ? "title" : "foot",
        titles: s.titles !== false, titleSize: axidpsText.size(s.titleSize),
        titleAlign: TITLE_ALIGN.some(([k]) => k === s.titleAlign) ? s.titleAlign : "left",
        headAlign: HEAD_ALIGN.some(([k]) => k === s.headAlign) ? s.headAlign : "right",
        corners: CORNERS.some(([k]) => k === s.corners) ? s.corners : "theme",
        rowBars: s.rowBars && typeof s.rowBars === "object" && !Array.isArray(s.rowBars)
          ? Object.fromEntries(Object.entries(s.rowBars).filter(([, v]) => ROW_BARS.some(([k]) => k === v))) : {},
        width: s.width && typeof s.width === "object" && !Array.isArray(s.width) ? s.width : {},
        noFight: s.noFight && typeof s.noFight === "object" && !Array.isArray(s.noFight) ? s.noFight : {},
        names: axidpsCustom.normalizeNames(s.names, k => renamable(wins.find(x => x.key === k))),
        win: normalizeWin(s.win), dragFree: s.dragFree === true, dragDetails: s.dragDetails === true,
        mapHide: s.mapHide !== false, pvpHide: s.pvpHide === true, trailClear: s.trailClear !== false,
        detailAt: DETAIL_AT.some(([k]) => k === s.detailAt) ? s.detailAt : "beside",
        noticeAt: axidpsHub.NOTICE_AT.some(([k]) => k === s.noticeAt) ? s.noticeAt : "top",
        clickKeys: CLICK_KEYS.some(([k]) => k === s.clickKeys) ? s.clickKeys : "",
        detailPos: Array.isArray(s.detailPos) && s.detailPos.length === 2 && s.detailPos.every(Number.isFinite) ? s.detailPos : undefined,
        profiles: normalizeProfiles(s.profiles), profile: typeof s.profile === "string" ? s.profile : "",
        profileHome: typeof s.profileHome === "string" ? s.profileHome : "", profileAuto: s.profileAuto === true,
        clashOk: Array.isArray(s.clashOk) ? s.clashOk.filter(k => typeof k === "string") : [],
        hubPage: axidpsHub.homePage(s.hubPage),
        // The store's section last open: Plugins, Cursors or Themes (Get more themes / cursors).
        storeSection: ["plugins", "cursors", "themes"].includes(s.storeSection) ? s.storeSection : "plugins",
        // The Marketplace's order: the most popular first, or the newest.
        storeSort: s.storeSort === "newest" ? "newest" : "popular",
        myThemes: s.myThemes && typeof s.myThemes === "object" && !Array.isArray(s.myThemes)
          ? Object.fromEntries(Object.entries(s.myThemes).filter(([, v]) => v && typeof v === "object" && !Array.isArray(v))) : {},
        // The first-run intro: the version of the tour the player last saw (0: none). The old
        // introSeen: true counts as version 1, so the current tour shows once.
        introVersion: Number.isFinite(s.introVersion) ? s.introVersion : s.introSeen === true ? 1 : 0,
        rows: s.rows ?? Math.max(15, ...Object.values(s.cfg || {}).map(c => (c && c.maxRows) || 0))};
      // Notifications and hotkeys (were dropped here, so they went back to their defaults each start).
      Object.assign(saved, pluginHost.savedPluginPrefs(s));
      if (saved.pluginVolume === undefined) delete saved.pluginVolume;
    }
    // A fresh install (nothing saved): the intro is due, and stays due until it has run.
    if (!(s && s.v === 1)) { saved.introVersion = 0; migrated = true; }
    // Details was a window of its own, saved open and placed: now it opens only from a click.
    if (saved.open.details !== undefined || saved.pos.details) {
      delete saved.open.details; delete saved.pos.details; migrated = true;
    }
    // Pinned Details last until AxiDPS closes: none come back, nor their views.
    for (const k of Object.keys(saved.cfg)) if (k.startsWith("details:")) delete saved.cfg[k];
    saved.pins = [];
    // The old fixed tables become custom windows once (saved.custom absent).
    if (saved.custom === undefined && axidpsCustom.migrateTables(saved)) migrated = true;
    saved.custom = axidpsCustom.normalizeAll(saved.custom);
    // The hub opens where it was last time, unless it's open already or has been used this run.
    if (hub.nav && !hub.nav.back.length && !isOpen(hub)) hub.nav = axidpsHub.navStart(saved.hubPage);
    syncCustom();
    applyTheme();
    pluginHost.refresh();
    renderAll();
    if (migrated) save();
  },
  // The plugin list (host, after restore and after each `{"plugins":"scan"}`).
  plugins(list) {
    refit();
    pluginHost.setList(list);
    // Once per run, with the plugin windows known: Hide in PvP matches becomes a profile.
    if (!ui.pvpMigrated) { ui.pvpMigrated = true; migratePvp(); }
    // A pack theme in use: its pack turned off, removed or back.
    const now = axidpsThemes.resolveTheme(saved.theme, pluginHost.list, packFontList, myThemeList);
    if (JSON.stringify(now) !== JSON.stringify(theme)) { applyTheme(); renderAll(); }
  },
  // The enabled packs' fonts (host: right after each plugin list; the preview: /_fonts.json):
  // [{plugin, family: "axp-<pluginId>-<Family>", data: a data: URL}], as @font-face rules in one
  // <style id="pack-fonts">, replaced each time. The theme is applied again with them.
  packFonts(fonts) {
    packFontList = axidpsThemes.checkFonts(fonts);
    packFontGen++;
    let st = document.getElementById("pack-fonts");
    if (!st) {
      st = document.createElement("style");
      st.id = "pack-fonts";
      document.head.appendChild(st);
    }
    st.textContent = axidpsThemes.fontFaceCss(packFontList);
    applyTheme();
    renderAll();
  },
  // The Store tab's list and state (host: on start, after each fetch, install or uninstall).
  store(payload) {
    mediaSync(payload);
    pluginHost.setStore(payload);
    pubLive();
    renderAll();
  },
  // One store media item the page asked for ({id, key, data | text | error}).
  storeMedia(r) { mediaAnswer(r); },
  // The host's answer to {store: {filesSize: id}}: {id, size}, size null with no folder.
  storeFilesSize(r) { pluginHost.storeFilesSize(r); },
  // The Cursors plugin's state (host: on start, when the folder or the game's cursors change,
  // and in answer to the plugin): only built-in frames with the `cursors` permission hear it.
  cursors(payload) {
    pluginHost.cursorsState(payload);
  },
  // A player plugin's files changed (host, developer mode): reload its frames.
  pluginChanged(id) {
    pluginHost.changed(String(id));
  },
  // Where the game's own UI is on screen (host, from MumbleLink; empty when not known).
  // The launcher's self-update status (host, from update-status.json; null when there is none).
  updateStatus(u) {
    ui.update = u && typeof u === "object" ? u : null;
    renderAll();
  },
  // Addons stopping ours and those the DLL turns off at the next start (host; {on, off, can}).
  clash(st) {
    const s = typeof st === "number" ? {on: st} : (st || {});
    const c = {on: Number(s.on) >>> 0, off: Number(s.off) >>> 0, can: s.can === true};
    if (c.on === ui.clash.on && c.off === ui.clash.off && c.can === ui.clash.can) return;
    ui.clash = c;
    renderAll();
  },
  // arcdps and its plugins in the game folder, and their switches (host; see axidpsHub.addonRows).
  addons(st) {
    ui.addons = st && typeof st === "object" ? st : null;
    renderAll();
  },
  gameui(z) {
    ui.zones = Array.isArray(z) ? z : [];
    renderAll();
  },
  // The game's frame rate, ping and server tick rate over the last second (host, from the DLL).
  perf(p) {
    if (!p || typeof p !== "object") return;
    const n = v => (Number.isFinite(v) && v >= 0 ? Math.round(v) : 0);
    pluginHost.perf({fps: n(p.fps), ping: n(p.ping), tick_rate: n(p.tick_rate)});
  },
  screen(w, h) {
    if (w > 0 && h > 0) ui.screen = [w, h];
    renderAll();
  },
  edit(on) {
    if (on && ui.intro) endIntro({seen: false});
    ui.editing = !!on;
    if (!on) {
      ui.arrangeHint = false;
      if (mdrag) endPreview();
      onPullEnd();
      // Entered from the hub's button: the hub comes back, on the page it was on (once).
      if (ui.fromHub) ui.session.hub = true;
    }
    if (!on || !ui.editing) ui.fromHub = false;
    if ((ui.editSeq & 1) !== (on ? 1 : 0)) ui.editSeq++; // follow the DLL (Esc, hotkey)
    renderAll();
    // A character or mode change while arranging applies now.
    if (!on) profileAuto();
    // Arrange over: a tour waiting for it may start now.
    if (!on) introWhenReady();
  },
  // `name` is the window's id (a plugin window's alias); its position is saved under its key.
  moved(name, x, y) {
    const w = wins.find(v => v.id === name);
    if (w === hub) return hubDropped(x, y);
    if (w && w.def.pinned) {
      // A pinned Details stays where it is dropped (it never joins other windows).
      const p = pinOf(w);
      if (p) p.pos = [Math.round(x), Math.round(y)];
      save(); renderAll();
      return;
    }
    if (w && w.id === "details") {
      // Stays there while open; Where I last put it opens it there next time too.
      ui.detailMoved = [Math.round(x), Math.round(y)];
      saved.detailPos = ui.detailMoved.slice();
      save(); renderAll();
      return;
    }
    saved.pos[w ? w.key : name] = [Math.round(x), Math.round(y)];
    if (w && w.grab) w.grab = null;
    if (mpull && mpull.torn) mpull = null;
    if (!mdrag && !sawDragging) dockOnDrop(w); // a DLL that never says where the drag is
    onDropped(w); // dropped into an open slot: merged (saves)
    save();
    renderAll();
  },
  // Edit mode, while the DLL drags a window: where it is now, and the grab point inside it.
  dragging(name, x, y, gx, gy) { sawDragging = true; onDragging(name, x, y, gx, gy); },
  // A pull on a merged window: the pointer, window-local; pullEnd at the release.
  pull(name, x, y) { onPull(name, x, y); },
  pullEnd() { onPullEnd(); },
  // Alt+Shift+M (DLL): the hub opens or closes, as the axidps button does (not while arranging).
  hub() {
    if (!ui.editing) setOpen(hub, !isOpen(hub));
  },
  // A click outside the hub, or Esc (the DLL's modal handling). While the name field has focus Esc
  // arrives as a key instead; a click outside then only ends the typing.
  dismiss() {
    if (ui.intro) { skipIntro(); return; }
    if (ui.text) { endText(true); return; }
    if (ted && (ted.state.text || ted.state.pick)) { tedAct({kind: "blur"}); return; }
    if (hub.popOpen) { hub.popOpen = null; renderAll(); return; }
    if (hub.ask) { const a = hub.ask; hub.ask = null; renderAll(); if (a.cancel) a.cancel(); return; }
    // The player is in the browser entering the sign-in code: a click outside the hub leaves it running.
    if (ui.pub && !pubSigningIn()) { pubClose(); return; }
    if (hub.shotView) { hub.shotView = false; renderAll(); return; }
    // A plugin page: Esc goes back to the list (a click outside the hub does too; the DLL sends both as this).
    if (hub.storeOpen && hub.nav && /^store:/.test(hub.nav.page) && !ui.popout && isOpen(hub)) { closePluginPage(hub); return; }
    if (ui.session.hub) setOpen(hub, false);
  },
  // A key for the focused name field (DLL, while the page reports text_focus).
  key(k) {
    if (ui.text && ui.text.plugin) { pluginHost.key(k); return; }
    if (!ui.text && hubKey(k)) return;
    textKey(k);
  },
  // A plugin hotkey was pressed (DLL), the key pressed while the hub waited for one (null: Esc),
  // and whether the DLL watches for plugin hotkeys.
  hotkey(k) { pluginHost.hotkey(k); },
  hotkeySet(k) {
    const said = pluginHost.hotkeySet(k);
    if (!said) return;
    if (said.keep) hubToast("The hub's key can move but always has one");
    else if (said.hubKey) hubToast(`${axidpsHub.keyLabel(said.hubKey)} opens the hub; pick another`);
    else if (said.taken) hubToast(`${axidpsHub.keyLabel(said.key)} was taken off “${said.taken}”`);
  },
  hotkeysCan(can) { pluginHost.hotkeysCan(can); },
  // Whether the DLL takes axidps's own keys (hub, hide, move) from the Hotkeys page.
  ownKeysCan(can) { pluginHost.ownKeysCan(can); },
  // The GW2 API keys' state (never a key), and the answer to a plugin's token ask. A key just
  // added takes the typed name with it.
  gw2key(st) {
    ui.gw2key = st && typeof st === "object" ? st : null;
    if (ui.gw2key && ui.gw2key.added != null) ui.gw2name = "";
    ui.gw2busy = false; renderAll();
  },
  gw2token(n, token, error) { pluginHost.gw2token(n, token, error); },
  // The host's answer to Paste folder: the folder for logs, or why the clipboard's isn't one.
  logDirPasted(dir, why) {
    if (typeof dir === "string" && dir) {
      saved.core = Object.assign({}, saved.core, {log_dir: dir});
      ui.logDirMsg = "";
      save();
    } else ui.logDirMsg = typeof why === "string" && why ? why : "That isn't a folder AxiDPS can use.";
    renderAll();
  },
  // The host's answers to Options > Profiles' Export (copied or not) and Import (the clipboard's text).
  // A theme's Copy code (ui.copyFor "theme") comes back here too.
  profileCopied(ok) {
    const fail = "Couldn't copy to the clipboard. Try again.";
    // The Publish sheet's code: the player can still read it off the sheet.
    if (ui.copyFor === "publish") { ui.copyFor = ""; return; }
    if (ui.copyFor === "theme") ui.thMsg = ok ? "Theme code copied." : fail;
    else ui.pfMsg = ok ? "Copied. Send it to someone, they press Import." : fail;
    ui.copyFor = "";
    renderAll();
  },
  // My themes ([{file, problems}]): at page load and after each change. The theme in use is
  // applied again if it changed; a theme just made opens in the editor once it's here.
  myThemes(list) {
    myThemeList = Array.isArray(list) ? list.filter(m => m && typeof m === "object" && m.file && typeof m.file === "object") : [];
    // The theme open in the editor was removed outside AxiDPS: close it, so leaving doesn't make the file again.
    if (ted && !myThemeList.some(m => String(m.file.id) === ted.id)) {
      tedSave.cancel();
      delete tedLastSent[ted.id];
      ted = null;
      if (hub.nav && axidpsHub.pageKind(hub.nav.page).kind === "theme") hubGo(hub, "appearance");
    }
    // Saves the host hasn't echoed yet stay over its older files.
    const merged = TE.mergeSent(myThemeList, tedLastSent);
    myThemeList = merged.list;
    tedLastSent = merged.sent;
    // The theme open in the editor is as the editor has it (a later change may not be saved yet).
    if (ted) tedKeep(ted.state.file);
    const now = axidpsThemes.resolveTheme(saved.theme, pluginHost.list, packFontList, myThemeList);
    if (JSON.stringify(now) !== JSON.stringify(theme)) applyTheme();
    const next = ui.thOpenNext;
    if (next && myThemeList.some(m => m.file.id === next)) { ui.thOpenNext = null; openThemeEditor(next); }
    renderAll();
  },
  // Save file…: {ok: true} | {cancelled: true} | {error: "<plain words>"} (true/false from older hosts).
  themeFileSaved(r) {
    ui.thBusy = false;
    if (r === true || (r && r.ok === true)) ui.thMsg = "Saved.";
    else if (r && typeof r.error === "string") ui.thMsg = r.error;
    renderAll();
  },
  // A My theme the host couldn't write (the list that follows still has the older file).
  myThemeSaveFailed(id, msg) {
    const key = String(id);
    delete tedLastSent[key];
    const m = myThemeList.find(x => String(x.file.id) === key);
    const label = (ted && ted.id === key ? ted.state.file.label : m && m.file.label) || key;
    ui.thMsg = `Couldn't save ${label}.`;
    if (typeof msg === "string" && msg) console.warn(`my theme ${key}: ${msg}`);
    renderAll();
  },
  // Import theme…'s Open a file…: {text} | {error} | {cancelled: true}.
  themeFileOpened(r) {
    ui.thBusy = false;
    renderAll();
    if (!r || typeof r !== "object" || r.cancelled) return;
    if (typeof r.error === "string") { importTheme(r.error); return; }
    importedTheme(TE.fromFileText(r.text));
  },
  // Import theme…'s Paste a code: the clipboard's text, or null.
  themePasted(text) {
    if (typeof text !== "string" || !text.trim()) {
      importTheme("AxiDPS couldn't find a theme code on the clipboard. Copy one, then press Paste a code.");
      return;
    }
    importedTheme(TE.fromCode(text));
  },
  profilePasted(text) { importProfile(text); },
  // Who is signed in to GitHub ({login} | null), at the Accounts page's ask, after a sign-out and
  // after each publish run.
  github(st) {
    ui.ghLogin = st && typeof st.login === "string" ? st.login : null;
    if (ui.ghLogin) ui.ghMsg = "";
    renderAll();
  },
  // A publish run's progress ({theme, step, done, code, error, outcome}); the outcome comes last.
  publish(msg) { pubReport(msg); },
  // The Marketplace's look at a first version's pull request ({plugin, state, checked, problems}).
  publishCheck(r) { pubChecked(r); },
  // The host's answer to a plugin's copy to the clipboard.
  copied(n, ok) { pluginHost.copied(n, ok); },
  // The host's answers to plugins' files asks (and download progress) and world layer sets.
  files(n, ok, err) { pluginHost.files(n, ok, err); },
  filesProgress(n, got, total) { pluginHost.filesProgress(n, got, total); },
  layer(n, ok, err) { pluginHost.layer(n, ok, err); },
  // The v1 meter position from the DLL's ini, used only if the layout has none yet.
  legacy(x, y) {
    if (!saved.pos.meter) { saved.pos.meter = [Math.round(x), Math.round(y)]; save(); renderAll(); }
  },
};
pluginHost.init({hosted: HOSTED, test: TEST, defineWindow, removeWindow, wins, saved: () => saved, ui, toHost, besideMeter, worldSheet,
  posOf, save, saveNow, renderAll, scheduleReport, look: lookOf, fixedSize, winLook: pluginWinLook, feed: feedView, isOpen, setOpen: (w, on) => setOpen(w, on, "auto"), setPopup, popupState, besideWin, confirm: hubConfirm, removed: packRemoved,
  openStore: sec => { saved.storeSection = sec; save(); hubGo(hub, "store"); },
  hubPage: id => hubPageEl(hub.body, id).querySelector(".hframe"), toast: showToast, notice: hubToast, typing: pluginTyping,
  openPage: openPluginHubPage, packFonts: f => window.axidps.packFonts(f)});
renderAll();

// index.html?demo: sample data, for working on the page without a game (?demo&edit: edit mode).
const DEMO = window.AXIDPS_DEMO || location.search;
// ?demo: a made-up Cursors state (shapes drawn here; no real cursor images): eleven sets, the
// chosen one a full pack with three pointer colours.
function sampleCursors() {
  const draw = (fn, fill) => {
    const c = document.createElement("canvas");
    c.width = c.height = 32;
    const g = c.getContext("2d");
    g.fillStyle = fill;
    g.strokeStyle = "#000";
    g.lineWidth = 2;
    g.beginPath();
    fn(g);
    g.fill();
    g.stroke();
    return c.toDataURL("image/png");
  };
  const arrow = g => { g.moveTo(3, 3); g.lineTo(3, 26); g.lineTo(10, 20); g.lineTo(18, 28); g.lineTo(22, 25); g.lineTo(15, 17); g.lineTo(24, 17); g.closePath(); };
  const ring = g => { g.arc(16, 16, 10, 0, Math.PI * 2); };
  const box = g => { g.rect(6, 6, 20, 20); };
  const sword = g => { g.moveTo(4, 4); g.lineTo(10, 4); g.lineTo(26, 20); g.lineTo(20, 26); g.lineTo(4, 10); g.closePath(); };
  const bubble = g => { g.ellipse(16, 13, 12, 9, 0, 0, Math.PI * 2); g.moveTo(10, 20); g.lineTo(8, 29); g.lineTo(16, 21); };
  const names = ["Pointer", "Attack", "Interact", "Talk", "Inspect", "Spirit", "Friendly", "Interact off", "Text",
    "Resize left-right", "Resize up-down", "Resize diagonal NE-SW", "Resize diagonal NW-SE", "Hand", "Grab", "Grab off",
    "Target", "Target off", "Spirit blue", "Rotate", "Rotate friendly", "Split", "Brush", "Dropper"];
  const shapeOf = n => n === "Pointer" ? arrow : n === "Attack" ? sword : n === "Talk" ? bubble : /Resize|Text|Split/.test(n) ? box : ring;
  // The game's own: grey, three not seen yet on this install.
  const game = names.map((n, i) => i >= 21 ? null : draw(shapeOf(n), "#d0d0d0"));
  const card = col => [draw(arrow, col), draw(sword, col), draw(bubble, col)];
  const pack = (id, name, col, covers, colours) => ({id, name, kind: "pack", covers, pointerOnly: false, colours, card: card(col)});
  const sets = [
    {id: "game", name: "Game's own", kind: "game", covers: 0, pointerOnly: false, colours: 0, card: [game[0], game[1], game[3]]},
    pack("example.tyria-cursors", "Tyria cursors", "#e2b84a", 24, 3),
    {id: "example.ring-cursors", name: "Ring cursors", kind: "pack", covers: 1, pointerOnly: true, colours: 4,
      card: [draw(ring, "#3fc1b0"), game[1], game[3]]},
    {id: "folder:My cursors", name: "My cursors", kind: "folder", covers: 9, pointerOnly: false, colours: 0, card: card("#c07de0")},
    pack("example.ember", "Ember", "#e06c4a", 24, 0), pack("example.frost", "Frost", "#7ac8f0", 24, 0),
    pack("example.jade", "Jade", "#5fcf86", 20, 0), pack("example.mono", "Mono", "#f0f0f0", 24, 0),
    pack("example.night", "Night", "#6a78c8", 18, 0), pack("example.royal", "Royal", "#9a6cf0", 22, 2),
    pack("example.sunset", "Sunset", "#f09a5a", 12, 0)];
  const gold = "#e2b84a";
  const colours = [["standard", "Standard", gold], ["white", "White", "#f4f4f4"], ["blue", "Blue", "#5a9af0"]]
    .map(([key, label, c]) => ({key, label, thumb: draw(arrow, c)}));
  // The demo has no host: picking another card changes only the page's settings, not `chosen`.
  const cursors = names.map(n => ({name: n, thumb: n === "Pointer" ? colours[0].thumb : draw(shapeOf(n), gold), own: true}));
  return {sets, chosen: {id: "example.tyria-cursors", colours, colour: "standard", cursors}, game,
    problems: {Brush: "file missing"}, cc: {found: true, enabled: false}, report: null};
}

if (DEMO.includes("demo")) {
  // The demo's host for My themes, the clipboard and theme files: kept in memory, answered a little
  // late like the real one, so the whole flow can be clicked through in the browser.
  if (!HOSTED) {
    let mine = [], clip = "", fileText = "";
    const later = fn => setTimeout(fn, 30);
    const list = () => mine.map(file => {
      const r = axidpsThemeCheck.check(JSON.stringify(file), []);
      return {file, problems: r.ok ? [] : r.problems};
    });
    demoHost = m => {
      if (m.myTheme && typeof m.myTheme === "object") {
        const {save: f, remove: id} = m.myTheme;
        if (f) { const i = mine.findIndex(x => x.id === f.id); if (i < 0) mine.push(f); else mine[i] = f; }
        if (id) mine = mine.filter(x => x.id !== id);
        later(() => axidps.myThemes(list()));
        return true;
      }
      if (typeof m.copyText === "string") { clip = m.copyText; later(() => axidps.profileCopied(true)); return true; }
      if (m.themePaste) { later(() => axidps.themePasted(clip || null)); return true; }
      if (m.profilePaste) { later(() => axidps.profilePasted(clip || null)); return true; }
      if (m.themeFile && typeof m.themeFile === "object" && m.themeFile.save) {
        fileText = JSON.stringify(m.themeFile.save, null, 2);
        later(() => axidps.themeFileSaved({ok: true}));
        return true;
      }
      if (m.themeFile === "open") { later(() => axidps.themeFileOpened(fileText ? {text: fileText} : {cancelled: true})); return true; }
      if (m.github || m.publish || m.openUrl) return demoPublish(m);
      return false;
    };
    // GitHub and publishing, made up: a sign-in code that's taken after a few seconds, steps that
    // tick off, waiting, then live in the demo's store list. &pubfail: the first upload fails.
    let login = null, timers = [], failed = !DEMO.includes("pubfail");
    const stop = () => { timers.forEach(clearTimeout); timers = []; };
    const at = (ms, fn) => timers.push(setTimeout(fn, ms));
    const demoPublish = m => {
      if (m.openUrl) return true;
      if (m.github) {
        if (m.github === "signout") login = null;
        later(() => axidps.github(login ? {login} : null));
        return true;
      }
      const p = m.publish;
      if (p === "cancel") { stop(); return true; }
      if (p && p.check) { later(() => axidps.publishCheck({plugin: p.check.plugin, state: "open", checked: false, problems: []})); return true; }
      const job = p && p.start;
      if (!job || !job.file) return true;
      stop();
      const theme = String(job.file.id), plugin = "playerone." + theme + "-theme", done = [];
      const say = (step, extra) => axidps.publish(Object.assign({theme, step, done: done.slice(), code: null, error: null, outcome: null}, extra));
      let t = 30;
      if (!login) {
        at(t, () => say("signIn", {code: {user: "WDJB-MJHT", url: "https://github.com/login/device"}}));
        t += 4000;
        at(t, () => { login = "PlayerOne"; });
      }
      const steps = ["repo", "upload"].concat(job.first ? ["marketplace"] : []);
      at(t, () => { done.push("signIn"); say(steps[0]); });
      steps.forEach((s, i) => at(t += 900, () => {
        if (s === "upload" && !failed) {
          failed = true;
          say("upload", {error: "Couldn't reach GitHub (timed out). Check you're online and try again."});
          stop();
          axidps.github({login});
          return;
        }
        done.push(s);
        if (steps[i + 1]) { say(steps[i + 1]); return; }
        const outcome = {plugin, version: job.version, pr: job.first ? 7 : null, listed: false};
        say("waiting", {outcome});
        axidps.github({login});
        // Live a little later: the store list gains the theme at this version.
        at(6000, () => {
          const st = Object.assign({state: "ok", plugins: []}, pluginHost.store);
          st.plugins = (st.plugins || []).filter(x => x.id !== plugin).concat({id: plugin, name: job.file.label || theme,
            author: login, description: "A theme from the AxiDPS theme editor", version: job.version, trust: "unverified",
            permissions: [], network: [], tags: ["theme"], contents: {windows: 0, cursors: 0, fonts: 0, themes: 1}, noCode: true});
          axidps.store(st);
        });
      }));
      return true;
    };
  }
  // &screen=2560x1440: the game's screen size (the windows' room and the hub's size follow it).
  const sz = /screen=(\d+)x(\d+)/.exec(DEMO);
  if (sz) axidps.screen(Number(sz[1]), Number(sz[2]));
  if (DEMO.includes("edit")) axidps.edit(true);
  const dt = /theme=(\w+)/.exec(DEMO);
  if (dt) pickTheme(dt[1]);
  if (DEMO.includes("hub")) ui.session.hub = true;
  const tb = /tab=(\w+)/.exec(DEMO);
  // ?demo&...&tab=plugins or &opt=addons (the old names) or &page=hotkeys: a hub page.
  hub.nav = axidpsHub.navStart();
  if (tb) hub.nav = axidpsHub.navStart(axidpsHub.pageFor(tb[1]));
  const op = /opt=(\w+)/.exec(DEMO);
  if (op) hub.nav = axidpsHub.navStart(axidpsHub.pageFor(op[1]));
  const pq = /page=([\w:.-]+)/.exec(DEMO);
  // After the demo's windows and plugins are in (a window's page needs its window).
  // A plugin's or store page may wait for the plugin list (the preview server's): ask again until
  // it's there, unless the player has gone somewhere since.
  if (pq) [0, 500, 1500, 3000, 6000, 10000].forEach(t => setTimeout(() => {
    if (t && (hub.nav.back.length || hub.nav.page === pq[1])) return;
    hub.nav = axidpsHub.navStart(pq[1]);
    renderAll();
  }, t));
  // &find=words: the settings search typed so far (its results in the sidebar); &go=1 opens the first.
  const fq = /find=([\w%+.-]+)/.exec(DEMO);
  if (fq) setTimeout(() => {
    const q = decodeURIComponent(fq[1].replace(/\+/g, " "));
    if (/go=1/.test(DEMO)) { const hit = axidpsHub.searchSettings(q, hubFindEntries(hub), 1)[0]; if (hit) hubFind(hub, hit); return; }
    hub.findQuery = q; ui.text = {id: HUB_SEARCH, value: q, caret: q.length, orig: ""}; renderAll();
  }, 50);
  // &plugson: every listed plugin turned on (the preview server lists them a moment after start);
  // &popped: then the first page with Pop out, popped.
  if (DEMO.includes("plugson") || DEMO.includes("popped")) {
    const on = () => {
      for (const p of pluginHost.list) {
        const s = (saved.plugins || {})[p && p.id];
        if (p && !p.error && !(s && s.enabled)) pluginHost.enable(p.id);
      }
      if (!DEMO.includes("popped") || ui.popout) return;
      const pg = pluginHost.hubPages(pluginHost.list, saved, {hosted: HOSTED}).find(x => x.popout && x.on);
      if (pg) popOut(pg.fullId);
    };
    [300, 1000, 2000].forEach(t => setTimeout(on, t));
  }
  // In the workbench (workbench.html): what it can offer, once the plugins are in.
  if (window.parent !== window) [500, 1500, 3000, 6000].forEach(t => setTimeout(() => {
    // Every listed plugin (the demo's sidebar lists only those a store payload has).
    const plugs = pluginHost.list.filter(p => p && typeof p === "object").map(p => ({id: String(p.id), title: String(p.name || p.id), on: true}));
    const items = axidpsHub.sidebar({plugins: plugs})
      .flatMap(s => s.items.map(i => ({id: i.id, label: i.label, group: s.title || "Hub"})));
    const winsList = windowItems().map(i => ({id: "win:" + i.id, label: i.name, group: "Windows"}));
    const store = (hub.storeRows || []).map(r => ({id: "store:" + r.id, label: r.title || r.id, group: "Store pages"}));
    window.parent.postMessage({axidpsDemo: {catalog: {pages: items.concat(winsList, store), themes: THEMES.map(t => ({id: t.id, label: t.label}))}}},
      demoTarget());
  }, t));
  ui.addonsAsked = true;
  // toasts: a few plugin notices.
  if (DEMO.includes("toasts")) {
    showToast({plugin: "Squad Timer", text: "Pull in 10 seconds", kind: "info"});
    showToast({plugin: "Tag Notes", text: "Copied the squad list", kind: "good"});
    showToast({plugin: "Log Uploader", text: "dps.report didn't answer. Trying again in a minute.", kind: "bad"});
    ui.toasts.forEach(t => { t.until += 600000; });
    syncToasts();
  }
  // opt=hotkeys: two plugins with hotkeys, one bound by its default.
  if (op && op[1] === "hotkeys") {
    pluginHost.setList([
      {id: "demo.timer", name: "Squad Timer", preview: true, permissions: [], windows: [],
        hotkeys: [{id: "start", name: "Start or stop the timer", default: "Ctrl+Shift+T"}, {id: "reset", name: "Reset the timer"}]},
      {id: "demo.tags", name: "Tag Notes", preview: true, permissions: [], windows: [],
        hotkeys: [{id: "note", name: "Add a note", default: "F7"}]}]);
    axidps.hotkeysCan(true);
    axidps.ownKeysCan(true);
    if (DEMO.includes("wait")) pluginHost.bindStart("demo.timer/reset");
  }
  // opt=addons-nexus: Nexus loading arcdps, instead of arcdps on its own.
  // ?demo&clash: Commander Tag Accessibility stopping ours (Other addons' note, the sidebar's dot).
  if (DEMO.includes("clash")) axidps.clash({on: 1, off: 0, can: true});
  const nexusDemo = /opt=addons-nexus/.test(DEMO);
  if (nexusDemo) hub.nav = axidpsHub.navStart("addons");
  axidps.addons({can: true, dir: true, error: null,
    arcdps: nexusDemo ? null : {on: true, want: true},
    nexus: nexusDemo ? {on: true, want: false, arcdps: true} : null, plugins: [
    {file: "arcdps_healing_stats.dll", on: true, want: true}, {file: "arcdps_mechanics.dll", on: true, want: false},
    {file: "arcdps_player_outline.dll", on: false, want: false}, {file: "d3d9_arcdps_sct.dll", on: false, want: true}]});
  // ?demo&...&tab=store: the Store tab with a canned list (pluginHost.sampleStore).
  if (DEMO.includes("store")) { axidps.plugins(pluginHost.sampleStoreList()); axidps.store(pluginHost.sampleStore()); }
  // ?demo&store&packs: two packs installed, Crisp Cursors (an update waiting) and Dusk Themes: no
  // sidebar entries, their … menus on the Cursors page and in Appearance.
  if (DEMO.includes("packs") && pluginHost.store) {
    const have = {"pip.crisp-cursors": {installed: "1.0.0", update: "1.1.0", version: "1.1.0"}, "ivy.dusk-themes": {installed: "1.0.0"}};
    const rows = pluginHost.store.plugins.map(r => have[r.id] ? Object.assign({}, r, have[r.id]) : r);
    axidps.store(Object.assign({}, pluginHost.store, {plugins: rows}));
    const entry = (r, extra) => Object.assign({id: r.id, name: r.name, version: "1.0.0", author: r.author, api: 2, permissions: [],
      network: [], windows: [], hotkeys: [], channels: [], gw2api: [], cursors: [], themes: [], bundled: false, trust: r.trust}, extra);
    const row = id => rows.find(r => r.id === id);
    // Kept through the preview's own plugin list, as the sample plugin is.
    pluginHost.addDemo(entry(row("pip.crisp-cursors"), {cursors: ["Pointer.cur"]}));
    pluginHost.addDemo(entry(row("ivy.dusk-themes"), {themes: row("ivy.dusk-themes").contents.themes}));
  }
  // ?demo&sample: a plugin that is on and has everything a plugin page can show (pluginHost.sampleTimer):
  // settings, a hub page with Pop out, hotkeys, an update waiting in the store, and a notice.
  if (DEMO.includes("sample")) {
    const st = pluginHost.sampleTimer();
    saved.plugins = Object.assign({}, saved.plugins, {[st.plugin.id]: {enabled: true, granted: pluginHost.grantsOf(st.plugin)}});
    pluginHost.addDemo(st.plugin);
    const store = pluginHost.store || {state: "ok", fetched: Date.now(), plugins: []};
    axidps.store(Object.assign({}, store, {plugins: store.plugins.filter(r => r.id !== st.plugin.id).concat(st.store)}));
    axidps.hotkeysCan(true);
    axidps.ownKeysCan(true);
    showToast({plugin: st.plugin.name, text: "Pull in 10 seconds", kind: "info"});
    ui.toasts.forEach(t => { t.until += 600000; });
    syncToasts();
  }
  const cs = sampleCursors();
  if (DEMO.includes("packs")) cs.sets.push(Object.assign({}, cs.sets[4], {id: "pip.crisp-cursors", name: "Crisp Cursors"}));
  axidps.cursors(cs);
  // The Cursors page's picks, matching the sample's chosen set (unless the demo has saved its own).
  if (!saved.cfg || typeof saved.cfg !== "object") saved.cfg = {};
  if (!saved.cfg["axidps.cursors/settings"]) saved.cfg["axidps.cursors/settings"] = {set: "example.tyria-cursors",
    colours: {"example.tyria-cursors": "standard"}, size: 48, imported: true,
    recent: ["example.tyria-cursors", "folder:My cursors", "example.ring-cursors", "example.frost", "example.mono"]};
  for (const k of ["support", "defense", "fight", "timeline", "healing"]) {
    saved.open[k] = true;
  }
  // ?demo&custom: three custom windows (a table, bars and a chart); custom=many: eight of them, all
  // open (the window cap's note); custom=xss: the first one named like markup (drawn as text).
  if (DEMO.includes("custom")) {
    const specs = [
      {id: "c1", name: "Damage share", look: "table", span: "fight",
        stats: [{key: "damage"}, {key: "damage", as: "share"}, {key: "dps"}, {key: "downs"}]},
      {id: "c2", name: "Last 30 s", look: "bars", span: "last:30", stats: [{key: "damage", as: "per_s"}], limit: 8},
      {id: "c3", name: "Session", look: "chart", span: "session", stats: [{key: "dps"}, {key: "hps"}, {key: "taken"}]},
    ];
    if (DEMO.includes("many")) {
      specs.push({id: "c4", name: "My DPS", look: "number", span: "last:10", stats: [{key: "dps"}], who: {base: "me"}},
        {id: "c5", name: "Group heals", look: "table", span: "session", who: {base: "group"},
          stats: [{key: "healing"}, {key: "barrier"}, {key: "hps"}]},
        {id: "c6", name: "Strips", look: "bars", span: "last:60", stats: [{key: "strips"}]},
        {id: "c7", name: "Squad total", look: "number", span: "fight", stats: [{key: "damage"}]},
        {id: "c8", name: "Firebrands", look: "table", span: "fight", who: {base: "squad", filters: ["spec:Firebrand"]},
          stats: [{key: "cleanses", as: "per_s"}, {key: "taken", as: "share"}]});
    }
    // custom=boons: a Boons window, a boon in the bars look and a boon in the number look.
    if (DEMO.includes("boons")) {
      specs.length = 0;
      specs.push({id: "c1", name: "Boons", rows: "boons", who: {base: "group"}, stats: [{key: "boons:up"}, {key: "boons:group"}]},
        {id: "c2", name: "Quickness", look: "bars", stats: [{key: "boon:1187:group"}]},
        {id: "c3", name: "Alacrity", rows: "total", look: "number", stats: [{key: "boon:30328:up"}]});
    }
    // custom=dmgshare: damage with its share of the squad in brackets (arcdps's damage %), and a
    // bars window showing three stats on each bar.
    if (DEMO.includes("dmgshare")) {
      specs.length = 0;
      specs.push({id: "c1", name: "Damage", stats: [{key: "dmg_dps_pct"}, {key: "dmg_pct"}], sort: {key: "dmg_dps_pct"}},
        {id: "c2", name: "Damage %", look: "bars", stats: [{key: "dmg_pct"}], limit: 8},
        {id: "c3", name: "Damage bars", look: "bars", stats: [{key: "damage"}, {key: "dps"}, {key: "damage", as: "share"}], limit: 8});
    }
    // custom=boontable: every boon's uptime by subgroup, then its players (icon headers, short
    // names, narrow columns), and the same by subgroup only, its percentages red to green.
    if (DEMO.includes("boontable")) {
      specs.length = 0;
      const ups = axidpsCustom.SQUAD_BOONS.map(b => ({key: `boon:${b}:up`}));
      const narrow = Object.fromEntries(ups.map(s => [`${s.key}|total`, 40]));
      specs.push({id: "c1", name: "Boon table", rows: "both", heads: "icons", cells: "bars", nameMax: 6, stats: ups,
        sort: {key: "name", asc: true}, widths: Object.assign({name: 70}, narrow)},
        {id: "c2", name: "Subgroups", rows: "groups", heads: "icons", pcts: "scale", stats: ups, sort: {key: "name", asc: true}});
    }
    if (DEMO.includes("xss")) specs[0].name = "<img src=x onerror=alert(1)>";
    saved.custom = axidpsCustom.normalizeAll(specs);
    for (const s of saved.custom) saved.open[s.id] = true;
    syncCustom();
  }
  // The host's zones for 2560x1440 at normal interface size, compass at the bottom right.
  axidps.gameui([{id: "minimap", label: "Minimap", x: 2200, y: 1064, w: 360, h: 376},
    {id: "skills", label: "Skill bar", x: 880, y: 1265, w: 800, h: 175},
    {id: "chat", label: "Chat (default size)", x: 0, y: 1150, w: 550, h: 290},
    {id: "menu", label: "Menu bar", x: 0, y: 0, w: 330, h: 42},
    {id: "party", label: "Party / squad", x: 0, y: 44, w: 400, h: 330},
    {id: "target", label: "Target", x: 1000, y: 0, w: 560, h: 120},
    {id: "tracker", label: "Event tracker", x: 2240, y: 0, w: 320, h: 560}]);
  const names = ["Sentinel Vael", "Darkpaw", "Ironwake", "Morrow Kestrel", "Brannoc", "Ysolde Tam",
    "Oren", "Lys Harrow", "Quill", "Thessaly", "Corvin Ash", "Mira", "Dunmore", "Saffi", "Rook",
    "Talon", "Wren"];
  const SPECS = ["Firebrand", "Spellbreaker", "Scrapper", "Druid", "Deadeye", "Tempest", "Chronomancer",
    "Scourge", "Vindicator"];
  const ps = names.map((n, i) => ({name: n, spec: SPECS[i % 9], account: n.split(" ")[0] + "." + (1000 + i),
    prof: 1 + i % 9, elite: 0, group: 1 + (i % 3), me: i === 3, power: 0, condi: 0, damage: 0, dps: 0,
    downs: 0, kills: 0, deaths: 0, downed: 0, taken: 0, strips: 0, cleanses: 0, cleanses_self: 0, strips_npc: 0, cleanses_npc: 0, down_contrib: 0, cc: 0, breakbar: 0, blocked: 0, evaded: 0, missed: 0, invulned: 0, interrupted: 0, mitigated: 0,
    healing: 0, barrier: 0, hps: 0, bps: 0, healing_in: 0, barrier_in: 0, heal_full: i === 3, boons: {}}));
  let ms = 0;
  const tl = {out: [], in: []};
  const step = () => {
    ms += 500;
    ps.forEach((p, i) => {
      // Boon ms (stack-ms for Might and Stability): each player holds a different share of the time.
      axidpsCustom.SQUAD_BOONS.forEach((b, j) => {
        if ((i + j) % 7 === 0) return;
        const f = 0.2 + ((i * 3 + j * 5) % 8) / 10, stacks = b === 740 ? 12 : b === 1122 ? 1.6 : 1;
        const a = p.boons[b] = p.boons[b] || [0, 0, 0, 0];
        a[0] += 500 * f * stacks; a[1] += 500 * f * 0.4 * stacks; a[2] += 500 * f * 0.7 * stacks; a[3] += 500 * f * 0.5 * stacks;
      });
      p.damage += Math.round((9000 - i * 400) * (0.5 + Math.random()));
      p.dps = p.damage / (ms / 1000);
      p.taken += Math.round(3000 * Math.random());
      if (Math.random() < .08) p.down_contrib += Math.round(20000 * Math.random());
      if (Math.random() < .01) p.downs++;
      if (Math.random() < .05) p.strips++;
      if (Math.random() < .04) p.cc++;
      if (Math.random() < .06) p.breakbar += Math.round(Math.random() * 300) / 10;
      if (Math.random() < .04) p.cleanses++;
      if (Math.random() < .006) p.kills++;
      if (Math.random() < .004) p.downed++;
      if (Math.random() < .002) p.deaths++;
      if (p.me || Math.random() < .2) {
        const hv = Math.round((p.me ? 2400 : 300) * Math.random());
        p.healing += hv; p.barrier += Math.round(hv * 0.3 * Math.random());
        p.hps = (p.healing + p.barrier) / (ms / 1000);
        p.bps = p.barrier / (ms / 1000);
        p.healing_in += Math.round(500 * Math.random());
      }
    });
    const me = ps.find(p => p.me);
    const heal = {out: ps.slice(0, 8).map((p, i) => ({name: p.name, prof: p.prof, me: p.me,
      healing: Math.round(me.healing / (i + 2)), barrier: Math.round(me.barrier / (i + 3))})),
    in: ps.filter(p => p.healing_in).slice(0, 6).map(p => ({name: p.name, prof: p.prof, me: p.me,
      healing: p.healing, barrier: p.barrier}))};
    tl.out.length = tl.in.length = Math.ceil(ms / 1000);
    const k = tl.out.length - 1;
    tl.out[k] = (tl.out[k] || 0) + Math.round(60000 * (1 + Math.sin(k / 9)) * (0.6 + Math.random() * 0.8));
    tl.in[k] = (tl.in[k] || 0) + Math.round(40000 * (1 + Math.cos(k / 13)) * (0.6 + Math.random() * 0.8));
    // The Details window's player and the pinned ones' (the core sends only those asked for).
    // Real skill ids, so the icons show; ids under 1000 and Torment are conditions.
    const sk = (list, scale) => list.map(([id, n], i) => {
      const condi = [736, 737, 723, 861, 19426].includes(id), hits = Math.max(1, Math.round(ms / 900 / (i + 1)));
      const damage = Math.round(scale * ms / (i + 1.5)), avg = damage / hits;
      return Object.assign({id, name: n, condi, damage, hits, min: Math.round(avg * 0.3), max: Math.round(avg * 1.4)},
        condi ? {} : {crit: Math.round(hits * 0.9), glance: i % 4 ? 0 : 2, block: i % 3 ? 0 : 1, evade: i % 2, barrier: Math.round(damage / 40)});
    });
    const hl = list => list.map(([id, n], i) => ({id, name: n, healing: Math.round(3 * ms / (i + 1.5)),
      barrier: i % 3 ? 0 : Math.round(ms / (i + 2)), hits: Math.round(ms / 1500 / (i + 1))}));
    const peers = ps.slice(0, 8).map((p, i) => ({name: p.name, account: p.account, prof: p.prof, spec: p.spec,
      healing: Math.round(2 * ms / (i + 1.5)), barrier: Math.round(ms / (i + 3))}));
    const detailOf = (acct, pick) => { const dp = ps.find(p => p.account === acct); return dp ? {account: dp.account, name: dp.name, prof: dp.prof, spec: dp.spec, bucket_ms: 1000,
      out: tl.out.map(v => Math.round((v || 0) / 9)), in: tl.in.map(v => Math.round((v || 0) / 14)),
      out_condi: tl.out.map(v => Math.round((v || 0) / 30)),
      skills_out: sk([[5690, "Earthquake"], [737, "Burning"], [5671, "Static Field"], [736, "Bleeding"], [5681, "Geyser"],
        [5675, "Phoenix"], [5683, "Unsteady Ground"], [19426, "Torment"], [5661, "Murky Water"], [5687, "Updraft"]], 5),
      skills_in: sk([[10545, "Well of Corruption"], [737, "Burning"], [9140, "Holy Strike"], [736, "Bleeding"],
        [723, "Poisoned"], [861, "Confusion"]], 3),
      states: [[42000, "down"], [47000, "up"], [96000, "down"], [99000, "dead"]],
      heal_full: true, heal_out: tl.out.map(v => Math.round((v || 0) / 20)), heal_in: tl.in.map(v => Math.round((v || 0) / 25)),
      heals: hl([[9083, "\"Receive the Light!\""], [718, "Regeneration"], [9158, "Signet of Resolve"], [10213, "Mantra of Recovery"]]),
      heals_in: hl([[718, "Regeneration"], [10176, "Ether Feast"]]),
      heal_targets: peers, heal_sources: peers.slice(2, 6),
      strips: [{id: 740, name: "Might", count: 41}, {id: 1187, name: "Quickness", count: 17}, {id: 717, name: "Protection", count: 12},
        {id: 1122, name: "Stability", count: 9}],
      cleanses: [{id: 736, name: "Bleeding", count: 55}, {id: 737, name: "Burning", count: 23}, {id: 721, name: "Crippled", count: 7}],
      casts: [5690, 5671, 5681, 5675, 5683, 5661, 5687, 9083, 9158].flatMap((id, j) =>
        tl.out.map((_, i) => i).filter(i => (i + j * 3) % (6 + j) === 0).map(i => [i * 1000 + 200, id])),
      skill: pick ? {id: pick,
        out: tl.out.map((_, i) => (i % 6) < 2 ? Math.round(9000 + 4000 * Math.sin(i)) : 0),
        heal: tl.out.map((_, i) => (i % 5) < 2 ? 1500 : 0)} : null,
      boon: axidpsCustom.SQUAD_BOONS.includes(pick) ? {id: pick,
        up: tl.out.map((_, i) => [740, 1122].includes(pick)
          ? Math.round(1000 * (12 + 10 * Math.sin(i / 7))) : (i % 40) < 28 ? 1000 : (i % 40) < 31 ? 500 : 0)} : null,
      strip_series: tl.out.map((_, i) => (i * 7) % 5 === 0 ? 3 : i % 4 === 0 ? 1 : 0),
      cleanse_series: tl.out.map((_, i) => (i * 3) % 7 === 0 ? 4 : i % 5 === 0 ? 2 : 0)} : null; };
    const detail = detailOf(saved.detail, saved.detail_skill);
    const pins = (saved.pins || []).map(p => detailOf(p.account, p.skill));
    const relay = {state: "connected", peers: ps.filter(p => !p.me).slice(0, 3)
      .map((p, i) => ({account: p.account, fresh: i !== 2 || ms % 20000 < 12000}))};
    // Past fights to look back at; a picked one is the live numbers scaled down.
    const pf = DEMO_FIGHTS.find(f => f.id === saved.past);
    if (pf) {
      const k = pf.duration_ms / Math.max(1, ms);
      const scale = p => Object.assign({}, p, {damage: Math.round(p.damage * k * 0.7), dps: Math.round(p.dps * 0.7),
        healing: Math.round((p.healing || 0) * k), downs: Math.round((p.downs || 0) * k)});
      axidps.update({v: 1, t: Date.now(), state: "last", past: pf.id, live: "fight", live_fight: null, fights: DEMO_FIGHTS,
        fight: {duration_ms: pf.duration_ms, map: pf.map, name: pf.name}, players: ps.map(scale).sort((a, b) => b.damage - a.damage),
        timeline: {bucket_ms: 1000, out: tl.out.slice(0, pf.duration_ms / 1000).map(v => Math.round((v || 0) * 0.7)),
          in: tl.in.slice(0, pf.duration_ms / 1000).map(v => v || 0)}, healing: heal, detail: detail || null, pins, relay});
      return;
    }
    axidps.update({v: 1, t: Date.now(), state: "fight", fight: {duration_ms: ms, map: 38, name: "EBG: Stonemist Castle"}, players: ps,
      timeline: {bucket_ms: 1000, out: tl.out.map(v => v || 0), in: tl.in.map(v => v || 0)}, healing: heal,
      detail: detail || null, pins, past: null, live: "fight", live_fight: null, fights: DEMO_FIGHTS,
      // Three squadmates sharing over the relay, one of them quiet now and then.
      relay});
  };
  // Two boss logs at the end: one won, one lost (their lines end "· Kill" and "· Fail").
  const DEMO_FIGHTS = [["Blue BL: Garrison", 6, 272000, 96], ["Blue BL: Bauer's Estate", 14, 95000, 96],
    ["EBG: Stonemist Castle", 31, 418000, 38], [null, 52, 41000, 1206],
    ["Standard Kitty Golem", 70, 184000, 1154, "kill"], ["Vale Guardian", 95, 236000, 1062, "fail"]]
    .map(([name, ago, duration_ms, map, result], i) =>
      ({id: 20261129120000 - i * 100, name, end: Date.now() - ago * 60000, duration_ms, map, result: result || null}));
  // ?demo&details: the Details window open on the fourth player.
  if (DEMO.includes("details")) { saved.detail = ps[3].account; ui.session.details = true; }
  // ?demo&intro: the first-run intro, from the start; intro=ms: held on that moment.
  if (DEMO.includes("intro")) {
    // As on a first start: only the Meter open, so the others fold back.
    for (const k of INTRO_TOUR) if (k !== "meter") saved.open[k] = false;
    const at = /intro=(\d+)/.exec(DEMO);
    setTimeout(() => { startIntro(); if (at && ui.intro) ui.intro.at = +at[1]; }, 300);
  }
  for (let i = 0; i < 240; i++) step();
  setInterval(step, 500);
  setInterval(() => axidps.perf({fps: 55 + Math.round(Math.random() * 10), ping: 90 + Math.round(Math.random() * 40),
    tick_rate: 24 + Math.round(Math.random() * 2)}), 1000);
}
