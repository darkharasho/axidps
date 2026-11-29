// The landing page: a demo fight driving the overlay windows, and the interactive sections.
const $ = (s, el = document) => el.querySelector(s);
const $$ = (s, el = document) => [...el.querySelectorAll(s)];
const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;

// ---------- formatting, as the overlay does it (sdk/axidps.js fmt) ----------
const fmt = n => n >= 1e6 ? (n / 1e6).toFixed(n >= 1e7 ? 1 : 2) + "M" : n >= 1e4 ? (n / 1e3).toFixed(1) + "k"
  : Math.round(n).toLocaleString("en-US");
const clock = s => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

// ---------- theme picker ----------
{
  const row = $(".theme-row");
  const {THEMES, apply, current} = window.axidpsThemes;
  for (const th of THEMES) {
    const b = document.createElement("button");
    b.className = "swatch"; b.type = "button"; b.setAttribute("role", "radio"); b.dataset.theme = th.id;
    b.style.setProperty("--sw-bg", th.t[0]); b.style.setProperty("--sw-ac", th.t[12]);
    b.innerHTML = `<i></i>${th.label}`;
    b.addEventListener("click", () => apply(th.id));
    row.append(b);
  }
  const sync = () => $$(".swatch", row).forEach(b => {
    const on = b.dataset.theme === current();
    b.setAttribute("aria-checked", on); b.tabIndex = on ? 0 : -1;
  });
  row.addEventListener("keydown", e => {
    if (!["ArrowRight", "ArrowLeft", "ArrowDown", "ArrowUp"].includes(e.key)) return;
    e.preventDefault();
    const i = THEMES.findIndex(t => t.id === current());
    const n = THEMES[(i + (e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : THEMES.length - 1)) % THEMES.length];
    apply(n.id); $(`[data-theme="${n.id}"]`, row).focus();
  });
  document.addEventListener("axidps-theme", sync);
  sync();
}

// ---------- the demo fight ----------
// Profession colours are the overlay kit's (sdk/axidps.js PROF): 1 Guardian ... 9 Revenant.
const PROF = ["#888", "#72c1d9", "#ffd166", "#d09c59", "#8cdc82", "#c08f95", "#f68a87", "#b679d5", "#52a76f", "#d16e5a"];
const ROSTER = [
  ["Sentinel Vael", 1, "Firebrand", 17.2], ["Darkpaw", 2, "Berserker", 17.0], ["Morrow Kestrel", 8, "Scourge", 15.8, true],
  ["Ironwake", 2, "Spellbreaker", 15.7], ["Brannoc", 9, "Herald", 14.7], ["Ysolde Tam", 6, "Tempest", 14.0],
  ["Oren", 7, "Chronomancer", 13.8], ["Lys Harrow", 4, "Druid", 12.1], ["Quill", 5, "Deadeye", 11.2],
  ["Thessaly", 3, "Scrapper", 10.9], ["Corvin Ash", 8, "Reaper", 10.3], ["Mira", 7, "Virtuoso", 9.1],
  ["Dunmore", 4, "Untamed", 8.4], ["Saffi", 1, "Willbender", 7.6], ["Rook", 9, "Vindicator", 6.8],
];
const SHOW = 10, FIGHT_LEN = 150;
let fight;
const newFight = () => {
  fight = {
    t: 0, dealt: [], taken: [], downs: 0, kills: 0, deaths: 0, strips: 0, cleanses: 0, takenTotal: 0,
    players: ROSTER.map(([name, prof, spec, k, me]) => ({name, prof, spec, base: k * 1000 * (0.85 + Math.random() * 0.3),
      me: !!me, dmg: 0, dps: 0, down: 0})),
  };
};
newFight();

// Squad intensity rises and falls like pushes into a zerg, so the timeline has shape.
const wave = t => 0.55 + 0.45 * Math.sin(t / 9) * Math.sin(t / 23 + 1) + 0.25 * Math.sin(t / 3.1);

function step(dt) {
  fight.t += dt;
  const w = Math.max(0.08, wave(fight.t));
  let sum = 0;
  for (const p of fight.players) {
    const hit = p.base * w * dt * (0.6 + Math.random() * 0.8);
    p.dmg += hit; sum += hit;
    p.down += hit * (0.06 + Math.random() * 0.06);
    p.dps = p.dmg / Math.max(1, fight.t);
  }
  const taken = sum * (0.35 + 0.4 * Math.max(0, Math.sin(fight.t / 11 + 2))) * (0.7 + Math.random() * 0.6);
  fight.takenTotal += taken;
  fight.dealt.push(sum / dt); fight.taken.push(taken / dt);
  if (fight.dealt.length > 120) { fight.dealt.shift(); fight.taken.shift(); }
  if (Math.random() < 0.12 * w) fight.downs++;
  if (Math.random() < 0.08 * w) fight.kills++;
  if (Math.random() < 0.02) fight.deaths++;
  fight.strips += Math.random() < 0.6 * w ? 1 : 0;
  fight.cleanses += Math.random() < 0.5 ? 1 : 0;
}

