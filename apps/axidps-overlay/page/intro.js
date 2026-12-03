// The first-run intro: the game dims, the axidps logo blooms in the middle of the screen, and the
// main windows peel off it one at a time (one of its bars stretches into the window's shape and
// the window fades up inside it), each with a line on what it shows. The windows that aren't open
// fold back into the logo, which then flies to the axidps button's place at the top left.
//
// Everything here is pure: `layout` places things, `schedule` times them and `frame` says how
// everything looks at a moment, so ui.js only copies a frame onto its elements each animation
// frame (Servo has no Element.animate). `feed` is the made-up fight the windows show meanwhile.
const axidpsIntro = (() => {
  const ATLAS = 2048;
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  const lerp = (a, b, p) => a + (b - a) * p;
  const quad = (a, k, b, p) => (1 - p) * (1 - p) * a + 2 * (1 - p) * p * k + p * p * b;
  const outCubic = p => 1 - (1 - p) ** 3;
  const inOut = p => p < 0.5 ? 4 * p * p * p : 1 - (-2 * p + 2) ** 3 / 2;
  // 0 before `start`, 1 after `start + dur`, linear between.
  const prog = (t, start, dur) => clamp((t - start) / dur, 0, 1);
  // A bump: 0 at the ends of [start, start + dur], 1 in the middle.
  const bump = (t, start, dur) => { const q = prog(t, start, dur); return q > 0 && q < 1 ? Math.sin(Math.PI * q) : 0; };

  // The launcher glyph's three bars, in its 32x32 drawing (paintLauncher): left, top, right, bottom.
  const BARS = [[6.5, 5, 21, 10], [6.5, 13, 28, 18], [6.5, 21, 16, 26]];

  // Timings, ms.
  const T = {bloom: 300, bloomMs: 1000, wordIn: 900, wordOut: 2500, first: 3600, morph: 1150, read: 2700,
    tuckK: 0.7, tuckGap: 130, fly: 1150, land: 3000, out: 300};

  const overlaps = (a, b, pad = 0) => a.x < b.x + b.w + pad && b.x < a.x + a.w + pad && a.y < b.y + b.h + pad && b.y < a.y + a.h + pad;

  // Where a caption of size [cw, ch] goes beside window `r`: right, below, left, then above, the
  // first that stays inside `bounds` [w, h] and clear of `avoid`; else below, pushed inside.
  function captionAt(r, [cw, ch], [bw, bh], avoid = []) {
    const gap = 14;
    const tries = [[r.x + r.w + gap, r.y], [r.x, r.y + r.h + gap], [r.x - cw - gap, r.y], [r.x, r.y - ch - gap]];
    for (const [x, y] of tries) {
      const c = {x, y, w: cw, h: ch};
      if (x >= 0 && y >= 0 && x + cw <= bw && y + ch <= bh && !avoid.some(a => overlaps(c, a, 6))) return [Math.round(x), Math.round(y)];
    }
    return [Math.round(clamp(r.x, 0, bw - cw)), Math.round(clamp(r.y + r.h + gap, 0, bh - ch))];
  }

  // Places everything, in screen pixels (the intro window sits at the screen's top left).
  //   screen: [w, h]; slot: [x, y, size] the axidps button's place; button: [w, h] its caption;
  //   wins: [{id, x, y, w, h, stays, cap: [w, h]}] in the order they're shown.
  // The intro window is no bigger than what it draws on (the atlas reads it back every frame).
  function layout({screen, slot, button, wins}) {
    const [sw, sh] = screen, maxW = Math.min(sw, ATLAS), maxH = Math.min(sh, ATLAS);
    const big = Math.round(clamp(sh * 0.22, 120, 360));
    const halo = Math.round(big * 1.05);
    // The middle of the screen, or the nearest clear spot (right of the windows, then below them)
    // when a window would be under the logo.
    const fit = ([x, y]) => [Math.round(Math.min(x, maxW - halo - 8)), Math.round(Math.min(y, maxH - halo - 8))];
    const square = ([x, y]) => ({x: x - big * 0.6, y: y - big * 0.6, w: big * 1.2, h: big * 1.2});
    // The intro window can't reach past the atlas (2048 px from the top left): a window placed
    // beyond it (the right of an ultrawide screen) is shown at the nearest free spot it can reach,
    // and folds back like one that isn't open, its real self coming back where it is at the end.
    const reach = w => w.x >= 0 && w.y >= 0 && w.x + w.w <= maxW && w.y + w.h <= maxH;
    const near = wins.filter(reach);
    const winsRight = Math.max(0, ...near.map(w => w.x + w.w)), winsBelow = Math.max(0, ...near.map(w => w.y + w.h));
    const spots = [[sw / 2, sh / 2], [Math.max(sw / 2, winsRight + big * 0.75), sh / 2], [sw / 2, Math.max(sh / 2, winsBelow + big * 0.75)]].map(fit);
    const centre = spots.find(c => !near.some(w => overlaps(square(c), w))) || spots[0];
    const u = big / 32, x0 = centre[0] - big / 2, y0 = centre[1] - big / 2;
    const bars = BARS.map(([l, t, r, b]) => ({x: x0 + l * u, y: y0 + t * u, w: (r - l) * u, h: (b - t) * u}));
    const logo = {x: x0 - big * 0.1, y: y0 - big * 0.1, w: big * 1.2, h: big * 1.2};
    const taken = [logo, {x: centre[0] - 160, y: centre[1] + big * 0.62 + 70, w: 320, h: 40},
      {x: slot[0] - 10, y: 0, w: button[0] + 20, h: slot[1] + slot[2] + 14 + button[1]}].concat(near.map(w => ({x: w.x, y: w.y, w: w.w, h: w.h})));
    wins = wins.map(w => {
      if (reach(w)) return w;
      const W = Math.min(w.w, maxW - 16), H = Math.min(w.h, maxH - 16);
      const tx = clamp(w.x, 8, maxW - W - 8), ty = clamp(w.y, 8, maxH - H - 8);
      let best = null, bd = Infinity;
      for (let y = 8; y <= maxH - H - 8; y += 8) for (let x = 8; x <= maxW - W - 8; x += 8) {
        const d = (x - tx) ** 2 + (y - ty) ** 2;
        if (d < bd && !taken.some(o => overlaps({x, y, w: W, h: H}, o, 12))) { bd = d; best = [x, y]; }
      }
      const [x, y] = best || [tx, ty];
      taken.push({x, y, w: W, h: H});
      return Object.assign({}, w, {x, y, stays: false, moved: true});
    });
    const placed = wins.map((w, i) => {
      // Clear of the logo and of the windows already out when this caption shows.
      const avoid = [logo].concat(wins.slice(0, i + 1).map(o => ({x: o.x, y: o.y, w: o.w, h: o.h})).filter(o => o.x !== w.x || o.y !== w.y));
      return Object.assign({}, w, {bar: bars[i % bars.length], capAt: captionAt(w, w.cap, [maxW, maxH], avoid)});
    });
    const slotC = [slot[0] + slot[2] / 2, slot[1] + slot[2] / 2];
    const buttonAt = [Math.round(clamp(slot[0] - 10, 0, maxW - button[0])), Math.round(clamp(slot[1] + slot[2] + 14, 0, maxH - button[1]))];
    // The intro window: everything above, out to the halo's edge.
    let right = centre[0] + halo, bottom = centre[1] + halo;
    for (const w of placed) {
      right = Math.max(right, w.x + w.w, w.capAt[0] + w.cap[0]);
      bottom = Math.max(bottom, w.y + w.h, w.capAt[1] + w.cap[1]);
    }
    right = Math.max(right, buttonAt[0] + button[0]); bottom = Math.max(bottom, buttonAt[1] + button[1]);
    const stage = {w: Math.min(maxW, Math.ceil(right) + 24), h: Math.min(maxH, Math.ceil(bottom) + 24)};
    return {stage, big, halo, centre, bars, wins: placed, slot: {x: slot[0], y: slot[1], size: slot[2], c: slotC}, buttonAt};
  }

  // When each part happens: per window, its morph out (`out`), its caption (`capIn`, `capOut`) and,
  // for a window that doesn't stay, its fold back (`back`); then the flight home and the landing.
  function schedule(plan) {
    const step = T.morph + T.read;
    const wins = plan.wins.map((w, i) => {
      const out = T.first + i * step;
      return {out, capIn: out + T.morph - 250, capOut: out + T.morph + T.read - 250};
    });
    let t = T.first + plan.wins.length * step;
    const back = plan.wins.map((w, i) => i).filter(i => !plan.wins[i].stays).reverse();
    back.forEach((i, k) => { wins[i].back = t + k * T.tuckGap; });
    if (back.length) t += (back.length - 1) * T.tuckGap + T.morph * T.tuckK + 250;
    const fly = t, land = fly + T.fly, lift = land + T.land;
    return {wins, fly, land, lift, end: lift + T.out};
  }

  // A window's morph at progress u (0: still the logo's bar, 1: the window in place).
  function morph(w, u) {
    if (u <= 0) return {ghost: null, win: {opacity: 0, scale: 0.97, blur: 3}};
    const b = w.bar;
    const p = inOut(Math.min(1, u / 0.75)), ph = inOut(clamp((u - 0.15) / 0.6, 0, 1));
    const ghost = u >= 1 ? null : {x: quad(b.x, w.x, w.x, p), y: quad(b.y, b.y, w.y, p), w: lerp(b.w, w.w, p),
      h: lerp(b.h, w.h, ph), r: lerp(4, 6, p), opacity: u < 0.7 ? Math.min(1, u * 10) : lerp(1, 0, (u - 0.7) / 0.3)};
    const q = Math.max(0, (u - 0.62) / 0.38);
    return {ghost, win: {opacity: outCubic(q), scale: lerp(0.97, 1, outCubic(q)), blur: lerp(3, 0, q)}};
  }

  // How everything looks at `t` ms.
  function frame(plan, s, t) {
    const {centre: C, big, slot} = plan;
    // The logo: blooms (overshooting a little), pulses as each window leaves and returns, then flies.
    const bu = prog(t, T.bloom, T.bloomMs), be = outCubic(bu);
    let size = be < 0.7 ? lerp(8, big * 1.08, be / 0.7) : lerp(big * 1.08, big, (be - 0.7) / 0.3);
    for (const w of s.wins) {
      size *= 1 - 0.07 * bump(t, w.out - 120, 420);
      if (w.back != null) size *= 1 + 0.07 * bump(t, w.back + T.morph * T.tuckK - 120, 360);
    }
    let [x, y] = C, accent = 1;
    if (t >= s.fly) {
      const u = prog(t, s.fly, T.fly), p = inOut(u);
      x = quad(C[0], C[0] - big * 0.25, slot.c[0], p);
      y = quad(C[1], slot.y + big * 0.4, slot.c[1], p);
      size = lerp(big, slot.size, inOut(Math.min(1, u * 1.15)));
      accent = 1 - prog(t, s.fly + T.fly * 0.5, T.fly * 0.5);
    }
    if (t >= s.lift) accent = 0;
    const logo = {x, y, size, opacity: outCubic(Math.min(1, bu / 0.7)), accent};
    const halo = {opacity: t < s.fly ? outCubic(prog(t, 400, 900)) : 1 - prog(t, s.fly, 450),
      scale: t < s.fly ? lerp(0.4, 1, outCubic(prog(t, 400, 900))) * (1 + 0.08 * bump(t, 1300, Math.max(1500, s.fly - 1300)))
        : lerp(1, 0.6, prog(t, s.fly, 450))};
    const word = {opacity: outCubic(prog(t, T.wordIn, 600)) * (1 - prog(t, T.wordOut, 400)), dy: lerp(10, 0, outCubic(prog(t, T.wordIn, 600)))};
    const wins = plan.wins.map((w, i) => {
      const e = s.wins[i];
      let u = prog(t, e.out, T.morph);
      if (e.back != null && t >= e.back) u = 1 - prog(t, e.back, T.morph * T.tuckK);
      return morph(w, u);
    });
    const caps = s.wins.map(e => {
      const a = outCubic(prog(t, e.capIn, 300));
      return {opacity: a * (1 - prog(t, e.capOut, 250)), dy: lerp(6, 0, a)};
    });
    const ra = prog(t, s.land, 700);
    const ring = {opacity: ra > 0 && ra < 1 ? (ra < 0.05 ? ra / 0.05 : 1 - (ra - 0.05) / 0.95) : 0, scale: lerp(0.5, 2.4, outCubic(ra))};
    const bi = outCubic(prog(t, s.land + 150, 300));
    const button = {opacity: bi * (1 - prog(t, s.lift, T.out)), dy: lerp(-6, 0, bi)};
    const skip = {opacity: outCubic(prog(t, 1000, 400)) * (1 - prog(t, s.fly, 300))};
    return {logo, halo, word, wins, caps, ring, button, skip, done: t >= s.end};
  }

  // A made-up fight for the windows to show (the player may have none yet). Fixed numbers, so
  // every run looks the same.
  function feed() {
    let seed = 7;
    const rnd = () => { seed = (seed * 16807) % 2147483647; return (seed - 1) / 2147483646; };
    const names = ["Sentinel Vael", "Darkpaw", "Ironwake", "Morrow Kestrel", "Brannoc", "Ysolde Tam", "Oren", "Lys Harrow", "Quill", "Thessaly"];
    const specs = ["Firebrand", "Spellbreaker", "Scrapper", "Druid", "Deadeye", "Tempest", "Chronomancer", "Scourge", "Vindicator", "Willbender"];
    const profs = [1, 2, 3, 4, 5, 6, 7, 8, 9, 1];
    const secs = 94, ms = secs * 1000;
    const players = names.map((name, i) => {
      const dmg = Math.round((620000 - i * 48000) * (0.85 + rnd() * 0.3));
      const healing = i === 3 ? 412000 : Math.round(rnd() * 40000);
      return {name, spec: specs[i], account: name.split(" ")[0] + "." + (1000 + i), prof: profs[i], elite: 0,
        group: 1 + (i % 2), me: i === 3, power: dmg, condi: 0, damage: dmg, dps: Math.round(dmg / secs),
        downs: Math.round(rnd() * 6), kills: Math.round(rnd() * 3), deaths: i === 8 ? 1 : 0, downed: i % 4 === 2 ? 1 : 0,
        taken: Math.round(90000 + rnd() * 120000), strips: Math.round(rnd() * 30 + (i === 1 || i === 4 ? 40 : 0)),
        cleanses: Math.round(rnd() * 25 + (i === 0 || i === 3 || i === 7 ? 90 : 0)), cleanses_self: 0, strips_npc: 0, cleanses_npc: 0,
        down_contrib: Math.round(dmg * 0.18), cc: Math.round(rnd() * 12), breakbar: 0,
        blocked: Math.round(rnd() * 8), evaded: Math.round(rnd() * 10), missed: Math.round(rnd() * 3),
        invulned: Math.round(rnd() * 5), interrupted: Math.round(rnd() * 2),
        healing, barrier: Math.round(healing * 0.25), hps: Math.round(healing * 1.25 / secs), bps: Math.round(healing * 0.25 / secs), healing_in: Math.round(rnd() * 30000),
        barrier_in: 0, heal_full: i === 3, boons: {}};
    }).sort((a, b) => b.damage - a.damage);
    const out = [], inc = [];
    for (let k = 0; k < secs; k++) {
      const surge = k > 30 && k < 46 ? 1.9 : k > 70 && k < 78 ? 0.35 : 1;
      out.push(Math.round(60000 * (1 + Math.sin(k / 9)) * surge * (0.75 + rnd() * 0.5)));
      inc.push(Math.round(38000 * (1 + Math.cos(k / 13)) * (0.75 + rnd() * 0.5)));
    }
    return {v: 1, t: 0, state: "last", fight: {duration_ms: ms, map: 38, name: "EBG: Stonemist Castle"}, players,
      timeline: {bucket_ms: 1000, out, in: inc}, healing: {out: [], in: []}, detail: null, past: null,
      live: "idle", live_fight: null, fights: [], relay: null};
  }

  // The lines shown beside each window, by window id.
  const CAPTIONS = {
    meter: ["Meter", "Damage and DPS for everyone in your squad, live while you fight. Click a column to sort by it."],
    support: ["Support", "Cleanses, strips and crowd control, so support players get credit too."],
    fight: ["Fight", "Your squad's totals for the current fight. Past fights stay in Fights."],
    timeline: ["Timeline", "Damage dealt and taken over the fight: see when the push landed and when it stalled."],
  };
  const BUTTON = ["The axidps button", "It lives here, by the game's menu. Click it, or press %KEY%, for the other windows, plugins and settings."];

  // The tour's version: bump it to show a new tour once to everyone who has seen an older one.
  const VERSION = 2;
  // Is the tour due? On a fresh install, or while the version the player last saw is older.
  const due = (savedIntroVersion, isFresh) => !!isFresh || !(Number.isFinite(savedIntroVersion) && savedIntroVersion >= VERSION);

  // May the tour be armed (to start a moment later)? Only while it is due, the player is in the
  // world, and nothing else has them: not the map, Arrange, the hub, a fight or a running tour.
  // The tour is modal and ends in Arrange, so it never starts on top of any of those.
  const mayArm = ({due, inWorld, mapOpen, editing, running, hubOpen, combat}) =>
    !!due && !!inWorld && !mapOpen && !editing && !running && !hubOpen && !combat;
  // A click or Esc in the tour's first moments (the click that opened the game, a stray Esc) is
  // ignored; after them it skips the tour on purpose.
  const SKIP_AFTER = 1500;
  // What opening something `at` ms into the tour does to it: null, it runs on; else it ends, and
  // `seen` says whether it counts as seen. The player opening a window (the hub too: the tour's
  // last caption says to open it) after the first moments ends it as seen, like a skip. A window
  // axidps or a plugin opens by itself ("auto": a toast, window.toggle) leaves it running. The
  // map and Arrange end it unseen, so it runs again later.
  const endOnOpen = (how, at) => how === "auto" ? null : {seen: how === "player" && at >= SKIP_AFTER};
  // The finished tour opens Arrange so a new player places the windows, but not mid-fight.
  const arrangeAtEnd = inCombat => !inCombat;

  return {layout, schedule, frame, morph, captionAt, feed, CAPTIONS, BUTTON, T, BARS, VERSION, due,
    mayArm, SKIP_AFTER, endOnOpen, arrangeAtEnd};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsIntro;
