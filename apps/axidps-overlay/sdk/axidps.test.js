const test = require("node:test");
const assert = require("node:assert");
const { kit, makeSdk, text } = require("./axidps.js");

test("fightStatus texts", () => {
  assert.deepStrictEqual(kit.fightStatus(null), { text: "waiting for core", live: false });
  assert.deepStrictEqual(kit.fightStatus({ state: "fight", cleared: true }), { text: "cleared", live: false });
  assert.deepStrictEqual(kit.fightStatus({ state: "last", past: 7, fight: { duration_ms: 65000 } }), { text: "past fight 1:05", live: false, past: true });
  assert.deepStrictEqual(kit.fightStatus({ state: "fight", fight: { duration_ms: 83000 } }),
    { text: "in combat 1:23", live: true });
  assert.deepStrictEqual(kit.fightStatus({ state: "last", fight: { duration_ms: 5000 } }),
    { text: "last fight 0:05", live: false });
  assert.deepStrictEqual(kit.fightStatus({ state: "idle" }), { text: "out of combat", live: false });
  assert.deepStrictEqual(kit.fightStatus({ state: "idle", game_updated: true }), { text: "needs an update", live: false });
});

test("emptyText texts", () => {
  assert.strictEqual(kit.emptyText(null), "Waiting for axidps core.");
  assert.strictEqual(kit.emptyText({ state: "fight", cleared: true }), "Cleared. The next fight starts fresh.");
  assert.strictEqual(kit.emptyText({ state: "idle" }), "No fight yet.");
  assert.strictEqual(kit.emptyText({ state: "idle", game_updated: true }),
    "Guild Wars 2 just updated. AxiDPS needs an update for fights and logs.");
  assert.strictEqual(kit.emptyText({ state: "fight" }), "No squad data for this fight yet.");
});

test("kit helpers", () => {
  assert.strictEqual(kit.fmt(12345), "12.3k");
  assert.strictEqual(kit.fmt(2500000), "2.50M");
  assert.strictEqual(kit.clock(61000), "1:01");
  assert.strictEqual(kit.esc('<a href="x">&'), "&lt;a href=&quot;x&quot;&gt;&amp;");
  assert.strictEqual(kit.profColor(1), "#72c1d9");
  assert.strictEqual(kit.profColor(99), kit.PROF[0]);
});

// A frame's window as far as the SDK needs one, with no DOM.
function fakeWin() {
  const posted = [], listeners = {};
  const parent = { postMessage: (m, origin) => posted.push({ m, origin }) };
  const w = {
    parent, posted,
    console: { log() {}, warn() {}, error() {} },
    addEventListener: (t, f) => (listeners[t] = listeners[t] || []).push(f),
    fire: (t, e) => (listeners[t] || []).forEach(f => f(e)),
    fromPage: data => w.fire("message", { source: parent, data }),
  };
  return w;
}
const msgs = (w, type) => w.posted.map(p => p.m).filter(m => m.type === type);

test("sdk says hello, then ready and fight reach the plugin", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  assert.strictEqual(msgs(w, "hello").length, 1);
  assert.strictEqual(w.posted[0].origin, "*");
  let info = null, feed = null;
  sdk.ready(i => { info = i; });
  sdk.on("fight", f => { feed = f; });
  w.fromPage({ axidps: 1, type: "ready", plugin: "x.y", window: "card", api: 1, permissions: ["fight"] });
  assert.deepStrictEqual(info, { plugin: "x.y", window: "card", api: 1, permissions: ["fight"] });
  w.fromPage({ axidps: 1, type: "fight", feed: { state: "fight", players: [] } });
  assert.deepStrictEqual(feed, { state: "fight", players: [] });
  // ready after the fact still calls back
  let late = null;
  sdk.ready(i => { late = i; });
  assert.strictEqual(late.plugin, "x.y");
});

test("sdk perf reaches the plugin, and a late handler gets the latest", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  let got = null;
  sdk.on("perf", p => { got = p; });
  w.fromPage({ axidps: 1, type: "perf", perf: { fps: 60, ping: 80, tick_rate: 25 } });
  assert.deepStrictEqual(got, { fps: 60, ping: 80, tick_rate: 25 });
  let late = null;
  sdk.on("perf", p => { late = p; });
  assert.deepStrictEqual(late, { fps: 60, ping: 80, tick_rate: 25 });
});

test("players_reach_handlers_and_late_handlers_get_latest", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  let got = null;
  sdk.on("players", p => { got = p; });
  w.fromPage({ axidps: 1, type: "players", players: { x: 1 } });
  assert.deepStrictEqual(got, { x: 1 });
  let late = null;
  sdk.on("players", p => { late = p; });
  assert.deepStrictEqual(late, { x: 1 });
});

test("squad reaches handlers, and late handlers get the latest", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  let got = null;
  sdk.on("squad", p => { got = p; });
  w.fromPage({ axidps: 1, type: "squad", squad: { members: [1] } });
  assert.deepStrictEqual(got, { members: [1] });
  let late = null;
  sdk.on("squad", p => { late = p; });
  assert.deepStrictEqual(late, { members: [1] });
  assert.ok(sdk.events.includes("squad") && sdk.events.includes("fight"));
});

test("build reaches handlers, null included, and late handlers get the latest", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  const got = [];
  sdk.on("build", b => got.push(b));
  w.fromPage({ axidps: 1, type: "build", build: { profession: "Guardian", equipment: [] } });
  w.fromPage({ axidps: 1, type: "build", build: null });
  assert.deepStrictEqual(got, [{ profession: "Guardian", equipment: [] }, null]);
  let late = "unset";
  sdk.on("build", b => { late = b; });
  assert.strictEqual(late, null, "a late handler hears the latest, even null");
  assert.ok(sdk.events.includes("build"));
});

