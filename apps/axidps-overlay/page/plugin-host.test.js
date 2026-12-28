const test = require("node:test");
const assert = require("node:assert");
const ph = require("./plugin-host.js");

const win = (id, extra) => Object.assign({ id, title: id, entry: id + ".html", description: "", icon: "chart",
  open: false, place: "beside-meter" }, extra);
const plugin = (id, extra) => Object.assign({ id, name: id, version: "1.0.0", author: "a", api: 1,
  permissions: ["fight"], network: [], windows: [win("w")], bundled: false }, extra);

test("aliases: windows get p1, p2 in order, bundled or not", () => {
  const list = [
    plugin("axidps.perf", { bundled: true, windows: [win("perf")] }),
    plugin("someone.long-plugin-name-for-testing", { windows: [win("a-window-with-a-long-id"), win("b")] }),
  ];
  const ws = ph.validManifestWindows(list);
  assert.deepStrictEqual(ws.map(w => w.alias), ["p1", "p2", "p3"]);
  assert.deepStrictEqual(ws.map(w => w.fullId), ["axidps.perf/perf",
    "someone.long-plugin-name-for-testing/a-window-with-a-long-id", "someone.long-plugin-name-for-testing/b"]);
  for (const w of ws) assert.ok(Buffer.byteLength(w.alias) <= 16, w.alias);
  assert.strictEqual(ws[1].plugin.id, "someone.long-plugin-name-for-testing");
  assert.strictEqual(ws[1].win.id, "a-window-with-a-long-id");
});

test("validManifestWindows skips plugins with errors and disabled ones, aliases stay put", () => {
  const list = [plugin("a.one"), plugin("b.two", { error: "needs verification" }), plugin("c.three"), plugin("d.four")];
  const ws = ph.validManifestWindows(list, p => p.id !== "c.three");
  assert.deepStrictEqual(ws.map(w => [w.plugin.id, w.alias]), [["a.one", "p1"], ["d.four", "p3"]]);
});

test("validManifestWindows drops bad window ids and duplicates", () => {
  const ws = ph.validManifestWindows([plugin("a.one", { windows: [win("ok"), win("Bad/Id"), win("ok")] }),
    null, "junk", { id: "x" }]);
  assert.deepStrictEqual(ws.map(w => w.fullId), ["a.one/ok"]);
});

test("isEnabled", () => {
  const b = plugin("axidps.fight", { bundled: true });
  assert.strictEqual(ph.isEnabled(b, {}), true, "bundled default on");
  assert.strictEqual(ph.isEnabled(b, { "axidps.fight": { enabled: false } }), false);
  const p = plugin("x.y");
  assert.strictEqual(ph.isEnabled(p, {}), false, "player plugin default off");
  assert.strictEqual(ph.isEnabled(p, undefined), false);
  const saved = { "x.y": { enabled: true, granted: ["fight"] } };
  assert.strictEqual(ph.isEnabled(p, saved), true, "enabled with every grant");
  const more = plugin("x.y", { network: ["x.com"] });
  assert.strictEqual(ph.isEnabled(more, saved), false, "the manifest gained net:x.com");
  assert.strictEqual(ph.isEnabled(plugin("x.y", { error: "needs verification" }), saved), false);
});

test("grantsOf and permissionLines", () => {
  const p = plugin("x.y", { network: ["api.example.com", "*.cdn.example.com"] });
  assert.deepStrictEqual(ph.grantsOf(p), ["fight", "net:api.example.com", "net:*.cdn.example.com"]);
  assert.deepStrictEqual(ph.permissionLines(p),
    ["Reads your fight data, 3 seconds late", "Talks to api.example.com", "Talks to *.cdn.example.com"]);
  assert.deepStrictEqual(ph.permissionLines(plugin("x.y", { permissions: ["fight", "world", "position", "squad", "enemies"] })),
    ["Reads your fight data, 3 seconds late", "Draws over the game world", "Reads your position and camera",
      "Reads your squad and party", "Reads players around you, enemies included, and other teams' WvW upgrades", "Sees where your squad mates are"]);
});

test("migrateSaved moves the plugin windows' position and open state back to the built-in ids, once", () => {
  const s = { pos: { fight: [1, 2], "axidps.fight/fight": [5, 6], meter: [3, 4] },
    open: { "axidps.healing/healing": true }, cfg: { "axidps.timeline/timeline": { a: 1 }, timeline: { b: 2 } } };
  const want = { pos: { fight: [5, 6], meter: [3, 4] }, open: { healing: true }, cfg: { timeline: { b: 2 } } };
  const once = ph.migrateSaved(s);
  assert.deepStrictEqual(once, want);
  // Nothing left to move: a window moved since stays where it is.
  once.pos.fight = [9, 9];
  assert.deepStrictEqual(ph.migrateSaved(once).pos.fight, [9, 9]);
  assert.deepStrictEqual(ph.migrateSaved({}), {});
});

test("clampSize", () => {
  assert.deepStrictEqual(ph.clampSize(5, 5000), [40, 1000]);
  assert.deepStrictEqual(ph.clampSize(2000, 3), [1000, 24]);
  assert.deepStrictEqual(ph.clampSize(100.2, 50.5), [100.2, 50.5]);
  assert.deepStrictEqual(ph.clampSize(39.5, 23.9), [40, 24]);
  assert.deepStrictEqual(ph.clampSize(NaN, "x"), [240, 120]);
  // A hub page: the hub scrolls it, so it may be much taller.
  assert.deepStrictEqual(ph.clampSize(2000, 2400, true), [1000, 2400]);
  assert.deepStrictEqual(ph.clampSize(500, 90000, true), [500, 8000]);
});

test("accept", () => {
  const ok = [
    { axidps: 1, type: "hello" },
    { axidps: 1, type: "resize", w: 100, h: 50 },
    { axidps: 1, type: "title", text: "Hi" },
    { axidps: 1, type: "status", text: "in combat 1:00", live: true },
    { axidps: 1, type: "status", text: "" },
    { axidps: 1, type: "settings", value: { a: 1 } },
    { axidps: 1, type: "log", level: "warn", msg: "x" },
    { axidps: 1, type: "log", level: "error", msg: "x" },
    { axidps: 1, type: "pong", n: 3 },
  ];
  for (const m of ok) assert.strictEqual(ph.accept(m), true, JSON.stringify(m));
  const cyclic = {}; cyclic.self = cyclic;
  const bad = [
    { axidps: 2, type: "hello" },
    { axidps: 1, type: "nope" },
    { axidps: 1, type: "settings", value: { s: "x".repeat(20 * 1024) } },
    { axidps: 1, type: "settings", value: cyclic },
    { axidps: 1, type: "settings" },
    { axidps: 1, type: "title", text: "x".repeat(81) },
    { axidps: 1, type: "status", text: "x".repeat(81) },
    { axidps: 1, type: "status", text: "a", live: "yes" },
    { axidps: 1, type: "title", text: 5 },
    { axidps: 1, type: "resize", w: "100", h: 50 },
    { axidps: 1, type: "resize", w: Infinity, h: 50 },
    { axidps: 1, type: "log", level: "info", msg: "x" },
    { axidps: 1, type: "log", level: "warn", msg: 5 },
    { axidps: 1, type: "pong", n: "1" },
    null, undefined, "hello", 1, [], ["axidps", 1],
  ];
  bad.forEach((m, i) => assert.strictEqual(ph.accept(m), false, "bad #" + i));
  assert.strictEqual(ph.accept({ axidps: 1, type: "title", text: "x".repeat(80) }), true);
  assert.strictEqual(ph.accept({ axidps: 1, type: "settings", value: { s: "x".repeat(16000) } }), true);
});

test("logGate: 20 lines a second, the rest counted", () => {
  const gate = ph.logGate();
  let pass = 0, last = null;
  for (let i = 0; i < 25; i++) { last = gate(1000 + i * 10); if (last.pass) pass++; }
  assert.strictEqual(pass, 20);
  assert.strictEqual(last.dropped, 5);
  const next = gate(2100);
  assert.strictEqual(next.pass, true, "a new second lets lines through again");
  assert.strictEqual(next.dropped, 0);
});

test("resizeGate: a size change at once, then at most one per 250 ms", () => {
  const g = ph.resizeGate(250);
  assert.equal(g(1000), 0);
  assert.equal(g(1005), 245);
  assert.equal(g(1200), 50);
  assert.equal(g(1250), 0);
  assert.equal(g(1260), 240);
  assert.equal(g(2000), 0);
});

test("route: the sender is event.source only, never the body", () => {
  const a = {}, b = {}, entA = { plugin: { id: "a.one" } }, entB = { plugin: { id: "b.two" } };
  const map = new Map([[a, entA], [b, entB]]);
  const ev = { source: a, data: { axidps: 1, type: "log", level: "warn", msg: "x", plugin: "b.two", window: "w" } };
  assert.strictEqual(ph.route(map, ev), entA);
  assert.strictEqual(ph.route(map, { source: {}, data: ev.data }), null);
  assert.strictEqual(ph.route(map, { source: null, data: ev.data }), null);
});

test("overCap: windows past the cap, in order, count as closed", () => {
  const ws = [1, 2, 3, 4, 5, 6].map(i => ({ id: "w" + i, open: i !== 2 }));
  assert.deepStrictEqual(ph.overCap(ws, w => w.open, 3).map(w => w.id), ["w5", "w6"]);
  assert.deepStrictEqual(ph.overCap(ws, w => w.open, 14), []);
  // 16 table slots minus the hub and Arrange: 14 windows open by default, a 15th from a manifest.
  const many = Array.from({ length: 15 }, (_, i) => ({ id: "p" + i }));
  assert.deepStrictEqual(ph.overCap(many, () => true, ph.MAX_OPEN - 2).map(w => w.id), ["p14"]);
});

test("nameTaken: an alias or a full id that another window already uses is refused", () => {
  const wins = [{ id: "meter", key: "meter" }, { id: "fight", key: "axidps.fight/fight" }];
  assert.match(ph.nameTaken(wins, { alias: "meter", fullId: "x.y/meter" }), /name meter is taken/);
  // A player plugin `axidps.fight` (alias p1) would share the built-in Fight's saved state.
  assert.match(ph.nameTaken(wins, { alias: "p1", fullId: "axidps.fight/fight" }), /axidps.fight\/fight is taken/);
  assert.strictEqual(ph.nameTaken(wins, { alias: "p2", fullId: "x.y/card" }), "");
});

// A host for enable/disable: pluginHost with a fake env that records saves and host messages.
function fakeHost(list, saved) {
  const sent = [];
  let saves = 0;
  const h = Object.assign(Object.create(ph.host), {list, want: [], entries: [], sources: new Map()});
  // saveNow sends at once, as ui.js's does: the save lands in `sent` ahead of what follows it.
  h.env = {saved: () => saved, save: () => { saves++; }, saveNow: () => { saves++; sent.push(JSON.stringify({save: saved})); },
    toHost: t => sent.push(t), hosted: true,
    renderAll() {}, wins: [], defineWindow: () => ({el: {querySelector: () => null}}), removeWindow() {}};
  return {h, sent, saves: () => saves};
}

test("enable_then_isEnabled", () => {
  const p = plugin("x.y", { network: ["api.example.com"] });
  const saved = { plugins: {}, pos: {}, open: {}, cfg: {} };
  const { h, sent, saves } = fakeHost([p], saved);
  assert.strictEqual(ph.isEnabled(p, saved.plugins), false);
  h.enable("x.y");
  assert.deepStrictEqual(saved.plugins["x.y"], { enabled: true, granted: ["fight", "net:api.example.com"] });
  assert.strictEqual(ph.isEnabled(p, saved.plugins), true);
  assert.ok(saves() >= 1, "saved");
  // Saved at once, before the rescan: the host serves only what the saved enables say.
  assert.strictEqual(sent.length, 2);
  assert.deepStrictEqual(JSON.parse(sent[0]).save.plugins["x.y"], { enabled: true, granted: ["fight", "net:api.example.com"] });
  assert.strictEqual(sent[1], '{"plugins":"scan"}');
  // Hosted, the window waits for the list the rescan sends back.
  assert.deepStrictEqual(h.entries, []);
});

test("disable_keeps_pos", () => {
  const p = plugin("x.y", { windows: [win("a"), win("b")] });
  const saved = { plugins: { "x.y": { enabled: true, granted: ["fight"] } },
    pos: { "x.y/a": [1, 2], "x.y/b": [3, 4] }, open: { "x.y/a": true }, cfg: { "x.y/a": { big: true } } };
  const before = JSON.stringify({ pos: saved.pos, cfg: saved.cfg });
  const { h, sent } = fakeHost([p], saved);
  h.disable("x.y");
  assert.deepStrictEqual(saved.plugins["x.y"], { enabled: false, granted: ["fight"] });
  assert.strictEqual(ph.isEnabled(p, saved.plugins), false);
  assert.strictEqual(JSON.stringify({ pos: saved.pos, cfg: saved.cfg }), before);
  assert.strictEqual(sent.length, 2);
  assert.deepStrictEqual(JSON.parse(sent[0]).save.plugins["x.y"], { enabled: false, granted: ["fight"] });
  assert.strictEqual(sent[1], '{"plugins":"scan"}');
});

test("enable and disable ignore ids that aren't in the list", () => {
  const saved = { plugins: {}, pos: {}, open: {}, cfg: {} };
  const { h, sent } = fakeHost([plugin("x.y")], saved);
  h.enable("nope.z");
  h.disable("__proto__");
  assert.deepStrictEqual(saved.plugins, {});
  assert.deepStrictEqual(sent, []);
});

test("invalid_plugin_card_text", () => {
  const p = plugin("x.y", { name: "Big card", author: "Ann", version: "1.2.3", error: "windows: 5 given, at most 4" });
  const c = ph.cardModel(p, { plugins: {} });
  assert.strictEqual(c.title, "Big card");
  assert.strictEqual(c.author, "Ann");
  assert.strictEqual(c.version, "1.2.3");
  assert.strictEqual(c.reason, "windows: 5 given, at most 4");
  assert.strictEqual(c.action, null, "no Enable button");
  assert.strictEqual(c.reload, false);
});

test("deeper_card", () => {
  const p = plugin("x.y", { permissions: ["fight", "world"], error: "needs verification" });
  const c = ph.cardModel(p, { plugins: { "x.y": { enabled: true, granted: ["fight", "world"] } } });
  assert.strictEqual(c.reason, "Needs verification");
  assert.ok(c.lines.includes("Reads your fight data, 3 seconds late"));
  assert.ok(c.lines.includes("Draws over the game world"));
  assert.strictEqual(c.action, null);
  assert.strictEqual(ph.cardModel(plugin("x.y", { api: 2, error: "needs a newer axidps" }), {}).reason,
    "needs a newer axidps");
});

test("labels", () => {
  assert.strictEqual(ph.cardModel(plugin("axidps.fight", { bundled: true }), {}).label, null);
  assert.strictEqual(ph.cardModel(plugin("x.y"), {}).label, "Unverified");
  assert.strictEqual(ph.cardModel(plugin("x.y", { error: "needs verification" }), {}).label, "Unverified");
});

test("card actions: enable, disable, and the title falls back to the id", () => {
  const b = plugin("axidps.fight", { bundled: true, name: "" });
  assert.strictEqual(ph.cardModel(b, { plugins: {} }).action, "disable", "bundled default on");
  assert.strictEqual(ph.cardModel(b, { plugins: {} }).title, "axidps.fight");
  assert.strictEqual(ph.cardModel(b, { plugins: { "axidps.fight": { enabled: false } } }).action, "enable");
  const p = plugin("x.y");
  assert.strictEqual(ph.cardModel(p, {}).action, "enable");
  assert.strictEqual(ph.cardModel(p, { plugins: { "x.y": { enabled: true, granted: ["fight"] } } }).action, "disable");
  assert.strictEqual(ph.cardModel(p, {}).reason, "");
  assert.deepStrictEqual(ph.cardModel(p, {}).lines, ["Reads your fight data, 3 seconds late"]);
});

test("reload_only_in_dev", () => {
  const on = { "x.y": { enabled: true, granted: ["fight"] } };
  const p = plugin("x.y");
  assert.strictEqual(ph.cardModel(p, { dev: true, plugins: on }).reload, true);
  assert.strictEqual(ph.cardModel(p, { dev: false, plugins: on }).reload, false);
  assert.strictEqual(ph.cardModel(p, { plugins: on }).reload, false);
  assert.strictEqual(ph.cardModel(p, { dev: true, plugins: {} }).reload, false, "not enabled");
  assert.strictEqual(ph.cardModel(plugin("axidps.fight", { bundled: true }), { dev: true, plugins: {} }).reload, false,
    "bundled");
  assert.strictEqual(ph.cardModel(plugin("x.y", { error: "needs verification" }), { dev: true, plugins: on }).reload,
    false);
});

test("errorBadge: errors count, the last 5 kept, a reload resets, warnings don't count", () => {
  const err = msg => ({ type: "log", level: "error", msg });
  let s = ph.errorBadge(undefined, { type: "load" });
  assert.deepStrictEqual(s, { count: 0, last: [] });
  for (let i = 1; i <= 3; i++) s = ph.errorBadge(s, err("e" + i));
  assert.strictEqual(s.count, 3);
  assert.deepStrictEqual(s.last, ["e1", "e2", "e3"]);
  for (let i = 4; i <= 7; i++) s = ph.errorBadge(s, err("e" + i));
  assert.strictEqual(s.count, 7);
  assert.strictEqual(s.last.length, 5);
  assert.deepStrictEqual(s.last, ["e3", "e4", "e5", "e6", "e7"], "the newest");
  const before = JSON.stringify(s);
  const w = ph.errorBadge(s, { type: "log", level: "warn", msg: "w" });
  assert.strictEqual(JSON.stringify(w), before, "warn doesn't count");
  assert.strictEqual(JSON.stringify(s), before, "pure: the old state is untouched");
  assert.deepStrictEqual(ph.errorBadge(s, { type: "load" }), { count: 0, last: [] });
});

test("changed_keeps_state: only that plugin's frames reload, saved pos/open/cfg stay", () => {
  const saved = { plugins: {}, pos: { "x.y/a": [1, 2], "o.p/a": [3, 4] }, open: { "x.y/a": true, "o.p/a": true },
    cfg: { "x.y/a": { n: 1 }, "o.p/a": { n: 2 } } };
  const before = JSON.stringify(saved);
  const { h } = fakeHost([], saved);
  const frame = () => {
    const f = { loads: 0, _src: "" };
    Object.defineProperty(f, "src", { get() { return f._src; }, set(v) { f._src = v; f.loads++; } });
    return f;
  };
  const ent = (pid, wid) => ({ plugin: { id: pid }, win: { id: wid }, fullId: pid + "/" + wid, alias: "p",
    src: `axidps-plugin://${pid}/${wid}.html`, frame: frame(), w: null, hello: true, helloAt: 5, seen: 0,
    stalled: true, status: { text: "x", live: true }, badge: { count: 2, last: ["a", "b"] }, title: wid });
  h.entries = [ent("x.y", "a"), ent("o.p", "a"), ent("x.y", "b")];
  h.changed("x.y");
  assert.deepStrictEqual(h.entries.map(e => e.frame.loads), [1, 0, 1]);
  assert.strictEqual(h.entries[0].frame.src, "axidps-plugin://x.y/a.html");
  assert.strictEqual(h.entries[0].hello, false);
  assert.deepStrictEqual(h.entries[0].badge, { count: 0, last: [] }, "a reload resets the error count");
  assert.deepStrictEqual(h.entries[1].badge, { count: 2, last: ["a", "b"] }, "another plugin keeps its count");
  assert.strictEqual(JSON.stringify(saved), before);
});

test("reload: asks the host to rescan, then reloads that plugin's frames; unknown ids do nothing", () => {
  const { h, sent } = fakeHost([plugin("x.y")], { plugins: {}, pos: {}, open: {}, cfg: {} });
  const calls = [];
  h.changed = id => calls.push(id);
  h.reload("x.y");
  assert.deepStrictEqual(sent, ['{"plugins":"scan"}']);
  assert.deepStrictEqual(calls, ["x.y"]);
  h.reload("nope.z");
  assert.deepStrictEqual(sent, ['{"plugins":"scan"}']);
  assert.deepStrictEqual(calls, ["x.y"]);
});

test("mount: the frame's sandbox is exactly allow-scripts, and nothing else loosens it", () => {
  const attrs = {}, frame = { style: {}, contentWindow: {} };
  frame.setAttribute = (k, v) => { attrs[k] = String(v); };
  const made = [];
  const before = global.document;
  global.document = { createElement: tag => { made.push(tag); return frame; } };
  try {
    const { h } = fakeHost([], { plugins: {}, pos: {}, open: {}, cfg: {} });
    h.env.ui = { editing: false };
    const body = { children: [], appendChild(c) { this.children.push(c); } };
    const ent = { size: [240, 120], src: "axidps-plugin://x.y/a.html" };
    h.mount(ent, { body });
    assert.deepStrictEqual(made, ["iframe"]);
    assert.deepStrictEqual(attrs, { sandbox: "allow-scripts" });
    for (const k of ["sandbox", "allow", "allowFullscreen", "srcdoc", "credentialless"]) {
      assert.ok(!Object.prototype.hasOwnProperty.call(frame, k), k + " set as a property");
    }
    assert.strictEqual(frame.src, "axidps-plugin://x.y/a.html");
    assert.deepStrictEqual(body.children, [frame]);
    assert.strictEqual(h.sources.get(frame.contentWindow), ent);
  } finally {
    global.document = before;
  }
});

// Frame entries that record what is posted to them, on a host whose env has a feed, a look and
// open/closed windows.
function feedHost() {
  const { h } = fakeHost([], { plugins: {}, pos: {}, open: {}, cfg: {} });
  const state = { feed: { n: 1 }, look: { theme: "a" }, closed: new Set() };
  Object.assign(h.env, { ui: { editing: false }, feed: () => state.feed, look: () => state.look,
    isOpen: w => !state.closed.has(w) });
  // Verified unless said otherwise: an unreviewed plugin gets the fight feed late (see below).
  const ent = (id, perms, trust = "verified") => {
    const posted = [];
    const e = { plugin: { id, permissions: perms, trust }, win: { id: "w" }, fullId: id + "/w", w: { id },
      cw: { postMessage: m => posted.push(m) }, hello: true, helloAt: 0, seen: 0, stalled: false,
      status: { text: "", live: false }, badge: { count: 0, last: [] }, gate: ph.logGate(), posted };
    h.entries.push(e);
    return e;
  };
  return { h, state, ent };
}
const kinds = e => e.posted.map(m => m.type);

test("fight and look go to answering, open frames only", () => {
  const { h, ent } = feedHost();
  const live = ent("a.live", ["fight-live"]), plain = ent("b.plain", []), early = ent("c.early", ["fight-live"]);
  early.hello = false;
  h.fight({ n: 2 });
  h.look({ theme: "b" });
  assert.deepStrictEqual(kinds(live), ["fight", "look"]);
  assert.deepStrictEqual(live.posted[0].feed, { n: 2 });
  assert.deepStrictEqual(kinds(plain), ["look"], "no fight permission, no feed");
  assert.deepStrictEqual(kinds(early), [], "before hello, nothing (hello gets the current state)");
});

test("fight feed: plain fight plugins get it 3 s late, fight-live and built-in ones live", () => {
  const { h, ent } = feedHost();
  const realNow = Date.now;
  let t = 1000000;
  Date.now = () => t;
  try {
    const live = ent("a.live", ["fight-live"]), both = ent("d.both", ["fight", "fight-live"]);
    const built = ent("b.built", ["fight"], null);
    built.plugin.bundled = true;
    const late = ent("c.late", ["fight"]), unv = ent("e.unv", ["fight"], "unverified");
    h.fight({ n: 1 });
    for (const e of [live, both, built]) assert.deepStrictEqual(e.posted.map(m => m.feed), [{ n: 1 }], e.plugin.id + " live");
    assert.deepStrictEqual(kinds(late), [], "verified, but only fight: nothing yet");
    assert.deepStrictEqual(kinds(unv), []);
    t += 1500; h.fight({ n: 2 });
    assert.deepStrictEqual(kinds(late), [], "1.5 s: still nothing");
    t += 1500; h.fight({ n: 3 });
    assert.deepStrictEqual(late.posted.map(m => m.feed), [{ n: 1 }], "3 s later: the feed from 3 s ago");
    assert.deepStrictEqual(unv.posted.map(m => m.feed), [{ n: 1 }]);
    t += 1600; h.flushLag(t);
    assert.deepStrictEqual(late.posted.map(m => m.feed), [{ n: 1 }, { n: 2 }],
      "with no new feed (the fight ended), the held ones still arrive");
    // A late plugin's (re)load gets the late feed, not the live one.
    late.posted.length = 0;
    h.env.feed = () => ({ n: 9 });
    h.handle(late, { axidps: 1, type: "hello" });
    assert.deepStrictEqual(late.posted.filter(m => m.type === "fight").map(m => m.feed), [{ n: 2 }]);
  } finally {
    Date.now = realNow;
    if (h.lagTimer) clearTimeout(h.lagTimer);
  }
});

