// Where each open window sits in the atlas (the 2048x2048 frame the host copies windows out of).
// Plain browser JS; a global in the page, module.exports in Node.
//
// A window keeps its spot (its slot) while it fits there, so one window changing size never moves
// the others: the host reads each window's pixels at the spot the page last reported, and a frame
// painted before the new report arrives would cut every moved window from the wrong place (the
// windows after a resized one twitched). A slot has some room to grow; a window that outgrows it
// moves on its own to free room, and only when there is none are all the windows packed again,
// in order, in rows (as the page's old flex-wrap layout did: a window past the bottom doesn't fit).
//
// The hub goes last and takes the whole column below it, since it shrinks to the room left under
// it (ui.js `hubRoom`); nothing else is put there.
const axidpsAtlas = (() => {
  const GROW_W = 16, GROW_H = 24; // a slot's room to grow past its window

  const hits = (a, b, gap) => a.x < b.x + b.w + gap && b.x < a.x + a.w + gap &&
    a.y < b.y + b.h + gap && b.y < a.y + a.h + gap;
  const slotOf = (it, x, y, W, H) => ({x, y, w: Math.min(it.w + GROW_W, Math.max(it.w, W - x)),
    h: Math.min(it.h + GROW_H, Math.max(it.h, H - y))});

  // The lowest, then leftmost, free spot for `it` among `taken`, or null.
  function freeSpot(it, taken, W, H, gap) {
    const xs = [0, ...taken.map(s => s.x + s.w + gap)], ys = [0, ...taken.map(s => s.y + s.h + gap)];
    let best = null;
    for (const y of ys) for (const x of xs) {
      const s = slotOf(it, x, y, W, H);
      if (x + it.w > W || y + it.h > H || taken.some(t => hits(s, t, gap))) continue;
      if (!best || y < best.y || (y === best.y && x < best.x)) best = s;
    }
    return best;
  }

  // The hub's spot: where the most room is left below the windows above it.
  function hubSpot(it, taken, W, H, gap) {
    let best = null;
    for (const x of [0, ...taken.map(s => s.x + s.w + gap)]) {
      if (x > 0 && x + it.w > W) continue;
      const above = taken.filter(s => s.x < x + it.w + gap && x < s.x + s.w + gap);
      const y = Math.max(0, ...above.map(s => s.y + s.h + gap));
      if (!best || y < best.y) best = {x, y, w: Math.max(it.w, Math.min(W - x, it.w + GROW_W)), h: Math.max(it.h, H - y)};
    }
    return best;
  }

  // Rows, in order, from the top left: as flex-wrap lays them out, slots instead of sizes.
  function rows(items, W, gap) {
    const out = new Map();
    let x = 0, y = 0, rowH = 0;
    for (const it of items) {
      if (x > 0 && x + it.w > W) { x = 0; y += rowH + gap; rowH = 0; }
      const s = {x, y, w: Math.max(it.w, Math.min(it.w + GROW_W, W - x)), h: it.h + GROW_H};
      out.set(it.id, s);
      x += s.w + gap;
      rowH = Math.max(rowH, s.h);
    }
    return out;
  }

  // items: [{id, w, h, hub}] in atlas order; prev: Map id -> slot from last time.
  // Returns Map id -> {x, y, w, h}: the slot, the window drawn at its top left.
  function pack(items, prev, W, H, gap) {
    const hub = items.find(it => it.hub), rest = items.filter(it => !it.hub);
    const fits = (it, s) => s && it.w <= s.w && it.h <= s.h;
    // Windows keep their slots; the others go to free room (away from the hub's column, if the hub
    // can keep it), then the hub to the most room left. Null: something didn't fit.
    const place = hubSlot => {
      const out = new Map();
      if (hubSlot) out.set(hub.id, hubSlot);
      for (const it of rest) if (fits(it, prev.get(it.id))) out.set(it.id, prev.get(it.id));
      for (const it of rest) {
        if (out.has(it.id)) continue;
        const s = freeSpot(it, [...out.values()], W, H, gap);
        if (!s) return null;
        out.set(it.id, s);
      }
      if (hub && !out.has(hub.id)) {
        const s = hubSpot(hub, [...out.values()], W, H, gap);
        if (!s || s.x + hub.w > W || s.y + hub.h > H) return null;
        out.set(hub.id, s);
      }
      return out;
    };
    const hubPrev = hub && prev.get(hub.id);
    return (fits(hub, hubPrev) && place(hubPrev)) || place(null) || repack(items, hub, rest, W, H, gap);
  }
  function repack(items, hub, rest, W, H, gap) {
    const out = rows(rest, W, gap);
    if (hub) out.set(hub.id, hubSpot(hub, [...out.values()], W, H, gap));
    return new Map(items.map(it => [it.id, out.get(it.id)]));
  }

  return {pack, GROW_W, GROW_H};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsAtlas;
