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
  assert.ok(h.includes('class="tsw"') && h.includes("#12151b"));
  assert.ok(h.includes('data-ted="pick"') && h.includes('data-path="set|colours.bg"'));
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

test("the check panel lists plain problems and Fix it; ok says readable, and ready to publish where it can", () => {
  const m = midnight();
  assert.ok(page(m, "colours").includes("<b>Readable everywhere</b><small>Ready to share.</small>"));
  assert.ok(page(m, "colours", {host: {publish: true, online: true}}).includes("<small>Ready to publish.</small>"));
  const bad = E.set(m, "colours.text", "#2a2f38");
  const h = page(bad, "colours");
  const first = E.plain(C.check(JSON.stringify(bad), []).problems[0]);
  assert.ok(h.includes(first.replace(/&/g, "&amp;")) || h.includes(first));
  assert.ok(h.includes("Fix it") && h.includes('data-ted="fix"'));
  assert.ok(!h.includes("Readable everywhere"));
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

test("an empty value clears a numeric key; fonts are segmented controls", () => {
  const m = Object.assign(midnight(), {titleScale: 1.2});
  const r = T.handle(st(m, "title"), {kind: "set", path: "titleScale", value: ""});
  assert.strictEqual(r.state.file.titleScale, undefined);
  const sh = page(m, "shape");
  assert.ok(/data-path="font">[^<]*Plex[^<]*System/.test(sh));
  assert.ok(/data-path="titleFont">\*Same\*\|/.test(page(m, "title")));
  assert.strictEqual(T.handle(st(m, "shape"), {kind: "set", path: "font", value: "Lato"}).state.file.font, "Lato");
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

// ---- the in-page colour picker (Servo hands <input type=color> to the host, which has no picker)
const allPages = m => {
  const grad = E.setBars(m, Object.assign(E.barModel(m), {colour: "gradient", meBar: "own"}));
  const fx = E.set(E.set(E.set(m, "effects.windowLight", "#112233"), "effects.edgeGlow", ["#112233"]), "effects.titleSeam", ["#112233", "#223344"]);
  const adv = {colours: true, bars: true};
  return ["colours", "bars", "names", "title", "shape", "effects"].flatMap(tab => [m, grad, fx].map(f => page(f, tab, {advanced: adv})));
};
const open = (file, path, hex) => T.handle(st(file, "colours"), {kind: "pick", path, value: hex}).state;
const typeKeys = (state, keys) => keys.reduce((s, k) => T.handle(s, {kind: "key", value: k}).state, state);

test("no native colour inputs: every colour control is a swatch button that opens the picker", () => {
  const m = midnight();
  for (const h of allPages(m)) assert.ok(!h.includes('type="color"'));
  const h = page(m, "colours", {});
  assert.ok(h.includes('data-ted="pick"') && h.includes('data-path="set|colours.bg"') && h.includes("#12151b"));
});

test("pick opens the picker on that swatch with the hex field typing; again closes it", () => {
  const m = midnight();
  const s = open(m, "set|colours.bg", "#12151b");
  assert.deepStrictEqual([s.pick.path, s.text.id, s.text.value], ["set|colours.bg", "hex", "#12151b"]);
  const h = T.html(s, G);
  assert.strictEqual((h.match(/class="tpk"/g) || []).length, 1);
  assert.ok(h.includes('data-tedfield="hex"') && h.includes('class="caret"'));
  for (const p of ["h", "s", "l"]) assert.ok(h.includes(`type="range"`) && h.includes(`data-ted="hsl" data-path="${p}"`), p);
  // The theme's own colours to pick from.
  assert.ok(h.includes('data-ted="pickHex" data-v="#7aa2f7"'));
  const again = T.handle(s, {kind: "pick", path: "set|colours.bg", value: "#12151b"}).state;
  assert.ok(!again.pick && !again.text);
  assert.ok(!T.html(again, G).includes('class="tpk"'));
});

test("typing a hex: invalid shows bad and applies nothing; #rgb and #rrggbb apply; Enter closes", () => {
  const m = midnight();
  let s = open(m, "set|colours.accent", "#7aa2f7");
  s = typeKeys(s, ["Backspace", "Backspace", "Backspace", "Backspace", "Backspace", "Backspace"]);
  assert.strictEqual(s.text.value, "#");
  assert.ok(T.html(s, G).includes("field focus bad"));
  assert.strictEqual(s.file.colours.accent, "#7aa2f7");
  s = typeKeys(s, ["f", "0", "a"]);
  assert.strictEqual(s.file.colours.accent, "#ff00aa");
  assert.ok(!T.html(s, G).includes("field focus bad"));
  s = typeKeys(s, ["b", "c"]);
  assert.strictEqual(s.file.colours.accent, "#ff00aa", "five digits is not a colour");
  s = typeKeys(s, ["d"]);
  assert.strictEqual(s.file.colours.accent, "#f0abcd");
  s = typeKeys(s, ["x"]);
  assert.strictEqual(s.text.value, "#f0abcd", "no more than seven characters");
  const r = T.handle(s, {kind: "key", value: "Enter"});
  assert.ok(!r.state.pick && !r.state.text && !r.changed);
  // Without the #, and Esc closes too.
  let t = open(m, "set|colours.good", "#9ece6a");
  t = typeKeys(t, ["Home", "Delete", "End"]);
  t = typeKeys(t, ["Backspace", "Backspace", "Backspace", "Backspace", "Backspace", "Backspace", "a", "b", "c", "d", "e", "f"]);
  assert.strictEqual(t.file.colours.good, "#abcdef");
  assert.ok(!T.handle(t, {kind: "key", value: "Escape"}).state.pick);
});

test("sliders map to hex and back; picking one of the theme's colours applies it", () => {
  for (const h of ["#12151b", "#7aa2f7", "#ff0000", "#00ff7f", "#808080", "#ffffff", "#000000", "#f7768e", "#34456a"])
    assert.strictEqual(T.hslHex(T.hexHsl(h)), h, h);
  const m = midnight();
  let s = open(m, "set|colours.accent", "#7aa2f7");
  const [hu, sa, li] = T.hexHsl("#7aa2f7");
  assert.deepStrictEqual([s.pick.h, s.pick.s, s.pick.l].map(x => Math.round(x)), [Math.round(hu), Math.round(sa), Math.round(li)]);
  const r = T.handle(s, {kind: "hsl", path: "h", value: 0});
  assert.ok(r.changed);
  assert.strictEqual(r.state.file.colours.accent, T.hslHex([0, sa, li]));
  assert.strictEqual(r.state.text.value, r.state.file.colours.accent, "the hex field follows");
  const g = T.handle(r.state, {kind: "hsl", path: "s", value: 0}).state;
  const back = T.handle(g, {kind: "hsl", path: "s", value: sa}).state;
  assert.strictEqual(back.pick.h, 0, "the hue stays while grey");
  const p = T.handle(s, {kind: "pickHex", value: "#9ece6a"});
  assert.strictEqual(p.state.file.colours.accent, "#9ece6a");
  assert.strictEqual(p.state.text.value, "#9ece6a");
  const b = T.handle(p.state, {kind: "blur"}).state;
  assert.ok(!b.pick && !b.text);
});

test("the picker works for bars, gradient stops, list effects and class colours", () => {
  const m = midnight();
  const one = T.handle(st(m, "bars"), {kind: "bars", path: "colour", value: "one"}).state;
  let s = T.handle(one, {kind: "pick", path: "bars|barOne", value: "#7aa2f7"}).state;
  s = T.handle(s, {kind: "pickHex", value: "#112233"}).state;
  assert.strictEqual(s.file.barOne, "#112233");
  const gr = E.setBars(m, Object.assign(E.barModel(m), {colour: "gradient"}));
  s = T.handle(st(gr, "bars"), {kind: "pick", path: "bars|stop.1", value: "#000000"}).state;
  assert.strictEqual(T.handle(s, {kind: "pickHex", value: "#445566"}).state.file.blood.to, "#445566");
  const fx = E.set(m, "effects.edgeGlow", ["#112233", "#223344"]);
  s = T.handle(st(fx, "effects"), {kind: "pick", path: "set|effects.edgeGlow.1", value: "#223344"}).state;
  assert.deepStrictEqual(T.handle(s, {kind: "pickHex", value: "#abcdef"}).state.file.effects.edgeGlow, ["#112233", "#abcdef"]);
  s = T.handle(st(m, "bars"), {kind: "pick", path: "set|classColours.guardian", value: "#72c1d9"}).state;
  assert.strictEqual(T.handle(s, {kind: "pickHex", value: "#abcdef"}).state.file.classColours.guardian, "#abcdef");
});

// ---- the theme's name
test("the Name row: typed, trimmed, 32 at most, no < or >; empty keeps the old name; the id stays", () => {
  const m = midnight();
  const h = page(m, "colours");
  assert.ok(h.includes("<row Name>") && h.includes('data-ted="textStart" data-path="name"') && h.includes("Midnight"));
  let s = T.handle(st(m, "colours"), {kind: "textStart", path: "name"}).state;
  assert.deepStrictEqual([s.text.id, s.text.value], ["name", "Midnight"]);
  assert.ok(T.html(s, G).includes('data-tedfield="name"'));
  s = typeKeys(s, [" ", "<", "2", ">", " "]);
  assert.strictEqual(s.text.value, "Midnight 2 ");
  assert.strictEqual(s.file.label, "Midnight", "the label changes on Enter");
  const r = T.handle(s, {kind: "key", value: "Enter"});
  assert.ok(r.changed);
  assert.strictEqual(r.state.file.label, "Midnight 2");
  assert.strictEqual(r.state.file.id, m.id);
  assert.ok(!r.state.text);
  let e = T.handle(r.state, {kind: "textStart", path: "name"}).state;
  e = typeKeys(e, Array(20).fill("Backspace").concat([" ", " "]));
  const kept = T.handle(e, {kind: "blur"});
  assert.ok(!kept.changed);
  assert.strictEqual(kept.state.file.label, "Midnight 2");
  let long = T.handle(st(m, "colours"), {kind: "textStart", path: "name"}).state;
  long = typeKeys(long, Array(40).fill("x"));
  assert.strictEqual([...long.text.value].length, 32);
  const esc = T.handle(typeKeys(T.handle(st(m, "colours"), {kind: "textStart", path: "name"}).state, ["z"]), {kind: "key", value: "Escape"});
  assert.ok(!esc.changed && esc.state.file.label === "Midnight");
});

// ---- bulk changes and the bars' remembered colours
test("replace puts a whole file back (Undo)", () => {
  const m = midnight();
  const cb = T.handle(st(m, "bars"), {kind: "colourBlind"}).state;
  const r = T.handle(cb, {kind: "replace", value: m});
  assert.ok(r.changed);
  assert.deepStrictEqual(r.state.file, m);
});

test("switching Colour by away and back keeps the gradient stops, bar colour and your row's colour", () => {
  const m = midnight();
  let s = st(E.setBars(m, Object.assign(E.barModel(m), {colour: "gradient"})), "bars");
  s = T.handle(s, {kind: "bars", path: "stop.0", value: "#aa0000"}).state;
  const blood = JSON.parse(JSON.stringify(s.file.blood));
  s = T.handle(s, {kind: "bars", path: "colour", value: "class"}).state;
  assert.strictEqual(s.file.blood, undefined);
  s = T.handle(s, {kind: "bars", path: "colour", value: "gradient"}).state;
  assert.deepStrictEqual(s.file.blood, blood);
  s = T.handle(s, {kind: "bars", path: "colour", value: "one"}).state;
  s = T.handle(s, {kind: "bars", path: "barOne", value: "#123456"}).state;
  s = T.handle(s, {kind: "bars", path: "colour", value: "class"}).state;
  s = T.handle(s, {kind: "bars", path: "colour", value: "one"}).state;
  assert.strictEqual(s.file.barOne, "#123456");
  s = T.handle(s, {kind: "bars", path: "meBar", value: "own"}).state;
  s = T.handle(s, {kind: "bars", path: "meBarColour", value: "#654321"}).state;
  s = T.handle(s, {kind: "bars", path: "meBar", value: "same"}).state;
  s = T.handle(s, {kind: "bars", path: "meBar", value: "own"}).state;
  assert.strictEqual(s.file.meBarColour, "#654321");
});

test("Fix it says when it couldn't fix everything; the next change clears it", () => {
  const m = midnight();
  // Text the same as the background, everything grey: nothing to move far enough.
  const grey = E.set(m, "colours", Object.fromEntries(Object.keys(m.colours).map(k => [k, "#808080"])));
  const r = T.handle(st(grey, "colours"), {kind: "fix"});
  if (r.state.problems.length) {
    assert.ok(r.state.fixShort);
    assert.ok(T.html(r.state, G).includes("Fix it couldn&#39;t fix everything"));
    assert.ok(!T.handle(r.state, {kind: "set", path: "colours.bg", value: "#000000"}).state.fixShort);
  }
  const bad = E.set(m, "colours.text", "#2a2f38");
  const ok2 = T.handle(st(bad, "colours"), {kind: "fix"}).state;
  assert.ok(!ok2.fixShort && !T.html(ok2, G).includes("couldn&#39;t fix"));
  // Forced: problems left after fix.
  const forced = T.html(Object.assign(st(bad, "colours"), {fixShort: true}), G);
  assert.ok(forced.includes("Fix it couldn&#39;t fix everything. Try a different background."));
});

test("Publish's reason shows as text when it can't be pressed", () => {
  const m = midnight(), bad = E.set(m, "colours.text", "#2a2f38");
  const p = page(bad, "colours", {host: {publish: true, online: true}});
  const why = E.plain(C.check(JSON.stringify(bad), []).problems[0]);
  assert.ok(p.includes('class="gfoot tedwhy"'));
  assert.ok(p.includes(`tedwhy">Publish isn&#39;t available. ${why.replace(/'/g, "&#39;")}`), p.match(/tedwhy">[^<]*/)[0]);
  assert.ok(!page(m, "colours", {host: {publish: true, online: true}}).includes("tedwhy"));
  assert.ok(page(m, "colours", {host: {publish: true, online: false}}).includes("You&#39;re offline."));
});

test("state.problems from the host are used as they are (no check on each draw)", () => {
  const m = midnight();
  const h = page(m, "colours", {problems: ["contrast: text on the background is 1.2:1, needs 4.5:1"]});
  assert.ok(!h.includes("Readable everywhere"));
});

// ---- Publish ------------------------------------------------------------------------------------
const pub = extra => Object.assign({theme: "ember", label: "Ember", version: "1.0.0", first: true, phase: "run",
  step: "signIn", done: [], code: null, error: null, check: null}, extra);
const li = (h, label) => {
  const m = h.match(new RegExp(`<li class="(\\w+)"><span class="k">[^<]*</span>${label.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}</li>`));
  return m ? m[1] : null;
};

test("publish sheet: asking first shows the four steps and Publish; an update asks for the version", () => {
  const a = T.publishSheet(pub({phase: "ask"}));
  assert.ok(a.includes("Publish “Ember”"), a);
  assert.ok(a.includes("Puts Ember in the Marketplace for everyone. It shows under your GitHub name."));
  for (const l of ["Sign in to GitHub", "Make the theme&#39;s page on GitHub", "Upload version 1.0.0", "Add it to the Marketplace"])
    assert.strictEqual(li(a, l), "todo", l);
  assert.ok(/<button class="primary" data-pub="go">Publish<\/button>/.test(a));
  assert.ok(a.includes('data-pub="close">Cancel</button>'));
  const u = T.publishSheet(pub({phase: "ask", version: "1.0.1", first: false}));
  assert.ok(u.includes("Publish version 1.0.1?"));
  assert.ok(u.includes("Upload version 1.0.1") && !u.includes("Add it to the Marketplace"));
});

test("publish sheet: steps tick off as the host reports them", () => {
  const h = T.publishSheet(pub({step: "upload", done: ["signIn", "repo"]}));
  assert.strictEqual(li(h, "Sign in to GitHub"), "done");
  assert.strictEqual(li(h, "Make the theme&#39;s page on GitHub"), "done");
  assert.strictEqual(li(h, "Upload version 1.0.0"), "now");
  assert.strictEqual(li(h, "Add it to the Marketplace"), "todo");
  assert.ok(h.includes('data-pub="cancel">Cancel</button>'));
  assert.ok(!h.includes('data-pub="go"'));
});

test("publish sheet: sign-in shows the code big with Copy code and open GitHub", () => {
  const h = T.publishSheet(pub({code: {user: "WDJB-MJHT", url: "https://github.com/login/device"}}));
  assert.ok(h.includes('<div class="pubcode">WDJB-MJHT</div>'));
  assert.ok(/<button class="primary" data-pub="code">Copy code and open GitHub<\/button>/.test(h));
  assert.strictEqual(li(h, "Sign in to GitHub"), "now");
  // What signing in allows, said plainly.
  assert.ok(h.includes("Signing in lets AxiDPS change your public repositories on GitHub."), h);
  assert.ok(h.includes("copy of the Marketplace list on your account"), h);
  assert.ok(!T.publishSheet(pub({step: "repo", done: ["signIn"]})).includes("pubcode"));
});

test("publish sheet: an error is shown in plain words on its step, with Try again", () => {
  const h = T.publishSheet(pub({phase: "error", step: "repo", done: ["signIn"], error: "GitHub wouldn't <make> it (500)."}));
  assert.strictEqual(li(h, "Make the theme&#39;s page on GitHub"), "bad");
  assert.ok(h.includes('<p class="puberr">GitHub wouldn&#39;t &lt;make&gt; it (500).</p>'));
  assert.ok(/<button class="primary" data-pub="go">Try again<\/button>/.test(h));
  assert.ok(h.includes('data-pub="close">Close</button>'));
});

test("publish sheet: waiting, the Marketplace's check, and Live", () => {
  const all = ["signIn", "repo", "upload", "marketplace"];
  const w = T.publishSheet(pub({phase: "waiting", step: "waiting", done: all}));
  assert.ok(w.includes("Waiting for the Marketplace") && w.includes("Usually live within an hour."));
  // Nothing wrong: just Close.
  assert.ok(!w.includes("Publish again") && !w.includes("pubafter"), w);
  assert.ok(/<div class="acts"><button class="primary" data-pub="close">Close<\/button><\/div>/.test(w), w);
  const ticked = T.publishSheet(pub({phase: "waiting", step: "waiting", done: all}), {icon: (n, s, ink) => `<ico ${n} ${ink}>`});
  assert.ok(ticked.includes('<li class="done"><span class="k"><ico check bg></span>Sign in to GitHub</li>'));
  for (const l of ["Sign in to GitHub", "Upload version 1.0.0", "Add it to the Marketplace"]) assert.strictEqual(li(w, l), "done", l);
  const checking = T.publishSheet(pub({phase: "waiting", step: "waiting", done: all, check: {state: "open", checked: false, problems: ["x"]}}));
  assert.ok(checking.includes("The Marketplace is checking the theme.") && !checking.includes("<li>x</li>"));
  const bad = T.publishSheet(pub({phase: "waiting", step: "waiting", done: all,
    check: {state: "open", checked: true, problems: ["the zip's manifest isn't valid"]}}));
  assert.ok(bad.includes("<li>the zip&#39;s manifest isn&#39;t valid</li>"));
  // Problems or a closed request: Publish again, and what it does.
  for (const h of [bad, T.publishSheet(pub({phase: "waiting", step: "waiting", done: all, check: {state: "closed", problems: []}}))]) {
    assert.ok(/<button data-pub="again">Publish again<\/button><button class="primary" data-pub="close">Close<\/button>/.test(h), h);
    assert.ok(h.includes("</ol><p class=\"pubafter\">Publishing again later updates it.</p>"));
  }
  assert.ok(!checking.includes("Publish again"));
  // Still not in after a day: it says so.
  const late = T.publishSheet(pub({phase: "waiting", step: "waiting", done: all, late: true}));
  assert.ok(late.includes("Not in the Marketplace yet after a day.") && !late.includes("Usually live within an hour."), late);
  const live = T.publishSheet(pub({phase: "live", step: "live", done: all}));
  assert.ok(live.includes("<h3>Live</h3>") && live.includes("Ember version 1.0.0 is in the Marketplace."));
  assert.ok(/<button class="primary" data-pub="show">Show in Marketplace<\/button>/.test(live));
});

test("publishUpdate: the host's reports move the sheet on; another theme's are ignored", () => {
  const p = pub();
  assert.strictEqual(T.publishUpdate(p, {theme: "other", step: "repo", done: ["signIn"]}), p);
  const r = T.publishUpdate(p, {theme: "ember", step: "repo", done: ["signIn"], code: null, error: null});
  assert.deepStrictEqual([r.phase, r.step, r.done], ["run", "repo", ["signIn"]]);
  assert.strictEqual(T.publishUpdate(p, {theme: "ember", step: "repo", done: [], error: "No."}).phase, "error");
  assert.strictEqual(T.publishUpdate(p, {theme: "ember", step: "waiting", done: []}).phase, "waiting");
  assert.strictEqual(T.publishUpdate(p, {theme: "ember", step: "live", done: []}).phase, "live");
  const c = T.publishUpdate(p, {theme: "ember", step: "signIn", done: [], code: {user: "AB-CD", url: "https://github.com/login/device"}});
  assert.deepStrictEqual(c.code, {user: "AB-CD", url: "https://github.com/login/device"});
  // The host's version (past one that's out already) is the one the sheet names.
  const v = T.publishUpdate(p, {theme: "ember", step: "upload", done: ["signIn", "repo"], version: "1.0.4"});
  assert.strictEqual(v.version, "1.0.4");
  assert.strictEqual(li(T.publishSheet(v), "Upload version 1.0.4"), "now");
  assert.strictEqual(T.publishUpdate(p, {theme: "ember", step: "repo", done: [], version: null}).version, "1.0.0");
});

test("nextVersion: 1.0.0 first, the bumped patch after, the same one again after a stopped try", () => {
  assert.strictEqual(T.nextVersion({}, "ember"), "1.0.0");
  assert.strictEqual(T.nextVersion({myThemes: {}}, "ember"), "1.0.0");
  assert.strictEqual(T.nextVersion({myThemes: {ember: {plugin: "p.ember-theme", version: "1.0.0", waiting: false}}}, "ember"), "1.0.1");
  assert.strictEqual(T.nextVersion({myThemes: {ember: {plugin: "p.ember-theme", version: "1.0.9"}}}, "ember"), "1.0.10");
  assert.strictEqual(T.nextVersion({myThemes: {ember: {plugin: "p.ember-theme", version: "1.0.1", next: "1.0.2"}}}, "ember"), "1.0.2");
  assert.strictEqual(T.firstPublish({}, "ember"), true);
  assert.strictEqual(T.firstPublish({myThemes: {ember: {plugin: "p.ember-theme", version: "1.0.0"}}}, "ember"), false);
  // The Marketplace pull request isn't in yet: the next try updates it again.
  assert.strictEqual(T.firstPublish({myThemes: {ember: {plugin: "p.ember-theme", version: "1.0.0", pr: 12, waiting: true}}}, "ember"), true);
});

test("liveIn: the store lists the plugin at that version or newer", () => {
  const store = {state: "ok", plugins: [{id: "p.ember-theme", version: "1.0.10"}, {id: "x.y", version: "2.0.0"}]};
  assert.ok(T.liveIn(store, "p.ember-theme", "1.0.10"));
  assert.ok(T.liveIn(store, "p.ember-theme", "1.0.9"));
  assert.ok(!T.liveIn(store, "p.ember-theme", "1.0.11"));
  assert.ok(!T.liveIn(store, "p.other-theme", "1.0.0"));
  assert.ok(!T.liveIn(null, "p.ember-theme", "1.0.0"));
  assert.ok(!T.liveIn({plugins: [{id: "p.ember-theme", version: null}]}, "p.ember-theme", "1.0.0"));
});

test("toolbar: a published theme says where it is", () => {
  const m = midnight();
  const w = page(m, "colours", {host: {publish: true, online: true, status: {version: "1.0.0", waiting: true}}});
  assert.ok(w.includes("Version 1.0.0 is waiting for the Marketplace."));
  const l = page(m, "colours", {host: {publish: true, online: true, status: {version: "1.0.2", waiting: false}}});
  assert.ok(l.includes("Version 1.0.2 is in the Marketplace."));
  assert.ok(!page(m, "colours", {host: {publish: true, online: true}}).includes("Marketplace."));
  // Waiting more than a day: where to look; the Marketplace's problems when it found some.
  const late = page(m, "colours", {host: {publish: true, online: true, status: {version: "1.0.0", waiting: true, late: true}}});
  assert.ok(late.includes("Not in the Marketplace yet after a day. Open the sheet to see why."), late);
  const bad = page(m, "colours", {host: {publish: true, online: true,
    status: {version: "1.0.0", waiting: true, late: true, problems: ["the zip has no icon"]}}});
  assert.ok(bad.includes("The Marketplace found a problem with version 1.0.0: the zip has no icon"), bad);
});

test("the mockup's pieces: sample header and footer, blur choices, class chips, headings, slider fill, title-bar actions", () => {
  const m = midnight();
  const s = T.sample(m);
  assert.ok(s.includes("<b>Damage</b><em>WvW · 1:42</em>") && s.includes("<thead>") && s.includes(">Name</th>"));
  assert.ok(s.includes('class="tsft"') && s.includes("+ 12 downs"));
  const sh = page(m, "shape");
  assert.ok(sh.includes('data-path="look.blur">Off|*Soft*|Medium|Strong</seg>'));
  assert.ok(sh.includes('data-path="look.blur"') && !/type="range"[^>]*data-path="look.blur"/.test(sh));
  assert.ok(sh.includes("Players can change these on Appearance"));
  // Blur behind stores numbers.
  assert.strictEqual(T.handle(st(m, "shape"), {kind: "set", path: "look.blur", value: "3"}).state.file.look.blur, 3);
  // Sliders carry how far along they are, for the drawn fill.
  assert.ok(/class="tsl" style="--f:[\d.]+"/.test(sh));
  const b = T.html(Object.assign(st(m, "bars"), {advanced: {bars: true}}), G);
  assert.strictEqual((b.match(/class="tchip"/g) || []).length, 9);
  assert.ok(b.includes("Bar colour") && b.includes("Your row") && b.includes("Your bar") && b.includes(">Use</button>"));
  assert.ok(b.includes("Class colours also tint names and the class edge, when those are on."));
  const n = page(m, "names");
  assert.ok(n.includes("A thin class-colour line before each name") && n.includes("[group Icons]"));
  const c = page(m, "colours");
  assert.ok(c.includes("[group Main]") && c.includes("Live sample") && !c.includes("your windows change too"));
  assert.ok(page(m, "colours", {use: false}).includes("your windows change too"));
  assert.ok(!page(m, "colours", {use: true}).includes("your windows change too"));
  // The hub has the actions in its title bar: the side pane leaves them out, toolbar() draws them.
  const host = {publish: true, online: true};
  assert.ok(page(m, "colours", {host}).includes('data-ted="copy"'));
  assert.ok(!page(m, "colours", {host, barOut: true}).includes('data-ted="copy"'));
  const tb = T.toolbar(Object.assign(st(m, "colours"), {host}));
  assert.ok(tb.includes('data-ted="copy"') && tb.includes('data-ted="save"') && tb.includes('class="primary" data-ted="publish"'));
});
