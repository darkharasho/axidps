const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const L = require("./icons-lucide.js");

const near = (a, b, msg) => assert.ok(Math.abs(a - b) < 1e-6, `${msg}: ${a} vs ${b}`);
// Where an "E" operation's arc ends.
const arcEnd = ([, cx, cy, rx, ry, rot, , a1]) => {
  const x = rx * Math.cos(a1), y = ry * Math.sin(a1);
  return [cx + x * Math.cos(rot) - y * Math.sin(rot), cy + x * Math.sin(rot) + y * Math.cos(rot)];
};

test("every icon the mockup draws is here", () => {
  const mock = fs.readFileSync(path.join(__dirname, "../../../docs/design/hub-mock.html"), "utf8");
  // icon("name"), the sidebar's it(..., "name", "#colour") and the plugins' icon: "name".
  const used = new Set([...mock.matchAll(/icon\("([a-z0-9-]+)"/g)].map(m => m[1])
    .concat([...mock.matchAll(/data-lucide="([a-z0-9-]+)"/g)].map(m => m[1]))
    .concat([...mock.matchAll(/, "([a-z0-9-]+)", "#[0-9a-f]{6}"/g)].map(m => m[1]))
    .concat([...mock.matchAll(/icon: "([a-z0-9-]+)"/g)].map(m => m[1])));
  assert.ok(used.size > 30, `found ${used.size}`);
  for (const n of used) assert.ok(L.has(n), `missing ${n}`);
});

test("absolute and relative lines, H, V and Z", () => {
  assert.deepStrictEqual(L.pathOps("M3 3v18h18"), [["M", 3, 3], ["L", 3, 21], ["L", 21, 21]]);
  assert.deepStrictEqual(L.pathOps("m9 12 2 2 4-4"), [["M", 9, 12], ["L", 11, 14], ["L", 15, 10]]);
  assert.deepStrictEqual(L.pathOps("M2 2H8V8z"), [["M", 2, 2], ["L", 8, 2], ["L", 8, 8], ["Z"]]);
  assert.deepStrictEqual(L.pathOps("M1 1l1 1zl2 0"), [["M", 1, 1], ["L", 2, 2], ["Z"], ["L", 3, 1]]);
});

test("curves, with smooth ones mirroring the last control point", () => {
  assert.deepStrictEqual(L.pathOps("M0 0c1 1 2 1 3 0s2-1 3 0"),
    [["M", 0, 0], ["C", 1, 1, 2, 1, 3, 0], ["C", 4, -1, 5, -1, 6, 0]]);
  assert.deepStrictEqual(L.pathOps("M0 0q1 2 2 0t2 0"), [["M", 0, 0], ["Q", 1, 2, 2, 0], ["Q", 3, -2, 4, 0]]);
  // S after a line has no control point to mirror: the pen is the first one.
  assert.deepStrictEqual(L.pathOps("M0 0L1 0S2 1 3 0"), [["M", 0, 0], ["L", 1, 0], ["C", 1, 0, 2, 1, 3, 0]]);
});

test("arcs end where the path says, flags with or without spaces", () => {
  for (const d of ["M2 12a10 10 0 0 1 20 0", "M2 12a10 10 0 0120 0", "M4 4A3 5 30 1 0 10 9"]) {
    const ops = L.pathOps(d), e = ops.find(o => o[0] === "E");
    assert.ok(e, d);
    const [x, y] = arcEnd(e), want = d.includes("A") ? [10, 9] : [22, 12];
    near(x, want[0], d); near(y, want[1], d);
  }
  // The sweep flag picks the side: sweep 1 goes through the top here (y < 12, as y grows down).
  const top = L.pathOps("M2 12a10 10 0 0 1 20 0").find(o => o[0] === "E");
  near(top[2], 12, "centre y");
  assert.strictEqual(top[8], false);
  const bottom = L.pathOps("M2 12a10 10 0 0 0 20 0").find(o => o[0] === "E");
  assert.strictEqual(bottom[8], true);
  // Too small a radius grows to fit; a zero radius is a line.
  const grown = L.pathOps("M0 0A1 1 0 0 1 10 0").find(o => o[0] === "E");
  near(grown[3], 5, "radius");
  assert.deepStrictEqual(L.pathOps("M0 0A0 4 0 0 1 3 4"), [["M", 0, 0], ["L", 3, 4]]);
});

test("bad path data stops the path, not the page", () => {
  assert.deepStrictEqual(L.pathOps("M1 1 L2"), [["M", 1, 1]]);
  assert.deepStrictEqual(L.pathOps(""), []);
  assert.deepStrictEqual(L.pathOps("X1 1"), []);
});

test("every icon turns into canvas operations", () => {
  for (const n of L.names()) {
    const ops = L.ops(n);
    assert.ok(ops.length && ops.every(list => list.length), n);
    for (const list of ops) for (const o of list) for (const v of o.slice(1)) assert.ok(typeof v === "boolean" || Number.isFinite(v), `${n}: ${o}`);
  }
});

test("draw strokes each element in the colour and scale asked for", () => {
  const calls = [];
  const g = new Proxy({}, {
    get: (_, k) => (...a) => calls.push([k, ...a]),
    set: (_, k, v) => { calls.push(["set", k, v]); return true; },
  });
  assert.strictEqual(L.draw(g, "check", 12, "#fff"), true);
  assert.deepStrictEqual(calls.find(c => c[0] === "scale"), ["scale", 0.5, 0.5]);
  assert.ok(calls.some(c => c[0] === "set" && c[1] === "strokeStyle" && c[2] === "#fff"));
  assert.ok(calls.some(c => c[0] === "set" && c[1] === "lineCap" && c[2] === "round"));
  assert.strictEqual(calls.filter(c => c[0] === "stroke").length, L.ops("check").length);
  assert.strictEqual(calls.at(-1)[0], "restore");
  assert.strictEqual(L.draw(g, "no-such-icon", 12, "#fff"), false);
});

test("rounded rects and circles close", () => {
  const ops = L.ops("copy");
  assert.ok(ops.some(list => list.at(-1)[0] === "Z" && list.some(o => o[0] === "E")), "rounded rect");
  const circle = L.ops("check-circle-2")[0];
  assert.strictEqual(circle[1][0], "E");
  near(circle[1][7] - circle[1][6], 2 * Math.PI, "full turn");
});