test("combat batches reach handlers, and a late handler gets no old batch", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  const got = [];
  sdk.on("combat", b => got.push(b));
  w.fromPage({ axidps: 1, type: "combat", batch: { events: [{ seq: 1 }], agents: {}, skills: {}, missed: 0 } });
  assert.deepStrictEqual(got.map(b => b.events[0].seq), [1]);
  let late = null;
  sdk.on("combat", b => { late = b; });
  assert.strictEqual(late, null);
  assert.ok(sdk.events.includes("combat"));
  // The first combat handler asks the page for batches; later ones don't ask again.
  assert.deepStrictEqual(msgs(w, "listen").map(m => m.event), ["combat"]);
});

test("a window with no combat handler doesn't ask for combat batches", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  sdk.on("fight", () => {});
  assert.deepStrictEqual(msgs(w, "listen"), []);
});

test("logs.fetch reads a log from the plugin's own _logs/", async () => {
  const w = fakeWin();
  const asked = [];
  w.fetch = url => { asked.push(url); return Promise.resolve({ ok: url.endsWith(".zevtc"), status: 404, arrayBuffer: () => Promise.resolve(new ArrayBuffer(3)) }); };
  const sdk = makeSdk(w);
  const buf = await sdk.logs.fetch("20261128-1200 (1).zevtc");
  assert.strictEqual(buf.byteLength, 3);
  assert.deepStrictEqual(asked, ["/_logs/20261128-1200%20(1).zevtc"]);
  await assert.rejects(sdk.logs.fetch("x.txt"), /404/);
  await assert.rejects(sdk.logs.fetch(""), /needs a log name/);
});

test("world.set posts this plugin's markers, at most 64", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  sdk.world.set([{ at: "self" }]);
  sdk.world.set(Array(70).fill({ at: "self" }));
  sdk.world.clear();
  const sent = msgs(w, "world");
  assert.deepStrictEqual(sent.map(m => m.markers.length), [1, 64, 0]);
  assert.deepStrictEqual(sdk.world.shapes, ["circle", "ring", "square", "diamond"]);
});

test("sdk specIcon", () => {
  const sdk = makeSdk(fakeWin());
  assert.strictEqual(sdk.specIcon("Firebrand"), "/_sdk/icons/Firebrand.png");
  assert.strictEqual(sdk.specIcon("Ü x"), "/_sdk/icons/%C3%9C%20x.png");
  assert.strictEqual(sdk.specIcon(""), "");
  assert.strictEqual(sdk.specIcon(null), "");
  assert.strictEqual(sdk.specIcon("Firebrand", "svg"), "/_sdk/icons/Firebrand.svg");
  assert.strictEqual(sdk.specIcon("", "svg"), "");
});

test("sdk buffIcon and BUFFS", () => {
  const sdk = makeSdk(fakeWin());
  assert.strictEqual(sdk.buffIcon(740), "/_sdk/icons/buffs/might.svg");
  assert.strictEqual(sdk.buffIcon("740"), "/_sdk/icons/buffs/might.svg");
  assert.strictEqual(sdk.buffIcon("Might"), "/_sdk/icons/buffs/might.svg");
  assert.strictEqual(sdk.buffIcon("blinded"), "/_sdk/icons/buffs/blind.svg");
  assert.strictEqual(sdk.buffIcon("blind"), "/_sdk/icons/buffs/blind.svg");
  assert.strictEqual(sdk.buffIcon(5974), "");
  assert.strictEqual(sdk.buffIcon(""), "");
  assert.strictEqual(sdk.buffIcon(null), "");
  assert.strictEqual(sdk.buffIcon("../x"), "");
  assert.strictEqual(sdk.BUFFS.length, 26);
  assert.strictEqual(sdk.BUFFS.filter(b => b.kind === "boon").length, 12);
  assert.ok(Object.isFrozen(sdk.BUFFS) && Object.isFrozen(sdk.BUFFS[0]));
});

test("BUFFS match the page's icon table and the shipped SVGs", () => {
  const fs = require("fs"), path = require("path");
  const ui = fs.readFileSync(path.join(__dirname, "../page/ui.js"), "utf8");
  const table = ui.match(/const BUFF_SVGS = \{([\s\S]*?)\};/)[1];
  const page = Object.fromEntries([...table.matchAll(/(\d+): "([a-z]+)"/g)].map(m => [Number(m[1]), m[2]]));
  const mine = Object.fromEntries(kit.BUFFS.map(b => [b.id, b.file]));
  assert.deepStrictEqual(mine, page);
  const pkg = path.join(__dirname, "../../../node_modules/gw2-class-icons");
  if (fs.existsSync(pkg)) {
    for (const b of kit.BUFFS) {
      const dir = b.kind === "boon" ? "boons" : "conditions";
      assert.ok(fs.existsSync(path.join(pkg, dir, "svg", b.file + ".svg")), b.file);
    }
  }
});

test("sdk ignores messages not from the page", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  let feed = null;
  sdk.on("fight", f => { feed = f; });
  w.fire("message", { source: {}, data: { axidps: 1, type: "fight", feed: { state: "fight" } } });
  w.fromPage({ axidps: 2, type: "fight", feed: { state: "fight" } });
  assert.strictEqual(feed, null);
});

test("sdk settings", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  let got = null;
  sdk.on("settings", v => { got = v; });
  w.fromPage({ axidps: 1, type: "settings", value: { big: true } });
  assert.deepStrictEqual(got, { big: true });
  assert.deepStrictEqual(sdk.settings.get(), { big: true });
  sdk.settings.set({ big: false });
  assert.deepStrictEqual(msgs(w, "settings").pop(), { axidps: 1, type: "settings", value: { big: false } });
  assert.deepStrictEqual(sdk.settings.get(), { big: false });
});

