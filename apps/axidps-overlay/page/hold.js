// Keeping the last fight up. Core starts a new fight, and its numbers from zero, as soon as anyone
// in the squad hits or is hit again: a guard, a sentry, a passing roamer. Its fights under
// MIN_MS are not kept, but they still replace the last fight's numbers when they end. So the page
// holds on to the last fight that was kept and shows it in place of the feed:
// - while a new fight is younger than the chosen hold (the hub's "Keep the last fight up"), and
// - after a fight too short to be kept ended (its few numbers would hide the real fight).
// A past fight being shown, a character swap (core goes idle) and Clear fight drop the hold.
const axidpsHold = (() => {
  // Core keeps (and saves) fights of at least this long (core's min_duration_ms).
  const MIN_MS = 10000;
  // The hub's choices, in seconds (0: show a new fight right away).
  const CHOICES = [0, 5, 15, 30, 60];
  const DEFAULT = 15;

  const secs = v => CHOICES.includes(v) ? v : DEFAULT;
  const dur = d => (d && d.fight && d.fight.duration_ms) || 0;

  // The stats of `kept` with everything else (fights, relay, plugin extras, ...) from `d`.
  function heldView(kept, d) {
    const detail = d.detail && kept.detail && d.detail.account === kept.detail.account ? kept.detail : null;
    return Object.assign({}, d, {state: "last", fight: kept.fight, players: kept.players,
      timeline: kept.timeline, healing: kept.healing, detail, held: true});
  }

  // A holder: `view(d, holdS)` is what to show for feed `d`; `drop()` forgets the kept fight.
  function create() {
    let kept = null;
    function view(d, holdS) {
      if (!d || d.past != null) return d;
      if (d.state === "idle") { kept = null; return d; }
      if (d.state === "last") {
        if (dur(d) >= MIN_MS) kept = d;
        else if (kept) return heldView(kept, d);
        return d;
      }
      // A fight: the kept one stays up until this one is old enough.
      if (kept && dur(d) < secs(holdS) * 1000) return heldView(kept, d);
      return d;
    }
    return {view, drop() { kept = null; }};
  }

  return {create, MIN_MS, CHOICES, DEFAULT, secs};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsHold;
