// Run: node --test apps/axidps-overlay/page/themes.test.js
"use strict";
const test = require("node:test");
const assert = require("node:assert");
const fs = require("fs");
const path = require("path");
const Th = require("./themes.js");

// The built-in themes as ui.js wrote them by hand before they became theme files (v1.2.14,
// ui.js THEMES), without s.fx (the bar look is tested as barColour/finish below). compile must give exactly these back.
const SYS = 'system-ui, "DejaVu Sans", sans-serif';
const BEFORE = [
  {id: "midnight", label: "Midnight", t: ["#12151b", "#12151b", "#1a1e26", "#222833", "#232a35", "#2e3746",
    "#242a34", "#343c49", "#e8eaee", "#f2f4f7", "#8d96a5", "#646d7a", "#7aa2f7", "#a9c1ff", "#34456a",
    "rgba(122,162,247,.13)", "#9ece6a", "#f7768e", "#0b0d11"],
  s: {font: '"IBM Plex Sans", ' + SYS, fs: 12, r: 10, rs: 6, bw: 1, rh: 21, bh: 32, bar: "flat", rows: "fill"},
  look: [0.94, 1]},
  {id: "glass", label: "Glass", t: ["#0e1422", "#0e1422", "#1a2336", "#24304a", "#223050", "#2d3f66",
    "#2a3550", "#3d4c6e", "#f1f5fb", "#dfe7f5", "#9aa8c0", "#71809a", "#8ab4ff", "#bcd3ff", "#33507f",
    "rgba(138,180,255,.16)", "#7ee0a1", "#ff8fa3", "#0a0f1a"],
  s: {font: '"IBM Plex Sans", ' + SYS, fs: 12, r: 14, rs: 8, bw: 1, rh: 21, bh: 30, bar: "flat", rows: "line"},
  look: [0.62, 3]},
  {id: "terminal", label: "Terminal", t: ["#040805", "#07100a", "#0a160d", "#0f2114", "#0c1a10", "#143020",
    "#173a22", "#24593a", "#b8f5c0", "#7dffa0", "#5f9a6a", "#3f6b49", "#39ff88", "#a4ffc6", "#1d5c34",
    "rgba(57,255,136,.12)", "#39ff88", "#ff5f56", "#020403"],
  s: {font: '"Fira Code", monospace', fs: 11.5, r: 0, rs: 0, bw: 1, rh: 18, bh: 26, bar: "line", rows: "line",
    caps: true}, look: [0.9, 0]},
  {id: "ember", label: "Ember", t: ["#1a1512", "#241c17", "#211a15", "#2b221b", "#2e241d", "#3d3026",
    "#3a2e24", "#4d3d30", "#f0e6d8", "#e8c77f", "#a89580", "#7d6c5a", "#e8b04a", "#f6cd7d", "#5c4523",
    "rgba(232,176,74,.14)", "#a7c957", "#e86a5a", "#110d0b"],
  s: {font: "Lato, " + SYS, fs: 12.5, r: 3, rs: 2, bw: 1, rh: 20, bh: 30, bar: "fill", rows: "fill", caps: true},
  look: [1, 0]},
  {id: "verdant", label: "Verdant", t: ["#121a17", "#18231f", "#1b2924", "#22332c", "#1f2c27", "#2a3b34",
    "#25342e", "#33463e", "#e2ece7", "#c9d8d1", "#8aa198", "#66796f", "#4fd1a5", "#8ee5c6", "#2a5446",
    "rgba(79,209,165,.14)", "#a3d977", "#f08a7e", "#0b110f"],
  s: {font: '"IBM Plex Sans", ' + SYS, fs: 12, r: 10, rs: 6, bw: 1, rh: 21, bh: 30, bar: "flat", rows: "fill"},
  look: [0.85, 1]},
  {id: "frost", label: "Frost", t: ["#f5f7fa", "#e8ecf2", "#e9edf3", "#dfe5ee", "#e2e7ee", "#d4dbe5",
    "#cdd5df", "#b5c0ce", "#1d2430", "#2e3747", "#5c6878", "#808b9a", "#2f6fdb", "#1d55b5", "#a9c2ee",
    "rgba(47,111,219,.12)", "#2f8a3e", "#c8324a", "#ffffff"],
  s: {font: "Lato, " + SYS, fs: 12.5, r: 10, rs: 6, bw: 1, rh: 20, bh: 30, bar: "flat", rows: "line"},
  look: [0.8, 2]},
  {id: "contrast", label: "Contrast", t: ["#000000", "#0d0d0d", "#0a0a0a", "#1a1a1a", "#141414", "#2a2a2a",
    "#5a5a5a", "#8a8a8a", "#ffffff", "#ffffff", "#d0d0d0", "#b0b0b0", "#ffd400", "#ffe866", "#8a7300",
    "rgba(255,212,0,.18)", "#3dff7a", "#ff4d6a", "#000000"],
  s: {font: SYS, fs: 13, r: 0, rs: 0, bw: 2, rh: 21, bh: 30, bar: "fill", rows: "fill"}, look: [1, 0]},
  {id: "obsidian", label: "Obsidian", t: ["#0e0c12", "#0e0c12", "#17141c", "#201c27", "#1d1a23", "#2a2532",
    "#2a2531", "#3d3647", "#f2ecf2", "#ffffff", "#9a90a4", "#6e6478", "#ff6a1f", "#ffb36b", "#5a2a12",
    "rgba(255,106,31,.15)", "#9fd27a", "#ff7a8a", "#08070a"],
  s: {font: '"IBM Plex Sans", ' + SYS, fs: 12, r: 14, rs: 4, bw: 1, rh: 21, bh: 32, bar: "flat", rows: "fill",
    fx: "glass"}, look: [0.9, 2]},
  {id: "break", label: "Break", t: ["#000000", "#000000", "#0a0a0a", "#141414", "#111111", "#1c1c1c",
    "#1f1f1f", "#333333", "#d9d4cc", "#f4efe6", "#8a857d", "#5c5c5c", "#e00000", "#ff3a3a", "#6e0000",
    "rgba(224,0,0,.14)", "#8fbf6a", "#ff4d4d", "#000000"],
  s: {font: '"Fira Code", monospace', tfont: "Cinzel, Georgia, serif", fs: 11.5, r: 0, rs: 0, bw: 1, rh: 21, bh: 34,
    bar: "flat", rows: "fill", fx: "blood", caps: true}, look: [1, 0]},
].map(th => {
  const s = {...th.s};
  delete s.fx;
  return {...th, s};
});