test("sdk settings.set over 16 KB logs an error and keeps the old value", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  sdk.settings.set({ a: 1 });
  const before = msgs(w, "settings").length;
  sdk.settings.set({ s: "x".repeat(17000) });
  assert.strictEqual(msgs(w, "settings").length, before, "not sent");
  assert.deepStrictEqual(sdk.settings.get(), { a: 1 }, "the local value stays");
  const err = msgs(w, "log").pop();
  assert.strictEqual(err.level, "error");
  assert.match(err.msg, /settings\.set: \d+ bytes as JSON, at most 16384; not saved/);
  // Multi-byte text counts in bytes, as the page counts it.
  sdk.settings.set({ s: "é".repeat(8190) });
  assert.deepStrictEqual(sdk.settings.get(), { a: 1 });
  const cyclic = {}; cyclic.self = cyclic;
  sdk.settings.set(cyclic);
  assert.match(msgs(w, "log").pop().msg, /can't be saved as JSON/);
  sdk.settings.set({ s: "x".repeat(16000) });
  assert.strictEqual(sdk.settings.get().s.length, 16000, "just under the limit is saved");
});

test("sdk window calls", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  sdk.window.setTitle("Hi");
  sdk.window.setStatus("in combat", { live: true });
  sdk.window.resize(100.2, 50.7);
  assert.deepStrictEqual(msgs(w, "title").pop(), { axidps: 1, type: "title", text: "Hi" });
  assert.deepStrictEqual(msgs(w, "status").pop(), { axidps: 1, type: "status", text: "in combat", live: true });
  assert.deepStrictEqual(msgs(w, "resize").pop(), { axidps: 1, type: "resize", w: 101, h: 51 });
  const el = { dataset: {} };
  sdk.window.tip(el, "a tip");
  assert.strictEqual(el.dataset.tip, "a tip");
});

test("sdk answers pings", () => {
  const w = fakeWin();
  makeSdk(w);
  w.fromPage({ axidps: 1, type: "ping", n: 7 });
  assert.deepStrictEqual(msgs(w, "pong").pop(), { axidps: 1, type: "pong", n: 7 });
});

test("console.warn/error and errors become log messages", () => {
  const w = fakeWin();
  let orig = 0;
  w.console.error = () => { orig++; };
  makeSdk(w);
  w.console.error("x");
  assert.deepStrictEqual(msgs(w, "log").pop(), { axidps: 1, type: "log", level: "error", msg: "x" });
  assert.strictEqual(orig, 1, "the original console.error still runs");
  w.console.warn("a", 1, { b: 2 });
  assert.deepStrictEqual(msgs(w, "log").pop(), { axidps: 1, type: "log", level: "warn", msg: 'a 1 {"b":2}' });
  w.fire("error", { message: "boom", filename: "axidps-plugin://x.y/a.js", lineno: 3 });
  assert.match(msgs(w, "log").pop().msg, /boom/);
  w.fire("unhandledrejection", { reason: new Error("nope") });
  assert.match(msgs(w, "log").pop().msg, /nope/);
  w.console.log("quiet");
  assert.ok(!msgs(w, "log").some(m => m.msg === "quiet"));
});

test("tipPos keeps the tooltip inside an autosized 150x50 frame", () => {
  const { tipPos } = require("./axidps.js");
  const box = { left: 0, top: 0, width: 150, height: 50, bottom: 50 }; // the whole body
  // No room below or above: kept inside, overlapping the element (unclamped: y = -22).
  assert.deepStrictEqual(tipPos(box, 40, 20, 150, 50), [55, 2]);
  // A wide tip near the right edge stays in the frame.
  assert.deepStrictEqual(tipPos({ left: 120, top: 5, width: 30, height: 10, bottom: 15 }, 100, 20, 150, 50), [48, 17]);
  // Room below: under the element, centred.
  assert.deepStrictEqual(tipPos({ left: 50, top: 5, width: 50, height: 10, bottom: 15 }, 30, 20, 150, 200), [60, 17]);
  // No room below but room above: above it.
  assert.deepStrictEqual(tipPos({ left: 50, top: 150, width: 50, height: 40, bottom: 190 }, 30, 20, 150, 200), [60, 128]);
});

test("sdk textures", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  assert.ok(sdk.textures.targets.includes("commander.red"));
  sdk.textures.set([{ target: "commander.red", color: "#d55e00" }, { target: "nope" }]);
  const last = () => w.posted[w.posted.length - 1].m;
  assert.deepStrictEqual(last(), { axidps: 1, type: "textures", rules: [{ target: "commander.red", color: "#d55e00" }] });
  sdk.textures.clear();
  assert.deepStrictEqual(last(), { axidps: 1, type: "textures", rules: [] });
  const n = w.posted.length;
  sdk.textures.set("nope");
  assert.strictEqual(w.posted[w.posted.length - 1].m.type, "log", "a bad call only logs");
  assert.strictEqual(w.posted.length, n + 1);
});

test("outline.set posts a copy, clear posts null, bad input logs", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  const last = () => w.posted[w.posted.length - 1].m;
  const obj = { on: true };
  sdk.outline.set(obj);
  assert.deepStrictEqual(last(), { axidps: 1, type: "outline", settings: { on: true } });
  assert.notStrictEqual(last().settings, obj);
  sdk.outline.clear();
  assert.deepStrictEqual(last(), { axidps: 1, type: "outline", settings: null });
  const n = w.posted.length;
  sdk.outline.set([1]);
  assert.strictEqual(last().type, "log");
  assert.match(last().msg, /outline.set needs an object/);
  assert.strictEqual(w.posted.length, n + 1);
});