test("fight feed: nothing is held when every fight plugin is live", () => {
  const { h, ent } = feedHost();
  ent("a.ok", ["fight-live"]);
  ent("b.other", ["squad"], "unverified");
  h.fight({ n: 1 });
  assert.strictEqual((h.lagQ || []).length, 0);
});

test("fight-live: a deeper permission, and the card says it once", () => {
  assert.deepStrictEqual(ph.permissionLines({ permissions: ["fight", "fight-live"] }), ["Reads your fight data as it happens"]);
  assert.deepStrictEqual(ph.permissionLines({ permissions: ["fight"] }), ["Reads your fight data, 3 seconds late"]);
});

test("a stalled frame gets nothing until it answers, then only the latest feed and look", () => {
  const { h, state, ent } = feedHost();
  const hung = ent("a.hung", ["fight-live"]);
  hung.stalled = true;
  for (let i = 0; i < 50; i++) { state.feed = { n: i }; h.fight(state.feed); h.look({ theme: "t" + i }); }
  assert.deepStrictEqual(kinds(hung), [], "nothing piles up in a hung frame");
  state.look = { theme: "latest" };
  state.feed = { n: 99 };
  h.handle(hung, { axidps: 1, type: "pong", n: 1 });
  assert.strictEqual(hung.stalled, false);
  assert.deepStrictEqual(kinds(hung), ["look", "fight"]);
  assert.deepStrictEqual(hung.posted[0], { axidps: 1, type: "look", theme: "latest" });
  assert.deepStrictEqual(hung.posted[1].feed, { n: 99 });
  h.handle(hung, { axidps: 1, type: "pong", n: 2 });
  assert.strictEqual(hung.posted.length, 2, "caught up once");
  h.fight({ n: 100 });
  assert.deepStrictEqual(kinds(hung), ["look", "fight", "fight"], "fed as usual again");
});

test("a closed window's frame catches up when it opens", () => {
  const { h, state, ent } = feedHost();
  const e = ent("a.closed", ["fight-live"]);
  state.closed.add(e.w);
  h.fight({ n: 5 });
  h.look({ theme: "x" });
  h.sync();
  assert.deepStrictEqual(kinds(e), []);
  state.closed.delete(e.w);
  state.feed = { n: 6 };
  h.sync();
  assert.deepStrictEqual(kinds(e), ["look", "fight"]);
  assert.deepStrictEqual(e.posted[1].feed, { n: 6 });
  h.sync();
  assert.strictEqual(e.posted.length, 2);
});

test("a frame that stalls while closed and never changed gets nothing extra", () => {
  const { h, ent } = feedHost();
  const e = ent("a.quiet", ["fight-live"]);
  e.stalled = true;
  h.handle(e, { axidps: 1, type: "pong", n: 1 });
  assert.deepStrictEqual(kinds(e), [], "nothing missed, nothing resent");
});

test("players_go_to_enemies_plugins", () => {
  const { h, state, ent } = feedHost();
  state.feed = { n: 1, around: { players: [1] } };
  const en = ent("a.enemies", ["enemies"]);
  h.fight(state.feed);
  assert.deepStrictEqual(kinds(en), ["players"]);
  assert.deepStrictEqual(en.posted[0].players.players, [1]);
});

test("fight_only_never_sees_around", () => {
  const { h, state, ent } = feedHost();
  state.feed = { n: 1, around: { players: [1] } };
  const e = ent("a.fightonly", ["fight-live"]);
  h.fight(state.feed);
  h.handle(e, { axidps: 1, type: "hello" });
  e.stalled = true;
  h.fight(state.feed);
  h.handle(e, { axidps: 1, type: "pong", n: 1 });
  assert.ok(kinds(e).filter(k => k === "fight").length >= 3, "fight posted by fight, hello and catch-up");
  assert.ok(!kinds(e).includes("players"));
  for (const m of e.posted) if (m.type === "fight") {
    assert.ok(!("around" in m.feed), "no around key");
    assert.strictEqual(m.feed.n, 1);
  }
  assert.ok("around" in state.feed, "the page's own feed is untouched");
});

test("hidden_frame_catches_up_on_players", () => {
  const { h, state, ent } = feedHost();
  state.feed = { n: 1, around: { players: [1] } };
  const e = ent("a.hidden", ["enemies"]);
  state.closed.add(e.w);
  h.fight(state.feed);
  h.sync();
  assert.deepStrictEqual(kinds(e), []);
  state.feed = { n: 2, around: { players: [2] } };
  state.closed.delete(e.w);
  h.sync();
  assert.deepStrictEqual(kinds(e), ["players"]);
  assert.deepStrictEqual(e.posted[0].players, { players: [2] });
  h.sync();
  assert.strictEqual(e.posted.length, 1);
});

test("squad goes to squad plugins only, and never in the fight feed", () => {
  const { h, state, ent } = feedHost();
  state.feed = { n: 1, around: { players: [1] }, squad: { members: [{ account: ":A.1" }] } };
  const sq = ent("a.squad", ["squad"]);
  const f = ent("a.fight", ["fight-live"]);
  const en = ent("a.enemies", ["enemies"]);
  h.fight(state.feed);
  assert.deepStrictEqual(kinds(sq), ["squad"]);
  assert.deepStrictEqual(sq.posted[0].squad, { members: [{ account: ":A.1" }] });
  assert.deepStrictEqual(kinds(f), ["fight"]);
  assert.ok(!("squad" in f.posted[0].feed) && !("around" in f.posted[0].feed));
  assert.deepStrictEqual(kinds(en), ["players"]);
  assert.ok("squad" in state.feed, "the page's own feed is untouched");
});

test("a hidden squad frame catches up on the latest squad", () => {
  const { h, state, ent } = feedHost();
  state.feed = { n: 1, squad: { members: [] } };
  const e = ent("a.hidden", ["squad"]);
  state.closed.add(e.w);
  h.fight(state.feed);
  h.sync();
  assert.deepStrictEqual(kinds(e), []);
  state.feed = { n: 2, squad: { members: [{ account: ":B.2" }] } };
  state.closed.delete(e.w);
  h.sync();
  assert.deepStrictEqual(kinds(e), ["squad"]);
  assert.deepStrictEqual(e.posted[0].squad, { members: [{ account: ":B.2" }] });
});

test("combat events go to combat frames once each, by seq, open or not", () => {
  const { h, state, ent } = feedHost();
  const c = ent("a.combat", ["combat"]), f = ent("a.fight", ["fight-live"]);
  h.handle(c, { axidps: 1, type: "listen", event: "combat" });
  state.closed.add(c.w);
  const ev = seq => ({ seq, t: seq, type: "strike", src: 1, dst: 2 });
  h.combat({ run: 7, first: 1, last: 2, events: [ev(1), ev(2)], agents: { 1: { kind: "squad" } }, skills: {} });
  assert.deepStrictEqual(kinds(c), ["combat"]);
  assert.deepStrictEqual(c.posted[0].batch.events.map(e => e.seq), [1, 2]);
  assert.deepStrictEqual(c.posted[0].batch.agents, { 1: { kind: "squad" } });
  assert.strictEqual(c.posted[0].batch.missed, 0);
  assert.deepStrictEqual(kinds(f), [], "no combat permission, no events");
  // The next write repeats 2: only 3 and 4 are new.
  h.combat({ run: 7, first: 2, last: 4, events: [ev(2), ev(3), ev(4)] });
  assert.deepStrictEqual(c.posted[1].batch.events.map(e => e.seq), [3, 4]);
  // Nothing new: nothing posted.
  h.combat({ run: 7, first: 3, last: 4, events: [ev(3), ev(4)] });
  assert.strictEqual(c.posted.length, 2);
  // A gap: 5 and 6 left core's window unseen.
  h.combat({ run: 7, first: 7, last: 7, events: [ev(7)] });
  assert.strictEqual(c.posted[2].batch.missed, 2);
  // A new core starts over at 1.
  h.combat({ run: 8, first: 1, last: 1, events: [ev(1)] });
  assert.deepStrictEqual(c.posted[3].batch.events.map(e => e.seq), [1]);
  assert.strictEqual(c.posted[3].batch.missed, 0);
  h.combat(null);
  assert.strictEqual(c.posted.length, 4);
});

test("combat batches go only to windows with an on(\"combat\") handler", () => {
  assert.ok(ph.accept({ axidps: 1, type: "listen", event: "combat" }));
  assert.ok(!ph.accept({ axidps: 1, type: "listen", event: "fight" }));
  const { h, ent } = feedHost();
  const card = ent("a.dr", ["combat"]), last = ent("a.dr", ["combat"]);
  h.handle(card, { axidps: 1, type: "listen", event: "combat" });
  const ev = seq => ({ seq, t: seq, type: "strike", src: 1, dst: 2 });
  h.combat({ run: 1, first: 1, last: 1, events: [ev(1)] });
  assert.deepStrictEqual(kinds(card), ["combat"]);
  assert.deepStrictEqual(kinds(last), [], "a window that never listens gets no batches");
  // A reload starts over: the new document adds its handler again.
  h.handle(card, { axidps: 1, type: "hello" });
  card.posted.length = 0;
  h.combat({ run: 1, first: 2, last: 2, events: [ev(2)] });
  assert.deepStrictEqual(kinds(card), []);
  h.handle(card, { axidps: 1, type: "listen", event: "combat" });
  h.combat({ run: 1, first: 3, last: 3, events: [ev(3)] });
  assert.deepStrictEqual(kinds(card), ["combat"]);
});

test("combat_feed is on in ui.json while a combat plugin runs", () => {
  const { h, ent } = feedHost();
  let saves = 0;
  h.env.save = () => { saves++; };
  const e = ent("a.combat", ["combat"]);
  h.syncCombatFlag();
  assert.strictEqual(h.env.saved().combat_feed, true);
  assert.strictEqual(saves, 1);
  h.syncCombatFlag();
  assert.strictEqual(saves, 1, "unchanged, not saved again");
  h.entries.splice(h.entries.indexOf(e), 1);
  h.syncCombatFlag();
  assert.strictEqual(h.env.saved().combat_feed, false);
});

test("logs go to logs plugins without their paths, when the list changes", () => {
  const { h, state, ent } = feedHost();
  const log = { name: "a.zevtc", path: "/home/x/a.zevtc", size: 5, end: 9, duration_ms: 1, map: 38 };
  state.feed = { n: 1, logs: [log], log_dir: "/home/x/logs" };
  const l = ent("a.logs", ["logs"]), f = ent("a.fight", ["fight-live"]);
  state.closed.add(l.w);
  h.fight(state.feed);
  assert.deepStrictEqual(kinds(l), ["logs"], "closed windows hear of new logs too");
  assert.deepStrictEqual(l.posted[0].logs, [{ name: "a.zevtc", size: 5, end: 9, duration_ms: 1, map: 38 }]);
  assert.ok(!("logs" in f.posted[0].feed), "never in the fight feed");
  assert.ok(!("log_dir" in f.posted[0].feed), "nor the log folder's path");
  h.fight({ n: 2, logs: [log] });
  assert.deepStrictEqual(kinds(l), ["logs"], "unchanged list, not sent again");
  h.fight({ n: 3, logs: [Object.assign({}, log, { name: "b.zevtc" }), log] });
  assert.deepStrictEqual(l.posted[1].logs.map(x => x.name), ["b.zevtc", "a.zevtc"]);
});

test("position: the pose to position frames, squad mates only with squad too", () => {
  const { h, state, ent } = feedHost();
  const me = ent("a.me", ["position"]), both = ent("a.both", ["position", "squad"]), sq = ent("a.sq", ["squad"]);
  state.feed = { n: 1, positions: { squad: [{ account: ":A.1", pos: [1, 2, 3] }], markers: [] } };
  h.fight(state.feed);
  const pose = { map: 38, avatar: { pos: [0, 0, 0], front: [0, 0, 1] }, camera: { pos: [0, 1, -2], front: [0, 0, 1], fov: 1.2 }, map_open: false };
  h.pose(pose);
  const last = e => e.posted.filter(m => m.type === "position").pop();
  assert.deepStrictEqual(last(me).position, pose, "no squad positions without squad");
  assert.deepStrictEqual(last(both).position.squad, [{ account: ":A.1", pos: [1, 2, 3] }]);
  assert.ok(!kinds(sq).includes("position"), "squad alone: no positions");
  for (const e of [me, both, sq]) for (const m of e.posted) if (m.type === "fight") assert.ok(!("positions" in m.feed));
  // Squad positions move: position frames hear it with the last pose.
  h.fight({ n: 2, positions: { squad: [{ account: ":A.1", pos: [4, 5, 6] }], markers: [] } });
  assert.deepStrictEqual(last(both).position.squad[0].pos, [4, 5, 6]);
  // A closed frame catches up on the latest.
  state.closed.add(me.w);
  h.pose(Object.assign({}, pose, { map: 50 }));
  const n = me.posted.length;
  state.closed.delete(me.w);
  h.sync();
  assert.strictEqual(me.posted.length, n + 1);
  assert.strictEqual(last(me).position.map, 50);
});

test("game: the game state to game frames only, once per change, and on hello", () => {
  const { h, state, ent } = feedHost();
  const g = ent("a.g", ["game"]), other = ent("a.o", ["fight-live"]);
  const st = { map: 1099, type: 11, mode: "wvw", in_world: true, map_open: false, typing: false, combat: true, mount: 0 };
  h.game(st);
  h.game(Object.assign({}, st));
  const games = e => e.posted.filter(m => m.type === "game");
  assert.strictEqual(games(g).length, 1, "an unchanged state is not sent again");
  assert.deepStrictEqual(games(g)[0].game, st);
  assert.ok(!kinds(other).includes("game"), "no game without the permission");
  h.game(null);
  h.game([1]);
  assert.strictEqual(games(g).length, 1, "junk is ignored");
  // A closed frame catches up on the latest.
  state.closed.add(g.w);
  h.game(Object.assign({}, st, { combat: false }));
  h.game(Object.assign({}, st, { combat: false, map_open: true }));
  state.closed.delete(g.w);
  h.sync();
  assert.strictEqual(games(g).length, 2);
  assert.strictEqual(games(g)[1].game.map_open, true);
});

test("wvw: objective owners to wvw frames only, once per change, never in the fight feed", () => {
  const { h, state, ent } = feedHost();
  const w = ent("a.w", ["wvw"]), f = ent("a.f", ["fight-live"]);
  const wvw = { map: 38, objectives: [{ id: "38-6", owner: "red", team: 708, progress: 3, flipped_at: 1700000000000 }] };
  state.feed = { n: 1, wvw };
  h.fight(state.feed);
  h.fight({ n: 2, wvw });
  const sent = e => e.posted.filter(m => m.type === "wvw");
  assert.strictEqual(sent(w).length, 1, "unchanged, not sent again");
  assert.deepStrictEqual(sent(w)[0].wvw, wvw);
  assert.ok(!kinds(f).includes("wvw"), "no wvw without the permission");
  for (const m of f.posted) if (m.type === "fight") assert.ok(!("wvw" in m.feed), "never in the fight feed");
  assert.ok(!kinds(w).includes("fight"));
  // A closed frame catches up on the latest.
  state.closed.add(w.w);
  state.feed = { n: 3, wvw: { map: 95, objectives: [] } };
  h.fight(state.feed);
  state.closed.delete(w.w);
  h.sync();
  assert.strictEqual(sent(w).length, 2);
  assert.strictEqual(sent(w)[1].wvw.map, 95);
  // Off WvW: null.
  h.fight({ n: 4, wvw: null });
  assert.strictEqual(sent(w)[2].wvw, null);
});

test("wvw: other teams' slotted upgrades only with enemies", () => {
  const { h, state, ent } = feedHost();
  const w = ent("a.w", ["wvw"]), e = ent("a.e", ["wvw", "enemies"]);
  const mine = { id: "38-11", owner: "green", team: 2780, tactics: [{ slot: 0, kind: "tactic", upgrade: 178, ready_at: null }] };
  const theirs = { id: "38-12", owner: "red", team: 708, tactics: [{ slot: 15, kind: "improvement", upgrade: 389 }] };
  const wvw = { map: 38, you: { team: 2780 }, objectives: [mine, theirs] };
  state.feed = { n: 1, wvw };
  h.fight(state.feed);
  const got = x => x.posted.filter(m => m.type === "wvw")[0].wvw;
  assert.deepStrictEqual(got(e), wvw);
  assert.deepStrictEqual(got(w).objectives[0], mine);
  assert.ok(!("tactics" in got(w).objectives[1]), "red's upgrades need enemies");
  assert.strictEqual(got(w).objectives[1].owner, "red");
  assert.ok("tactics" in wvw.objectives[1], "the feed itself is untouched");
});

test("wvw is a basic permission", () => {
  assert.deepStrictEqual(ph.permissionLines(plugin("x.y", { permissions: ["wvw"] })),
    ["Knows who owns each WvW objective on your map and when it flipped, your team's tactics and your supply"]);
});

test("game is a basic permission", () => {
  assert.deepStrictEqual(ph.permissionLines(plugin("x.y", { permissions: ["game"] })), ["Knows your map, game mode, character name and instance"]);
});

test("position_feed is on while a plugin with position and squad runs", () => {
  const { h, ent } = feedHost();
  h.env.save = () => {};
  ent("a.me", ["position"]);
  h.syncCombatFlag();
  assert.strictEqual(!!h.env.saved().position_feed, false);
  ent("a.both", ["position", "squad"]);
  h.syncCombatFlag();
  assert.strictEqual(h.env.saved().position_feed, true);
});

test("usesOf adds a line for squad with position", () => {
  const s = storePayload([listing("s.map", { permissions: ["squad", "position"] })]);
  assert.deepStrictEqual(ph.storeModel(s, "").cards[0].uses.map(u => u.text),
    ["Reads your squad and party.", "Reads your position and camera.", "Sees where your squad mates are."]);
});

test("usesOf: files says it keeps files on the PC, marked deep", () => {
  const s = storePayload([listing("s.files", { permissions: ["files"] })]);
  assert.deepStrictEqual(ph.storeModel(s, "").cards[0].uses,
    [{ text: "Downloads and keeps files on your PC (up to 1 GB).", deep: true, perm: "files" }]);
});

test("build: only to build frames, on change only, null without a character", () => {
  const { h, ent } = feedHost();
  const b = ent("a.build", ["build"]), other = ent("a.pos", ["position", "fight-live"]);
  const gear = { profession: "Guardian", specializations: [], skills: { heal: 9083 }, weaponSet: "A",
    underwater: false, equipment: [{ slot: "Helm", id: 48079, stats: 1130, upgrades: [], infusions: [] }] };
  h.build(gear);
  const builds = e => e.posted.filter(m => m.type === "build");
  assert.deepStrictEqual(builds(b).map(m => m.build), [gear]);
  assert.ok(!kinds(other).includes("build"), "no build permission, no build");
  // The same build again (a new object): nothing new.
  h.build(JSON.parse(JSON.stringify(gear)));
  assert.strictEqual(builds(b).length, 1);
  // A loading screen: null, once; junk counts as null too.
  h.build(null);
  h.build("junk");
  h.build([1]);
  assert.deepStrictEqual(builds(b).map(m => m.build), [gear, null]);
  // A weapon swap.
  h.build(Object.assign({}, gear, { weaponSet: "B" }));
  assert.strictEqual(builds(b).pop().build.weaponSet, "B");
});

test("build: a frame that loads gets the current build, or null before any", () => {
  const { h, ent } = feedHost();
  const first = ent("a.first", ["build"]);
  first.hello = false;
  h.handle(first, { axidps: 1, type: "hello" });
  assert.deepStrictEqual(first.posted.filter(m => m.type === "build").map(m => m.build), [null]);
  h.build({ profession: "Mesmer", equipment: [] });
  const late = ent("a.late", ["build"]);
  late.hello = false;
  h.build({ profession: "Mesmer", equipment: [] });
  assert.strictEqual(late.posted.length, 0, "before hello, nothing");
  h.handle(late, { axidps: 1, type: "hello" });
  assert.deepStrictEqual(late.posted.filter(m => m.type === "build").map(m => m.build), [{ profession: "Mesmer", equipment: [] }]);
  const plain = ent("a.plain", ["fight-live"]);
  plain.hello = false;
  h.handle(plain, { axidps: 1, type: "hello" });
  assert.ok(!kinds(plain).includes("build"));
});

test("build: a closed frame catches up on the latest build when it opens", () => {
  const { h, state, ent } = feedHost();
  const b = ent("a.build", ["build"]);
  state.closed.add(b.w);
  h.build({ profession: "Thief" });
  h.build({ profession: "Ranger" });
  assert.strictEqual(b.posted.length, 0);
  state.closed.delete(b.w);
  h.sync();
  assert.deepStrictEqual(b.posted.filter(m => m.type === "build").map(m => m.build), [{ profession: "Ranger" }]);
  h.sync();
  assert.strictEqual(b.posted.length, 1, "caught up once");
});

test("build is a deeper permission with its own card line", () => {
  assert.deepStrictEqual(ph.permissionLines(plugin("x.y", { permissions: ["fight", "build"] })),
    ["Reads your fight data, 3 seconds late", "Sees your gear and build"]);
  const s = storePayload([listing("s.gear", { permissions: ["build"] })]);
  assert.deepStrictEqual(ph.storeModel(s, "").cards[0].uses, [{ text: "Sees your gear and build.", deep: true, perm: "build" }]);
});

test("worldMarker checks and clamps a plugin's marker", () => {
  const m = ph.worldMarker({ at: [1, 2, 3], shape: "ring", color: "#FF0000", size: 500, label: "x".repeat(40), maxDistance: -5 });
  assert.deepStrictEqual(m.at, [1, 2, 3]);
  assert.deepStrictEqual(m.offset, [0, 0, 0], "a point is the point");
  assert.strictEqual(m.color, "#ff0000");
  assert.strictEqual(m.size, 64);
  assert.strictEqual(m.label.length, 24);
  assert.strictEqual(m.maxDistance, 0);
  assert.deepStrictEqual(ph.worldMarker({ at: "self" }).offset, [0, 2.4, 0], "above the head");
  assert.deepStrictEqual(ph.worldMarker({ at: { account: ":A.1" } }).at, { account: ":A.1" });
  assert.strictEqual(ph.worldMarker({ at: "self", shape: "skull" }).shape, "circle");
  assert.strictEqual(ph.worldMarker({ at: "self", color: "red;background:url(x)" }).color, "#ffffff");
  for (const bad of [null, [], {}, { at: [1, 2] }, { at: [1, 2, NaN] }, { at: "enemy" }, { at: { account: "" } }])
    assert.strictEqual(ph.worldMarker(bad), null, JSON.stringify(bad));
});

test("worldPlan resolves anchors, squad mates only with squad, and shares looks", () => {
  const mk = x => ph.worldMarker(x);
  const plan = ph.worldPlan({
    "a.map": [mk({ at: "self", color: "#00ff00" }), mk({ at: { account: ":Jo.1" }, color: "#00ff00" }),
      mk({ at: "commander", shape: "diamond" }), mk({ at: { account: ":Far.2" } })],
    "b.nosquad": [mk({ at: { account: ":Jo.1" } }), mk({ at: [5, 6, 7] })],
  }, { squadOk: id => id === "a.map", squad: [{ account: ":Jo.1", pos: [1, 2, 3] }, { account: ":Cmd.3", pos: [9, 9, 9] }],
    commander: ":Cmd.3" });
  assert.deepStrictEqual(plan.marks.map(m => [m.anchor, m.pos]),
    [["avatar", null], ["point", [1, 2, 3]], ["point", [9, 9, 9]], ["point", [5, 6, 7]]],
    "the far squad mate and the plugin without squad are left out");
  assert.strictEqual(plan.marks[0].look, plan.marks[1].look, "same look, one sprite");
  assert.strictEqual(plan.looks.length, 3);
});