// ---------- render the windows ----------
const rowsEl = $("[data-rows]");
rowsEl.style.setProperty("--n", SHOW);
const rowEls = new Map();
for (const p of fight.players) {
  const r = document.createElement("div");
  r.className = "row" + (p.me ? " me" : "");
  r.style.setProperty("--pc", PROF[p.prof]);
  r.innerHTML = `<span class="rk"></span><span class="nm"><img src="/assets/spec/${p.spec}.png" alt="${p.spec}" width="15" height="15"><span>${p.name}</span></span>
    <span class="num" data-c="dmg"></span><span class="num" data-c="dps"></span><span class="num hide-s" data-c="down"></span>`;
  rowsEl.append(r); rowEls.set(p.name, r);
}

function render() {
  const sorted = [...fight.players].sort((a, b) => b.dmg - a.dmg);
  const top = sorted[0].dmg || 1;
  sorted.forEach((p, i) => {
    const r = rowEls.get(p.name);
    r.style.transform = `translateY(${i * 21}px)`;
    r.style.visibility = i < SHOW ? "visible" : "hidden";
    r.querySelector(".rk").textContent = i + 1;
    r.querySelector(".nm").style.setProperty("--w", (p.dmg / top * 100).toFixed(1) + "%");
    r.querySelector('[data-c="dmg"]').textContent = fmt(p.dmg);
    r.querySelector('[data-c="dps"]').textContent = fmt(p.dps);
    r.querySelector('[data-c="down"]').textContent = fmt(p.down);
  });
  const total = fight.players.reduce((s, p) => s + p.dmg, 0);
  $("[data-meter-foot]").textContent = `${fight.players.length} players, ${fmt(total)} damage, ${fmt(total / Math.max(1, fight.t))} squad DPS`;
  $$("[data-clock]").forEach(c => c.textContent = clock(fight.t));
  const me = fight.players.find(p => p.me);
  $("[data-you-dps]").textContent = fmt(me.dps);
  $("[data-plugin-out]").textContent = fmt(me.dps);
  $("[data-fight]").innerHTML = [
    ["Duration", clock(fight.t)], ["Squad", fight.players.length], ["Damage", fmt(total)],
    ["Squad DPS", fmt(total / Math.max(1, fight.t))], ["Enemies downed", fight.downs], ["Kills", fight.kills],
    ["Strips", fight.strips], ["Cleanses", fight.cleanses], ["Damage taken", fmt(fight.takenTotal)], ["Deaths", fight.deaths],
  ].map(([k, v]) => `<dt>${k}</dt><dd>${v}</dd>`).join("");
  const max = Math.max(1, ...fight.dealt, ...fight.taken);
  const pts = arr => arr.map((v, i) => `${(i / 119 * 300).toFixed(1)},${(68 - v / max * 64).toFixed(1)}`).join(" ");
  $('[data-tl="dealt"]').setAttribute("points", pts(fight.dealt));
  $('[data-tl="taken"]').setAttribute("points", pts(fight.taken));
}

const toastEl = $("[data-toast]");
function toast(html) {
  toastEl.innerHTML = html; toastEl.classList.add("show");
  setTimeout(() => toastEl.classList.remove("show"), 3600);
}

// Warm up so the first paint is mid-fight, not an empty table.
for (let i = 0; i < 124; i++) step(0.5);
render();
setInterval(() => {
  if (document.hidden) return;
  step(0.5);
  if (fight.t >= FIGHT_LEN) {
    const d = new Date(), p2 = n => String(n).padStart(2, "0");
    const name = `${d.getFullYear()}${p2(d.getMonth() + 1)}${p2(d.getDate())}-${p2(d.getHours())}${p2(d.getMinutes())}${p2(d.getSeconds())}.zevtc`;
    toast(`Fight over. Log saved: <b>${name}</b>`);
    newFight();
    for (let i = 0; i < 4; i++) step(0.5);
  }
  render();
}, reduced ? 1500 : 500);

// ---------- where the windows start: laid out from the stage's real size, until someone drags one ----------
let moved = false;
function placeWindows() {
  const st = $("#stage");
  if (moved || getComputedStyle($(".win", st)).position !== "absolute") return;
  const W = st.clientWidth, H = st.clientHeight, g = 18;
  const box = id => $(`[data-win="${id}"]`, st);
  const size = id => { const r = box(id).getBoundingClientRect(); return {w: r.width, h: r.height}; };
  const m = size("meter"), y = size("you"), f = size("fight"), t = size("timeline");
  const set = (id, x, top) => { box(id).style.setProperty("--x", x / W * 100 + "%"); box(id).style.setProperty("--y", top / H * 100 + "%"); };
  const colW = Math.max(y.w, f.w);
  const top = Math.max(g, (H - (m.h + g + t.h)) / 2 - 10);
  set("meter", g + 6, top);
  set("timeline", g + 6, top + m.h + g);
  const rx = Math.max(g + 6 + m.w + g, W - colW - g - 10);
  set("you", rx + colW - y.w, top);
  set("fight", rx + colW - f.w, top + y.h + g);
}
new ResizeObserver(placeWindows).observe($("#stage"));
document.addEventListener("axidps-theme", () => requestAnimationFrame(placeWindows));
if (document.fonts) document.fonts.ready.then(placeWindows);

