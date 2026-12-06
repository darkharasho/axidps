// The Healing window's sharing mark in its footer: a short label and a light, with who in the
// group runs axidps (connected to the relay, in or out of a fight), or shares through the arcdps
// healing stats addon (`addon`: heard from in the last 10 minutes), and who is sending data right
// now in its tooltip. `relay` is the live feed's `relay` ({state, peers: [{account, fresh}]}, null
// without a relay); `players` the feed's rows, for names. Returns null (no mark) or {who, light,
// tip}: plain text, the caller escapes it. light: "connected" | "reconnecting" | "idle" | "off".
const SHARE_STATE = {
  connected: ["relay connected", ""],
  reconnecting: ["relay reconnecting", ": retrying"],
  idle: ["relay idle", ": connects when you join a squad or party"],
};
function sharingLine(relay, players) {
  if (!relay) return null;
  if (relay.state === "off") {
    return {who: "Sharing off", light: "off",
      tip: "Turn on \"Share healing and condition damage with my squad\" in Options > Counting and logs to see\nsquadmates' healing and condition damage, and share yours."};
  }
  const [state, more] = SHARE_STATE[relay.state] || ["", ""];
  const names = new Map((players || []).map(p => [p.account, p.name]));
  // Current first, then squad members by name before accounts not in the rows.
  const peers = (relay.peers || []).map(p => {
    const name = names.get(p.account);
    return {label: name ? `${name} (${p.account})` : p.account, key: name || p.account, known: !!name, fresh: !!p.fresh, addon: !!p.addon};
  }).sort((a, b) => (b.fresh - a.fresh) || (b.known - a.known) || a.key.localeCompare(b.key));
  const who = "Sharing" + (peers.length ? ` +${peers.length}` : "");
  const lines = [`You (${state}${more})`].concat(peers.length
    ? peers.map(p => p.label + (p.addon ? " · arcdps healing stats" : "") +
        (p.fresh ? " · sharing now" : p.addon ? " · shared recently" : " · online"))
    : ["No squadmates running axidps yet"]);
  return {who, light: SHARE_STATE[relay.state] ? relay.state : "idle", tip: lines.join("\n")};
}
// The Healing window's rows: the whole squad, zeros too, like the main meter. A squadmate online
// over the relay shares everything they heal, so their numbers are complete (`heal_full`) even
// before their first heal arrives; anyone else's stay partial (only what passed between you).
function healingRows(players, relay) {
  const online = new Set(((relay && relay.peers) || []).map(p => p.account));
  return (players || []).map(p => !p.heal_full && online.has(p.account) ? Object.assign({}, p, {heal_full: true}) : p);
}
if (typeof module !== "undefined" && module.exports) module.exports = { sharingLine, healingRows };
