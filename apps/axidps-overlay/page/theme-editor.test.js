const test = require("node:test");
const assert = require("node:assert");
const B = require("./themes.js");
const C = require("./themecheck.js");
const E = require("./theme-edit.js");
const T = require("./theme-editor.js");

const midnight = () => JSON.parse(JSON.stringify(B.BUILTIN[0]));
const ok = f => C.check(JSON.stringify(f), []).ok;
// A tiny G that returns recognisable strings.
const G = {
  group: (title, rows, foot, extra) => `[group ${title}${extra || ""}]${rows.filter(Boolean).join("")}${foot || ""}[/group]`,
  row: (label, ctl, o = {}) => `<row ${label}>${o.sub || ""}${ctl || ""}</row>`,
  seg: (opts, v, attrs) => `<seg ${attrs || ""}>${opts.map(([o, l]) => (String(o) === String(v) ? `*${l}*` : l)).join("|")}</seg>`,
  pop: (w, id, opts, v) => `<popbtn ${id}>${(opts.find(([o]) => String(o) === String(v)) || opts[0])[1]}</popbtn>${w.popOpen === id ? opts.map(o => o[1]).join("|") : ""}`,
  tog: (on, attrs) => `<tog ${on ? "on" : "off"} ${attrs || ""}>`,
  disc: (w, id, label, body) => `<disc ${id}>${label}${w.disc && w.disc[id] ? body : ""}</disc>`,
};
const st = (file, tab, extra) => Object.assign({file, tab, advanced: {}, host: {publish: false, online: true}}, extra);
const page = (file, tab, extra) => T.html(st(file, tab, extra), G);

test("each tab shows its rows' labels", () => {
  const m = midnight();
  const c = page(m, "colours", {advanced: {colours: true}});
  for (const l of ["Pick a background and an accent, and AxiDPS fills in the other 17 so everything stays readable.",
    "Fill in the rest", "Background", "Accent", "Good", "Bad", "Titles", "Text", "Dim text", "Faint text",
    "Title bar", "Raised", "Raised hover", "Buttons", "Buttons hover", "Lines", "Lines strong", "Accent bright",
    "Accent dark", "Accent soft", "Tooltip"]) assert.ok(c.includes(l), l);
  const b = page(m, "bars", {advanced: {bars: true}});
  for (const l of ["Colour by", "Class", "One colour", "Gradient", "Finish", "Flat", "Glass", "Strength", "Shape",
    "Behind name", "Line", "Whole row", "Your row", "Like others", "Brighter", "Own colour", "Class colours",
    "Reset", "Colour-blind friendly set"]) assert.ok(b.includes(l), l);
  const n = page(m, "names", {});
  for (const l of ["Name colour", "Text", "Class", "Your name", "Accent", "Bright", "Green", "Class edge", "Spec icons",
    "Colour", "Grey", "Hidden"]) assert.ok(n.includes(l), l);
  const t = page(m, "title", {});
  for (const l of ["Style", "Flat", "Filled", "Accent line", "Font", "Capitals", "Letter spacing", "Size", "Height", "Seam"])
    assert.ok(t.includes(l), l);
  const s = page(m, "shape", {});
  for (const l of ["Font", "Text size", "Row height", "Window corners", "Button corners", "Border", "None", "Thin",
    "Thick", "Starting look", "Transparency", "Blur behind"]) assert.ok(s.includes(l), l);
  const e = page(m, "effects", {});
  for (const l of ["Window light", "Edge glow"]) assert.ok(e.includes(l), l);
  for (const l of ["Colours", "Bars", "Names", "Title bar", "Shape", "Effects"]) assert.ok(page(m, "colours", {}).includes(l), l);
});