// ---------- dragging windows, with snapping like the game's Move windows ----------
const stage = $("#stage");
const wins = $$(".win", stage);
const SNAP = 10;
let guides = [];
const clearGuides = () => { guides.forEach(g => g.remove()); guides = []; };
const guide = (dir, at) => {
  const g = document.createElement("div");
  g.className = "guide " + dir; g.style[dir === "v" ? "left" : "top"] = at + "px";
  stage.append(g); guides.push(g);
};
for (const win of wins) {
  const bar = $(".win-bar", win);
  bar.addEventListener("pointerdown", e => {
    if (getComputedStyle(win).position !== "absolute") return;
    e.preventDefault();
    const sr = stage.getBoundingClientRect(), wr = win.getBoundingClientRect();
    const ox = e.clientX - wr.left, oy = e.clientY - wr.top;
    win.classList.add("dragging"); bar.setPointerCapture(e.pointerId); moved = true;
    const others = wins.filter(w => w !== win && !w.classList.contains("off")).map(w => {
      const r = w.getBoundingClientRect();
      return {l: r.left - sr.left, t: r.top - sr.top, r: r.right - sr.left, b: r.bottom - sr.top};
    });
    const move = ev => {
      let x = ev.clientX - sr.left - ox, y = ev.clientY - sr.top - oy;
      const w = wr.width, h = wr.height;
      x = Math.max(0, Math.min(sr.width - w, x)); y = Math.max(0, Math.min(sr.height - h, y));
      clearGuides();
      const xs = [0, sr.width / 2 - w / 2, sr.width - w], ys = [0, sr.height / 2 - h / 2, sr.height - h];
      for (const o of others) { xs.push(o.l, o.r + 6, o.l - w - 6, o.r - w); ys.push(o.t, o.b + 6, o.t - h - 6, o.b - h); }
      const sx = xs.find(v => Math.abs(v - x) < SNAP), sy = ys.find(v => Math.abs(v - y) < SNAP);
      if (sx !== undefined) { x = sx; guide("v", sx === sr.width - w ? sr.width - 1 : sx); }
      if (sy !== undefined) { y = sy; guide("h", sy === sr.height - h ? sr.height - 1 : sy); }
      win.style.setProperty("--x", (x / sr.width * 100) + "%");
      win.style.setProperty("--y", (y / sr.height * 100) + "%");
    };
    const up = () => {
      win.classList.remove("dragging"); clearGuides();
      bar.removeEventListener("pointermove", move); bar.removeEventListener("pointerup", up); bar.removeEventListener("pointercancel", up);
    };
    bar.addEventListener("pointermove", move); bar.addEventListener("pointerup", up); bar.addEventListener("pointercancel", up);
  });
}

