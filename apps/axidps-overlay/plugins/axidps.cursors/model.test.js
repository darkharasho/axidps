const test = require("node:test");
const assert = require("node:assert");
const M = require("./model.js");

const sets = [{ id: "game", name: "Game's own", kind: "game", covers: 0, pointerOnly: false, colours: 1 },
  { id: "p.t", name: "Tyria cursors", kind: "pack", covers: 24, pointerOnly: false, colours: 6 },
  { id: "p.r", name: "Ring cursors", kind: "pack", covers: 1, pointerOnly: true, colours: 4 },
  { id: "folder:Mine", name: "Mine", kind: "folder", covers: 9, pointerOnly: false, colours: 1 },
  ...Array.from({ length: 10 }, (_, i) => ({ id: "p." + i, name: "Pack " + i, kind: "pack", covers: 22, pointerOnly: false, colours: 1 }))];
const ids = l => l.map(s => s.id);

test("settingsOf cleans bad values and keeps old choices", () => {
  assert.deepStrictEqual(M.settingsOf({ size: 50, recent: "x", choices: { a: 1 } }),
    { set: null, colours: {}, size: 48, recent: [], choices: { a: 1 }, imported: false });
});
test("needsMigration and shouldAutoImport", () => {
  assert.strictEqual(M.needsMigration(M.settingsOf({ choices: { a: {} } })), true);
  assert.strictEqual(M.needsMigration(M.settingsOf({ set: "game", choices: { a: {} } })), false);
  assert.strictEqual(M.shouldAutoImport(M.settingsOf({}), { cc: { found: true } }), true);
  assert.strictEqual(M.shouldAutoImport(M.settingsOf({ set: "game" }), { cc: { found: true } }), false);
});
test("withPick puts the set first in recent, never game, at most 7", () => {
  let s = M.settingsOf({});
  for (const id of ["p.0", "p.1", "p.2", "p.3", "p.4", "p.5", "p.6", "p.7", "p.0", "game"]) s = M.withPick(s, id);
  assert.strictEqual(s.set, "game");
  assert.deepStrictEqual(s.recent, ["p.0", "p.7", "p.6", "p.5", "p.4", "p.3", "p.2"]);
});
test("withColour keeps other sets' colours", () => {
  const s = M.withColour(M.withPick(M.settingsOf({ colours: { a: "x" } }), "p.t"), "white");
  assert.deepStrictEqual(s.colours, { a: "x", "p.t": "white" });
});
test("cardLine", () => {
  assert.deepStrictEqual(sets.slice(0, 4).map(M.cardLine),
    ["The standard cursors", "All 24 cursors · 6 colours", "Pointer only · 4 colours", "Your files · 9 of 24"]);
  assert.strictEqual(M.cardLine(sets[4]), "22 of 24 cursors");
});
test("gallery: collapsed is game, recent, chosen (last place when full), then the rest by name", () => {
  assert.deepStrictEqual(ids(M.gallery(sets, ["p.t", "gone"], "p.t", {})), ["game", "p.t", "folder:Mine", "p.0", "p.1", "p.2", "p.3", "p.4"]);
  const recent = ["p.0", "p.1", "p.2", "p.3", "p.4", "p.5", "p.6"];
  assert.deepStrictEqual(ids(M.gallery(sets, recent, "p.9", {})), ["game", "p.0", "p.1", "p.2", "p.3", "p.4", "p.5", "p.9"]);
  assert.deepStrictEqual(ids(M.gallery(sets, ["p.t"], "folder:Mine", {})), ["game", "p.t", "folder:Mine", "p.0", "p.1", "p.2", "p.3", "p.4"]);
});
test("gallery: a missing chosen set is not shown", () => {
  assert.deepStrictEqual(ids(M.gallery(sets, [], "p.gone", {})), ["game", "folder:Mine", "p.0", "p.1", "p.2", "p.3", "p.4", "p.5"]);
});
test("gallery: a few sets all show, so a new pack is never hidden", () => {
  const few = [sets[0], sets[3], sets[1]];
  assert.deepStrictEqual(ids(M.gallery(few, [], "folder:Mine", {})), ["game", "folder:Mine", "p.t"]);
  assert.deepStrictEqual(ids(M.gallery(few, [], "game", {})), ["game", "folder:Mine", "p.t"]);
});
test("withRename moves the pick, its colour and its place in recent", () => {
  const s = M.settingsOf({ set: "folder:A", colours: { "folder:A": "white", "p.t": "blue" }, recent: ["p.t", "folder:A"] });
  const r = M.withRename(s, "folder:A", "folder:B");
  assert.strictEqual(r.set, "folder:B");
  assert.deepStrictEqual(r.colours, { "folder:B": "white", "p.t": "blue" });
  assert.deepStrictEqual(r.recent, ["p.t", "folder:B"]);
  assert.strictEqual(M.withRename(s, "folder:Z", "folder:Y").set, "folder:A");
});
test("nameProblem", () => {
  assert.strictEqual(M.nameProblem("My gold set"), null);
  assert.strictEqual(M.nameProblem("  "), "Give the set a name");
  assert.ok(M.nameProblem("a/b"));
  assert.ok(M.nameProblem("a:b"));
  assert.ok(M.nameProblem(".hidden"));
  assert.ok(M.nameProblem("x".repeat(61)));
});
test("gallery: all and search sort by name after game", () => {
  assert.deepStrictEqual(ids(M.gallery(sets, [], null, { all: true })).slice(0, 4), ["game", "folder:Mine", "p.0", "p.1"]);
  assert.deepStrictEqual(ids(M.gallery(sets, [], null, { query: "RING" })), ["p.r"]);
  assert.deepStrictEqual(ids(M.gallery(sets, [], null, { query: "zzz" })), []);
});
test("gallery: names sort case-insensitively", () => {
  const l = [sets[0], { id: "z", name: "Zed", kind: "folder", covers: 1, colours: 1 }, { id: "a", name: "alpha", kind: "folder", covers: 1, colours: 1 }];
  assert.deepStrictEqual(ids(M.gallery(l, [], null, { all: true })), ["game", "a", "z"]);
});
test("colourLine and badge", () => {
  assert.strictEqual(M.colourLine({ id: "game", colours: [] }), "The game's pointer");
  assert.strictEqual(M.colourLine({ id: "p.x", colours: [{ key: "standard", label: "Standard" }] }), "This set has one pointer");
  assert.strictEqual(M.colourLine({ id: "p.x", colour: "white", colours: [{ key: "standard", label: "Standard" }, { key: "white", label: "White" }] }),
    "White · 2 colours in this set");
  assert.deepStrictEqual([M.badge(sets[1]), M.badge(sets[3])], ["All 24", "9 of 24"]);
});

test("packActs: a pack card's menu, in a fixed order", () => {
  assert.deepStrictEqual(M.packActs({ kind: "pack", actions: ["remove", "update"] }), ["update", "remove"]);
  assert.deepStrictEqual(M.packActs({ kind: "pack", actions: ["remove", "install"] }), ["remove"]);
  assert.deepStrictEqual(M.packActs({ kind: "pack" }), []);
  assert.deepStrictEqual(M.packActs({ kind: "folder", actions: ["remove"] }), [], "only packs");
  assert.deepStrictEqual(M.packActs(null), []);
});

test("packGone: the pack is no longer a set", () => {
  assert.strictEqual(M.packGone([{ id: "game" }, { id: "a.b" }], "a.b"), false);
  assert.strictEqual(M.packGone([{ id: "game" }], "a.b"), true);
  assert.strictEqual(M.packGone(undefined, "a.b"), false, "no list yet: not gone");
});
