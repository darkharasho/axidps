const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const B = require("./themes.js");
const C = require("./themecheck.js");
const E = require("./theme-edit.js");
const FIX = path.join(__dirname, "../../../crates/axidps-plugins/tests/theme-fixtures.json");

// h in degrees, s and l 0-1 -> "#rrggbb".
function hsl(h, s, l) {
  const k = n => (n + h / 30) % 12, a = s * Math.min(l, 1 - l);
  const f = n => l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1));
  return "#" + [f(0), f(8), f(4)].map(x => Math.round(x * 255).toString(16).padStart(2, "0")).join("");
}
const ok = f => C.check(JSON.stringify(f), []);
const midnight = () => JSON.parse(JSON.stringify(B.BUILTIN[0]));
const withColours = (f, c) => Object.assign({}, f, {colours: Object.assign({}, f.colours, c)});

test("set makes a new file and deletes emptied objects", () => {
  const m = midnight();
  const a = E.set(m, "colours.bg", "#000000");
  assert.strictEqual(a.colours.bg, "#000000");
  assert.strictEqual(m.colours.bg, "#12151b");
  const b = E.set(m, "classColours.thief", "#123456");
  assert.deepStrictEqual(b.classColours, {thief: "#123456"});
  assert.strictEqual(m.classColours, undefined);
  assert.strictEqual(E.set(b, "classColours.thief", undefined).classColours, undefined);
  const c = E.set(m, "effects.icons", "hidden");
  assert.strictEqual(E.set(c, "effects.icons", undefined).effects, undefined);
  assert.strictEqual(E.set(m, "look", undefined).look, undefined);
  assert.ok(m.look);
});

test("format follows the keys", () => {
  const m = B.BUILTIN[0];
  assert.strictEqual(E.normalize(E.set(m, "names", "class")).format, 2);
  const g = E.setBars(m, Object.assign(E.barModel(m), {colour: "gradient"}));
  assert.deepStrictEqual([g.format, g.bars], [1, "blood"]);
  const o = E.setBars(B.BUILTIN.find(f => f.id === "break"), Object.assign(E.barModel(m), {colour: "one", barOne: "#204060"}));
  assert.deepStrictEqual([o.format, o.bars, o.barColour, o.blood], [2, undefined, "one", undefined]);
});

test("normalize picks format 1 and the bars word when nothing new is used", () => {
  const ob = B.BUILTIN.find(f => f.id === "obsidian");
  const n = E.normalize(Object.assign({}, ob, {format: 2, bars: undefined, barColour: "class", finish: "glass", names: "text"}));
  assert.deepStrictEqual([n.format, n.bars, n.barColour, n.finish, n.names], [1, "glass", undefined, undefined, undefined]);
  const plain = E.normalize(Object.assign(midnight(), {format: 2, barColour: "class", finish: "flat"}));
  assert.deepStrictEqual([plain.format, "bars" in plain, "barColour" in plain], [1, false, false]);
  assert.strictEqual(E.normalize(E.set(midnight(), "effects.icons", "hidden")).format, 2);
  assert.strictEqual(E.normalize(E.set(midnight(), "classColours.thief", "#c08f95")).format, 2);
  assert.strictEqual(E.normalize(E.set(midnight(), "barStrength", 0.5)).format, 2);
  // Pairs that don't apply are dropped.
  const x = E.normalize(Object.assign(midnight(), {format: 2, barColour: "class", barOne: "#ffffff", meBar: "same",
    meBarColour: "#000000", blood: B.bloodStops(midnight().colours)}));
  assert.deepStrictEqual(["barOne" in x, "meBarColour" in x, "blood" in x, x.format], [false, false, false, 1]);
  // Gradient + glass, own me bar: format 2.
  const y = E.normalize(Object.assign(midnight(), {format: 2, barColour: "gradient", finish: "glass", meBar: "own", meBarColour: "#203040"}));
  assert.deepStrictEqual([y.format, y.barColour, y.finish, y.meBarColour], [2, "gradient", "glass", "#203040"]);
  for (const f of [midnight(), ...B.BUILTIN]) assert.ok(ok(E.normalize(f)).ok, f.id);
});

