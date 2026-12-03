const test = require("node:test");
const assert = require("node:assert");
const I = require("./intro.js");

// 2560x1440 with the default places: Meter at (60, 220), Support beside it, Fight beside that,
// Timeline under the Meter; the button after the game's menu icons.
const WINS = [
  {id: "meter", x: 60, y: 220, w: 520, h: 330, stays: true, cap: [300, 80]},
  {id: "support", x: 586, y: 220, w: 420, h: 250, stays: false, cap: [300, 80]},
  {id: "fight", x: 1012, y: 220, w: 300, h: 300, stays: false, cap: [300, 80]},
  {id: "timeline", x: 60, y: 556, w: 430, h: 190, stays: false, cap: [300, 80]},
];
const plan = (screen = [2560, 1440], wins = WINS) => I.layout({screen, slot: [320, 0, 32], button: [320, 90], wins});
const inside = (r, s) => r.x >= 0 && r.y >= 0 && r.x + r.w <= s.w && r.y + r.h <= s.h;

test("the logo sits in the middle of the screen and the intro window fits the atlas", () => {
  const p = plan();
  assert.deepStrictEqual(p.centre, [1280, 720]);
  assert.ok(p.stage.w <= 2048 && p.stage.h <= 2048);
  assert.ok(p.stage.w >= p.centre[0] + p.halo, "the halo is inside the window");
  for (const w of p.wins) assert.ok(inside({x: w.capAt[0], y: w.capAt[1], w: w.cap[0], h: w.cap[1]}, p.stage), w.id + "'s caption is inside");
});

test("on a 4K screen the logo moves left of the middle to stay inside the atlas", () => {
  const p = plan([3840, 2160]);
  assert.ok(p.centre[0] + p.halo <= 2048, "halo inside the atlas");
  assert.ok(p.stage.w <= 2048 && p.stage.h <= 2048);
});

test("captions stay clear of the logo and of the windows already out", () => {
  const p = plan(), logo = {x: p.centre[0] - p.big * 0.6, y: p.centre[1] - p.big * 0.6, w: p.big * 1.2, h: p.big * 1.2};
  const hit = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
  p.wins.forEach((w, i) => {
    const c = {x: w.capAt[0], y: w.capAt[1], w: w.cap[0], h: w.cap[1]};
    assert.ok(!hit(c, logo), w.id + " clear of the logo");
    for (const o of p.wins.slice(0, i + 1)) assert.ok(!hit(c, o), `${w.id}'s caption clear of ${o.id}`);
  });
});

test("captionAt tries right, then below, then left, then above", () => {
  const r = {x: 100, y: 100, w: 200, h: 100};
  assert.deepStrictEqual(I.captionAt(r, [150, 50], [1000, 1000]), [314, 100]);
  assert.deepStrictEqual(I.captionAt(r, [150, 50], [400, 1000]), [100, 214], "no room right");
  assert.deepStrictEqual(I.captionAt({x: 600, y: 100, w: 200, h: 100}, [150, 50], [810, 230]), [436, 100], "left");
  assert.deepStrictEqual(I.captionAt(r, [150, 50], [400, 210]), [100, 36], "above");
  assert.deepStrictEqual(I.captionAt({x: 100, y: 20, w: 200, h: 100}, [150, 50], [320, 150]), [100, 100],
    "nothing fits: below, pushed inside");
});

test("windows go out one at a time, the ones not open fold back, then the logo flies home", () => {
  const p = plan(), s = I.schedule(p);
  for (let i = 1; i < s.wins.length; i++) assert.ok(s.wins[i].out >= s.wins[i - 1].capOut, "one by one");
  assert.strictEqual(s.wins[0].back, undefined, "the Meter stays");
  const backs = s.wins.slice(1).map(w => w.back);
  assert.ok(backs.every(b => b > s.wins[3].capOut), "after the last caption");
  assert.ok(backs[2] < backs[1] && backs[1] < backs[0], "the last out folds back first");
  assert.ok(s.fly > Math.max(...backs) && s.land > s.fly && s.end > s.land);
});

