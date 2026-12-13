const test = require("node:test");
const assert = require("node:assert");
const H = require("./hold.js");

const feed = (state, players, extra) => Object.assign({state, fight: {duration_ms: 1000}, players,
  timeline: null, healing: null, detail: null, fights: [], relay: null}, extra);
const hit = [{name: "A", damage: 900, taken: 0}];
const zero = [{name: "A", damage: 0, taken: 0, healing: 40, boons: [{id: 740, up: 1}]}];

test("a new fight with nothing counted keeps the last one up", () => {
  const h = H.create(), last = feed("last", hit);
  assert.strictEqual(h.view(last), last);
  const v = h.view(feed("fight", zero, {relay: "r"}));
  assert.strictEqual(v.state, "last");
  assert.strictEqual(v.held, true);
  assert.deepStrictEqual(v.players, hit);
  assert.strictEqual(v.relay, "r", "everything but the stats comes from the feed");
  // It ended with nothing counted: still the last real one.
  assert.deepStrictEqual(h.view(feed("last", zero)).players, hit);
});

test("the first counted number shows the new fight, however short", () => {
  const h = H.create();
  h.view(feed("last", hit));
  const f = feed("fight", [{name: "B", taken: 120}]);
  assert.strictEqual(h.view(f), f);
  const ended = feed("last", [{name: "B", taken: 120}]);
  assert.strictEqual(h.view(ended), ended);
  assert.deepStrictEqual(h.view(feed("fight", zero)).players, ended.players, "it is the one kept now");
});

test("healing and boons alone don't count", () => {
  assert.strictEqual(H.hasNumbers(feed("fight", zero)), false);
  assert.strictEqual(H.hasNumbers(feed("fight", [{cc: 1}])), true);
  assert.strictEqual(H.hasNumbers(feed("fight", null)), false);
});

test("nothing kept yet: the feed as it is", () => {
  const h = H.create(), f = feed("fight", zero);
  assert.strictEqual(h.view(f), f);
});

test("idle, a past fight and drop() let go", () => {
  const h = H.create();
  h.view(feed("last", hit));
  const past = feed("last", zero, {past: 7});
  assert.strictEqual(h.view(past), past);
  assert.strictEqual(h.view(feed("fight", zero)).held, true, "a past fight keeps the hold");
  h.view(feed("idle", zero));
  const f = feed("fight", zero);
  assert.strictEqual(h.view(f), f);
  h.view(feed("last", hit));
  h.drop();
  assert.strictEqual(h.view(f), f);
});

test("details stay with the held fight only for the same player", () => {
  const h = H.create();
  h.view(feed("last", hit, {detail: {account: "a.1", v: "old"}}));
  assert.deepStrictEqual(h.view(feed("fight", zero, {detail: {account: "a.1", v: "new"}})).detail, {account: "a.1", v: "old"});
  assert.strictEqual(h.view(feed("fight", zero, {detail: {account: "b.2", v: "new"}})).detail, null);
});

test("details of the held fight come from core's copy, for any player", () => {
  const h = H.create();
  const last = feed("last", hit, {detail: {account: "a.1", v: "old"}});
  last.fight = {duration_ms: 42000};
  h.view(last);
  // A player clicked after the fight ended: core sends their breakdown of the kept fight.
  const now = feed("fight", zero, {detail: {account: "b.2", v: "new"}, held_detail: {account: "b.2", v: "held"}, held_ms: 42000});
  assert.deepStrictEqual(h.view(now).detail, {account: "b.2", v: "held"});
  // Core's copy is of another fight (a too-short one kept nothing): not used.
  const other = feed("fight", zero, {detail: {account: "a.1", v: "new"}, held_detail: {account: "a.1", v: "x"}, held_ms: 900});
  assert.deepStrictEqual(h.view(other).detail, {account: "a.1", v: "old"});
});

test("pinned details of the held fight come from core's copy, else the kept fight's", () => {
  const h = H.create();
  const last = feed("last", hit, {pins: [{account: "a.1", v: "old"}, {account: "c.3", v: "oldc"}]});
  last.fight = {duration_ms: 42000};
  h.view(last);
  const now = feed("fight", zero, {pins: [{account: "b.2", v: "new"}, {account: "c.3", v: "newc"}],
    held_pins: [{account: "b.2", v: "held"}, null], held_ms: 42000});
  // b.2 from core's copy; c.3 has none there, so the kept fight's own.
  assert.deepStrictEqual(h.view(now).pins, [{account: "b.2", v: "held"}, {account: "c.3", v: "oldc"}]);
  const other = feed("fight", zero, {pins: [{account: "a.1", v: "new"}, {account: "z.9", v: "z"}],
    held_pins: [{account: "a.1", v: "x"}, null], held_ms: 900});
  assert.deepStrictEqual(h.view(other).pins, [{account: "a.1", v: "old"}, null]);
});