test("sdk marks the body for a see-through window or a hub page", () => {
  const w = fakeWin();
  const cls = new Set();
  w.document = { documentElement: { style: { setProperty() {} } },
    body: { getBoundingClientRect: () => ({ width: 300, height: 40 }),
      classList: { toggle: (c, on) => { if (on) cls.add(c); else cls.delete(c); } } } };
  const sdk = makeSdk(w);
  let got = null;
  sdk.on("frame", f => { got = f; });
  w.fromPage({ axidps: 1, type: "frame", clear: true, page: false });
  assert.deepStrictEqual([...cls].sort(), ["axidps-clear"]);
  assert.deepStrictEqual(got, { clear: true, page: false, fixW: false, fixH: false });
  w.fromPage({ axidps: 1, type: "frame", clear: false, page: true });
  assert.deepStrictEqual([...cls].sort(), ["axidps-page"]);
});

test("sdk marks a fixed width or height so the body fills or scrolls that way", () => {
  const w = fakeWin();
  const cls = new Set(), rootCls = new Set();
  const tog = set => ({ toggle: (c, on) => { if (on) set.add(c); else set.delete(c); } });
  w.document = { documentElement: { style: { setProperty() {} }, classList: tog(rootCls) },
    body: { getBoundingClientRect: () => ({ width: 420, height: 40 }), classList: tog(cls) } };
  const sdk = makeSdk(w);
  let got = null;
  sdk.on("frame", f => { got = f; });
  w.fromPage({ axidps: 1, type: "frame", clear: false, page: false, fixW: true, fixH: true });
  assert.deepStrictEqual([...cls].sort(), ["axidps-fixh", "axidps-fixw"]);
  assert.deepStrictEqual([...rootCls], ["axidps-fixh"]);
  assert.deepStrictEqual(got, { clear: false, page: false, fixW: true, fixH: true });
  // The body's new size goes to the page at once.
  assert.ok(w.posted.some(p => p.m.type === "resize" && p.m.w === 420), JSON.stringify(w.posted));
  w.fromPage({ axidps: 1, type: "frame", clear: false, page: false, fixW: false, fixH: false });
  assert.deepStrictEqual([...cls], []);
  assert.deepStrictEqual([...rootCls], []);
});

// The page answers hello at once, so "frame" can come while the document is still loading (say,
// held up by a <script src> in its head) and has no body yet. The body still gets marked once it
// exists, or a hub page stays as wide as its content and nothing in it wraps.
test("a frame message that comes before the body is applied once the body exists", () => {
  const w = fakeWin();
  const cls = new Set(), docListeners = {};
  const el = () => ({ style: {}, appendChild() {} });
  const doc = { readyState: "loading", body: null, head: el(), documentElement: { style: { setProperty() {} }, appendChild() {} },
    createElement: el, addEventListener: (t, f) => (docListeners[t] = docListeners[t] || []).push(f) };
  w.document = doc;
  w.ResizeObserver = function () { this.observe = () => {}; };
  makeSdk(w);
  w.fromPage({ axidps: 1, type: "frame", clear: false, page: true });
  doc.body = { appendChild() {}, getBoundingClientRect: () => ({ width: 300, height: 40 }),
    classList: { toggle: (c, on) => { if (on) cls.add(c); else cls.delete(c); } } };
  doc.readyState = "interactive";
  (docListeners.DOMContentLoaded || []).forEach(f => f());
  assert.deepStrictEqual([...cls].sort(), ["axidps-page"]);
});

// ---- text size (Settings) ----

test("text size steps: labels and values, Normal the default", () => {
  assert.deepStrictEqual(text.SIZES, [[80, "Smallest"], [90, "Small"], [100, "Normal"], [115, "Large"],
    [130, "Larger"], [150, "Largest"]]);
});

test("a stored text size round-trips; unknown or missing falls back to 100", () => {
  for (const v of [...text.SIZES.map(([p]) => p), 80, 85, 95, 123, 150]) {
    // saved to ui.json and read back
    assert.strictEqual(text.size(JSON.parse(JSON.stringify({textSize: v})).textSize), v);
  }
  for (const bad of [undefined, null, 0, 1, 1.15, 79, 151, 97.5, 200, "big", "", "115", true, {}, [], NaN, -80]) {
    assert.strictEqual(text.size(bad), 100, String(bad));
  }
});

const MID = {fs: 12, rh: 21, bh: 32};
test("Normal text keeps today's sizes, compact or not", () => {
  // Without compact: the theme's rows and bar.
  assert.deepStrictEqual(text.metrics(MID, 1, false), {rh: 21, bh: 32, hh: 22, fh: 22, tbh: 22});
  assert.deepStrictEqual(text.metrics({fs: 11.5, rh: 18, bh: 26}, 1, false), {rh: 18, bh: 26, hh: 22, fh: 22, tbh: 22});
  // Compact: today's 16 px rows, 22 px bar, 16 px header and footer.
  assert.deepStrictEqual(text.metrics(MID, 1, true), {rh: 16, bh: 22, hh: 16, fh: 16, tbh: 22});
  assert.strictEqual(text.col(78, 1, false), 78);
  assert.strictEqual(text.box(250, 1, false), 250);
  assert.strictEqual(text.box(250, 1, true), 200);
});