test("bar model reads both formats and writes the gradient stops", () => {
  const br = B.BUILTIN.find(f => f.id === "break");
  const m = E.barModel(br);
  assert.deepStrictEqual([m.colour, m.finish, m.strength, m.meBar], ["gradient", "flat", null, null]);
  assert.deepStrictEqual(m.stops, ["#1a0000", "#5a0000", "#c00000"]);
  // Unchanged stops keep the file's own me stops.
  assert.deepStrictEqual(E.setBars(br, m).blood, br.blood);
  const s = E.setBars(br, Object.assign({}, m, {stops: ["#000000", "#640000", "#ff0000"]}));
  assert.deepStrictEqual(s.blood, {from: "#000000", to: "#640000", end: "#ff0000",
    meFrom: "#262626", meTo: "#7b2626", meEnd: "#ff2626"});
  const ob = E.barModel(B.BUILTIN.find(f => f.id === "obsidian"));
  assert.deepStrictEqual([ob.colour, ob.finish], ["class", "glass"]);
  const own = E.setBars(midnight(), Object.assign(E.barModel(midnight()), {meBar: "own", meBarColour: "#204060", strength: 0.5}));
  assert.deepStrictEqual([own.format, own.meBar, own.meBarColour, own.barStrength], [2, "own", "#204060", 0.5]);
  assert.deepStrictEqual(E.barModel(own).strength, 0.5);
  // One colour with no colour picked yet gets the accent.
  assert.strictEqual(E.setBars(midnight(), Object.assign(E.barModel(midnight()), {colour: "one"})).barOne, "#7aa2f7");
});

test("fillIn always passes", () => {
  for (let i = 0; i < 64; i++) for (let j = 0; j < 8; j++) {
    const bg = hsl(i * 5.6, 0.3, i % 2 ? 0.08 : 0.94), accent = hsl(j * 45, 0.8, 0.6);
    const f = Object.assign({}, B.BUILTIN[0], {colours: E.fillIn(bg, accent)});
    assert.ok(C.check(JSON.stringify(f), []).ok, bg + " " + accent);
  }
});

test("fillIn passes with format 2 class bars at their default strength", () => {
  for (let i = 0; i < 16; i++) for (let j = 0; j < 4; j++) {
    const bg = hsl(i * 22.5, 0.4, [0.05, 0.12, 0.9, 0.97][i % 4]), accent = hsl(j * 90, 0.8, 0.55);
    const f = Object.assign({}, B.BUILTIN[0], {format: 2, colours: E.fillIn(bg, accent)});
    const r = C.check(JSON.stringify(f), []);
    assert.ok(r.ok, bg + " " + accent + " " + JSON.stringify(r.problems));
  }
});

test("fillIn makes all 19 tokens and keeps the two picks", () => {
  const c = E.fillIn("#12151B", "#7aa2f7");
  assert.deepStrictEqual(Object.keys(c), B.TOKENS);
  assert.deepStrictEqual([c.bg, c.accent], ["#12151b", "#7aa2f7"]);
  assert.strictEqual(c["accent-soft"], "rgba(122,162,247,.14)");
});

test("fixIt makes every contrast-only fixture pass", () => {
  const cases = JSON.parse(fs.readFileSync(FIX, "utf8"))
    .filter(c => !c.ok && c.problems.every(p => p.startsWith("contrast:")));
  assert.ok(cases.length >= 10);
  for (const c of cases) {
    for (const f of [c.theme, E.normalize(c.theme)]) {
      const r = ok(E.fixIt(f));
      assert.ok(r.ok, c.name + " " + JSON.stringify(r.problems));
    }
  }
});

