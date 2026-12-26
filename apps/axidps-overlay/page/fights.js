// Past fights (the hub's fight picker and the Fights window): core lists the fights in the logs it
// saved (the feed's `fights`, newest first) and, while the page asks for one (ui.json `past`),
// reads its log and shows it in place of the live numbers (`loading` while it reads). Every window
// then shows that fight.
const axidpsFights = (() => {
  const list = feed => feed && Array.isArray(feed.fights) ? feed.fights : [];

  // The picker's stops, newest first: null (the live numbers), then each listed fight but the one
  // the live numbers already are (the ended fight whose log was just saved: `live_fight`).
  function stops(feed) {
    const live = feed ? feed.live_fight : null;
    return [null].concat(list(feed).filter(f => f.id !== live).map(f => f.id));
  }

  // What is shown now: a past fight's id, or null for live.
  const current = feed => feed && feed.past != null ? feed.past : null;

  // The stop one older (dir < 0) or newer (dir > 0) than `cur`, staying at the ends.
  function step(feed, cur, dir) {
    const s = stops(feed);
    const i = Math.max(0, s.indexOf(cur));
    return s[Math.min(s.length - 1, Math.max(0, i + (dir < 0 ? 1 : -1)))];
  }

  const two = n => String(n).padStart(2, "0");
  const clock = ms => { const s = Math.floor((ms || 0) / 1000); return Math.floor(s / 60) + ":" + two(s % 60); };
  // "14:05" (local time of the fight's end).
  const at = end => { const d = new Date(Number(end) || 0); return two(d.getHours()) + ":" + two(d.getMinutes()); };

  // A fight's title and its line under it: "EBG: Stonemist Castle", "14:05 · 4:32". A boss
  // log's line ends with its result: "14:05 · 4:32 · Kill".
  const RESULTS = {kill: "Kill", fail: "Fail"};
  const title = f => (f && f.name) || "Fight";
  const sub = f => f ? at(f.end) + " · " + clock(f.duration_ms) + (RESULTS[f.result] ? " · " + RESULTS[f.result] : "") : "";
  const find = (feed, id) => list(feed).find(f => f.id === id) || null;

  // The page's ask is stale: core no longer lists the fight, or went back to the live numbers by
  // itself (a new fight started) after it had shown it (`seen`; before that it just hasn't read
  // the ask yet).
  function stale(feed, asked, seen) {
    if (asked == null || !feed || feed.past === asked) return false;
    return seen || !list(feed).some(f => f.id === asked);
  }

  return {stops, current, step, title, sub, find, stale, clock, at};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsFights;
