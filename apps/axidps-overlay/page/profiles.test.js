const test = require("node:test");
const assert = require("node:assert");
const P = require("./profiles.js");

const saved = () => ({
  open: {meter: true, support: false}, pos: {meter: [10, 20]}, width: {meter: 400}, win: {meter: {rank: false}},
  noFight: {}, groups: [{id: 1, cells: [{k: "meter", r: 0, c: 0}]}], theme: "midnight", custom: [{id: "c1"}],
});

test("a snapshot holds the layout and nothing else, as a copy", () => {
  const s = saved(), snap = P.snapshot(s);
  assert.deepStrictEqual(Object.keys(snap).sort(), [...P.KEYS].sort());
  assert.deepStrictEqual(snap.pos, {meter: [10, 20]});
  s.pos.meter[0] = 99;
  assert.deepStrictEqual(snap.pos.meter, [10, 20], "not shared with saved");
});

test("apply puts a profile's layout back and leaves the rest", () => {
  const s = saved(), p = {layout: {open: {meter: false}, pos: {}}};
  P.apply(s, p);
  assert.deepStrictEqual(s.open, {meter: false});
  assert.deepStrictEqual(s.width, {}, "missing keys empty");
  assert.deepStrictEqual(s.groups, []);
  assert.strictEqual(s.theme, "midnight");
  assert.deepStrictEqual(s.custom, [{id: "c1"}]);
});

test("normalize drops broken entries, duplicates and stray characters", () => {
  const list = P.normalize([
    {id: "p1", name: "  Healer  ", chars: ["Ann", "Ann", 3, " Bo "], layout: {open: {meter: true}, groups: "x"}},
    {id: "p1", name: "dup"}, null, {name: "no id"}, {id: "p2", name: ""},
  ]);
  assert.strictEqual(list.length, 2);
  assert.strictEqual(list[0].name, "Healer");
  assert.deepStrictEqual(list[0].chars, ["Ann", "Bo"]);
  assert.deepStrictEqual(list[0].layout.groups, []);
  assert.strictEqual(list[1].name, "Profile");
  assert.deepStrictEqual(P.normalize("nope"), []);
});

test("create names and numbers new profiles, up to the limit", () => {
  let list = [];
  const a = P.create(list, saved(), "");
  list = list.concat(a);
  const b = P.create(list, saved(), "Profile");
  assert.strictEqual(a.id, "p1");
  assert.strictEqual(b.id, "p2");
  assert.strictEqual(b.name, "Profile 2");
  const full = Array.from({length: P.MAX}, (_, i) => ({id: "p" + i, name: "n" + i, chars: []}));
  assert.strictEqual(P.create(full, saved(), "x"), null);
});

test("a character belongs to one profile and switches to it", () => {
  let list = [{id: "p1", name: "A", chars: []}, {id: "p2", name: "B", chars: ["Ann"]}];
  list = P.toggleChar(list, "p1", "Ann");
  assert.deepStrictEqual(list.map(p => p.chars), [["Ann"], []]);
  assert.strictEqual(P.forCharacter(list, "Ann", "p2").id, "p1");
  assert.strictEqual(P.forCharacter(list, "Ann", "p1"), null, "already active");
  assert.strictEqual(P.forCharacter(list, "Bo", "p2"), null);
  list = P.toggleChar(list, "p1", "Ann");
  assert.deepStrictEqual(list.map(p => p.chars), [[], []]);
});
