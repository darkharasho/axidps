// The Healing window's sharing line: who in the group runs axidps (connected to the relay, in or
// out of a fight) and who is sending data right now. `relay` is the live feed's `relay` ({state,
// peers: [{account, fresh}]}, null without a relay); `players` the feed's rows, for names. Returns null (no line) or {who, state, warn, tip}: plain text, the
// caller escapes it.
const SHARE_STATE = {
  connected: ["relay connected", ""],
  reconnecting: ["relay reconnecting", ": retrying"],
  idle: ["relay idle", ": connects when you join a squad or party"],
};
function sharingLine(relay, players) {
  if (!relay) return null;
  if (relay.state === "off") {
    return {who: "Sharing off", state: "", warn: false,
      tip: "Turn on \"Share healing and condition damage with my squad\" in Settings to see\nsquadmates' healing and condition damage, and share yours."};
  }
  const [state, more] = SHARE_STATE[relay.state] || ["", ""];
  const names = new Map((players || []).map(p => [p.account, p.name]));
  // Current first, then squad members by name before accounts not in the rows.
  const peers = (relay.peers || []).map(p => {
    const name = names.get(p.account);
    return {label: name ? `${name} (${p.account})` : p.account, key: name || p.account, known: !!name, fresh: !!p.fresh};
  }).sort((a, b) => (b.fresh - a.fresh) || (b.known - a.known) || a.key.localeCompare(b.key));
  const who = "Sharing: you" + (peers.length ? ` + ${peers.length}` : "");
  const lines = [`You (${state}${more})`].concat(peers.length
    ? peers.map(p => p.label + (p.fresh ? " · sharing now" : " · online"))
    : ["No squadmates running axidps yet"]);
  return {who, state, warn: relay.state === "reconnecting", tip: lines.join("\n")};
}
if (typeof module !== "undefined" && module.exports) module.exports = { sharingLine };