test("fixIt on hard cases", () => {
  const frost = B.BUILTIN.find(f => f.id === "frost");
  const hard = [
    // Light theme, class bars at full strength, names in class colours, your bright bar.
    Object.assign({}, frost, {format: 2, bars: undefined, barColour: "class", barStrength: 1, meBar: "bright", names: "class"}),
    // Light theme, glass, class names.
    Object.assign({}, frost, {format: 2, bars: undefined, finish: "glass", names: "class"}),
    // Dark theme, one bright bar, bright me, class names on it.
    Object.assign(midnight(), {format: 2, barColour: "one", barOne: "#ffffff", barStrength: 1, meBar: "bright", names: "class"}),
    // Names class on glass with unreadable overrides.
    Object.assign(midnight(), {format: 2, finish: "glass", names: "class", classColours: {thief: "#12151b", warrior: "#1a1e26"}}),
    // Gradient on a light theme with class names and an own me bar.
    Object.assign({}, frost, {format: 2, bars: undefined, barColour: "gradient", names: "class", meBar: "own", meBarColour: "#ffffff"}),
    // Format 1 blood on a light theme with every text token unreadable.
    withColours(Object.assign({}, frost, {bars: "blood"}), {text: "#f5f7fa", dim: "#e8ecf2", title: "#ffffff", faint: "#f0f0f0"}),
  ];
  for (const f of hard) {
    assert.ok(!ok(f).ok);
    const r = ok(E.fixIt(f));
    assert.ok(r.ok, JSON.stringify(r.problems));
  }
});

test("fixIt moves only named colours and lowers strength first", () => {
  const f = Object.assign(midnight(), {format: 2, barColour: "class", barStrength: 1});
  const g = E.fixIt(f);
  assert.ok(g.barStrength < 1 && g.barStrength >= 0.2);
  assert.deepStrictEqual(g.colours, f.colours);
  const t = withColours(midnight(), {faint: "#1a1e26"});
  const u = E.fixIt(t);
  for (const k of B.TOKENS) if (k !== "faint") assert.strictEqual(u.colours[k], t.colours[k], k);
  assert.ok(C.contrast(u.colours.faint, u.colours.bg) >= 3);
  // Smallest step: just past the floor.
  assert.ok(C.contrast(u.colours.faint, u.colours.bg) < 3.3);
  // An own me bar that's too light goes darker.
  const o = E.fixIt(Object.assign(midnight(), {format: 2, meBar: "own", meBarColour: "#f0f0f0"}));
  assert.ok(C.contrast("#ffffff", o.meBarColour) >= 4.5);
  // A passing theme is left alone.
  assert.deepStrictEqual(E.fixIt(midnight()), midnight());
});

