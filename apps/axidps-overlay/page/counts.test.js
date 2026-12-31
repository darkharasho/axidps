const test = require("node:test");
const assert = require("node:assert");
const C = require("./counts.js");

const rows = damage => [{name: "A", damage}];
const meter = (state, damage, ms = 1000) => ({state, fight: {duration_ms: ms, map: 38}, players: rows(damage)});
const main = extra => Object.assign({state: "fight", fight: {duration_ms: 5}, players: rows(1), relay: "r", past: null}, extra);
const at = extra => Object.assign({same: false, inWvw: true, cleared: false}, extra);

test("a window with no choice of its own draws the ordinary feed", () => {
  const c = C.create(), m = main();
  c.update({all: meter("fight", 900)});
  assert.strictEqual(c.view("", m, at()), m);
  assert.strictEqual(c.cleared("", m, at({cleared: true})), true);
});

test("a window draws its own meter's state, clock and players, and the rest of the feed", () => {
  const c = C.create();
  c.update({all: meter("fight", 900, 7000), players: meter("last", 20)});
  const v = c.view("all", main(), at());
  assert.deepStrictEqual([v.state, v.fight.duration_ms, v.players, v.relay], ["fight", 7000, rows(900), "r"]);
  assert.deepStrictEqual(c.view("players", main(), at()).players, rows(20));
  // Also once Combat & logs says the same: the meter finishes its fight first.
  assert.deepStrictEqual(c.view("all", main(), at({same: true})).players, rows(900));
});

test("no feed yet, and a past fight, are shown as they are", () => {
  const c = C.create(), past = main({past: 9});
  c.update({all: meter("fight", 900)});
  assert.strictEqual(c.view("all", null, at()), null);
  assert.strictEqual(c.view("all", past, at()), past);
  c.clear();
  assert.strictEqual(c.cleared("all", past, at()), false);
});

test("without its meter: the ordinary feed when they count the same, else nothing", () => {
  const c = C.create(), m = main();
  c.update(undefined);
  assert.strictEqual(c.view("all", m, at({same: true})), m);
  assert.strictEqual(c.view("all", m, at({inWvw: false})), m);
  assert.strictEqual(c.cleared("all", m, at({same: true, cleared: true})), true);
  const v = c.view("all", m, at());
  assert.deepStrictEqual([v.state, v.fight, v.players, v.relay], ["idle", null, [], "r"]);
  assert.strictEqual(c.cleared("all", m, at({cleared: true})), false);
});

test("a meter keeps its own last fight up until the new one has numbers", () => {
  const c = C.create();
  c.update({all: meter("last", 900)});
  c.update({all: meter("fight", 0)});
  const v = c.view("all", main(), at());
  assert.deepStrictEqual([v.state, v.players], ["last", rows(900)]);
  c.update({all: meter("fight", 3)});
  assert.deepStrictEqual(c.view("all", main(), at()).players, rows(3));
});

// At a tower with no enemy players the ordinary fight restarts every 30 s; the meter's runs on.
test("Clear fight holds until the meter's own next fight, whatever the ordinary one does", () => {
  const c = C.create();
  c.update({all: meter("fight", 900)});
  c.clear();
  assert.strictEqual(c.cleared("all", main(), at({cleared: true})), true);
  c.update({all: meter("fight", 950)});
  assert.strictEqual(c.cleared("all", main({state: "last"}), at()), true);
  assert.strictEqual(c.cleared("all", main(), at()), true, "the ordinary meter's new fight");
  c.update({all: meter("last", 950)});
  assert.strictEqual(c.cleared("all", main(), at()), true);
  c.update({all: meter("fight", 5)});
  assert.strictEqual(c.cleared("all", main(), at()), false);
  assert.deepStrictEqual(c.view("all", main(), at()).players, rows(5));
});

test("a meter that starts after Clear fight, or comes back, starts fresh", () => {
  const c = C.create();
  c.clear();
  c.update({all: meter("fight", 900)});
  assert.strictEqual(c.cleared("all", main(), at({cleared: true})), false);
  c.update({all: meter("last", 900)});
  c.update({});
  c.update({all: meter("fight", 0)});
  const v = c.view("all", main(), at());
  assert.deepStrictEqual([v.state, v.players], ["fight", rows(0)], "not the last fight from before");
});

test("sameAs: whether a choice counts what Combat & logs does", () => {
  const t = [["players", false, false], ["all", true, true], ["", true, false]];
  for (const [m, g, n] of t) assert.strictEqual(C.sameAs(m, g, n), true, m);
  for (const [m, g, n] of [["players", true, false], ["players", false, true], ["all", true, false], ["all", false, false]])
    assert.strictEqual(C.sameAs(m, g, n), false, m);
});

test("the choices, in order", () => {
  assert.deepStrictEqual(C.MODES, [["", "Same as Combat & logs"], ["players", "Players only"], ["all", "Everything"]]);
});

// Core drops a meter once it isn't needed: Combat & logs now counts the same, or the player left
// WvW. The ordinary meter's last fight is only the tail of the siege (it restarts every 30 s).
test("a finished siege's numbers stay up after core drops its meter, until the next fight", () => {
  for (const seen of ["last", "fight"]) {
    const c = C.create(), same = at({same: true}), ended = main({state: "last"});
    c.update({all: meter(seen, 54500, 99000)}, main());
    c.update(undefined, ended);
    const v = c.view("all", ended, same);
    assert.deepStrictEqual([v.state, v.fight.duration_ms, v.players], ["last", 99000, rows(54500)], seen);
    assert.deepStrictEqual(c.view("all", ended, at({inWvw: false})).players, rows(54500), "off WvW maps");
    const next = main({players: rows(3)});
    c.update(undefined, next);
    assert.strictEqual(c.view("all", next, same), next, "the ordinary meter's next fight");
  }
});

test("a dropped meter's numbers go with a character swap, not with a past fight", () => {
  const c = C.create(), same = at({same: true}), ended = main({state: "last"});
  c.update({all: meter("last", 900)}, ended);
  c.update(undefined, main({past: 4, state: "fight"}));
  c.update(undefined, ended);
  assert.deepStrictEqual(c.view("all", ended, same).players, rows(900));
  const idle = main({state: "idle"});
  c.update(undefined, idle);
  assert.strictEqual(c.view("all", idle, same), idle);
});

test("Clear fight still holds on a dropped meter's window", () => {
  const c = C.create(), ended = main({state: "last"});
  c.update({all: meter("last", 900)}, ended);
  c.clear();
  c.update(undefined, ended);
  assert.strictEqual(c.cleared("all", ended, at({same: true, cleared: true})), true);
});

test("show() takes Clear fight back, as picking a fight does", () => {
  const c = C.create();
  c.update({all: meter("fight", 900)}, main());
  c.clear();
  c.show();
  assert.strictEqual(c.cleared("all", main(), at()), false);
  assert.deepStrictEqual(c.view("all", main(), at()).players, rows(900));
});