test("each window peels off the logo's bar and ends at its own place", () => {
  const p = plan(), s = I.schedule(p);
  const w = p.wins[1], e = s.wins[1];
  assert.deepStrictEqual(I.frame(p, s, e.out - 1).wins[1].win.opacity, 0);
  const start = I.frame(p, s, e.out + 1).wins[1].ghost;
  assert.ok(Math.abs(start.x - w.bar.x) < 2 && Math.abs(start.w - w.bar.w) < 2 && Math.abs(start.h - w.bar.h) < 2, "starts as the bar");
  const mid = I.frame(p, s, e.out + I.T.morph * 0.5).wins[1];
  assert.ok(mid.ghost && mid.ghost.opacity > 0.5 && mid.win.opacity === 0, "midway: the glowing bar, not the window yet");
  const end = I.frame(p, s, e.out + I.T.morph + 1).wins[1];
  assert.strictEqual(end.ghost, null);
  assert.strictEqual(end.win.opacity, 1);
  assert.strictEqual(end.win.scale, 1);
  // Folded back: gone again, the Meter still there.
  const after = I.frame(p, s, s.fly);
  assert.strictEqual(after.wins[1].win.opacity, 0);
  assert.strictEqual(after.wins[0].win.opacity, 1);
});

test("the logo lands on the button's place in the button's own colours", () => {
  const p = plan(), s = I.schedule(p);
  const a = I.frame(p, s, s.land);
  assert.ok(Math.abs(a.logo.x - 336) < 0.5 && Math.abs(a.logo.y - 16) < 0.5 && Math.abs(a.logo.size - 32) < 0.5);
  assert.strictEqual(a.logo.accent, 0);
  assert.ok(I.frame(p, s, s.fly - 1).logo.accent === 1);
  assert.ok(I.frame(p, s, s.land + 500).button.opacity > 0.9, "the button's caption");
  assert.strictEqual(I.frame(p, s, s.end).done, true);
  assert.strictEqual(I.frame(p, s, s.end - 1).done, false);
});

test("the logo blooms from nothing, overshoots a little and settles", () => {
  const p = plan(), s = I.schedule(p);
  assert.strictEqual(I.frame(p, s, 0).logo.opacity, 0);
  const sizes = [400, 600, 800, 1000, 1300].map(t => I.frame(p, s, t).logo.size);
  assert.ok(Math.max(...sizes) > p.big && Math.abs(sizes[4] - p.big) < 0.5);
});

test("with every window open none fold back", () => {
  const p = plan(undefined, WINS.map(w => Object.assign({}, w, {stays: true}))), s = I.schedule(p);
  assert.ok(s.wins.every(w => w.back === undefined));
  assert.strictEqual(s.fly, I.T.first + 4 * (I.T.morph + I.T.read));
});

test("the sample fight is the same every time and has what the windows read", () => {
  const a = I.feed(), b = I.feed();
  assert.deepStrictEqual(a, b);
  assert.strictEqual(a.players.length, 10);
  for (const k of ["damage", "dps", "cleanses", "strips", "cc", "taken", "downs"]) assert.ok(a.players.some(p => p[k] > 0), k);
  assert.ok(a.players.every((p, i) => i === 0 || a.players[i - 1].damage >= p.damage), "sorted by damage");
  assert.strictEqual(a.timeline.out.length, a.fight.duration_ms / 1000);
});

test("the skip hint shows while the windows go out and fades as the logo flies home", () => {
  const p = plan(), s = I.schedule(p);
  assert.strictEqual(I.frame(p, s, 0).skip.opacity, 0);
  assert.strictEqual(I.frame(p, s, 3000).skip.opacity, 1);
  assert.strictEqual(I.frame(p, s, s.fly + 300).skip.opacity, 0);
});

test("on a small screen the logo moves off the windows", () => {
  const p = plan([1600, 900], [
    {id: "meter", x: 60, y: 220, w: 530, h: 294, stays: true, cap: [300, 80]},
    {id: "support", x: 598, y: 220, w: 342, h: 294, stays: false, cap: [300, 80]},
    {id: "fight", x: 946, y: 220, w: 222, h: 305, stays: false, cap: [300, 80]},
    {id: "timeline", x: 60, y: 520, w: 422, h: 206, stays: false, cap: [300, 80]}]);
  const sq = {x: p.centre[0] - p.big * 0.6, y: p.centre[1] - p.big * 0.6, w: p.big * 1.2, h: p.big * 1.2};
  const hit = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
  assert.ok(p.wins.every(w => !hit(sq, w)), `logo at ${p.centre} clear of every window`);
  assert.ok(p.centre[0] + p.halo <= 1600 && p.centre[1] + p.halo <= 900, "and on screen");
});

