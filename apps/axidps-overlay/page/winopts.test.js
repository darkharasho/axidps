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