test("the Colours tab hides Advanced until opened; the gradient shows three stops", () => {
  const m = midnight();
  assert.ok(!page(m, "colours", {}).includes("Raised hover"));
  const g = T.html(st(E.setBars(m, Object.assign(E.barModel(m), {colour: "gradient"})), "bars"), G);
  assert.ok(g.includes("Start") && g.includes("Middle") && g.includes("Bright end"));
  assert.ok(!page(m, "bars", {}).includes("Middle"));
});

test("colour controls are swatches with the hex shown", () => {
  const h = page(midnight(), "colours", {});
  assert.ok(h.includes('type="color"') && h.includes("#12151b"));
  assert.ok(h.includes('data-ted="set"') && h.includes('data-path="colours.bg"'));
});

test("fill gives a passing file; fix repairs a failing one", () => {
  const m = midnight();
  const bad = E.set(m, "colours.text", "#2a2f38");
  assert.ok(!ok(bad));
  const f = T.handle(st(bad, "colours"), {kind: "fix"});
  assert.ok(f.changed && ok(f.state.file));
  const m2 = E.set(E.set(m, "colours.bg", "#f4efe6"), "colours.accent", "#2c6e49");
  const r = T.handle(st(m2, "colours"), {kind: "fill"});
  assert.ok(r.changed && ok(r.state.file));
  assert.deepStrictEqual(r.state.problems, []);
});

test("bars: One colour defaults barOne to the accent; strength and finish apply", () => {
  const m = midnight();
  const r = T.handle(st(m, "bars"), {kind: "bars", path: "colour", value: "one"});
  assert.strictEqual(r.state.file.barColour, "one");
  assert.strictEqual(r.state.file.barOne, m.colours.accent);
  assert.strictEqual(r.state.file.format, 2);
  const g = T.handle(r.state, {kind: "bars", path: "finish", value: "glass"});
  assert.strictEqual(g.state.file.finish, "glass");
  const s = T.handle(g.state, {kind: "bars", path: "strength", value: 0.5});
  assert.strictEqual(s.state.file.barStrength, 0.5);
  const x = T.handle(s.state, {kind: "bars", path: "meBar", value: "own"});
  assert.strictEqual(x.state.file.meBar, "own");
  assert.ok(x.state.file.meBarColour);
});

test("set, tab, advanced, classReset, colourBlind", () => {
  const m = midnight();
  const t = T.handle(st(m, "colours"), {kind: "tab", value: "bars"});
  assert.strictEqual(t.state.tab, "bars"); assert.ok(!t.changed);
  const a = T.handle(t.state, {kind: "advanced", value: "bars"});
  assert.strictEqual(a.state.advanced.bars, true);
  const s = T.handle(st(m, "names"), {kind: "set", path: "names", value: "class"});
  assert.strictEqual(s.state.file.names, "class"); assert.strictEqual(s.state.file.format, 2); assert.ok(s.changed);
  const cb = T.handle(st(m, "bars"), {kind: "colourBlind"});
  assert.strictEqual(Object.keys(cb.state.file.classColours).length, 9);
  const r = T.handle(cb.state, {kind: "classReset"});
  assert.strictEqual(r.state.file.classColours, undefined);
  assert.strictEqual(r.state.file.format, 1);
  assert.ok(!T.handle(st(m, "bars"), {kind: "classReset"}).changed);
});

test("the check panel lists plain problems and Fix it; ok shows the tick", () => {
  const m = midnight();
  assert.ok(page(m, "colours").includes("✓ Easy to read"));
  const bad = E.set(m, "colours.text", "#2a2f38");
  const h = page(bad, "colours");
  const first = E.plain(C.check(JSON.stringify(bad), []).problems[0]);
  assert.ok(h.includes(first.replace(/&/g, "&amp;")) || h.includes(first));
  assert.ok(h.includes("Fix it") && h.includes('data-ted="fix"'));
  assert.ok(!h.includes("✓ Easy to read"));
});