test("world markers go to the host resolved, with the sheet's rects, and go when the plugin does", () => {
  const { h, sent } = fakeHost([], { plugins: {}, pos: {}, open: {}, cfg: {} });
  const looks = [];
  h.env.worldSheet = ls => { looks.push(ls); return ls.map((_, i) => [i * 30, 0, 26, 26]); };
  const ent = { plugin: { id: "a.map", permissions: ["world"] }, win: { id: "w" }, cw: { postMessage() {} }, hello: true,
    seen: 0, helloAt: 0, stalled: false, status: { text: "", live: false }, badge: { count: 0, last: [] }, gate: ph.logGate() };
  h.entries.push(ent);
  h.handle(ent, { axidps: 1, type: "world", markers: [{ at: "self" }, { at: [1, 2, 3], shape: "square" }] });
  const last = () => JSON.parse(sent.filter(x => x.startsWith('{"world"')).pop()).world;
  assert.deepStrictEqual(last(), [
    { anchor: "avatar", offset: [0, 2.4, 0], sprite: [0, 0, 26, 26], max_dist: 0, fade_near: 0 },
    { anchor: "point", offset: [0, 0, 0], sprite: [30, 0, 26, 26], max_dist: 0, fade_near: 0, pos: [1, 2, 3] },
  ]);
  // Without the permission: ignored, and said so.
  const other = Object.assign({}, ent, { plugin: { id: "b.no", permissions: [] } });
  const n = sent.length;
  h.handle(other, { axidps: 1, type: "world", markers: [{ at: "self" }] });
  assert.ok(sent.slice(n).some(x => x.includes("without the world permission")));
  h.drop(ent);
  assert.deepStrictEqual(last(), []);
  assert.strictEqual(ph.accept({ axidps: 1, type: "world", markers: Array(65).fill({}) }), false);
  assert.strictEqual(ph.accept({ axidps: 1, type: "world", markers: [] }), true);
});

test("accept: textures rules are a bounded list", () => {
  assert.strictEqual(ph.accept({ axidps: 1, type: "textures", rules: [] }), true);
  assert.strictEqual(ph.accept({ axidps: 1, type: "textures", rules: [{ target: "mentor" }] }), true);
  assert.strictEqual(ph.accept({ axidps: 1, type: "textures", rules: {} }), false);
  assert.strictEqual(ph.accept({ axidps: 1, type: "textures", rules: Array(65).fill({}) }), false);
  assert.strictEqual(ph.accept({ axidps: 1, type: "textures", rules: [{ s: "x".repeat(17000) }] }), false);
});

test("mergeTextures: plugins in id order, junk dropped", () => {
  const merged = ph.mergeTextures({ "z.b": [{ target: "mentor", color: "#fff" }],
    "a.a": [{ target: "mentor", color: "#000" }, 5, null, { color: "#123" }] });
  assert.deepStrictEqual(merged, [{ target: "mentor", color: "#000" }, { target: "mentor", color: "#fff" }]);
});

test("textures: only plugins with the permission reach the host, and their rules go with them", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(t);
  const styler = ent("a.tags", ["textures"]), other = ent("b.meter", ["fight-live"]);
  h.handle(other, { axidps: 1, type: "textures", rules: [{ target: "target" }] });
  assert.strictEqual(sent.length, 1);
  assert.match(sent[0], /without the textures permission/);
  h.handle(styler, { axidps: 1, type: "textures", rules: [{ target: "commander.red", color: "#0072b2" }] });
  assert.deepStrictEqual(JSON.parse(sent[1]), { textures: [{ target: "commander.red", color: "#0072b2" }] });
  // The same rules again: nothing new sent.
  h.handle(styler, { axidps: 1, type: "textures", rules: [{ target: "commander.red", color: "#0072b2" }] });
  assert.strictEqual(sent.length, 2);
  // The plugin goes away: its rules are cleared on the host.
  h.drop(styler);
  assert.deepStrictEqual(JSON.parse(sent[2]), { textures: [] });
});

// ---- the Store tab ----

const listing = (id, extra) => Object.assign({ id, name: id, author: "someone", description: "", icon: "", repo: "",
  version: "1.0.0", trust: "unverified", awaiting: false, permissions: ["fight"], network: [], installed: null,
  handInstalled: false, update: null, busy: false }, extra);
const storePayload = (plugins, extra) => Object.assign({ state: "ok", fetched: 1, plugins }, extra);

test("storeModel carries the testers' marks", () => {
  const s = storePayload([listing("a.one", { hidden: true, preview: true }), listing("b.two", { hidden: "yes" })], { tester: true });
  const m = ph.storeModel(s, "");
  assert.strictEqual(m.tester, true);
  assert.deepStrictEqual(m.cards.map(c => [c.hidden, c.preview]), [[true, true], [false, false]]);
  assert.strictEqual(ph.storeModel(storePayload([]), "").tester, false);
});

test("storeModel filters by name, author and description, ignoring case", () => {
  const s = storePayload([
    listing("a.one", { name: "Boon Board", author: "Kat", description: "Shows boons" }),
    listing("b.two", { name: "Squad Map", author: "Rin", description: "Where everyone is" }),
  ]);
  const ids = q => ph.storeModel(s, q).cards.map(c => c.id);
  assert.deepStrictEqual(ids(""), ["a.one", "b.two"]);
  assert.deepStrictEqual(ids("boon"), ["a.one"]);
  assert.deepStrictEqual(ids("RIN"), ["b.two"]);
  assert.deepStrictEqual(ids("everyone"), ["b.two"]);
  assert.deepStrictEqual(ids("  map "), ["b.two"]);
  assert.deepStrictEqual(ids("nothing like it"), []);
  assert.match(ph.storeModel(s, "nothing like it").message, /No plugins match/);
  assert.strictEqual(ph.storeModel(s, "").message, "");
});

test("storeModel: offline with no cached list says so; with one, the list stays", () => {
  const offline = ph.storeModel(storePayload([], { state: "offline", fetched: null }), "");
  assert.strictEqual(offline.state, "offline");
  assert.strictEqual(offline.message, "Can't reach the Marketplace. Installed plugins still work.");
  assert.deepStrictEqual(offline.cards, []);
  assert.strictEqual(ph.storeModel(null, "").message, "Can't reach the Marketplace. Installed plugins still work.");
  const cached = ph.storeModel(storePayload([listing("a.one")], { state: "offline" }), "");
  assert.strictEqual(cached.cards.length, 1);
  assert.match(cached.message, /last/);
  assert.match(ph.storeModel(storePayload([], { state: "loading", fetched: null }), "").message, /Loading/);
});

test("storeModel rows: trust, uses sentence, action and note", () => {
  const s = storePayload([
    listing("v.ok", { name: "OK", trust: "verified", network: ["api.example.com"] }),
    listing("u.new", { awaiting: true }),
    listing("i.have", { installed: "1.0.0" }),
    listing("i.old", { installed: "1.0.0", update: "1.1.0", version: "1.1.0" }),
    listing("h.mine", { name: "Raid Timer", handInstalled: true }),
    listing("e.bad", { error: "download failed: offline" }),
    listing("b.busy", { busy: true }),
  ]);
  const c = Object.fromEntries(ph.storeModel(s, "").cards.map(x => [x.id, x]));
  assert.strictEqual(c["v.ok"].trust, "verified");
  assert.deepStrictEqual(c["v.ok"].uses, [{ text: "Reads your fight data, 3 seconds late.", deep: false, perm: "fight" },
    { text: "Talks to api.example.com.", deep: false, perm: "net" }]);
  assert.strictEqual(c["v.ok"].action, "install");
  assert.strictEqual(c["v.ok"].note, "");
  assert.strictEqual(c["u.new"].trust, "unverified");
  assert.deepStrictEqual(c["u.new"].uses.map(u => u.text), ["Reads your fight data, 3 seconds late.", "A newer version is waiting for review."]);
  assert.strictEqual(c["u.new"].note, "");
  assert.strictEqual(c["i.have"].action, "installed");
  assert.strictEqual(c["i.old"].action, "update");
  assert.strictEqual(c["i.old"].version, "1.1.0");
  assert.strictEqual(c["i.old"].isUpdate, true);
  assert.strictEqual(c["i.old"].uses.at(-1).text, "You have 1.0.0.");
  assert.strictEqual(c["i.have"].isUpdate, false);
  assert.strictEqual(c["h.mine"].action, "replace");
  assert.strictEqual(c["h.mine"].note, "You added a Raid Timer yourself. Replacing it gets you updates; your copy is kept.");
  assert.strictEqual(c["h.mine"].bad, false);
  assert.strictEqual(c["e.bad"].note, "download failed: offline");
  assert.strictEqual(c["e.bad"].bad, true);
  assert.strictEqual(c["b.busy"].busy, true);
  // An installed plugin the store pulled shows why, from the plugin list.
  const r = ph.storeModel(storePayload([listing("r.gone", { installed: "1.0.0", trust: "verified" })]), "",
    [plugin("r.gone", { trust: "revoked", reason: "malware", error: "Revoked: malware" })]);
  assert.strictEqual(r.cards[0].trust, "revoked");
  assert.strictEqual(r.cards[0].action, "revoked", "installed but turned off: no Installed, no Update");
  assert.strictEqual(r.cards[0].note, "Revoked: malware");
  assert.strictEqual(r.cards[0].bad, true);
  // Needs a newer axidps: nothing to press.
  const n = ph.storeModel(storePayload([listing("n.new", { error: "needs a newer axidps" })]), "");
  assert.strictEqual(n.cards[0].action, null);
  const o = ph.storeModel(storePayload([listing("o.old", { error: "made for an older axidps" })]), "");
  assert.strictEqual(o.cards[0].action, null);
});

test("storeModel uses sentence: deeper permissions are marked, network hosts named", () => {
  const s = storePayload([listing("d.eep", { permissions: ["fight", "textures", "squad"], network: ["a.example.com", "b.example.com"] })]);
  assert.deepStrictEqual(ph.storeModel(s, "").cards[0].uses, [
    { text: "Reads your fight data, 3 seconds late.", deep: false, perm: "fight" },
    { text: "Changes how the game's icons look (commander tags, markers, targets).", deep: true, perm: "textures" },
    { text: "Reads your squad and party.", deep: false, perm: "squad" },
    { text: "Talks to a.example.com and b.example.com.", deep: false, perm: "net" },
  ]);
  const none = storePayload([listing("n.one", { permissions: [], network: ["x.com", "y.com", "z.com"] })]);
  assert.deepStrictEqual(ph.storeModel(none, "").cards[0].uses, [{ text: "Talks to x.com, y.com and z.com.", deep: false, perm: "net" }]);
});

test("storeModel filters: All, Installed and Updates, with counts", () => {
  const s = storePayload([
    listing("a.new"), listing("h.mine", { handInstalled: true }),
    listing("i.have", { name: "Have", installed: "1.0.0" }),
    listing("i.old", { name: "Old", installed: "1.0.0", update: "1.1.0" }),
  ]);
  const ids = (f, q = "") => ph.storeModel(s, q, [], f).cards.map(c => c.id);
  assert.deepStrictEqual(ph.storeModel(s, "").counts, { all: 4, installed: 2, updates: 1, sections: { plugins: 4, cursors: 0, themes: 0 } });
  assert.strictEqual(ph.storeModel(s, "").filter, "all");
  assert.deepStrictEqual(ids("all"), ["a.new", "h.mine", "i.have", "i.old"]);
  assert.deepStrictEqual(ids("installed"), ["i.have", "i.old"]);
  assert.deepStrictEqual(ids("updates"), ["i.old"]);
  assert.deepStrictEqual(ids("nonsense"), ids("all"), "unknown filter: all");
  // Counts follow the search.
  assert.deepStrictEqual(ph.storeModel(s, "old").counts, { all: 1, installed: 1, updates: 1, sections: { plugins: 1, cursors: 0, themes: 0 } });
  assert.deepStrictEqual(ids("installed", "have"), ["i.have"]);
});

test("storeModel empty filters say so in one line", () => {
  const s = storePayload([listing("a.new")]);
  assert.strictEqual(ph.storeModel(s, "", [], "installed").message, "Nothing installed from the store yet.");
  assert.strictEqual(ph.storeModel(s, "", [], "updates").message, "Everything is up to date.");
  assert.strictEqual(ph.storeModel(s, "", [], "all").message, "");
  assert.match(ph.storeModel(s, "zzz", [], "installed").message, /No plugins match “zzz”/);
});

// A host for the Store tab: confirm answers with `answer` and records what it was asked.
function storeHost(store, saved, answer) {
  const { h, sent } = fakeHost([], saved);
  const asked = [];
  h.env.confirm = (text, ok, yes) => { asked.push({ text, ok }); if (answer) yes(); };
  h.store = store;
  return { h, sent, asked };
}

test("store_card_asks_before_replacing", () => {
  const s = storePayload([listing("h.mine", { handInstalled: true })]);
  const saved = { plugins: {}, pos: {}, open: {}, cfg: {} };
  const no = storeHost(s, saved, false);
  no.h.storeAct("h.mine", "replace");
  assert.strictEqual(no.asked.length, 1);
  assert.match(no.asked[0].text, /Replace the plugin you added yourself/);
  assert.match(no.asked[0].text, /replaced folder/);
  assert.deepStrictEqual(no.sent, [], "nothing sent without a yes");
  const yes = storeHost(s, saved, true);
  yes.h.storeAct("h.mine", "replace");
  assert.deepStrictEqual(yes.sent.map(t => JSON.parse(t)), [{ store: { replace: "h.mine" } }]);
  // Install is refused for a hand-installed id: it never goes out as a plain install.
  yes.h.storeAct("h.mine", "install");
  assert.strictEqual(yes.sent.length, 1);
});

test("store actions: install and update go straight out, busy cards and unknown ids do nothing", () => {
  const s = storePayload([listing("a.one"), listing("i.old", { installed: "1.0.0", update: "1.1.0" }),
    listing("b.busy", { busy: true })]);
  const { h, sent, asked } = storeHost(s, { plugins: {}, pos: {}, open: {}, cfg: {} }, true);
  h.storeAct("a.one", "install");
  h.storeAct("i.old", "update");
  h.storeAct("b.busy", "install");
  h.storeAct("nope.z", "install");
  h.storeAct("a.one", "uninstall"); // not installed
  const out = sent.map(t => JSON.parse(t)).filter(m => !m.save);
  assert.deepStrictEqual(out, [{ store: { install: "a.one" } }, { store: { update: "i.old" } }]);
  assert.strictEqual(asked.length, 0);
  sent.length = 0;
  h.storeOpen();
  h.storeRefresh();
  assert.deepStrictEqual(sent, ['{"store":"open"}', '{"store":"refresh"}']);
});

test("store install turns the plugin on for what its card showed, saved before the install goes out", () => {
  const s = storePayload([listing("a.one", { permissions: ["enemies"], network: ["dps.report"] })]);
  const saved = { plugins: {}, pos: {}, open: {}, cfg: {} };
  const { h, sent } = storeHost(s, saved, true);
  h.storeAct("a.one", "install");
  assert.deepStrictEqual(saved.plugins["a.one"], { enabled: true, granted: ["enemies", "net:dps.report"] });
  const msgs = sent.map(t => JSON.parse(t));
  assert.ok(msgs[0].save, "saved first, so the host serves it once installed");
  assert.deepStrictEqual(msgs[1], { store: { install: "a.one" } });
  // What arrives is on, unless it asks for more than the card showed.
  assert.strictEqual(ph.isEnabled(plugin("a.one", { permissions: ["enemies"], network: ["dps.report"] }), saved.plugins), true);
  assert.strictEqual(ph.isEnabled(plugin("a.one", { permissions: ["enemies", "fight"], network: ["dps.report"] }), saved.plugins), false);
});

test("a failed install or update says why once the host is done with it", () => {
  // An earlier failure's error is still on the card when Update is clicked again.
  const old = { installed: "1.0.0", update: "2.0.0", error: "summary: at most 40 characters" };
  const s = storePayload([listing("i.pack", old), listing("a.ok")]);
  const { h } = storeHost(s, { plugins: {}, pos: {}, open: {}, cfg: {} }, true);
  const toasts = [];
  h.env.notice = t => toasts.push(t);
  h.storeAct("i.pack", "update");
  h.storeAct("a.ok", "install");
  // A payload sent before the host took the job: the old error says nothing yet.
  h.setStore(storePayload([listing("i.pack", old), listing("a.ok")]));
  assert.deepStrictEqual(toasts, []);
  h.setStore(storePayload([listing("i.pack", { ...old, busy: true }), listing("a.ok", { busy: true })]));
  assert.deepStrictEqual(toasts, []);
  h.setStore(storePayload([listing("i.pack", old), listing("a.ok", { installed: "1.0.0" })]));
  assert.deepStrictEqual(toasts, ["Couldn't update i.pack. summary: at most 40 characters"]);
  // Said once: later payloads don't repeat it.
  h.setStore(storePayload([listing("i.pack", old), listing("a.ok", { installed: "1.0.0" })]));
  assert.strictEqual(toasts.length, 1);
});

test("store update grants what its card shows only to a plugin that is on", () => {
  const s = storePayload([listing("i.on", { installed: "1.0.0", update: "1.1.0", permissions: ["fight", "enemies"] }),
    listing("i.off", { installed: "1.0.0", update: "1.1.0", permissions: ["fight", "enemies"] })]);
  const saved = { plugins: { "i.on": { enabled: true, granted: ["fight"] }, "i.off": { enabled: false, granted: ["fight"] } },
    pos: {}, open: {}, cfg: {} };
  const { h } = storeHost(s, saved, true);
  h.storeAct("i.on", "update");
  h.storeAct("i.off", "update");
  assert.deepStrictEqual(saved.plugins["i.on"], { enabled: true, granted: ["fight", "enemies"] });
  assert.deepStrictEqual(saved.plugins["i.off"], { enabled: false, granted: ["fight"] }, "turned off stays off");
});

test("uninstall asks first; nothing is sent or forgotten without a yes", () => {
  const s = storePayload([listing("i.have", { installed: "1.0.0" })]);
  const keep = uninstallSaved();
  const no = storeHost(s, keep, false);
  no.h.storeAct("i.have", "uninstall");
  assert.strictEqual(no.asked.length, 1);
  assert.deepStrictEqual(no.sent, []);
  assert.deepStrictEqual(keep, uninstallSaved());
});

test("uninstall asks the host for the files size, then whether to delete them", () => {
  const run = (size, answer) => {
    const s = storePayload([listing("i.have", { installed: "1.0.0" })]);
    const t = storeHost(s, uninstallSaved(), true);
    if (answer === "keep") t.h.env.confirm = (text, ok, y, n) => { t.asked.push({ text, ok }); if (n) n(); else y(); };
    t.h.storeAct("i.have", "uninstall");
    assert.deepStrictEqual(t.sent.map(x => JSON.parse(x)), [{ store: { filesSize: "i.have" } }], "nothing goes out before the size");
    t.h.storeFilesSize({ id: "other", size: 5 });
    assert.strictEqual(t.sent.length, 1, "another plugin's answer is ignored");
    t.h.storeFilesSize({ id: "i.have", size });
    return t;
  };
  const yes = run(12300000);
  assert.match(yes.asked[1].text, /Also delete its files \(12\.3 MB\)\?/);
  assert.deepStrictEqual(JSON.parse(yes.sent[1]), { store: { uninstall: "i.have", deleteFiles: true } });
  const zero = run(0);
  assert.match(zero.asked[1].text, /\(0 B\)/, "an empty folder is asked about too");
  const none = run(null);
  assert.strictEqual(none.asked.length, 1);
  assert.deepStrictEqual(JSON.parse(none.sent[1]), { store: { uninstall: "i.have" } });
  const keep = run(1500, "keep");
  assert.deepStrictEqual(JSON.parse(keep.sent[1]), { store: { uninstall: "i.have" } });
  // An answer comes once.
  yes.h.storeFilesSize({ id: "i.have", size: 1 });
  assert.strictEqual(yes.sent.length, 2);
});

test("uninstall marks the card busy from the click, and clears it if the player backs out", () => {
  const s = storePayload([listing("i.have", { installed: "1.0.0" })]);
  const busy = h => h.store.plugins.find(x => x.id === "i.have").busy === true;
  const t = storeHost(s, uninstallSaved(), false);
  let cancel = null;
  t.h.env.confirm = (text, ok, y, n, nl, c) => {
    t.asked.push({ text, ok });
    if (t.asked.length === 1) y(); else cancel = c;
  };
  t.h.storeAct("i.have", "uninstall");
  assert.ok(busy(t.h), "busy before the size answer");
  t.h.storeAct("i.have", "uninstall");
  assert.strictEqual(t.sent.length, 1, "a second click does nothing while busy");
  t.h.storeFilesSize({ id: "i.have", size: 10 });
  assert.ok(busy(t.h), "busy while the files question is up");
  cancel();
  assert.ok(!busy(t.h), "backing out clears it");
});

// Uninstall for a plugin with no files folder: the host answers the size ask with null, and the
// ask itself is taken out of `sent`.
function uninstallNoFiles(h, sent, id) {
  h.storeAct(id, "uninstall");
  h.storeFilesSize({ id, size: null });
  sent.shift();
}

const uninstallSaved = () => ({ plugins: { "i.have": { enabled: true, granted: ["fight"] }, "o.p": { enabled: true, granted: [] } },
  pos: {}, open: {}, cfg: { "i.have/w": { n: 1 }, "i.haveX/w": { n: 2 }, "o.p/w": { n: 3 } } });

test("a confirmed uninstall forgets the plugin's enable and settings once the store says it's gone", () => {
  const saved = uninstallSaved();
  const yes = storeHost(storePayload([listing("i.have", { installed: "1.0.0" })]), saved, true);
  uninstallNoFiles(yes.h, yes.sent, "i.have");
  assert.deepStrictEqual(yes.sent.map(t => JSON.parse(t)), [{ store: { uninstall: "i.have" } }]);
  assert.deepStrictEqual(saved, uninstallSaved(), "kept while the host works on it");
  yes.h.setStore(storePayload([listing("i.have", { installed: "1.0.0", busy: true })]));
  assert.deepStrictEqual(saved, uninstallSaved());
  // Uninstalled: the card is offered again, not installed.
  yes.h.setStore(storePayload([listing("i.have")]));
  assert.deepStrictEqual(Object.keys(saved.plugins), ["o.p"]);
  assert.deepStrictEqual(Object.keys(saved.cfg), ["i.haveX/w", "o.p/w"], "only i.have's own windows");
  assert.deepStrictEqual(JSON.parse(yes.sent[1]).save.plugins, { "o.p": { enabled: true, granted: [] } }, "then saved");
  // Once only: a later reinstall's settings aren't wiped by an old uninstall.
  saved.plugins["i.have"] = { enabled: true, granted: ["fight"] };
  yes.h.setStore(storePayload([listing("i.have")]));
  assert.ok(saved.plugins["i.have"]);
  assert.strictEqual(yes.sent.length, 2);
  // A plugin pulled from the store and uninstalled drops off the list: gone too.
  const saved2 = uninstallSaved();
  const y2 = storeHost(storePayload([listing("i.have", { installed: "1.0.0" })]), saved2, true);
  uninstallNoFiles(y2.h, y2.sent, "i.have");
  y2.h.setStore(storePayload([]));
  assert.deepStrictEqual(Object.keys(saved2.plugins), ["o.p"]);
});

test("a refused uninstall keeps the plugin's enable and settings", () => {
  for (const refused of [
    listing("i.have", { installed: "1.0.0", error: "couldn't remove it" }),
    // The player changed its files meanwhile: theirs now, and the host leaves it alone.
    listing("i.have", { handInstalled: true, error: "a plugin you added yourself is in the way" }),
  ]) {
    const saved = uninstallSaved();
    const h = storeHost(storePayload([listing("i.have", { installed: "1.0.0" })]), saved, true);
    uninstallNoFiles(h.h, h.sent, "i.have");
    h.h.setStore(storePayload([listing("i.have", { installed: "1.0.0", busy: true })]));
    h.h.setStore(storePayload([refused]));
    assert.deepStrictEqual(saved, uninstallSaved());
    // The refusal ended it: a later payload without the plugin installed doesn't clear them.
    h.h.setStore(storePayload([listing("i.have")]));
    assert.deepStrictEqual(saved, uninstallSaved());
    assert.strictEqual(h.sent.length, 1, "nothing saved");
  }
});

test("cardModel label per trust level, the revoked reason shown", () => {
  const label = extra => ph.cardModel(plugin("x.y", extra), {}).label;
  assert.strictEqual(ph.cardModel(plugin("axidps.perf", { bundled: true, trust: "bundled" }), {}).label, null);
  assert.strictEqual(label({ trust: "verified" }), "Verified");
  assert.strictEqual(label({ trust: "unverified" }), "Unverified");
  assert.strictEqual(label({ trust: "dev" }), "DEV");
  assert.strictEqual(label({}), "Unverified", "no trust given: unverified");
  const r = ph.cardModel(plugin("x.y", { trust: "revoked", reason: "malware", error: "Revoked: malware" }), {});
  assert.strictEqual(r.label, "Revoked");
  assert.strictEqual(r.reason, "Revoked: malware");
  assert.strictEqual(r.action, null);
  // A verified plugin granted a deeper permission: its enable card says what it does.
  const deep = ph.cardModel(plugin("x.y", { trust: "verified", permissions: ["fight", "textures"], granted: ["textures"] }), {});
  assert.strictEqual(deep.action, "enable");
  assert.ok(deep.lines.includes("Changes how the game's icons look (commander tags, markers, targets)"), deep.lines);
});