test("colour-blind set is readable", () => {
  assert.strictEqual(E.COLOUR_BLIND.length, 9);
  const m = B.BUILTIN[0].colours;
  for (const c of E.COLOUR_BLIND) {
    assert.match(c, /^#[0-9a-f]{6}$/);
    assert.ok(C.contrast(c, m.bg) >= 4.5, c);
    assert.ok(C.contrast(c, m.raise) >= 4.5, c);
    assert.ok(C.contrast(c, C.barMix(m.bg, c, B.FLAT_STRENGTH)) >= 3, c);
  }
  assert.strictEqual(new Set(E.COLOUR_BLIND).size, 9);
  const cc = Object.fromEntries(B.CLASSES.map((n, i) => [n, E.COLOUR_BLIND[i]]));
  assert.ok(ok(Object.assign(midnight(), {format: 2, names: "class", classColours: cc})).ok);
});

test("code round trip and refusals", () => {
  const f = B.BUILTIN[1];
  assert.deepStrictEqual(E.fromCode(E.toCode(f)).file, f);
  assert.strictEqual(E.fromCode("axidps-theme:2:abc").error, "That theme needs a newer AxiDPS.");
  assert.strictEqual(E.fromCode("hello").error, "That isn't a theme code.");
  const bad = Object.assign({}, f, {colours: Object.assign({}, f.colours, {text: f.colours.bg})});
  assert.ok(E.fromCode(E.toCode(bad)).file);                    // contrast only: allowed
});

test("codes: base64url, UTF-8 labels and refusals", () => {
  const f = Object.assign(midnight(), {label: "Nuit étoilée ✨"});
  const code = E.toCode(f);
  assert.match(code, /^axidps-theme:1:[A-Za-z0-9_-]+$/);
  assert.deepStrictEqual(E.fromCode("  " + code + "\n").file, f);
  assert.strictEqual(E.fromCode("axidps-theme:1:!!!").error, "That isn't a theme code.");
  assert.strictEqual(E.fromCode("axidps-theme:1:" + Buffer.from("nope").toString("base64url")).error, "That isn't a theme code.");
  assert.strictEqual(E.fromCode(E.toCode(Object.assign(midnight(), {format: 3}))).error, "That theme needs a newer AxiDPS.");
  assert.strictEqual(E.fromCode(E.toCode(Object.assign(midnight(), {id: "Bad Id"}))).error,
    "That theme can't be used: Id: \"Bad Id\" must be 1-32 characters of a-z 0-9 -");
  assert.strictEqual(E.fromCode(null).error, "That isn't a theme code.");
});

test("theme files", () => {
  assert.deepStrictEqual(E.fromFileText(JSON.stringify(B.BUILTIN[2])).file, B.BUILTIN[2]);
  assert.strictEqual(E.fromFileText("{").error, "That file isn't a theme.");
  assert.strictEqual(E.fromFileText("[1]").error, "That file isn't a theme.");
  assert.strictEqual(E.fromFileText(JSON.stringify(Object.assign(midnight(), {format: 9}))).error, "That theme needs a newer AxiDPS.");
  assert.strictEqual(E.fromFileText(JSON.stringify(Object.assign(midnight(), {font: "Comic"}))).error,
    "That theme can't be used: Font: \"Comic\" is not a bundled font or one of this pack's fonts");
  assert.ok(E.fromFileText(JSON.stringify(withColours(midnight(), {faint: "#12151b"}))).file);
});

test("plain words", () => {
  const p = E.plain;
  assert.strictEqual(p("contrast: text on bg is 1.0:1, needs 4.5:1"), "Text is hard to read on the background (1.0:1, needs 4.5:1)");
  assert.strictEqual(p("contrast: dim on raise is 3.2:1, needs 4.5:1"), "Dim text is hard to read on raised rows (3.2:1, needs 4.5:1)");
  assert.strictEqual(p("contrast: title on bar is 3.2:1, needs 4.5:1"), "Titles are hard to read on the title bar (3.2:1, needs 4.5:1)");
  assert.strictEqual(p("contrast: faint on bg is 1.3:1, needs 3:1"), "Faint text is hard to read on the background (1.3:1, needs 3:1)");
  assert.strictEqual(p("contrast: text on barOne is 1.0:1, needs 4.5:1"), "Text is hard to read on the bars (1.0:1, needs 4.5:1)");
  assert.strictEqual(p("contrast: white on meBarColour is 1.1:1, needs 4.5:1"), "White text is hard to read on your bar (1.1:1, needs 4.5:1)");
  assert.strictEqual(p("contrast: text on blood.from is 1.1:1, needs 4.5:1"), "Text is hard to read on the bar start (1.1:1, needs 4.5:1)");
  assert.strictEqual(p("contrast: white on blood.meTo is 1.4:1, needs 4.5:1"), "White text is hard to read on your bar middle (1.4:1, needs 4.5:1)");
  assert.strictEqual(p("contrast: text on thief bar is 3.1:1, needs 4.5:1"), "Text is hard to read on the Thief bar (3.1:1, needs 4.5:1)");
  assert.strictEqual(p("contrast: text on your bright bar is 2.6:1, needs 4.5:1"), "Text is hard to read on your brighter bar (2.6:1, needs 4.5:1)");
  assert.strictEqual(p("contrast: text on your bright warrior bar is 4.2:1, needs 4.5:1"), "Text is hard to read on your brighter Warrior bar (4.2:1, needs 4.5:1)");
  assert.strictEqual(p("contrast: thief on its bar is 2.1:1, needs 3:1"), "Thief is hard to read on its bar (2.1:1, needs 3:1)");
  assert.strictEqual(p("contrast: guardian on raise is 1.7:1, needs 4.5:1"), "Guardian is hard to read on raised rows (1.7:1, needs 4.5:1)");
  assert.strictEqual(p("contrast: mesmer on barOne is 2.8:1, needs 4.5:1"), "Mesmer is hard to read on the bars (2.8:1, needs 4.5:1)");
  assert.strictEqual(p("contrast: revenant on blood is 3.4:1, needs 4.5:1"), "Revenant is hard to read on the gradient bars (3.4:1, needs 4.5:1)");
  assert.strictEqual(p("colours.text: \"x\" must be #rrggbb"), "Text: \"x\" must be #rrggbb");
  assert.strictEqual(p("titleFont: must be a string"), "Title font: must be a string");
  assert.strictEqual(p("effects.icons: \"hidden\" needs \"format\": 2"), "Effects icons: \"hidden\" needs \"format\": 2");
  assert.strictEqual(p("classColours.thief: must be #rrggbb"), "Thief: must be #rrggbb");
});

test("every contrast problem the check emits reads plainly", () => {
  const cases = JSON.parse(fs.readFileSync(FIX, "utf8"));
  for (const c of cases) for (const q of c.problems || []) {
    if (!q.startsWith("contrast:")) continue;
    assert.match(E.plain(q), /^[A-Z][a-z]+( text)? (is|are) hard to read on [a-zA-Z ]+ \([\d.]+:1, needs [\d.]+:1\)$/, q);
    assert.ok(!/blood|barOne|meBar|bg|raise\b/.test(E.plain(q).replace(/raised rows/, "")), q);
  }
});

test("names for the Colours tab", () => {
  assert.deepStrictEqual(Object.keys(E.NAMES).sort(), B.TOKENS.slice().sort());
  assert.strictEqual(E.NAMES.bg, "Background");
  assert.strictEqual(E.NAMES["accent-line"], "Accent dark");
  assert.strictEqual(E.NAMES.title, "Titles");
});

test("keep both never overwrites", () => {
  const list = [Object.assign({}, B.BUILTIN[0], {id: "night", label: "Night"})];
  assert.strictEqual(E.freeId(list, "night"), "night-2");
  assert.strictEqual(E.freeLabel(list, "Night"), "Night 2");
  assert.strictEqual(E.freeId(list, "day"), "day");
  const more = list.concat([{id: "night-2", label: "Night 2"}]);
  assert.strictEqual(E.freeId(more, "night"), "night-3");
  assert.strictEqual(E.freeLabel(more, "Night"), "Night 3");
  const long = [{id: "a".repeat(32), label: "b".repeat(32)}];
  assert.strictEqual(E.freeId(long, "a".repeat(32)), "a".repeat(30) + "-2");
  assert.strictEqual(E.freeLabel(long, "b".repeat(32)), "b".repeat(30) + " 2");
});

test("new theme and editable copy", () => {
  const n = E.newTheme([]);
  assert.deepStrictEqual([n.id, n.label, n.colours], ["my-theme", "My theme", B.BUILTIN[0].colours]);
  const n2 = E.newTheme([n]);
  assert.deepStrictEqual([n2.id, n2.label], ["my-theme-2", "My theme 2"]);
  assert.ok(ok(n2).ok);
  const bundled = ["IBM Plex Sans", "Fira Code", "Lato", "Cinzel", "system"];
  const c = E.editableCopy(B.BUILTIN[8], [], bundled);
  assert.deepStrictEqual([c.file.id, c.file.label, c.file.font, c.note], ["break-copy", "Break copy", "Fira Code", null]);
  assert.ok(ok(c.file).ok);
  const pack = Object.assign(midnight(), {id: "neon", label: "Neon", font: "Neon Sans", titleFont: "Neon Sans"});
  const p = E.editableCopy(pack, [c.file], bundled);
  assert.deepStrictEqual([p.file.id, p.file.label, p.file.font, p.file.titleFont], ["neon-copy", "Neon copy", "IBM Plex Sans", "IBM Plex Sans"]);
  assert.strictEqual(p.note, "This theme's font comes with its pack, so the copy uses IBM Plex Sans.");
  assert.strictEqual(pack.font, "Neon Sans");
  assert.strictEqual(E.editableCopy(B.BUILTIN[8], [c.file], bundled).file.label, "Break copy 2");
});

test("bumpPatch", () => {
  assert.strictEqual(E.bumpPatch("1.0.0"), "1.0.1");
  assert.strictEqual(E.bumpPatch("2.3.9"), "2.3.10");
  assert.strictEqual(E.bumpPatch("nope"), "1.0.0");
});

test("fixIt never makes a theme worse (repro)", () => {
  const f = withColours(Object.assign(midnight(), {format: 2, barColour: "one", barOne: "#e0e0ff", barStrength: 1}),
    {faint: "#2a2d33", raise: "#808080"});
  const before = ok(f).problems, g = E.fixIt(f), after = ok(g).ok ? [] : ok(g).problems;
  assert.ok(after.length < before.length, JSON.stringify(after));
  // Text on the bars is fixed by strength; text stays readable on the background.
  assert.ok(!after.some(q => q.startsWith("contrast: text on barOne")), JSON.stringify(after));
  assert.ok(!after.some(q => q.startsWith("contrast: text on bg")), JSON.stringify(after));
  assert.strictEqual(g.colours.raise, "#808080");
});

test("fixIt keeps the strength when the floor doesn't help", () => {
  // A guardian name as dark as the background: a weaker bar can't help, so the strength stays at 1
  // and the colour moves.
  const f = Object.assign(midnight(), {format: 2, barColour: "one", barOne: "#1c2028", barStrength: 1, names: "class",
    classColours: {guardian: "#14171d"}});
  assert.ok(ok(f).problems.includes("contrast: guardian on barOne is 1.0:1, needs 4.5:1"), JSON.stringify(ok(f).problems));
  const g = E.fixIt(f);
  assert.ok(ok(g).ok, JSON.stringify(ok(g).problems));
  assert.strictEqual(g.barStrength, 1);
});

test("fixIt on random format 2 themes: never more problems", () => {
  let seed = 12345;
  const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
  const any = list => list[Math.floor(rnd() * list.length)];
  const colour = () => hsl(rnd() * 360, rnd(), any([0.05, 0.2, 0.5, 0.8, 0.95]) + rnd() * 0.05);
  let improved = 0;
  for (let i = 0; i < 300; i++) {
    const base = any(B.BUILTIN.filter(f => !f.bars));
    const c = rnd() < 0.5 ? E.fillIn(colour(), colour()) : Object.assign({}, base.colours);
    for (const k of ["text", "dim", "faint", "raise"]) if (rnd() < 0.3) c[k] = colour();
    const f = Object.assign(JSON.parse(JSON.stringify(base)), {format: 2, colours: c,
      barColour: any(["one", "class", "gradient"]), barStrength: any([0.3, 0.6, 1]), names: any(["class", "text"]),
      meBar: any(["own", "bright", "same"])});
    if (f.barColour === "one") f.barOne = colour();
    if (f.meBar === "own") f.meBarColour = colour();
    const list = x => (ok(x).ok ? [] : ok(x).problems);
    const g = E.fixIt(f), was = list(f), now = list(g), before = was.length, after = now.length;
    assert.ok(after <= before, i + " " + before + " -> " + after);
    // Every problem left was there before, and is no harder to read.
    const ratio = q => Number((/ is ([\d.]+):1/.exec(q) || [0, Infinity])[1]), key = q => q.replace(/ is [\d.]+:1.*/, "");
    for (const q of now) {
      const old = was.find(w => key(w) === key(q));
      assert.ok(old, i + " new: " + q);
      assert.ok(ratio(q) >= ratio(old), i + " worse: " + old + " -> " + q);
    }
    if (after < before) improved++;
  }
  assert.ok(improved > 100, String(improved));
});

test("codes survive line breaks; version must be 1", () => {
  const code = E.toCode(midnight());
  const wrapped = code.slice(0, 20) + "\n  " + code.slice(20, 50) + " \r\n" + code.slice(50);
  assert.deepStrictEqual(E.fromCode(wrapped).file, midnight());
  assert.strictEqual(E.fromCode(code.replace(":1:", ":0:")).error, "That isn't a theme code.");
  assert.strictEqual(E.fromCode(code.replace(":1:", ":2:")).error, "That theme needs a newer AxiDPS.");
});

test("import messages: plain words, no theme file syntax", () => {
  const m = E.importMessage;
  const font = E.fromFileText(JSON.stringify(Object.assign(midnight(), {font: "Comic"}))).error;
  assert.strictEqual(m(font), "That theme uses a font that comes with a pack, so AxiDPS can't import it.");
  assert.strictEqual(m("That theme can't be used: Theme: 99999 bytes, at most 65536"), "That theme is too big.");
  assert.strictEqual(m("That theme can't be used: Format: needs a newer AxiDPS"), "That theme needs a newer AxiDPS.");
  assert.strictEqual(m("That theme needs a newer AxiDPS."), "That theme needs a newer AxiDPS.");
  const badId = E.fromCode(E.toCode(Object.assign(midnight(), {id: "Bad Id"}))).error;
  assert.strictEqual(m(badId), "That isn't a theme AxiDPS can use.");
  const v1keys = E.fromFileText(JSON.stringify(Object.assign(midnight(), {names: "class"}))).error;
  assert.strictEqual(m(v1keys), "That isn't a theme AxiDPS can use.");
  assert.strictEqual(m("That isn't a theme code."), "That isn't a theme code.");
  assert.strictEqual(m("That file isn't a theme."), "That file isn't a theme.");
  assert.strictEqual(m("AxiDPS can't read that file."), "AxiDPS can't read that file.");
  // Whatever comes back, no quotes, #rrggbb or "format".
  for (const extra of [{label: ""}, {colours: {bg: "red"}}, {look: {blur: 9}}, {bars: "x"}, {effects: {icons: "hidden"}}, {format: "x"}]) {
    const e = E.fromFileText(JSON.stringify(Object.assign(midnight(), extra))).error;
    if (e) assert.doesNotMatch(m(e), /["#]|format|rrggbb/, JSON.stringify(extra));
  }
});

test("mergeSent: a save the host hasn't echoed stays over its older list", () => {
  const a = midnight(), b = Object.assign(midnight(), {id: "b", label: "B"});
  const edited = withColours(a, {accent: "#123456"});
  const old = [{file: a, problems: []}, {file: b, problems: []}];
  const r = E.mergeSent(old, {[a.id]: edited});
  assert.deepStrictEqual(r.list[0].file, edited);
  assert.strictEqual(r.list[1], old[1]);
  assert.deepStrictEqual(Object.keys(r.sent), [a.id]);
  // the host's list now carries it: done waiting
  const r2 = E.mergeSent([{file: edited, problems: []}], r.sent);
  assert.deepStrictEqual(r2.sent, {});
  // a theme no longer listed is dropped from the waiting ones
  assert.deepStrictEqual(E.mergeSent([], r.sent), {list: [], sent: {}});
});

test("mergeSent: the host's copy with keys in another order counts as echoed", () => {
  const a = withColours(midnight(), {accent: "#123456"});
  const sortObj = o => Array.isArray(o) || !o || typeof o !== "object" ? o :
    Object.fromEntries(Object.keys(o).sort().reverse().map(k => [k, sortObj(o[k])]));
  const host = sortObj(a);
  assert.notStrictEqual(JSON.stringify(host), JSON.stringify(a));
  const r = E.mergeSent([{file: host, problems: []}], {[a.id]: a});
  assert.deepStrictEqual(r.sent, {});
  assert.strictEqual(r.list[0].file, host);
});
