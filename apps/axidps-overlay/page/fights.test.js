const test = require("node:test");
const assert = require("node:assert");
const F = require("./fights.js");

const fights = [{id: 30, name: "EBG: Stonemist Castle", end: 0, duration_ms: 272000}, {id: 20, name: null}, {id: 10}];

test("stops start with live and skip the fight live already shows", () => {
  assert.deepStrictEqual(F.stops({fights, live_fight: null}), [null, 30, 20, 10]);
  assert.deepStrictEqual(F.stops({fights, live_fight: 30}), [null, 20, 10]);
  assert.deepStrictEqual(F.stops(null), [null]);
});

test("stepping goes older and newer and stays at the ends", () => {
  const feed = {fights, live_fight: 30};
  assert.strictEqual(F.step(feed, null, -1), 20);
  assert.strictEqual(F.step(feed, 20, -1), 10);
  assert.strictEqual(F.step(feed, 10, -1), 10);
  assert.strictEqual(F.step(feed, 10, 1), 20);
  assert.strictEqual(F.step(feed, 20, 1), null);
  assert.strictEqual(F.step(feed, null, 1), null);
  assert.strictEqual(F.step(feed, 99, -1), 20, "an unknown fight steps from live");
});

test("titles and lines", () => {
  assert.strictEqual(F.title(fights[0]), "EBG: Stonemist Castle");
  assert.strictEqual(F.title(fights[1]), "Fight");
  assert.match(F.sub(fights[0]), /^\d\d:\d\d · 4:32$/);
});

test("an ask goes stale when core shows live by itself", () => {
  assert.strictEqual(F.stale({fights, past: 20}, 20, true), false);
  assert.strictEqual(F.stale({fights, past: null, live: "fight"}, 20, true), true, "a new fight");
  assert.strictEqual(F.stale({fights, past: null}, 99, false), true, "not kept");
  assert.strictEqual(F.stale({fights, past: null, live: "fight"}, 20, false), false, "core hasn't read it yet");
  assert.strictEqual(F.stale({fights}, null, true), false);
});

test("the hub's chips are the newest few, plus the one shown", () => {
  const feed = {fights, live_fight: null};
  assert.deepStrictEqual(F.recent(feed, null, 3), {ids: [null, 30, 20], more: 1});
  assert.deepStrictEqual(F.recent(feed, 10, 3), {ids: [null, 30, 20, 10], more: 0});
  assert.deepStrictEqual(F.recent(feed, null, 9), {ids: [null, 30, 20, 10], more: 0});
});