// ---------- the map behind the windows: contour lines from a smooth height field ----------
{
  const cv = $(".contours"), ctx = cv.getContext("2d");
  const blobs = Array.from({length: 9}, () => ({x: Math.random(), y: Math.random(), r: 0.12 + Math.random() * 0.25, h: Math.random() < .3 ? -1 : 1}));
  const ph = [Math.random() * 6, Math.random() * 6];
  const field = (x, y) => {
    let v = 0.35 * Math.sin(x * 4.1 + ph[0]) * Math.cos(y * 3.3 + ph[1]) + 0.15 * Math.sin((x + y) * 9 + ph[1]);
    for (const b of blobs) { const dx = x - b.x, dy = y - b.y; v += b.h * Math.exp(-(dx * dx + dy * dy) / (b.r * b.r)); }
    return v;
  };
  function draw() {
    const r = cv.getBoundingClientRect(), dpr = Math.min(2, devicePixelRatio || 1);
    cv.width = r.width * dpr; cv.height = r.height * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, r.width, r.height);
    const cs = getComputedStyle(document.documentElement);
    const lineCol = cs.getPropertyValue("--line-hi").trim(), acc = cs.getPropertyValue("--accent-line").trim();
    const step = 10, cols = Math.ceil(r.width / step) + 1, rows = Math.ceil(r.height / step) + 1, asp = r.width / r.height;
    const g = new Float32Array(cols * rows);
    for (let j = 0; j < rows; j++) for (let i = 0; i < cols; i++) g[j * cols + i] = field(i * step / r.width * asp, j * step / r.height);
    const levels = 16, lo = -1, hi = 1.6;
    for (let L = 0; L < levels; L++) {
      const iso = lo + (hi - lo) * L / levels;
      ctx.beginPath();
      ctx.strokeStyle = L % 4 === 0 ? acc : lineCol;
      ctx.globalAlpha = L % 4 === 0 ? 0.9 : 0.55;
      ctx.lineWidth = L % 4 === 0 ? 1.2 : 0.8;
      for (let j = 0; j < rows - 1; j++) for (let i = 0; i < cols - 1; i++) {
        const a = g[j * cols + i], b = g[j * cols + i + 1], c = g[(j + 1) * cols + i + 1], d = g[(j + 1) * cols + i];
        const idx = (a > iso) | (b > iso) << 1 | (c > iso) << 2 | (d > iso) << 3;
        if (idx === 0 || idx === 15) continue;
        const x = i * step, y = j * step;
        const lerp = (p, q) => (iso - p) / (q - p);
        const T = [x + step * lerp(a, b), y], R = [x + step, y + step * lerp(b, c)];
        const B = [x + step * lerp(d, c), y + step], Lf = [x, y + step * lerp(a, d)];
        const segs = {1: [Lf, T], 2: [T, R], 3: [Lf, R], 4: [R, B], 5: [Lf, T, R, B], 6: [T, B], 7: [Lf, B],
          8: [B, Lf], 9: [B, T], 10: [T, R, B, Lf], 11: [B, R], 12: [R, Lf], 13: [R, T], 14: [T, Lf]}[idx];
        for (let k = 0; k < segs.length; k += 2) { ctx.moveTo(...segs[k]); ctx.lineTo(...segs[k + 1]); }
      }
      ctx.stroke();
    }
    ctx.globalAlpha = 1;
  }
  let t; const redraw = () => { clearTimeout(t); t = setTimeout(draw, 60); };
  new ResizeObserver(redraw).observe(cv);
  document.addEventListener("axidps-theme", redraw);
}

// ---------- tabs (hub and editor) ----------
for (const list of $$('[role="tablist"]')) {
  const tabs = $$('[role="tab"]', list);
  const select = tab => tabs.forEach(t => {
    const on = t === tab;
    t.setAttribute("aria-selected", on); t.tabIndex = on ? 0 : -1;
    document.getElementById(t.getAttribute("aria-controls")).hidden = !on;
  });
  tabs.forEach((t, i) => {
    t.addEventListener("click", () => select(t));
    t.addEventListener("keydown", e => {
      const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
      if (!d) return;
      const n = tabs[(i + d + tabs.length) % tabs.length]; select(n); n.focus();
    });
  });
}

// ---------- hub: windows (the list on the left drives the demo windows at the top) ----------
{
  const list = $("[data-hub-windows]"), pane = $("[data-win-settings]");
  const WINS = {
    meter: ["Damage and DPS", ["state", "rank", "foot"]],
    you: ["Your own DPS, large", ["state"]],
    fight: ["Squad totals", ["state"]],
    timeline: ["Damage over time", ["state", "foot"]],
  };
  const OPTS = {
    state: ["Show fight state", "The fight time and the light in the title bar.", "no-state"],
    rank: ["Rank numbers", "1, 2, 3 beside each name.", "no-rank"],
    foot: ["Footer", "Squad totals and the fight light.", "no-foot"],
  };
  const win = id => $(`[data-win="${id}"]`);
  const title = id => $(".win-bar b", win(id));
  let pick = "meter";
  const items = {};
  for (const id of Object.keys(WINS)) {
    const li = document.createElement("li");
    li.className = "w";
    li.innerHTML = `<span class="ic" aria-hidden="true"><i></i><i></i><i></i></span>
      <button type="button" class="nm"><b></b><small>${WINS[id][0]}</small></button>
      <button type="button" class="show hide">Hide</button>`;
    $(".nm", li).addEventListener("click", () => { pick = id; draw(); });
    $(".show", li).addEventListener("click", () => { win(id).classList.toggle("off"); draw(); });
    items[id] = li; list.append(li);
  }
  function draw() {
    for (const [id, li] of Object.entries(items)) {
      const off = win(id).classList.contains("off"), name = title(id).textContent;
      li.classList.toggle("on", id === pick); li.classList.toggle("hid", off);
      $(".nm b", li).textContent = name;
      $(".nm", li).setAttribute("aria-pressed", id === pick);
      const sh = $(".show", li);
      sh.textContent = off ? "Show" : "Hide"; sh.classList.toggle("hide", !off);
      sh.setAttribute("aria-label", `${off ? "Show" : "Hide"} ${name}`);
    }
    const w = win(pick), off = w.classList.contains("off");
    pane.innerHTML = `<div class="head"><div><h4></h4><p>${WINS[pick][0]}</p></div>
      <button type="button" class="hbtn" data-hs>${off ? "Show" : "Hide"}</button></div>
      <div class="grid"><div class="opt"><div>Name<small>Empty: its usual name.</small></div>
        <input class="field" name="window-name" maxlength="24" aria-label="Window name"></div>
      ${WINS[pick][1].map(k => `<div class="opt"><div>${OPTS[k][0]}<small>${OPTS[k][1]}</small></div>
        <button type="button" class="tog${w.classList.contains(OPTS[k][2]) ? "" : " on"}" role="switch"
          aria-checked="${!w.classList.contains(OPTS[k][2])}" aria-label="${OPTS[k][0]}" data-k="${k}"><i></i></button></div>`).join("")}</div>`;
    $("h4", pane).textContent = title(pick).textContent;
    const input = $("input", pane);
    input.value = title(pick).textContent;
    input.addEventListener("input", () => {
      title(pick).textContent = input.value.trim() || title(pick).dataset.name;
      $("h4", pane).textContent = $(".nm b", items[pick]).textContent = title(pick).textContent;
    });
    $("[data-hs]", pane).addEventListener("click", () => { w.classList.toggle("off"); draw(); });
    $$(".tog", pane).forEach(t => t.addEventListener("click", () => {
      const on = !w.classList.toggle(OPTS[t.dataset.k][2]);
      t.classList.toggle("on", on); t.setAttribute("aria-checked", on);
    }));
  }
  for (const id of Object.keys(WINS)) title(id).dataset.name = title(id).textContent;
  draw();
}