test("storeModel carries a listing's icon, tags, repo and cleaned media keys", () => {
  const s = storePayload([listing("a.one", { icon: "shield", repo: "o/one", tags: ["boons", "", 3, "boons", " squad "],
    permissions: ["fight", "position"], network: ["x.example"],
    media: { thumbnail: "thumb", screenshots: ["shot0", "bad key", 5, "shot1"], readme: "readme",
      readmeImages: { "docs/a.png": "img0", "b.png": "has space", "": "img2" } } }),
  listing("a.two", { icon: "No pe!" }), listing("a.three", { icon: "alarm-clock" })]);
  const [a, b] = ph.storeModel(s, "").cards;
  assert.strictEqual(a.icon, "shield");
  assert.strictEqual(a.repo, "o/one");
  assert.deepStrictEqual(a.tags, ["boons", "squad"]);
  assert.deepStrictEqual(a.media, { thumbnail: "thumb", screenshots: ["shot0", "shot1"], cursors: [], readme: "readme",
    readmeImages: { "docs/a.png": "img0" } });
  assert.deepStrictEqual(a.network, ["x.example"]);
  assert.ok(a.uses.some(u => u.text.startsWith("Talks to")));
  assert.ok(!a.can.some(u => u.text.startsWith("Talks to")));
  assert.ok(a.can.some(u => u.deep));
  assert.strictEqual(b.icon, "plug", "not an icon name");
  // A Lucide name the plugin picked goes through (the hub shows a plug for one it doesn't have).
  assert.strictEqual(ph.storeModel(s, "").cards.find(c => c.id === "a.three").icon, "alarm-clock");
  assert.deepStrictEqual(b.media, { thumbnail: null, screenshots: [], cursors: [], readme: null, readmeImages: {} });
  assert.deepStrictEqual(b.tags, []);
});

test("sampleMedia answers sampleStore's media keys", () => {
  for (const c of ph.storeModel(ph.sampleStore(), "", ph.sampleStoreList()).cards) {
    const keys = [c.media.thumbnail, ...c.media.screenshots, c.media.readme, ...Object.values(c.media.readmeImages)].filter(Boolean);
    for (const k of keys) {
      const r = ph.sampleMedia(c.id, k);
      assert.ok(r && r.id === c.id && r.key === k && (r.text || r.draw || r.error), c.id + " " + k);
    }
  }
  assert.ok(ph.sampleMedia("jo.dps-log", "shot2").error);
  assert.strictEqual(ph.sampleMedia("jo.dps-log", "nope"), null);
});

test("sampleStore covers every kind of row", () => {
  const m = ph.storeModel(ph.sampleStore(), "", ph.sampleStoreList());
  assert.deepStrictEqual([...new Set(m.cards.map(c => c.action))].sort(), ["install", "installed", "replace", "revoked", "update"]);
  assert.deepStrictEqual([...new Set(m.cards.map(c => c.trust))].sort(), ["approved", "revoked", "unverified", "verified"]);
  assert.ok(m.cards.some(c => c.uses.some(u => u.deep)));
  assert.ok(m.counts.updates >= 1 && m.counts.installed >= 2);
  // Every listing the store marks installed has its plugin entry (the demo's Installed filter).
  const have = new Set(ph.sampleStoreList().map(p => p.id));
  assert.deepStrictEqual(ph.sampleStore().plugins.filter(p => p.installed && !have.has(p.id)).map(p => p.id), []);
});

test("a revoked install: action revoked, counted as installed, and it can still be uninstalled", () => {
  const list = [plugin("r.gone", { trust: "revoked", reason: "malware", error: "Revoked: malware" })];
  const s = storePayload([listing("r.gone", { installed: "1.0.0" }), listing("a.new")]);
  const m = ph.storeModel(s, "", list, "installed");
  assert.deepStrictEqual(m.cards.map(c => [c.id, c.action]), [["r.gone", "revoked"]]);
  assert.deepStrictEqual(m.counts, { all: 2, installed: 1, updates: 0, sections: { plugins: 2, cursors: 0, themes: 0 } });
  const saved = { plugins: {}, pos: {}, open: {}, cfg: {} };
  const { h, sent, asked } = storeHost(s, saved, true);
  h.list = list;
  h.storeAct("r.gone", "install");
  h.storeAct("r.gone", "update");
  assert.deepStrictEqual(sent, []);
  uninstallNoFiles(h, sent, "r.gone");
  assert.strictEqual(asked.length, 1);
  assert.deepStrictEqual(sent.map(t => JSON.parse(t)), [{ store: { uninstall: "r.gone" } }]);
});

test("an empty filter mid-search says nothing matches, not that nothing is there", () => {
  const s = storePayload([listing("a.new", { name: "Boon Board" }), listing("i.have", { name: "Tag Colours", installed: "1.0.0" })]);
  assert.strictEqual(ph.storeModel(s, "boon", [], "installed").message, "No installed plugins match.");
  assert.strictEqual(ph.storeModel(s, "boon", [], "updates").message, "No updates match.");
  assert.strictEqual(ph.storeModel(s, "tag", [], "installed").message, "");
  assert.strictEqual(ph.storeModel(s, "", [], "updates").message, "Everything is up to date.");
});

const T = (key, extra) => Object.assign({ key, type: "toggle", label: key }, extra);
const N = (key, extra) => Object.assign({ key, type: "number", label: key, min: 1, max: 20 }, extra);
const C = (key, extra) => Object.assign({ key, type: "choice", label: key, options: ["ms", "s"] }, extra);

test("settingsModel drops bad entries, fills defaults, caps at 16", () => {
  const bad = [
    T("Big"), T("dup"), T("dup"), T("e", { label: "" }), T("long", { label: "x".repeat(61) }),
    { key: "t", type: "text", label: "t" }, { key: "nt", label: "nt" },
    C("c0", { options: [] }), C("c13", { options: Array.from({ length: 13 }, (_, i) => "o" + i) }),
    C("c41", { options: ["o".repeat(41)] }), C("cd", { default: "h" }), T("ty", { default: "yes" }),
    N("mm", { min: 5, max: 1 }), N("nd", { default: 30 }), N("st", { step: 0 }), "junk", null,
  ];
  const m = ph.settingsModel({ settings: bad.concat([T("ok")]) });
  // the first "dup" is kept; its twin is dropped
  assert.deepStrictEqual(m.map(f => f.key), ["dup", "ok"]);
  assert.deepStrictEqual(m[1], { key: "ok", type: "toggle", label: "ok", default: false });
  const many = Array.from({ length: 20 }, (_, i) => T("k" + i));
  assert.strictEqual(ph.settingsModel({ settings: many }).length, 16);
  assert.deepStrictEqual(ph.settingsModel({}), []);
  assert.deepStrictEqual(ph.settingsModel({ settings: "x" }), []);
  const [c, n] = ph.settingsModel({ settings: [C("u"), N("r")] });
  assert.strictEqual(c.default, "ms");
  assert.deepStrictEqual([n.min, n.max, n.step, n.default], [1, 20, 1, 1]);
});

test("settingValues uses stored values that fit, defaults otherwise", () => {
  const m = ph.settingsModel({ settings: [T("big"), N("rows"), C("unit")] });
  assert.deepStrictEqual(ph.settingValues(m, { big: "yes", rows: 50, unit: "s", old: 1 }),
    { big: false, rows: 1, unit: "s" });
  assert.deepStrictEqual(ph.settingValues(m, { big: true, rows: 7 }), { big: true, rows: 7, unit: "ms" });
  assert.deepStrictEqual(ph.settingValues(m, null), { big: false, rows: 1, unit: "ms" });
});

test("windowOpts defaults and reads pwin", () => {
  assert.deepStrictEqual(ph.windowOpts({}, "x.y/a"), { bar: true, clear: false });
  assert.deepStrictEqual(ph.windowOpts({ pwin: { "x.y/a": { bar: false } } }, "x.y/a"), { bar: false, clear: false });
  assert.deepStrictEqual(ph.windowOpts({ pwin: { "x.y/a": { bar: 0, clear: "yes" } } }, "x.y/a"), { bar: true, clear: false });
  assert.deepStrictEqual(ph.windowOpts({ pwin: { "x.y/a": { clear: true } } }, "x.y/a"), { bar: true, clear: true });
  assert.deepStrictEqual(ph.windowOpts({ pwin: {} }, "constructor"), { bar: true, clear: false });
});

test("panelModel: one section per window, values filled", () => {
  const p = plugin("x.y", { windows: [win("a", { title: "A".repeat(90) }), win("b", { settings: [T("big")] })] });
  const saved = { cfg: { "x.y/b": { big: true } }, pwin: { "x.y/a": { clear: true } } };
  const pm = ph.panelModel(p, saved);
  assert.strictEqual(pm.length, 2);
  assert.deepStrictEqual(pm.map(s => s.fullId), ["x.y/a", "x.y/b"]);
  assert.strictEqual(pm[0].title.length, 80);
  assert.deepStrictEqual(pm[0].opts, { bar: true, clear: true });
  assert.deepStrictEqual(pm[0].fields, []);
  assert.deepStrictEqual(pm[1].fields, [{ key: "big", type: "toggle", label: "big", default: false, value: true }]);
});

test("fitSetting snaps and clamps numbers, refuses the wrong type", () => {
  const [n] = ph.settingsModel({ settings: [N("r", { step: 2 })] });
  assert.deepStrictEqual(ph.fitSetting(n, 4.2), { ok: true, value: 5 });
  assert.deepStrictEqual(ph.fitSetting(n, 99), { ok: true, value: 19 });
  assert.deepStrictEqual(ph.fitSetting(n, -3), { ok: true, value: 1 });
  assert.strictEqual(ph.fitSetting(n, NaN).ok, false);
  assert.strictEqual(ph.fitSetting(n, "3").ok, false);
  const [t, c] = ph.settingsModel({ settings: [T("t"), C("c")] });
  assert.strictEqual(ph.fitSetting(t, "x").ok, false);
  assert.deepStrictEqual(ph.fitSetting(t, true), { ok: true, value: true });
  assert.deepStrictEqual(ph.fitSetting(c, "s"), { ok: true, value: "s" });
  assert.strictEqual(ph.fitSetting(c, "h").ok, false);
});

// A host with one plugin window "x.y/a" added and said hello: its posts and class toggles recorded.
function settingsHost(saved, settings) {
  const p = plugin("x.y", { windows: [win("a", { settings: settings || [T("big"), N("rows")] })] });
  const { h, sent } = fakeHost([p], saved);
  const toggles = [];
  let reports = 0;
  Object.assign(h.env, {
    scheduleReport: () => { reports++; }, look: () => ({}), feed: () => null, ui: { editing: false },
    defineWindow: () => ({ el: { querySelector: () => null,
      classList: { toggle: (c, on) => toggles.push([c, on]) } } }),
  });
  h.add(ph.validManifestWindows([p])[0]);
  const ent = h.entries[0];
  ent.posted = [];
  ent.cw = { postMessage: m => ent.posted.push(JSON.parse(JSON.stringify(m))) };
  return { h, ent, sent, toggles, reports: () => reports };
}

test("setSetting merges, saves, and sends the whole store", () => {
  const saved = { cfg: { "x.y/a": { mine: 1 } } };
  const { h, ent } = settingsHost(saved);
  ent.hello = true;
  assert.strictEqual(h.setSetting("x.y/a", "big", true), true);
  assert.deepStrictEqual(saved.cfg["x.y/a"], { mine: 1, big: true });
  assert.deepStrictEqual(ent.posted.at(-1), { axidps: 1, type: "settings", value: { big: true, rows: 1, mine: 1 } });
});

test("setSetting refuses unknown keys, wrong types, unknown windows and __proto__", () => {
  const saved = { cfg: { "x.y/a": { mine: 1 } } };
  const { h, ent } = settingsHost(saved);
  ent.hello = true;
  const before = JSON.stringify(saved);
  for (const [id, k, v] of [["x.y/a", "nope", true], ["x.y/a", "big", "yes"], ["x.y/b", "big", true],
    ["x.y/a", "__proto__", 1], ["__proto__", "big", true], ["x.y/a", "rows", "3"]]) {
    assert.strictEqual(h.setSetting(id, k, v), false, `${id} ${k}`);
  }
  assert.strictEqual(JSON.stringify(saved), before);
  assert.deepStrictEqual(ent.posted, []);
  assert.strictEqual(Object.prototype.big, undefined);
});

test("after a plugin's own settings.set drops hub keys, the next change merges into it", () => {
  const saved = { cfg: { "x.y/a": { big: true } } };
  const { h, ent } = settingsHost(saved);
  h.handle(ent, { axidps: 1, type: "settings", value: { mine: 2 } });
  assert.strictEqual(h.setSetting("x.y/a", "rows", 3), true);
  assert.deepStrictEqual(saved.cfg["x.y/a"], { mine: 2, rows: 3 });
});

test("setSetting with no stored object starts a fresh one", () => {
  const saved = { cfg: { "x.y/a": "junk" } };
  const { h } = settingsHost(saved);
  assert.strictEqual(h.setSetting("x.y/a", "rows", 4.6), true);
  assert.deepStrictEqual(saved.cfg["x.y/a"], { rows: 5 });
});

test("hello sends declared defaults under the stored values", () => {
  const saved = { cfg: { "x.y/a": { mine: 1, rows: 4 } } };
  const { h, ent } = settingsHost(saved);
  h.handle(ent, { axidps: 1, type: "hello" });
  const s = ent.posted.find(m => m.type === "settings");
  assert.deepStrictEqual(s.value, { big: false, rows: 4, mine: 1 });
});

test("setWindowOpt saves pwin and applies the classes; the frame hears only whether it is see-through", () => {
  const saved = { cfg: {} };
  const { h, ent, toggles, reports } = settingsHost(saved);
  ent.hello = true;
  toggles.length = 0;
  assert.strictEqual(h.setWindowOpt("x.y/a", "bar", false), true);
  assert.deepStrictEqual(saved.pwin["x.y/a"], { bar: false, clear: false });
  assert.deepStrictEqual(toggles, [["nobar", true], ["clear", false]]);
  assert.strictEqual(ent.w.clear, false);
  assert.ok(reports() >= 1);
  assert.strictEqual(h.setWindowOpt("x.y/a", "clear", true), true);
  assert.deepStrictEqual(saved.pwin["x.y/a"], { bar: false, clear: true });
  assert.strictEqual(ent.w.clear, true);
  assert.strictEqual(h.setWindowOpt("x.y/a", "nope", true), false);
  assert.strictEqual(h.setWindowOpt("x.y/a", "bar", "no"), false);
  assert.strictEqual(h.setWindowOpt("x.y/b", "bar", false), false);
  // Only whether it is see-through, never the saved options themselves.
  assert.ok(!JSON.stringify(ent.posted).includes("pwin"));
  assert.deepStrictEqual(ent.posted.map(m => [m.type, Object.keys(m).sort().join()]),
    [["frame", "axidps,clear,fixH,fixW,page,type"], ["frame", "axidps,clear,fixH,fixW,page,type"]]);
});

test("add applies saved window options", () => {
  const { toggles, ent } = settingsHost({ cfg: {}, pwin: { "x.y/a": { clear: true } } });
  assert.deepStrictEqual(toggles, [["nobar", false], ["clear", true]]);
  assert.strictEqual(ent.w.clear, true);
});

test("refresh applies window options restored after the window was added", () => {
  const saved = { cfg: {}, plugins: { "x.y": { enabled: true, granted: ["fight"] } }, open: {} };
  const { h, ent, toggles } = settingsHost(saved);
  h.env.renderAll = () => {};
  toggles.length = 0;
  saved.pwin = { "x.y/a": { bar: false, clear: true } };
  h.refresh();
  assert.strictEqual(h.entries[0], ent, "kept, not re-added");
  assert.deepStrictEqual(toggles, [["nobar", true], ["clear", true]]);
  assert.strictEqual(ent.w.clear, true);
});

test("a stalled or erroring window is marked trouble so a hidden title bar comes back", () => {
  const saved = { cfg: {}, pwin: { "x.y/a": { bar: false } } };
  const { h, ent, toggles } = settingsHost(saved);
  const trouble = () => toggles.filter(t => t[0] === "trouble").at(-1);
  ent.stalled = true;
  h.showStatus(ent);
  assert.deepStrictEqual(trouble(), ["trouble", true]);
  ent.stalled = false;
  h.showStatus(ent);
  assert.deepStrictEqual(trouble(), ["trouble", false]);
  ent.badge = { count: 2, last: ["boom"] };
  h.showBadge(ent);
  assert.deepStrictEqual(trouble(), ["trouble", false], "errors only count in developer mode");
  saved.dev = true;
  h.showBadge(ent);
  assert.deepStrictEqual(trouble(), ["trouble", true]);
});

test("accept: outline settings are an object or null, bounded", () => {
  assert.strictEqual(ph.accept({ axidps: 1, type: "outline", settings: null }), true);
  assert.strictEqual(ph.accept({ axidps: 1, type: "outline", settings: { on: true } }), true);
  assert.strictEqual(ph.accept({ axidps: 1, type: "outline", settings: [1] }), false);
  assert.strictEqual(ph.accept({ axidps: 1, type: "outline", settings: { s: "x".repeat(5000) } }), false);
});
test("an outline message carrying every marker key fits", () => {
  const om = require("../plugins/axidps.outline/model.js");
  const markers = {};
  for (const [k, v] of Object.entries(om.normalize({}).markers)) {
    markers[k] = Array.isArray(v) ? v.map(() => 0.123) : typeof v === "boolean" ? v : 12.345;
  }
  const settings = Object.assign(om.normalize({}), { markers });
  assert.ok(Buffer.byteLength(JSON.stringify(settings)) <= 4096);
  assert.strictEqual(ph.accept({ axidps: 1, type: "outline", settings }), true);
  assert.strictEqual(ph.accept({ axidps: 1, type: "outline", settings: { s: "x".repeat(5000) } }), false);
});
test("outline: only a bundled plugin naming the permission reaches the host; dropping it turns the outline off", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(t);
  const player = ent("x.outline", ["outline"]);
  const named = ent("axidps.other", ["fight-live"]); named.plugin.bundled = true;
  const real = ent("axidps.outline", ["outline"]); real.plugin.bundled = true;
  h.handle(player, { axidps: 1, type: "outline", settings: { on: true } });
  h.handle(named, { axidps: 1, type: "outline", settings: { on: true } });
  assert.strictEqual(sent.length, 2);
  for (const s of sent) assert.match(s, /only for built-in plugins/);
  h.handle(real, { axidps: 1, type: "outline", settings: { on: true, thickness: 4 } });
  assert.deepStrictEqual(JSON.parse(sent[2]), { outline: { on: true, thickness: 4 } });
  h.handle(real, { axidps: 1, type: "outline", settings: { on: true, thickness: 4 } });
  assert.strictEqual(sent.length, 3);
  h.drop(real);
  assert.deepStrictEqual(JSON.parse(sent[3]), { outline: null });
});
test("permission text names outline", () => {
  assert.deepStrictEqual(ph.permissionLines({ permissions: ["outline"] }), ["Outlines your character"]);
});

test("a plugin under a standing approval reads Permissions approved", () => {
  const s = storePayload([listing("a.one", { trust: "approved" }), listing("b.two", { trust: "made-up" })]);
  assert.deepStrictEqual(ph.storeModel(s, "").cards.map(c => c.trust), ["approved", "unverified"]);
  assert.strictEqual(ph.cardModel(plugin("x.y", { trust: "approved" }), {}).label, "Permissions approved");
});

const hubWin = (id, extra) => win(id, Object.assign({ in: "hub", title: "Page " + id, description: "What " + id + " does" }, extra));

test("hubPages lists hub windows on and off", () => {
  const list = [
    plugin("a.on", { windows: [hubWin("s"), win("w")] }),
    plugin("b.off", { windows: [win("w"), hubWin("s")] }),
  ];
  const saved = { plugins: { "a.on": { enabled: true, granted: ["fight"] } } };
  const pages = ph.hubPages(list, saved);
  assert.deepStrictEqual(pages.map(x => [x.fullId, x.on, x.action]), [["a.on/s", true, "disable"], ["b.off/s", false, "enable"]]);
  assert.strictEqual(pages[0].id, "a.on");
  assert.strictEqual(pages[0].title, "Page s");
  assert.strictEqual(pages[0].description, "What s does");
  assert.strictEqual(pages[0].icon, "chart");
  assert.deepStrictEqual(pages[0].lines, ph.permissionLines(list[0]));
  assert.strictEqual(ph.isHub(hubWin("s")), true);
  assert.strictEqual(ph.isHub(win("w")), false);
});

test("hubPages lists a plugin with an error and no action", () => {
  const pages = ph.hubPages([plugin("c.bad", { error: "needs verification", windows: [hubWin("s")] })], {});
  assert.strictEqual(pages.length, 1);
  assert.strictEqual(pages[0].action, null);
  assert.strictEqual(pages[0].reason, "Needs verification");
  assert.strictEqual(pages[0].on, false);
  assert.deepStrictEqual(ph.hubPages([{ id: "d.none", error: "bad manifest", windows: [] }], {}), []);
  assert.deepStrictEqual(ph.hubPages(null, null), []);
});

test("outline is off by default", () => {
  const outline = plugin("axidps.outline", { bundled: true });
  assert.strictEqual(ph.isEnabled(outline, {}), false);
  assert.strictEqual(ph.isEnabled(outline, { "axidps.outline": { enabled: true, granted: [] } }), true);
  assert.strictEqual(ph.isEnabled(outline, { "axidps.outline": { enabled: false } }), false);
  assert.strictEqual(ph.isEnabled(plugin("axidps.perf", { bundled: true }), {}), true);
});

test("migrateSaved carries the old outline toggle", () => {
  const K = "axidps.outline/settings";
  const run = s => {
    ph.migrateSaved(s);
    const once = JSON.stringify(s);
    ph.migrateSaved(s);
    assert.strictEqual(JSON.stringify(s), once);
    assert.ok(!s.cfg || !s.cfg[K] || !("on" in s.cfg[K]), once);
    return s;
  };
  let s = run({ cfg: { [K]: { on: true, pve: true } } });
  assert.strictEqual(s.plugins["axidps.outline"].enabled, true);
  assert.strictEqual(s.cfg[K].pve, true);
  s = run({ cfg: { [K]: { on: false } } });
  assert.strictEqual(s.plugins["axidps.outline"].enabled, false);
  s = run({ plugins: { "axidps.outline": { enabled: false, granted: [] } }, cfg: { [K]: { on: true } } });
  assert.strictEqual(s.plugins["axidps.outline"].enabled, false);
  s = run({ cfg: {} });
  assert.ok(!s.plugins || !s.plugins["axidps.outline"]);
});

// A host whose env has a hub holder per page; frames are fake iframes.
function hubHost(list, saved) {
  const { h, sent } = fakeHost(list, saved);
  const holders = {}, defined = [];
  const holder = () => ({ children: [], appendChild(c) { this.children.push(c); c.parentNode = this; },
    removeChild(c) { this.children.splice(this.children.indexOf(c), 1); c.parentNode = null; } });
  Object.assign(h.env, {
    ui: { editing: false }, scheduleReport() {}, look: () => ({}), feed: () => null,
    defineWindow: d => { defined.push(d); return { el: { querySelector: () => null } }; },
    hubPage: id => holders[id] || (holders[id] = holder()),
  });
  return { h, sent, holders, defined };
}
function withFrames(fn) {
  const before = global.document;
  global.document = { createElement: () => {
    const f = { style: {}, contentWindow: {}, setAttribute() {} };
    f.remove = () => { if (f.parentNode) f.parentNode.removeChild(f); };
    return f;
  } };
  try { fn(); } finally { global.document = before; }
}

test("a hub window mounts into the hub holder, not a window", () => withFrames(() => {
  const p = plugin("x.y", { windows: [hubWin("s")] });
  const { h, holders, defined } = hubHost([p], { plugins: { "x.y": { enabled: true, granted: ["fight"] } }, pos: {}, open: {}, cfg: {} });
  h.setList([p]);
  assert.strictEqual(defined.length, 0);
  assert.strictEqual(holders["x.y/s"].children.length, 1);
  assert.strictEqual(h.entries.length, 1);
  assert.strictEqual(h.entries[0].w, null);
  assert.strictEqual(h.entries[0].hub, true);
  assert.strictEqual(h.entries[0].frame.style.width, "100%");
}));

