// The theme editor's model: pure functions over theme files (no DOM), shared by the hub's editor
// page and the website's. Editing a key (set), picking the format a file needs (normalize), the
// Bars tab's state (barModel / setBars), filling in colours from two picks (fillIn), fixing what
// the check says is hard to read (fixIt), codes and files, and the check's problems in plain words.
// Plain browser JS; a global in the page, module.exports in Node.
const axidpsThemeEdit = (() => {
  const node = typeof require === "function";
  const T = node ? require("./themes.js") : axidpsThemes;
  const C = node ? require("./themecheck.js") : axidpsThemeCheck;
  const {TOKENS, CLASSES, DEFAULT_CLASS, FLAT_STRENGTH, GLASS_STRENGTH, BUILTIN, bloodStops} = T;
  const {check, contrast, barMix} = C;

  const isObj = v => !!v && typeof v === "object" && !Array.isArray(v);
  const isHex = v => typeof v === "string" && /^#[0-9a-fA-F]{6}$/.test(v);
  const isNum = v => typeof v === "number" && Number.isFinite(v);
  const clone = v => JSON.parse(JSON.stringify(v));
  const clamp01 = x => Math.max(0, Math.min(1, x));
  const round = Math.round;
  const rgb = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16));
  const hex = c => "#" + c.map(x => round(x).toString(16).padStart(2, "0")).join("");
  const lower = v => (isHex(v) ? v.toLowerCase() : null);

  // ---- colour maths ---------------------------------------------------------------------------
  function toHsl(h) {
    const [r, g, b] = rgb(h).map(x => x / 255);
    const max = Math.max(r, g, b), min = Math.min(r, g, b), l = (max + min) / 2, d = max - min;
    if (!d) return [0, 0, l];
    const s = d / (1 - Math.abs(2 * l - 1));
    const hue = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
    return [(hue * 60 + 360) % 360, s, l];
  }
  function fromHsl(h, s, l) {
    const k = n => (n + h / 30) % 12, a = s * Math.min(l, 1 - l);
    const f = n => l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1));
    return hex([f(0), f(8), f(4)].map(x => clamp01(x) * 255));
  }
  // `h` with its lightness set to l (0-1).
  const withL = (h, l) => { const [hu, s] = toHsl(h); return fromHsl(hu, s, clamp01(l)); };
  // `h` mixed toward white by k (round per channel).
  const toWhite = (h, k) => hex(rgb(h).map(c => c + (255 - c) * k));
  const lum = h => toHsl(h)[2];

  // ---- editing --------------------------------------------------------------------------------
  // A new file with the dot path set (undefined deletes; an emptied effects/classColours goes too).
  function set(file, path, value) {
    const out = clone(file || {}), keys = String(path).split(".");
    let o = out;
    for (const k of keys.slice(0, -1)) { if (!isObj(o[k])) o[k] = {}; o = o[k]; }
    const last = keys[keys.length - 1];
    if (value === undefined) delete o[last]; else o[last] = clone(value);
    for (const k of ["effects", "classColours"]) if (isObj(out[k]) && !Object.keys(out[k]).length) delete out[k];
    return out;
  }
  const get = (file, path) => String(path).split(".").reduce((o, k) => (isObj(o) ? o[k] : undefined), file);

  // ---- bars and format ------------------------------------------------------------------------
  const NEW_KEYS = ["barColour", "barOne", "finish", "barStrength", "meBar", "meBarColour", "classColours", "names"];
  const pick = (v, list) => (list.includes(v) ? v : null);
  const defaultMe = colour => (colour === "gradient" ? "bright" : "same");
  const blood6 = f => (isObj(f.blood) && ["from", "to", "end", "meFrom", "meTo", "meEnd"].every(k => isHex(f.blood[k]))
    ? f.blood : bloodStops(f.colours || {}));

  // The Bars tab's state from either format. strength/meBar null: the default for the choice.
  function barModel(file) {
    const f = file || {};
    const colour = pick(f.barColour, ["class", "one", "gradient"]) || (f.bars === "blood" ? "gradient" : "class");
    const finish = pick(f.finish, ["flat", "glass"]) || (f.bars === "glass" ? "glass" : "flat");
    const b = blood6(f);
    return {colour, finish, strength: isNum(f.barStrength) ? f.barStrength : null,
      meBar: pick(f.meBar, ["same", "bright", "own"]), meBarColour: lower(f.meBarColour), barOne: lower(f.barOne),
      stops: [b.from, b.to, b.end].map(x => String(x).toLowerCase())};
  }
  // Does the file need format 2 (can't be said with format 1's `bars`)?
  function needsV2(f, m) {
    const meBar = m.meBar || defaultMe(m.colour);
    return m.colour === "one" || (m.colour === "gradient" && m.finish === "glass") || m.strength !== null ||
      meBar !== defaultMe(m.colour) || f.names === "class" ||
      (isObj(f.classColours) && Object.keys(f.classColours).length > 0) || (isObj(f.effects) && f.effects.icons === "hidden");
  }
  // The file in the format it needs, with only the keys that apply.
  function normalize(file) {
    const f = clone(file || {}), m = barModel(f), v2 = needsV2(f, m);
    for (const k of ["bars", "barColour", "finish", "barStrength", "meBar", "meBarColour", "barOne"]) delete f[k];
    if (m.colour !== "gradient") delete f.blood;
    if (!v2) {
      f.format = 1;
      for (const k of NEW_KEYS) delete f[k];
      const bars = m.colour === "gradient" ? "blood" : m.finish === "glass" ? "glass" : null;
      if (bars) f.bars = bars;
      return f;
    }
    f.format = 2;
    if (m.colour !== "class") f.barColour = m.colour;
    if (m.colour === "one") f.barOne = m.barOne || lower(f.colours && f.colours.accent) || "#7aa2f7";
    if (m.finish === "glass") f.finish = "glass";
    if (m.strength !== null) f.barStrength = m.strength;
    if (m.meBar) f.meBar = m.meBar;
    if (m.meBar === "own") f.meBarColour = m.meBarColour || lower(f.colours && f.colours["accent-line"]) || "#34456a";
    if (f.names !== "class") delete f.names;
    if (!isObj(f.classColours) || !Object.keys(f.classColours).length) delete f.classColours;
    return f;
  }
  // Write the Bars tab's state back. Gradient stops: from/to/end = start/middle/end, the me stops
  // the same mixed 15% toward white; unchanged stops keep the file's own me stops.
  function setBars(file, model) {
    const f = clone(file || {});
    for (const k of ["bars", "barColour", "finish", "barStrength", "meBar", "meBarColour", "barOne"]) delete f[k];
    Object.assign(f, {barColour: model.colour, finish: model.finish});
    if (isNum(model.strength)) f.barStrength = model.strength;
    if (model.meBar) f.meBar = model.meBar;
    if (lower(model.meBarColour)) f.meBarColour = lower(model.meBarColour);
    if (lower(model.barOne)) f.barOne = lower(model.barOne);
    if (model.colour === "gradient") {
      const [from, to, end] = model.stops.map(x => String(x).toLowerCase()), old = file && file.blood;
      const same = isObj(old) && [old.from, old.to, old.end].map(x => String(x).toLowerCase()).join() === [from, to, end].join();
      f.blood = same ? clone(old) : {from, to, end, meFrom: toWhite(from, 0.15), meTo: toWhite(to, 0.15), meEnd: toWhite(end, 0.15)};
    } else delete f.blood;
    return normalize(f);
  }

  // ---- fill in --------------------------------------------------------------------------------
  // The first colour from `from` toward lightness `end` (bg's hue, little saturation) that reaches
  // `target` on every surface; else the end itself.
  function reach(bg, end, target, surfaces) {
    const [h, s, l] = toHsl(bg);
    for (let i = 0; i <= 100; i++) {
      const c = fromHsl(h, Math.min(s, 0.2), l + ((end - l) * i) / 100);
      if (Math.min(...surfaces.map(x => contrast(c, x))) >= target) return c;
    }
    return end ? "#ffffff" : "#000000";
  }
  // Move `c` in lightness by `d` steps until it reaches `need` on bg.
  function clear(c, bg, d, need) {
    for (let l = lum(c); l >= 0 && l <= 1; l += d * 0.01) { const x = withL(c, l); if (contrast(x, bg) >= need) return x; }
    return d > 0 ? "#ffffff" : "#000000";
  }
  // All 19 tokens from a background and an accent, every contrast floor passed with room to spare
  // (text also on class bars at their default strength).
  function fillIn(bgIn, accentIn) {
    const bg = lower(bgIn) || "#12151b", accent = lower(accentIn) || "#7aa2f7";
    const up = contrast(bg, "#ffffff") >= contrast(bg, "#000000"), d = up ? 1 : -1, end = up ? 1 : 0;
    const l = lum(bg), step = k => withL(bg, l + d * k);
    const c = {bg, bar: bg, raise: step(0.04), "raise-hi": step(0.08), btn: step(0.08), "btn-hi": step(0.12),
      line: step(0.08), "line-hi": step(0.12)};
    const surfaces = [bg, c.raise];
    const bars = DEFAULT_CLASS.map(x => barMix(bg, x, FLAT_STRENGTH));
    c.text = reach(bg, end, 13, surfaces.concat(bars));
    c.title = reach(bg, end, 15, surfaces);
    c.dim = reach(bg, end, 6, surfaces);
    c.faint = reach(bg, end, 3.5, [bg]);
    const al = lum(accent);
    Object.assign(c, {accent, "accent-hi": withL(accent, al + d * 0.15), "accent-line": withL(accent, (al + l) / 2),
      "accent-soft": `rgba(${rgb(accent).join(",")},.14)`, good: clear("#9ece6a", bg, d, 4.5),
      bad: clear("#f7768e", bg, d, 4.5), tip: step(-0.03)});
    return Object.fromEntries(TOKENS.map(k => [k, c[k]]));
  }

  // ---- fix it ---------------------------------------------------------------------------------
  const PROBLEM = /^contrast: (.+?) on (.+) is ([\d.]+):1, needs ([\d.]+):1$/;
  const TEXTS = ["text", "dim", "title", "faint"];
  // The check's problems for a file; fixIt keeps answers by file text while it runs (it asks about
  // the same candidates many times).
  let memo = null;
  function problems(f) {
    const text = JSON.stringify(f), hit = memo && memo.get(text);
    if (hit) return hit;
    const r = check(text, []), out = r.ok ? [] : r.problems;
    if (memo) memo.set(text, out);
    return out;
  }
  // The bar strength the check uses.
  function strengthOf(f) {
    const m = barModel(f);
    if (isNum(f.barStrength)) return f.barStrength;
    return m.colour === "gradient" ? 1 : m.finish === "glass" ? GLASS_STRENGTH : FLAT_STRENGTH;
  }
  const profColour = (f, p) => lower(get(f, "classColours." + p)) || DEFAULT_CLASS[CLASSES.indexOf(p)];
  // The colour to move for a problem, and the colour to move it away from.
  function knob(f, fg, on) {
    const col = f.colours, mix = x => barMix(col.bg, x, strengthOf(f));
    if (TEXTS.includes(fg) && col[on]) return {path: "colours." + fg, ref: col[on]};
    if (fg === "white") return {path: on === "meBarColour" ? "meBarColour" : on, ref: "#ffffff"};
    if (fg === "text") {
      if (on === "barOne" || on === "your bright bar") return {path: "barOne", ref: col.text};
      if (on.startsWith("blood.")) return {path: on, ref: col.text};
      const p = on.replace(/^your bright /, "").replace(/ bar$/, "");
      return {path: "classColours." + p, ref: col.text};
    }
    const path = "classColours." + fg;
    if (on === "barOne") return {path, ref: mix(f.barOne)};
    if (on === "blood") return {path, ref: mix(blood6(f).from)};
    return {path, ref: on === "its bar" ? col.bg : col[on]};
  }
  // Problems drawn on a bar mixed in at the bar strength.
  const onBar = on => / bar$|^barOne$|^its bar$|^blood$/.test(on);
  // Lower the bar strength in 0.05 steps (floor 0.2, format 2 only) until `gone`; if even the floor
  // doesn't do it, the strength stays as it was.
  function lowerStrength(f, gone) {
    if (f.format !== 2) return null;
    for (let s = strengthOf(f), g = f; s > 0.2;) {
      s = Math.max(0.2, round((s - 0.05) * 100) / 100);
      g = set(g, "barStrength", s);
      if (gone(g)) return g;
    }
    return null;
  }
  // Move the colour at `path` in lightness, away from `ref` first, by the smallest step that passes;
  // null when no step does.
  // Steps of 4%, then back 1% at a time to the smallest that still passes.
  function moveUntil(f, path, ref, gone) {
    const start = lower(get(f, path)), l0 = lum(start), first = lum(start) >= lum(ref) ? 1 : -1;
    const at = l => set(f, path, withL(start, l));
    for (const d of [first, -first]) {
      for (let k = 4; k < 104; k += 4) {
        const l = l0 + d * Math.min(k, 100) * 0.01;
        let g = at(l);
        if (!gone(g)) { if (l <= 0 || l >= 1) break; continue; }
        for (let j = k - 1; j > k - 4 && gone(at(l0 + d * j * 0.01)); j--) g = at(l0 + d * j * 0.01);
        return g;
      }
    }
    return null;
  }
  // A problem's identity: a contrast line without its ratio, anything else as it is.
  const keyOf = q => { const m = PROBLEM.exec(q); return m ? `contrast: ${m[1]} on ${m[2]} is ` : q; };
  // A contrast problem's ratio (Infinity for other problems).
  const ratioOf = q => { const m = PROBLEM.exec(q); return m ? Number(m[3]) : Infinity; };
  // Fix one problem without adding any or making any harder to read: the new file, or null when it
  // can't be. `deep`: when no single move does it, a move that fixes it but adds problems, then a
  // strict pass over those, counts as one step if together they add none.
  function fixOne(f, problem, deep) {
    const key = keyOf(problem), had = new Map(problems(f).map(q => [keyOf(q), ratioOf(q)]));
    const clean = g => problems(g).every(q => { const k = keyOf(q); return k !== key && had.has(k) && ratioOf(q) >= had.get(k); });
    const strict = tryFix(f, problem, clean);
    if (strict || !deep) return strict;
    const loose = tryFix(f, problem, g => !problems(g).some(q => keyOf(q) === key));
    const after = loose && run(loose, false, q => !had.has(keyOf(q)) || ratioOf(q) < had.get(keyOf(q)));
    return after && clean(after) ? after : null;
  }
  function tryFix(f, problem, gone) {
    const [, fg, on] = PROBLEM.exec(problem);
    const weaker = onBar(on) ? lowerStrength(f, gone) : null;
    if (weaker) return weaker;
    // Then the colour, at the strength the file had; failing that, at the first strength 0.05 lower
    // where a colour move works (a class name on its own bar at full strength needs both).
    const moved = moveColour(f, fg, on, gone);
    if (moved || !onBar(on) || f.format !== 2 || strengthOf(f) <= 0.2) return moved;
    // Nothing works at the floor: don't try the steps between.
    const floor = moveColour(set(f, "barStrength", 0.2), fg, on, gone);
    if (!floor) return null;
    for (let s = strengthOf(f); s > 0.25;) {
      s = Math.max(0.2, round((s - 0.05) * 100) / 100);
      const g = moveColour(set(f, "barStrength", s), fg, on, gone);
      if (g) return g;
    }
    return floor;
  }
  function moveColour(f, fg, on, gone) {
    // The derived gradient stops and default class colours become the file's own to move.
    if (/^blood\./.test(on) || on === "blood") f = set(f, "blood", blood6(f));
    const {path, ref} = knob(f, fg, on);
    if (path.startsWith("classColours.")) f = set(f, path, profColour(f, path.slice(13)));
    return moveUntil(f, path, ref, gone);
  }
  // The file with its contrast problems fixed by moving only the colours the check names (first
  // lowering the bar strength for problems on bars). Each step fixes one problem and adds none; a
  // problem no step fixes is left as it is. Never returns a file with a new problem or a worse ratio.
  function fixIt(file) {
    memo = new Map();
    try {
      const f = run(clone(file), true), was = new Map(problems(file).map(q => [keyOf(q), ratioOf(q)]));
      const worse = problems(f).some(q => !was.has(keyOf(q)) || ratioOf(q) < was.get(keyOf(q)));
      return worse ? clone(file) : f;
    } finally { memo = null; }
  }
  // Fix problems one at a time (only those `want` picks), skipping any that can't be.
  function run(f, deep, want) {
    const skipped = new Set();
    for (let i = 0; i < 200; i++) {
      // Problems on bars first: lowering the strength makes room for the colour moves after.
      const open = problems(f).filter(q => PROBLEM.test(q) && !skipped.has(keyOf(q)) && (!want || want(q)));
      const p = open.find(q => onBar(PROBLEM.exec(q)[2])) || open[0];
      if (!p) break;
      const next = fixOne(f, p, deep);
      if (next) f = next; else skipped.add(keyOf(p));
    }
    return f;
  }

  // ---- colour-blind class colours (Okabe-Ito based, lightened for dark themes) -----------------
  const COLOUR_BLIND = ["#56b4e9", "#f0e442", "#e69f00", "#2fc497", "#d685b3", "#ff7a3d", "#b49cff", "#c8c8c8",
    "#7fa6ff"];

  // ---- plain words ----------------------------------------------------------------------------
  const NAMES = {bg: "Background", accent: "Accent", good: "Good", bad: "Bad", title: "Titles", text: "Text",
    dim: "Dim text", faint: "Faint text", bar: "Title bar", raise: "Raised", "raise-hi": "Raised hover",
    btn: "Buttons", "btn-hi": "Buttons hover", line: "Lines", "line-hi": "Lines strong", "accent-hi": "Accent bright",
    "accent-line": "Accent dark", "accent-soft": "Accent soft", tip: "Tooltip"};
  const ON = {bg: "the background", raise: "raised rows", bar: "the title bar", barOne: "the bars",
    meBarColour: "your bar", "blood.from": "the bar start", "blood.to": "the bar middle", "blood.meFrom": "your bar start",
    "blood.meTo": "your bar middle", blood: "the gradient bars", "its bar": "its bar", "your bright bar": "your brighter bar"};
  const cap = s => s.charAt(0).toUpperCase() + s.slice(1);
  const onName = on => ON[on] || on.replace(/^your bright (\w+) bar$/, (_, p) => `your brighter ${cap(p)} bar`)
    .replace(/^(\w+) bar$/, (_, p) => `the ${cap(p)} bar`);
  const fgName = fg => (fg === "white" ? "White text" : NAMES[fg] || cap(fg));
  // A field as words: colours.text -> Text, classColours.thief -> Thief, titleFont -> Title font.
  function fieldName(k) {
    const [a, b] = k.split(".");
    if (a === "colours" && NAMES[b]) return NAMES[b];
    if (a === "classColours" && b) return cap(b);
    return cap(k.replace(/\./g, " ").replace(/([a-z])([A-Z])/g, (_, x, y) => x + " " + y.toLowerCase()).toLowerCase());
  }
  function plain(problem) {
    const s = String(problem), m = PROBLEM.exec(s);
    if (m) {
      const name = fgName(m[1]);
      return `${name} ${name === "Titles" ? "are" : "is"} hard to read on ${onName(m[2])} (${m[3]}:1, needs ${m[4]}:1)`;
    }
    const i = s.indexOf(": ");
    return i < 0 ? s : fieldName(s.slice(0, i)) + s.slice(i);
  }

  // ---- codes and files ------------------------------------------------------------------------
  const CODE = "axidps-theme:", CODE_VERSION = 1, FORMAT = 2;
  function b64e(s) {
    let bin = "";
    for (const b of new TextEncoder().encode(s)) bin += String.fromCharCode(b);
    return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  }
  function b64d(s) {
    const bin = atob(s.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((s.length + 3) % 4));
    return new TextDecoder("utf-8", {fatal: true}).decode(Uint8Array.from(bin, c => c.charCodeAt(0)));
  }
  const toCode = file => CODE + CODE_VERSION + ":" + b64e(JSON.stringify(file));
  // A parsed theme let in when its only problems are contrast ones (they show in the editor).
  function admit(o, notTheme) {
    if (!isObj(o)) return {error: notTheme};
    if (isNum(o.format) && o.format > FORMAT) return {error: "That theme needs a newer AxiDPS."};
    const bad = problems(o).find(q => !q.startsWith("contrast:"));
    return bad ? {error: "That theme can't be used: " + plain(bad)} : {file: o};
  }
  function fromCode(text) {
    const notCode = "That isn't a theme code.";
    // Codes pasted from chat may be wrapped over lines.
    const m = /^axidps-theme:(\d+):([A-Za-z0-9_-]+)$/.exec(String(text == null ? "" : text).replace(/\s+/g, ""));
    if (!m || Number(m[1]) < CODE_VERSION) return {error: notCode};
    if (Number(m[1]) > CODE_VERSION) return {error: "That theme needs a newer AxiDPS."};
    let o;
    try { o = JSON.parse(b64d(m[2])); } catch (e) { return {error: notCode}; }
    return admit(o, notCode);
  }
  // An import's error as the sheet shows it: the refusals that would quote the theme file (a pack's
  // font, too big, a newer format, anything else wrong with it) in plain words; the rest as they are.
  function importMessage(error) {
    const s = String(error == null ? "" : error), why = s.replace(/^That theme can't be used: /, "");
    if (why === s) return s;
    if (/is not a bundled font/.test(why)) return "That theme uses a font that comes with a pack, so AxiDPS can't import it.";
    if (/ bytes, at most /.test(why)) return "That theme is too big.";
    if (/needs a newer AxiDPS/.test(why)) return "That theme needs a newer AxiDPS.";
    return "That isn't a theme AxiDPS can use.";
  }
  function fromFileText(text) {
    let o;
    try { o = JSON.parse(String(text)); } catch (e) { return {error: "That file isn't a theme."}; }
    return admit(o, "That file isn't a theme.");
  }

  // ---- names, copies, versions ----------------------------------------------------------------
  // The first of `base`, `base<sep>2`, `base<sep>3`… not in `taken`, cut to 32 characters.
  function free(taken, base, sep) {
    const fit = (b, suffix) => [...b].slice(0, 32 - suffix.length).join("") + suffix;
    if (!taken.includes(fit(base, ""))) return fit(base, "");
    for (let n = 2; ; n++) { const x = fit(base, sep + n); if (!taken.includes(x)) return x; }
  }
  const list = l => (Array.isArray(l) ? l.filter(isObj) : []);
  const freeId = (l, id) => free(list(l).map(f => f.id), String(id), "-");
  const freeLabel = (l, label) => free(list(l).map(f => f.label), String(label), " ");
  const BUNDLED = ["IBM Plex Sans", "Fira Code", "Lato", "Cinzel", "system"];
  function editableCopy(file, l, bundled) {
    const fonts = Array.isArray(bundled) ? bundled : BUNDLED, f = clone(file);
    f.id = freeId(l, `${file.id}-copy`);
    f.label = freeLabel(l, `${file.label || file.id} copy`);
    let note = null;
    for (const k of ["font", "titleFont"]) {
      if (f[k] !== undefined && !fonts.includes(f[k])) {
        f[k] = "IBM Plex Sans";
        note = "This theme's font comes with its pack, so the copy uses IBM Plex Sans.";
      }
    }
    return {file: f, note};
  }
  function newTheme(l) {
    return Object.assign(clone(BUILTIN[0]), {id: freeId(l, "my-theme"), label: freeLabel(l, "My theme")});
  }
  function bumpPatch(v) {
    const m = /^(\d+)\.(\d+)\.(\d+)/.exec(String(v));
    return m ? `${m[1]}.${m[2]}.${Number(m[3]) + 1}` : "1.0.0";
  }

  // The host's My themes list with the files sent but not yet echoed in place of the host's older
  // ones. sent: {id: file}. Returns {list, sent}: sent keeps only ids still waiting (the host's file
  // differs from what was sent) and still listed.
  // Deep equality that ignores key order (the host sends keys sorted).
  function sameFile(a, b) {
    if (a === b) return true;
    if (!a || !b || typeof a !== "object" || typeof b !== "object" || Array.isArray(a) !== Array.isArray(b)) return false;
    const ka = Object.keys(a), kb = Object.keys(b);
    return ka.length === kb.length && ka.every(k => Object.prototype.hasOwnProperty.call(b, k) && sameFile(a[k], b[k]));
  }
  function mergeSent(list, sent) {
    const keep = {};
    const out = list.map(m => {
      const id = String(m.file.id), f = sent[id];
      if (!f) return m;
      if (sameFile(m.file, f)) return m;
      keep[id] = f;
      return Object.assign({}, m, {file: f});
    });
    return {list: out, sent: keep};
  }

  return {toHsl, fromHsl, mergeSent, set, normalize, barModel, setBars, fillIn, fixIt, COLOUR_BLIND, editableCopy, newTheme, freeId, freeLabel,
    toCode, fromCode, fromFileText, importMessage, plain, NAMES, bumpPatch};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsThemeEdit;