// A line of f px text is f * 1.3 tall (the page's line-height).
const fits = (m, s, fs) => {
  assert.ok(m.rh >= Math.ceil(fs * s * 1.3 - 1e-6), `row ${m.rh} for ${fs * s}px`);
  assert.ok(m.hh >= Math.ceil(10.5 * s * 1.3 - 1e-6), `header ${m.hh}`);
  assert.ok(m.fh >= Math.ceil(11 * s * 1.3 - 1e-6), `footer ${m.fh}`);
  assert.ok(m.bh >= Math.ceil(fs * s * 1.3 - 1e-6) && m.bh >= m.tbh, `bar ${m.bh}`);
};
test("rows at the smallest and largest steps, compact off and on", () => {
  const small = text.metrics(MID, 0.8, false), large = text.metrics(MID, 1.5, false);
  const smallC = text.metrics(MID, 0.8, true), largeC = text.metrics(MID, 1.5, true);
  assert.deepStrictEqual(small, {rh: 18, bh: 29, hh: 19, fh: 19, tbh: 18});
  assert.deepStrictEqual(large, {rh: 29, bh: 40, hh: 29, fh: 29, tbh: 33});
  assert.deepStrictEqual(smallC, {rh: 13, bh: 19, hh: 13, fh: 13, tbh: 18});
  assert.deepStrictEqual(largeC, {rh: 24, bh: 33, hh: 23, fh: 23, tbh: 33});
  fits(small, 0.8, 12); fits(large, 1.5, 12); fits(smallC, 0.8, 12); fits(largeC, 1.5, 12);
  // Compact is always tighter, never taller.
  for (const k of ["rh", "bh", "hh", "fh"]) {
    assert.ok(smallC[k] < small[k] && largeC[k] < large[k], k);
  }
  // Every step and theme size fits its text.
  for (const [v] of text.SIZES) for (const st of [MID, {fs: 11.5, rh: 18, bh: 26}, {fs: 13, rh: 21, bh: 30}]) {
    fits(text.metrics(st, v / 100, false), v / 100, st.fs);
    fits(text.metrics(st, v / 100, true), v / 100, st.fs);
  }
});

test("columns at the smallest and largest steps, compact off and on", () => {
  // A 78 px column: 66 px of text and 6 px padding a side (4 in compact).
  assert.strictEqual(text.col(78, 0.8, false), 65);
  assert.strictEqual(text.col(78, 1.5, false), 111);
  assert.strictEqual(text.col(78, 0.8, true), 61);
  assert.strictEqual(text.col(78, 1.5, true), 107);
  assert.strictEqual(text.col(78, 1, true), 74);
  // The text part always scales with the text.
  for (const [v] of text.SIZES) for (const c of [false, true]) {
    assert.ok(text.col(78, v / 100, c) - (c ? 8 : 12) >= Math.floor(66 * v / 100), `${v} ${c}`);
  }
  // Boxes (names, bars, charts): with the text, compact 80%.
  assert.strictEqual(text.box(170, 0.8, false), 136);
  assert.strictEqual(text.box(170, 1.5, false), 255);
  assert.strictEqual(text.box(170, 0.8, true), 109);
  assert.strictEqual(text.box(170, 1.5, true), 204);
});

// A frame's document that records its CSS variables and body classes.
function lookDoc(w) {
  const vars = {}, cls = new Set();
  w.document = { documentElement: { style: { setProperty: (k, v) => { vars[k] = v; } } },
    body: { getBoundingClientRect: () => ({ width: 300, height: 40 }),
      classList: { toggle: (c, on) => { if (on) cls.add(c); else cls.delete(c); } } } };
  return { vars, cls };
}
const LOOK = { axidps: 1, type: "look", theme: "midnight", tokens: {}, style: { fs: 12, rh: 21, bh: 32 },
  opacity: 1, compact: false, rows: 15 };

test("the text size reaches plugins in look, as textScale and the CSS variables", () => {
  const w = fakeWin();
  const { vars, cls } = lookDoc(w);
  const sdk = makeSdk(w);
  let got = null;
  sdk.on("look", l => { got = l; });
  w.fromPage(Object.assign({}, LOOK, { textScale: 1.5 }));
  assert.strictEqual(got.textScale, 1.5);
  assert.strictEqual(got.compact, false);
  assert.strictEqual(vars["--text-scale"], "1.5");
  assert.strictEqual(vars["--fs"], "18px");
  assert.strictEqual(vars["--rh"], "29px");
  assert.strictEqual(vars["--bh"], "40px");
  w.fromPage(Object.assign({}, LOOK, { compact: true, textScale: 0.8 }));
  assert.strictEqual(got.textScale, 0.8);
  assert.ok(cls.has("compact"));
  assert.strictEqual(vars["--fs"], "9.6px");
  assert.strictEqual(vars["--rh"], "13px");
  assert.strictEqual(vars["--bh"], "19px");
});

test("a look without textScale (an older page) is Normal, and compact keeps the normal text size", () => {
  const w = fakeWin();
  const { vars } = lookDoc(w);
  const sdk = makeSdk(w);
  let got = null;
  sdk.on("look", l => { got = l; });
  w.fromPage(LOOK);
  assert.strictEqual(got.textScale, 1);
  assert.strictEqual(vars["--fs"], "12px");
  assert.strictEqual(vars["--rh"], "21px");
  w.fromPage(Object.assign({}, LOOK, { compact: true, textScale: 7 }));
  assert.strictEqual(got.textScale, 1, "not a step: Normal");
  assert.strictEqual(vars["--fs"], "12px");
  assert.strictEqual(vars["--rh"], "16px");
  assert.strictEqual(vars["--bh"], "22px");
});

test("a page in the hub's Options keeps the hub's text size", () => {
  const w = fakeWin();
  const { vars } = lookDoc(w);
  const sdk = makeSdk(w);
  let got = null;
  sdk.on("look", l => { got = l; });
  w.fromPage({ axidps: 1, type: "frame", clear: false, page: true });
  w.fromPage(Object.assign({}, LOOK, { textScale: 1.3 }));
  assert.strictEqual(got.textScale, 1.3, "the plugin still hears the setting");
  assert.strictEqual(vars["--text-scale"], "1");
  assert.strictEqual(vars["--fs"], "12px");
  // Back in a window: the meter size.
  w.fromPage({ axidps: 1, type: "frame", clear: false, page: false });
  assert.strictEqual(vars["--fs"], "15.6px");
});

