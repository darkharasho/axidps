const test = require("node:test");
const assert = require("node:assert");
const { sharingLine } = require("./sharing.js");

const players = [
  { name: "Char A", account: ":a.1", me: true },
  { name: "Char B", account: ":b.2" },
  { name: "Char C", account: ":c.3" },
];
const peer = (account, fresh) => ({ account, fresh });

test("no relay in the feed: no line", () => {
  assert.strictEqual(sharingLine(null, players), null);
  assert.strictEqual(sharingLine(undefined, players), null);
});

test("connected: you and everyone online, who is sending marked", () => {
  const l = sharingLine({ state: "connected", peers: [peer(":c.3", false), peer(":b.2", true), peer(":z.9", true)] }, players);
  assert.strictEqual(l.who, "Sharing: you + 3");
  assert.strictEqual(l.state, "relay connected");
  assert.strictEqual(l.warn, false);
  // Sending first, by name; a peer not in the squad rows shows by account.
  assert.strictEqual(l.tip, "You (relay connected)\nChar B (:b.2) · sharing now\n:z.9 · sharing now\nChar C (:c.3) · online");
});

test("connected alone", () => {
  const l = sharingLine({ state: "connected", peers: [] }, players);
  assert.strictEqual(l.who, "Sharing: you");
  assert.strictEqual(l.tip, "You (relay connected)\nNo squadmates running axidps yet");
});

test("reconnecting warns", () => {
  const l = sharingLine({ state: "reconnecting", peers: [peer(":b.2", false)] }, players);
  assert.strictEqual(l.who, "Sharing: you + 1");
  assert.strictEqual(l.state, "relay reconnecting");
  assert.strictEqual(l.warn, true);
  assert.match(l.tip, /^You \(relay reconnecting: retrying\)\n/);
});

test("idle: not in a group", () => {
  const l = sharingLine({ state: "idle", peers: [peer(":b.2", false)] }, players);
  assert.strictEqual(l.state, "relay idle");
  assert.strictEqual(l.warn, false);
  assert.match(l.tip, /^You \(relay idle: connects when you join a squad or party\)\n/);
});

test("off", () => {
  const l = sharingLine({ state: "off", peers: [] }, players);
  assert.strictEqual(l.who, "Sharing off");
  assert.strictEqual(l.state, "");
  assert.match(l.tip, /Options > What gets counted/);
});

test("names are text, not markup", () => {
  const l = sharingLine({ state: "connected", peers: [peer("<b>x.1", true)] }, []);
  assert.strictEqual(l.tip, "You (relay connected)\n<b>x.1 · sharing now");
});

const { healingRows } = require("./sharing.js");

test("healing rows: the whole squad, zeros too; axidps users online count as complete", () => {
  const ps = [
    { account: ":a.1", me: true, healing: 0, barrier: 0, heal_full: true },
    { account: ":b.2", healing: 0, barrier: 0, heal_full: false },      // online, nothing yet
    { account: ":c.3", healing: 500, barrier: 0, heal_full: true },     // shared earlier
    { account: ":d.4", healing: 900, barrier: 0, heal_full: false },    // no axidps: partial
  ];
  const rows = healingRows(ps, { state: "connected", peers: [peer(":b.2", false)] });
  assert.deepStrictEqual(rows.map(p => p.account), [":a.1", ":b.2", ":c.3", ":d.4"]);
  assert.deepStrictEqual(rows.map(p => p.heal_full), [true, true, true, false]);
  assert.strictEqual(ps[1].heal_full, false, "the feed's rows are not changed");
});

test("healing rows without a relay: everyone, as the feed says", () => {
  const ps = [{ account: ":a.1", me: true, heal_full: true }, { account: ":c.3", heal_full: false }];
  assert.deepStrictEqual(healingRows(ps, null), ps);
});