// ---------- hub: plugins (the store list, with a trust bar on each row) ----------
{
  const PLUGINS = [
    {name: "Fight recap", by: "sable", v: true, ver: "1.1.0", have: "1.0.0", on: true,
      desc: "A short summary card of each saved fight, with your best skills.",
      uses: "Reads the fight logs axidps saves. Talks to api.guildwars2.com."},
    {name: "Commander compass", by: "wren", v: true, ver: "2.0.1",
      desc: "An arrow at the edge of your screen pointing to your commander.",
      uses: "Reads your squad and party.", deep: "Reads your position and camera. Sees where your squad mates are."},
    {name: "Boon uptime", by: "tali", v: false, ver: "0.4.0",
      desc: "Your subgroup's boons over the fight, as one compact table.",
      uses: "Reads your fight data. Reads your squad and party.",
      note: "Not checked yet. It can only use the permissions above."},
  ];
  const list = $("[data-plugins]"), filters = $("[data-pfilters]"), pill = $("[data-plug-n]");
  const FILTERS = [["all", "Everything", () => true], ["installed", "Installed", p => p.have],
    ["update", "Has an update", p => p.have && p.have !== p.ver]];
  let filter = "all";
  function draw() {
    list.innerHTML = "";
    for (const p of PLUGINS) {
      const li = document.createElement("li");
      li.className = "srow" + (p.v ? " v" : "");
      li.hidden = !FILTERS.find(f => f[0] === filter)[2](p);
      const up = p.have && p.have !== p.ver;
      const acts = !p.have ? `<button type="button" class="hbtn primary" data-a="install">Install</button>`
        : (up ? `<button type="button" class="hbtn primary" data-a="update">Update</button>` : "") +
          `<button type="button" class="quiet" data-a="toggle" aria-pressed="${!!p.on}">${p.on ? "Turn off" : "Turn on"}</button>` +
          `<button type="button" class="quiet" data-a="remove">Remove</button>`;
      li.innerHTML = `<div class="rtop"><span class="nm"><b>${p.name}</b><span class="trust">${p.v ? "verified" : "unverified"}</span><span class="au">${p.by}</span></span>
        <span class="ver${up ? " up" : ""}">${p.ver}${p.have ? `<span class="have">${p.on ? "On" : "Installed"}</span>` : ""}</span>
        <span class="sa">${acts}</span></div>
        <div class="desc">${p.desc}</div>
        <div class="uses">${p.uses}${p.deep ? ` <em>${p.deep}</em>` : ""}${up ? ` You have ${p.have}.` : ""}</div>
        ${p.note ? `<div class="snote">${p.note}</div>` : ""}`;
      $$("button", li).forEach(b => b.addEventListener("click", () => {
        const a = b.dataset.a;
        if (a === "install") { p.have = p.ver; p.on = false; }
        if (a === "update") p.have = p.ver;
        if (a === "toggle") p.on = !p.on;
        if (a === "remove") { p.have = null; p.on = false; }
        draw();
        // Keep focus in the row: on the same action if it's still there, else the row's first button.
        const row = list.children[PLUGINS.indexOf(p)];
        ($(`[data-a="${a}"]`, row) || $("button", row)).focus();
      }));
      list.append(li);
    }
    filters.innerHTML = "";
    for (const [id, label, test] of FILTERS) {
      const li = document.createElement("li");
      li.innerHTML = `<button type="button" class="pf${id === filter ? " on" : ""}" aria-pressed="${id === filter}">${label}<i>${PLUGINS.filter(test).length}</i></button>`;
      $("button", li).addEventListener("click", () => { filter = id; draw(); $$(".pf", filters)[FILTERS.findIndex(f => f[0] === id)].focus(); });
      filters.append(li);
    }
    const n = PLUGINS.filter(FILTERS[2][2]).length;
    pill.textContent = n ? `${n} update` + (n > 1 ? "s" : "") : "";
  }
  draw();
}

