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

// A saved with one profile whose layout uses custom window c1 (merged with the meter).
const withProfile = () => {
  const s = saved();
  s.custom = [{id: "c1", name: "Heals"}, {id: "c2", name: "Unused"}];
  s.cfg = {c1: {sortKey: "healing"}, c2: {x: 1}, meter: {cols: ["dps"]}};
  s.profiles = [{id: "p1", name: "Healer", chars: ["Ann"], layout: {
    open: {meter: true, c1: true}, pos: {meter: [10, 20], c1: [30, 40]}, width: {c1: 300}, win: {c1: {foot: false}},
    noFight: {}, groups: [{id: 1, cells: [{k: "meter", r: 0, c: 0}, {k: "c1", r: 1, c: 0}]}]}}];
  s.profile = "p1";
  return s;
};

test("export then import round-trips a layout", () => {
  const src = withProfile(), code = P.exportCode(src, "p1");
  assert.match(code, /^axidps-profile:1:[A-Za-z0-9+/=]+$/);
  const dst = {profiles: [], custom: [], cfg: {}};
  const r = P.importCode(dst, code, 16);
  assert.ok(!r.error, r.error);
  assert.deepStrictEqual(r.profile.layout, src.profiles[0].layout);
  assert.strictEqual(r.profile.id, "p1");
  assert.strictEqual(r.profile.name, "Healer");
  assert.deepStrictEqual(r.profile.chars, []);
  assert.deepStrictEqual(r.custom, [{id: "c1", name: "Heals"}], "only the windows the layout uses");
  assert.deepStrictEqual(r.cfg, {c1: {sortKey: "healing"}}, "their view settings go along");
  assert.deepStrictEqual(r.idMap, {c1: "c1"});
});

test("export takes unicode names and an unknown profile gives nothing", () => {
  const src = withProfile();
  src.profiles[0].name = "Heiler ✦ Ü";
  src.custom[0].name = "Wärme";
  const r = P.importCode({profiles: [], custom: []}, P.exportCode(src, "p1"), 16);
  assert.strictEqual(r.profile.name, "Heiler ✦ Ü");
  assert.strictEqual(r.custom[0].name, "Wärme");
  assert.strictEqual(P.exportCode(src, "p9"), "");
});

test("import renames on clash and re-ids custom windows", () => {
  const src = withProfile(), code = "  " + P.exportCode(src, "p1") + "\n";
  const dst = withProfile();
  dst.custom = [{id: "c1", name: "Mine"}];
  const before = JSON.parse(JSON.stringify(dst));
  const r = P.importCode(dst, code, 16);
  assert.ok(!r.error, r.error);
  assert.deepStrictEqual(dst, before, "import itself changes nothing");
  assert.strictEqual(r.profile.name, "Healer 2");
  assert.strictEqual(r.profile.id, "p2");
  assert.deepStrictEqual(r.idMap, {c1: "c2"});
  assert.deepStrictEqual(r.custom, [{id: "c2", name: "Heals"}]);
  assert.deepStrictEqual(r.cfg, {c2: {sortKey: "healing"}});
  const l = r.profile.layout;
  assert.deepStrictEqual(l.open, {meter: true, c2: true});
  assert.deepStrictEqual(l.pos, {meter: [10, 20], c2: [30, 40]});
  assert.deepStrictEqual(l.width, {c2: 300});
  assert.deepStrictEqual(l.win, {c2: {foot: false}});
  assert.deepStrictEqual(l.groups[0].cells.map(c => c.k), ["meter", "c2"]);
});

test("import drops layout keys for custom windows the code doesn't carry", () => {
  const src = withProfile();
  src.profiles[0].layout.pos.c7 = [1, 1];
  src.profiles[0].layout.groups[0].cells.push({k: "c7", r: 2, c: 0});
  const r = P.importCode({profiles: [], custom: [{id: "c7"}]}, P.exportCode(src, "p1"), 16);
  assert.ok(!("c7" in r.profile.layout.pos));
  assert.deepStrictEqual(r.profile.layout.groups[0].cells.map(c => c.k), ["meter", "c1"]);
});