test("toolbar: copy, save, and publish only when the host can, disabled with a tip", () => {
  const m = midnight(), bad = E.set(m, "colours.text", "#2a2f38");
  const h = page(m, "colours", {host: {publish: false}});
  assert.ok(h.includes('data-ted="copy"') && h.includes('data-ted="save"') && !h.includes('data-ted="publish"'));
  const p = page(bad, "colours", {host: {publish: true, online: true}});
  const tag = p.match(/<button[^>]*data-ted="publish"[^>]*>/)[0];
  assert.ok(/disabled/.test(tag));
  assert.ok(tag.includes(`data-tip="${E.plain(C.check(JSON.stringify(bad), []).problems[0])}"`));
  const off = page(m, "colours", {host: {publish: true, online: false}}).match(/<button[^>]*data-ted="publish"[^>]*>/)[0];
  assert.ok(/disabled/.test(off) && off.includes("You&#39;re offline.") || off.includes("You're offline."));
  const live = page(m, "colours", {host: {publish: true, online: true}}).match(/<button[^>]*data-ted="publish"[^>]*>/)[0];
  assert.ok(!/disabled/.test(live));
  const busy = page(m, "colours", {busy: "save"}).match(/<button[^>]*data-ted="save"[^>]*>/)[0];
  assert.ok(/disabled/.test(busy));
});

test("the sample matches the windows: rows, me, professions, fx classes, vars", () => {
  const m = midnight();
  const s = T.sample(m);
  assert.ok((s.match(/<tr/g) || []).length >= 6);
  assert.strictEqual((s.match(/class="me"/g) || []).length, 1);
  assert.ok((s.match(/td class="l name"/g) || []).length >= 5);
  assert.ok(s.includes('class="spec"') && s.includes("--pc:"));
  assert.ok(s.includes(B.scopeVars(B.compile(m)).split(";")[0]));
  const f2 = E.set(E.set(E.set(m, "names", "class"), "effects.icons", "hidden"), "meBar", "own");
  const n = E.normalize(f2);
  const s2 = T.sample(n);
  for (const c of ["fx-names", "fx-noicons", "fx-meown"]) assert.ok(s2.includes(c), c);
  const gr = T.sample(E.setBars(m, Object.assign(E.barModel(m), {colour: "gradient"})));
  assert.ok(gr.includes("fx-blood") && gr.includes("--blood-a"));
  assert.ok(T.sample(m).includes("linear-gradient(to right, #"));
});

test("the whole page has the sample and check at the right", () => {
  const h = page(midnight(), "colours");
  assert.ok(h.includes('class="ted"') && h.includes("tsamp") && h.includes("tedcheck"));
});

test("list effects: toggle on adds the accent, add and remove edge glow colours", () => {
  const m = midnight();
  const on = T.handle(st(m, "effects"), {kind: "set", path: "effects.edgeGlow", value: "toggle"});
  assert.deepStrictEqual(on.state.file.effects.edgeGlow, [m.colours.accent]);
  const two = T.handle(on.state, {kind: "set", path: "effects.edgeGlow", value: "add"});
  assert.strictEqual(two.state.file.effects.edgeGlow.length, 2);
  const c = T.handle(two.state, {kind: "set", path: "effects.edgeGlow.1", value: "#112233"});
  assert.strictEqual(c.state.file.effects.edgeGlow[1], "#112233");
  const off = T.handle(c.state, {kind: "set", path: "effects.edgeGlow", value: "toggle"});
  assert.strictEqual(off.state.file.effects, undefined);
  const caps = T.handle(st(m, "title"), {kind: "set", path: "caps", value: "toggle"});
  assert.strictEqual(caps.state.file.caps, true);
  assert.ok(ok(caps.state.file));
  const num = T.handle(st(m, "shape"), {kind: "set", path: "corners", value: "4"});
  assert.strictEqual(num.state.file.corners, 4);
  for (const tab of ["colours", "bars", "names", "title", "shape", "effects"]) assert.ok(T.html(num.state, G).length > 100);
});

