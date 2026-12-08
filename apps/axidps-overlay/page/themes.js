// The overlay's themes: the built-in themes as theme files (the same JSON a content pack ships,
// checked by crates/axidps-plugins/src/theme.rs), and `compile`, which turns a theme file into what
// ui.js draws with. A theme's effects become body classes and CSS variables (index.html's fx-*
// rules), so a pack theme can use every effect a built-in one does. No DOM here except applyFx's
// two handles, so it is testable.
// Plain browser JS; a global in the page, module.exports in Node.
const axidpsThemes = (() => {
  // Every colour token index.html uses, in ui.js TOKENS order.
  const TOKENS = ["bg", "bar", "raise", "raise-hi", "btn", "btn-hi", "line", "line-hi", "text", "title",
    "dim", "faint", "accent", "accent-hi", "accent-line", "accent-soft", "good", "bad", "tip"];
  const SYS = 'system-ui, "DejaVu Sans", sans-serif';
  // The bundled fonts' CSS stacks (fonts/; `system` is the platform's UI font).
  const STACKS = {"IBM Plex Sans": '"IBM Plex Sans", ' + SYS, "Fira Code": '"Fira Code", monospace',
    Lato: "Lato, " + SYS, Cinzel: "Cinzel, Georgia, serif", system: SYS};

  // The built-in themes. Built-ins use only the public theme file fields, so a pack can do anything
  // these do (Obsidian's glass and Break's blood included).
  const BUILTIN = [
    {format: 1, id: "midnight", label: "Midnight",
      colours: {bg: "#12151b", bar: "#12151b", raise: "#1a1e26", "raise-hi": "#222833", btn: "#232a35",
        "btn-hi": "#2e3746", line: "#242a34", "line-hi": "#343c49", text: "#e8eaee", title: "#f2f4f7",
        dim: "#8d96a5", faint: "#646d7a", accent: "#7aa2f7", "accent-hi": "#a9c1ff",
        "accent-line": "#34456a", "accent-soft": "rgba(122,162,247,.13)", good: "#9ece6a", bad: "#f7768e",
        tip: "#0b0d11"},
      font: "IBM Plex Sans", size: 12, corners: 10, controlCorners: 6, border: 1, rowHeight: 21,
      titleHeight: 32, titleBar: "flat", rows: "fill", look: {opacity: 0.94, blur: 1}},
    {format: 1, id: "glass", label: "Glass",
      colours: {bg: "#0e1422", bar: "#0e1422", raise: "#1a2336", "raise-hi": "#24304a", btn: "#223050",
        "btn-hi": "#2d3f66", line: "#2a3550", "line-hi": "#3d4c6e", text: "#f1f5fb", title: "#dfe7f5",
        dim: "#9aa8c0", faint: "#71809a", accent: "#8ab4ff", "accent-hi": "#bcd3ff",
        "accent-line": "#33507f", "accent-soft": "rgba(138,180,255,.16)", good: "#7ee0a1", bad: "#ff8fa3",
        tip: "#0a0f1a"},
      font: "IBM Plex Sans", size: 12, corners: 14, controlCorners: 8, border: 1, rowHeight: 21,
      titleHeight: 30, titleBar: "flat", rows: "line", look: {opacity: 0.62, blur: 3}},
    {format: 1, id: "terminal", label: "Terminal",
      colours: {bg: "#040805", bar: "#07100a", raise: "#0a160d", "raise-hi": "#0f2114", btn: "#0c1a10",
        "btn-hi": "#143020", line: "#173a22", "line-hi": "#24593a", text: "#b8f5c0", title: "#7dffa0",
        dim: "#5f9a6a", faint: "#3f6b49", accent: "#39ff88", "accent-hi": "#a4ffc6",
        "accent-line": "#1d5c34", "accent-soft": "rgba(57,255,136,.12)", good: "#39ff88", bad: "#ff5f56",
        tip: "#020403"},
      font: "Fira Code", size: 11.5, corners: 0, controlCorners: 0, border: 1, rowHeight: 18,
      titleHeight: 26, titleBar: "line", rows: "line", caps: true, look: {opacity: 0.9, blur: 0}},
    {format: 1, id: "ember", label: "Ember",
      colours: {bg: "#1a1512", bar: "#241c17", raise: "#211a15", "raise-hi": "#2b221b", btn: "#2e241d",
        "btn-hi": "#3d3026", line: "#3a2e24", "line-hi": "#4d3d30", text: "#f0e6d8", title: "#e8c77f",
        dim: "#a89580", faint: "#7d6c5a", accent: "#e8b04a", "accent-hi": "#f6cd7d",
        "accent-line": "#5c4523", "accent-soft": "rgba(232,176,74,.14)", good: "#a7c957", bad: "#e86a5a",
        tip: "#110d0b"},
      font: "Lato", size: 12.5, corners: 3, controlCorners: 2, border: 1, rowHeight: 20, titleHeight: 30,
      titleBar: "fill", rows: "fill", caps: true, look: {opacity: 1, blur: 0}},
    {format: 1, id: "verdant", label: "Verdant",
      colours: {bg: "#121a17", bar: "#18231f", raise: "#1b2924", "raise-hi": "#22332c", btn: "#1f2c27",
        "btn-hi": "#2a3b34", line: "#25342e", "line-hi": "#33463e", text: "#e2ece7", title: "#c9d8d1",
        dim: "#8aa198", faint: "#66796f", accent: "#4fd1a5", "accent-hi": "#8ee5c6",
        "accent-line": "#2a5446", "accent-soft": "rgba(79,209,165,.14)", good: "#a3d977", bad: "#f08a7e",
        tip: "#0b110f"},
      font: "IBM Plex Sans", size: 12, corners: 10, controlCorners: 6, border: 1, rowHeight: 21,
      titleHeight: 30, titleBar: "flat", rows: "fill", look: {opacity: 0.85, blur: 1}},
    {format: 1, id: "frost", label: "Frost",
      colours: {bg: "#f5f7fa", bar: "#e8ecf2", raise: "#e9edf3", "raise-hi": "#dfe5ee", btn: "#e2e7ee",
        "btn-hi": "#d4dbe5", line: "#cdd5df", "line-hi": "#b5c0ce", text: "#1d2430", title: "#2e3747",
        dim: "#5c6878", faint: "#808b9a", accent: "#2f6fdb", "accent-hi": "#1d55b5",
        "accent-line": "#a9c2ee", "accent-soft": "rgba(47,111,219,.12)", good: "#2f8a3e", bad: "#c8324a",
        tip: "#ffffff"},
      font: "Lato", size: 12.5, corners: 10, controlCorners: 6, border: 1, rowHeight: 20, titleHeight: 30,
      titleBar: "flat", rows: "line", look: {opacity: 0.8, blur: 2}},
    {format: 1, id: "contrast", label: "Contrast",
      colours: {bg: "#000000", bar: "#0d0d0d", raise: "#0a0a0a", "raise-hi": "#1a1a1a", btn: "#141414",
        "btn-hi": "#2a2a2a", line: "#5a5a5a", "line-hi": "#8a8a8a", text: "#ffffff", title: "#ffffff",
        dim: "#d0d0d0", faint: "#b0b0b0", accent: "#ffd400", "accent-hi": "#ffe866",
        "accent-line": "#8a7300", "accent-soft": "rgba(255,212,0,.18)", good: "#3dff7a", bad: "#ff4d6a",
        tip: "#000000"},
      font: "system", size: 13, corners: 0, controlCorners: 0, border: 2, rowHeight: 21, titleHeight: 30,
      titleBar: "fill", rows: "fill", look: {opacity: 1, blur: 0}},
    {format: 1, id: "obsidian", label: "Obsidian",
      colours: {bg: "#0e0c12", bar: "#0e0c12", raise: "#17141c", "raise-hi": "#201c27", btn: "#1d1a23",
        "btn-hi": "#2a2532", line: "#2a2531", "line-hi": "#3d3647", text: "#f2ecf2", title: "#ffffff",
        dim: "#9a90a4", faint: "#6e6478", accent: "#ff6a1f", "accent-hi": "#ffb36b",
        "accent-line": "#5a2a12", "accent-soft": "rgba(255,106,31,.15)", good: "#9fd27a", bad: "#ff7a8a",
        tip: "#08070a"},
      font: "IBM Plex Sans", size: 12, corners: 14, controlCorners: 4, border: 1, rowHeight: 21,
      titleHeight: 32, titleBar: "flat", rows: "fill", bars: "glass",
      effects: {windowLight: "#8c69a0", edgeGlow: ["#ff3d00", "#ffb300", "#ff3d00"]}, meName: "accent-hi",
      nameEdge: false, look: {opacity: 0.9, blur: 2}},
    {format: 1, id: "break", label: "Break",
      colours: {bg: "#000000", bar: "#000000", raise: "#0a0a0a", "raise-hi": "#141414", btn: "#111111",
        "btn-hi": "#1c1c1c", line: "#1f1f1f", "line-hi": "#333333", text: "#d9d4cc", title: "#f4efe6",
        dim: "#8a857d", faint: "#5c5c5c", accent: "#e00000", "accent-hi": "#ff3a3a",
        "accent-line": "#6e0000", "accent-soft": "rgba(224,0,0,.14)", good: "#8fbf6a", bad: "#ff4d4d",
        tip: "#000000"},
      font: "Fira Code", size: 11.5, corners: 0, controlCorners: 0, border: 1, rowHeight: 21,
      titleHeight: 34, titleBar: "flat", rows: "fill", caps: true, titleFont: "Cinzel", bars: "blood",
      blood: {from: "#1a0000", to: "#5a0000", end: "#c00000", meFrom: "#2a0000", meTo: "#7a0000", meEnd: "#ff2020"},
      effects: {titleSeam: ["#e00000", "#3a0000"], icons: "bleach"}, titleSpacing: 0.28, titleScale: 1.1,
      nameEdge: false, look: {opacity: 1, blur: 0}},
  ];

  // Every body class and CSS variable compile can set (applyFx clears them all first).
  //   fx-light (--fx-light): effects.windowLight, a soft light from the top-left with a lit top edge
  //   fx-edge (--fx-edge): effects.edgeGlow, a short gradient seam along each window's bottom edge
  //   fx-seam (--fx-seam, --fx-seam-line): effects.titleSeam, a short line under the window name,
  //     and the title bar's bottom border
  //   fx-bleach: effects.icons "bleach", grey spec icons (your own row brighter)
  //   fx-noedge: nameEdge false, no class-colour edge on names
  //   fx-mename (--me-name): meName, your own name in that token
  //   fx-blood (--blood-a/-b/-end, --blood-me-a/-me-b/-me-end): bars "blood"; your own row burns
  //     brighter and its text turns bold white
  //   fx-noicons: effects.icons "hidden", no spec icons
  //   fx-names: names "class", names in their class colour
  //   fx-meown (--me-bar): meBar "own", your own bar in meBarColour, your text bold white
  //   fx-mesame: barColour "gradient" with meBar "same", your row without the bold white text
  //   --prof-1..9: the class colours, always set
  //   fx-tsp (--tsp), fx-tscale (--tscale): titleSpacing (em) and titleScale, the window names
  const FX_CLASSES = ["fx-light", "fx-edge", "fx-seam", "fx-bleach", "fx-noedge", "fx-mename", "fx-blood",
    "fx-tsp", "fx-tscale", "fx-noicons", "fx-names", "fx-meown", "fx-mesame"];
  const FX_VARS = ["--fx-light", "--fx-edge", "--fx-seam", "--fx-seam-line", "--me-name", "--blood-a", "--blood-b",
    "--blood-end", "--blood-me-a", "--blood-me-b", "--blood-me-end", "--tsp", "--tscale", "--me-bar",
    "--prof-1", "--prof-2", "--prof-3", "--prof-4", "--prof-5", "--prof-6", "--prof-7", "--prof-8", "--prof-9"];
  // Numeric fields: [s key, default (Midnight's), lo, hi], the ranges theme.rs clamps to.
  const NUMBERS = {size: ["fs", 12, 10, 15], corners: ["r", 10, 0, 16], controlCorners: ["rs", 6, 0, 10],
    border: ["bw", 1, 0, 2], rowHeight: ["rh", 21, 16, 26], titleHeight: ["bh", 32, 22, 40]};
  const BLOOD = [["from", "--blood-a"], ["to", "--blood-b"], ["end", "--blood-end"], ["meFrom", "--blood-me-a"],
    ["meTo", "--blood-me-b"], ["meEnd", "--blood-me-end"]];

  const own = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  const isObj = v => !!v && typeof v === "object" && !Array.isArray(v);
  const isHex = v => typeof v === "string" && /^#[0-9a-fA-F]{6}$/.test(v);
  const RGBA = /^rgba\(\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*(?:\d+\.?\d*|\.\d+)\s*\)$/;
  const isNum = v => typeof v === "number" && Number.isFinite(v);
  const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
  const rgb = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16));
  const hex = c => "#" + c.map(x => x.toString(16).padStart(2, "0")).join("");
  // "#rrggbb" fully see-through, for a gradient's faded ends.
  const clear = h => `rgba(${rgb(h).join(",")},0)`;
  // 0.28 -> ".28", as index.html writes CSS numbers.
  const cssNum = n => String(n).replace(/^0\./, ".");

  // Blood row bar stops from the theme's accent (A) and accent-line (L), per channel, each capped
  // at 255: from L*.25, to L*.8, end A*.85, meFrom L*.4, meTo L*1.1, meEnd A + (255 - A)*.125.
  // The same as theme.rs blood_from. `t`: the 19 tokens (an array in TOKENS order, or by name).
  function bloodStops(t) {
    const col = k => (Array.isArray(t) ? t[TOKENS.indexOf(k)] : t && t[k]);
    const a = rgb(String(col("accent"))), l = rgb(String(col("accent-line")));
    const ch = x => Math.min(255, Math.round(x)) || 0;
    const scale = (c, k) => hex(c.map(x => ch(x * k)));
    return {from: scale(l, 0.25), to: scale(l, 0.8), end: scale(a, 0.85), meFrom: scale(l, 0.4), meTo: scale(l, 1.1),
      meEnd: hex(a.map(x => ch(x + (255 - x) * 0.125)))};
  }

  // A font name's CSS stack: bundled, else a pack font by its scoped family, else null.
  function stack(f, fontFamilies) {
    if (typeof f !== "string") return null;
    if (own(STACKS, f)) return STACKS[f];
    if (isObj(fontFamilies) && own(fontFamilies, f) && typeof fontFamilies[f] === "string")
      return `"${familyName(fontFamilies[f])}", ${SYS}`;
    return null;
  }

  // The effects as body classes and CSS variables.
  function effects(file, t, s) {
    const classes = [], vars = {};
    const on = (c, v) => { classes.push(c); Object.assign(vars, v || {}); };
    const e = isObj(file.effects) ? file.effects : {};
    if (isHex(e.windowLight)) on("fx-light", {"--fx-light": `rgba(${rgb(e.windowLight).join(",")},.2)`});
    const list = (v, max) => (Array.isArray(v) && v.length >= 1 && v.length <= max && v.every(isHex)
      ? v.map(c => c.toLowerCase()) : null);
    const glow = list(e.edgeGlow, 3);
    if (glow) {
      const at = glow.length === 1 ? [[glow[0], 25], [glow[0], 75]]
        : glow.map((c, i) => [c, 25 + (50 * i) / (glow.length - 1)]);
      on("fx-edge", {"--fx-edge": `linear-gradient(to right, ${clear(glow[0])}, ` +
        at.map(([c, p]) => `${c} ${p}%`).join(", ") + `, ${clear(glow[glow.length - 1])})`});
    }
    const seam = list(e.titleSeam, 2);
    if (seam) {
      const [c, line] = seam;
      on("fx-seam", {"--fx-seam": `linear-gradient(to right, ${clear(c)} 30%, ${c} 30%, ${c} 70%, ${clear(c)} 70%)`,
        // No border colour given: the title bar's own (index.html .bar, body.bar-line .bar).
        "--fx-seam-line": line || (s.bar === "line" ? "var(--accent-line)" : "var(--line)")});
    }
    if (e.icons === "bleach") on("fx-bleach");
    if (e.icons === "hidden") on("fx-noicons");
    if (s.names === "class") on("fx-names");
    if (s.meBar === "own" && s.meBarColour) on("fx-meown", {"--me-bar": s.meBarColour});
    if (file.nameEdge === false) on("fx-noedge");
    if (typeof file.meName === "string" && TOKENS.includes(file.meName)) on("fx-mename", {"--me-name": `var(--${file.meName})`});
    if (s.barColour === "gradient") {
      const b = isObj(file.blood) && BLOOD.every(([k]) => isHex(file.blood[k])) ? file.blood : bloodStops(t);
      // Your own row's stops differ only with meBar "bright"; otherwise it burns like the rest.
      const stops = s.meBar === "bright" ? b : {...b, meFrom: b.from, meTo: b.to, meEnd: b.end};
      // Below full strength the bar's own stops fade (rgba); the bright ends stay solid.
      const fade = (k, h) => (s.strength < 1 && !/end$/i.test(k) ? `rgba(${rgb(h).join(",")},${cssNum(+s.strength.toFixed(2))})` : h);
      on("fx-blood", Object.fromEntries(BLOOD.map(([k, v]) => [v, fade(k, stops[k].toLowerCase())])));
      if (s.meBar === "same") on("fx-mesame");
    }
    if (isNum(file.titleSpacing)) on("fx-tsp", {"--tsp": cssNum(clamp(file.titleSpacing, 0, 0.4)) + "em"});
    if (isNum(file.titleScale)) on("fx-tscale", {"--tscale": String(clamp(file.titleScale, 0.8, 1.4))});
    for (let i = 1; i <= 9; i++) vars["--prof-" + i] = s.prof[i];
    return {classes, vars};
  }

  // A theme file as ui.js draws it: {id, label, t (the 19 tokens), s (shape and type), look
  // [opacity, blur], fx {classes, vars}}. `fontFamilies` maps a pack font's family to its scoped
  // CSS name. The host has checked the file (theme.rs); this never throws, and a file it can't use
  // gives Midnight.
  function compile(file, fontFamilies) {
    try {
      const c = build(file, fontFamilies);
      if (c) return c;
    } catch (e) { /* falls back below */ }
    return file === BUILTIN[0] ? null : compile(BUILTIN[0]);
  }
  function build(file, fontFamilies) {
    if (!isObj(file) || !isObj(file.colours)) return null;
    if (typeof file.id !== "string" || !/^[a-z0-9-]{1,32}$/.test(file.id)) return null;
    const t = TOKENS.map(k => file.colours[k]);
    if (!t.every((v, i) => isHex(v) || (TOKENS[i] === "accent-soft" && typeof v === "string" && RGBA.test(v)))) return null;
    const s = {font: stack(file.font, fontFamilies) || STACKS["IBM Plex Sans"]};
    const tfont = stack(file.titleFont, fontFamilies);
    if (tfont) s.tfont = tfont;
    for (const [k, [key, def, lo, hi]] of Object.entries(NUMBERS)) s[key] = isNum(file[k]) ? clamp(file[k], lo, hi) : def;
    const pick = (v, choices) => (choices.includes(v) ? v : choices[0]);
    s.bar = pick(file.titleBar, ["flat", "fill", "line"]);
    s.rows = pick(file.rows, ["fill", "line", "row"]);
    if (file.caps === true) s.caps = true;
    // Format 2 keys, else the old `bars` (plain, glass, blood) mapped onto them.
    const lower = v => (isHex(v) ? v.toLowerCase() : null);
    const bars = pick(file.bars, ["plain", "glass", "blood"]);
    const f2 = file.format === 2;
    if (f2) {
      s.barColour = pick(file.barColour, ["class", "one", "gradient"]);
      s.finish = pick(file.finish, ["flat", "glass"]);
    } else {
      s.barColour = bars === "blood" ? "gradient" : "class";
      s.finish = bars === "glass" ? "glass" : "flat";
    }
    s.strength = f2 && isNum(file.barStrength) ? clamp(file.barStrength, 0.2, 1)
      : s.barColour === "gradient" ? 1 : s.finish === "glass" ? GLASS_STRENGTH : FLAT_STRENGTH;
    s.barOne = f2 ? lower(file.barOne) : null;
    if (s.barColour === "one" && !s.barOne) s.barColour = "class";
    s.meBar = f2 && ["same", "bright", "own"].includes(file.meBar) ? file.meBar : s.barColour === "gradient" ? "bright" : "same";
    s.meBarColour = f2 ? lower(file.meBarColour) : null;
    if (s.meBar === "own" && !s.meBarColour) s.meBar = "same";
    s.names = f2 && file.names === "class" ? "class" : "text";
    const cc = f2 && isObj(file.classColours) ? file.classColours : {};
    s.prof = ["#888", ...CLASSES.map((n, i) => lower(cc[n]) || DEFAULT_CLASS[i])];
    const l = isObj(file.look) ? file.look : {};
    const look = [isNum(l.opacity) ? clamp(l.opacity, 0.2, 1) : 0.94, isNum(l.blur) ? clamp(Math.round(l.blur), 0, 3) : 1];
    const label = typeof file.label === "string" && file.label ? file.label : file.id;
    return {id: file.id, label, t: t.map(v => (isHex(v) ? v.toLowerCase() : v)), s, look, fx: effects(file, t, s)};
  }

  // A row's bar as a CSS background. s: a compiled theme's s; col: the profession colour; frac: percent
  // long; style "fill" | "line" | "row" (Line is the plain 2 px line); me: your own row.
  const alphaHex = a => Math.round(clamp(a, 0, 1) * 255).toString(16).padStart(2, "0");
  // "#rrggbb" 35% of the way to white.
  const brighten = h => hex(rgb(h).map(c => Math.round(c + (255 - c) * 0.35)));
  function rowBar(s, col, frac, style, me) {
    if (style === "line") return `linear-gradient(to right, ${col} ${frac}%, transparent ${frac}%) left bottom / 100% 2px no-repeat`;
    // The bright end: the bar's last 2% (at most its whole length).
    const end = ink => `linear-gradient(to right, transparent ${Math.max(0, frac - 2)}%, ${ink} ${Math.max(0, frac - 2)}%, ${ink} ${frac}%, transparent ${frac}%)`;
    const sheen = `linear-gradient(to bottom, rgba(255,255,255,.1), rgba(255,255,255,0) 75%) left top / ${frac}% 100% no-repeat`;
    const glass = s.finish === "glass", own = !!(me && s.meBar === "own" && isHex(s.meBarColour));
    const parts = [];
    if (!own && s.barColour === "gradient") {
      // The stops are CSS variables (--blood-*, fx-blood swaps them on your row).
      parts.push(end("var(--blood-end)"));
      if (glass) parts.push(sheen);
      parts.push(`linear-gradient(to right, var(--blood-a) 0%, var(--blood-b) ${frac}%, transparent ${frac}%)`);
    } else {
      let c = own ? s.meBarColour : s.barColour === "one" && isHex(s.barOne) ? s.barOne : col;
      if (!own && me && s.meBar === "bright" && isHex(c)) c = brighten(c);
      if (glass) parts.push(end(c), sheen);
      parts.push(`linear-gradient(to right, ${c}${own ? "ff" : alphaHex(s.strength)} ${frac}%, transparent ${frac}%)`);
    }
    return parts.join(", ");
  }

  // Set a compiled theme's effects on the page: `body` takes the classes, `style` (the root's) the
  // variables. The last theme's are cleared first, whatever it was.
  function applyFx(fx, body, style) {
    for (const c of FX_CLASSES) body.classList.remove(c);
    for (const v of FX_VARS) style.removeProperty(v);
    if (!fx) return;
    for (const c of fx.classes || []) body.classList.add(c);
    for (const [k, v] of Object.entries(fx.vars || {})) style.setProperty(k, v);
  }

  // ---- content packs' themes and fonts ----------------------------------------------------------

  // A pack font's CSS family name with only safe characters ([\w .-]; anything else dropped), as
  // the page registers it and theme stacks name it. The host scopes it: "axp-<pluginId>-<Family>" (a prefix no bundled family has).
  const familyName = f => String(f == null ? "" : f).replace(/[^\w .-]/g, "");
  const FONT_DATA = /^data:font\/(woff2|ttf);base64,[A-Za-z0-9+/]+=*$/;
  // The host's pack fonts ([{plugin, family, data}], axidps.packFonts) that can be used, as
  // [{plugin, family (safe characters only), data, format}]. The data (up to ~1.3 MB of base64 per
  // list) is checked once per list: the answer is kept with the list (ui.js makes a new list on
  // each packFonts call).
  const checked = new WeakMap();
  function checkFonts(fonts) {
    if (!Array.isArray(fonts)) return [];
    if (checked.has(fonts)) return checked.get(fonts);
    const out = [];
    for (const f of fonts) {
      if (!isObj(f)) continue;
      const data = f.data, family = familyName(f.family), m = typeof data === "string" && FONT_DATA.exec(data);
      if (m && family) out.push({plugin: f.plugin, family, data, format: m[1] === "woff2" ? "woff2" : "truetype"});
    }
    checked.set(fonts, out);
    // A checked list is its own answer.
    checked.set(out, out);
    return out;
  }
  const goodFonts = checkFonts;
  // The page's @font-face rules for the pack fonts (one <style id="pack-fonts">, replaced each time).
  function fontFaceCss(fonts) {
    return goodFonts(fonts).map(f => `@font-face { font-family: "${f.family}"; src: url(${f.data}) ` +
      `format("${f.format}"); }`).join("\n");
  }
  // One pack's fonts as compile's fontFamilies: the name a theme file uses -> the scoped family.
  function packFamilies(pluginId, fonts) {
    const out = {}, pre = "axp-" + familyName(pluginId) + "-";
    for (const f of goodFonts(fonts)) {
      const fam = f.family;
      if (f.plugin === pluginId && fam.startsWith(pre)) out[fam.slice(pre.length)] = fam;
    }
    return out;
  }
  // Every theme to pick from: [{theme, pack: {id, name} | null, file}], the built-ins first, then each
  // pack's themes as "<pluginId>/<themeId>", then My themes as "my/<id>" (pack {id: "my"}, mine:
  // true, and the check's problems). `packs`: the host's plugin list (a switched-off or broken pack
  // comes with no themes); `fonts`: the pack fonts; `mine`: the host's My themes ([{file,
  // problems}]). A My theme that fails the contrast check still lists (its problems show in the
  // editor). A file compile can't use is left out. `file` is the theme file it came from.
  function allThemes(packs, fonts, mine) {
    const out = BUILTIN.map(f => ({theme: compile(f), pack: null, file: f}));
    for (const p of Array.isArray(packs) ? packs : []) {
      if (!isObj(p) || typeof p.id !== "string" || !p.id || p.error || !Array.isArray(p.themes)) continue;
      const fams = packFamilies(p.id, fonts);
      const pack = {id: p.id, name: typeof p.name === "string" && p.name ? p.name : p.id};
      for (const file of p.themes.slice(0, 8)) {
        let c = null;
        try { c = build(file, fams); } catch (e) { c = null; }
        if (c) out.push({theme: Object.assign(c, {id: p.id + "/" + c.id}), pack, file});
      }
    }
    for (const m of Array.isArray(mine) ? mine : []) {
      if (!isObj(m) || !isObj(m.file)) continue;
      let c = null;
      try { c = build(m.file); } catch (e) { c = null; }
      if (c) out.push({theme: Object.assign(c, {id: "my/" + c.id}), pack: {id: "my", name: "My themes"}, mine: true,
        problems: Array.isArray(m.problems) ? m.problems.filter(q => typeof q === "string") : [], file: m.file});
    }
    return out;
  }
  // The theme a saved id names: a built-in, a pack's while it's there, or a My theme's; else
  // Midnight. The saved id itself is never changed, so a pack's theme comes back with the pack.
  function resolveTheme(id, packs, fonts, mine) {
    const all = allThemes(packs, fonts, mine);
    const hit = all.find(e => e.theme.id === id);
    return (hit || all[0]).theme;
  }
  // The pack fonts a compiled theme uses ([{family, data}]), for plugin frames' look. Kept per
  // (theme, list): ui.js asks on every render, and the same theme and list give the same array.
  const usedFonts = new WeakMap();
  function themeFonts(theme, fonts) {
    const st = (theme && theme.s) || {};
    const key = isObj(theme) ? theme : null, hit = key && usedFonts.get(key);
    if (hit && hit.fonts === fonts) return hit.out;
    const used = [st.font, st.tfont].filter(x => typeof x === "string").join(",");
    const out = goodFonts(fonts).filter(f => used.includes(`"${f.family}"`)).map(f => ({family: f.family, data: f.data}));
    if (key) usedFonts.set(key, {fonts, out});
    return out;
  }

  // A compiled theme as CSS declarations for one element's style attribute ("--bg:#12151b;..."):
  // its tokens, font, sizes and effect variables, so what is inside that element (a Marketplace
  // card's sample) draws in the theme while the rest of the hub keeps its own. Unescaped: the caller
  // escapes it for the attribute (font stacks have quotes).
  function scopeVars(t) {
    if (!isObj(t) || !Array.isArray(t.t) || !isObj(t.s)) return "";
    const s = t.s, px = v => (isNum(v) ? v : 0) + "px";
    const out = TOKENS.map((k, i) => `--${k}:${t.t[i]}`);
    out.push(`--font:${s.font}`, `--tfont:${s.tfont || s.font}`, `--fs:${px(s.fs)}`, `--r:${px(s.r)}`, `--rs:${px(s.rs)}`,
      `--bw:${px(s.bw)}`, `--m-rh:${px(s.rh)}`, `--m-bh:${px(s.bh)}`);
    const vars = isObj(t.fx) && isObj(t.fx.vars) ? t.fx.vars : {};
    for (const [k, v] of Object.entries(vars)) if (FX_VARS.includes(k)) out.push(`${k}:${v}`);
    return out.join(";");
  }

  // The professions in id order 1-9 (as a theme's classColours names them), the colours a theme gets
  // when it sets none, and how strongly a flat / glass bar mixes into the background (the old 38 / 55
  // hex alphas). The same as theme.rs; themecheck.js re-exports them.
  const CLASSES = ["guardian", "warrior", "engineer", "ranger", "thief", "elementalist", "mesmer", "necromancer",
    "revenant"];
  const DEFAULT_CLASS = ["#72c1d9", "#ffd166", "#d09c59", "#8cdc82", "#c08f95", "#f68a87", "#b679d5", "#52a76f",
    "#d16e5a"];
  const FLAT_STRENGTH = 56 / 255, GLASS_STRENGTH = 85 / 255;

  return {TOKENS, CLASSES, DEFAULT_CLASS, FLAT_STRENGTH, GLASS_STRENGTH, BUILTIN, FX_CLASSES, FX_VARS, compile, bloodStops, rowBar, applyFx, familyName, checkFonts, fontFaceCss, packFamilies,
    allThemes, resolveTheme, themeFonts, scopeVars};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsThemes;
