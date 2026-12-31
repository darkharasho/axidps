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
  assert.strictEqual(P.match(list, "Ann", "pve", "p2").id, "p1");
  assert.strictEqual(P.match(list, "Bo", "pve", "p2"), null);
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

// ---- game modes ----
const pf = (id, chars, modes) => ({id, name: id, chars: chars || [], modes: modes || [], layout: {}});

test("normalize keeps known modes, once across profiles", () => {
  const list = P.normalize([{id: "p1", modes: ["pvp", "x", "pvp"]}, {id: "p2", modes: ["pvp", "wvw"]}]);
  assert.deepStrictEqual(list.map(p => p.modes), [["pvp"], ["wvw"]]);
  assert.deepStrictEqual(P.create([], saved(), "x").modes, []);
});

test("a mode belongs to one profile", () => {
  let list = [pf("p1"), pf("p2")];
  list = P.toggleMode(list, "p1", "wvw");
  list = P.toggleMode(list, "p2", "wvw");
  assert.deepStrictEqual(list.map(p => p.modes), [[], ["wvw"]]);
  list = P.toggleMode(list, "p2", "wvw");
  assert.deepStrictEqual(list.map(p => p.modes), [[], []]);
});

test("match prefers character and mode, then mode, then character", () => {
  const list = [pf("A", ["Ann"]), pf("M", [], ["wvw"]), pf("B", ["Ann"], ["wvw"])];
  assert.strictEqual(P.match(list, "Ann", "wvw", "").id, "B");
  assert.strictEqual(P.match(list, "Bo", "wvw", "").id, "M");
  assert.strictEqual(P.match(list, "Ann", "pve", "").id, "A");
  assert.strictEqual(P.match(list, "Bo", "pve", ""), null);
});

test("a tie keeps the active profile", () => {
  const list = [pf("p1", ["Ann"]), pf("p2", ["Ann"])];
  assert.strictEqual(P.match(list, "Ann", "pve", "p2").id, "p2");
  assert.strictEqual(P.match(list, "Ann", "pve", "").id, "p1");
});

test("decide switches in and goes back home", () => {
  const list = [pf("Main"), pf("PvP", [], ["pvp"])];
  assert.deepStrictEqual(P.decide(list, {char: "Ann", mode: "pvp", active: "Main", home: "", auto: false}),
    {id: "PvP", home: "Main", auto: true});
  assert.deepStrictEqual(P.decide(list, {char: "Ann", mode: "pve", active: "PvP", home: "Main", auto: true}),
    {id: "Main", home: "Main", auto: false});
  assert.strictEqual(P.decide(list, {char: "Ann", mode: "pve", active: "Main", home: "Main", auto: false}), null);
});

test("decide waits for the character and mode", () => {
  const list = [pf("Main"), pf("PvP", [], ["pvp"])];
  assert.strictEqual(P.decide(list, {char: "", mode: "pvp", active: "Main", home: "", auto: false}), null);
  assert.strictEqual(P.decide(list, {char: "Ann", mode: null, active: "Main", home: "", auto: false}), null);
  const chars = [pf("Main"), pf("Alt", ["Ann"])];
  assert.deepStrictEqual(P.decide(chars, {char: "Ann", mode: null, active: "Main", home: "", auto: false}),
    {id: "Alt", home: "Main", auto: true});
});

test("a mode profile never becomes home", () => {
  const list = [pf("Main"), pf("PvP", [], ["pvp"]), pf("WvW", [], ["wvw"])];
  assert.deepStrictEqual(P.useManually(list, "PvP", "Main"), {home: "Main", auto: true});
  assert.deepStrictEqual(P.useManually(list, "Main", "x"), {home: "Main", auto: false});
  assert.deepStrictEqual(P.decide(list, {char: "Ann", mode: "wvw", active: "PvP", home: "Main", auto: true}),
    {id: "WvW", home: "Main", auto: true});
});

test("home gone: back to a profile with no modes", () => {
  const list = [pf("PvP", [], ["pvp"]), pf("Main"), pf("Other")];
  assert.deepStrictEqual(P.decide(list, {char: "Ann", mode: "pve", active: "PvP", home: "p9", auto: true}),
    {id: "Main", home: "Main", auto: false});
  const only = [pf("PvP", [], ["pvp"]), pf("WvW", [], ["wvw"])];
  assert.deepStrictEqual(P.decide(only, {char: "Ann", mode: "pve", active: "PvP", home: "p9", auto: true}),
    {id: "WvW", home: "WvW", auto: false}, "never stays in the empty profile");
  assert.strictEqual(P.decide([pf("PvP", [], ["pvp"])], {char: "Ann", mode: "pve", active: "PvP", home: "", auto: true}), null);
});

