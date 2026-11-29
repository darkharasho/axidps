const test = require("node:test");
const assert = require("node:assert");
const A = require("./atlas.js");

const W = 2048, H = 2048, GAP = 4;
const it = (id, w, h, hub) => ({id, w, h, hub: !!hub});
const overlaps = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
function check(items, slots) {
  for (const x of items) {
    const s = slots.get(x.id);
    assert.ok(s && x.w <= s.w && x.h <= s.h, `${x.id} fits its slot`);
  }
  const all = [...slots.values()];
  for (let i = 0; i < all.length; i++) for (let j = i + 1; j < all.length; j++)
    assert.ok(!overlaps(all[i], all[j]), "slots never overlap");
}

test("first pack puts each window in the lowest, then leftmost, free room", () => {
  const items = [it("a", 300, 200), it("b", 400, 100), it("c", 1500, 50)];
  const s = A.pack(items, new Map(), W, H, GAP);
  check(items, s);
  assert.deepStrictEqual([s.get("a").x, s.get("a").y], [0, 0]);
  assert.ok(s.get("b").x > 300 && s.get("b").y === 0);
  assert.ok(s.get("c").y > 0, "a window too wide for the top goes below");
});

test("a window changing size never moves the others", () => {
  const items = [it("meter", 300, 200), it("perf", 120, 20), it("boons", 400, 300)];
  const first = A.pack(items, new Map(), W, H, GAP);
  // The perf readout blanks (narrower), then comes back.
  for (const w of [60, 120, 120 + A.GROW_W]) {
    const next = A.pack([items[0], it("perf", w, 20), items[2]], first, W, H, GAP);
    assert.deepStrictEqual(next.get("meter"), first.get("meter"));
    assert.deepStrictEqual(next.get("perf"), first.get("perf"));
    assert.deepStrictEqual(next.get("boons"), first.get("boons"));
  }
});

test("a window that outgrows its slot moves alone", () => {
  const items = [it("meter", 300, 200), it("perf", 120, 20), it("boons", 400, 300)];
  const first = A.pack(items, new Map(), W, H, GAP);
  const grown = [items[0], it("perf", 600, 20), items[2]];
  const next = A.pack(grown, first, W, H, GAP);
  check(grown, next);
  assert.deepStrictEqual(next.get("meter"), first.get("meter"));
  assert.deepStrictEqual(next.get("boons"), first.get("boons"));
  assert.notDeepStrictEqual(next.get("perf"), first.get("perf"));
});

test("closing a window leaves the others where they are; a new one takes free room", () => {
  const items = [it("a", 300, 200), it("b", 300, 200), it("c", 300, 200)];
  const first = A.pack(items, new Map(), W, H, GAP);
  const two = A.pack([items[0], items[2]], first, W, H, GAP);
  assert.deepStrictEqual(two.get("c"), first.get("c"));
  assert.strictEqual(two.has("b"), false);
  const withD = [items[0], items[2], it("d", 250, 150)];
  const three = A.pack(withD, two, W, H, GAP);
  check(withD, three);
  assert.deepStrictEqual(three.get("a"), first.get("a"));
  assert.deepStrictEqual(three.get("c"), first.get("c"));
});

test("the hub goes where the most room is left below, and holds that column", () => {
  const items = [it("a", 600, 900), it("b", 600, 300), it("hub", 700, 500, true)];
  const s = A.pack(items, new Map(), W, H, GAP);
  check(items, s);
  const hub = s.get("hub");
  assert.strictEqual(hub.y, 0, "beside the windows, where nothing is above it");
  assert.strictEqual(hub.y + hub.h, H, "down to the bottom");
  // A window opened later doesn't land under the hub.
  const more = items.concat(it("c", 200, 200));
  const s2 = A.pack(more, s, W, H, GAP);
  check(more, s2);
  assert.deepStrictEqual(s2.get("hub"), hub);
});

test("when nothing else fits, everything is packed again in order", () => {
  const big = [it("a", 1000, 1000), it("b", 1000, 1000), it("c", 1000, 1000)];
  const first = A.pack(big, new Map(), W, H, GAP);
  // b grows to the full width: no free room, so the rows are laid out again.
  const grown = [big[0], it("b", 2000, 1000), big[2]];
  const s = A.pack(grown, first, W, H, GAP);
  assert.deepStrictEqual([s.get("a").x, s.get("a").y], [0, 0]);
  assert.strictEqual(s.get("b").x, 0);
  assert.ok(s.get("c").y + 1000 > H, "a window past the bottom doesn't fit (ui.js closes it)");
});