test("sdk window.toggle asks for one of the plugin's windows, with JSON data", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  sdk.window.toggle("breakdown", { team: "enemy-a" });
  sdk.window.toggle("breakdown");
  assert.deepStrictEqual(msgs(w, "toggle"), [
    { axidps: 1, type: "toggle", window: "breakdown", data: { team: "enemy-a" } },
    { axidps: 1, type: "toggle", window: "breakdown", data: null }]);
  sdk.window.toggle(5);
  sdk.window.toggle("b", { s: "x".repeat(20000) });
  assert.strictEqual(msgs(w, "toggle").length, 2, "bad id or too much data: not sent");
  assert.strictEqual(msgs(w, "log").length, 2);
});

test("sdk window.close asks to close this window", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  sdk.window.close();
  assert.deepStrictEqual(msgs(w, "close"), [{ axidps: 1, type: "close" }]);
});

test("window_show_hide_post: a pop-up shows and hides itself", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  sdk.window.show();
  sdk.window.hide();
  assert.deepStrictEqual(msgs(w, "show"), [{ axidps: 1, type: "show" }]);
  assert.deepStrictEqual(msgs(w, "hide"), [{ axidps: 1, type: "hide" }]);
});

test("sdk opened reaches the plugin", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  let got;
  sdk.on("opened", o => { got = o; });
  w.fromPage({ axidps: 1, type: "opened", from: "summary", data: { team: "squad" } });
  assert.deepStrictEqual(got, { from: "summary", data: { team: "squad" } });
  w.fromPage({ axidps: 1, type: "opened", from: null, data: null });
  assert.deepStrictEqual(got, { from: null, data: null });
});

test("cursors posts picks, migrations and actions, and the state reaches the plugin", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  const last = () => w.posted[w.posted.length - 1].m;
  sdk.cursors.pick({ set: "p.x", colour: "white", size: 64 });
  assert.deepStrictEqual(last(), { axidps: 1, type: "cursors", pick: { set: "p.x", colour: "white", size: 64 } });
  sdk.cursors.migrate({ "0000000000000001": { file: "a.cur" } });
  assert.deepStrictEqual(last().migrate, { "0000000000000001": { file: "a.cur" } });
  for (const [fn, action] of [["import", "import"], ["openFolder", "open"], ["refresh", "refresh"], ["add", "add"], ["more", "more"]]) {
    sdk.cursors[fn](); assert.deepStrictEqual(last(), { axidps: 1, type: "cursors", action });
  }
  sdk.cursors.preview("Attack");
  assert.deepStrictEqual(last(), { axidps: 1, type: "cursors", preview: "Attack" });
  sdk.cursors.preview(null);
  assert.deepStrictEqual(last(), { axidps: 1, type: "cursors", preview: null });
  sdk.cursors.rename("folder:A", "B");
  assert.deepStrictEqual(last(), { axidps: 1, type: "cursors", rename: { set: "folder:A", name: "B" } });
  sdk.cursors.pack("pip.crisp-cursors", "remove");
  assert.deepStrictEqual(last(), { axidps: 1, type: "cursors", pack: { id: "pip.crisp-cursors", act: "remove" } });
  assert.strictEqual(sdk.cursors.set, undefined);
  let got = null;
  sdk.on("cursors", s => { got = s; });
  w.fromPage({ axidps: 1, type: "cursors", state: { files: [], game: [{ id: "1" }] } });
  assert.deepStrictEqual(got, { files: [], game: [{ id: "1" }] });
});

test("game reaches handlers and a late handler gets the latest", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  const got = [];
  sdk.on("game", g => got.push(g.mode));
  w.fromPage({ axidps: 1, type: "game", game: { mode: "wvw" } });
  assert.deepStrictEqual(got, ["wvw"]);
  let late = null;
  sdk.on("game", g => { late = g.mode; });
  assert.strictEqual(late, "wvw");
  assert.ok(sdk.events.includes("game"));
});

test("hotkey presses reach handlers, and a late handler gets no old press", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  const got = [];
  sdk.on("hotkey", h => got.push(h.id));
  w.fromPage({ axidps: 1, type: "hotkey", hotkey: { id: "start" } });
  w.fromPage({ axidps: 1, type: "hotkey", hotkey: { id: "start" } });
  assert.deepStrictEqual(got, ["start", "start"]);
  let late = null;
  sdk.on("hotkey", h => { late = h; });
  assert.strictEqual(late, null);
  assert.ok(sdk.events.includes("hotkey"));
});

test("toast, sound and copy post to the page; copy resolves with the page's answer", async () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  sdk.toast("  Pull in 10 ", "good");
  sdk.toast("plain", "loud");
  sdk.toast("   ");
  sdk.sound("ping");
  sdk.sound(3);
  const p = sdk.copy("hello");
  const sent = w.posted.map(x => x.m).filter(m => ["toast", "sound", "copy"].includes(m.type));
  assert.deepStrictEqual(sent.map(m => m.type), ["toast", "toast", "sound", "copy"]);
  assert.deepStrictEqual(sent[0].text + "|" + sent[0].kind, "Pull in 10|good");
  assert.strictEqual(sent[1].kind, undefined, "an unknown kind is left out");
  w.fromPage({ axidps: 1, type: "copied", n: sent[3].n, ok: true });
  assert.strictEqual(await p, true);
});

test("send posts on a channel; channel messages reach handlers and aren't replayed", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  sdk.send("raid.timers", { pull: 10 });
  assert.deepStrictEqual(msgs(w, "channel").map(m => [m.channel, m.data]), [["raid.timers", { pull: 10 }]]);
  const got = [];
  sdk.on("channel", m => got.push(m));
  w.fromPage({ axidps: 1, type: "channel", channel: "raid.timers", from: "b.b", data: 3 });
  assert.deepStrictEqual(got, [{ channel: "raid.timers", from: "b.b", data: 3 }]);
  let late = null;
  sdk.on("channel", m => { late = m; });
  assert.strictEqual(late, null);
});

