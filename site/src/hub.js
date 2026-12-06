// The hub demo: the overlay's sidebar hub (apps/axidps-overlay/page/ui.js, its design mockup
// docs/design/hub-mock.html), drawn in its own colours as in game. A page per area, per window and
// per installed plugin; back and forward; settings search. The Windows pages drive the demo windows
// at the top of the page, Appearance re-skins the page, and Software Update plays an update.
import {ICONS} from "./hub-icons.js";

const root = document.querySelector("[data-hub]");
const $ = (s, el = root) => el.querySelector(s);
const $$ = (s, el = root) => [...el.querySelectorAll(s)];
const esc = s => String(s).replace(/[&<>"]/g, c => ({"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;"})[c]);
const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;

// A Lucide icon as inline SVG. build.mjs copies every icon named as i("…") here into hub-icons.js.
const i = (name, size = 15) => `<svg class="lu" viewBox="0 0 24 24" width="${size}" height="${size}" aria-hidden="true">` +
  (ICONS[name] || []).map(([tag, a]) => `<${tag} ${Object.entries(a).map(([k, v]) => `${k}="${v}"`).join(" ")}/>`).join("") + `</svg>`;

// Click handlers by index, re-made on every draw (as the mockup does).
let H = [];
const h = fn => `data-h="${H.push(fn) - 1}"`;

// ---------------- state ----------------
const DEMO = {
  meter: {sub: "Damage and DPS", opts: ["state", "rank", "foot"]},
  you: {sub: "Your own DPS, large", opts: ["state"]},
  fight: {sub: "Squad totals", opts: ["state"]},
  timeline: {sub: "Damage over time", opts: ["state", "foot"]},
};
const OPTS = {
  state: ["Fight state", "The fight time and the light in the title bar.", "no-state"],
  rank: ["Rank numbers", "1, 2, 3 beside each name.", "no-rank"],
  foot: ["Footer", "Squad totals under the rows.", "no-foot"],
};
const win = id => document.querySelector(`[data-win="${id}"]`);
const winTitle = id => $(".win-bar b", win(id));
for (const id of Object.keys(DEMO)) winTitle(id).dataset.name = winTitle(id).textContent;
const winOn = id => !win(id).classList.contains("off");

const PL = [
  {id: "sqcd", name: "Squad Cooldowns", by: "darkharasho", ver: "0.1.0", have: "0.1.0", on: true, color: "#3d7bf5", ic: "timer", trust: "ok",
    short: "Squad skill recharge timers", desc: "Every key cooldown in your squad in one list: stability, cleanses, resurrects and more.",
    sees: ["Your squad", "Your fight"], set: [["Only my subgroup", false], ["Show recharge as bars", true]], keys: [["Show or hide cooldowns", "Alt+Shift+C"]]},
  {id: "markers", name: "Marker Packs", by: "darkharasho", ver: "0.2.0", have: "0.1.0", on: true, color: "#8957e5", ic: "map-pin", trust: "ok",
    short: "TacO & Blish HUD markers", desc: "Load marker and trail packs made for TacO or Blish HUD, drawn right in the world.",
    sees: ["The map you're on"], deep: ["Your position", "The camera"], set: [["Show trails", true], ["Fade around your character", true]], keys: [["Show or hide markers", "Alt+Shift+K"]]},
  {id: "recap", name: "Death Recap", by: "darkharasho", ver: "0.1.9", have: "0.1.9", on: true, color: "#d1453b", ic: "skull", trust: "ok",
    short: "What just killed you", desc: "When you go down or die, see who hit you, with what, and how hard, in the seconds before.",
    sees: ["Your fight"], set: [["Open when I die", true], ["Also when I'm downed", false]], keys: [["Open the last recap", ""]]},
  {id: "stats", name: "Session Stats", by: "darkharasho", ver: "0.2.0", have: "0.2.0", on: false, color: "#2ea043", ic: "bar-chart-3", trust: "ok",
    short: "Kills, deaths and rank points", desc: "Your WvW progress this session, beside your lifetime totals from the Guild Wars 2 API.",
    sees: ["Your fight", "The map you're on"], deep: ["Your account, through the GW2 API"], set: [["Reset when the game starts", true]], keys: []},
  {id: "compass", name: "Commander Compass", by: "wren", ver: "2.0.1", color: "#1a92a8", ic: "crosshair", trust: "ok",
    short: "An arrow to your commander", desc: "An arrow at the edge of your screen pointing to your commander.",
    sees: ["Your squad"], deep: ["Your position", "The camera"], set: [["Hide when the commander is on screen", true]], keys: []},
  {id: "boons", name: "Boon Uptime", by: "tali", ver: "0.4.0", color: "#c98a12", ic: "shield-check", trust: "new",
    short: "Subgroup boons as a table", desc: "Your subgroup's boons over the fight, as one compact table.",
    sees: ["Your fight", "Your squad"], set: [["Only boons I give", false]], keys: []},
];
const P = id => PL.find(p => p.id === id);
const hasUpdate = p => p.have && p.have !== p.ver;

const S = {
  page: "windows", back: [], fwd: [], q: "", flash: null, rec: null,
  storeShow: "All",
  set: {players: 10, join: true, worldmap: true, gadgets: true, relay: true, record: true, notices: true, sounds: true, onKill: false,
    autoUpd: true, testBuilds: false},
  profiles: [{id: "a", name: "WvW zerg", chars: "Sentinel Vael", on: true}, {id: "b", name: "Roaming", chars: "No characters yet", on: false}],
  keys: [["Open or close the hub", "Alt+Shift+M"], ["Hide or show the overlay", "Alt+Shift+H"], ["Arrange windows", "Alt+Shift+L"]],
  ver: [1, 1, 2], updating: null,
};

// ---------------- navigation ----------------
const TITLES = {windows: "Windows", appearance: "Appearance", profiles: "Profiles", store: "Plugin Store", hotkeys: "Hotkeys",
  combat: "Combat & Logs", notifications: "Notifications", update: "Software Update"};
const titleOf = p => p.startsWith("win:") ? winTitle(p.slice(4)).textContent : p.startsWith("plugin:") ? P(p.slice(7)).name : TITLES[p];
const activeOf = p => p.startsWith("win:") ? "windows" : p;
function go(page, flash) {
  if (page !== S.page) { S.back.push(S.page); S.fwd = []; }
  S.page = page; S.flash = flash || null; S.q = ""; S.rec = null; $(".h-search input").value = "";
  draw(true);
}
function step(dir) {
  const from = dir < 0 ? S.back : S.fwd, to = dir < 0 ? S.fwd : S.back;
  if (!from.length) return;
  to.push(S.page); S.page = from.pop(); S.rec = null; S.flash = null; draw(true);
}
function toast(msg) {
  const t = $(".h-toast");
  t.querySelector("span").textContent = msg; t.classList.add("show");
  clearTimeout(toast.t); toast.t = setTimeout(() => t.classList.remove("show"), 2400);
}

// ---------------- pieces ----------------
const tog = (on, fn, label) => `<button type="button" class="h-sw${on ? " on" : ""}" role="switch" aria-checked="${on}" aria-label="${esc(label)}" ${h(fn)}><i></i></button>`;
const btn = (label, fn, cls = "") => `<button type="button" class="h-btn ${cls}" ${h(fn)}>${label}</button>`;
const row = (label, ctl = "", o = {}) => `<div class="h-row${o.click ? " click" : ""}" data-anchor="${esc(o.anchor || label)}" ${o.click ? h(o.click) : ""}>` +
  (o.lead || "") + `<div class="h-lab">${esc(label)}${o.sub ? `<small>${o.sub}</small>` : ""}</div>` +
  `<div class="h-ctl">${ctl}${o.click ? `<span class="h-chev">${i("chevron-right", 14)}</span>` : ""}</div></div>`;
const group = (title, rows, foot) => (title ? `<h4 class="h-gh">${esc(title)}</h4>` : `<div class="h-gap"></div>`) +
  `<div class="h-group">${rows.filter(Boolean).join("")}</div>` + (foot ? `<p class="h-foot">${foot}</p>` : "");
const tile = (color, ic, cls = "h-mini") => `<span class="${cls}" style="background:${color}">${i(ic, cls === "h-big" ? 26 : 14)}</span>`;
const keycap = (k, rec, fn) => rec ? `<button type="button" class="h-kc rec" ${h(fn)}>Press a shortcut…</button>`
  : k ? `<button type="button" class="h-kc" ${h(fn)} aria-label="Change shortcut ${esc(k)}">${k.split("+").map(x => `<kbd>${esc(x)}</kbd>`).join("")}</button>`
  : `<button type="button" class="h-kc none" ${h(fn)}>Add shortcut</button>`;
const trust = p => p.trust === "ok" ? `<span class="h-trust ok">${i("shield-check", 12)}Reviewed</span>`
  : `<span class="h-trust warn">${i("shield-alert", 12)}Not reviewed yet</span>`;
const set = (k, label, sub) => row(label, tog(S.set[k], () => { S.set[k] = !S.set[k]; draw(); }, label), {sub});

// ---------------- sidebar ----------------
function side() {
  if (S.q) return results();
  const act = activeOf(S.page);
  const it = (page, label, ic, color, o = {}) => `<button type="button" class="h-si${act === page ? " on" : ""}${o.off ? " off" : ""}${o.sub ? " two" : ""}" ` +
    `${act === page ? 'aria-current="page"' : ""} ${h(() => go(page))}><span class="h-ic" style="background:${color}">${i(ic, o.sub ? 14 : 13)}</span>` +
    `<span class="h-sl">${esc(label)}${o.sub ? `<small>${esc(o.sub)}</small>` : ""}</span>${o.extra || ""}</button>`;
  const ups = PL.filter(hasUpdate).length;
  const mine = PL.filter(p => p.have).sort((a, b) => b.on - a.on);
  return it("windows", "Windows", "layout-dashboard", "#3d6fd9") + it("appearance", "Appearance", "palette", "#9b59d0") +
    it("profiles", "Profiles", "user-round", "#5b6b84") +
    it("store", "Plugin Store", "shopping-bag", "#1f8fe0", {extra: ups ? `<span class="h-badge" aria-label="${ups} update${ups > 1 ? "s" : ""}">${ups}</span>` : ""}) +
    (mine.length ? `<div class="h-sh">Plugins</div>` : "") +
    mine.map(p => it("plugin:" + p.id, p.name, p.ic, p.on ? p.color : "#3a414d",
      {sub: p.short, off: !p.on, extra: p.on ? "" : `<span class="h-soff">Off</span>`})).join("") +
    `<div class="h-sh">General</div>` +
    it("hotkeys", "Hotkeys", "keyboard", "#5b6b84") + it("combat", "Combat & Logs", "swords", "#c0392b") +
    it("notifications", "Notifications", "bell", "#d9534f") + it("update", "Software Update", "refresh-cw", "#5b6b84",
      {extra: S.updating?.ready ? `<span class="h-dot" aria-label="ready to install"></span>` : ""});
}

// Search: every page, window, setting, hotkey and plugin, matched on its words.
function index() {
  const out = [];
  const add = (label, page, where, anchor) => out.push({label, page, where, anchor});
  for (const p of Object.keys(TITLES)) add(TITLES[p], p, "Page");
  for (const id of Object.keys(DEMO)) {
    add(winTitle(id).textContent, "win:" + id, "Window");
    for (const k of DEMO[id].opts) add(OPTS[k][0], "win:" + id, winTitle(id).textContent, OPTS[k][0]);
  }
  for (const [label, page] of [["Players per table", "windows"], ["Join windows that touch", "windows"], ["Hide with the world map", "windows"],
    ["Theme", "appearance"], ["Count gadgets and siege", "combat"], ["Record fight logs", "combat"], ["Clear this fight", "combat"],
    ["Clear session", "combat"], ["Plugin notices", "notifications"], ["Sounds", "notifications"], ["Install updates automatically", "update"],
    ["Test builds", "update"]]) add(label, page, TITLES[page], label);
  for (const [name] of S.keys) add(name, "hotkeys", "Hotkeys", name);
  for (const p of PL) {
    add(p.name, p.have ? "plugin:" + p.id : "store", p.have ? "Plugin" : "Plugin Store", p.have ? undefined : p.name);
    if (p.have) for (const [label] of p.set) add(label, "plugin:" + p.id, p.name, label);
  }
  return out;
}
function results() {
  const words = S.q.toLowerCase().split(/\s+/).filter(Boolean);
  const hits = index().filter(r => words.every(w => (r.label + " " + r.where).toLowerCase().includes(w))).slice(0, 12);
  if (!hits.length) return `<p class="h-none">Nothing matches “${esc(S.q)}”.</p>`;
  return `<div class="h-sh">Results</div>` + hits.map((r, n) => `<button type="button" class="h-si two h-res${n === 0 ? " first" : ""}" ` +
    `${h(() => go(r.page, r.anchor))}><span class="h-sl">${esc(r.label)}<small>${esc(r.where)}</small></span></button>`).join("");
}

// ---------------- pages ----------------
function pWindows() {
  const stage = document.getElementById("stage").getBoundingClientRect();
  const ids = Object.keys(DEMO), on = ids.filter(winOn), off = ids.filter(id => !winOn(id));
  const rect = id => {
    const r = win(id).getBoundingClientRect(), pc = (v, of) => (v / of * 100).toFixed(2) + "%";
    return `<button type="button" class="h-wr" style="left:${pc(r.left - stage.left, stage.width)};top:${pc(r.top - stage.top, stage.height)};` +
      `width:${pc(r.width, stage.width)};height:${pc(r.height, stage.height)}" ${h(() => go("win:" + id))} aria-label="${esc(winTitle(id).textContent)}">` +
      `<b>${esc(winTitle(id).textContent)}</b><i style="width:80%"></i><i style="width:62%"></i><i style="width:45%"></i></button>`;
  };
  const wrow = id => row(winTitle(id).textContent, tog(winOn(id), () => { win(id).classList.toggle("off"); draw(); }, "Show " + winTitle(id).textContent),
    {lead: tile("#3a4a6b", "table-2"), sub: DEMO[id].sub, click: () => go("win:" + id), anchor: winTitle(id).textContent});
  const L = S.set;
  return `<div class="h-screen" style="aspect-ratio:${(stage.width / stage.height).toFixed(3)};width:min(100%, ${Math.round(300 * stage.width / stage.height)}px)">${on.map(rect).join("")}</div>` +
    `<div class="h-sbtns">${btn(i("move", 14) + "Arrange on Screen", arrange)}<span class="h-cap">${on.length} of ${ids.length} showing</span></div>` +
    (on.length ? group("On screen", on.map(wrow)) : "") + (off.length ? group("Hidden", off.map(wrow)) : "") +
    group("Layout", [
      row("Players per table", `<div class="h-step"><button type="button" aria-label="Fewer" ${h(() => { L.players = Math.max(5, L.players - 1); draw(); })}>−</button>` +
        `<span>${L.players}</span><button type="button" aria-label="More" ${h(() => { L.players = Math.min(50, L.players + 1); draw(); })}>+</button></div>`,
        {sub: "Scroll a table for the rest."}),
      set("join", "Join windows that touch", "Drop one table against another to make one window."),
      set("worldmap", "Hide with the world map"),
    ]);
}
function arrange() {
  document.getElementById("stage").scrollIntoView({behavior: reduced ? "auto" : "smooth", block: "center"});
  toast("In game the hub closes here, and you drag the windows. Try the ones up top.");
}

function pWin(id) {
  const w = win(id), name = winTitle(id).textContent;
  return `<div class="h-hero">${tile("#3a4a6b", "table-2", "h-big")}<div class="h-grow">` +
    `<input class="h-name" value="${esc(name)}" maxlength="24" aria-label="Window name" data-rename="${id}">` +
    `<div class="h-meta">Built-in window · ${esc(DEMO[id].sub)}</div></div></div>` +
    group(null, [row("Show on screen", tog(winOn(id), () => { w.classList.toggle("off"); draw(); }, "Show on screen"))]) +
    group("Window", DEMO[id].opts.map(k => row(OPTS[k][0], tog(!w.classList.contains(OPTS[k][2]), () => { w.classList.toggle(OPTS[k][2]); draw(); }, OPTS[k][0]),
      {sub: OPTS[k][1]})), "Click the name to rename it. An empty name puts its usual one back.");
}

// Appearance: a sample meter in the theme over a bit of the game, and the seven themes (they re-skin the page).
const KEYS = ["bg", "bar", "raise", "raise-hi", "btn", "btn-hi", "line", "line-hi", "text", "title", "dim", "faint",
  "accent", "accent-hi", "accent-line", "accent-soft", "good", "bad", "tip"];
function pAppearance() {
  const {THEMES, current} = window.axidpsThemes;
  const sample = [["Sentinel Vael", 92], ["Darkpaw", 81], ["Morrow Kestrel", 70], ["Ironwake", 58]];
  return `<div class="h-pv"><div class="h-pvwin"><div class="win-bar"><b>Meter</b><span class="h-pvst">● 1:42</span></div>` +
    sample.map(([n, f], k) => `<div class="h-pvr"><i style="width:${Math.round(f * .8)}%"></i><span class="h-pvn">${k + 1}</span><span class="h-grow">${n}</span><span>${(f * 0.21).toFixed(1)}k</span></div>`).join("") +
    `</div></div>` +
    `<h4 class="h-gh">Theme</h4><div class="h-themes" role="radiogroup" aria-label="Theme">` +
    THEMES.map(t => {
      const c = k => t.t[KEYS.indexOf(k)], on = t.id === current();
      return `<button type="button" class="h-th${on ? " on" : ""}" role="radio" aria-checked="${on}" tabindex="${on ? 0 : -1}" data-theme-id="${t.id}" ${h(() => pickTheme(t.id))}>` +
        `<span class="h-sw2" style="background:${c("bg")}"><i style="background:${c("accent")};width:90%"></i><i style="background:${c("good")};width:66%"></i>` +
        `<i style="background:${c("dim")};width:44%"></i></span>${esc(t.label)}</button>`;
    }).join("") + `</div><p class="h-foot">Themes change this whole page too. The hub keeps its own look in every theme, as in game.</p>`;
}
function pickTheme(id) { window.axidpsThemes.apply(id); }

function pProfiles() {
  return group("Profiles", S.profiles.map(pr => row(pr.name, pr.on ? `<span class="h-val">In use</span>`
    : btn("Use", () => { S.profiles.forEach(x => x.on = x === pr); draw(); toast(`Switched to ${pr.name}`); }), {sub: esc(pr.chars), anchor: pr.name})),
    "A profile keeps a whole set of windows and settings. Give one to a character and it switches when you log in on them.");
}

function pStore() {
  const shows = {All: () => true, Installed: p => p.have, Updates: hasUpdate};
  const list = PL.filter(shows[S.storeShow]);
  return `<div class="h-seg" role="radiogroup" aria-label="Show">` + Object.keys(shows).map(k =>
    `<button type="button" role="radio" aria-checked="${k === S.storeShow}" class="${k === S.storeShow ? "on" : ""}" ${h(() => { S.storeShow = k; draw(); })}>` +
    `${k}${k === "Updates" && PL.some(hasUpdate) ? ` <b>${PL.filter(hasUpdate).length}</b>` : ""}</button>`).join("") + `</div>` +
    `<div class="h-cards">` + (list.length ? list.map(p => `<div class="h-card" data-anchor="${esc(p.name)}">${tile(p.color, p.ic, "h-tile")}` +
      `<div class="h-grow"><b>${esc(p.name)}</b><div class="h-meta">${esc(p.by)} · ${p.ver} ${trust(p)}</div><p>${esc(p.desc)}</p></div>` +
      `<div class="h-cact">${!p.have ? btn("Install", () => install(p), "pri")
        : hasUpdate(p) ? btn("Update", () => update(p), "pri") : btn("Open", () => go("plugin:" + p.id))}</div></div>`).join("")
      : `<p class="h-none">No updates waiting.</p>`) + `</div>`;
}
function install(p) { p.have = p.ver; p.on = true; draw(); toast(`${p.name} installed. It has its own page in the sidebar now.`); }
function update(p) { p.have = p.ver; draw(); toast(`${p.name} updated to ${p.ver}`); }

function pPlugin(id) {
  const p = P(id);
  const seeRow = (s, deep) => `<div class="h-perm${deep ? " deep" : ""}">${i(deep ? "eye" : "circle-dot", 13)}${esc(s)}</div>`;
  return `<div class="h-phead">${tile(p.color, p.ic, "h-big")}<div class="h-grow"><h3>${esc(p.name)}</h3>` +
    `<div class="h-meta">${esc(p.by)} · ${p.have} ${trust(p)}</div><p>${esc(p.desc)}</p></div></div>` +
    (hasUpdate(p) ? `<div class="h-upd">${i("arrow-down-circle", 16)}<span class="h-grow">Version ${p.ver} is ready.</span>${btn("Update", () => update(p), "pri")}</div>` : "") +
    group(null, [row("Turned on", tog(p.on, () => { p.on = !p.on; draw(); }, "Turned on"), {sub: p.on ? "Its windows and settings are live." : "Off: it doesn't run at all."})]) +
    group("Settings", p.set.map(s => row(s[0], tog(s[1], () => { s[1] = !s[1]; draw(); }, s[0])))) +
    (p.keys.length ? group("Hotkeys", p.keys.map(k => row(k[0], keycap(k[1], S.rec === k, () => record(k))))) : "") +
    `<h4 class="h-gh">What it can see</h4><div class="h-group h-sees">${p.sees.map(s => seeRow(s)).join("")}${(p.deep || []).map(s => seeRow(s, true)).join("")}</div>` +
    `<p class="h-foot">${p.deep ? "The highlighted ones needed your OK when you installed it." : "Nothing here needs your OK."} It can't reach anything else.</p>` +
    `<div class="h-acts">${btn(i("trash-2", 14) + "Remove", () => { p.have = null; p.on = false; go("store"); toast(`${p.name} removed`); }, "danger")}</div>`;
}

// Hotkeys: click one, then press the keys (Esc to cancel).
function record(k) { S.rec = S.rec === k ? null : k; draw(); if (S.rec) $(".h-kc.rec").focus(); }
root.addEventListener("keydown", e => {
  if (!S.rec || !e.target.closest(".h-kc")) return;
  e.preventDefault();
  if (e.key === "Escape") { S.rec = null; draw(); return; }
  if (["Shift", "Control", "Alt", "Meta"].includes(e.key)) return;
  const key = e.key.length === 1 ? e.key.toUpperCase() : e.key;
  S.rec[1] = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", key].filter(Boolean).join("+");
  S.rec = null; draw();
});
function pHotkeys() {
  const mine = PL.filter(p => p.have && p.keys.length);
  return group("AxiDPS", S.keys.map(k => row(k[0], keycap(k[1], S.rec === k, () => record(k))))) +
    mine.map(p => group(p.name, p.keys.map(k => row(k[0], keycap(k[1], S.rec === k, () => record(k)), {lead: tile(p.color, p.ic)})))).join("") +
    `<p class="h-foot">Click a shortcut, then press the keys you want.</p>`;
}

function pCombat() {
  return group("What counts", [set("gadgets", "Count gadgets and siege", "Damage to walls, gates and siege."),
    set("relay", "Squad mates' numbers", "Shared by the squad when they run axidps too.")]) +
    group("Logs", [set("record", "Record fight logs", "Saved as .zevtc, the format log tools read.")]) +
    group(null, [row("Clear this fight", btn("Clear", () => toast("This fight cleared"))),
      row("Clear session", btn("Clear", () => toast("Session cleared")), {sub: "Every fight since the game started."})]);
}
function pNotifications() {
  return group(null, [set("notices", "Plugin notices", "Short messages from your plugins at the top of the screen."),
    set("sounds", "Sounds"), set("onKill", "Tell me when the fight is saved")]);
}

// Software Update: a new version downloads, passes its checks and waits for the game to close.
const wait = ms => new Promise(r => setTimeout(r, reduced ? 0 : ms));
function pUpdate() {
  const v = S.ver.join("."), next = [S.ver[0], S.ver[1], S.ver[2] + 1].join("."), u = S.updating;
  const checks = u?.checks || [];
  return `<div class="h-uphero">${tile("#5b6b84", "refresh-cw", "h-tile")}<div class="h-grow"><b>AxiDPS ${v}</b>` +
    `<div class="h-meta" role="status" aria-live="polite">${esc(u ? u.line : "Up to date")}</div>` +
    `<div class="h-track"><i style="width:${u?.pct || 0}%"></i></div>` +
    (checks.length ? `<ul class="h-checks">${checks.map(c => `<li class="${c.ok ? "ok" : ""}">${esc(c.t)}</li>`).join("")}</ul>` : "") + `</div>` +
    `<div class="h-cact">${u?.ready ? btn("Close the game", closeGame, "pri") : btn(`Release ${next}`, release, u ? "busy" : "")}</div></div>` +
    group(null, [set("autoUpd", "Install updates automatically", "New versions install when you close the game."),
      set("testBuilds", "Test builds", "Try new versions before everyone else.")]) +
    `<p class="h-foot">Press Release to play an update through: in game a new version turns up on its own.</p>`;
}
async function release() {
  if (S.updating) return;
  const next = [S.ver[0], S.ver[1], S.ver[2] + 1].join(".");
  if (!S.set.autoUpd) { toast(`Version ${next} is ready. Switch on automatic updates to install it.`); return; }
  const u = S.updating = {line: `Downloading ${next}…`, pct: 0, checks: []};
  const redraw = () => { if (S.page === "update") draw(); };
  for (let k = 1; k <= 4; k++) { u.pct = k * 25; redraw(); await wait(320); }
  for (const t of ["Matches the release checksums", "Signature is valid"]) {
    const c = {t, ok: false}; u.checks.push(c); redraw(); await wait(420); c.ok = true; redraw();
  }
  u.checks.push({t: "Waiting for the game to close"});
  u.line = `Version ${next} is ready: restart the game to install it`; u.ready = true; redraw();
  draw();
}
async function closeGame() {
  const u = S.updating;
  u.line = "Installing…"; u.ready = false; u.checks[u.checks.length - 1] = {t: "Game closed", ok: true}; draw();
  await wait(900);
  S.ver[2]++; S.updating = null; draw(); toast(`Up to date on ${S.ver.join(".")}`);
}

// ---------------- frame ----------------
root.innerHTML = `<aside class="h-side"><div class="h-brand"><span class="h-logo"><svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true">` +
  `<path d="M5.5 20.5 L5.5 13.5M12 20.5 L12 8.5M18.5 20.5 L18.5 3.5"/></svg></span><b>AxiDPS</b><small data-ver></small></div>` +
  `<label class="h-search">${i("search", 14)}<input type="search" placeholder="Search settings" aria-label="Search settings" autocomplete="off" spellcheck="false"></label>` +
  `<nav class="h-nav" aria-label="Hub pages"></nav></aside>` +
  `<div class="h-col"><div class="h-bar">` +
  `<button type="button" class="h-nb" data-step="-1" aria-label="Back">${i("chevron-left")}</button>` +
  `<button type="button" class="h-nb" data-step="1" aria-label="Forward">${i("chevron-right")}</button>` +
  `<b class="h-title" aria-live="polite"></b><span class="h-grow"></span>` +
  `<button type="button" class="h-tb" data-arrange>${i("move", 14)}Arrange</button>` +
  `<span class="h-kbd">Alt+Shift+M</span><span class="h-nb h-x" aria-hidden="true">${i("x")}</span></div>` +
  `<div class="h-content"><div class="h-page"></div></div></div>` +
  `<div class="h-toast" role="status" aria-live="polite">${i("check-circle-2", 15)}<span></span></div>`;

const input = $(".h-search input");
input.addEventListener("input", () => { S.q = input.value.trim(); draw(); });
input.addEventListener("keydown", e => {
  if (e.key === "Enter") { const first = $(".h-res"); if (first) first.click(); }
  if (e.key === "Escape") { input.value = ""; S.q = ""; draw(); }
});
$$("[data-step]").forEach(b => b.addEventListener("click", () => step(Number(b.dataset.step))));
$("[data-arrange]").addEventListener("click", arrange);
root.addEventListener("click", e => {
  const el = e.target.closest("[data-h]");
  if (el) H[el.dataset.h]?.();
});
// Rename a window as you type; an empty name puts its usual one back.
root.addEventListener("input", e => {
  const id = e.target.dataset?.rename;
  if (!id) return;
  winTitle(id).textContent = e.target.value.trim() || winTitle(id).dataset.name;
  $(".h-title").textContent = winTitle(id).textContent;
});
// Arrow keys move between the theme cards, as a radio group does.
root.addEventListener("keydown", e => {
  const th = e.target.closest?.(".h-th");
  if (!th) return;
  const d = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
  if (!d) return;
  e.preventDefault();
  const {THEMES, current} = window.axidpsThemes, n = THEMES[(THEMES.findIndex(t => t.id === current()) + d + THEMES.length) % THEMES.length];
  pickTheme(n.id); $(`[data-theme-id="${n.id}"]`)?.focus();
});
document.addEventListener("axidps-theme", () => { if (S.page === "appearance") draw(); });

const PAGES = {windows: pWindows, appearance: pAppearance, profiles: pProfiles, store: pStore, hotkeys: pHotkeys, combat: pCombat,
  notifications: pNotifications, update: pUpdate};
function draw(moved) {
  H = [];
  const focusAt = root.contains(document.activeElement) ? $$("[data-h]").indexOf(document.activeElement) : -1;
  $(".h-nav").innerHTML = side();
  $(".h-title").textContent = S.q ? "Search" : titleOf(S.page);
  $("[data-ver]").textContent = S.ver.join(".");
  $(".h-kbd").textContent = S.keys[0][1];
  $('[data-step="-1"]').disabled = !S.back.length;
  $('[data-step="1"]').disabled = !S.fwd.length;
  const p = S.page;
  $(".h-page").innerHTML = p.startsWith("win:") ? pWin(p.slice(4)) : p.startsWith("plugin:") ? pPlugin(p.slice(7)) : PAGES[p]();
  if (moved) $(".h-content").scrollTop = 0;
  if (S.flash) {
    const r = $$(".h-page [data-anchor]").find(el => el.dataset.anchor === S.flash);
    if (r) { r.classList.add("h-flash"); r.scrollIntoView({block: "nearest"}); }
    S.flash = null;
  }
  // Keep the keyboard where it was across a redraw: on the same control if it's still there.
  if (focusAt >= 0 && !root.contains(document.activeElement)) $$("[data-h]")[focusAt]?.focus();
}
draw();
// The miniature screen follows the demo windows when they're dragged or the page resizes.
new ResizeObserver(() => { if (S.page === "windows") draw(); }).observe(document.getElementById("stage"));
document.getElementById("stage").addEventListener("pointerup", () => { if (S.page === "windows") setTimeout(draw, 0); });