test("a hub frame resize sets only the height", () => withFrames(() => {
  const p = plugin("x.y", { windows: [hubWin("s")] });
  const { h } = hubHost([p], { plugins: { "x.y": { enabled: true, granted: ["fight"] } }, pos: {}, open: {}, cfg: {} });
  h.setList([p]);
  const ent = h.entries[0];
  // Taller than a window may be: the hub scrolls the page, so all of it shows.
  h.handle(ent, { type: "resize", w: 300, h: 2000 });
  assert.strictEqual(ent.frame.style.width, "100%");
  assert.strictEqual(ent.frame.style.height, "2000px");
}));

test("disabling a hub plugin drops its frame and its outline", () => withFrames(() => {
  const p = plugin("axidps.outline", { bundled: true, permissions: ["outline"], windows: [hubWin("settings")] });
  const saved = { plugins: { "axidps.outline": { enabled: true, granted: [] } }, pos: {}, open: {}, cfg: {} };
  const { h, sent, holders } = hubHost([p], saved);
  h.env.hosted = false;
  h.setList([p]);
  const ent = h.entries[0];
  ent.hello = true;
  h.handle(ent, { type: "outline", settings: { on: true } });
  h.choose("axidps.outline", false);
  assert.ok(sent.includes('{"outline":null}'), sent.join("\n"));
  assert.strictEqual(holders["axidps.outline/settings"].children.length, 0);
  assert.strictEqual(h.entries.length, 0);
}));

test("overlay windows beside a hub window keep their aliases", () => withFrames(() => {
  const p = plugin("x.y", { windows: [hubWin("s"), win("w")] });
  const { h, defined, holders } = hubHost([p], { plugins: { "x.y": { enabled: true, granted: ["fight"] } }, pos: {}, open: {}, cfg: {} });
  h.setList([p]);
  assert.deepStrictEqual(defined.map(d => d.id), ["p2"]);
  assert.strictEqual(holders["x.y/s"].children.length, 1);
}));

test("a hub frame can shrink below its starting height", () => withFrames(() => {
  const p = plugin("x.y", { windows: [hubWin("s")] });
  const { h } = hubHost([p], { plugins: { "x.y": { enabled: true, granted: ["fight"] } }, pos: {}, open: {}, cfg: {} });
  h.setList([p]);
  const ent = h.entries[0];
  h.handle(ent, { type: "resize", w: 240, h: 120 });
  assert.strictEqual(ent.frame.style.height, "120px");
}));

test("hubStatus says when a hub page is stuck or failing", () => {
  const ent = { stalled: false, status: { text: "", live: false }, badge: { count: 0, last: [] } };
  assert.strictEqual(ph.hubStatus(ent, false), null);
  assert.deepStrictEqual(ph.hubStatus(Object.assign({}, ent, { status: { text: "ready", live: true } }), false),
    { text: "ready", bad: false, tip: "" });
  assert.deepStrictEqual(ph.hubStatus(Object.assign({}, ent, { stalled: true, status: { text: "ready", live: true } }), false),
    { text: "Not responding", bad: true, tip: "" });
  const errs = Object.assign({}, ent, { badge: { count: 2, last: ["a", "b"] } });
  assert.strictEqual(ph.hubStatus(errs, false), null);
  assert.deepStrictEqual(ph.hubStatus(errs, true), { text: "2 errors", bad: true, tip: "a\nb" });
  assert.strictEqual(ph.hubStatus(Object.assign({}, ent, { badge: { count: 1, last: ["a"] } }), true).text, "1 error");
});

test("a hub page that stops responding redraws the hub", () => withFrames(() => {
  const p = plugin("x.y", { windows: [hubWin("s")] });
  const { h } = hubHost([p], { plugins: { "x.y": { enabled: true, granted: ["fight"] } }, pos: {}, open: {}, cfg: {} });
  let renders = 0;
  h.env.renderAll = () => { renders++; };
  h.setList([p]);
  const ent = h.entries[0];
  ent.cw = { postMessage() {} };
  const before = renders;
  ent.seen = 0;
  h.pingAll(10000);
  assert.ok(renders > before, "rendered");
  assert.strictEqual(h.hubStatusOf("x.y/s").text, "Not responding");
  const again = renders;
  h.pingAll(20000);
  assert.strictEqual(renders, again, "no redraw while nothing changed");
}));

test("hubPages shows a previewed plugin on in the browser demo only", () => {
  const p = plugin("x.y", { preview: true, windows: [hubWin("s")] });
  assert.strictEqual(ph.hubPages([p], {}, { hosted: false })[0].on, true);
  assert.strictEqual(ph.hubPages([p], {}, { hosted: true })[0].on, false);
  assert.strictEqual(ph.hubPages([p], {})[0].on, false);
});

test("frames are told whether their window is see-through or a hub page", () => withFrames(() => {
  const p = plugin("x.y", { windows: [hubWin("s"), win("w")] });
  const saved = { plugins: { "x.y": { enabled: true, granted: ["fight"] } }, pos: {}, open: {}, cfg: {}, pwin: { "x.y/w": { bar: true, clear: true } } };
  const { h } = hubHost([p], saved);
  h.setList([p]);
  const [hubEnt, winEnt] = h.entries;
  for (const e of h.entries) { e.posted = []; e.cw = { postMessage: m => e.posted.push(JSON.parse(JSON.stringify(m))) }; }
  h.handle(hubEnt, { type: "hello" });
  h.handle(winEnt, { type: "hello" });
  const frame = e => e.posted.filter(m => m.type === "frame").map(m => [m.clear, m.page]);
  assert.deepStrictEqual(frame(hubEnt), [[false, true]]);
  assert.deepStrictEqual(frame(winEnt), [[true, false]]);
  h.setWindowOpt("x.y/w", "clear", false);
  assert.deepStrictEqual(frame(winEnt).at(-1), [false, false]);
}));

test("a plugin updated while running reloads its frames; the same version leaves them", () => withFrames(() => {
  const p = plugin("x.y", { windows: [hubWin("s")] });
  const { h } = hubHost([p], { plugins: { "x.y": { enabled: true, granted: ["fight"] } }, pos: {}, open: {}, cfg: {} });
  h.setList([p]);
  const f = h.entries[0].frame;
  let loads = 0, src = f.src;
  Object.defineProperty(f, "src", { get: () => src, set(v) { src = v; loads++; } });
  h.setList([Object.assign({}, p)]);
  assert.strictEqual(loads, 0, "a rescan with nothing new keeps the page");
  h.setList([Object.assign({}, p, { version: "1.1.0" })]);
  assert.strictEqual(loads, 1, "the new version's files load");
  assert.strictEqual(h.entries[0].frame, f, "the same frame, reloaded");
  assert.strictEqual(h.entries[0].plugin.version, "1.1.0");
}));

test("hubPages marks a page that asks for Pop out, only while on", () => {
  const on = { plugins: { "a.on": { enabled: true, granted: ["fight"] } } };
  const pages = ws => ph.hubPages([plugin("a.on", { windows: ws })], on);
  assert.strictEqual(pages([hubWin("s", { popout: true })])[0].popout, true);
  assert.strictEqual(pages([hubWin("s")])[0].popout, false);
  assert.strictEqual(pages([hubWin("s", { popout: "yes" })])[0].popout, false);
  assert.strictEqual(ph.hubPages([plugin("b.off", { windows: [hubWin("s", { popout: true })] })], {})[0].popout, false);
});

test("store update adds the card's grants to what was granted", () => {
  const s = storePayload([listing("i.on", { installed: "1.0.0", update: "1.1.0", permissions: ["enemies"] })]);
  const saved = { plugins: { "i.on": { enabled: true, granted: ["fight", "squad"] } }, pos: {}, open: {}, cfg: {} };
  storeHost(s, saved, true).h.storeAct("i.on", "update");
  assert.deepStrictEqual(saved.plugins["i.on"], { enabled: true, granted: ["fight", "squad", "enemies"] });
});

test("a store install that fails forgets the enable it saved", () => {
  const saved = { plugins: {}, pos: {}, open: {}, cfg: {} };
  const { h } = storeHost(storePayload([listing("a.one")]), saved, true);
  h.storeAct("a.one", "install");
  h.setStore(storePayload([listing("a.one", { busy: true })]));
  assert.ok(saved.plugins["a.one"], "kept while it installs");
  h.setStore(storePayload([listing("a.one", { error: "download failed" })]));
  assert.strictEqual(saved.plugins["a.one"], undefined);
  // One that lands keeps it.
  h.storeAct("a.one", "install");
  h.setStore(storePayload([listing("a.one", { installed: "1.0.0" })]));
  h.setStore(storePayload([listing("a.one", { installed: "1.0.0", error: "later refresh failed" })]));
  assert.deepStrictEqual(saved.plugins["a.one"], { enabled: true, granted: ["fight"] });
});

test("accept: toggle names a window and carries small JSON data", () => {
  assert.ok(ph.accept({ axidps: 1, type: "toggle", window: "breakdown", data: { team: "enemy-a" } }));
  assert.ok(ph.accept({ axidps: 1, type: "toggle", window: "breakdown", data: null }));
  assert.ok(ph.accept({ axidps: 1, type: "toggle", window: "breakdown" }));
  assert.ok(!ph.accept({ axidps: 1, type: "toggle", window: 5, data: null }));
  assert.ok(!ph.accept({ axidps: 1, type: "toggle", window: "b", data: { s: "x".repeat(20000) } }));
});

// One plugin with a summary and a breakdown window (closed), and another plugin's window of the
// same id; setOpen and besideWin recorded.
function toggleHost() {
  const { h, state, ent } = feedHost();
  const opened = [];
  Object.assign(h.env, {
    setOpen: (w, on) => { if (on) state.closed.delete(w); else state.closed.add(w); opened.push([w.id, on]); },
    besideWin: (src, w) => [src.id === "sum" ? 500 : 0, 40],
    besideMeter: () => [7, 7],
  });
  const mk = (pid, wid, wkey) => {
    const e = ent(pid, ["enemies"]);
    e.win = { id: wid }; e.fullId = pid + "/" + wid; e.w = { id: wkey };
    return e;
  };
  const sum = mk("a.tb", "summary", "sum"), bd = mk("a.tb", "breakdown", "bd"), other = mk("z.other", "breakdown", "ot");
  state.closed.add(bd.w); state.closed.add(other.w);
  return { h, state, sum, bd, other, opened };
}
const toggle = (window, data) => ({ axidps: 1, type: "toggle", window, data });

test("toggle opens the plugin's own window beside the asking one, and tells it why", () => {
  const { h, sum, bd, other, opened } = toggleHost();
  h.env.saved().pos["a.tb/breakdown"] = [1, 1];
  h.handle(sum, toggle("breakdown", { team: "enemy-a" }));
  assert.deepStrictEqual(opened, [["bd", true]], "only its own plugin's window");
  assert.strictEqual(h.env.saved().pos["a.tb/breakdown"], undefined, "goes beside, not where it was dragged");
  assert.deepStrictEqual(bd.posted.filter(m => m.type === "opened"),
    [{ axidps: 1, type: "opened", from: "summary", data: { team: "enemy-a" } }]);
  assert.deepStrictEqual(h.at(bd)([1920, 1080], {}), [500, 40]);
  assert.strictEqual(other.posted.length, 0);
  // Other data while open: stays open, told again.
  h.handle(sum, toggle("breakdown", { team: "enemy-b" }));
  assert.deepStrictEqual(opened, [["bd", true]]);
  assert.deepStrictEqual(bd.posted.filter(m => m.type === "opened").pop().data, { team: "enemy-b" });
  // The same again closes it, and it is told it was let go.
  h.handle(sum, toggle("breakdown", { team: "enemy-b" }));
  assert.deepStrictEqual(opened, [["bd", true], ["bd", false]]);
  assert.deepStrictEqual(bd.posted.filter(m => m.type === "opened").pop(), { axidps: 1, type: "opened", from: null, data: null });
});

test("a window opened beside is placed again when its size changes", () => {
  const { h, sum, bd } = toggleHost();
  let renders = 0;
  h.env.renderAll = () => { renders++; };
  h.env.scheduleReport = () => {};
  Object.assign(bd, { size: [200, 900], sizeGate: () => 0, frame: { style: {} } });
  h.handle(sum, toggle("breakdown", { team: "enemy-a" }));
  const before = renders;
  // Told which team to show, it shrinks: its spot beside the asker is worked out again.
  h.handle(bd, { axidps: 1, type: "resize", w: 200, h: 300 });
  assert.ok(renders > before, "placed again");
  // A window nobody opened beside keeps its spot until the next redraw.
  Object.assign(sum, { size: [300, 30], sizeGate: () => 0, frame: { style: {} } });
  const after = renders;
  h.handle(sum, { axidps: 1, type: "resize", w: 300, h: 40 });
  assert.strictEqual(renders, after);
});

test("besideOf: the open window that opened this one, while it is open", () => {
  const { h, state, sum, bd } = toggleHost();
  assert.strictEqual(h.besideOf(bd), null);
  h.handle(sum, toggle("breakdown", null));
  assert.strictEqual(h.besideOf(bd), sum);
  state.closed.add(sum.w);
  assert.strictEqual(h.besideOf(bd), null);
});

test("close: a window closes itself, and one opened beside is let go", () => {
  const { h, sum, bd, opened } = toggleHost();
  assert.ok(ph.accept({ axidps: 1, type: "close" }));
  h.handle(sum, toggle("breakdown", { team: "enemy-a" }));
  h.handle(bd, { axidps: 1, type: "close" });
  assert.deepStrictEqual(opened, [["bd", true], ["bd", false]]);
  assert.strictEqual(h.besideOf(bd), null);
  assert.deepStrictEqual(bd.posted.filter(m => m.type === "opened").pop(), { axidps: 1, type: "opened", from: null, data: null });
  // The same click on the summary then opens it again, rather than "closing" it.
  h.handle(sum, toggle("breakdown", { team: "enemy-a" }));
  assert.deepStrictEqual(opened.at(-1), ["bd", true]);
  // Already closed, or a hub page: nothing.
  const n = opened.length;
  h.handle(bd, { axidps: 1, type: "close" });
  h.handle(bd, { axidps: 1, type: "close" });
  assert.strictEqual(opened.length, n + 1);
  sum.hub = true;
  h.handle(sum, { axidps: 1, type: "close" });
  assert.strictEqual(opened.length, n + 1);
});

test("closed by hand, a window opened beside lets go, and opened again goes to its own spot", () => {
  const { h, state, sum, bd, opened } = toggleHost();
  h.handle(sum, toggle("breakdown", { team: "enemy-a" }));
  assert.deepStrictEqual(h.at(bd)([1920, 1080], {}), [500, 40], "first opened beside its asker");
  // The player closes it (ui.js runs its window's closed() as it closes it), not the plugin.
  state.closed.add(bd.w);
  h.letGo(bd);
  assert.strictEqual(bd.beside, null);
  assert.deepStrictEqual(bd.posted.filter(m => m.type === "opened").pop(), { axidps: 1, type: "opened", from: null, data: null });
  // Opened again by hand (the hub's Windows tab) while its asker is still open: its own spot.
  state.closed.delete(bd.w);
  assert.strictEqual(h.besideOf(bd), null);
  assert.deepStrictEqual(h.at(bd)([1920, 1080], {}), [7, 7]);
  // Let go twice: told once.
  const n = bd.posted.length;
  h.letGo(bd);
  assert.strictEqual(bd.posted.length, n);
  // The asker's next click opens it beside again, rather than "closing" it.
  state.closed.add(bd.w);
  h.handle(sum, toggle("breakdown", { team: "enemy-a" }));
  assert.deepStrictEqual(opened.at(-1), ["bd", true]);
  assert.deepStrictEqual(h.at(bd)([1920, 1080], {}), [500, 40]);
});

test("a plugin window's closed() lets go of its asker", () => withFrames(() => {
  const p = plugin("x.y");
  const { h, defined } = hubHost([p], { plugins: { "x.y": { enabled: true, granted: ["fight"] } }, pos: {}, open: {}, cfg: {} });
  h.setList([p]);
  const ent = h.entries.find(e => e.fullId === "x.y/w");
  assert.strictEqual(typeof defined[0].closed, "function");
  ent.beside = { from: "a", fullId: "x.y/a", data: null, key: "null" };
  defined[0].closed();
  assert.strictEqual(ent.beside, null);
}));

test("toggle never reaches itself, a missing window or a hub page", () => {
  const { h, sum, bd, opened } = toggleHost();
  h.handle(sum, toggle("summary", null));
  h.handle(sum, toggle("nope", null));
  bd.hub = true;
  h.handle(sum, toggle("breakdown", null));
  assert.deepStrictEqual(opened, []);
  assert.strictEqual(bd.posted.length, 0);
});

test("a window opened beside hears why once it says hello", () => {
  const { h, sum, bd } = toggleHost();
  bd.hello = false;
  h.handle(sum, toggle("breakdown", { team: "squad" }));
  assert.strictEqual(bd.posted.filter(m => m.type === "opened").length, 0, "nothing before hello");
  h.env.look = () => ({});
  h.env.feed = () => ({});
  h.handle(bd, { axidps: 1, type: "hello" });
  assert.deepStrictEqual(bd.posted.filter(m => m.type === "opened"), [{ axidps: 1, type: "opened", from: "summary", data: { team: "squad" } }]);
});

test("a window opened beside goes back to its own spot once the asker is closed", () => {
  const { h, state, sum, bd } = toggleHost();
  h.handle(sum, toggle("breakdown", null));
  state.closed.add(sum.w);
  assert.deepStrictEqual(h.at(bd)([1920, 1080], {}), [7, 7]);
});

test("two windows that open each other still get a spot", () => {
  const { h, sum, bd } = toggleHost();
  // A real besideWin asks the asker's spot, which is the plugin's at() again.
  h.env.besideWin = (src) => { const e = h.entries.find(x => x.w === src); const [x, y] = h.at(e)([1920, 1080], {}); return [x + 100, y]; };
  h.handle(sum, toggle("breakdown", null));
  h.handle(bd, toggle("summary", null));
  assert.deepStrictEqual(h.at(sum)([1920, 1080], {}).length, 2);
  assert.deepStrictEqual(h.at(bd)([1920, 1080], {}).length, 2);
});

test("a toggle the window cap refuses changes nothing", () => {
  const { h, sum, bd, state } = toggleHost();
  h.env.setOpen = () => {}; // refused: stays closed
  h.env.saved().pos["a.tb/breakdown"] = [3, 4];
  h.handle(sum, toggle("breakdown", { team: "squad" }));
  assert.deepStrictEqual(h.env.saved().pos["a.tb/breakdown"], [3, 4]);
  assert.strictEqual(bd.beside, null);
  assert.strictEqual(bd.posted.filter(m => m.type === "opened").length, 0);
  assert.ok(state.closed.has(bd.w));
});

test("cursors permission text and gate", () => {
  assert.deepStrictEqual(ph.permissionLines({ permissions: ["cursors"] }), ["Changes your mouse cursor"]);
  assert.strictEqual(ph.host.hasCursors({ plugin: plugin("axidps.cursors", { bundled: true, permissions: ["cursors"] }) }), true);
  assert.strictEqual(ph.host.hasCursors({ plugin: plugin("x.cursors", { bundled: false, permissions: ["cursors"] }) }), false);
  assert.strictEqual(ph.host.hasCursors({ plugin: plugin("axidps.perf", { bundled: true, permissions: ["fight"] }) }), false);
});

test("cursors messages: pick, migrate and actions are checked", () => {
  const ok = c => ph.accept({ axidps: 1, type: "cursors", ...c });
  assert.strictEqual(ok({ pick: { set: "game", colour: null, size: 48 } }), true);
  assert.strictEqual(ok({ pick: { set: "p.x", colour: "white", size: 64 } }), true);
  assert.strictEqual(ok({ pick: { set: "", colour: null, size: 48 } }), false);
  assert.strictEqual(ok({ pick: { set: "x".repeat(201), colour: null, size: 48 } }), false);
  assert.strictEqual(ok({ pick: { set: "a", colour: 5, size: 48 } }), false);
  assert.strictEqual(ok({ pick: { set: "a", colour: null, size: "48" } }), false);
  assert.strictEqual(ok({ pick: { set: "a", colour: null, size: NaN } }), false);
  assert.strictEqual(ok({ pick: { set: "a", colour: null, size: Infinity } }), false);
  assert.strictEqual(ok({ pick: { set: "a", colour: null, size: 48 }, action: "import" }), false);
  assert.strictEqual(ok({ migrate: {} }), true);
  assert.strictEqual(ok({ migrate: [1] }), false);
  assert.strictEqual(ok({ migrate: { a: "x".repeat(17000) } }), false);
  for (const a of ["import", "open", "refresh", "add", "more"]) assert.strictEqual(ok({ action: a }), true);
  assert.strictEqual(ok({ action: "nope" }), false);
  assert.strictEqual(ok({ preview: "Attack" }), true);
  assert.strictEqual(ok({ preview: null }), true);
  assert.strictEqual(ok({ preview: 5 }), false);
  assert.strictEqual(ok({ preview: "x".repeat(41) }), false);
  assert.strictEqual(ok({ rename: { set: "folder:A", name: "B" } }), true);
  assert.strictEqual(ok({ rename: { set: "p.x", name: "B" } }), false, "only folder sets");
  assert.strictEqual(ok({ rename: { set: "folder:A", name: "" } }), false);
  assert.strictEqual(ok({ rename: { set: "folder:A", name: 5 } }), false);
  assert.strictEqual(ok({ rename: { set: "folder:A", name: "B" }, action: "add" }), false);
  assert.strictEqual(ok({}), false);
  assert.strictEqual(ok({ choices: {} }), false);
});

test("cursors: more opens the store; a pick goes to the host", () => {
  const { h, ent } = feedHost();
  const sent = [], opened = [];
  h.env.toHost = t => sent.push(t);
  h.env.openStore = s => opened.push(s);
  const real = ent("axidps.cursors", ["cursors"]); real.plugin.bundled = true;
  h.handle(real, { axidps: 1, type: "cursors", action: "more" });
  assert.deepStrictEqual(opened, ["cursors"]);
  assert.strictEqual(sent.length, 0);
  h.handle(real, { axidps: 1, type: "cursors", pick: { set: "game", colour: null, size: 48 } });
  assert.deepStrictEqual(JSON.parse(sent[0]), { cursors: { pick: { set: "game", colour: null, size: 48 } } });
  h.handle(real, { axidps: 1, type: "cursors", action: "add" });
  assert.deepStrictEqual(JSON.parse(sent[1]), { cursors: { action: "add" } });
  // Only set, colour and size go on; anything else in the pick stays behind.
  h.handle(real, { axidps: 1, type: "cursors", pick: { set: "p.x", colour: "white", size: 64, extra: [1, 2], file: "../x" } });
  assert.deepStrictEqual(JSON.parse(sent[2]), { cursors: { pick: { set: "p.x", colour: "white", size: 64 } } });
  h.handle(real, { axidps: 1, type: "cursors", rename: { set: "folder:A", name: "B", extra: 1 } });
  assert.deepStrictEqual(JSON.parse(sent[3]), { cursors: { rename: { set: "folder:A", name: "B" } } });
  h.handle(real, { axidps: 1, type: "cursors", preview: "Attack" });
  assert.deepStrictEqual(JSON.parse(sent[4]), { cursors: { preview: "Attack" } });
});

test("cursors: only a bundled plugin naming the permission reaches the host", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(t);
  const player = ent("x.cursors", ["cursors"]);
  const real = ent("axidps.cursors", ["cursors"]); real.plugin.bundled = true;
  h.handle(player, { axidps: 1, type: "cursors", action: "import" });
  assert.strictEqual(sent.length, 1);
  assert.match(sent[0], /only for built-in plugins/);
  h.handle(real, { axidps: 1, type: "cursors", pick: { set: "p.x", colour: null, size: 48 } });
  assert.deepStrictEqual(JSON.parse(sent[1]), { cursors: { pick: { set: "p.x", colour: null, size: 48 } } });
  h.handle(real, { axidps: 1, type: "cursors", action: "open" });
  assert.deepStrictEqual(JSON.parse(sent[2]), { cursors: { action: "open" } });
});