// ---------- hub: options (Look: the overlay's themes, which also re-skin this page; Updates) ----------
{
  const nav = $("[data-onav]");
  $$(".pf", nav).forEach(b => b.addEventListener("click", () => {
    $$(".pf", nav).forEach(x => { x.classList.toggle("on", x === b); x.setAttribute("aria-pressed", x === b); });
    $$("[data-opage]").forEach(pg => pg.hidden = pg.dataset.opage !== b.dataset.op);
  }));

  const {THEMES, apply, current} = window.axidpsThemes;
  // How each theme draws its title bar and rows (ui.js THEMES[].s.bar / .rows).
  const LOOK = {midnight: ["flat", "fill"], glass: ["flat", "line"], terminal: ["line", "line"], ember: ["fill", "fill"],
    verdant: ["flat", "fill"], frost: ["flat", "line"], contrast: ["fill", "fill"]};
  const KEYS = ["bg", "bar", "raise", "raise-hi", "btn", "btn-hi", "line", "line-hi", "text", "title", "dim", "faint",
    "accent", "accent-hi", "accent-line", "accent-soft", "good", "bad", "tip"];
  const cards = $("[data-theme-cards]");
  for (const t of THEMES) {
    const c = k => t.t[KEYS.indexOf(k)], [barS, rowS] = LOOK[t.id] || ["flat", "fill"], r = Math.min(t.r, 10);
    const bar = (col, f) => rowS === "line"
      ? `<i style="width:${f}%;height:3px;background:${col};border-radius:2px"></i>`
      : `<i style="width:${f}%;background:${col}66;border-left:2px solid ${col};border-radius:${Math.min(r, 3)}px"></i>`;
    const line = barS === "line";
    const b = document.createElement("button");
    b.type = "button"; b.className = "th"; b.dataset.theme = t.id;
    b.setAttribute("role", "radio"); b.setAttribute("aria-label", t.label);
    b.style.cssText = `background:${c("bg")};border-radius:${r}px;font-family:${t.font}`;
    b.innerHTML = `<span class="tb" style="color:${line ? c("accent") : c("title")};background:${barS === "fill" ? c("bar") : "transparent"};` +
      `border-bottom:${line ? 2 : 1}px solid ${line ? c("accent-line") : c("line")};${t.caps ? "text-transform:uppercase;letter-spacing:.08em" : ""}">${t.label}</span>` +
      `<span class="rows">${bar(c("accent"), 92)}${bar(c("good"), 70)}${bar(c("dim"), 48)}</span>`;
    b.addEventListener("click", () => apply(t.id));
    cards.append(b);
  }
  const sync = () => $$(".th", cards).forEach(b => {
    const on = b.dataset.theme === current();
    b.setAttribute("aria-checked", on); b.tabIndex = on ? 0 : -1;
  });
  cards.addEventListener("keydown", e => {
    const d = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    const i = THEMES.findIndex(t => t.id === current()), n = THEMES[(i + d + THEMES.length) % THEMES.length];
    apply(n.id); $(`[data-theme="${n.id}"]`, cards).focus();
  });
  document.addEventListener("axidps-theme", sync);
  sync();
}

{
  const line = $("[data-update-line]"), bar = $("[data-update-bar]"), checks = $("[data-update-checks]");
  const go = $("[data-update-go]"), close = $("[data-update-close]"), auto = $("[data-update-auto]"), verEl = $("[data-update-ver]");
  let ver = [0, 2, 0], busy = false;
  const v = () => ver.join(".");
  const wait = ms => new Promise(r => setTimeout(r, reduced ? 0 : ms));
  auto.addEventListener("click", () => {
    const on = auto.classList.toggle("on"); auto.setAttribute("aria-checked", on);
  });
  go.addEventListener("click", async () => {
    if (busy) return; busy = true; go.disabled = true;
    ver = [ver[0], ver[1], ver[2] + 1];
    checks.innerHTML = ""; bar.style.width = "0";
    if (!auto.classList.contains("on")) {
      line.textContent = `Version ${v()} is ready. Switch on automatic updates to install it.`;
      ver[2]--; busy = false; go.disabled = false; return;
    }
    line.textContent = `Downloading ${v()}…`;
    for (let i = 1; i <= 4; i++) { bar.style.width = i * 25 + "%"; await wait(350); }
    for (const c of ["Matches the release checksums", "Signature is valid", "Waiting for the game to close"]) {
      const li = document.createElement("li"); li.textContent = c; checks.append(li);
      await wait(450); if (!c.startsWith("Waiting")) li.className = "ok";
    }
    line.textContent = `Version ${v()} installs when you close the game`;
    close.disabled = false;
  });
  close.addEventListener("click", async () => {
    close.disabled = true;
    line.textContent = `Installing ${v()}…`;
    checks.lastElementChild.className = "ok"; checks.lastElementChild.textContent = "Game closed";
    await wait(900);
    verEl.textContent = v();
    line.textContent = `Up to date on ${v()}`; bar.style.width = "0"; busy = false; go.disabled = false;
  });
}