test("on an ultrawide screen a window past the atlas is shown where the intro can reach, then folds back", () => {
  // The tester's layout: 3440x1440, Support on the right at x 2467 (the atlas ends at 2048).
  const p = plan([3440, 1440], [
    {id: "meter", x: 553, y: 1213, w: 520, h: 200, stays: true, cap: [300, 80]},
    {id: "support", x: 2467, y: 1210, w: 420, h: 200, stays: true, cap: [300, 80]},
    {id: "fight", x: 1079, y: 1213, w: 300, h: 200, stays: false, cap: [300, 80]},
    {id: "timeline", x: 553, y: 1000, w: 430, h: 190, stays: false, cap: [300, 80]}]);
  const hit = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
  const s = p.wins[1], logo = {x: p.centre[0] - p.big * 0.6, y: p.centre[1] - p.big * 0.6, w: p.big * 1.2, h: p.big * 1.2};
  assert.ok(inside(s, p.stage), `support at ${s.x},${s.y} is inside the intro window ${p.stage.w}x${p.stage.h}`);
  assert.ok(s.moved && !s.stays, "moved, so it folds back");
  assert.ok(!hit(s, logo), "clear of the logo");
  for (const o of p.wins) if (o !== s) assert.ok(!hit(s, o), "clear of " + o.id);
  assert.ok(inside({x: s.capAt[0], y: s.capAt[1], w: 300, h: 80}, p.stage), "its caption too");
  assert.strictEqual(p.wins[0].x, 553, "the Meter stays where it is");
  assert.ok(I.schedule(p).wins[1].back > 0);
});

test("the tour is due on a fresh install, for older versions and for those who never saw one", () => {
  assert.strictEqual(I.due(undefined, true), true);
  assert.strictEqual(I.due(undefined, false), true);
  assert.strictEqual(I.due(1, false), true);
  assert.strictEqual(I.due(I.VERSION, false), false);
  assert.strictEqual(I.due(I.VERSION + 1, false), false);
});

test("the tour runs about 40% longer", () => {
  const end = I.schedule(plan()).end;
  assert.ok(end >= 21000 && end <= 27000, "tour length " + end);
});

test("the tour arms only when it is due, in the world, and nothing else is going on", () => {
  const ok = {due: true, inWorld: true, mapOpen: false, editing: false, running: false, hubOpen: false, combat: false};
  assert.strictEqual(I.mayArm(ok), true);
  for (const k of ["mapOpen", "editing", "running", "hubOpen", "combat"]) assert.strictEqual(I.mayArm(Object.assign({}, ok, {[k]: true})), false, k);
  for (const k of ["due", "inWorld"]) assert.strictEqual(I.mayArm(Object.assign({}, ok, {[k]: false})), false, k);
});

test("the player opening a window after the first moments ends it as seen; the map and Arrange end it unseen", () => {
  assert.deepStrictEqual(I.endOnOpen("player", 0), {seen: false});
  assert.deepStrictEqual(I.endOnOpen("player", I.SKIP_AFTER - 1), {seen: false});
  assert.deepStrictEqual(I.endOnOpen("player", I.SKIP_AFTER), {seen: true});
  assert.deepStrictEqual(I.endOnOpen("player", 30000), {seen: true});
  assert.deepStrictEqual(I.endOnOpen("map", 30000), {seen: false});
  assert.deepStrictEqual(I.endOnOpen("arrange", 30000), {seen: false});
});

test("a window opened by axidps or a plugin (a toast, window.toggle) doesn't end it", () => {
  assert.strictEqual(I.endOnOpen("auto", 0), null);
  assert.strictEqual(I.endOnOpen("auto", 30000), null);
});

test("the finished tour opens Arrange, but not in combat", () => {
  assert.strictEqual(I.arrangeAtEnd(false), true);
  assert.strictEqual(I.arrangeAtEnd(true), false);
});