test("cursorsState reaches only frames with the permission, and frames that load later", () => {
  const { h, ent } = feedHost();
  const real = ent("axidps.cursors", ["cursors"]); real.plugin.bundled = true;
  const other = ent("axidps.perf", ["fight-live"]); other.plugin.bundled = true;
  const player = ent("x.cursors", ["cursors"]);
  h.cursorsState({ files: [], game: [] });
  assert.deepStrictEqual(real.posted.filter(m => m.type === "cursors").map(m => m.state), [{ files: [], game: [] }]);
  assert.strictEqual(other.posted.some(m => m.type === "cursors"), false);
  assert.strictEqual(player.posted.some(m => m.type === "cursors"), false);
  // A frame that says hello afterwards gets the last state.
  const late = ent("axidps.cursors", ["cursors"]); late.plugin.bundled = true;
  late.hello = false;
  h.env.toHost = () => {};
  h.handle(late, { axidps: 1, type: "hello" });
  assert.deepStrictEqual(late.posted.filter(m => m.type === "cursors").map(m => m.state), [{ files: [], game: [] }]);
  // A report goes to the frames open now, not again to one that loads later.
  h.cursorsState({ sets: [], report: { added: "folder:A" } });
  assert.deepStrictEqual(real.posted.filter(m => m.type === "cursors").pop().state, { sets: [], report: { added: "folder:A" } });
  const later = ent("axidps.cursors", ["cursors"]); later.plugin.bundled = true;
  later.hello = false;
  h.handle(later, { axidps: 1, type: "hello" });
  assert.deepStrictEqual(later.posted.filter(m => m.type === "cursors").map(m => m.state), [{ sets: [], report: null }]);
});

test("cursors: dropping the plugin's last frame turns the replacements off", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(t);
  h.env.removeWindow = () => {};
  const real = ent("axidps.cursors", ["cursors"]); real.plugin.bundled = true;
  h.handle(real, { axidps: 1, type: "cursors", pick: { set: "p.x", colour: null, size: 48 } });
  h.drop(real);
  assert.deepStrictEqual(JSON.parse(sent[sent.length - 1]), { cursors: { pick: { set: "game", colour: null, size: 48 } } });
  // A plugin that never set any sends nothing.
  const other = ent("axidps.perf", ["fight-live"]); other.plugin.bundled = true;
  const n = sent.length;
  h.drop(other);
  assert.strictEqual(sent.length, n);
});

test("hotkeyBindings: the player's keys, else free defaults, one hotkey per key", () => {
  const a = plugin("a.a", {hotkeys: [{id: "go", name: "Go", default: "F7"}, {id: "stop", name: "Stop", default: "F8"}]});
  const b = plugin("b.b", {hotkeys: [{id: "x", name: "X", default: "F7"}, {id: "bad id", name: "n"}, {id: "y"}]});
  const none = ph.hotkeyBindings([a, b], {});
  const plugins = x => x.rows.filter(r => !r.own);
  assert.deepStrictEqual(none.rows.filter(r => r.own).map(r => [r.fullId, r.key]),
    [["axidps:hub", "Shift+Alt+M"], ["axidps:hide", "Shift+Alt+H"], ["axidps:edit", "Shift+Alt+L"]], "axidps's own keys first");
  assert.deepStrictEqual(plugins(none).map(r => [r.fullId, r.key]), [["a.a/go", "F7"], ["a.a/stop", "F8"], ["b.b/x", ""]],
    "a taken default stays unbound; bad hotkeys are skipped");
  const mine = ph.hotkeyBindings([a, b], {hotkeys: {"a.a/go": "", "b.b/x": "F8"}});
  assert.deepStrictEqual(plugins(mine).map(r => [r.fullId, r.key]), [["a.a/go", ""], ["a.a/stop", ""], ["b.b/x", "F8"]],
    "the player's choice beats a default");
  assert.strictEqual(mine.byKey.F8.fullId, "b.b/x");
  assert.deepStrictEqual(plugins(ph.hotkeyBindings([a, b], {}, p => p.id === "b.b")).map(r => r.key), ["F7"], "only plugins that run");
  // A plugin defaulting to the hub's key stays unbound while the hub has it; moved, the key is free.
  const c = plugin("c.c", {hotkeys: [{id: "m", name: "M", default: "Shift+Alt+M"}]});
  assert.strictEqual(plugins(ph.hotkeyBindings([c], {})).map(r => r.key)[0], "");
  const moved = ph.hotkeyBindings([c], {hotkeys: {"axidps:hub": "F9"}});
  assert.deepStrictEqual(moved.rows.map(r => r.key), ["F9", "Shift+Alt+H", "Shift+Alt+L", "Shift+Alt+M"]);
});

test("own keys: the host gets them apart from the plugins', and the hub's key is never left without one", () => {
  const { h, ent } = feedHost();
  const saved = h.env.saved();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  h.env.renderAll = () => {};
  h.env.hosted = false;
  h.list = [plugin("a.a", {preview: true, hotkeys: [{id: "go", name: "Go", default: "F7"}]})];
  const a = ent("a.a", []);
  h.sendHotkeys();
  assert.deepStrictEqual(sent.splice(0), [{hotkeys: {keys: ["F7"], pass: [], capture: false}}], "the defaults aren't sent");
  // The move key onto F7: the plugin loses it, and the host hears both.
  h.bindStart("axidps:edit");
  sent.splice(0);
  h.hotkeySet("F7");
  assert.deepStrictEqual(saved.hotkeys, {"a.a/go": "", "axidps:edit": "F7"});
  assert.deepStrictEqual(sent.splice(0), [{hotkeys: {keys: [], pass: [], capture: true}},
    {ownKeys: {hub: "Shift+Alt+M", hide: "Shift+Alt+H", edit: "F7"}}, {hotkeys: {keys: [], pass: [], capture: false}}]);
  h.hotkey("F7");
  assert.deepStrictEqual(a.posted.filter(m => m.type === "hotkey"), [], "an own key's press isn't a plugin's");
  // Hide cleared; the hub can't be cleared, nor its key given away.
  h.bind("axidps:hide", "");
  h.bind("axidps:hub", "");
  h.bind("a.a/go", "Shift+Alt+M");
  assert.deepStrictEqual(saved.hotkeys, {"a.a/go": "", "axidps:edit": "F7", "axidps:hide": ""});
  assert.deepStrictEqual(sent.pop(), {ownKeys: {hub: "Shift+Alt+M", hide: "", edit: "F7"}});
  // The hub moves to F2; Alt+Shift+M is then free for a plugin.
  h.bind("axidps:hub", "F2");
  h.bind("a.a/go", "Shift+Alt+M");
  assert.deepStrictEqual(sent.splice(0), [{ownKeys: {hub: "F2", hide: "", edit: "F7"}},
    {hotkeys: {keys: ["Shift+Alt+M"], pass: [], capture: false}}]);
  clearTimeout(h.bindTimer);
});

test("hotkeys: the host gets the keys, a press reaches only its plugin, binding takes the key over", () => {
  const { h, ent } = feedHost();
  const saved = h.env.saved();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  h.env.renderAll = () => {};
  h.env.hosted = false;
  h.list = [plugin("a.a", {preview: true, hotkeys: [{id: "go", name: "Go", default: "F7"}]}),
    plugin("b.b", {preview: true, hotkeys: [{id: "x", name: "X"}]})];
  const a = ent("a.a", []), b = ent("b.b", []);
  h.sendHotkeys();
  assert.deepStrictEqual(sent.pop(), {hotkeys: {keys: ["F7"], pass: [], capture: false}});
  h.sendHotkeys();
  assert.strictEqual(sent.length, 0, "unchanged: not sent again");
  h.hotkey("F7");
  h.hotkey("F9");
  assert.deepStrictEqual(a.posted.filter(m => m.type === "hotkey").map(m => m.hotkey), [{id: "go"}]);
  assert.deepStrictEqual(kinds(b), []);
  // Bind b's hotkey to F7: the hub waits, the DLL sends the key, a loses it.
  h.bindStart("b.b/x");
  assert.deepStrictEqual(sent.pop(), {hotkeys: {keys: ["F7"], pass: [], capture: true}});
  assert.deepStrictEqual(h.hotkeySet("F7"), {taken: h.bindings().rows.find(r => r.fullId === "a.a/go").name, key: "F7"});
  assert.deepStrictEqual(saved.hotkeys, {"a.a/go": "", "b.b/x": "F7"});
  assert.deepStrictEqual(sent.pop(), {hotkeys: {keys: ["F7"], pass: [], capture: false}});
  h.hotkey("F7");
  assert.deepStrictEqual(kinds(b), ["hotkey"]);
  // Esc while waiting changes nothing.
  h.bindStart("a.a/go");
  h.hotkeySet(null);
  assert.strictEqual(saved.hotkeys["a.a/go"], "");
  assert.strictEqual(h.hotkeySet("F2"), null);
  assert.strictEqual(saved.hotkeys["a.a/go"], "", "a key after the wait ended is ignored");
  // Delete (or Backspace) while waiting clears the hotkey; the hub's own key keeps one.
  h.bindStart("b.b/x");
  assert.strictEqual(h.hotkeySet("Delete"), null);
  assert.strictEqual(saved.hotkeys["b.b/x"], "");
  h.bindStart("b.b/x");
  h.hotkeySet("F7");
  h.bindStart("b.b/x");
  h.hotkeySet("Backspace");
  assert.strictEqual(saved.hotkeys["b.b/x"], "");
  h.bindStart("axidps:hub");
  assert.deepStrictEqual(h.hotkeySet("Delete"), {keep: true});
  assert.ok(h.bindings().rows.find(r => r.fullId === "axidps:hub").key, "the hub's key stays");
  // The hub's key can't be given to another hotkey.
  const hubKey = h.bindings().rows.find(r => r.fullId === "axidps:hub").key;
  h.bindStart("b.b/x");
  assert.deepStrictEqual(h.hotkeySet(hubKey), {hubKey});
  assert.strictEqual(saved.hotkeys["b.b/x"], "");
  clearTimeout(h.bindTimer);
});

// A host whose sent hotkeys messages are collected; list: the plugins (previewed, so they run).
function passHost(list) {
  const { h } = feedHost();
  const sent = [];
  h.env.toHost = t => { const m = JSON.parse(t); if (m.hotkeys) sent.push(m.hotkeys); };
  h.env.renderAll = () => {};
  h.env.hosted = false;
  h.list = list;
  return { h, sent, saved: h.env.saved() };
}

test("pass_only_when_every_binding_passes", () => {
  // B holds F (listed first), so A's interact stays unbound and F is B's plain hotkey.
  const b = plugin("b.b", {preview: true, hotkeys: [{id: "x", name: "X", default: "F"}]});
  const a = plugin("a.a", {preview: true, hotkeys: [{id: "interact", name: "Interact", default: "F", passThrough: true}]});
  const { h, sent } = passHost([b, a]);
  h.sendHotkeys();
  assert.deepStrictEqual(sent.pop(), {keys: ["F"], pass: [], capture: false});
  const rows = h.bindings().rows.filter(r => !r.own);
  assert.deepStrictEqual(rows.map(r => [r.fullId, r.key, r.pass]), [["b.b/x", "F", false], ["a.a/interact", "", true]]);
  // B disabled: A gets F, and F passes.
  b.preview = false;
  h.sendHotkeys();
  assert.deepStrictEqual(sent.pop(), {keys: ["F"], pass: ["F"], capture: false});
  assert.strictEqual(h.bindings().byKey.F.pass, true);
});

test("rebound_pass_key_keeps_pass", () => {
  const a = plugin("a.a", {preview: true, hotkeys: [{id: "interact", name: "Interact", default: "F", passThrough: true}]});
  const { h, sent, saved } = passHost([a]);
  saved.hotkeys = {"a.a/interact": "Ctrl+K"};
  h.sendHotkeys();
  const m = sent.pop();
  assert.deepStrictEqual(m, {keys: ["Ctrl+K"], pass: ["Ctrl+K"], capture: false});
  assert.ok(!m.keys.includes("F") && !m.pass.includes("F"));
});

test("toast, sound and copy: checked, rate-limited per plugin, and switched off by the player", () => {
  const { h, ent } = feedHost();
  const saved = h.env.saved();
  const toasts = [], sent = [];
  h.env.toast = t => toasts.push(t);
  h.env.toHost = t => sent.push(JSON.parse(t));
  h.notifyAt = new Map();
  h.copying = new Map();
  const a = ent("a.a", []);
  a.plugin.name = "Timer";
  const msg = (type, o) => Object.assign({ axidps: 1, type }, o);
  assert.ok(!ph.accept(msg("toast", { text: "x".repeat(141) })));
  assert.ok(!ph.accept(msg("toast", { text: "hi", kind: "system" })));
  assert.ok(!ph.accept(msg("toast", { text: "  " })));
  assert.ok(ph.accept(msg("toast", { text: "hi", kind: "good" })));
  assert.ok(!ph.accept(msg("copy", { n: 1, text: "x".repeat(4097) })));
  h.handle(a, msg("toast", { text: " Pull in 10 ", kind: "good" }));
  h.handle(a, msg("toast", { text: "again" }));
  assert.deepStrictEqual(toasts, [{ plugin: "Timer", text: "Pull in 10", kind: "good" }], "a second one within 2 s is dropped");
  h.handle(a, msg("sound", { name: "ping" }));
  assert.deepStrictEqual(sent.pop(), { sound: { plugin: "a.a", name: "ping", volume: 60 } });
  saved.pluginSounds = false;
  h.notifyAt = new Map();
  h.handle(a, msg("sound", { name: "ping" }));
  saved.pluginNotices = false;
  h.handle(a, msg("toast", { text: "off" }));
  assert.strictEqual(sent.length, 0);
  assert.strictEqual(toasts.length, 1);
  // A copy goes to the host and its answer back to the frame that asked.
  h.handle(a, msg("copy", { n: 7, text: "hello" }));
  const ask = sent.pop().clipboard;
  assert.strictEqual(ask.text, "hello");
  h.copied(ask.n, true);
  h.copied(ask.n, true);
  assert.deepStrictEqual(a.posted.filter(m => m.type === "copied").map(m => [m.n, m.ok]), [[7, true]]);
  h.handle(a, msg("copy", { n: 8, text: "too soon" }));
  assert.deepStrictEqual(a.posted.filter(m => m.type === "copied").map(m => [m.n, m.ok]), [[7, true], [8, false]]);
});

test("toast and sound: dropped while the player is in a fight", () => {
  const { h, ent } = feedHost();
  const toasts = [], sent = [];
  h.env.toast = t => toasts.push(t);
  h.env.toHost = t => sent.push(JSON.parse(t));
  h.notifyAt = new Map();
  const a = ent("a.a", []);
  const msg = (type, o) => Object.assign({ axidps: 1, type }, o);
  h.fight({ state: "fight", past: null });
  h.handle(a, msg("toast", { text: "Stability down" }));
  h.handle(a, msg("sound", { name: "alert" }));
  assert.strictEqual(toasts.length + sent.length, 0);
  h.fight({ state: "last", past: 12 });
  h.handle(a, msg("toast", { text: "still fighting" }));
  assert.strictEqual(toasts.length, 0, "looking back at an old fight doesn't end this one");
  h.fight({ state: "last", past: null });
  h.handle(a, msg("toast", { text: "Upload finished" }));
  h.handle(a, msg("sound", { name: "done" }));
  assert.deepStrictEqual(toasts.map(t => t.text), ["Upload finished"]);
  assert.strictEqual(sent.length, 1);
});

test("toast: follows around.fight.active over the meter's state (guard and siege fire isn't fighting)", () => {
  const { h, ent } = feedHost();
  const toasts = [];
  h.env.toast = t => toasts.push(t);
  h.notifyAt = new Map();
  const a = ent("a.a", []);
  const msg = (type, o) => Object.assign({ axidps: 1, type }, o);
  h.fight({ state: "fight", past: null, around: { fight: { active: true } } });
  h.handle(a, msg("toast", { text: "held" }));
  assert.strictEqual(toasts.length, 0);
  h.fight({ state: "fight", past: null, around: { fight: { active: false } } });
  h.handle(a, msg("toast", { text: "shown" }));
  assert.deepStrictEqual(toasts.map(t => t.text), ["shown"]);
});

test("channels: only between plugins that both name the channel, rate-limited, shown on the card", () => {
  const { h, ent } = feedHost();
  h.channelAt = new Map();
  const a = ent("a.a", []), a2 = ent("a.a", []), b = ent("b.b", []), c = ent("c.c", []);
  a.plugin.channels = a2.plugin.channels = ["raid.timers"];
  b.plugin.channels = ["raid.timers", "other"];
  c.plugin.channels = ["other"];
  const msg = o => Object.assign({ axidps: 1, type: "channel" }, o);
  assert.ok(!ph.accept(msg({ channel: "No Caps", data: 1 })));
  assert.ok(ph.accept(msg({ channel: "raid.timers", data: { pull: 10 } })));
  h.handle(a, msg({ channel: "raid.timers", data: { pull: 10 } }));
  const got = e => e.posted.filter(m => m.type === "channel");
  assert.deepStrictEqual(got(b).map(m => [m.channel, m.from, m.data]), [["raid.timers", "a.a", { pull: 10 }]]);
  assert.strictEqual(got(a2).length, 1, "the sender's other windows hear it");
  assert.strictEqual(got(a).length, 0, "not back to the sender");
  assert.strictEqual(got(c).length, 0, "not to a plugin that doesn't name it");
  h.handle(a, msg({ channel: "other", data: 1 }));
  assert.strictEqual(got(c).length, 0, "not on a channel the sender doesn't name");
  for (let i = 0; i < 30; i++) h.handle(a, msg({ channel: "raid.timers", data: i }));
  assert.strictEqual(got(b).length, 20, "20 a second at most");
  const p = plugin("x.y", { channels: ["raid.timers"] });
  assert.ok(ph.grantsOf(p).includes("chan:raid.timers"));
  assert.ok(ph.permissionLines(p).includes("Shares messages with other plugins on raid.timers"));
});

test("gw2api: a token ask goes to the host only with the permission, and the answer back to its frame", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  h.tokens = new Map();
  const a = ent("a.a", ["gw2api"]), b = ent("b.b", ["fight-live"]);
  const msg = { axidps: 1, type: "gw2token", n: 5 };
  assert.ok(ph.accept(msg));
  h.handle(b, msg);
  assert.deepStrictEqual(b.posted.filter(m => m.type === "gw2token").map(m => m.error), ["no gw2api permission"]);
  assert.strictEqual(sent.length, 0);
  h.handle(a, msg);
  const ask = sent.pop().gw2api.token;
  assert.strictEqual(ask.plugin, "a.a");
  h.gw2token(ask.n, { token: "SUB", permissions: ["account"], expires: "x" }, null);
  assert.deepStrictEqual(a.posted.filter(m => m.type === "gw2token").map(m => [m.n, m.token.token]), [[5, "SUB"]]);
  const p = plugin("x.y", { permissions: ["gw2api"], gw2api: ["account", "wallet", "bogus"] });
  assert.deepStrictEqual(ph.apiScopesOf(p), ["account", "wallet"]);
  assert.ok(ph.grantsOf(p).includes("gw2:wallet"));
  assert.ok(ph.permissionLines(p).includes("GW2 API: account, wallet"));
});

// A plugin with a pop-up window (hidden) and a normal one; setPopup recorded.
function popupHost() {
  const { h, state, ent } = feedHost();
  const shown = [];
  const st = { on: true, shown: false };
  Object.assign(h.env, { setPopup: (w, on) => { st.shown = on; shown.push([w.id, on]); }, popupState: () => Object.assign({}, st) });
  h.notifyAt = new Map();
  const card = ent("a.dr", ["combat", "game"]);
  card.win = { id: "card", popup: true }; card.fullId = "a.dr/card"; card.w = { id: "card" };
  const last = ent("a.dr", ["combat", "game"]);
  last.win = { id: "last" }; last.fullId = "a.dr/last"; last.w = { id: "last" };
  state.closed.add(card.w); state.closed.add(last.w);
  return { h, state, card, last, shown, st };
}

test("popup_show_hide: a pop-up shows and hides itself", () => {
  assert.ok(ph.accept({ axidps: 1, type: "show" }));
  assert.ok(ph.accept({ axidps: 1, type: "hide" }));
  const { h, card, shown } = popupHost();
  h.handle(card, { axidps: 1, type: "show" });
  h.handle(card, { axidps: 1, type: "hide" });
  assert.deepStrictEqual(shown, [["card", true], ["card", false]]);
});

test("show_ignored_on_normal_window: only a pop-up may show itself", () => {
  const { h, last, shown } = popupHost();
  const logs = [];
  h.env.toHost = s => logs.push(JSON.parse(s));
  h.handle(last, { axidps: 1, type: "show" });
  h.handle(last, { axidps: 1, type: "hide" });
  assert.deepStrictEqual(shown, []);
  assert.ok(logs.some(l => l.log && l.log.level === "warn" && /pop-up/.test(l.log.msg)), JSON.stringify(logs));
});

test("show_rate_limited: a show within a second waits for its turn; a hide cancels it", async () => {
  const { h, card, shown } = popupHost();
  h.handle(card, { axidps: 1, type: "show" });
  h.handle(card, { axidps: 1, type: "show" });
  h.handle(card, { axidps: 1, type: "hide" });
  assert.deepStrictEqual(shown, [["card", true], ["card", false]], "the waiting show is cancelled");
  // A show held back by the gate is applied once the second is up, not dropped.
  card.lastShow = Date.now() - 950;
  h.handle(card, { axidps: 1, type: "show" });
  assert.deepStrictEqual(shown.length, 2);
  await new Promise(r => setTimeout(r, 120));
  assert.deepStrictEqual(shown.at(-1), ["card", true]);
});

test("popup_fed_while_closed: a hidden pop-up still hears the game", () => {
  const { h, card, last } = popupHost();
  h.game({ map: 38, mode: "wvw", in_world: true });
  assert.ok(kinds(card).includes("game"), "pop-up fed while hidden");
  assert.ok(!kinds(last).includes("game"), "a closed normal window waits");
  assert.ok(h.fed(card));
  card.stalled = true;
  assert.ok(!h.fed(card), "not while it doesn't answer");
});

test("popup_hidden_while_hub_open: shown only when nothing covers the game", () => {
  const base = { shown: true, on: true, hub: false, editing: false, mapOpen: false };
  assert.strictEqual(ph.popupOpen(base), true);
  assert.strictEqual(ph.popupOpen(Object.assign({}, base, { hub: true })), false);
  assert.strictEqual(ph.popupOpen(Object.assign({}, base, { editing: true })), false);
  assert.strictEqual(ph.popupOpen(Object.assign({}, base, { mapOpen: true })), false);
  assert.strictEqual(ph.popupOpen(Object.assign({}, base, { on: false })), false, "switched off in the Windows tab");
  assert.strictEqual(ph.popupOpen(Object.assign({}, base, { shown: false })), false);
  // The hub closing again brings it back without a new show: `shown` is the plugin's own state.
  assert.strictEqual(ph.popupOpen(base), true);
});

test("popup_place: a pop-up places itself, kept on screen; null puts it back", () => {
  assert.ok(ph.accept({ axidps: 1, type: "place", x: 10, y: 20 }));
  assert.ok(ph.accept({ axidps: 1, type: "place", x: null, y: null }));
  assert.ok(!ph.accept({ axidps: 1, type: "place", x: "1", y: 2 }));
  assert.ok(!ph.accept({ axidps: 1, type: "place", x: 1 }));
  const { h, card, last } = popupHost();
  let renders = 0;
  h.env.renderAll = () => renders++;
  const logs = [];
  h.env.toHost = s => logs.push(JSON.parse(s));
  h.handle(card, { axidps: 1, type: "place", x: 1200, y: 40 });
  assert.deepStrictEqual(card.popPos, [1200, 40]);
  assert.strictEqual(renders, 1);
  h.handle(card, { axidps: 1, type: "place", x: 1200, y: 40 });
  assert.strictEqual(renders, 1, "the same place again: no redraw");
  h.handle(card, { axidps: 1, type: "place", x: null, y: null });
  assert.strictEqual(card.popPos, null);
  h.handle(last, { axidps: 1, type: "place", x: 5, y: 5 });
  assert.ok(!last.popPos, "only a pop-up places itself");
  assert.ok(logs.some(l => l.log && l.log.level === "warn" && /pop-up/.test(l.log.msg)));
  const el = { offsetWidth: 200, offsetHeight: 100 };
  assert.deepStrictEqual(ph.popupPlaced([1200, 40], [2560, 1440], el), [1200, 40]);
  assert.deepStrictEqual(ph.popupPlaced([2500, -9], [2560, 1440], el), [2360, 0], "kept whole on screen");
  assert.deepStrictEqual(ph.popupPlaced(null, [2560, 1440], { offsetWidth: 900 }), [830, 216], "popupAt without a place");
});

test("popupAt: centred, its top 15% down", () => {
  assert.deepStrictEqual(ph.popupAt([2560, 1440], { offsetWidth: 900 }), [830, 216]);
  assert.deepStrictEqual(ph.popupAt([800, 600], { offsetWidth: 1000 }), [0, 90], "never off the left edge");
});

test("popup_state: a pop-up hears whether it shows and whether the player allows it", () => {
  const { h, card, st } = popupHost();
  h.handle(card, { axidps: 1, type: "show" });
  assert.deepStrictEqual(card.posted.filter(m => m.type === "popup").pop(), { axidps: 1, type: "popup", on: true, shown: true });
  st.on = false;
  h.popupChanged(card.w);
  assert.deepStrictEqual(card.posted.filter(m => m.type === "popup").pop(), { axidps: 1, type: "popup", on: false, shown: true });
});