const PROF_VARS = [1, 2, 3, 4, 5, 6, 7, 8, 9].map(i => "--prof-" + i);
// A compiled s cut to the keys the old shape had (the new fields are tested below).
const oldShape = (s, want) => Object.fromEntries(Object.keys(want).map(k => [k, s[k]]));
const noProf = fx => ({classes: fx.classes, vars: Object.fromEntries(Object.entries(fx.vars).filter(([k]) => !k.startsWith("--prof-")))});
const byId = id => Th.BUILTIN.find(f => f.id === id);
const compiled = id => Th.compile(byId(id));

test("BUILTIN: the 9 built-ins as theme files, in the old order", () => {
  assert.deepStrictEqual(Th.BUILTIN.map(f => f.id), BEFORE.map(b => b.id));
  for (const f of Th.BUILTIN) assert.strictEqual(f.format, 1);
});

test("BUILTIN matches the theme files the Rust validator checks (theme-fixtures.json)", () => {
  const fx = JSON.parse(fs.readFileSync(path.join(__dirname, "../../../crates/axidps-plugins/tests/theme-fixtures.json"), "utf8"));
  for (const f of Th.BUILTIN) {
    const c = fx.find(x => x.name === "built-in " + f.id);
    assert.ok(c, f.id);
    assert.deepStrictEqual(f, c.theme, f.id);
  }
});

test("compile(midnight) gives today's THEMES[0] t, s and look", () => {
  const c = compiled("midnight");
  assert.strictEqual(c.id, "midnight");
  assert.strictEqual(c.label, "Midnight");
  assert.deepStrictEqual(c.t, BEFORE[0].t);
  assert.deepStrictEqual(oldShape(c.s, BEFORE[0].s), BEFORE[0].s);
  assert.deepStrictEqual(c.look, BEFORE[0].look);
  assert.deepStrictEqual(c.fx.classes, []);
  assert.deepStrictEqual(Object.keys(c.fx.vars), PROF_VARS);
});

test("compile gives every built-in's t, s and look as before", () => {
  for (const b of BEFORE) {
    const c = compiled(b.id);
    assert.strictEqual(c.id, b.id);
    assert.strictEqual(c.label, b.label);
    assert.deepStrictEqual(c.t, b.t, b.id + " t");
    assert.deepStrictEqual(oldShape(c.s, b.s), b.s, b.id + " s");
    assert.deepStrictEqual(c.look, b.look, b.id + " look");
  }
  // Only Obsidian and Break have effects.
  for (const id of ["midnight", "glass", "terminal", "ember", "verdant", "frost", "contrast"])
    assert.deepStrictEqual(noProf(compiled(id).fx), {classes: [], vars: {}}, id);
});

test("Obsidian: window light, lava edge, no name edge, your own name in accent-hi", () => {
  const fx = compiled("obsidian").fx;
  for (const k of ["fx-light", "fx-edge", "fx-noedge", "fx-mename"]) assert.ok(fx.classes.includes(k), k);
  for (const k of ["fx-blood", "fx-seam", "fx-bleach"]) assert.ok(!fx.classes.includes(k), k);
  assert.strictEqual(fx.vars["--fx-edge"],
    "linear-gradient(to right, rgba(255,61,0,0), #ff3d00 25%, #ffb300 50%, #ff3d00 75%, rgba(255,61,0,0))");
  assert.strictEqual(fx.vars["--fx-light"], "rgba(140,105,160,.2)");
  assert.strictEqual(fx.vars["--me-name"], "var(--accent-hi)");
});

test("Break: its own blood stops, seam, bleached icons and spaced title", () => {
  const fx = compiled("break").fx;
  for (const k of ["fx-blood", "fx-seam", "fx-bleach", "fx-noedge", "fx-tsp", "fx-tscale"]) assert.ok(fx.classes.includes(k), k);
  for (const k of ["fx-light", "fx-edge", "fx-mename"]) assert.ok(!fx.classes.includes(k), k);
  assert.strictEqual(fx.vars["--blood-a"], "#1a0000");
  assert.strictEqual(fx.vars["--blood-b"], "#5a0000");
  assert.strictEqual(fx.vars["--blood-end"], "#c00000");
  assert.strictEqual(fx.vars["--blood-me-a"], "#2a0000");
  assert.strictEqual(fx.vars["--blood-me-b"], "#7a0000");
  assert.strictEqual(fx.vars["--blood-me-end"], "#ff2020");
  assert.strictEqual(fx.vars["--fx-seam"],
    "linear-gradient(to right, rgba(224,0,0,0) 30%, #e00000 30%, #e00000 70%, rgba(224,0,0,0) 70%)");
  assert.strictEqual(fx.vars["--fx-seam-line"], "#3a0000");
  assert.strictEqual(fx.vars["--tsp"], ".28em");
  assert.strictEqual(fx.vars["--tscale"], "1.1");
});

