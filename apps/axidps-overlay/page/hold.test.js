const test = require("node:test");
const assert = require("node:assert");
const H = require("./hold.js");

const feed = (state, s, extra) => Object.assign({state, fight: {duration_ms: s * 1000}, players: [{name: state + s}],
  timeline: null, healing: null, detail: null, fights: [], relay: null}, extra);

test("a new fight shows only once it has gone the hold", () => {
  const h = H.create(), last = feed("last", 90);
  assert.strictEqual(h.view(last, 15), last);
  const early = h.view(feed("fight", 3, {relay: "r"}), 15);
  assert.strictEqual(early.state, "last");
  assert.strictEqual(early.held, true);
  assert.deepStrictEqual(early.players, last.players);
  assert.strictEqual(early.relay, "r", "everything but the stats comes from the feed");
  const later = feed("fight", 15);
  assert.strictEqual(h.view(later, 15), later);
});

test("a fight too short to keep never replaces the last kept one", () => {
  const h = H.create(), last = feed("last", 90);
  h.view(last, 0);
  assert.strictEqual(h.view(feed("fight", 4), 0).state, "fight", "hold 0 shows the new fight at once");
  const after = h.view(feed("last", 4), 0);
  assert.deepStrictEqual(after.players, last.players);
  // A kept fight takes over.
  const next = feed("last", 40);
  assert.strictEqual(h.view(next, 15), next);
  assert.deepStrictEqual(h.view(feed("fight", 1), 15).players, next.players);
});

test("nothing kept yet: the feed as it is", () => {
  const h = H.create(), short = feed("last", 3), f = feed("fight", 1);
  assert.strictEqual(h.view(short, 15), short);
  assert.strictEqual(h.view(f, 15), f);
});

test("idle, a past fight and drop() let go", () => {
  const h = H.create();
  h.view(feed("last", 60), 15);
  const past = feed("last", 5, {past: 7});
  assert.strictEqual(h.view(past, 15), past);
  assert.strictEqual(h.view(feed("fight", 1), 15).held, true, "a past fight keeps the hold");
  h.view(feed("idle", 0), 15);
  const f = feed("fight", 1);
  assert.strictEqual(h.view(f, 15), f);
  h.view(feed("last", 60), 15);
  h.drop();
  assert.strictEqual(h.view(f, 15), f);
});

test("details stay with the held fight only for the same player", () => {
  const h = H.create();
  h.view(feed("last", 60, {detail: {account: "a.1", v: "old"}}), 15);
  assert.deepStrictEqual(h.view(feed("fight", 1, {detail: {account: "a.1", v: "new"}}), 15).detail, {account: "a.1", v: "old"});
  assert.strictEqual(h.view(feed("fight", 1, {detail: {account: "b.2", v: "new"}}), 15).detail, null);
});

test("unknown hold choices fall back to the default", () => {
  assert.strictEqual(H.secs(7), H.DEFAULT);
  assert.strictEqual(H.secs(0), 0);
  assert.strictEqual(H.secs(undefined), H.DEFAULT);
});