test("popup_reset_on_load: a pop-up's frame loading again starts hidden", () => {
  const { h, card, shown } = popupHost();
  h.handle(card, { axidps: 1, type: "show" });
  card.helloAt = 0;
  h.handle(card, { axidps: 1, type: "hello" });
  assert.deepStrictEqual(shown.at(-1), ["card", false]);
  assert.strictEqual(card.posted.filter(m => m.type === "popup").pop().shown, false);
});

test("popups take no place in the beside-meter chain", () => {
  const { h } = fakeHost([], { plugins: {}, pos: {}, open: {}, cfg: {} });
  let after = null;
  h.env = Object.assign(h.env || {}, { besideMeter: a => { after = a; return [0, 0]; } });
  h.want = [{ fullId: "a/card", alias: "p1", win: { popup: true } }, { fullId: "a/last", alias: "p2", win: {} }];
  h.defaultAt({ fullId: "a/last", win: {} })([1920, 1080]);
  assert.deepStrictEqual(after, ["support"]);
});

test("world plugins are fed while closed, so their markers follow the squad", () => {
  const { h, state, ent } = feedHost();
  const marks = ent("a.marks", ["world", "squad"]), plain = ent("b.plain", ["squad"]);
  state.closed.add(marks.w); state.closed.add(plain.w);
  assert.ok(h.fed(marks), "a world plugin's closed window is fed");
  assert.ok(!h.fed(plain), "any other closed window waits");
});

test("a pop-up's window.close only hides it", () => {
  const { h, card, shown, state } = popupHost();
  let closed = 0;
  h.env.setOpen = () => { closed++; };
  h.handle(card, { axidps: 1, type: "show" });
  h.handle(card, { axidps: 1, type: "close" });
  assert.deepStrictEqual(shown.at(-1), ["card", false]);
  assert.strictEqual(closed, 0, "not switched off");
});

test("sideloaded: a player plugin loaded with a developer pass", () => {
  assert.strictEqual(ph.sideloaded(plugin("x.y", { trust: "dev" })), true);
  assert.strictEqual(ph.sideloaded(plugin("x.y", { trust: "verified" })), false);
  assert.strictEqual(ph.sideloaded(plugin("x.y", { trust: "dev", bundled: true })), false);
  assert.strictEqual(ph.sideloaded(null), false);
});

test("a sideloaded plugin's window is marked dev, a verified one's isn't", () => withFrames(() => {
  const mk = trust => {
    const p = plugin("x.y", { trust });
    const { h } = hubHost([p], { plugins: { "x.y": { enabled: true, granted: ["fight"] } }, pos: {}, open: {}, cfg: {} });
    const cls = new Set();
    h.env.defineWindow = () => ({ el: { querySelector: () => null, classList: { toggle: (c, on) => on ? cls.add(c) : cls.delete(c) } } });
    h.setList([p]);
    return cls;
  };
  assert.ok(mk("dev").has("dev"));
  assert.ok(!mk("verified").has("dev"));
}));

test("hubStatus: a sideloaded hub page says so, under trouble", () => {
  const ent = { stalled: false, status: { text: "ready", live: true }, badge: { count: 0, last: [] },
    plugin: { trust: "dev", bundled: false } };
  assert.deepStrictEqual(ph.hubStatus(ent, false),
    { text: "Sideloaded with a developer pass · ready", bad: false, dev: true, tip: "" });
  assert.strictEqual(ph.hubStatus(Object.assign({}, ent, { stalled: true }), false).text, "Not responding");
});

test("files: asks go to the host only with the permission, with the plugin and network, and answers reach only the asker", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  const a = ent("a.a", ["files"]), b = ent("b.b", ["files"]), c = ent("c.c", ["fight-live"]);
  a.plugin.network = ["github.com"];
  const msg = o => Object.assign({ axidps: 1, type: "files", n: 3, op: "list", path: "" }, o);
  assert.ok(ph.accept(msg()));
  assert.ok(!ph.accept(msg({ op: "bogus" })));
  h.handle(c, msg());
  assert.deepStrictEqual(c.posted.filter(m => m.type === "files").map(m => m.error), ["no files permission"]);
  assert.strictEqual(sent.length, 0);
  h.handle(a, msg({ op: "download", url: "https://github.com/x.zip", path: "x.zip" }));
  h.handle(b, msg());
  const ask = sent[0].files, other = sent[1].files;
  assert.deepStrictEqual([ask.plugin, ask.op, ask.network, ask.url, ask.path], ["a.a", "download", ["github.com"], "https://github.com/x.zip", "x.zip"]);
  h.filesProgress(ask.n, 5, 10);
  h.files(ask.n, { path: "x.zip" }, null);
  h.files(ask.n, { path: "again" }, null);
  assert.deepStrictEqual(a.posted.filter(m => m.type === "files").map(m => m.progress || m.ok || m.error), [[5, 10], { path: "x.zip" }]);
  assert.strictEqual(b.posted.filter(m => m.type === "files").length, 0);
  h.files(other.n, null, "not found");
  assert.deepStrictEqual(b.posted.filter(m => m.type === "files").map(m => m.error), ["not found"]);
});

test("files: a write over 8 MB is refused in the page; base64 goes to the host", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  const a = ent("a.a", ["files"]);
  h.handle(a, { axidps: 1, type: "files", n: 1, op: "write", path: "big", data: "x".repeat(9 << 20) });
  assert.deepStrictEqual(a.posted.filter(m => m.type === "files").map(m => m.error), ["too big"]);
  assert.strictEqual(sent.length, 0);
  h.handle(a, { axidps: 1, type: "files", n: 2, op: "write", path: "s", data: "hi" });
  assert.strictEqual(sent[0].files.data, "aGk=");
});

test("files: a plugin filling its cap is told busy and doesn't evict another plugin's ask", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  const a = ent("a.a", ["files"]), b = ent("b.b", ["files"]);
  h.handle(b, { axidps: 1, type: "files", n: 1, op: "download", url: "https://github.com/x", path: "x" });
  const dl = sent[0].files;
  for (let i = 0; i < 64; i++) h.handle(a, { axidps: 1, type: "files", n: 100 + i, op: "stat", path: "p" });
  assert.strictEqual(sent.length, 65);
  h.handle(a, { axidps: 1, type: "files", n: 999, op: "stat", path: "p" });
  assert.deepStrictEqual(a.posted.filter(m => m.type === "files").map(m => [m.n, m.error]), [[999, "busy"]]);
  assert.strictEqual(sent.length, 65);
  h.files(dl.n, { name: "x" }, null);
  assert.deepStrictEqual(b.posted.filter(m => m.type === "files").map(m => m.ok), [{ name: "x" }]);
  h.files(sent[1].files.n, true, null);
  h.handle(a, { axidps: 1, type: "files", n: 1000, op: "stat", path: "p" });
  assert.strictEqual(sent.length, 66, "room again after an answer");
});

// World layers (axidps.world.layer): chunked sets, the permission, and answers to the asker only.
const layerMsg = o => Object.assign({ axidps: 1, type: "layer", n: 1, op: "set", name: "packs", map: 15 }, o);
const layerSent = sent => sent.filter(x => x.layer).map(x => x.layer);

test("layer: set_is_sent_in_chunks, begin to commit, none over 1 MB", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  const a = ent("a.a", ["world"]);
  const icons = Array.from({ length: 10000 }, (_, i) => ({ id: i + 1, pos: [i, 0, 1], texture: "packs/p.taco/data/a_long_texture_name_" + i + ".png" }));
  assert.ok(ph.accept(layerMsg({ icons })));
  h.handle(a, layerMsg({ icons, n: 7 }));
  const raw = sent.map(t => t);
  const l = layerSent(sent);
  assert.deepStrictEqual(l.map(x => x.op), ["begin", "icons", "icons", "icons", "commit"]);
  assert.deepStrictEqual(l.filter(x => x.op === "icons").map(x => x.items.length).reduce((s, x) => s + x, 0), 10000);
  assert.ok(l.every(x => !x.items || x.items.length <= 4096));
  assert.ok(sent.every(x => JSON.stringify(x).length < 1 << 20));
  assert.deepStrictEqual([l[0].plugin, l[0].name, l[0].map], ["a.a", "packs", 15]);
  assert.strictEqual(l[0].n, l[4].n);
  assert.strictEqual(l[4].plugin, "a.a");
  assert.ok(raw.length === 5);
});

test("layer: trails are split by count, points and size", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  const a = ent("a.a", ["world"]);
  const pts = k => Array.from({ length: k }, (_, i) => [i, 1, 2]);
  const trails = [1, 2, 3].map(id => ({ id, points: pts(30000) })).concat(Array.from({ length: 300 }, (_, i) => ({ id: 10 + i, file: "p/" + i + ".trl" })));
  h.handle(a, layerMsg({ trails }));
  const t = layerSent(sent).filter(x => x.op === "trails");
  assert.ok(t.every(x => x.items.length <= 256));
  assert.ok(t.every(x => x.items.reduce((s, y) => s + (y.points ? y.points.length : 0), 0) <= 65536));
  assert.ok(sent.every(x => JSON.stringify(x).length < 1 << 20));
  assert.strictEqual(t.reduce((s, x) => s + x.items.length, 0), 303);
  assert.ok(t.length >= 3);
});

test("layer: without world the frame gets the error and nothing reaches the host", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  const c = ent("c.c", ["fight-live"]);
  h.handle(c, layerMsg({ n: 4 }));
  h.handle(c, layerMsg({ n: 5, op: "hide", ids: [1] }));
  assert.deepStrictEqual(c.posted.filter(m => m.type === "layer").map(m => [m.n, m.error]), [[4, "no world permission"], [5, "no world permission"]]);
  assert.strictEqual(sent.length, 0);
});

test("layer: bad names, maps and shapes are answered in the page", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  const a = ent("a.a", ["world"]);
  for (const bad of [{ name: "Bad Name" }, { name: "" }, { name: "x".repeat(33) }, { icons: "x" }, { trails: {} }, { op: "bogus" }]) {
    assert.ok(!ph.accept(layerMsg(bad)), JSON.stringify(bad));
  }
  assert.ok(ph.accept(layerMsg({ name: "a-b_9" })));
  h.handle(a, layerMsg({ n: 2, map: 0 }));
  h.handle(a, layerMsg({ n: 3, map: 1.5 }));
  assert.deepStrictEqual(a.posted.filter(m => m.type === "layer").map(m => [m.n, typeof m.error]), [[2, "string"], [3, "string"]]);
  assert.strictEqual(sent.length, 0);
});

test("layer: the plugin id comes from the page's record, answers reach only the asker", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  const a = ent("a.a", ["world"]), b = ent("b.b", ["world"]);
  h.handle(a, layerMsg({ n: 11, plugin: "b.b" }));
  h.handle(b, layerMsg({ n: 11 }));
  const begins = layerSent(sent).filter(x => x.op === "begin");
  assert.deepStrictEqual(begins.map(x => x.plugin), ["a.a", "b.b"]);
  h.layer(begins[0].n, { icons: 2, trails: 0, points: 0, dropped: 0, missing: [] }, null);
  h.layer(begins[0].n, { icons: 9 }, null);
  h.layer(begins[1].n, null, "bad icon: pos");
  assert.deepStrictEqual(a.posted.filter(m => m.type === "layer").map(m => [m.n, m.ok && m.ok.icons]), [[11, 2]]);
  assert.deepStrictEqual(b.posted.filter(m => m.type === "layer").map(m => [m.n, m.error]), [[11, "bad icon: pos"]]);
});

test("layer: hide, show and clear are single fire-and-forget messages; a plugin over its cap is told busy", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  const a = ent("a.a", ["world"]);
  h.handle(a, layerMsg({ n: 50 }));
  sent.length = 0;
  h.handle(a, layerMsg({ n: 1, op: "hide", ids: [1, 2] }));
  h.handle(a, layerMsg({ n: 2, op: "show", ids: [1] }));
  assert.strictEqual(sent.length, 0, "held until the tick");
  h.flushLayerOps();
  h.handle(a, layerMsg({ n: 3, op: "clear" }));
  h.flushLayerOps();
  assert.deepStrictEqual(layerSent(sent).map(x => [x.op, x.plugin, x.name, x.ids]),
    [["hide", "a.a", "packs", [2]], ["show", "a.a", "packs", [1]], ["clear", "a.a", "packs", undefined]]);
  assert.strictEqual(a.posted.filter(m => m.type === "layer").length, 0);
  sent.length = 0;
  for (let i = 0; i < 15; i++) h.handle(a, layerMsg({ n: 100 + i }));
  h.handle(a, layerMsg({ n: 999 }));
  assert.deepStrictEqual(a.posted.filter(m => m.type === "layer").map(m => [m.n, m.error]), [[999, "busy"]]);
});

test("layer: a plugin's last frame going away drops its layers", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  h.env.removeWindow = () => {};
  const a = ent("a.a", ["world"]), a2 = ent("a.a", ["world"]);
  h.handle(a, layerMsg({}));
  sent.length = 0;
  h.drop(a);
  assert.strictEqual(layerSent(sent).length, 0, "another window of the plugin is still there");
  h.drop(a2);
  assert.deepStrictEqual(layerSent(sent), [{ op: "drop", plugin: "a.a" }]);
});

test("layer: a loop of hide() is one message a tick; clear supersedes; a set flushes its layer first", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  const a = ent("a.a", ["world"]);
  h.handle(a, layerMsg({ n: 50 }));
  sent.length = 0;
  for (let i = 0; i < 5000; i++) h.handle(a, layerMsg({ n: i, op: "hide", ids: [i] }));
  h.handle(a, layerMsg({ op: "show", ids: [7, 8] }));
  assert.strictEqual(sent.length, 0);
  h.flushLayerOps();
  const l = layerSent(sent);
  assert.deepStrictEqual(l.map(x => x.op), ["hide", "show"]);
  assert.strictEqual(l[0].ids.length, 4998);
  assert.ok(!l[0].ids.includes(7));
  sent.length = 0;
  h.handle(a, layerMsg({ op: "hide", ids: [1] }));
  h.handle(a, layerMsg({ op: "clear" }));
  h.flushLayerOps();
  assert.deepStrictEqual(layerSent(sent).map(x => x.op), ["clear"]);
  sent.length = 0;
  h.handle(a, layerMsg({ op: "hide", ids: [1] }));
  h.handle(a, layerMsg({ n: 9 }));
  assert.deepStrictEqual(layerSent(sent).map(x => x.op), ["hide", "begin", "commit"]);
  h.flushLayerOps();
  clearTimeout(h.layerTimer);
});

test("layer: a map past 32 bits is refused like any bad map", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  const a = ent("a.a", ["world"]);
  h.handle(a, layerMsg({ n: 5, map: 4294967296 }));
  assert.deepStrictEqual(a.posted.filter(m => m.type === "layer").map(m => [m.n, m.error]), [[5, "bad map"]]);
  assert.strictEqual(sent.length, 0);
});

test("layer: ops only for layers this plugin has set, at most 4 names, pending id sets are capped", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  const a = ent("q.q", ["world"]);
  for (let i = 0; i < 5000; i++) h.handle(a, layerMsg({ n: i, op: "hide", name: "n" + i, ids: [1] }));
  h.flushLayerOps();
  assert.strictEqual(sent.length, 0, "unknown names are ignored");
  for (let i = 0; i < 5; i++) h.handle(a, layerMsg({ n: 100 + i, name: "n" + i }));
  assert.deepStrictEqual(a.posted.filter(m => m.type === "layer").map(m => [m.n, m.error]), [[104, "too many layers"]]);
  assert.strictEqual(layerSent(sent).filter(x => x.op === "begin").length, 4);
  sent.length = 0;
  for (let k = 0; k < 4; k++) h.handle(a, layerMsg({ n: 200 + k, op: "hide", name: "n0", ids: Array.from({ length: 20000 }, (_, i) => k * 20000 + i) }));
  h.flushLayerOps();
  clearTimeout(h.layerTimer);
  const ids = layerSent(sent).filter(x => x.op === "hide").reduce((s, x) => s + x.ids.length, 0);
  assert.strictEqual(ids, 32768 + 2048);
  assert.ok(layerSent(sent).length <= 3);
  h.env.removeWindow = () => {};
  h.drop(a);
  h.layering.clear();
  h.handle(ent("q.q", ["world"]), layerMsg({ n: 300, name: "fresh" }));
  assert.strictEqual(layerSent(sent).filter(x => x.name === "fresh").length > 0, true, "names are forgotten with the frames");
  h.layering.clear();
});

test("layer: a set over the icon cap or the inline point cap is refused in the page", () => {
  const { h, ent } = feedHost();
  const sent = [];
  h.env.toHost = t => sent.push(JSON.parse(t));
  const a = ent("a.a", ["world"]);
  const icon = i => ({ id: i, pos: [i, 0, 0] });
  h.handle(a, layerMsg({ n: 2, icons: Array.from({ length: 32769 }, (_, i) => icon(i)) }));
  h.handle(a, layerMsg({ n: 5, trails: Array.from({ length: 8193 }, (_, i) => ({ id: i, file: "a.trl" })) }));
  // 9 inline trails of 65,536 points: 589,824 points, over the 524,288 all layers may draw.
  const pts = Array.from({ length: 65536 }, (_, i) => [i, 1, 2]);
  const trails = Array.from({ length: 9 }, (_, i) => ({ id: i, points: pts }));
  h.handle(a, layerMsg({ n: 3, trails }));
  assert.deepStrictEqual(a.posted.filter(m => m.type === "layer").map(m => [m.n, m.error]), [[2, "too big"], [5, "too big"], [3, "too big"]]);
  assert.strictEqual(sent.length, 0, "nothing reaches the host");
  // Exactly the cap goes; trail files don't count (the host reads them).
  h.handle(a, layerMsg({ n: 4, icons: Array.from({ length: 32768 }, (_, i) => icon(i)), trails: trails.slice(0, 8).concat([{ id: 99, file: "a.trl" }]) }));
  assert.strictEqual(a.posted.filter(m => m.type === "layer").length, 3);
  assert.strictEqual(layerSent(sent).filter(x => x.op === "commit").length, 1);
});

test("notifyAllowed: the hub's switches, then each plugin's own", () => {
  assert.strictEqual(ph.notifyAllowed({}, "a", "toast"), true);
  assert.strictEqual(ph.notifyAllowed(null, "a", "sound"), true);
  assert.strictEqual(ph.notifyAllowed({pluginNotices: false}, "a", "toast"), false);
  assert.strictEqual(ph.notifyAllowed({pluginNotices: false}, "a", "sound"), true);
  assert.strictEqual(ph.notifyAllowed({pluginSounds: false}, "a", "sound"), false);
  const s = {pluginMute: {a: {toast: true}}};
  assert.strictEqual(ph.notifyAllowed(s, "a", "toast"), false);
  assert.strictEqual(ph.notifyAllowed(s, "a", "sound"), true);
  assert.strictEqual(ph.notifyAllowed(s, "b", "toast"), true);
  assert.strictEqual(ph.notifyAllowed({pluginMute: "junk"}, "a", "toast"), true);
});

test("muteToggle flips one plugin's notices or sounds and drops empty entries", () => {
  let m = ph.muteToggle({}, "a", "toast");
  assert.deepStrictEqual(m, {a: {toast: true}});
  m = ph.muteToggle({pluginMute: m}, "a", "sound");
  assert.deepStrictEqual(m, {a: {toast: true, sound: true}});
  m = ph.muteToggle({pluginMute: m}, "a", "toast");
  assert.deepStrictEqual(m, {a: {sound: true}});
  const before = {pluginMute: m};
  m = ph.muteToggle(before, "a", "sound");
  assert.deepStrictEqual(m, {});
  assert.deepStrictEqual(before.pluginMute, {a: {sound: true}}, "the saved object is not changed in place");
});

test("typing: a hub page's field takes the keys, a window's never", () => withFrames(() => {
  const p = plugin("x.y", { windows: [hubWin("s"), win("w")] });
  const { h } = hubHost([p], { plugins: { "x.y": { enabled: true, granted: ["fight"] } }, pos: {}, open: {}, cfg: {} });
  const calls = [];
  let can = true;
  h.env.typing = on => { calls.push(on); return on ? can : false; };
  h.setList([p]);
  const [hubEnt, winEnt] = h.entries;
  for (const e of h.entries) { e.posted = []; e.cw = { postMessage: m => e.posted.push(m) }; }
  assert.strictEqual(ph.accept({ axidps: 1, type: "typing", on: true }), true);
  assert.strictEqual(ph.accept({ axidps: 1, type: "typing", on: "yes" }), false);
  h.handle(winEnt, { type: "typing", on: true });
  assert.deepStrictEqual(calls, [], "a window can't type");
  assert.strictEqual(h.key("a"), false);
  h.handle(hubEnt, { type: "typing", on: true });
  assert.strictEqual(h.typing, hubEnt);
  assert.strictEqual(h.key("a"), true);
  assert.deepStrictEqual(hubEnt.posted.filter(m => m.type === "key").map(m => m.key), ["a"]);
  // axidps ends it: the page's field is told to let go.
  h.endTyping();
  assert.strictEqual(h.typing, null);
  assert.ok(hubEnt.posted.some(m => m.type === "unfocus"));
  // The page ends it.
  h.handle(hubEnt, { type: "typing", on: true });
  h.handle(hubEnt, { type: "typing", on: false });
  assert.strictEqual(h.typing, null);
  assert.strictEqual(calls.at(-1), false);
  // The page can't type now (the hub is closed or popped out).
  can = false;
  h.handle(hubEnt, { type: "typing", on: true });
  assert.strictEqual(h.typing, null);
  // A dropped page lets go without a message to it.
  can = true;
  h.handle(hubEnt, { type: "typing", on: true });
  hubEnt.posted = [];
  h.drop(hubEnt);
  assert.strictEqual(h.typing, null);
  assert.ok(!hubEnt.posted.some(m => m.type === "unfocus"));
}));

test("window.toggle with a hub page's id opens the hub on the plugin's page", () => withFrames(() => {
  const p = plugin("x.y", { windows: [hubWin("s"), win("w"), win("v")] });
  const { h } = hubHost([p], { plugins: { "x.y": { enabled: true, granted: ["fight"] } }, pos: {}, open: {}, cfg: {} });
  const opened = [];
  h.env.openPage = id => opened.push(id);
  h.setList([p]);
  const [hubEnt, winEnt] = h.entries;
  assert.ok(winEnt.w, "the window has its window");
  h.handle(winEnt, { type: "toggle", window: "s" });
  assert.deepStrictEqual(opened, ["x.y"]);
  // A hub page asking for itself (or another page) does nothing.
  h.handle(hubEnt, { type: "toggle", window: "s" });
  assert.deepStrictEqual(opened, ["x.y"]);
}));

// R4: the browser preview (`axidps plugin preview`) lists plugins from /plugins.json and the pack
// fonts from /_fonts.json; the page gets those as the host would send them (axidps.packFonts).
test("fetchList: the preview's plugin list keeps themes, and its fonts go to packFonts", async () => {
  const list = [plugin("morph.forge", { windows: [], themes: [{ format: 1, id: "forge" }] })];
  const fonts = [{ plugin: "morph.forge", family: "axp-morph.forge-Grenze-Bold", data: "data:font/woff2;base64,AAAA" }];
  const got = [];
  const was = global.fetch;
  global.fetch = url => Promise.resolve({ ok: true, json: () => Promise.resolve(url === "/plugins.json" ? list : url === "/_fonts.json" ? fonts : null) });
  try {
    const h = Object.assign(Object.create(ph.host), { list: [], demoExtra: [], refresh() {},
      env: { hosted: false, packFonts: f => got.push(f) } });
    assert.strictEqual(await h.fetchList(), true);
    assert.deepStrictEqual(h.list[0].themes, [{ format: 1, id: "forge" }]);
    assert.deepStrictEqual(got, [fonts]);
    // No fonts route (an older preview): an empty list, the plugins still load.
    global.fetch = url => url === "/plugins.json" ? Promise.resolve({ ok: true, json: () => Promise.resolve(list) })
      : Promise.resolve({ ok: false, json: () => Promise.resolve(null) });
    got.length = 0;
    assert.strictEqual(await h.fetchList(), true);
    assert.deepStrictEqual(got, [[]]);
  } finally { global.fetch = was; }
});

// ---- the Marketplace: Plugins, Cursors and Themes ----

const mkTheme = (id, extra) => Object.assign({}, require("./themes.js").BUILTIN[0], { id, label: id }, extra);
const pack = (id, contents, extra) => listing(id, Object.assign({ permissions: [], contents, noCode: true }, extra));