// ---------- patch day ----------
{
  const FEATURES = [
    ["Combat capture", "Every hit, heal and boon in your squad"], ["Meter windows", "The overlay and the hub"],
    ["Fight logs", "Saved for every fight"], ["Healing sharing", "Over the relay"], ["Custom cursors", "Your own images"],
    ["Squad positions", "For plugins that use them"], ["World markers", "Drawn over the game world"],
  ];
  const list = $("[data-features]"), out = $("[data-patch-out]"), btn = $("[data-patch-go]"), buildEl = $("[data-build]");
  const items = FEATURES.map(([n, d]) => {
    const li = document.createElement("li"); li.className = "feat";
    li.innerHTML = `<span class="dot" aria-hidden="true"></span><span><b>${n}</b><br><small>${d}</small></span><small class="st">Verified</small>`;
    list.append(li); return li;
  });
  let build = 187402, round = 0, busy = false;
  const wait = ms => new Promise(r => setTimeout(r, reduced ? 0 : ms));
  btn.addEventListener("click", async () => {
    if (busy) return; busy = true; btn.disabled = true;
    round++;
    build += 100 + Math.floor(Math.random() * 60);
    buildEl.textContent = build.toLocaleString("en-US");
    const fixing = round % 2 === 0;
    out.textContent = fixing ? "A new axidps release verified the rest. Checking again…" : "The game changed. Checking each feature against the new build…";
    items.forEach(li => { li.className = "feat pending"; $(".st", li).textContent = "Waiting"; });
    // On a patch, the parts that read the most game memory are the ones that might not verify.
    const fails = fixing ? [] : [6, Math.random() < .5 ? 5 : 4];
    for (const [i, li] of items.entries()) {
      li.className = "feat checking"; $(".st", li).textContent = "Checking";
      await wait(320);
      const bad = fails.includes(i);
      li.className = "feat" + (bad ? " off" : ""); $(".st", li).textContent = bad ? "Off until verified" : "Verified";
    }
    const offNames = fails.map(i => FEATURES[i][0].toLowerCase());
    out.textContent = fixing
      ? "Everything is back on. The update installed when the game closed."
      : `${FEATURES.length - fails.length} of ${FEATURES.length} verified. ${offNames.join(" and ").replace(/^./, c => c.toUpperCase())} wait for an axidps update; your meter and logs carry on.`;
    btn.textContent = fixing ? "Apply a game update" : "Install the next axidps release";
    busy = false; btn.disabled = false;
  });
}

// ---------- plugin walls ----------
{
  const TEXT = {
    sandbox: ["The sandbox, for every plugin", "Each window runs in its own locked-down frame. It can't reach the overlay, other plugins or your files, and it can only talk to the web hosts its manifest names, over HTTPS."],
    perm: ["Permissions you approve", "The plugin lists what it wants: your fight, your squad, your position, your build. You see each one in plain words before you click Enable. Ask for more in an update and it switches off until you agree again."],
    trust: ["Trust, checked by signature", "Anything beyond the basics only loads once the plugin registry has reviewed it. axidps checks that approval with signatures built into the app."],
  };
  const out = $("[data-layer-text]");
  const pick = k => {
    $$(".layer").forEach(l => l.classList.toggle("active", $("button", l).dataset.layer === k));
    $$("[data-layer]").forEach(b => b.setAttribute("aria-pressed", b.dataset.layer === k));
    out.innerHTML = `<b>${TEXT[k][0]}</b>${TEXT[k][1]}`;
  };
  $$("[data-layer]").forEach(b => b.addEventListener("click", () => pick(b.dataset.layer)));
  pick("sandbox");
}