test("an empty value clears a numeric key; fonts use the pop-up menu", () => {
  const m = Object.assign(midnight(), {titleScale: 1.2});
  const r = T.handle(st(m, "title"), {kind: "set", path: "titleScale", value: ""});
  assert.strictEqual(r.state.file.titleScale, undefined);
  assert.ok(page(m, "shape").includes("<popbtn font>"));
  assert.ok(T.handle(st(m, "shape"), {kind: "pop", value: "font"}).state.popOpen === "font");
  const g = T.html(st(E.set(m, "effects.edgeGlow", ["#112233", "#445566"]), "effects"), G);
  assert.ok(g.includes('data-v="remove"') && g.includes('data-v="add"') && g.includes("Add a colour"));
  const gr = T.html(st(E.setBars(m, Object.assign(E.barModel(m), {colour: "gradient"})), "bars"), G);
  assert.ok(gr.includes("Bright end"));
});

test("the sample resets effect variables the theme doesn't set", () => {
  const s = T.sample(midnight());
  assert.ok(s.includes("--me-name:initial") && s.includes("--blood-me-a:initial") && s.includes("--title-scale:1"));
});

test("index.html: every fx rule lists the sample, and body rules skip it", () => {
  const css = require("node:fs").readFileSync(require("node:path").join(__dirname, "index.html"), "utf8");
  const rules = css.replace(/\/\*[\s\S]*?\*\//g, "").split("}").map(r => r.split("{")[0].trim());
  const S = ".ted .mkpv .pvwin.tsamp";
  for (const fx of ["noedge", "light", "edge", "names", "noicons", "mename", "blood", "seam", "tsp", "tscale", "bleach", "meown"])
    assert.ok(rules.some(r => r.includes(`${S}.fx-${fx}`)), "fx-" + fx);
  const body = rules.flatMap(r => r.split(",").map(x => x.trim())).filter(x => /^body\.fx-/.test(x) && / (td|tr\.me|img)/.test(x)
    && !/\.bl\b|\.dhead/.test(x));
  assert.ok(body.length >= 8);
  for (const sel of body) assert.ok(sel.includes(":not(.tsamp *)"), sel);
  assert.ok(css.includes(".hub .mkpv.big.tedpv"));
});

test("debounce: ten changes 50 ms apart send once, with the last file; flush sends at once", () => {
  let now = 0;
  const timers = [];
  const clock = {
    now: () => now,
    set: (fn, ms) => { const t = {fn, at: now + ms, live: true}; timers.push(t); return t; },
    clear: t => { if (t) t.live = false; },
  };
  const run = to => {
    now = to;
    for (const t of timers.slice()) if (t.live && t.at <= now) { t.live = false; t.fn(); }
  };
  const sent = [];
  const d = T.debounce(f => sent.push(f), 400, clock);
  for (let i = 0; i < 10; i++) { run(i * 50); d(i); }
  run(450 + 399);
  assert.deepStrictEqual(sent, []);
  run(450 + 400);
  assert.deepStrictEqual(sent, [9]);
  run(5000);
  assert.deepStrictEqual(sent, [9], "no second send");

  d("a"); d("b");
  d.flush();
  assert.deepStrictEqual(sent, [9, "b"], "flush sends the latest at once");
  run(10000);
  assert.deepStrictEqual(sent, [9, "b"], "flush cancelled the timer");
  d.flush();
  assert.deepStrictEqual(sent, [9, "b"], "flush with nothing pending sends nothing");
  assert.strictEqual(d.pending(), false);
  d("c");
  assert.strictEqual(d.pending(), true);
  d.cancel();
  run(20000);
  d.flush();
  assert.deepStrictEqual(sent, [9, "b"], "cancel drops the pending call");
});

test("a theme not in use offers Use this theme by the sample", () => {
  assert.ok(page(midnight(), "colours", {use: true}).includes('data-ted="use"'));
  assert.ok(!page(midnight(), "colours", {}).includes('data-ted="use"'));
});