test("bloodStops: derived from accent and accent-line, as the Rust validator does", () => {
  const brk = byId("break");
  const want = {from: "#1c0000", to: "#580000", end: "#be0000", meFrom: "#2c0000", meTo: "#790000", meEnd: "#e42020"};
  // From the compiled tokens and from the file's colours alike.
  assert.deepStrictEqual(Th.bloodStops(compiled("break").t), want);
  assert.deepStrictEqual(Th.bloodStops(brk.colours), want);
  // A theme with blood bars and no explicit stops uses the derived ones.
  const noBlood = {...brk};
  delete noBlood.blood;
  const fx = Th.compile(noBlood).fx;
  assert.deepStrictEqual([fx.vars["--blood-a"], fx.vars["--blood-b"], fx.vars["--blood-end"]], ["#1c0000", "#580000", "#be0000"]);
  assert.deepStrictEqual([fx.vars["--blood-me-a"], fx.vars["--blood-me-b"], fx.vars["--blood-me-end"]], ["#2c0000", "#790000", "#e42020"]);
  // Channels cap at 255 and use Math.round.
  const t = Array(19).fill("#000000");
  t[12] = "#ffffff"; t[14] = "#ffffff";
  assert.deepStrictEqual(Th.bloodStops(t), {from: "#404040", to: "#cccccc", end: "#d9d9d9", meFrom: "#666666", meTo: "#ffffff", meEnd: "#ffffff"});
});

test("edgeGlow and titleSeam with fewer colours", () => {
  const base = byId("midnight");
  const one = Th.compile({...base, effects: {edgeGlow: ["#102030"], titleSeam: ["#405060"]}}).fx;
  assert.strictEqual(one.vars["--fx-edge"], "linear-gradient(to right, rgba(16,32,48,0), #102030 25%, #102030 75%, rgba(16,32,48,0))");
  assert.strictEqual(one.vars["--fx-seam"], "linear-gradient(to right, rgba(64,80,96,0) 30%, #405060 30%, #405060 70%, rgba(64,80,96,0) 70%)");
  // No second seam colour: the title bar keeps its usual bottom line.
  assert.strictEqual(one.vars["--fx-seam-line"], "var(--line)");
  const two = Th.compile({...base, effects: {edgeGlow: ["#102030", "#405060"]}}).fx;
  assert.strictEqual(two.vars["--fx-edge"], "linear-gradient(to right, rgba(16,32,48,0), #102030 25%, #405060 75%, rgba(64,80,96,0))");
});

test("pack fonts take their scoped family; unknown fonts fall back to IBM Plex Sans", () => {
  const base = byId("midnight");
  const c = Th.compile({...base, font: "Grenze-Bold", titleFont: "Grenze-Bold"}, {"Grenze-Bold": "axp-kappa.forge-Grenze-Bold"});
  assert.strictEqual(c.s.font, '"axp-kappa.forge-Grenze-Bold", ' + SYS);
  assert.strictEqual(c.s.tfont, '"axp-kappa.forge-Grenze-Bold", ' + SYS);
  assert.strictEqual(Th.compile({...base, font: "Nope"}).s.font, '"IBM Plex Sans", ' + SYS);
  assert.strictEqual(Th.compile({...base, titleFont: "Cinzel"}).s.tfont, "Cinzel, Georgia, serif");
});

test("compile never throws: garbage gives Midnight", () => {
  const mid = compiled("midnight");
  for (const bad of [{}, null, undefined, 42, "x", [], {id: "x", colours: {bg: "#000000"}}, {colours: null}]) {
    assert.deepStrictEqual(Th.compile(bad), mid, JSON.stringify(bad));
  }
  // A partly broken file keeps what's good and takes Midnight's values for the rest.
  const c = Th.compile({...byId("frost"), size: "big", look: 7, effects: {edgeGlow: "red"}, rows: "zig"});
  assert.strictEqual(c.id, "frost");
  assert.strictEqual(c.s.fs, 12);
  assert.strictEqual(c.s.rows, "fill");
  assert.deepStrictEqual(c.look, [0.94, 1]);
  assert.deepStrictEqual(noProf(c.fx), {classes: [], vars: {}});
});

test("labels pass through unchanged (ui.js escapes them where drawn)", () => {
  const c = Th.compile({...byId("midnight"), id: "x", label: "<script>alert(1)</script>"});
  assert.strictEqual(c.label, "<script>alert(1)</script>");
});

test("applyFx: sets a theme's classes and variables and clears the last theme's", () => {
  const classes = new Set(["caps", "bar-flat"]);
  const vars = new Map([["--bg", "#000"]]);
  const body = {classList: {add: c => classes.add(c), remove: c => classes.delete(c)}};
  const style = {setProperty: (k, v) => vars.set(k, v), removeProperty: k => vars.delete(k)};
  Th.applyFx(compiled("break").fx, body, style);
  assert.ok(classes.has("fx-blood") && classes.has("fx-bleach"));
  assert.strictEqual(vars.get("--blood-a"), "#1a0000");
  Th.applyFx(compiled("midnight").fx, body, style);
  assert.deepStrictEqual([...classes].filter(c => c.startsWith("fx-")), []);
  assert.deepStrictEqual([...vars.keys()].filter(k => !k.startsWith("--prof-")), ["--bg"]);
  assert.strictEqual(vars.get("--prof-1"), "#72c1d9");
  assert.ok(classes.has("caps") && classes.has("bar-flat"), "other classes stay");
  // Every class and variable compile can make is one applyFx clears.
  for (const id of ["obsidian", "break"]) {
    const fx = compiled(id).fx;
    for (const k of fx.classes) assert.ok(Th.FX_CLASSES.includes(k), k);
    for (const k of Object.keys(fx.vars)) assert.ok(Th.FX_VARS.includes(k), k);
  }
});