test("gw2api.token asks the page and resolves with its answer", async () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  const p = sdk.gw2api.token();
  const q = sdk.gw2api.token();
  const asks = msgs(w, "gw2token");
  w.fromPage({ axidps: 1, type: "gw2token", n: asks[0].n, token: { token: "SUB", permissions: ["account"], expires: "x" } });
  w.fromPage({ axidps: 1, type: "gw2token", n: asks[1].n, token: null, error: "no key" });
  assert.strictEqual((await p).token, "SUB");
  assert.deepStrictEqual(await q, { token: null, error: "no key" });
});

test("popup_event: a pop-up hears whether it shows and is allowed", () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  const got = [];
  sdk.on("popup", v => got.push(v));
  w.fromPage({ axidps: 1, type: "popup", on: false, shown: true });
  assert.deepStrictEqual(got, [{ on: false, shown: true }]);
  assert.ok(sdk.events.includes("popup"));
});

test("files.read fetches the plugin's own _files/ with each segment encoded", async () => {
  const w = fakeWin();
  let url = null;
  w.fetch = async u => { url = u; return { ok: true, text: async () => "T", arrayBuffer: async () => new ArrayBuffer(3) }; };
  const sdk = makeSdk(w);
  assert.strictEqual(await sdk.files.read("packs/a b.taco/x.xml", "text"), "T");
  assert.strictEqual(url, "/_files/packs/a%20b.taco/x.xml");
  assert.strictEqual((await sdk.files.read("a.bin")).byteLength, 3);
  w.fetch = async () => ({ ok: false, status: 404 });
  await assert.rejects(sdk.files.read("nope"), /not found/);
});

test("files calls post to the page and resolve from its answer", async () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  const p = sdk.files.list();
  const ask = msgs(w, "files")[0];
  assert.strictEqual(ask.op, "list");
  assert.strictEqual(ask.path, "");
  w.fromPage({ axidps: 1, type: "files", n: ask.n, ok: [{ path: "a" }] });
  assert.deepStrictEqual(await p, [{ path: "a" }]);
  const q = sdk.files.remove("a");
  w.fromPage({ axidps: 1, type: "files", n: msgs(w, "files")[1].n, error: "not found" });
  await assert.rejects(q, /not found/);
});

test("files.download reports progress and resolves on ok", async () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  const got = [];
  const p = sdk.files.download("https://x.com/a.zip", "a.zip", { onProgress: (a, b) => got.push([a, b]) });
  const ask = msgs(w, "files")[0];
  assert.deepStrictEqual([ask.op, ask.url, ask.path], ["download", "https://x.com/a.zip", "a.zip"]);
  w.fromPage({ axidps: 1, type: "files", n: ask.n, progress: [5, 10] });
  w.fromPage({ axidps: 1, type: "files", n: ask.n, ok: { path: "a.zip", size: 10 } });
  assert.deepStrictEqual(got, [[5, 10]]);
  assert.deepStrictEqual(await p, { path: "a.zip", size: 10 });
});

test("files.write takes strings, ArrayBuffers and views, and rejects other data at once", async () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  const ps = [sdk.files.write("a", "hi"), sdk.files.write("b", new ArrayBuffer(2)),
    sdk.files.write("c", new Uint8Array([1, 2, 3, 4]).subarray(1, 3))];
  const sent = msgs(w, "files");
  for (const m of sent) w.fromPage({ axidps: 1, type: "files", n: m.n, ok: true });
  assert.deepStrictEqual(await Promise.all(ps), [true, true, true]);
  assert.strictEqual(sent.length, 3);
  assert.deepStrictEqual(Array.from(sent[2].data), [2, 3]);
  await assert.rejects(sdk.files.write("d", { x: 1 }), /bad data/);
  await assert.rejects(sdk.files.write("e", undefined), /bad data/);
  assert.strictEqual(msgs(w, "files").length, 3);
});

test("world.layer: one object per name, bad names throw", () => {
  const sdk = makeSdk(fakeWin());
  assert.strictEqual(sdk.world.layer("packs"), sdk.world.layer("packs"));
  assert.notStrictEqual(sdk.world.layer("packs"), sdk.world.layer("other"));
  for (const bad of ["", "A", "a b", "x".repeat(33), 5, null]) assert.throws(() => sdk.world.layer(bad), /layer name/);
});

test("world.layer: set posts and resolves with the page's answer; hide, show and clear post", async () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  const layer = sdk.world.layer("packs");
  const p = layer.set({ map: 15, icons: [{ id: 1, pos: [0, 0, 0] }] });
  const ask = msgs(w, "layer")[0];
  assert.deepStrictEqual([ask.op, ask.name, ask.map, ask.icons.length, ask.trails], ["set", "packs", 15, 1, []]);
  w.fromPage({ axidps: 1, type: "layer", n: ask.n, ok: { icons: 1, trails: 0, points: 0, dropped: 0, missing: [] } });
  assert.strictEqual((await p).icons, 1);
  const q = layer.set({ map: 15 });
  w.fromPage({ axidps: 1, type: "layer", n: msgs(w, "layer")[1].n, error: "bad icon: pos" });
  await assert.rejects(q, /bad icon: pos/);
  layer.hide([1, 2]); layer.show([1]); layer.clear();
  assert.deepStrictEqual(msgs(w, "layer").slice(2).map(m => [m.op, m.name, m.ids]), [["hide", "packs", [1, 2]], ["show", "packs", [1]], ["clear", "packs", undefined]]);
  await assert.rejects(layer.set({ map: 0 }), /map/);
  await assert.rejects(layer.set({ map: 5, icons: 3 }), /icons/);
});