test("bad codes change nothing", () => {
  const src = withProfile(), code = P.exportCode(src, "p1");
  const full = withProfile();
  full.profiles = Array.from({length: P.MAX}, (_, i) => ({id: "p" + (i + 1), name: "n" + i, chars: [], layout: {}}));
  const tight = withProfile();
  tight.custom = [{id: "c1"}];
  const cases = [
    [withProfile(), ""], [withProfile(), "hello"], [withProfile(), null],
    [withProfile(), "axidps-profile:9:" + code.split(":")[2]],
    [withProfile(), "axidps-profile:1:%%%"],
    [withProfile(), "axidps-profile:1:" + Buffer.from("not json").toString("base64")],
    [withProfile(), "axidps-profile:1:" + Buffer.from("[1,2]").toString("base64")],
    [withProfile(), "axidps-profile:1:" + Buffer.from('{"name":{"toString":1},"layout":{}}').toString("base64")],
    [tight, code, 1], [full, code],
  ];
  for (const [s, text, max] of cases) {
    const before = JSON.parse(JSON.stringify(s));
    const r = P.importCode(s, text, max || 16);
    assert.ok(typeof r.error === "string" && /^[A-Z].*\.$/.test(r.error), `${text}: ${r.error}`);
    assert.ok(!r.profile);
    assert.deepStrictEqual(s, before);
  }
  assert.match(P.importCode(withProfile(), "hello", 16).error, /isn't an axidps profile code/);
  assert.match(P.importCode(withProfile(), "axidps-profile:9:abc", 16).error, /newer axidps/);
  assert.match(P.importCode(tight, code, 1).error, /no room for 1 more custom window/);
  assert.match(P.importCode(full, code, 16).error, /already have 12 profiles/);
});

test("dropId takes a removed custom window out of every profile", () => {
  const s = {profiles: [
    {id: "p1", name: "a", chars: [], layout: {open: {c3: true, meter: true}, pos: {c3: [1, 2]}, width: {c3: 300}, win: {c3: {}},
      noFight: {c3: true}, groups: [{id: 1, cells: [{k: "meter", r: 0, c: 0}, {k: "c3", r: 1, c: 0}]}]}},
    {id: "p2", name: "b", chars: [], layout: {open: {c4: true}}},
    {id: "p3", name: "c", chars: [], layout: null},
  ]};
  P.dropId(s, "c3");
  const l = s.profiles[0].layout;
  for (const k of ["open", "pos", "width", "win", "noFight"]) assert.ok(!("c3" in l[k]), k);
  assert.ok(l.open.meter);
  assert.deepStrictEqual(l.groups[0].cells.map(c => c.k), ["meter"]);
  assert.deepStrictEqual(s.profiles[1].layout, {open: {c4: true}});
  // Once gone, an import that takes c3 again doesn't inherit the old window's place.
  const r = P.importCode(Object.assign({custom: []}, s), P.exportCode({profiles: [{id: "p1", name: "x", layout: {open: {c9: true}}}],
    custom: [{id: "c9"}], cfg: {}}, "p1"), 16);
  assert.strictEqual(r.idMap.c9, "c1");
  P.dropId({}, "c3"); // no profiles: nothing to do
});

test("import never throws on a crafted code", () => {
  const enc = o => "axidps-profile:1:" + Buffer.from(JSON.stringify(o)).toString("base64");
  for (const o of [{name: {toString: 1}, layout: {}}, {name: [1], layout: {}}, {name: "x", layout: {groups: [{cells: [null, 5]}], pos: 3}, custom: [null, 7]}]) {
    let r;
    assert.doesNotThrow(() => { r = P.importCode({profiles: []}, enc(o), 16); });
    assert.ok(r.profile || typeof r.error === "string");
  }
  // Names on disk that aren't text don't throw either.
  assert.strictEqual(P.normalize([{id: "p1", name: {toString: 1}}])[0].name, "Profile");
});
