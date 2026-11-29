// The world behind the overlay: a keep on a ridge at dusk, mountains, fog, and fires on the walls.
// Drawn once as SVG from a seed; every colour is a CSS variable (site.css .scene), so each theme
// paints its own sky. `paint(el, {seed, keepAt})` fills an <svg class="scene"> element.

const W = 1600, H = 900;

// A small seeded random, so a scene looks the same on every visit.
function rng(seed) {
  let s = seed >>> 0;
  return () => { s = (s + 0x6d2b79f5) >>> 0; let t = s; t = Math.imul(t ^ (t >>> 15), t | 1); // public-check:ok (mulberry32)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
}

// A ridgeline: summed waves, some folded (|sin|) for sharper peaks. `flat` levels it around a spot.
function ridge(r, base, amp, rough, flat) {
  const waves = Array.from({length: 5}, (_, i) => ({f: (0.0016 + r() * 0.002) * (i + 1) * rough, p: r() * 7, w: 1 / (i + 1.2), fold: r() < 0.5}));
  const y = x => {
    let v = 0;
    for (const k of waves) v += k.w * (k.fold ? 1 - 2 * Math.abs(Math.sin(x * k.f + k.p)) : Math.sin(x * k.f + k.p));
    let h = base - amp * v;
    if (flat) {
      const d = (x - flat.x) / flat.w, m = Math.exp(-d * d * d * d);
      h = h * (1 - m) + flat.y * m;
    }
    return h;
  };
  return y;
}
const area = (y, step = 8) => {
  let d = `M0 ${H} L0 ${y(0).toFixed(1)}`;
  for (let x = step; x <= W; x += step) d += ` L${x} ${y(x).toFixed(1)}`;
  return d + ` L${W} ${H} Z`;
};

// The keep: walls with crenellations, towers, a taller hall and flags. (cx, gy): its foot.
function keep(cx, gy) {
  const parts = [];
  // A wall or tower body; `merlons`: battlements along its top.
  const block = (x, w, h, merlons) => {
    let d = `M${x} ${gy} V${gy - h}`;
    if (merlons) {
      const n = Math.max(2, Math.round(w / 9)) * 2 - 1, mw = w / n;
      for (let i = 0; i < n; i++) {
        const x1 = (x + mw * (i + 1)).toFixed(1);
        d += i % 2 === 0 ? ` V${gy - h - 6} H${x1} V${gy - h}` : ` H${x1}`;
      }
    } else d += ` H${x + w}`;
    parts.push(d + ` V${gy} Z`);
  };
  const tower = (x, w, h) => { block(x, w, h, true); parts.push(`M${x - 3} ${gy - h} L${x + w / 2} ${gy - h - w * 0.9} L${x + w + 3} ${gy - h} Z`); };
  block(cx - 150, 300, 46, true);              // curtain wall
  tower(cx - 168, 30, 84); tower(cx + 138, 30, 84);
  tower(cx - 92, 26, 70); tower(cx + 66, 26, 70);
  block(cx - 44, 88, 118, true);                // the hall
  tower(cx - 22, 44, 150);                      // the keep's tower
  const gate = `M${cx - 14} ${gy} V${gy - 22} Q${cx} ${gy - 36} ${cx + 14} ${gy - 22} V${gy} Z`;
  const flags = [[cx, gy - 150 - 40], [cx - 153, gy - 84 - 27], [cx + 153, gy - 84 - 27]].map(([x, y]) =>
    `<path class="pole" d="M${x} ${y} v-26"/><path class="flag" d="M${x} ${y - 26} h22 l-6 6 l6 6 h-22 Z"/>`).join("");
  return {body: parts.join(" "), gate, flags};
}

export function paint(svg, {seed = 7, keepAt = 0.72, stars = 90, align = "xMidYMax"} = {}) {
  const r = rng(seed);
  svg.setAttribute("viewBox", `0 0 ${W} ${H}`);
  svg.setAttribute("preserveAspectRatio", align + " slice");
  const kx = W * keepAt;
  const far = ridge(r, 580, 120, 1, null);
  const far2 = ridge(r, 660, 80, 1.6, null);
  const midBase = 770, kTop = 742;
  const mid = ridge(r, midBase, 55, 1.2, {x: kx, w: 260, y: kTop});
  const near = ridge(r, 838, 40, 1.4, null);
  const front = ridge(r, 888, 18, 2, null);
  const k = keep(kx, kTop + 4);

  const starDots = Array.from({length: stars}, () => {
    const x = r() * W, y = r() * 430, s = r() < 0.12 ? 1.6 : 0.9;
    return `<circle cx="${x.toFixed(0)}" cy="${y.toFixed(0)}" r="${s}" style="opacity:${(0.25 + r() * 0.6).toFixed(2)};animation-delay:${(-r() * 6).toFixed(1)}s"/>`;
  }).join("");
  // Fires along the walls, each with a column of smoke.
  const spots = [[kx - 120, kTop - 40], [kx + 96, kTop - 62], [kx - 60, kTop - 8], [kx + 150, kTop - 2]];
  const fires = spots.map(([x, y], i) =>
    `<g class="fire" style="animation-delay:${(-i * 0.37).toFixed(2)}s"><circle cx="${x}" cy="${y}" r="38" fill="url(#fireglow)"/>` +
    `<circle class="core" cx="${x}" cy="${y}" r="3.5"/></g>`).join("");
  const smokes = spots.map(([x, y], i) => `<g class="smoke" style="animation-delay:${(-i * 2.3).toFixed(1)}s">` +
    [0, 1, 2].map(j => `<circle cx="${x + j * 7}" cy="${y - 30 - j * 40}" r="${16 + j * 12}"/>`).join("") + `</g>`).join("");
  const embers = Array.from({length: 26}, () => {
    const x = kx - 200 + r() * 400, y = kTop - r() * 40;
    return `<circle cx="${x.toFixed(0)}" cy="${y.toFixed(0)}" r="${(1 + r() * 1.4).toFixed(1)}" ` +
      `style="--dx:${((r() - 0.5) * 120).toFixed(0)}px;animation-duration:${(5 + r() * 6).toFixed(1)}s;animation-delay:${(-r() * 10).toFixed(1)}s"/>`;
  }).join("");

  svg.innerHTML = `
  <defs>
    <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" class="s-top"/><stop offset=".55" class="s-mid"/><stop offset=".78" class="s-low"/>
    </linearGradient>
    <radialGradient id="sun" cx="${(keepAt - 0.1) * 100}%" cy="72%" r="55%">
      <stop offset="0" class="sun-0"/><stop offset=".35" class="sun-1"/><stop offset="1" class="sun-2"/>
    </radialGradient>
    <radialGradient id="fireglow"><stop offset="0" class="fg-0"/><stop offset="1" class="fg-1"/></radialGradient>
    <filter id="blur-fog" x="-20%" y="-50%" width="140%" height="200%"><feGaussianBlur stdDeviation="28"/></filter>
    <filter id="blur-smoke" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="9"/></filter>
  </defs>
  <rect width="${W}" height="${H}" fill="url(#sky)"/>
  <rect width="${W}" height="${H}" fill="url(#sun)"/>
  <g class="stars">${starDots}</g>
  <path class="m1" d="${area(far)}"/>
  <path class="m1b" d="${area(far2)}"/>
  <g class="fog f1" filter="url(#blur-fog)"><ellipse cx="400" cy="700" rx="520" ry="34"/><ellipse cx="1250" cy="690" rx="460" ry="30"/></g>
  <g class="smokes" filter="url(#blur-smoke)">${smokes}</g>
  <path class="m2" d="${area(mid)}"/>
  <path class="keep" d="${k.body}"/>
  <path class="gate" d="${k.gate}"/>
  <g class="flags">${k.flags}</g>
  <g class="fires">${fires}</g>
  <g class="embers">${embers}</g>
  <g class="fog f2" filter="url(#blur-fog)"><ellipse cx="900" cy="815" rx="640" ry="40"/><ellipse cx="150" cy="830" rx="380" ry="34"/></g>
  <path class="m3" d="${area(near)}"/>
  <path class="m4" d="${area(front)}"/>`;
}
