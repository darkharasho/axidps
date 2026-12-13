// Keeping the last fight up. Core starts a new fight, and its numbers from zero, as soon as anyone
// in the squad hits or is hit again. When nothing in that fight counts (a guard hit with WvW NPCs
// not counted, a sentry, a stray tick), the windows would go to zeros and stay there. So the page
// holds on to the last fight that had numbers and shows it in place of the feed until the new
// fight has some of its own. A past fight being shown, a character swap (core goes idle) and Clear
// fight let go of it.
const axidpsHold = (() => {
  // What makes a fight a fight: something counted happened. Boons (stacks held at the start) and
  // healing (regeneration ticks on its own) don't.
  const COUNTED = ["damage", "taken", "downs", "kills", "deaths", "downed", "strips", "cleanses", "cc", "breakbar"];
  const hasNumbers = d => Array.isArray(d.players) && d.players.some(p => p && COUNTED.some(k => Number(p[k]) > 0));

  // The stats of `kept` with everything else (fights, relay, plugin extras, ...) from `d`.
  // Details: core's copy of the kept fight's breakdown (`held_detail`, for whoever is open now;
  // matched by the fight's length), else the one kept with the fight if it is the same player.
  // Pinned Details (`pins`) the same way, each from `held_pins`.
  function heldView(kept, d) {
    const fightMs = kept.fight && kept.fight.duration_ms;
    const sameFight = d.held_ms != null && d.held_ms === fightMs;
    const pick = (held, now, old) => held && sameFight ? held
      : now && old && now.account === old.account ? old : null;
    const detail = pick(d.held_detail, d.detail, kept.detail);
    const keptPins = Array.isArray(kept.pins) ? kept.pins : [];
    const heldPins = Array.isArray(d.held_pins) ? d.held_pins : [];
    const pins = Array.isArray(d.pins) ? d.pins.map((now, i) => pick(heldPins[i], now,
      keptPins.find(o => o && now && o.account === now.account))) : d.pins;
    return Object.assign({}, d, {state: "last", fight: kept.fight, players: kept.players,
      timeline: kept.timeline, healing: kept.healing, detail, pins, held: true});
  }

  // A holder: `view(d)` is what to show for feed `d`; `drop()` forgets the kept fight.
  function create() {
    let kept = null;
    function view(d) {
      if (!d || d.past != null) return d;
      if (d.state === "idle") { kept = null; return d; }
      if (hasNumbers(d)) {
        if (d.state === "last") kept = d;
        return d;
      }
      return kept ? heldView(kept, d) : d;
    }
    return {view, drop() { kept = null; }};
  }

  return {create, hasNumbers, COUNTED};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsHold;
