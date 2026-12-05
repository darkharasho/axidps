const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const W = require("./winopts.js");

test("the Fights window's title bar and background survive a restart", () => {
  const out = W.normalize({fights: {bar: false, clear: true}});
  assert.deepStrictEqual(out, {fights: {bar: false, clear: true}});
});

test("the Meter's Damage % share survives a restart; only true is kept", () => {
  assert.deepStrictEqual(W.normalize({meter: {share: true}, support: {share: 1}}), {meter: {share: true}});
});

test("every option kept, defaults and wrong types dropped", () => {
  const out = W.normalize({
    meter: {rank: false, foot: false, full: true, footKeys: ["players", 3, "dps"], compact: {head: true, rows: "x"}},
    other: {rank: true, bar: true, clear: false, full: 1, junk: 5},
    bad: [1], worse: null});
  assert.deepStrictEqual(out, {meter: {rank: false, foot: false, full: true, footKeys: ["players", "dps"],
    compact: {head: true}}});
  assert.deepStrictEqual(W.normalize(null), {});
  assert.deepStrictEqual(W.normalize([]), {});
});

// The class of bug: an option the Windows tab sets (setWin in ui.js) that restore drops.
test("every option ui.js sets is kept by restore", () => {
  const src = fs.readFileSync(path.join(__dirname, "ui.js"), "utf8");
  const keys = new Set([...src.matchAll(/setWin\(\w+, \{(\w+):/g)].map(m => m[1]));
  assert.ok(keys.size >= 5, "found the setWin calls");
  for (const k of keys) assert.ok(W.FIELDS[k], `saved.win.${k} is set but not kept on restore`);
});

test("rows growing up and a fixed height survive a restart; the height is kept in bounds", () => {
  assert.deepStrictEqual(W.normalize({meter: {up: true}, fights: {h: 250.4}, a: {up: "yes", h: "300"}, b: {h: 5}, c: {h: 99999}}),
    {meter: {up: true}, fights: {h: 250}, b: {h: W.MIN_H}, c: {h: W.MAX_H}});
});

test("a window growing up is placed by its bottom edge, so its bottom stays put as it grows", () => {
  // Top left [100, 400], 200 px tall: its bottom edge is at 600.
  const p = W.placeFor([100, 400], 200, true);
  assert.deepStrictEqual(p, [100, 600, "b"]);
  assert.ok(W.posOk(p));
  assert.deepStrictEqual(W.topLeft(p, 200), [100, 400]);
  // Grown to 300 px: the top moves up, the bottom stays at 600.
  assert.deepStrictEqual(W.topLeft(p, 300), [100, 300]);
  // Taller than the room above: it stays on screen.
  assert.deepStrictEqual(W.topLeft(p, 900), [100, 0]);
  // Growing down: the top left, whatever its height.
  assert.deepStrictEqual(W.placeFor([100.4, 400.6], 200, false), [100, 401]);
  assert.deepStrictEqual(W.topLeft([100, 401], 999), [100, 401]);
});

test("a saved place is saved again only when it is held by the wrong edge", () => {
  assert.strictEqual(W.reanchor([1, 2], false), false);
  assert.strictEqual(W.reanchor([1, 2, "b"], true), false);
  assert.strictEqual(W.reanchor([1, 2], true), true);
  assert.strictEqual(W.reanchor([1, 2, "b"], false), true);
  // No place yet: a window growing up takes its default spot's bottom edge; one growing down needs none.
  assert.strictEqual(W.reanchor(undefined, true), true);
  assert.strictEqual(W.reanchor(undefined, false), false);
  for (const bad of [[1], [1, "2"], [1, 2, "x"], [1, 2, "b", 4], null, {}]) assert.strictEqual(W.posOk(bad), false);
});

// New installs drag by the title bar; an install saved before keeps its choice (off if never set).
test("drag by the title bar is on for a new install only", () => {
  const src = fs.readFileSync(path.join(__dirname, "ui.js"), "utf8");
  assert.match(src, /win: \{\}, dragFree: true,/, "the fresh-install default");
  assert.match(src, /dragFree: s\.dragFree === true,/, "restore keeps a saved install's choice");
});

test("Only in WvW is kept on restore", () => {
  assert.deepStrictEqual(W.normalize({a: {wvw: true}, b: {wvw: false}, c: {wvw: 1}}), {a: {wvw: true}, b: {wvw: false}});
});

test("inWvw: WvW maps and Armistice Bastion; null when the feed doesn't say", () => {
  assert.strictEqual(W.inWvw({map: 38, type: 9, mode: "wvw"}), true);
  assert.strictEqual(W.inWvw({map: 1315, type: 18, mode: "pve"}), true, "Armistice Bastion");
  assert.strictEqual(W.inWvw({map: 1315, type: null, mode: null}), true, "Armistice by map id alone");
  assert.strictEqual(W.inWvw({map: 18, type: 5, mode: "pve"}), false, "Divinity's Reach");
  assert.strictEqual(W.inWvw({map: 350, type: 2, mode: "pvp"}), false);
  assert.strictEqual(W.inWvw({map: 18, type: null, mode: null}), null, "older DLL");
  assert.strictEqual(W.inWvw(null), null);
});

test("ui.js hides Only in WvW windows off WvW, but not while arranging", () => {
  const src = fs.readFileSync(path.join(__dirname, "ui.js"), "utf8");
  assert.match(src, /if \(wvwHidden\(w\)\) continue;/);
  assert.match(src, /if \(ui\.inWvw \|\| ui\.editing\) return false;/);
});