test("the page loads themes.js before ui.js and draws effects from generic rules", () => {
  const html = fs.readFileSync(path.join(__dirname, "index.html"), "utf8");
  const ui = fs.readFileSync(path.join(__dirname, "ui.js"), "utf8");
  assert.ok(html.indexOf('<script src="themes.js">') > 0 && html.indexOf('<script src="themes.js">') < html.indexOf('<script src="ui.js">'));
  assert.doesNotMatch(html, /theme-(obsidian|break)/);
  assert.doesNotMatch(html, /#3a0000|#ff3d00|#1a0000/, "no theme's colours in the CSS");
  assert.match(ui, /const THEMES = axidpsThemes\.BUILTIN\.map\(f => axidpsThemes\.compile\(f\)\);/);
  assert.doesNotMatch(ui, /"theme-" \+/);
  assert.doesNotMatch(ui, /theme\.s\.fx/);
  assert.match(ui, /axidpsThemes\.applyFx\(theme\.fx, document\.body, root\)/);
});

// An effect paints over a window or its title bar, never instead of it: the background shorthand
// resets background-color, so a "fill" title bar with a titleSeam would lose its colour. Effects on
// those boxes use longhands (background-image and friends); ::after boxes are the effect's own.
test("effect rules on windows and title bars keep the theme's background colour", () => {
  const html = fs.readFileSync(path.join(__dirname, "index.html"), "utf8");
  const rules = [...html.matchAll(/(body\.fx-[^{]*)\{([^}]*)\}/g)].map(m => ({sel: m[1].trim(), body: m[2]}));
  const seam = rules.find(r => r.sel.startsWith("body.fx-seam .win:not(.bare) > .bar"));
  assert.ok(seam, "the titleSeam rule");
  assert.match(seam.body, /background-image: var\(--fx-seam\);/);
  assert.match(seam.body, /background-position: left bottom;/);
  assert.match(seam.body, /background-size: 100% 1px;/);
  assert.match(seam.body, /background-repeat: no-repeat;/);
  for (const r of rules) {
    if (r.sel.split(",").every(s => s.trim().endsWith("::after"))) continue;
    assert.doesNotMatch(r.body, /(^|[\s;])background:/, r.sel);
  }
  // A fill title bar takes its colour from .bar's own rule, which the seam rule no longer resets.
  assert.match(html, /\.bar \{ height: var\(--bh\);[^}]*background: var\(--bar\);/);
  assert.ok(compiled("ember").s.bar === "fill");
  const fillSeam = Th.compile({...byId("ember"), effects: {titleSeam: ["#e00000"]}});
  assert.strictEqual(fillSeam.s.bar, "fill");
  assert.ok(fillSeam.fx.classes.includes("fx-seam"));
});

// ---- pack themes (Task 7): a content pack's themes next to the built-ins ----------------------

const forgeFile = (extra) => Object.assign({}, byId("midnight"), {id: "forge", label: "Forge", font: "Grenze-Bold",
  colours: Object.assign({}, byId("midnight").colours, {bg: "#ff0000"})}, extra);
const forgePack = (extra) => Object.assign({id: "kappa.forge", name: "Kappa's Forge", version: "1.0.0", windows: [],
  themes: [forgeFile()]}, extra);
const FORGE_FONTS = [{plugin: "kappa.forge", family: "axp-kappa.forge-Grenze-Bold", data: "data:font/woff2;base64,AAAA"}];

test("allThemes: built-ins first, then each pack's themes with its id and name", () => {
  const all = Th.allThemes([{id: "x.plain", name: "Plain", themes: []}, forgePack()], FORGE_FONTS);
  assert.deepStrictEqual(all.map(e => e.theme.id), Th.BUILTIN.map(f => f.id).concat("kappa.forge/forge"));
  assert.deepStrictEqual(all.slice(0, 9).map(e => e.pack), Array(9).fill(null));
  assert.deepStrictEqual(all[9].pack, {id: "kappa.forge", name: "Kappa's Forge"});
  assert.strictEqual(all[9].theme.label, "Forge");
  assert.strictEqual(all[9].theme.t[0], "#ff0000");
  assert.strictEqual(all[9].theme.s.font, '"axp-kappa.forge-Grenze-Bold", ' + SYS);
  // A pack with an error, a bad entry or no themes adds nothing; a bad file is skipped, not Midnight.
  const odd = Th.allThemes([null, {id: "a.b", error: "broken", themes: [forgeFile()]}, {id: "c.d", themes: "no"},
    {id: "e.f", themes: [{id: "Bad Id"}, forgeFile({id: "ok"})]}], []);
  assert.deepStrictEqual(odd.slice(9).map(e => e.theme.id), ["e.f/ok"]);
});

test("resolveTheme: a pack theme by its full id; built-ins by their own", () => {
  const packs = [forgePack()];
  const t = Th.resolveTheme("kappa.forge/forge", packs, FORGE_FONTS);
  assert.strictEqual(t.id, "kappa.forge/forge");
  assert.strictEqual(t.t[0], "#ff0000");
  assert.strictEqual(Th.resolveTheme("break", packs).id, "break");
  assert.strictEqual(Th.resolveTheme("nope", packs).id, "midnight");
  assert.strictEqual(Th.resolveTheme(undefined, undefined).id, "midnight");
});

// Review Focus 1: the pack goes (off, removed, failed) while its theme is in use.
test("resolveTheme: a missing pack gives Midnight, the saved choice stays, and it comes back", () => {
  const saved = {theme: "kappa.forge/forge"};
  const gone = Th.resolveTheme(saved.theme, []);
  assert.strictEqual(gone.id, "midnight");
  assert.strictEqual(saved.theme, "kappa.forge/forge");
  // Switched off: the host sends it with no themes.
  assert.strictEqual(Th.resolveTheme(saved.theme, [forgePack({themes: []})]).id, "midnight");
  assert.strictEqual(saved.theme, "kappa.forge/forge");
  assert.strictEqual(Th.resolveTheme(saved.theme, [forgePack()], FORGE_FONTS).id, "kappa.forge/forge");
  // ui.js leaves saved.theme alone: applyTheme resolves, restore keeps a pack id it can't see yet.
  const ui = fs.readFileSync(path.join(__dirname, "ui.js"), "utf8");
  const apply = ui.slice(ui.indexOf("function applyTheme()"), ui.indexOf("function applyText()"));
  assert.match(apply, /theme = axidpsThemes\.resolveTheme\(saved\.theme,/);
  assert.doesNotMatch(apply, /saved\.theme =/);
  assert.match(ui, /theme: savedThemeId\(s\.theme\)/);
});

test("rowBars is keyed by the theme's full id", () => {
  const ui = fs.readFileSync(path.join(__dirname, "ui.js"), "utf8");
  assert.match(ui, /const rowStyle = \(\) => saved\.rowBars\[theme\.id\] \|\| theme\.s\.rows;/);
  assert.match(ui, /saved\.rowBars = \{\.\.\.saved\.rowBars, \[theme\.id\]: b\.dataset\.v\}/);
  // and theme.id is the full id for a pack theme
  assert.strictEqual(Th.resolveTheme("kappa.forge/forge", [forgePack()]).id, "kappa.forge/forge");
});

test("fontFaceCss: one rule per font, family names kept to safe characters", () => {
  const css = Th.fontFaceCss([
    {plugin: "kappa.forge", family: "axp-kappa.forge-Grenze-Bold", data: "data:font/woff2;base64,AAAA"},
    {plugin: "kappa.forge", family: 'axp-kappa.forge-Evil"}body{x', data: "data:font/ttf;base64,QUJD"},
    {plugin: "kappa.forge", family: "axp-kappa.forge-Bad", data: "data:text/css;base64,AAAA"},
    {plugin: "kappa.forge", family: "axp-kappa.forge-Worse", data: "data:font/ttf;base64,AA)AA"},
    null,
  ]);
  assert.strictEqual(css,
    '@font-face { font-family: "axp-kappa.forge-Grenze-Bold"; src: url(data:font/woff2;base64,AAAA) format("woff2"); }\n' +
    '@font-face { font-family: "axp-kappa.forge-Evilbodyx"; src: url(data:font/ttf;base64,QUJD) format("truetype"); }');
  assert.strictEqual(Th.fontFaceCss(undefined), "");
});

test("themeFonts: only the fonts the theme uses, for plugin frames' look", () => {
  const fonts = FORGE_FONTS.concat({plugin: "kappa.forge", family: "axp-kappa.forge-Other", data: "data:font/ttf;base64,QQ=="},
    {plugin: "x.y", family: "x.y Grenze-Bold", data: "data:font/ttf;base64,QQ=="});
  const t = Th.resolveTheme("kappa.forge/forge", [forgePack()], fonts);
  assert.deepStrictEqual(Th.themeFonts(t, fonts), [{family: "axp-kappa.forge-Grenze-Bold", data: "data:font/woff2;base64,AAAA"}]);
  const t2 = Th.resolveTheme("kappa.forge/forge", [forgePack({themes: [forgeFile({font: "Lato", titleFont: "Other"})]})], fonts);
  assert.deepStrictEqual(Th.themeFonts(t2, fonts).map(f => f.family), ["axp-kappa.forge-Other"]);
  assert.deepStrictEqual(Th.themeFonts(compiled("break"), fonts), []);
  // A pack can't use another pack's font.
  const t3 = Th.resolveTheme("x.z/forge", [{id: "x.z", name: "Z", themes: [forgeFile()]}], fonts);
  assert.strictEqual(t3.s.font, STACK_PLEX);
});
const STACK_PLEX = '"IBM Plex Sans", ' + SYS;

// The hub never takes a pack theme's colours or font: its rules pin their own (index.html), and
// only the Appearance sample (.lookpv) and the Marketplace cards read the theme's (--th-*, --tfont).
test("hub isolation: a pack theme's bg and font don't reach the hub", () => {
  const t = Th.resolveTheme("kappa.forge/forge", [forgePack()], FORGE_FONTS);
  assert.strictEqual(t.t[0], "#ff0000");
  assert.match(t.s.font, /axp-kappa\.forge-Grenze-Bold/);
  const html = fs.readFileSync(path.join(__dirname, "index.html"), "utf8");
  const hub = /\.win\[data-id="hub"\] \{([^}]*)\}/.exec(html);
  assert.ok(hub, "the hub's own rule");
  assert.match(hub[1], /--bg: #12151b;/);
  assert.match(hub[1], /--font: "IBM Plex Sans"/);
  assert.match(hub[1], /--bg-modal: #12151b;/);
  assert.match(hub[1], /--nav-modal: #161a21;/);
  assert.match(hub[1], /--tip: #0b0d11;/);
  // Every theme variable a hub element reads is pinned by the hub rule: .tip reads --tip.
  for (const v of ["bg", "bar", "raise", "line", "line-hi", "text", "title", "dim", "accent", "tip"])
    assert.match(hub[1], new RegExp("--" + v + ":"), "--" + v + " pinned");
  const css = html.slice(html.indexOf("<style>"), html.indexOf("</style>"));
  for (const m of css.matchAll(/([^{}]+)\{([^}]*)\}/g)) {
    const sel = m[1].replace(/\/\*[\s\S]*?\*\//g, "").trim();
    if (!/\.hub\b/.test(sel) || !/var\(--(tfont|th-font)\b/.test(m[2])) continue;
    assert.ok(sel.split(",").every(s => /\.lookpv|\.mkcard/.test(s)), sel);
  }
});

// Fix round 1: pack font data (up to ~1.3 MB of base64) is checked once per packFonts list, and a
// theme's fonts are a lookup after that: lookOf runs on every render (each feed tick).
test("pack fonts are checked once per list; themeFonts is cached per (theme, list)", () => {
  let reads = 0;
  const font = {plugin: "kappa.forge", family: "axp-kappa.forge-Grenze-Bold"};
  Object.defineProperty(font, "data", {enumerable: true, get() { reads++; return "data:font/woff2;base64,AAAA"; }});
  const list = [font];
  const t = Th.resolveTheme("kappa.forge/forge", [forgePack()], list);
  const first = Th.themeFonts(t, list);
  assert.deepStrictEqual(first, [{family: "axp-kappa.forge-Grenze-Bold", data: "data:font/woff2;base64,AAAA"}]);
  const n = reads;
  assert.ok(n > 0);
  assert.strictEqual(Th.themeFonts(t, list), first, "the same array: no work the second time");
  Th.fontFaceCss(list); Th.packFamilies("kappa.forge", list); Th.resolveTheme("kappa.forge/forge", [forgePack()], list);
  assert.strictEqual(reads, n, "the list isn't read again: it was checked once");
  // A new list (each packFonts call) is checked afresh.
  const list2 = list.slice();
  const second = Th.themeFonts(t, list2);
  assert.notStrictEqual(second, first);
  assert.deepStrictEqual(second, first);
  // Another theme with the same list: its own answer.
  assert.deepStrictEqual(Th.themeFonts(compiled("break"), list2), []);
});

test("toPlugins diffs the look without the font data", () => {
  const ui = fs.readFileSync(path.join(__dirname, "ui.js"), "utf8");
  const fn = ui.slice(ui.indexOf("function toPlugins()"), ui.indexOf("let reportTimer"));
  assert.doesNotMatch(fn, /JSON\.stringify\(lookOf\(\)\)/);
  assert.match(fn, /packFontGen/);
  assert.match(ui, /packFontList = axidpsThemes\.checkFonts\(fonts\);\s*packFontGen\+\+;/);
});

test("old bars map onto the new fields", () => {
  const by = id => Th.compile(Th.BUILTIN.find(f => f.id === id)).s;
  assert.deepStrictEqual([by("midnight").barColour, by("midnight").finish, by("midnight").meBar], ["class", "flat", "same"]);
  assert.deepStrictEqual([by("obsidian").barColour, by("obsidian").finish], ["class", "glass"]);
  assert.deepStrictEqual([by("break").barColour, by("break").strength, by("break").meBar], ["gradient", 1, "bright"]);
  assert.strictEqual(by("midnight").strength, 56 / 255);
  assert.strictEqual(by("obsidian").strength, 85 / 255);
});

test("format 2 keys", () => {
  const f = Object.assign({}, Th.BUILTIN[0], {format: 2, barColour: "one", barOne: "#3A4A6A", finish: "glass",
    barStrength: 0.5, meBar: "own", meBarColour: "#7a1a1a", names: "class", classColours: {thief: "#00ff00"},
    effects: {icons: "hidden"}});
  const c = Th.compile(f);
  assert.deepStrictEqual([c.s.barColour, c.s.barOne, c.s.finish, c.s.strength, c.s.meBar, c.s.meBarColour, c.s.names],
    ["one", "#3a4a6a", "glass", 0.5, "own", "#7a1a1a", "class"]);
  assert.strictEqual(c.s.prof[5], "#00ff00");
  assert.strictEqual(c.s.prof[1], "#72c1d9");
  assert.strictEqual(c.s.prof[0], "#888");
  for (const k of ["fx-noicons", "fx-names", "fx-meown"]) assert.ok(c.fx.classes.includes(k), k);
  assert.strictEqual(c.fx.vars["--prof-5"], "#00ff00");
  assert.strictEqual(c.fx.vars["--me-bar"], "#7a1a1a");
  assert.strictEqual(c.s.bars, undefined, "the temporary s.bars alias is gone");
});

test("every theme sets all nine --prof vars", () => {
  for (const f of Th.BUILTIN) for (let i = 1; i <= 9; i++) assert.ok(Th.compile(f).fx.vars["--prof-" + i], f.id + i);
});

// The overlay's row bars (rowBar), from the compiled fields.
test("rowBar draws old themes as before", () => {
  const s = id => Th.compile(Th.BUILTIN.find(f => f.id === id)).s;
  assert.strictEqual(Th.rowBar(s("midnight"), "#72c1d9", 40, "fill", false),
    "linear-gradient(to right, #72c1d938 40%, transparent 40%)");
  assert.strictEqual(Th.rowBar(s("obsidian"), "#72c1d9", 40, "fill", false),
    "linear-gradient(to right, transparent 38%, #72c1d9 38%, #72c1d9 40%, transparent 40%), " +
    "linear-gradient(to bottom, rgba(255,255,255,.1), rgba(255,255,255,0) 75%) left top / 40% 100% no-repeat, " +
    "linear-gradient(to right, #72c1d955 40%, transparent 40%)");
  assert.strictEqual(Th.rowBar(s("break"), "#72c1d9", 40, "fill", false),
    "linear-gradient(to right, transparent 38%, var(--blood-end) 38%, var(--blood-end) 40%, transparent 40%), " +
    "linear-gradient(to right, var(--blood-a) 0%, var(--blood-b) 40%, transparent 40%)");
  assert.strictEqual(Th.rowBar(s("midnight"), "#72c1d9", 40, "line", false),
    "linear-gradient(to right, #72c1d9 40%, transparent 40%) left bottom / 100% 2px no-repeat");
});
test("rowBar: one colour, brighter me, own me", () => {
  const s = Object.assign({}, Th.compile(Th.BUILTIN[0]).s, {barColour: "one", barOne: "#204060", strength: 0.5});
  assert.strictEqual(Th.rowBar(s, "#72c1d9", 50, "fill", false), "linear-gradient(to right, #20406080 50%, transparent 50%)");
  assert.strictEqual(Th.rowBar(Object.assign({}, s, {meBar: "bright"}), "#72c1d9", 50, "fill", true),
    "linear-gradient(to right, #6e839880 50%, transparent 50%)");
  assert.strictEqual(Th.rowBar(Object.assign({}, s, {meBar: "own", meBarColour: "#7a1a1a"}), "#72c1d9", 50, "fill", true),
    "linear-gradient(to right, #7a1a1aff 50%, transparent 50%)");
});
test("a one-colour bar with no colour falls back to class; a faded gradient fades its stops", () => {
  const base = {id: "x", label: "X", format: 2, colours: Object.fromEntries(Th.TOKENS.map((k, i) => [k, Th.compile(Th.BUILTIN[0]).t[i]]))};
  assert.strictEqual(Th.compile({...base, barColour: "one"}).s.barColour, "class");
  const g = Th.compile({...base, barColour: "gradient", barStrength: 0.5});
  assert.match(g.fx.vars["--blood-a"], /^rgba\(\d+,\d+,\d+,\.5\)$/);
  assert.match(g.fx.vars["--blood-end"], /^#/);
  assert.ok(!Th.FX_CLASSES.includes("fx-mebright"));
});

test("hidden icons hide spec icons only", () => {
  const ui = fs.readFileSync(path.join(__dirname, "ui.js"), "utf8");
  const html = fs.readFileSync(path.join(__dirname, "index.html"), "utf8");
  assert.strictEqual((ui.match(/<img class="(?:sk )?spec" src="icons\//g) || []).length, 4,
    "every spec icon in a name cell and the details header has class spec");
  assert.doesNotMatch(ui, /<img (?:class="sk" )?src="icons\/\$\{encodeURIComponent\((?:p\.|r\.)?spec\)/);
  assert.match(html, /body\.fx-noicons td\.name img\.spec:not\(\.tsamp \*\), body\.fx-noicons \.bl \.n img\.spec, body\.fx-noicons \.dhead \.who img\.spec,\s*[^{]*tsamp\.fx-noicons td\.name img\.spec \{ display: none; \}/);
  assert.doesNotMatch(html, /fx-noicons td\.name img,/);
});

test("the look sent to plugins carries the theme's class colours", () => {
  const ui = fs.readFileSync(path.join(__dirname, "ui.js"), "utf8");
  const fn = ui.slice(ui.indexOf("function lookOf()"), ui.indexOf("const sentToPlugins"));
  assert.match(fn, /prof: theme\.s\.prof/);
});

test("barStrength clamps to 0.2-1, as the theme check does", () => {
  const base = {id: "x", label: "X", format: 2, colours: Object.fromEntries(Th.TOKENS.map((k, i) => [k, Th.compile(Th.BUILTIN[0]).t[i]]))};
  assert.strictEqual(Th.compile({...base, barStrength: 0}).s.strength, 0.2);
  assert.strictEqual(Th.compile({...base, barStrength: 0.1}).s.strength, 0.2);
  assert.strictEqual(Th.compile({...base, barStrength: 0.5}).s.strength, 0.5);
  assert.strictEqual(Th.compile({...base, barStrength: 3}).s.strength, 1);
});

test("a gradient with meBar same marks your row plain (fx-mesame); Break is unchanged", () => {
  const base = {id: "x", label: "X", format: 2, colours: Object.fromEntries(Th.TOKENS.map((k, i) => [k, Th.compile(Th.BUILTIN[0]).t[i]]))};
  assert.ok(Th.FX_CLASSES.includes("fx-mesame"));
  assert.ok(Th.compile({...base, barColour: "gradient", meBar: "same"}).fx.classes.includes("fx-mesame"));
  assert.ok(!Th.compile({...base, barColour: "gradient"}).fx.classes.includes("fx-mesame"), "gradient defaults to bright");
  assert.ok(!Th.compile({...base, barColour: "gradient", meBar: "bright"}).fx.classes.includes("fx-mesame"));
  assert.ok(!Th.compile({...base, meBar: "same"}).fx.classes.includes("fx-mesame"), "only with a gradient");
  const brk = Th.compile(Th.BUILTIN.find(f => f.id === "break")).fx;
  assert.ok(!brk.classes.includes("fx-mesame"));
  assert.ok(brk.classes.includes("fx-blood"));
});

test("your name is white on your own and your bright gradient bar, in bars windows and tables", () => {
  const html = fs.readFileSync(path.join(__dirname, "index.html"), "utf8");
  assert.match(html, /body\.fx-blood:not\(\.fx-mesame\) tr\.me td:not\(\.tsamp \*\), body\.fx-blood:not\(\.fx-mesame\) \.bl\.me,\s*[^{]*tsamp\.fx-blood:not\(\.fx-mesame\) tr\.me td \{ color: #ffffff; font-weight: 600; \}/);
  assert.match(html, /body\.fx-blood:not\(\.fx-mesame\) \.bl\.me \.n, body\.fx-blood:not\(\.fx-mesame\) tr\.me td\.name:not\(\.tsamp \*\),\s*body\.fx-meown \.bl\.me \.n, body\.fx-meown tr\.me td\.name:not\(\.tsamp \*\),[^{]*\{ color: #fff; \}/);
  // It comes after the rules it has to beat at equal weight (meName, class names).
  const white = html.indexOf("body.fx-meown .bl.me .n, body.fx-meown tr.me td.name");
  assert.ok(white > html.indexOf("body.fx-mename tr.me td.name") && white > html.indexOf("body.fx-names td.name"));
});

// ---- My themes: the player's own theme files, after the packs ---------------------------------

const myFile = (extra) => Object.assign(JSON.parse(JSON.stringify(byId("midnight"))), {id: "mine", label: "Mine"}, extra);

test("allThemes: My themes come after the packs as my/<id>, failing contrast or not", () => {
  // Text the colour of the background: the check fails it, but it compiles and lists.
  const hard = myFile({id: "hard", label: "Hard", colours: Object.assign({}, byId("midnight").colours, {text: "#12151b"})});
  const mine = [{file: myFile(), problems: []}, {file: hard, problems: ["contrast: text on bg is 1.0:1, needs 7:1"]},
    {file: {id: "Bad Id"}, problems: []}, null, {problems: []}];
  const all = Th.allThemes([forgePack()], FORGE_FONTS, mine);
  assert.deepStrictEqual(all.map(e => e.theme.id), Th.BUILTIN.map(f => f.id).concat("kappa.forge/forge", "my/mine", "my/hard"));
  const my = all.filter(e => e.mine);
  assert.deepStrictEqual(my.map(e => e.pack), [{id: "my", name: "My themes"}, {id: "my", name: "My themes"}]);
  assert.deepStrictEqual(my[1].problems, ["contrast: text on bg is 1.0:1, needs 7:1"]);
  assert.deepStrictEqual(my[0].problems, []);
  assert.strictEqual(my[1].theme.t[TOKENS_TEXT], "#12151b");
  assert.strictEqual(my[1].theme.label, "Hard");
  // Each entry keeps its file (for copies, codes and files); built-ins and packs too.
  assert.strictEqual(my[0].file.id, "mine");
  assert.strictEqual(all[0].file.id, "midnight");
  assert.strictEqual(all[9].file.id, "forge");
  assert.ok(!all[0].mine && !all[9].mine);
  // No list: no My themes.
  assert.strictEqual(Th.allThemes([], []).length, Th.BUILTIN.length);
  assert.strictEqual(Th.allThemes([], [], "no").length, Th.BUILTIN.length);
});
const TOKENS_TEXT = Th.TOKENS.indexOf("text");

test("resolveTheme: a My theme by my/<id>, Midnight when it's gone", () => {
  const mine = [{file: myFile({colours: Object.assign({}, byId("midnight").colours, {bg: "#00ff00"})}), problems: []}];
  const t = Th.resolveTheme("my/mine", [], [], mine);
  assert.strictEqual(t.id, "my/mine");
  assert.strictEqual(t.t[0], "#00ff00");
  assert.strictEqual(Th.resolveTheme("my/mine", [], [], []).id, "midnight");
  assert.strictEqual(Th.resolveTheme("my/mine", [], []).id, "midnight");
  // A built-in's own id never finds a My theme with the same id.
  assert.strictEqual(Th.resolveTheme("midnight", [], [], [{file: myFile({id: "midnight"}), problems: []}]).t[0], "#12151b");
});

test("ui.js keeps a saved my/<id> and resolves with My themes", () => {
  const ui = fs.readFileSync(path.join(__dirname, "ui.js"), "utf8");
  const src = ui.slice(ui.indexOf("const savedThemeId"), ui.indexOf("// The token values applyTheme"));
  const savedThemeId = new Function("THEMES", "return " + src.slice(src.indexOf("id =>")).replace(/;\s*$/, ""))(
    Th.BUILTIN.map(f => ({id: f.id})));
  assert.strictEqual(savedThemeId("my/mine"), "my/mine");
  assert.strictEqual(savedThemeId("my/Bad"), "midnight");
  assert.strictEqual(savedThemeId("kappa.forge/forge"), "kappa.forge/forge");
  assert.match(ui, /theme = axidpsThemes\.resolveTheme\(saved\.theme, pluginHost\.list, packFontList, myThemeList\)/);
});

test("deleting the theme in use: it falls back to Midnight and other saved ids are untouched", () => {
  assert.strictEqual(Th.resolveTheme("my/gone", [], undefined, []).id, "midnight");
  assert.strictEqual(Th.resolveTheme("break", [], undefined, []).id, "break");
  assert.strictEqual(Th.resolveTheme("kappa.forge/forge", [], undefined, []).id, "midnight");
});