// ---------- pipeline ----------
{
  const pipe = $("[data-pipe]"), svg = $(".pipe-lines", pipe), out = $("[data-node-text]");
  const TEXT = {
    dll: ["In the game", "A small DLL rides along with the game and records combat events. It checks each of its features against the running game build and turns off any it can't verify."],
    ring: ["The event ring", "Events cross to the rest of axidps through shared memory: a lock-free ring each game client writes on its own, so multiboxing is logged too and the game never waits on axidps."],
    core: ["axidps-core, in Rust", "The fight processor. It tracks every player, decides when fights start and end, builds the live feed for the windows and writes the log."],
    overlay: ["The overlay, drawn by Servo", "A browser engine written in Rust draws every window, the hub and your plugins from HTML, CSS and JavaScript, then hands the frames back to the game."],
    logs: ["Standard logs", "Each fight is written as a .zevtc log to the folder Elite Insights and log uploaders already watch. Nothing to set up."],
  };
  const nodes = $$(".node", pipe);
  const pick = k => {
    nodes.forEach(n => n.setAttribute("aria-pressed", n.dataset.node === k));
    out.innerHTML = `<b>${TEXT[k][0]}</b><p>${TEXT[k][1]}</p>`;
  };
  nodes.forEach(n => n.addEventListener("click", () => pick(n.dataset.node)));
  pick("core");

  // Lines between the nodes' edges, recomputed from where the nodes really are.
  let paths = [];
  const layout = () => {
    const pr = pipe.getBoundingClientRect();
    svg.setAttribute("viewBox", `0 0 ${pr.width} ${pr.height}`);
    const box = k => { const r = $(`[data-node="${k}"]`, pipe).getBoundingClientRect();
      return {l: r.left - pr.left, r: r.right - pr.left, cy: r.top - pr.top + r.height / 2}; };
    const [d, ri, c, o, lg] = ["dll", "ring", "core", "overlay", "logs"].map(box);
    const ds = [
      `M${d.r} ${d.cy} H${ri.l}`, `M${ri.r} ${ri.cy} H${c.l}`,
      `M${c.r} ${c.cy} C${(c.r + o.l) / 2} ${c.cy} ${(c.r + o.l) / 2} ${o.cy} ${o.l} ${o.cy}`,
      `M${c.r} ${c.cy} C${(c.r + lg.l) / 2} ${c.cy} ${(c.r + lg.l) / 2} ${lg.cy} ${lg.l} ${lg.cy}`,
    ];
    $$("path", svg).forEach((p, i) => p.setAttribute("d", ds[i]));
    paths = $$("path", svg);
  };
  new ResizeObserver(layout).observe(pipe);
  layout();

  if (!reduced) {
    const packets = [];
    let last = 0, visible = false;
    new IntersectionObserver(([e]) => { visible = e.isIntersecting; }).observe(pipe);
    const spawn = () => {
      const branch = Math.random() < 0.75 ? 2 : 3;
      const el = document.createElement("i"); el.className = "packet" + (branch === 3 ? " log" : "");
      pipe.append(el); packets.push({el, route: [0, 1, branch], seg: 0, d: 0});
    };
    const frame = now => {
      const dt = Math.min(50, now - (last || now)); last = now;
      if (visible && paths.length && getComputedStyle(svg).display !== "none") {
        if (Math.random() < dt / 150) spawn();
        for (let i = packets.length - 1; i >= 0; i--) {
          const p = packets[i], path = paths[p.route[p.seg]], len = path.getTotalLength();
          p.d += dt * 0.32;
          if (p.d > len) { p.seg++; p.d = 0; if (p.seg >= p.route.length) { p.el.remove(); packets.splice(i, 1); continue; } }
          const pt = paths[p.route[p.seg]].getPointAtLength(p.d);
          p.el.style.left = pt.x + "px"; p.el.style.top = pt.y + "px";
        }
      }
      requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  }
}

// ---------- download: the newest release's file for this platform ----------
{
  const isLinux = /Linux|X11|CrOS/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent);
  const isWin = /Windows/.test(navigator.userAgent);
  const labels = $$("[data-download-label]");
  if (isWin) labels.forEach(l => l.textContent = "Download for Windows");
  if (isLinux) labels.forEach(l => l.textContent = "Download for Linux");
  if (isLinux) { const alt = $("[data-download-alt]"); alt.textContent = "Setting up on Linux and Steam Deck"; }
  fetch("https://api.github.com/repos/darkharasho/axidps/releases?per_page=10", {headers: {Accept: "application/vnd.github+json"}})
    .then(r => r.ok ? r.json() : Promise.reject(r.status))
    .then(rels => {
      const rel = rels.find(r => !r.draft && r.assets?.length);
      if (!rel) return;
      const want = isLinux ? /\.AppImage$/ : isWin ? /-Setup\.exe$/ : null;
      const asset = want && rel.assets.find(a => want.test(a.name));
      $$("[data-download]").forEach(a => a.href = asset ? asset.browser_download_url : rel.html_url);
      const meta = $("[data-download-meta]");
      if (meta) meta.textContent = `Version ${rel.tag_name.replace(/^v/, "")}. Free and open source. Windows, Linux and Steam Deck.`;
    })
    .catch(() => {});
}