test("world.layer: a post that throws leaves nothing pending", async () => {
  const w = fakeWin();
  const sdk = makeSdk(w);
  w.parent.postMessage = () => { throw new Error("gone"); };
  await assert.rejects(sdk.world.layer("x").set({ map: 5 }), /can't send/);
});

test("sdk typing: a focused field says so and takes forwarded keys", async () => {
  const w = fakeWin();
  class Ev { constructor(type, o) { Object.assign(this, o, { type }); this.defaultPrevented = false; } preventDefault() { this.defaultPrevented = true; } }
  w.Event = Ev;
  w.KeyboardEvent = Ev;
  const docL = {};
  const events = [];
  let block = null;
  const input = {
    tagName: "INPUT", getAttribute: k => (k === "type" ? "search" : null), value: "", selectionStart: 0, selectionEnd: 0, maxLength: 5,
    setSelectionRange(a, b) { this.selectionStart = a; this.selectionEnd = b; },
    dispatchEvent(e) { events.push(e.type === "keydown" ? "keydown:" + e.key : e.type); if (e.key === block) e.preventDefault(); return !e.defaultPrevented; },
    blur() { doc.activeElement = null; (docL.focusout || []).forEach(f => f()); },
  };
  const doc = { activeElement: null, addEventListener: (t, f) => (docL[t] = docL[t] || []).push(f) };
  w.document = doc;
  makeSdk(w);
  doc.activeElement = input;
  docL.focusin.forEach(f => f());
  assert.deepStrictEqual(msgs(w, "typing").map(m => m.on), [true]);
  const key = k => w.fromPage({ axidps: 1, type: "key", key: k });
  for (const k of ["a", "b", "c"]) key(k);
  assert.strictEqual(input.value, "abc");
  key("ArrowLeft"); key("X");
  assert.strictEqual(input.value, "abXc");
  key("Home"); key("Delete");
  assert.strictEqual(input.value, "bXc");
  key("End"); key("Backspace");
  assert.strictEqual(input.value, "bX");
  for (const k of ["1", "2", "3", "4"]) key(k);
  assert.strictEqual(input.value, "bX123", "maxlength");
  block = "Q"; key("Q");
  assert.strictEqual(input.value, "bX123", "a cancelled keydown skips the key");
  assert.ok(events.includes("input") && events.includes("keydown:Q"));
  key("Escape");
  await new Promise(r => setTimeout(r, 0));
  assert.deepStrictEqual(msgs(w, "typing").map(m => m.on), [true, false]);
  key("z");
  assert.strictEqual(input.value, "bX123", "no field, no typing");
});

test("a pack theme's fonts reach the frame from look, as @font-face rules (safe names, data: fonts only)", () => {
  const w = fakeWin();
  const { vars } = lookDoc(w);
  const styles = [];
  const sdk = makeSdk(w);
  // (Added after makeSdk: the test document has no body to start the tooltips in.)
  w.document.createElement = () => ({ textContent: "" });
  w.document.head = { appendChild: el => styles.push(el) };
  let got = null;
  sdk.on("look", l => { got = l; });
  const fonts = [{ family: "axp-morph.forge-Grenze-Bold", data: "data:font/woff2;base64,AAAA" },
    { family: 'x"}body{', data: "data:font/ttf;base64,QQ==" }, { family: "bad", data: "https://evil/f.ttf" }];
  w.fromPage(Object.assign({}, LOOK, { style: { fs: 12, font: '"axp-morph.forge-Grenze-Bold", system-ui' }, fonts }));
  assert.deepStrictEqual(got.fonts, fonts.slice(0, 2));
  assert.strictEqual(vars["--font"], '"axp-morph.forge-Grenze-Bold", system-ui');
  const css = styles.map(s => s.textContent).join("\n");
  assert.match(css, /@font-face \{ font-family: "axp-morph\.forge-Grenze-Bold"; src: url\(data:font\/woff2;base64,AAAA\) format\("woff2"\); \}/);
  assert.match(css, /@font-face \{ font-family: "xbody"; src: url\(data:font\/ttf;base64,QQ==\) format\("truetype"\); \}/);
  assert.doesNotMatch(css, /evil/);
  // The next look replaces them (one style element).
  const n = styles.length;
  w.fromPage(Object.assign({}, LOOK, { fonts: [] }));
  assert.strictEqual(styles.length, n);
  assert.deepStrictEqual(got.fonts, []);
  assert.doesNotMatch(styles[styles.length - 1].textContent, /font-face/);
});

test("class colours follow the theme: PROF in place, --prof-N set, defaults restored", () => {
  const w = fakeWin();
  const { vars } = lookDoc(w);
  const sdk = makeSdk(w);
  const before = kit.PROF;
  let got = null;
  sdk.on("look", l => { got = l; });
  const prof = ["#888", "#00ff00", "#abc", "nope", "#8cdc82", "#c08f95", "#f68a87", "#b679d5", "#52a76f", "#d16e5a"];
  w.fromPage(Object.assign({}, LOOK, { prof }));
  assert.strictEqual(kit.PROF, before, "the same array object");
  assert.strictEqual(kit.PROF[1], "#00ff00");
  assert.strictEqual(kit.profColor(1), "#00ff00");
  assert.strictEqual(kit.PROF[2], "#abc");
  assert.strictEqual(kit.PROF[3], "#d09c59", "a bad colour falls back to the default");
  assert.strictEqual(vars["--prof-1"], "#00ff00");
  assert.strictEqual(vars["--prof-3"], "#d09c59");
  assert.strictEqual(got.prof[1], "#00ff00");
  w.fromPage(LOOK);
  assert.strictEqual(kit.PROF, before);
  assert.strictEqual(kit.PROF[1], "#72c1d9");
  assert.strictEqual(vars["--prof-1"], "#72c1d9");
  assert.strictEqual(got.prof[1], "#72c1d9");
});

test("combatTypes names the combat events this axidps sends, siege throws included", () => {
  const sdk = makeSdk(fakeWin());
  assert.deepEqual(sdk.combatTypes,
    ["strike", "condi", "heal", "buff", "buff_end", "cast", "state", "target", "siege"]);
});