test("describe says when a profile switches in", () => {
  assert.strictEqual(P.describe(pf("a")), "Any character");
  assert.strictEqual(P.describe(pf("a", ["Ann", "Bo"])), "Switches in for Ann, Bo");
  assert.strictEqual(P.describe(pf("a", [], ["pve", "wvw"])), "Switches in for WvW and PvE");
  assert.strictEqual(P.describe(pf("a", ["Ann"], ["pvp"])), "Switches in for Ann in PvP");
});

test("codes carry modes but never take one", () => {
  const src = withProfile();
  src.profiles[0].modes = ["pvp"];
  const code = P.exportCode(src, "p1");
  const taken = P.importCode({profiles: [pf("p1", [], ["pvp"])], custom: []}, code, 16);
  assert.deepStrictEqual(taken.profile.modes, []);
  const free = P.importCode({profiles: [pf("p1")], custom: []}, code, 16);
  assert.deepStrictEqual(free.profile.modes, ["pvp"]);
});

// ---- Hide in PvP matches -> a PvP profile ----
test("Hide in PvP matches becomes an empty PvP profile", () => {
  const s = Object.assign(saved(), {pvpHide: true});
  assert.strictEqual(P.migratePvpHide(s, ["meter", "c1"]), true);
  assert.deepStrictEqual(s.profiles.map(p => p.name), ["Default", "PvP"]);
  const [def, pvp] = s.profiles;
  assert.deepStrictEqual(pvp.layout.open, {meter: false, support: false, c1: false});
  assert.deepStrictEqual(pvp.modes, ["pvp"]);
  assert.deepStrictEqual(pvp.layout.pos, {meter: [10, 20]}, "places kept");
  assert.deepStrictEqual(def.layout.open, {meter: true, support: false});
  assert.strictEqual(s.profile, def.id);
  assert.strictEqual(s.profileHome, def.id);
  assert.strictEqual(s.pvpHide, false);
});

test("with profiles, only PvP is added", () => {
  const s = Object.assign(saved(), {pvpHide: true, profiles: [pf("p1")], profile: "p1"});
  assert.strictEqual(P.migratePvpHide(s, ["meter"]), true);
  assert.strictEqual(s.profiles.length, 2);
  assert.strictEqual(s.profile, "p1");
});

test("at the limit Hide in PvP matches stays", () => {
  const s = Object.assign(saved(), {pvpHide: true, profiles: Array.from({length: P.MAX}, (_, i) => pf("p" + (i + 1)))});
  assert.strictEqual(P.migratePvpHide(s, ["meter"]), false);
  assert.strictEqual(s.pvpHide, true);
  assert.strictEqual(s.profiles.length, P.MAX);
});

test("a profile listing PvP already just clears it", () => {
  const s = Object.assign(saved(), {pvpHide: true, profiles: [pf("p1", [], ["pvp"])]});
  assert.strictEqual(P.migratePvpHide(s, ["meter"]), true);
  assert.strictEqual(s.profiles.length, 1);
  assert.strictEqual(s.pvpHide, false);
});

test("off: nothing changes", () => {
  const s = saved();
  assert.strictEqual(P.migratePvpHide(s, ["meter"]), false);
  assert.strictEqual(s.profiles, undefined);
});

// ---- final review fixes ----
test("the switch key waits out a missing character and ignores past fights", () => {
  assert.strictEqual(P.autoKey("Ann", "wvw"), "Ann|wvw");
  assert.strictEqual(P.autoKey("", "wvw"), "", "a map load drops the own row for a moment");
  assert.strictEqual(P.liveChar({players: [{name: "Ann", me: true}]}), "Ann");
  assert.strictEqual(P.liveChar({past: 3, players: [{name: "Alt", me: true}]}), "", "a past fight's recorder isn't you");
  assert.strictEqual(P.liveChar(null), "");
});

test("leaving a mode with every profile listing one still leaves the empty profile", () => {
  const list = [pf("Main", [], ["pve"]), pf("PvP", [], ["pvp"])];
  assert.deepStrictEqual(P.decide(list, {char: "Ann", mode: "wvw", active: "PvP", home: "Main", auto: true}),
    {id: "Main", home: "Main", auto: false});
  assert.deepStrictEqual(P.decide(list, {char: "Ann", mode: "wvw", active: "PvP", home: "", auto: true}),
    {id: "Main", home: "Main", auto: false}, "home gone: any other profile");
});

test("what a window counts travels in a profile code", () => {
  const src = withProfile();
  src.profiles[0].layout.win = {c1: {counts: "all"}, meter: {counts: "players"}};
  const dst = {profiles: [], custom: [], cfg: {}};
  const r = P.importCode(dst, P.exportCode(src, "p1"), 16);
  assert.ok(!r.error, r.error);
  const got = Object.values(r.profile.layout.win).map(o => o.counts).sort();
  assert.deepStrictEqual(got, ["all", "players"]);
});
