// What a window counts in WvW (its Counts setting): as Combat & logs says, enemy players only, or
// everything (siege, gates, walls, guards and NPCs too). Core runs an extra meter for each choice
// that differs from Combat & logs and sends it in the feed's `meters`, by name. Each has its own
// fights, so each keeps its own last fight up (hold.js) and its own Clear fight.
const axidpsCounts = (() => {
  const H = typeof axidpsHold !== "undefined" ? axidpsHold : require("./hold.js");
  // [saved.win counts, its name]; "" is not saved.
  const MODES = [["", "Same as Combat & logs"], ["players", "Players only"], ["all", "Everything"]];
  const EXTRA = MODES.map(([k]) => k).filter(Boolean);

  // Choice `mode` counts what Combat & logs does, with its siege and guards settings as given.
  function sameAs(mode, gadgets, npcs) {
    return mode === "players" ? !gadgets && !npcs : mode === "all" ? !!gadgets && !!npcs : true;
  }

  // The meters, by name: {hold, d: what it shows, cleared, gone: core dropped it}. In view and cleared, `main` is
  // the ordinary feed and `o` is {same: the choice counts what Combat & logs does, inWvw, cleared:
  // Clear fight on the ordinary feed}.
  function create() {
    const run = {};
    let was = null; // the ordinary feed's state at the last update, past fights aside
    // The meter window choice `mode` draws from, or null: the ordinary feed.
    const own = (mode, main) => mode && main && main.past == null && run[mode] || null;
    const waiting = (mode, main, o) => !!mode && !!main && main.past == null && !run[mode] && !o.same && o.inWvw;
    return {
      // `main`: the ordinary feed as shown (hold.js). Core drops a meter when it isn't needed any
      // more (Combat & logs counts the same now, or the map isn't WvW). Its last fight stays up
      // until the ordinary meter's next one, which has only the end of a long siege.
      update(meters, main) {
        const now = main && main.past == null ? main.state : null;
        const next = now === "idle" || (now === "fight" && was !== "fight");
        if (now) was = now;
        for (const k of EXTRA) {
          const m = meters && meters[k];
          if (!m) {
            const o = run[k];
            if (!o) continue;
            if (next || o.d.state === "idle") delete run[k];
            else if (!o.gone) { o.gone = true; o.d = Object.assign({}, o.d, {state: "last"}); }
            continue;
          }
          const r = run[k] && !run[k].gone ? run[k]
            : (run[k] = {hold: H.create(), d: null, cleared: false, gone: false});
          const d = r.hold.view(m);
          if (d.state === "fight" && !(r.d && r.d.state === "fight")) r.cleared = false;
          r.d = d;
        }
      },
      clear() {
        for (const r of Object.values(run)) { r.hold.drop(); r.cleared = true; }
      },
      // Clear fight taken back: a fight was picked to be shown.
      show() {
        for (const r of Object.values(run)) r.cleared = false;
      },
      view(mode, main, o) {
        const r = own(mode, main);
        if (r) return Object.assign({}, main, {state: r.d.state, fight: r.d.fight, players: r.d.players});
        return waiting(mode, main, o) ? Object.assign({}, main, {state: "idle", fight: null, players: []}) : main;
      },
      cleared(mode, main, o) {
        const r = own(mode, main);
        return r ? r.cleared : waiting(mode, main, o) ? false : !!o.cleared;
      },
    };
  }

  return {MODES, sameAs, create};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsCounts;