test("store actions work on cursor and theme packs, not only on Plugins rows", () => {
  const s = storePayload([
    pack("c.only", { windows: 0, cursors: 4, fonts: 0, themes: [] }),
    pack("t.only", { windows: 0, cursors: 0, fonts: 0, themes: [mkTheme("a")] }),
    pack("t.old", { windows: 0, cursors: 0, fonts: 0, themes: [mkTheme("b")] }, { installed: "1.0.0", update: "1.1.0" }),
    pack("c.have", { windows: 0, cursors: 1, fonts: 0, themes: [] }, { installed: "1.0.0" }),
  ]);
  const { h, sent } = storeHost(s, { plugins: {}, pos: {}, open: {}, cfg: {} }, true);
  h.storeAct("c.only", "install");
  h.storeAct("t.only", "install");
  h.storeAct("t.old", "update");
  h.storeAct("c.have", "uninstall");
  const out = sent.map(t => JSON.parse(t)).filter(m => !m.save);
  assert.deepStrictEqual(out, [{ store: { install: "c.only" } }, { store: { install: "t.only" } },
    { store: { update: "t.old" } }, { store: { filesSize: "c.have" } }], "uninstall starts by asking the files size");
});

test("storeModel sections: a row is in every section it qualifies for", () => {
  const s = storePayload([
    pack("t.only", { windows: 0, cursors: 0, fonts: 1, themes: [mkTheme("a"), mkTheme("b")] }),
    listing("p.cur", { contents: { windows: 2, cursors: 3, fonts: 0, themes: [] }, noCode: false }),
    pack("c.only", { windows: 0, cursors: 4, fonts: 0, themes: [] }),
    pack("both", { windows: 0, cursors: 1, fonts: 0, themes: [mkTheme("c")] }),
  ]);
  const ids = sec => ph.storeModel(s, "", [], "all", sec).cards.map(c => c.id);
  assert.deepStrictEqual(ids("plugins"), ["p.cur"]);
  assert.deepStrictEqual(ids("cursors"), ["p.cur", "c.only", "both"]);
  assert.deepStrictEqual(ids("themes"), ["t.only", "both"]);
  assert.deepStrictEqual(ids("nonsense"), ids("plugins"), "anything else is Plugins");
  assert.deepStrictEqual(ids(undefined), ids("plugins"));
  const m = ph.storeModel(s, "", [], "all", "themes");
  assert.strictEqual(m.section, "themes");
  assert.deepStrictEqual(m.counts.sections, { plugins: 1, cursors: 3, themes: 2 });
  // Every row, whatever the section: the hub's own lists (its sidebar and pages) need them all.
  assert.deepStrictEqual(m.listed.map(c => c.id), ["t.only", "p.cur", "c.only", "both"]);
  const t = m.cards[0];
  assert.deepStrictEqual(t.sections, ["themes"]);
  assert.strictEqual(t.noCode, true);
  assert.deepStrictEqual(t.themes.map(x => x.id), ["a", "b"]);
  assert.deepStrictEqual(ph.storeModel(s, "", [], "all", "cursors").cards[0].sections, ["plugins", "cursors"]);
});

test("storeModel: a row without contents (an old index) shows in Plugins", () => {
  const s = storePayload([listing("old.one"), listing("bad.one", { contents: "lots" }),
    listing("empty.one", { contents: { windows: 0, cursors: 0, fonts: 0, themes: [] } })]);
  for (const id of ["old.one", "bad.one", "empty.one"]) {
    const c = ph.storeModel(s, "", [], "all", "plugins").cards.find(x => x.id === id);
    assert.ok(c, id);
    assert.deepStrictEqual(c.sections, ["plugins"]);
    assert.deepStrictEqual(c.themes, []);
    assert.strictEqual(c.noCode, false);
  }
  assert.deepStrictEqual(ph.storeModel(s, "", [], "all", "themes").cards, []);
  assert.deepStrictEqual(ph.storeModel(s, "", [], "all", "cursors").cards, []);
});

test("noCode changes the trust label", () => {
  const s = storePayload([
    pack("t.only", { windows: 0, cursors: 0, fonts: 0, themes: [mkTheme("a")] }, { trust: "verified" }),
    pack("c.only", { windows: 0, cursors: 2, fonts: 0, themes: [] }),
    pack("both", { windows: 0, cursors: 2, fonts: 0, themes: [mkTheme("a")] }),
    listing("code", { trust: "verified", contents: { windows: 1, cursors: 0, fonts: 0, themes: [] } }),
  ]);
  const c = Object.fromEntries(ph.storeModel(s, "", [], "all", "plugins").listed.map(x => [x.id, x]));
  assert.strictEqual(c["t.only"].trustLabel, "No code: themes only");
  assert.strictEqual(c["c.only"].trustLabel, "No code: cursors only");
  assert.strictEqual(c.both.trustLabel, "No code: themes and cursors");
  assert.strictEqual(c.code.trustLabel, "Verified");
  assert.strictEqual(ph.trustLabel({ trust: "verified", noCode: true, contents: { cursors: 1, themes: [] } }), "No code: cursors only");
  assert.strictEqual(ph.trustLabel({ trust: "verified", noCode: false, contents: { cursors: 1, themes: [] } }), "Verified");
  // A revoked pack says so whatever it is.
  assert.strictEqual(ph.trustLabel({ trust: "revoked", noCode: true, contents: { cursors: 1, themes: [] } }), "Revoked");
});

test("storeModel carries a listing's cursor media keys", () => {
  const s = storePayload([listing("c.one", { media: { cursors: ["cursor0", "bad key", "cursor1", 3, "c2", "c3", "c4", "c5", "c6"] } })]);
  assert.deepStrictEqual(ph.storeModel(s, "").cards[0].media.cursors, ["cursor0", "cursor1", "c2", "c3", "c4", "c5"]);
  assert.deepStrictEqual(ph.storeModel(storePayload([listing("x.y")]), "").cards[0].media.cursors, []);
});

test("sampleStore has plugins, cursor packs and theme packs, with their media", () => {
  const m = sec => ph.storeModel(ph.sampleStore(), "", ph.sampleStoreList(), "all", sec);
  for (const sec of ["plugins", "cursors", "themes"]) assert.ok(m(sec).cards.length >= 2, sec);
  const all = m("plugins").listed;
  assert.ok(all.some(c => c.noCode && c.sections.includes("themes") && c.sections.includes("cursors")));
  for (const c of all) for (const k of c.media.cursors) {
    const r = ph.sampleMedia(c.id, k);
    assert.ok(r && r.draw, c.id + " " + k);
  }
});

// Fix round 1: Installed and Updates count the section shown, so the numbers match the list.
test("storeModel counts Installed and Updates in the section shown", () => {
  const s = storePayload([
    listing("p.log", { installed: "1.0.0", update: "1.1.0" }),
    pack("c.only", { windows: 0, cursors: 4, fonts: 0, themes: [] }),
    pack("c.have", { windows: 0, cursors: 2, fonts: 0, themes: [] }, { installed: "1.0.0" }),
  ]);
  const c = sec => ph.storeModel(s, "", [], "all", sec).counts;
  assert.deepStrictEqual([c("plugins").all, c("plugins").installed, c("plugins").updates], [1, 1, 1]);
  assert.deepStrictEqual([c("cursors").all, c("cursors").installed, c("cursors").updates], [2, 1, 0], "the plugin's update isn't a cursor update");
  assert.deepStrictEqual(ph.storeModel(s, "", [], "updates", "cursors").cards, []);
  // The sections' own counts are over everything.
  assert.deepStrictEqual(c("cursors").sections, { plugins: 1, cursors: 2, themes: 0 });
});

// Fix round 1: a row that runs code is always under Plugins too, whatever its window count.
test("storeModel: code stays under Plugins; a No code pack only in its content sections", () => {
  const s = storePayload([
    listing("h.cur", { contents: { windows: 0, cursors: 2, fonts: 0, themes: [] }, noCode: false }),
    pack("t.pack", { windows: 0, cursors: 0, fonts: 0, themes: [mkTheme("a")] }),
    listing("h.thm", { contents: { windows: 0, cursors: 0, fonts: 0, themes: [mkTheme("b")] }, noCode: false }),
  ]);
  const secs = Object.fromEntries(ph.storeModel(s, "").listed.map(c => [c.id, c.sections]));
  assert.deepStrictEqual(secs["h.cur"], ["plugins", "cursors"]);
  assert.deepStrictEqual(secs["t.pack"], ["themes"]);
  assert.deepStrictEqual(secs["h.thm"], ["plugins", "themes"]);
  const ids = sec => ph.storeModel(s, "", [], "all", sec).cards.map(c => c.id);
  assert.deepStrictEqual(ids("plugins"), ["h.cur", "h.thm"]);
  assert.deepStrictEqual(ids("cursors"), ["h.cur"]);
  assert.deepStrictEqual(ids("themes"), ["t.pack", "h.thm"]);
  // The code one carries its usual trust label.
  assert.strictEqual(ph.storeModel(s, "").listed.find(c => c.id === "h.thm").trustLabel, "Unverified");
});

test("storeModel_validates_popularity_and_listed", () => {
  const pops = [12, -1, NaN, "9", 2.7], lists = ["2026-12-01T10:00:00Z", "<b>", 5];
  const s = storePayload(pops.map((p, i) => listing("p.n" + i, { popularity: p, listed: lists[i] })));
  const rows = ph.storeModel(s, "").cards;
  assert.deepStrictEqual(rows.map(c => c.popularity), [12, 0, 0, 0, 2]);
  assert.deepStrictEqual(rows.slice(0, 3).map(c => c.listed), ["2026-12-01T10:00:00Z", "", ""]);
});

// ---- packs: no page and no switch of their own --------------------------------------------------
const packP = (id, extra) => plugin(id, Object.assign({ permissions: [], windows: [], hotkeys: [], channels: [], gw2api: [],
  cursors: [], themes: [], trust: "verified" }, extra));

test("packOf: only a player plugin that brings nothing but cursors or themes", () => {
  assert.strictEqual(ph.packOf(packP("a.cur", { cursors: ["Attack.cur"] })), "cursors");
  assert.strictEqual(ph.packOf(packP("a.th", { themes: [{ id: "dusk" }] })), "themes");
  // Both: the Cursors page.
  assert.strictEqual(ph.packOf(packP("a.both", { cursors: ["x.cur"], themes: [{ id: "t" }] })), "cursors");
  // A theme pack that is off lists no themes; its store listing or nothing says what it is.
  assert.strictEqual(ph.packOf(packP("a.off")), "themes");
  assert.strictEqual(ph.packOf(packP("a.off"), { contents: { cursors: 0, themes: [{}] } }), "themes");
  assert.strictEqual(ph.packOf(packP("a.off"), { contents: { cursors: 4, themes: [] } }), "cursors");
  // Anything that runs code or asks for something is a plugin.
  assert.strictEqual(ph.packOf(packP("a.w", { cursors: ["x.cur"], windows: [win("w")] })), null);
  assert.strictEqual(ph.packOf(packP("a.p", { cursors: ["x.cur"], permissions: ["fight"] })), null);
  assert.strictEqual(ph.packOf(packP("a.h", { themes: [{}], hotkeys: [{ id: "k" }] })), null);
  assert.strictEqual(ph.packOf(packP("a.n", { themes: [{}], network: ["x.com"] })), null);
  assert.strictEqual(ph.packOf(packP("a.c", { themes: [{}], channels: ["ch.one"] })), null);
  // Built in, or failed to load (its page says why): not a pack.
  assert.strictEqual(ph.packOf(packP("axidps.x", { bundled: true, themes: [{}] })), null);
  assert.strictEqual(ph.packOf(packP("a.bad", { cursors: ["x.cur"], error: "Revoked: no" })), null);
  assert.strictEqual(ph.packOf(null), null);
  assert.deepStrictEqual(ph.packKinds([packP("a.cur", { cursors: ["x.cur"] }), plugin("b.code"), packP("c.th", { themes: [{}] })]),
    { "a.cur": "cursors", "c.th": "themes" });
});

test("packs are turned on, with nothing to grant and no OK asked", () => {
  const list = [packP("a.cur", { cursors: ["x.cur"] }), packP("b.th", { themes: [{}] }), plugin("c.code")];
  const saved = { plugins: { "a.cur": { enabled: false, granted: [] } }, pos: {}, open: {}, cfg: {} };
  assert.deepStrictEqual(ph.packsToTurnOn(list, saved.plugins), ["a.cur", "b.th"]);
  const { h, sent } = fakeHost([], saved);
  h.env.confirm = () => assert.fail("no OK asked for a pack");
  h.setList(list);
  assert.deepStrictEqual(saved.plugins["a.cur"], { enabled: true, granted: [] });
  assert.deepStrictEqual(saved.plugins["b.th"], { enabled: true, granted: [] });
  assert.strictEqual(saved.plugins["c.code"], undefined, "a plugin with code stays off");
  assert.ok(sent.includes('{"plugins":"scan"}'));
  // Once on, nothing more to do.
  assert.deepStrictEqual(ph.packsToTurnOn(list, saved.plugins), []);
  sent.length = 0;
  h.setList(list);
  assert.strictEqual(sent.includes('{"plugins":"scan"}'), false);
});

test("packActions: Update and Remove for installed cursor packs only", () => {
  const list = [packP("a.cur", { cursors: ["x.cur"] }), packP("b.up", { cursors: ["x.cur"] }), packP("c.th", { themes: [{}] }),
    packP("d.side", { cursors: ["x.cur"] }), packP("e.busy", { cursors: ["x.cur"] }), plugin("f.code", { cursors: ["x.cur"] })];
  const noCode = { noCode: true, permissions: [], contents: { windows: 0, cursors: 1, fonts: 0, themes: [] } };
  const store = storePayload([listing("a.cur", Object.assign({ installed: "1.0.0" }, noCode)),
    listing("b.up", Object.assign({ installed: "1.0.0", update: "1.1.0" }, noCode)),
    listing("c.th", { installed: "1.0.0", noCode: true, permissions: [] }),
    listing("e.busy", Object.assign({ installed: "1.0.0", busy: true }, noCode)),
    listing("f.code", { installed: "1.0.0" })]);
  assert.deepStrictEqual(ph.packActions(list, store), { "a.cur": ["remove"], "b.up": ["update", "remove"] });
  assert.deepStrictEqual(ph.packActions(list, null), {});
  const state = { sets: [{ id: "game", kind: "game" }, { id: "b.up", kind: "pack" }, { id: "d.side", kind: "pack" }, { id: "folder:A", kind: "folder" }] };
  assert.deepStrictEqual(ph.cursorsWithActions(state, ph.packActions(list, store)).sets,
    [{ id: "game", kind: "game" }, { id: "b.up", kind: "pack", actions: ["update", "remove"] }, { id: "d.side", kind: "pack" },
      { id: "folder:A", kind: "folder" }]);
  assert.strictEqual(ph.cursorsWithActions(null, {}), null);
});

test("cursors pack messages are checked", () => {
  const ok = c => ph.accept({ axidps: 1, type: "cursors", ...c });
  assert.strictEqual(ok({ pack: { id: "pip.crisp-cursors", act: "remove" } }), true);
  assert.strictEqual(ok({ pack: { id: "pip.crisp-cursors", act: "update" } }), true);
  assert.strictEqual(ok({ pack: { id: "pip.crisp-cursors", act: "install" } }), false);
  assert.strictEqual(ok({ pack: { id: "../x", act: "remove" } }), false);
  assert.strictEqual(ok({ pack: { id: 5, act: "remove" } }), false);
  assert.strictEqual(ok({ pack: ["pip.crisp-cursors", "remove"] }), false);
  assert.strictEqual(ok({ pack: { id: "pip.crisp-cursors", act: "remove" }, action: "more" }), false);
});

test("cursors: a pack card's Remove and Update go the Marketplace's way, only for a cursor pack that has them", () => {
  const { h, ent } = feedHost();
  const sent = [], asked = [];
  h.env.toHost = t => sent.push(t);
  h.env.confirm = (text, ok, yes) => { asked.push({ text, ok }); yes(); };
  h.list = [packP("a.cur", { cursors: ["x.cur"] }), plugin("f.code", { cursors: ["x.cur"] })];
  const noCode = { noCode: true, permissions: [], contents: { windows: 0, cursors: 3, fonts: 0, themes: [] } };
  h.store = storePayload([listing("a.cur", Object.assign({ name: "Crisp", installed: "1.0.0", update: "1.1.0" }, noCode)),
    listing("f.code", { installed: "1.0.0" })]);
  const real = ent("axidps.cursors", ["cursors"]); real.plugin.bundled = true;
  h.handle(real, { axidps: 1, type: "cursors", pack: { id: "a.cur", act: "update" } });
  assert.deepStrictEqual(JSON.parse(sent.pop()), { store: { update: "a.cur" } });
  h.handle(real, { axidps: 1, type: "cursors", pack: { id: "a.cur", act: "remove" } });
  assert.deepStrictEqual(asked, [{ text: "Remove Crisp? Its cursors go with it.", ok: "Remove" }]);
  assert.deepStrictEqual(JSON.parse(sent.pop()), { store: { filesSize: "a.cur" } });
  // Not a pack, or not the bundled Cursors plugin: nothing happens.
  const n = sent.length;
  h.handle(real, { axidps: 1, type: "cursors", pack: { id: "f.code", act: "remove" } });
  assert.match(sent[n], /not an installed cursor pack/);
  const player = ent("x.cursors", ["cursors"]);
  h.handle(player, { axidps: 1, type: "cursors", pack: { id: "a.cur", act: "remove" } });
  assert.match(sent[n + 1], /only for built-in plugins/);
  assert.strictEqual(asked.length, 1);
  // Removing: no menu while the store works on it. The page hears each pack's actions with the state.
  assert.deepStrictEqual(ph.packActions(h.list, h.store), {});
  h.store.plugins[0].busy = false;
  h.cursorsState({ sets: [{ id: "a.cur", kind: "pack" }] });
  assert.deepStrictEqual(real.posted.filter(m => m.type === "cursors").pop().state.sets, [{ id: "a.cur", kind: "pack", actions: ["update", "remove"] }]);
  // A store change that changes them sends the state again.
  h.store = storePayload([listing("a.cur", Object.assign({ name: "Crisp", installed: "1.1.0" }, noCode))]);
  h.cursorActsChanged();
  assert.deepStrictEqual(real.posted.filter(m => m.type === "cursors").pop().state.sets, [{ id: "a.cur", kind: "pack", actions: ["remove"] }]);
});

test("savedPluginPrefs: notices, sounds, volume, mutes and hotkeys survive a restart", () => {
  const s = {pluginNotices: false, pluginSounds: false, pluginVolume: 35,
    pluginMute: {"a.b": {toast: true}, "c.d": {sound: true, toast: false}},
    hotkeys: {"axidps:hub": "Ctrl+Shift+J", "a.b/go": ""}};
  assert.deepStrictEqual(ph.savedPluginPrefs(s), {pluginNotices: false, pluginSounds: false, pluginVolume: 35,
    pluginMute: {"a.b": {toast: true}, "c.d": {sound: true}}, hotkeys: {"axidps:hub": "Ctrl+Shift+J", "a.b/go": ""}});
  // Nothing saved, or junk: the defaults (on, 60 %, nothing muted, default keys).
  const none = {pluginNotices: true, pluginSounds: true, pluginVolume: undefined, pluginMute: {}, hotkeys: {}};
  assert.deepStrictEqual(ph.savedPluginPrefs({}), none);
  assert.deepStrictEqual(ph.savedPluginPrefs({pluginNotices: "no", pluginVolume: "x", pluginMute: [1], hotkeys: "k"}), none);
  assert.deepStrictEqual(ph.savedPluginPrefs({pluginMute: {"a.b": "x", "c.d": {}}, hotkeys: {"a.b/go": 5}}), none);
  assert.strictEqual(ph.savedPluginPrefs({pluginVolume: 250}).pluginVolume, 100);
});

test("frameSize: a fixed axis wins, an auto one follows the plugin", () => {
  assert.deepStrictEqual(ph.frameSize([300, 200], { w: 0, h: 0 }), [300, 200]);
  assert.deepStrictEqual(ph.frameSize([300, 200], { w: 420, h: 0 }), [420, 200]);
  assert.deepStrictEqual(ph.frameSize([300, 200], { w: 0, h: 150 }), [300, 150]);
  assert.deepStrictEqual(ph.frameSize([300, 200], null), [300, 200]);
});

test("lookFor: a rows window gets its own rows and compact; others the global look", () => {
  const l = { rows: 15, compact: false, theme: "midnight" };
  assert.strictEqual(ph.lookFor(l, null), l);
  assert.deepStrictEqual(ph.lookFor(l, { rows: 5, compact: true }), { rows: 5, compact: true, theme: "midnight" });
  assert.deepStrictEqual(ph.lookFor(l, { rows: 5 }), { rows: 5, compact: false, theme: "midnight" });
});

// An overlay plugin window mounted into a fake window body, with env.fixedSize / winLook.
function sizedHost(winExtra) {
  const p = plugin("x.y", { windows: [Object.assign(win("w"), winExtra || {})] });
  const r = hubHost([p], { plugins: { "x.y": { enabled: true, granted: ["fight"] } }, pos: {}, open: {}, cfg: {} });
  const fix = { w: 0, h: 0 };
  r.h.env.fixedSize = () => fix;
  r.h.setList([p]);
  const body = { children: [], appendChild(c) { this.children.push(c); c.parentNode = this; } };
  r.defined[0].mount({ body });
  return Object.assign(r, { fix, ent: r.h.entries[0] });
}

test("a fixed width or height wins over the plugin's own size, and Auto goes back to it", () => withFrames(() => {
  const { h, ent, fix } = sizedHost();
  h.handle(ent, { type: "resize", w: 300, h: 200 });
  assert.deepStrictEqual([ent.frame.style.width, ent.frame.style.height], ["300px", "200px"]);
  fix.w = 420;
  h.sync();
  assert.deepStrictEqual([ent.frame.style.width, ent.frame.style.height], ["420px", "200px"]);
  // The plugin asks again: the fixed width still wins, its height applies.
  ent.sizeGate = () => 0;
  h.handle(ent, { type: "resize", w: 310, h: 220 });
  assert.deepStrictEqual([ent.frame.style.width, ent.frame.style.height], ["420px", "220px"]);
  fix.w = 0; fix.h = 120;
  h.sync();
  assert.deepStrictEqual([ent.frame.style.width, ent.frame.style.height], ["310px", "120px"]);
}));

test("the frame hears when its width or height is fixed", () => withFrames(() => {
  const { h, ent, fix } = sizedHost();
  const posts = [];
  h.post = (e, type, data) => posts.push([type, data]);
  ent.hello = true;
  h.postFrame(ent);
  assert.deepStrictEqual(posts.pop(), ["frame", { clear: false, page: false, fixW: false, fixH: false }]);
  fix.w = 400;
  h.sync();
  assert.deepStrictEqual(posts.pop(), ["frame", { clear: false, page: false, fixW: true, fixH: false }]);
}));

test("a rows window's look carries its own rows; one without rows gets the global look", () => withFrames(() => {
  const { h, ent } = sizedHost({ rows: true });
  h.env.winLook = id => id === "x.y/w" ? { rows: 4, compact: true } : null;
  const posts = [];
  h.post = (e, type, data) => posts.push([e, type, data]);
  ent.hello = true;
  h.fed = () => true;
  h.look({ rows: 15, compact: false });
  assert.deepStrictEqual(posts.pop(), [ent, "look", { rows: 4, compact: true }]);
  h.env.winLook = () => null;
  h.look({ rows: 15, compact: false });
  assert.deepStrictEqual(posts.pop(), [ent, "look", { rows: 15, compact: false }]);
}));

test("a manifest window's rows reaches its window definition", () => withFrames(() => {
  assert.strictEqual(sizedHost({ rows: true }).defined[0].rows, true);
  assert.strictEqual(sizedHost().defined[0].rows, false);
}));

test("refit leaves a fractional size alone: no rewrite, no re-render, beside its asker too", () => withFrames(() => {
  const { h, ent } = sizedHost();
  // CSSOM reads a width back at ~6 significant digits, as browsers and Servo do.
  let w = "", writes = 0;
  Object.defineProperty(ent.frame.style, "width", { get: () => w,
    set: v => { writes++; w = parseFloat(v).toPrecision(6).replace(/\.?0+$/, "") + "px"; } });
  ent.sizeGate = () => 0;
  h.handle(ent, { type: "resize", w: 123.41666666666667, h: 40 });
  let renders = 0;
  h.besideOf = () => ({});
  h.env.renderAll = () => { if (++renders > 5) throw new Error("renderAll loop"); h.sync(); };
  writes = 0;
  h.sync();
  assert.strictEqual(renders, 0);
  assert.strictEqual(writes, 0);
}));
