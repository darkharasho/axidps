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

test("connected: you and the peers, quiet ones counted and marked", () => {
  const l = sharingLine({ state: "connected", peers: [peer(":c.3", false), peer(":b.2", true), peer(":z.9", true)] }, players);
  assert.strictEqual(l.who, "Sharing: you + 3 (1 quiet)");
  assert.strictEqual(l.state, "relay connected");
  assert.strictEqual(l.warn, false);
  // Fresh first, by name; a peer not in the squad rows shows by account.
  assert.strictEqual(l.tip, "You (relay connected)\nChar B (:b.2)\n:z.9\nChar C (:c.3) · no data in the last few seconds");
});

test("connected alone", () => {
  const l = sharingLine({ state: "connected", peers: [] }, players);
  assert.strictEqual(l.who, "Sharing: you");
  assert.strictEqual(l.tip, "You (relay connected)\nNo squadmates sharing yet");
});

test("reconnecting warns", () => {
  const l = sharingLine({ state: "reconnecting", peers: [peer(":b.2", false)] }, players);
  assert.strictEqual(l.who, "Sharing: you + 1 (1 quiet)");
  assert.strictEqual(l.state, "relay reconnecting");
  assert.strictEqual(l.warn, true);
  assert.match(l.tip, /^You \(relay reconnecting: retrying\)\n/);
});

test("idle between fights", () => {
  const l = sharingLine({ state: "idle", peers: [peer(":b.2", false)] }, players);
  assert.strictEqual(l.state, "relay idle");
  assert.strictEqual(l.warn, false);
  assert.match(l.tip, /^You \(relay idle: connects when a fight starts\)\n/);
});

test("off", () => {
  const l = sharingLine({ state: "off", peers: [] }, players);
  assert.strictEqual(l.who, "Sharing off");
  assert.strictEqual(l.state, "");
  assert.match(l.tip, /Settings/);
});

test("names are text, not markup", () => {
  const l = sharingLine({ state: "connected", peers: [peer("<b>x.1", true)] }, []);
  assert.strictEqual(l.tip, "You (relay connected)\n<b>x.1");
});
