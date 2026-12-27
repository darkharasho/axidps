// The overlay page's side of plugins: which plugin windows exist, their sandboxed frames, and the
// postMessage protocol with them ({axidps: 1, type, ...}; sdk/axidps.js is the frame side).
// Pure functions first (tested with node), then `pluginHost`, which ui.js wires in with init().
// Security: frames are <iframe sandbox="allow-scripts"> (opaque origin, never allow-same-origin);
// a message's sender is only ever its event.source, never ids in its body; nothing secret or
// page-global is posted to a frame.
(function () {
  "use strict";

  const API = 1;
  const MAX_OPEN = 16;
  const MAX_TEXT = 80;
  const MAX_SETTINGS = 16384;
  const PING_MS = 2000, STALL_MS = 5000;
  // How late a plugin no review has cleared gets the fight feed, and the trust levels that get it
  // live (see host.liveFight).
  const FIGHT_LAG_MS = 3000;
  const DEFAULT_SIZE = [240, 120];
  // Fight, Timeline and Healing were bundled plugins for a while; they are built in again.
  const MIGRATE = {"axidps.fight/fight": "fight", "axidps.timeline/timeline": "timeline",
    "axidps.healing/healing": "healing"};
  const ICONS = ["chart", "users", "shield", "swords", "activity", "x", "grid", "layers", "sliders", "plug",
    "download", "columns", "plus"];
  const PERMISSION_TEXT = {fight: "Reads your fight data, 3 seconds late", "fight-live": "Reads your fight data as it happens", world: "Draws over the game world",
    position: "Reads your position and camera", squad: "Reads your squad and party",
    game: "Knows your map, game mode, character name and instance",
    wvw: "Knows who owns each WvW objective on your map and when it flipped, your team's tactics and your supply",
    gw2api: "Uses your GW2 API key, through a limited key that lasts an hour",
    combat: "Reads combat events involving your squad (hits, heals, boons, casts) and siege your side places",
    logs: "Reads the fight logs axidps saves",
    files: "Downloads and keeps files on your PC (up to 1 GB)",
    build: "Sees your gear and build",
    enemies: "Reads players around you, enemies included, and other teams' WvW upgrades",
    textures: "Changes how the game's icons look (commander tags, markers, targets)",
    outline: "Outlines your character", cursors: "Changes your mouse cursor"};
  // What permissions give together, beyond each alone: a line of its own on the card.
  const COMBO_TEXT = [{all: ["squad", "position"], text: "Sees where your squad mates are"}];
  // 1500 -> "1.5 KB", 12300000 -> "12.3 MB".
  const fileSize = n => {
    const u = ["B", "KB", "MB", "GB"];
    let i = 0, v = n;
    while (v >= 1000 && i < u.length - 1) { v /= 1000; i++; }
    return `${i ? v.toFixed(1) : v} ${u[i]}`;
  };
  const combosOf = perms => COMBO_TEXT.filter(c => c.all.every(k => perms.includes(k)));
  const MAX_TEXTURE_RULES = 64;
  // World markers (axidps.world): at most this many per plugin, in these shapes.
  const MAX_WORLD_MARKERS = 64;
  const WORLD_SHAPES = ["circle", "ring", "square", "diamond"];
  const HEX6 = /^#[0-9a-fA-F]{6}$/;
  // A plugin's marker, checked and clamped, or null: {at, offset, shape, color, size, label,
  // labelColor, maxDistance, fadeNear}. `at` is "self", "commander", {account} or [x, y, z]
  // (metres, MumbleLink's axes).
  function worldMarker(m) {
    if (!m || typeof m !== "object" || Array.isArray(m)) return null;
    const fin = v => typeof v === "number" && Number.isFinite(v);
    const num = (v, lo, hi, d) => fin(v) ? Math.min(hi, Math.max(lo, v)) : d;
    const v3 = a => Array.isArray(a) && a.length === 3 && a.every(fin) ? a.slice() : null;
    let at;
    if (m.at === "self" || m.at === "commander") at = m.at;
    else if (v3(m.at)) at = v3(m.at).map(v => num(v, -1e7, 1e7, 0));
    else if (m.at && typeof m.at === "object" && typeof m.at.account === "string" && m.at.account)
      at = {account: m.at.account.slice(0, 64)};
    else return null;
    // Above a player's head unless told otherwise; a point is the point itself.
    const off = v3(m.offset) || (Array.isArray(at) ? [0, 0, 0] : [0, 2.4, 0]);
    return {
      at,
      offset: off.map(v => num(v, -50, 50, 0)),
      shape: WORLD_SHAPES.includes(m.shape) ? m.shape : "circle",
      color: typeof m.color === "string" && HEX6.test(m.color) ? m.color.toLowerCase() : "#ffffff",
      size: Math.round(num(m.size, 6, 64, 20)),
      label: typeof m.label === "string" ? m.label.slice(0, 24) : "",
      labelColor: typeof m.labelColor === "string" && HEX6.test(m.labelColor) ? m.labelColor.toLowerCase() : "#ffffff",
      maxDistance: num(m.maxDistance, 0, 10000, 0),
      fadeNear: num(m.fadeNear, 0, 100, 0),
    };
  }
  // What a sprite looks like: markers that look the same share one.
  const worldLook = m => ({shape: m.shape, color: m.color, size: m.size, label: m.label, labelColor: m.labelColor});
  // Every world plugin's markers, resolved: `looks` to draw into the sprite sheet, and `marks`,
  // each with its look's index and an anchor the host knows ("avatar", or "point" with `pos`).
  // `ctx`: {squadOk(id): may that plugin name squad mates, squad: [{account, pos}] (core's,
  // metres), commander: account or null}. A squad mate who isn't near (no position) has no marker.
  function worldPlan(byPlugin, ctx) {
    const looks = [], keys = new Map(), marks = [];
    const posOf = account => {
      const r = (ctx.squad || []).find(x => x && x.account === account);
      return r && Array.isArray(r.pos) ? r.pos : null;
    };
    for (const id of Object.keys(byPlugin).sort()) {
      for (const m of byPlugin[id]) {
        let anchor, pos = null;
        if (m.at === "self") anchor = "avatar";
        else if (Array.isArray(m.at)) { anchor = "point"; pos = m.at; }
        else {
          if (!ctx.squadOk(id)) continue;
          const account = m.at === "commander" ? ctx.commander : m.at.account;
          pos = account ? posOf(account) : null;
          if (!pos) continue;
          anchor = "point";
        }
        const look = worldLook(m), key = JSON.stringify(look);
        if (!keys.has(key)) { keys.set(key, looks.length); looks.push(look); }
        marks.push({anchor, pos, offset: m.offset, look: keys.get(key), max_dist: m.maxDistance, fade_near: m.fadeNear});
      }
    }
    return {looks, marks};
  }
  const MAX_OUTLINE = 4096;
  const PLUGIN_ID = /^[a-z0-9.-]{3,48}$/, WINDOW_ID = /^[a-z0-9-]+$/;
  const own = (o, k) => !!o && typeof o === "object" && Object.prototype.hasOwnProperty.call(o, k);

  // The windows of `list` (the host's plugin list) to show: valid plugins only, those `enabled`
  // says yes to. Aliases (the DLL's 16-byte window names) are p1, p2, ... over every valid window
  // in list order, whether shown or not, so enabling one plugin doesn't rename another's windows;
  // the bundled Fight, Timeline and Healing keep fight, timeline and healing.
  function validManifestWindows(list, enabled = () => true) {
    const out = [], seen = new Set();
    let n = 0;
    for (const p of Array.isArray(list) ? list : []) {
      if (!p || typeof p !== "object" || p.error || typeof p.id !== "string" || !PLUGIN_ID.test(p.id)
        || !Array.isArray(p.windows)) continue;
      const on = !!enabled(p);
      for (const win of p.windows.slice(0, 4)) {
        if (!win || typeof win.id !== "string" || !WINDOW_ID.test(win.id) || typeof win.entry !== "string") continue;
        const fullId = p.id + "/" + win.id;
        if (seen.has(fullId)) continue;
        seen.add(fullId);
        const alias = "p" + ++n;
        if (on) out.push({plugin: p, win, fullId, alias});
      }
    }
    return out;
  }

  // The hub's form for one plugin window: the window's declared settings, checked again (the
  // browser demo serves the list too, so it's untrusted). A bad entry is dropped, not fatal.
  const MAX_WIN_SETTINGS = 16, MAX_LABEL = 60, MAX_OPTION = 40, MAX_OPTIONS = 12;
  const finite = x => typeof x === "number" && Number.isFinite(x);
  function settingsModel(win) {
    const list = win && Array.isArray(win.settings) ? win.settings : [];
    const out = [], keys = new Set();
    for (const s of list) {
      if (out.length >= MAX_WIN_SETTINGS) break;
      if (!s || typeof s !== "object" || typeof s.key !== "string" || !WINDOW_ID.test(s.key) || keys.has(s.key)
        || typeof s.label !== "string" || !s.label || s.label.length > MAX_LABEL) continue;
      const f = {key: s.key, type: s.type, label: s.label};
      if (s.type === "toggle") {
        if (s.default !== undefined && typeof s.default !== "boolean") continue;
        f.default = s.default === true;
      } else if (s.type === "choice") {
        const o = s.options;
        if (!Array.isArray(o) || o.length < 1 || o.length > MAX_OPTIONS
          || !o.every(x => typeof x === "string" && x && x.length <= MAX_OPTION)) continue;
        if (s.default !== undefined && !o.includes(s.default)) continue;
        f.options = o.slice();
        f.default = s.default === undefined ? o[0] : s.default;
      } else if (s.type === "number") {
        if (!finite(s.min) || !finite(s.max) || s.min > s.max) continue;
        if (s.step !== undefined && !(finite(s.step) && s.step > 0)) continue;
        if (s.default !== undefined && !(finite(s.default) && s.default >= s.min && s.default <= s.max)) continue;
        Object.assign(f, {min: s.min, max: s.max, step: s.step === undefined ? 1 : s.step,
          default: s.default === undefined ? s.min : s.default});
      } else continue;
      keys.add(s.key);
      out.push(f);
    }
    return out;
  }

  // `value` made to fit `field`: numbers snap to the step grid from min and stay in range;
  // anything of the wrong type is refused.
  function fitSetting(field, value) {
    if (field.type === "toggle") return typeof value === "boolean" ? {ok: true, value} : {ok: false};
    if (field.type === "choice") return field.options.includes(value) ? {ok: true, value} : {ok: false};
    if (field.type !== "number" || !finite(value)) return {ok: false};
    const {min, max, step} = field;
    const v = Math.min(Math.max(value, min), max);
    let k = Math.round((v - min) / step);
    if (min + k * step > max + 1e-9) k -= 1;
    return {ok: true, value: Number((min + k * step).toFixed(10))};
  }

  // What the form shows: a stored value that fits its setting, otherwise the default. Keys the
  // manifest no longer declares stay in the store but aren't shown.
  function settingValues(model, cfg) {
    const out = {};
    for (const f of model) {
      const v = own(cfg, f.key) ? cfg[f.key] : undefined;
      const fits = f.type === "toggle" ? typeof v === "boolean"
        : f.type === "choice" ? f.options.includes(v)
        : finite(v) && v >= f.min && v <= f.max;
      out[f.key] = fits ? v : f.default;
    }
    return out;
  }

  // The host's own options for a plugin window (never seen by the frame).
  function windowOpts(saved, fullId) {
    const o = own(saved && saved.pwin, fullId) ? saved.pwin[fullId] : null;
    return {bar: o && typeof o.bar === "boolean" ? o.bar : true,
      clear: o && typeof o.clear === "boolean" ? o.clear : false};
  }

  // The hub's settings panel for plugin `p`: one section per valid window.
  function panelModel(p, saved) {
    const cfg = saved && saved.cfg;
    return validManifestWindows([p]).map(({win, fullId}) => {
      const model = settingsModel(win);
      const vals = settingValues(model, own(cfg, fullId) ? cfg[fullId] : null);
      return {fullId, title: String(win.title || win.id).slice(0, MAX_TEXT), opts: windowOpts(saved, fullId),
        fields: model.map(f => Object.assign({}, f, {value: vals[f.key]}))};
    });
  }

  // What the player grants a plugin by enabling it: its permissions and one "net:<host>" per
  // network entry.
  // Plugin windows being placed beside another right now (at()), against loops.
  const placing = new Set();

  function grantsOf(p) {
    const perms = Array.isArray(p && p.permissions) ? p.permissions : [];
    const net = Array.isArray(p && p.network) ? p.network : [];
    const chans = Array.isArray(p && p.channels) ? p.channels : [];
    return perms.filter(x => typeof x === "string").concat(net.filter(x => typeof x === "string").map(h => "net:" + h))
      .concat(chans.filter(x => typeof x === "string").map(c => "chan:" + c))
      .concat(apiScopesOf(p).map(g => "gw2:" + g));
  }

  // Bundled plugins are on unless switched off, except those in OFF_BY_DEFAULT, which are on only
  // once switched on. A player's plugin is on only once enabled, and only while the manifest asks
  // for nothing beyond what was granted then.
  const OFF_BY_DEFAULT = ["axidps.outline"];
  function isEnabled(p, savedPlugins) {
    if (!p || typeof p !== "object" || p.error) return false;
    const s = own(savedPlugins, p.id) ? savedPlugins[p.id] : null;
    if (p.bundled === true) return OFF_BY_DEFAULT.includes(p.id) ? !!(s && s.enabled === true) : !(s && s.enabled === false);
    if (!s || s.enabled !== true || !Array.isArray(s.granted)) return false;
    return grantsOf(p).every(g => s.granted.includes(g));
  }

  // A plugin's channels (manifest `channels`): the valid names, at most 8.
  const CHANNEL = /^[a-z0-9.-]{3,48}$/;
  function channelsOf(p) {
    return (Array.isArray(p && p.channels) ? p.channels : []).filter(c => typeof c === "string" && CHANNEL.test(c)).slice(0, 8);
  }

  // The GW2 API permissions a `gw2api` plugin's tokens are limited to (manifest `gw2api`).
  const GW2_SCOPES = ["account", "builds", "characters", "guilds", "inventories", "progression", "pvp",
    "tradingpost", "unlocks", "wallet", "wvw"];
  function apiScopesOf(p) {
    return (Array.isArray(p && p.gw2api) ? p.gw2api : []).filter(g => GW2_SCOPES.includes(g));
  }

  // The permissions a card names a line for: `fight` goes unsaid beside `fight-live`, which covers it.
  const shownPerms = perms => perms.filter(k => own(PERMISSION_TEXT, k) && !(k === "fight" && perms.includes("fight-live")));
  // What a plugin asks for, in the player's words.
  function permissionLines(p) {
    const perms = Array.isArray(p && p.permissions) ? p.permissions : [];
    const net = Array.isArray(p && p.network) ? p.network : [];
    return shownPerms(perms).map(x => PERMISSION_TEXT[x])
      .concat(combosOf(perms).map(c => c.text))
      .concat(net.filter(x => typeof x === "string").map(h => "Talks to " + h))
      .concat(channelsOf(p).length ? ["Shares messages with other plugins on " + andList(channelsOf(p))] : [])
      .concat(perms.includes("gw2api") && apiScopesOf(p).length ? ["GW2 API: " + apiScopesOf(p).join(", ")] : []);
  }

  // A player plugin's badge, from the host's trust level: Verified, Permissions approved (a
  // standing approval covers it), Unverified (also when the host gives none), DEV (a developer
  // pass) or Revoked; bundled plugins have none.
  const TRUST_LABEL = {verified: "Verified", approved: "Permissions approved", unverified: "Unverified",
    dev: "DEV", revoked: "Revoked"};
  // A No code pack (no windows, no permissions: the store's `noCode`) says what it brings instead,
  // unless it was revoked or sideloaded.
  function trustLabel(p) {
    if (!p || p.bundled === true || p.trust === "bundled") return null;
    if (p.noCode === true && p.trust !== "revoked" && p.trust !== "dev") return noCodeLabel(p);
    return own(TRUST_LABEL, p.trust) ? TRUST_LABEL[p.trust] : "Unverified";
  }
  // What a No code pack brings, from its store contents (else its manifest's lists).
  function noCodeLabel(p) {
    const c = p.contents && typeof p.contents === "object" ? p.contents : {};
    const themes = (Array.isArray(c.themes) && c.themes.length > 0) || (Array.isArray(p.themes) && p.themes.length > 0);
    const cursors = (Number(c.cursors) > 0) || (Array.isArray(p.cursors) && p.cursors.length > 0);
    return themes && cursors ? "No code: themes and cursors" : cursors ? "No code: cursors only" : "No code: themes only";
  }
  // Loaded with a developer pass (sideloaded, developer mode only): marked loudly everywhere it shows.
  const sideloaded = p => !!p && p.bundled !== true && p.trust === "dev";

  // A pack: a player plugin (from the store, or sideloaded) that only brings cursors and themes, with
  // no windows, permissions, hotkeys, channels or servers (the store's No code). It has no page and
  // no switch of its own: it lives where what it brings is picked. p: a plugin list entry; card: its
  // store listing, if any. "cursors" when it brings cursors, else "themes"; null if it isn't a pack
  // (or failed to load, so its page can say why). The host lists no themes for a pack that is off,
  // so a pack with nothing listed is one of those.
  const none = v => v === undefined || (Array.isArray(v) && v.length === 0);
  function packOf(p, card) {
    if (!p || typeof p !== "object" || p.bundled === true || p.error || typeof p.id !== "string") return null;
    if (!["windows", "permissions", "hotkeys", "channels", "network", "gw2api"].every(k => none(p[k]))) return null;
    if (Array.isArray(p.cursors) && p.cursors.length) return "cursors";
    const c = card && typeof card === "object" && card.contents && typeof card.contents === "object" ? card.contents : null;
    if (c && Number(c.cursors) > 0 && !(Array.isArray(p.themes) && p.themes.length)) return "cursors";
    return "themes";
  }
  // The installed packs of `list` ({id: kind}); store: the host's axidps.store payload (or null).
  function packKinds(list, store) {
    const cards = store && Array.isArray(store.plugins) ? store.plugins : [];
    const out = {};
    for (const p of Array.isArray(list) ? list : []) {
      const k = packOf(p, cards.find(c => c && p && c.id === p.id));
      if (k) out[p.id] = k;
    }
    return out;
  }
  // The packs to switch on: a pack that is off has nothing to turn off (picking a set or a theme is
  // the choice), so every one is on. It asks for nothing, so it needs no OK.
  function packsToTurnOn(list, savedPlugins, store) {
    const packs = packKinds(list, store);
    return (Array.isArray(list) ? list : []).filter(p => p && own(packs, p.id) && !isEnabled(p, savedPlugins)).map(p => p.id);
  }
  // What can be done to each installed cursor pack from the Cursors page ({id: ["update", "remove"]}):
  // Update while the store has a newer version, Remove when the store installed it (as the
  // Marketplace's Installed list offers them); nothing while the store is busy with it.
  function packActions(list, store) {
    const packs = packKinds(list, store), out = {};
    const rows = storeModel(store, "", list).listed;
    for (const p of Array.isArray(list) ? list : []) {
      if (!p || !own(packs, p.id) || !(Array.isArray(p.cursors) && p.cursors.length)) continue;
      const r = rows.find(x => x.id === p.id);
      if (!r || r.busy) continue;
      const acts = r.action === "update" ? ["update", "remove"] : r.action === "installed" || r.action === "revoked" ? ["remove"] : [];
      if (acts.length) out[p.id] = acts;
    }
    return out;
  }
  // The Cursors page's state with each pack set's `actions` (packActions) added.
  function cursorsWithActions(state, acts) {
    if (!state || typeof state !== "object" || !Array.isArray(state.sets)) return state;
    const a = acts || {};
    return Object.assign({}, state, {sets: state.sets.map(s => s && s.kind === "pack" && own(a, s.id)
      ? Object.assign({}, s, {actions: a[s.id].slice()}) : s)});
  }

  // The plugin hotkeys of the plugins `on` accepts (in list order, at most 8 each), with the key
  // each is on: the player's choice (saved.hotkeys[pluginId + "/" + hotkeyId]: a key name like
  // "Ctrl+Shift+K", or "" for none), else the plugin's default when no other hotkey has that key.
  // A key is on one hotkey at most: the first in the list. rows: {fullId, plugin, pluginName, id,
  // name, def, key ("" for none), own}; byKey: key name -> row.
  // axidps's own keys come first (own: true, fullId "axidps:<id>", plugin ""), so they keep their
  // keys over any plugin's default; the DLL watches for them itself (the host's `ownKeys`).
  const OWN_HOTKEYS = [{id: "hub", name: "Open or close the hub", def: "Shift+Alt+M"},
    {id: "hide", name: "Hide or show the overlay", def: "Shift+Alt+H"},
    {id: "edit", name: "Arrange windows", def: "Shift+Alt+L"}];
  const HUB_HOTKEY = "axidps:hub";
  const MAX_PLUGIN_HOTKEYS = 8;
  // How long the hub waits for a key to bind.
  const BIND_MS = 15000;
  const NO_HOTKEYS = JSON.stringify({hotkeys: {keys: [], pass: [], capture: false}});
  // What the host and DLL go by until told otherwise: Alt+Shift+M, H and L.
  const OWN_DEFAULT = JSON.stringify({ownKeys: Object.fromEntries(OWN_HOTKEYS.map(h => [h.id, h.def]))});
  function hotkeyBindings(list, saved, on) {
    const s = saved && saved.hotkeys && typeof saved.hotkeys === "object" ? saved.hotkeys : {};
    const str = v => typeof v === "string" ? v.slice(0, MAX_TEXT) : "";
    const rows = OWN_HOTKEYS.map(h => {
      const fullId = "axidps:" + h.id;
      return {fullId, plugin: "", pluginName: "AxiDPS", id: h.id, name: h.name, def: h.def,
        key: own(s, fullId) && typeof s[fullId] === "string" ? s[fullId] : null, own: true, pass: false};
    });
    for (const p of Array.isArray(list) ? list : []) {
      if (!p || typeof p.id !== "string" || !PLUGIN_ID.test(p.id) || !Array.isArray(p.hotkeys) || (on && !on(p))) continue;
      for (const h of p.hotkeys.slice(0, MAX_PLUGIN_HOTKEYS)) {
        if (!h || typeof h.id !== "string" || !WINDOW_ID.test(h.id) || typeof h.name !== "string") continue;
        const fullId = p.id + "/" + h.id;
        if (rows.some(r => r.fullId === fullId)) continue;
        rows.push({fullId, plugin: p.id, pluginName: str(p.name) || p.id, id: h.id, name: str(h.name),
          def: typeof h.default === "string" ? h.default : "", key: own(s, fullId) && typeof s[fullId] === "string" ? s[fullId] : null,
          own: false, pass: h.passThrough === true});
      }
    }
    const taken = new Set(rows.filter(r => r.key).map(r => r.key));
    for (const r of rows) {
      if (r.key !== null) continue;
      r.key = r.def && !taken.has(r.def) ? r.def : "";
      if (r.key) taken.add(r.key);
    }
    const byKey = {};
    for (const r of rows) {
      if (!r.key) continue;
      if (own(byKey, r.key)) r.key = "";
      else byKey[r.key] = r;
    }
    // A key reaches the game too only if every hotkey bound to it is pass-through (a key has one
    // hotkey today, so that is its own flag).
    for (const k of Object.keys(byKey)) {
      const pass = rows.every(r => r.key !== k || r.pass);
      if (pass !== byKey[k].pass) byKey[k] = Object.assign({}, byKey[k], {pass});
    }
    return {rows, byKey};
  }

  // A plugin's hub card: what it is, what it asks for, and what the player can do with it.
  // action: "enable" | "disable" | null (an invalid plugin, one that needs verification or a
  // revoked one); reason: why it can't be enabled ("" if it can; "Revoked: <why>" when pulled);
  // label: trustLabel; reload: developer mode's Reload, for an enabled player plugin.
  function cardModel(p, saved) {
    const s = saved && typeof saved === "object" ? saved : {};
    const str = v => typeof v === "string" ? v.slice(0, MAX_TEXT) : "";
    const err = p && p.error ? String(p.error) : "";
    const on = isEnabled(p, s.plugins);
    const bundled = !!p && p.bundled === true;
    return {
      title: str(p && p.name) || str(p && p.id),
      author: str(p && p.author),
      version: str(p && p.version),
      lines: permissionLines(p),
      action: err ? null : on ? "disable" : "enable",
      reason: err === "needs verification" ? "Needs verification" : err,
      label: trustLabel(p),
      reload: !err && on && !bundled && s.dev === true,
    };
  }

  // Whether plugin p's windows are framed: enabled, or (browser demo only) the plugin being
  // previewed.
  const framed = (p, saved, hosted) => isEnabled(p, saved && saved.plugins) || (!hosted && !!p && p.preview === true && !p.error);

  // A window drawn as a page in the hub's Options tab instead of as an overlay window.
  const isHub = win => !!win && win.in === "hub";

  // The Options tab's plugin pages: one per hub window of every listed plugin whose manifest
  // parsed (on or off, or failed to load), in list order. on: whether it's framed (isEnabled, or
  // previewed in the browser demo when opts.hosted is false); action, reason and lines as on the
  // plugin's card.
  function hubPages(list, saved, opts) {
    const hosted = !opts || opts.hosted !== false;
    const s = saved && typeof saved === "object" ? saved : {};
    const str = v => typeof v === "string" ? v.slice(0, MAX_TEXT) : "";
    const out = [], seen = new Set();
    for (const p of Array.isArray(list) ? list : []) {
      if (!p || typeof p !== "object" || typeof p.id !== "string" || !PLUGIN_ID.test(p.id) || !Array.isArray(p.windows)) continue;
      let card = null;
      for (const win of p.windows.slice(0, 4)) {
        if (!isHub(win) || typeof win.id !== "string" || !WINDOW_ID.test(win.id) || typeof win.entry !== "string") continue;
        const fullId = p.id + "/" + win.id;
        if (seen.has(fullId)) continue;
        seen.add(fullId);
        card = card || cardModel(p, s);
        const on = framed(p, s, hosted);
        out.push({fullId, id: p.id, title: str(win.title) || win.id, description: str(win.description),
          icon: ICONS.includes(win.icon) ? win.icon : "plug", on, popout: on && win.popout === true,
          action: card.action && (on ? "disable" : "enable"), reason: card.reason, lines: card.lines});
      }
    }
    return out;
  }

  const OFFLINE = "Can't reach the Marketplace. Installed plugins still work.";
  const STORE_TEXT = {
    loading: "Loading the Marketplace…",
    offline: "Can't reach the Marketplace right now. This is the list from last time.",
    error: "The plugin store sent a list that didn't check out. This is the last good one.",
  };
  // Permissions that need verification (`fight`, `squad` and `game` are basic): marked in the Store.
  const DEEPER = ["fight-live", "world", "position", "enemies", "textures", "combat", "logs", "build", "files"];
  const STORE_FILTERS = ["all", "installed", "updates"];
  const EMPTY_FILTER = {installed: "Nothing installed from the store yet.", updates: "Everything is up to date."};
  // The same, while a search is on: the filter isn't empty, the search just has no hits in it.
  const EMPTY_SEARCH = {installed: "No installed plugins match.", updates: "No updates match."};

  // "a", "a and b", "a, b and c".
  function andList(xs) {
    return xs.length < 2 ? xs.join("") : xs.slice(0, -1).join(", ") + " and " + xs[xs.length - 1];
  }

  // What a Store plugin uses, as plain sentences: one per permission (deep: true for the ones that
  // need verification), then the network hosts it talks to.
  function usesOf(x) {
    const perms = Array.isArray(x && x.permissions) ? x.permissions : [];
    const net = Array.isArray(x && x.network) ? x.network.filter(h => typeof h === "string") : [];
    // perm: what the line is about (a permission, or combo, net, gw2api, channels), for its icon.
    const out = shownPerms(perms)
      .map(k => ({text: PERMISSION_TEXT[k] + ".", deep: DEEPER.includes(k), perm: k}));
    for (const c of combosOf(perms)) out.push({text: c.text + ".", deep: c.all.some(k => DEEPER.includes(k)), perm: "combo"});
    if (net.length) out.push({text: `Talks to ${andList(net.map(h => h.slice(0, MAX_TEXT)))}.`, deep: false, perm: "net"});
    if (perms.includes("gw2api") && apiScopesOf(x).length) out.push({text: `GW2 API: ${apiScopesOf(x).join(", ")}.`, deep: false, perm: "gw2api"});
    if (channelsOf(x).length) out.push({text: `Shares messages with other plugins on ${andList(channelsOf(x))}.`, deep: false, perm: "channels"});
    return out;
  }

  // The Store tab from the host's `axidps.store` payload: the rows matching `query` (name, author
  // or description, any case) and `filter` ("all" | "installed" | "updates"), and how many match
  // the query under each filter. `list` (the plugin list) marks installed plugins that were
  // revoked. Row action: "install" | "update" | "installed" (Uninstall) | "replace" (over the
  // player's own folder, after asking) | "revoked" (installed but turned off; Uninstall only) |
  // null (needs a newer or older axidps). trust: "verified" | "approved" (a standing approval) |
  // "unverified" | "revoked". uses: usesOf plus "You have <v>." for an update and the awaiting-
  // review sentence. note: the player's own copy, the revocation or the last error (bad: true for
  // those last two).
  // The host's errors for a plugin written for an api this build doesn't load (axidps-plugins
  // NEEDS_NEWER, API_TOO_OLD): nothing to install.
  const UNSUPPORTED_API = ["needs a newer axidps", "made for an older axidps"];
  // A listing's media keys (the host's `media`: what the page asks for with {"store": {"media", "key"}}),
  // cleaned: {thumbnail: key | null, screenshots: [key] (at most 6), cursors: [key] (a cursor pack's
  // thumbnails, at most 6), readme: key | null, readmeImages: {src as written: key} (at most 12)}.
  const MEDIA_KEY = /^[A-Za-z0-9_.-]{1,64}$/;
  const mediaKey = v => typeof v === "string" && MEDIA_KEY.test(v) ? v : null;
  function mediaOf(x) {
    const m = x && x.media && typeof x.media === "object" ? x.media : {};
    const imgs = {};
    if (m.readmeImages && typeof m.readmeImages === "object" && !Array.isArray(m.readmeImages)) {
      for (const [src, k] of Object.entries(m.readmeImages).slice(0, 12)) if (src && mediaKey(k)) imgs[src] = k;
    }
    return {thumbnail: mediaKey(m.thumbnail), readme: mediaKey(m.readme), readmeImages: imgs,
      screenshots: Array.isArray(m.screenshots) ? m.screenshots.map(mediaKey).filter(Boolean).slice(0, 6) : [],
      cursors: Array.isArray(m.cursors) ? m.cursors.map(mediaKey).filter(Boolean).slice(0, 6) : []};
  }
  // The Marketplace's sections. A listing is in each one it qualifies for: Plugins whenever it runs
  // code (not No code, whatever its windows; also with no contents, an old index's entry, so it never
  // vanishes), Cursors with cursors, Themes with themes.
  const STORE_SECTIONS = ["plugins", "cursors", "themes"];
  // A listing's contents (the host's `contents`), cleaned: {windows, cursors, fonts, themes: [theme
  // file] (at most 8)}, or null.
  function contentsOf(x) {
    const c = x && x.contents;
    if (!c || typeof c !== "object" || Array.isArray(c)) return null;
    const n = v => Number.isInteger(v) && v > 0 ? v : 0;
    return {windows: n(c.windows), cursors: n(c.cursors), fonts: n(c.fonts),
      themes: Array.isArray(c.themes) ? c.themes.filter(t => t && typeof t === "object" && !Array.isArray(t)).slice(0, 8) : []};
  }
  function sectionsOf(c, noCode) {
    if (!c) return ["plugins"];
    const out = [];
    if (!noCode || c.windows > 0) out.push("plugins");
    if (c.cursors > 0) out.push("cursors");
    if (c.themes.length > 0) out.push("themes");
    return out.length ? out : ["plugins"];
  }
  // A listing's tags: short strings, at most 6.
  const tagsOf = x => Array.isArray(x && x.tags)
    ? [...new Set(x.tags.filter(t => typeof t === "string" && t.trim()).map(t => t.trim().slice(0, 24)))].slice(0, 6) : [];
  // `section` ("plugins" | "cursors" | "themes"; anything else is "plugins") picks the Marketplace's
  // section: cards are the rows in it. `listed` is every row matching the query, whatever the filter
  // and section (the hub's own lists). Each card has its sections, noCode (no windows, no
  // permissions), its theme files (`themes`), contents and trustLabel.
  function storeModel(store, query, list, filter, section) {
    const st = store && typeof store === "object" ? store : {};
    const state = typeof st.state === "string" ? st.state : "offline";
    const f = STORE_FILTERS.includes(filter) ? filter : "all";
    const sec = STORE_SECTIONS.includes(section) ? section : "plugins";
    const all = Array.isArray(st.plugins) ? st.plugins.filter(x => x && typeof x === "object"
      && typeof x.id === "string" && PLUGIN_ID.test(x.id)) : [];
    const str = (v, n = MAX_TEXT) => typeof v === "string" ? v.slice(0, n) : "";
    const q = String(query || "").trim().toLowerCase();
    const hit = x => !q || [x.name, x.author, x.description].some(v => typeof v === "string" && v.toLowerCase().includes(q));
    const plugins = Array.isArray(list) ? list : [];
    const rows = all.filter(hit).map(x => {
      const err = str(x.error, 200);
      const mine = plugins.find(p => p && p.id === x.id);
      const revoked = mine && mine.trust === "revoked" ? String(mine.error || "Revoked") : "";
      // A revoked install is turned off: nothing to install or update, only Uninstall.
      const action = x.handInstalled ? "replace" : x.installed ? (revoked ? "revoked" : x.update ? "update" : "installed")
        : UNSUPPORTED_API.includes(err) ? null : "install";
      const title = str(x.name) || x.id;
      const uses = usesOf(x);
      if (action === "update") uses.push({text: `You have ${str(x.installed)}.`, deep: false});
      if (x.awaiting) uses.push({text: "A newer version is waiting for review.", deep: false});
      const note = revoked || err
        || (x.handInstalled ? `You added a ${title} yourself. Replacing it gets you updates; your copy is kept.` : "");
      const contents = contentsOf(x), noCode = x.noCode === true && !!contents;
      const trust = revoked ? "revoked" : x.trust === "verified" || x.trust === "approved" ? x.trust : "unverified";
      return {
        sections: sectionsOf(contents, noCode), noCode, contents, themes: contents ? contents.themes : [],
        trustLabel: trustLabel({trust, noCode, contents}),
        id: x.id, title, author: str(x.author), version: str(x.update || x.installed || x.version),
        have: str(x.installed), isUpdate: action === "update",
        description: str(x.description, 200), trust,
        uses, action, note, bad: !!(revoked || err), busy: x.busy === true,
        // For the store's testers only: the whole listing (hidden), or this version (preview).
        hidden: x.hidden === true, preview: x.preview === true,
        // How many installs, and when it was listed (both from the store; 0 and "" when unknown).
        popularity: typeof x.popularity === "number" && Number.isFinite(x.popularity) && x.popularity >= 0 ? Math.floor(x.popularity) : 0,
        listed: typeof x.listed === "string" && /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/.test(x.listed) ? x.listed : "",
        // The plugin page's: its glyph, repo, tags and media keys; what it can do without the
        // network line (`can`), and the hosts it talks to.
        // A glyph name, or a Lucide name the plugin picked (the hub shows a plug for one it lacks).
        icon: ICONS.includes(x.icon) || (typeof x.icon === "string" && x.icon.length <= 40 && /^[a-z0-9]+(-[a-z0-9]+)*$/.test(x.icon)) ? x.icon : "plug", repo: str(x.repo, 200), tags: tagsOf(x), media: mediaOf(x),
        can: usesOf(Object.assign({}, x, {network: []})),
        network: Array.isArray(x.network) ? x.network.filter(h => typeof h === "string").map(h => h.slice(0, MAX_TEXT)) : [],
      };
    });
    const inFilter = {
      all: () => true,
      installed: r => r.action === "installed" || r.action === "update" || r.action === "revoked",
      updates: r => r.action === "update",
    };
    // All, Installed and Updates count the section shown (so each matches its list); `sections`
    // counts every section.
    const inSec = rows.filter(r => r.sections.includes(sec));
    const counts = {all: inSec.length, installed: inSec.filter(inFilter.installed).length,
      updates: inSec.filter(inFilter.updates).length,
      sections: Object.fromEntries(STORE_SECTIONS.map(k => [k, rows.filter(r => r.sections.includes(k)).length]))};
    const cards = inSec.filter(inFilter[f]);
    let message;
    if (!all.length) message = state === "loading" ? STORE_TEXT.loading : state === "ok" ? "No plugins in the store yet." : OFFLINE;
    else {
      const parts = state !== "ok" && STORE_TEXT[state] ? [STORE_TEXT[state]] : [];
      if (!cards.length) {
        parts.push(q && !rows.length ? `No plugins match “${String(query).trim()}”.` : (q ? EMPTY_SEARCH : EMPTY_FILTER)[f] || "");
      }
      message = parts.filter(Boolean).join(" ");
    }
    return {state, filter: f, section: sec, counts, message, cards, listed: rows, tester: st.tester === true};
  }

  // A canned `axidps.store` payload and plugin list: the browser demo's Store tab
  // (index.html?demo&hub&tab=store). Every kind of row: verified, unverified, an update, installed,
  // the player's own copy (Replace) and a revoked install.
  function sampleStore() {
    const l = (id, name, author, description, extra) => Object.assign({id, name, author, description, icon: "", repo: "",
      version: "1.0.0", trust: "unverified", awaiting: false, permissions: ["fight"], network: [], installed: null,
      handInstalled: false, update: null, busy: false, tags: [],
      media: {thumbnail: null, screenshots: [], readme: null, readmeImages: {}}}, extra);
    // Media keys answered by sampleMedia; "shot2" of Fight Log fails, so the page shows a failed image.
    const media = (thumb, shots, readme, imgs) => ({media: {thumbnail: thumb ? "thumb" : null,
      screenshots: Array.from({length: shots}, (_, i) => "shot" + i), readme: readme ? "readme" : null, readmeImages: imgs || {}}});
    const rows = [
      l("jo.dps-log", "Fight Log", "jo", "Uploads your fights to a log site when they end.",
        Object.assign({trust: "verified", network: ["dps.report"], installed: "1.0.0", update: "1.1.0", version: "1.1.0",
          icon: "download", repo: "jo/dps-log", tags: ["logs", "upload"], permissions: ["fight", "logs"]},
        media(true, 3, true, {"docs/upload.png": "img0", "./docs/settings.png": "img1"}))),
      l("mo.tag-colors", "Tag Colours", "mo", "Commander tags in colours you can tell apart.",
        Object.assign({trust: "approved", permissions: ["textures"], installed: "2.0.1", version: "2.0.1", icon: "layers",
          repo: "mo/tag-colors", tags: ["commander", "accessibility"]}, media(true, 1, true))),
      l("kat.boon-board", "Boon Board", "kat", "Your squad's boon uptime, one row per subgroup.",
        Object.assign({trust: "verified", icon: "shield", repo: "kat/boon-board", tags: ["boons"],
          permissions: ["fight", "squad", "combat"]}, media(true, 2, false))),
      l("rin.squad-map", "Squad Map", "rin", "Where everyone in your squad is, on a small map.",
        {permissions: ["squad", "position"], awaiting: true, icon: "users", repo: "rin/squad-map", tags: ["map", "squad"]}),
      l("ash.timer", "Raid Timer", "ash", "Counts down to the next enrage and mechanic.",
        Object.assign({version: "0.3.0", handInstalled: true, icon: "activity", repo: "ash/timer"}, media(false, 0, true))),
      l("zed.loot", "Loot Counter", "zed", "Counts what drops in a session.",
        {installed: "0.9.0", version: "0.9.0", repo: "zed/loot"}),
      // The Marketplace's packs: themes only (one theme names a pack font, drawn in IBM Plex Sans
      // until installed), cursors only, and both.
      l("ivy.dusk-themes", "Dusk Themes", "ivy", "Three calm evening themes for every window.",
        Object.assign({trust: "verified", permissions: [], icon: "palette", repo: "ivy/dusk-themes", tags: ["themes"], noCode: true,
          contents: {windows: 0, cursors: 0, fonts: 1, themes: [
            sampleTheme("dusk", "Dusk", "#1a1424", "#b48ead", {font: "Grenze-Bold", titleBar: "line"}),
            sampleTheme("moss", "Moss", "#121a14", "#8fbc6a", {bars: "glass"}),
            sampleTheme("harbor", "Harbor", "#0f1a1f", "#5fb3c9", {titleBar: "fill", corners: 4})]}},
        media(false, 0, true))),
      l("pip.crisp-cursors", "Crisp Cursors", "pip", "Sharp, high-contrast mouse cursors that are easy to find in a fight.",
        {trust: "approved", permissions: [], icon: "mouse-pointer", repo: "pip/crisp-cursors", tags: ["cursors"], noCode: true,
          contents: {windows: 0, cursors: 6, fonts: 0, themes: []},
          media: {thumbnail: null, screenshots: [], cursors: ["cursor0", "cursor1", "cursor2", "cursor3", "cursor4", "cursor5"],
            readme: null, readmeImages: {}}}),
      // Code with cursors and no window: under Plugins and Cursors, with its trust label.
      l("lex.cursor-glow", "Cursor Glow", "lex", "Lights up your cursor while you're in combat.",
        {permissions: ["fight"], icon: "sparkles", repo: "lex/cursor-glow", tags: ["cursors"], noCode: false,
          contents: {windows: 0, cursors: 2, fonts: 0, themes: []},
          media: {thumbnail: null, screenshots: [], cursors: ["cursor0", "cursor1"], readme: null, readmeImages: {}}}),
      l("sol.forge-kit", "Forge Kit", "sol", "Molten themes with matching cursors.",
        {trust: "unverified", permissions: [], icon: "flame", repo: "sol/forge-kit", tags: ["themes", "cursors"], noCode: true,
          contents: {windows: 0, cursors: 3, fonts: 0, themes: [
            sampleTheme("forge", "Forge", "#1a0d0b", "#ff7a3a", {bars: "blood", caps: true}),
            sampleTheme("anvil", "Anvil", "#16171a", "#c0c6d0", {titleBar: "fill"})]},
          media: {thumbnail: null, screenshots: [], cursors: ["cursor0", "cursor1", "cursor2"], readme: null, readmeImages: {}}}),
    ];
    // How many installs each has and when it was listed (Sort). Loot Counter has neither, so it
    // shows the missing-data path: last under Newest, tied at none under Popular.
    const seen = {"jo.dps-log": [2400, "2026-08-14"], "kat.boon-board": [1200, "2026-10-02"], "mo.tag-colors": [900, "2026-09-20"],
      "pip.crisp-cursors": [860, "2026-11-10"], "ivy.dusk-themes": [520, "2026-11-25"], "rin.squad-map": [310, "2026-11-28"],
      "lex.cursor-glow": [75, "2026-11-30"], "ash.timer": [40, "2026-12-01"], "sol.forge-kit": [15, "2026-12-04"]};
    for (const r of rows) if (seen[r.id]) { r.popularity = seen[r.id][0]; r.listed = seen[r.id][1] + "T12:00:00Z"; }
    return {state: "ok", fetched: Date.now(), plugins: rows};
  }
  // A theme file for the demo's packs, from its background and accent (the rest worked out from them).
  function sampleTheme(id, label, bg, accent, extra) {
    const mix = (a, b, f) => "#" + [1, 3, 5].map(i => Math.round(parseInt(a.slice(i, i + 2), 16) * (1 - f) +
      parseInt(b.slice(i, i + 2), 16) * f).toString(16).padStart(2, "0")).join("");
    const rgb = [1, 3, 5].map(i => parseInt(accent.slice(i, i + 2), 16)).join(",");
    return Object.assign({format: 1, id, label, colours: {bg, bar: bg, raise: mix(bg, "#ffffff", .05), "raise-hi": mix(bg, "#ffffff", .09),
      btn: mix(bg, "#ffffff", .1), "btn-hi": mix(bg, "#ffffff", .15), line: mix(bg, "#ffffff", .08), "line-hi": mix(bg, "#ffffff", .15),
      text: "#e8eaee", title: "#f4f6f9", dim: "#9aa2b0", faint: "#6e7684", accent, "accent-hi": mix(accent, "#ffffff", .3),
      "accent-line": mix(bg, accent, .4), "accent-soft": `rgba(${rgb},.14)`, good: "#9ece6a", bad: "#f7768e", tip: "#0b0d11"},
    font: "IBM Plex Sans", size: 12, corners: 10, controlCorners: 6, border: 1, rowHeight: 21, titleHeight: 32,
    titleBar: "flat", rows: "fill", look: {opacity: 0.94, blur: 1}}, extra);
  }
  // The browser demo's answers to sampleStore's media asks, as the host sends them
  // (axidps.storeMedia), except that an image is {id, key, draw: {hue, label, w, h}} for the page to
  // paint into a data: URL; null for a key it doesn't have.
  const SAMPLE_README = {
    "jo.dps-log": "# Fight Log\n\nUploads each fight to **dps.report** when it ends and keeps a list of the links." +
      "\n\n![The upload list](docs/upload.png \"After a raid\")\n\n## Setup\n\n1. Install it and turn it on.\n" +
      "2. Open *Fight Log* from the Windows tab.\n3. Pick which fights to upload:\n   - every fight\n   - only kills\n\n" +
      "| Setting | Default | What it does |\n|:--|:-:|--:|\n| Upload | on | Sends the log |\n| Copy link | off | Puts it on the clipboard |" +
      "\n\n> Logs go to [dps.report](https://dps.report \"The log site\") only. Nothing else leaves your computer.\n\n" +
      "![Settings](./docs/settings.png)\n\n![A badge from elsewhere](https://img.shields.io/badge/x-y-blue)\n\n" +
      "```json\n{\"upload\": true, \"copy\": false}\n```\n\n<script>alert('raw HTML is dropped')</script>\n" +
      "- [x] Uploads\n- [ ] Raid summaries\n",
    "mo.tag-colors": "# Tag Colours\n\nRecolours commander tags so each colour is easy to tell apart.\n\n" +
      "Made with `textures`, so the game's own icons change; nothing is drawn over them.",
    "ash.timer": "# Raid Timer\n\nA countdown for each boss's enrage.\n\n---\n\nNo screenshots yet.",
    "ivy.dusk-themes": "# Dusk Themes\n\nThree themes for the evening: **Dusk**, **Moss** and **Harbor**.\n\n" +
      "Dusk uses the Grenze font, which comes with the pack.",
  };
  function sampleMedia(id, key) {
    const hue = {"jo.dps-log": 215, "mo.tag-colors": 290, "kat.boon-board": 140}[id];
    if (key === "readme") return own(SAMPLE_README, id) ? {id, key, text: SAMPLE_README[id]} : null;
    if (id === "jo.dps-log" && key === "shot2") return {id, key, error: "The download didn't match the store's copy"};
    // A cursor pack's thumbnails: a pointer each, in the pack's colour.
    const cur = /^cursor([0-5])$/.exec(key), curHue = {"pip.crisp-cursors": 190, "sol.forge-kit": 20, "lex.cursor-glow": 50}[id];
    if (cur && curHue !== undefined) return {id, key, draw: {hue: curHue + Number(cur[1]) * 24, label: "", w: 64, h: 64, cursor: true}};
    if (hue === undefined) return null;
    const labels = {thumb: "", shot0: "Main window", shot1: "Settings", img0: "Upload list", img1: "Settings page"};
    if (!own(labels, key)) return null;
    return {id, key, draw: {hue: hue + (key === "shot1" || key === "img1" ? 40 : 0), label: labels[key],
      w: key === "thumb" ? 256 : 640, h: key === "thumb" ? 144 : 360}};
  }
  // The plugin list entries sampleStore's rows imply (Fight Log and Tag Colours installed, Loot
  // Counter installed and then revoked).
  function sampleStoreList() {
    return [{id: "jo.dps-log", name: "Fight Log", version: "1.0.0", author: "jo", api: 1, permissions: ["fight"],
      network: ["dps.report"], windows: [], bundled: false, trust: "verified"},
    {id: "mo.tag-colors", name: "Tag Colours", version: "2.0.1", author: "mo", api: 1, permissions: ["textures"],
      network: [], windows: [], bundled: false, trust: "verified"},
    {id: "zed.loot", name: "Loot Counter", version: "0.9.0", author: "zed", api: 1, permissions: ["fight"],
      network: [], windows: [], bundled: false, trust: "revoked", reason: "sent your account name to a third party",
      error: "Revoked: sent your account name to a third party"}];
  }

  // The browser demo's sample plugin (?demo&sample), on and as full as a plugin gets: an overlay
  // window with settings, a hub page with Pop out, two hotkeys, and (store) an update waiting. Its
  // frames are page/demo-plugin/*.html. `{plugin, store}`: the list entry and its store row.
  function sampleTimer() {
    const plugin = {id: "demo.squad-timer", name: "Squad Timer", version: "1.2.0", author: "demo", api: 1,
      summary: "Pull timers for your squad", accent: "#3d7bf5", icon: "timer", permissions: ["fight", "squad"], network: [], channels: [], gw2api: [],
      demoBase: "demo-plugin/", bundled: false, trust: "verified", granted: [], reason: null, store: true,
      windows: [
        {id: "timer", title: "Squad Timer", entry: "timer.html", description: "pull and phase timers", icon: "activity",
          open: true, place: "below-meter", in: "overlay", popout: false, popup: false, settings: [
            {key: "big", type: "toggle", label: "Large numbers", default: false},
            {key: "sound", type: "choice", label: "Warning sound", options: ["None", "Chime", "Horn"], default: "Chime"},
            {key: "lead", type: "number", label: "Warn seconds before", min: 0, max: 30, step: 5, default: 10}]},
        {id: "setup", title: "Timer setup", entry: "setup.html", description: "", icon: "sliders",
          open: false, place: "beside-meter", in: "hub", popout: true, popup: false, settings: []}],
      hotkeys: [{id: "start", name: "Start or stop the timer", default: "Ctrl+Shift+T", passThrough: false},
        {id: "reset", name: "Reset the timer", default: null, passThrough: false}]};
    const store = {id: plugin.id, name: plugin.name, author: "demo", description: "Pull timers for your squad, with a warning before each phase.",
      icon: "activity", repo: "demo/squad-timer", version: "1.3.0", trust: "verified", awaiting: false,
      permissions: plugin.permissions, network: [], installed: "1.2.0", handInstalled: false, update: "1.3.0", busy: false,
      tags: ["timers", "squad"], media: {thumbnail: null, screenshots: [], readme: null, readmeImages: {}}};
    return {plugin, store};
  }

  // Move the saved position and open state of Fight, Timeline and Healing from their plugin ids
  // back to the built-in windows' ids (the plugin ids were the newer ones, so they win), and drop
  // the plugin keys so this happens once. Their plugin settings don't fit the built-in windows.
  function migrateSaved(saved) {
    if (!saved || typeof saved !== "object") return saved;
    for (const m of ["pos", "open", "cfg"]) {
      const o = saved[m];
      if (!o || typeof o !== "object") continue;
      for (const [full, id] of Object.entries(MIGRATE)) {
        if (!own(o, full)) continue;
        if (m !== "cfg") o[id] = o[full];
        delete o[full];
      }
    }
    // Character Outline's own On toggle became the plugin's switch: carry it over once (an
    // explicit switch-off on its card stays off), then drop it.
    const OK = "axidps.outline", cfg = saved.cfg && saved.cfg[OK + "/settings"];
    if (cfg && typeof cfg === "object" && own(cfg, "on")) {
      if (!saved.plugins || typeof saved.plugins !== "object") saved.plugins = {};
      const cur = own(saved.plugins, OK) ? saved.plugins[OK] : null;
      if (!(cur && cur.enabled === false)) saved.plugins[OK] = {enabled: cfg.on === true, granted: []};
      delete cfg.on;
    }
    return saved;
  }

  // A hub page's line under its header: not responding, developer mode's error count (tip: the
  // last messages), or the plugin's own status (after "Sideloaded…" for a sideloaded plugin, dev:
  // true); null when there's nothing to say.
  function hubStatus(ent, dev) {
    if (ent.stalled) return {text: "Not responding", bad: true, tip: ""};
    const n = ent.badge && ent.badge.count;
    if (dev && n > 0) return {text: n === 1 ? "1 error" : n + " errors", bad: true, tip: ent.badge.last.join("\n")};
    const t = ent.status && typeof ent.status.text === "string" ? ent.status.text.slice(0, MAX_TEXT) : "";
    if (sideloaded(ent.plugin)) return {text: "Sideloaded with a developer pass" + (t ? " · " + t : ""), bad: false, dev: true, tip: ""};
    return t ? {text: t, bad: false, tip: ""} : null;
  }

  // A frame's size, kept so a plugin can't break the atlas: 40-1000 x 24-1000. Fractions stay (an
  // autosized body's exact size), so a window is as tall as with the same content in the page.
  // A hub page isn't in the atlas and the hub scrolls it, so it may be up to 8000 tall (all of a long
  // page shows, with no scroll of its own).
  // The size a window's frame takes: each axis fixed on its window page (fix.w / fix.h, px; 0 for
  // Auto) wins over what the plugin asked for (want).
  function frameSize(want, fix) {
    const f = fix && typeof fix === "object" ? fix : {};
    return [f.w > 0 ? f.w : want[0], f.h > 0 ? f.h : want[1]];
  }
  // The look a frame gets: the page's, with its window's own rows and compact (a manifest window
  // with "rows": true; ui.js winLook) in place of the global ones.
  function lookFor(look, over) {
    if (!over || typeof over !== "object") return look;
    const o = {};
    for (const k of ["rows", "compact"]) if (over[k] !== undefined) o[k] = over[k];
    return Object.keys(o).length ? Object.assign({}, look, o) : look;
  }
  function clampSize(w, h, hub) {
    const c = (v, lo, hi, d) => {
      v = Number(v);
      return Number.isFinite(v) ? Math.max(lo, Math.min(hi, v)) : d;
    };
    return [c(w, 40, 1000, DEFAULT_SIZE[0]), c(h, 24, hub ? 8000 : 1000, DEFAULT_SIZE[1])];
  }

  function utf8Len(s) {
    if (typeof TextEncoder === "function") return new TextEncoder().encode(s).length;
    return unescape(encodeURIComponent(s)).length;
  }
  // Whether a frame -> page message is well formed: a known type with fields of the right types.
  // Notices, sounds and copies from plugins: their limits, and how often each plugin may send one
  // (ms; more in that time are dropped).
  const CHANNEL_RATE = 20;
  const FILE_OPS = ["download", "import", "list", "stat", "usage", "write", "remove"];
  const MAX_FILE = 8 << 20, MAX_FILES_PENDING = 64;
  // World layers: sets pending per plugin, what one set may carry, and how it is cut into messages
  // for the host (icons per message, trails per message, inline trail points per message, bytes).
  const MAX_LAYERS_PER_PLUGIN = 4, MAX_LAYER_OP_IDS = 32768 + 2048;
  // One set carries at most what every layer together may draw: MAX_ICONS icons and MAX_POINTS
  // inline trail points (more is refused "too big"; trail files are read by the host).
  const MAX_LAYER_PENDING = 16, MAX_LAYER_ICONS = 32768, MAX_LAYER_TRAILS = 8192, MAX_LAYER_IDS = 65536;
  const MAX_LAYER_POINTS = 524288;
  const LAYER_OPS = ["set", "hide", "show", "clear"], LAYER_NAME = /^[a-z0-9_-]{1,32}$/;
  const LAYER_ICON_CHUNK = 4096, LAYER_TRAIL_CHUNK = 256, LAYER_POINT_CHUNK = 65536, LAYER_CHUNK_BYTES = 900 * 1024;
  // `items` cut into runs of at most `max` items, `pointsOf(item)` points and LAYER_CHUNK_BYTES of
  // JSON each. An item bigger than a run's room goes alone, in a run of its own: a single inline
  // trail (up to its 65,536-point cap) may so exceed LAYER_CHUNK_BYTES in one message; there is
  // no continuation protocol, by design.
  function layerChunks(items, max, pointsOf) {
    const out = [];
    let cur = [], bytes = 0, points = 0;
    for (const it of items) {
      const b = utf8Len(JSON.stringify(it)) + 1, p = pointsOf ? pointsOf(it) : 0;
      if (cur.length && (cur.length >= max || bytes + b > LAYER_CHUNK_BYTES || (pointsOf && points + p > LAYER_POINT_CHUNK))) {
        out.push(cur); cur = []; bytes = 0; points = 0;
      }
      cur.push(it); bytes += b; points += p;
    }
    if (cur.length) out.push(cur);
    return out;
  }
  const MAX_TOAST = 140, MAX_COPY = 4096, TOAST_KINDS = ["info", "good", "bad"];
  const NOTIFY_GAP = {toast: 2000, sound: 1000, copy: 500};
  // A pop-up shows at most once a second; a show sooner waits for its turn (window.show).
  const SHOW_GAP = 1000;
  // Whether a pop-up window shows: the plugin showed it (`shown`), the player hasn't switched it
  // off in the Windows tab (`on`), and nothing covers the game (the hub, Arrange, the world map).
  // A pop-up hidden for those comes back once they close, without a new show.
  // Where a pop-up sits: centred across the screen, its top 15% of the way down.
  function popupAt([sw, sh], el) {
    const w = el && el.offsetWidth ? el.offsetWidth : 0;
    return [Math.max(0, Math.round((sw - w) / 2)), Math.round(sh * 0.15)];
  }
  // Where a pop-up that placed itself (window.place) sits: its top-left at `pos` (game pixels),
  // kept whole on screen; popupAt without a place.
  function popupPlaced(pos, sz, el) {
    if (!pos) return popupAt(sz, el);
    const [sw, sh] = sz, w = el && el.offsetWidth ? el.offsetWidth : 0, h = el && el.offsetHeight ? el.offsetHeight : 0;
    const clamp = (v, max) => Math.round(Math.min(Math.max(0, v), Math.max(0, max)));
    return [clamp(pos[0], sw - w), clamp(pos[1], sh - h)];
  }
  function popupOpen(s) {
    return !!(s && s.shown && s.on && !s.hub && !s.editing && !s.mapOpen);
  }
  // A plugin may send a `type` now (and it counts as sent), or not yet.
  // Whether plugin `id` may show a notice ("toast") or play a sound ("sound"): the hub's switch for
  // every plugin (saved.pluginNotices / pluginSounds), then the plugin's own (saved.pluginMute[id]).
  function notifyAllowed(saved, id, type) {
    const s = saved || {};
    if (type === "toast" && s.pluginNotices === false) return false;
    if (type === "sound" && s.pluginSounds === false) return false;
    const m = s.pluginMute && typeof s.pluginMute === "object" ? s.pluginMute[id] : null;
    return !(m && m[type] === true);
  }
  // saved.pluginMute after the player flips plugin `id`'s notices or sounds (empty entries dropped).
  function muteToggle(saved, id, type) {
    const all = Object.assign({}, saved && saved.pluginMute);
    const one = Object.assign({}, all[id]);
    if (one[type] === true) delete one[type]; else one[type] = true;
    if (Object.keys(one).length) all[id] = one; else delete all[id];
    return all;
  }
  // The saved notification and hotkey choices, checked, for restore (ui.js keeps only the keys it
  // names): the hub's notices and sounds switches (on unless off), the volume (unset: 60 %),
  // each plugin's mutes and each hotkey's key ("" for none).
  function savedPluginPrefs(s) {
    s = s || {};
    const obj = v => v && typeof v === "object" && !Array.isArray(v) ? v : {};
    const pluginMute = {};
    for (const [id, m] of Object.entries(obj(s.pluginMute))) {
      const one = {};
      for (const t of ["toast", "sound"]) if (obj(m)[t] === true) one[t] = true;
      if (Object.keys(one).length) pluginMute[id] = one;
    }
    const hotkeys = Object.fromEntries(Object.entries(obj(s.hotkeys))
      .filter(([, k]) => typeof k === "string" && k.length <= MAX_TEXT));
    return {pluginNotices: s.pluginNotices !== false, pluginSounds: s.pluginSounds !== false,
      pluginVolume: Number.isFinite(s.pluginVolume) ? Math.max(0, Math.min(100, Math.round(s.pluginVolume))) : undefined,
      pluginMute, hotkeys};
  }
  function notifyGate(at, id, type, now) {
    const k = id + "\n" + type, last = at.get(k);
    if (last !== undefined && now - last < NOTIFY_GAP[type]) return false;
    at.set(k, now);
    return true;
  }
  function accept(m) {
    if (!m || typeof m !== "object" || Array.isArray(m) || m.axidps !== API) return false;
    const text = v => typeof v === "string" && v.length <= MAX_TEXT;
    const num = v => typeof v === "number" && Number.isFinite(v);
    switch (m.type) {
      case "hello": case "close": case "show": case "hide": return true;
      case "typing": return typeof m.on === "boolean";
      case "resize": return num(m.w) && num(m.h);
      case "place": return (num(m.x) && num(m.y)) || (m.x === null && m.y === null);
      case "title": return text(m.text);
      case "status": return text(m.text) && (m.live === undefined || typeof m.live === "boolean");
      case "settings": {
        if (!m.value || typeof m.value !== "object" || Array.isArray(m.value)) return false;
        try {
          const j = JSON.stringify(m.value);
          return typeof j === "string" && utf8Len(j) <= MAX_SETTINGS;
        } catch (e) {
          return false;
        }
      }
      case "log": return (m.level === "warn" || m.level === "error") && typeof m.msg === "string";
      case "pong": return num(m.n);
      case "listen": return m.event === "combat";
      case "toast": return typeof m.text === "string" && m.text.trim() !== "" && m.text.length <= MAX_TOAST
        && (m.kind === undefined || TOAST_KINDS.includes(m.kind));
      case "sound": return typeof m.name === "string" && m.name.length > 0 && m.name.length <= 120;
      case "gw2token": return num(m.n);
      case "files": {
        const bin = v => { const t = Object.prototype.toString.call(v); return t === "[object ArrayBuffer]" || t === "[object Uint8Array]"; };
        return num(m.n) && FILE_OPS.includes(m.op) && (m.path === undefined || (typeof m.path === "string" && m.path.length <= 1024))
          && (m.url === undefined || (typeof m.url === "string" && m.url.length <= 2048))
          && (m.data === undefined || typeof m.data === "string" || bin(m.data));
      }
      case "layer": {
        if (!num(m.n) || !LAYER_OPS.includes(m.op) || typeof m.name !== "string" || !LAYER_NAME.test(m.name)) return false;
        if (m.op === "set") {
          // The counts are checked in handle, which answers "too big" (a refusal here never answers).
          return (m.icons === undefined || Array.isArray(m.icons)) && (m.trails === undefined || Array.isArray(m.trails));
        }
        if (m.op === "hide" || m.op === "show") return Array.isArray(m.ids) && m.ids.length <= MAX_LAYER_IDS;
        return true;
      }
      case "copy": return num(m.n) && typeof m.text === "string" && m.text.length <= MAX_COPY;
      case "channel": {
        if (typeof m.channel !== "string" || !CHANNEL.test(m.channel)) return false;
        try {
          const j = JSON.stringify(m.data === undefined ? null : m.data);
          return typeof j === "string" && utf8Len(j) <= MAX_SETTINGS;
        } catch (e) {
          return false;
        }
      }
      case "toggle": {
        if (!text(m.window)) return false;
        try {
          const j = JSON.stringify(m.data === undefined ? null : m.data);
          return typeof j === "string" && utf8Len(j) <= MAX_SETTINGS;
        } catch (e) {
          return false;
        }
      }
      case "textures": {
        if (!Array.isArray(m.rules) || m.rules.length > MAX_TEXTURE_RULES) return false;
        try {
          const j = JSON.stringify(m.rules);
          return typeof j === "string" && utf8Len(j) <= MAX_SETTINGS;
        } catch (e) {
          return false;
        }
      }
      case "world": {
        if (!Array.isArray(m.markers) || m.markers.length > MAX_WORLD_MARKERS) return false;
        try {
          const j = JSON.stringify(m.markers);
          return typeof j === "string" && utf8Len(j) <= MAX_SETTINGS;
        } catch (e) {
          return false;
        }
      }
      case "cursors": {
        const kinds = ["pick", "migrate", "action", "rename", "preview", "pack"].filter(k => own(m, k));
        if (kinds.length !== 1) return false;
        // Update or Remove a cursor pack (the hub checks it is one, with that action, before acting).
        if (kinds[0] === "pack") {
          const k = m.pack;
          return !!k && typeof k === "object" && !Array.isArray(k) && typeof k.id === "string" && PLUGIN_ID.test(k.id)
            && (k.act === "update" || k.act === "remove");
        }
        if (kinds[0] === "preview") return m.preview === null || (typeof m.preview === "string" && m.preview.length <= 40);
        if (kinds[0] === "rename") {
          const r = m.rename;
          return !!r && typeof r === "object" && typeof r.set === "string" && r.set.startsWith("folder:")
            && r.set.length <= 200 && typeof r.name === "string" && r.name.length >= 1 && r.name.length <= 200;
        }
        if (kinds[0] === "action") return ["import", "open", "refresh", "add", "more"].includes(m.action);
        if (kinds[0] === "pick") {
          const p = m.pick;
          return !!p && typeof p === "object" && typeof p.set === "string" && p.set.length >= 1 && p.set.length <= 200
            && (p.colour === null || typeof p.colour === "string") && Number.isFinite(p.size);
        }
        if (!m.migrate || typeof m.migrate !== "object" || Array.isArray(m.migrate)) return false;
        try {
          const j = JSON.stringify(m.migrate);
          return typeof j === "string" && utf8Len(j) <= MAX_SETTINGS;
        } catch (e) {
          return false;
        }
      }
      case "outline": {
        if (m.settings === null) return true;
        if (!m.settings || typeof m.settings !== "object" || Array.isArray(m.settings)) return false;
        try {
          const j = JSON.stringify(m.settings);
          return typeof j === "string" && utf8Len(j) <= MAX_OUTLINE;
        } catch (e) {
          return false;
        }
      }
      default: return false;
    }
  }

  // Every plugin's texture rules as one list for the host: plugins in id order, so when two name
  // the same icon the result doesn't depend on load order (the later one wins on the host).
  function mergeTextures(byPlugin) {
    const out = [];
    for (const id of Object.keys(byPlugin).sort()) {
      for (const r of byPlugin[id]) {
        if (r && typeof r === "object" && !Array.isArray(r) && typeof r.target === "string") out.push(r);
      }
    }
    return out;
  }

  // A log limiter for one plugin: `limit` lines per `span` ms. gate(now) -> {pass, dropped (this
  // span so far), resetIn (ms left in this span)}.
  function logGate(limit = 20, span = 1000) {
    let start = -Infinity, count = 0, dropped = 0;
    return (now = Date.now()) => {
      if (now - start >= span) { start = now; count = 0; dropped = 0; }
      const resetIn = start + span - now;
      if (count < limit) { count++; return {pass: true, dropped, resetIn}; }
      dropped++;
      return {pass: false, dropped, resetIn};
    };
  }

  // When a frame's new size may be applied: at most once per `span` ms. gate(now) -> ms to wait
  // (0: now). A window that outgrows its spot in the atlas moves there (atlas.js), and the DLL
  // aims clicks with the window table it last read, so a frame resizing non-stop could make clicks
  // into it land off target; held to a few changes a second, the table stays true nearly all the
  // time.
  function resizeGate(span = 250) {
    let last = -Infinity;
    return (now = Date.now()) => {
      const wait = Math.max(0, last + span - now);
      if (wait === 0) last = now;
      return wait;
    };
  }

  // The windows (in `wins` order) that `isWanted` says are open beyond the first `cap`: they are
  // shown as closed.
  function overCap(wins, isWanted, cap) {
    let n = 0;
    const over = [];
    for (const w of wins) {
      if (!isWanted(w)) continue;
      if (n < cap) n++; else over.push(w);
    }
    return over;
  }

  // Why plugin window `w` ({alias, fullId}) can't be defined beside `wins`, or "" if it can: its
  // alias is another window's name, or its full id is another window's saved key (a player's
  // `axidps.fight` must not share the built-in Fight's position and settings).
  function nameTaken(wins, w) {
    if (wins.some(x => x.id === w.alias)) return `the name ${w.alias} is taken`;
    if (wins.some(x => x.key === w.fullId)) return `${w.fullId} is taken`;
    return "";
  }

  // A frame's error count (developer mode's title bar badge): {count, last: the newest 5 messages}.
  // A `log` event with level "error" adds one; a frame (re)load ({type: "load"}) starts over.
  const BADGE_LAST = 5, BADGE_MSG = 200;
  function errorBadge(state, event) {
    const s = state && typeof state === "object" ? state : {count: 0, last: []};
    if (!event || event.type === "load") return {count: 0, last: []};
    if (event.type !== "log" || event.level !== "error") return s;
    const msg = String(event.msg == null ? "" : event.msg).slice(0, BADGE_MSG);
    return {count: s.count + 1, last: s.last.concat([msg]).slice(-BADGE_LAST)};
  }

  // The frame entry a message came from, by its event.source alone; null for anything else.
  function route(sourceMap, event) {
    if (!event || !event.source || !sourceMap) return null;
    return sourceMap.get(event.source) || null;
  }

  // ---- the page: frames for the enabled plugin windows -----------------------------------------

  // env (from ui.js): {hosted, test (?test: send debug reports), defineWindow(def), removeWindow(w), wins,
  //   saved(), ui, toHost(text), besideMeter(after, dy), posOf(w), save(), saveNow(), renderAll(), scheduleReport(),
  //   look(), feed(), isOpen(w), hubPage(fullId) (the element in the hub's Options tab that holds a hub
  //   window's frame; made once per fullId and never rebuilt), toast({plugin, text, kind}) (show a
  //   plugin's notice)}
  const host = {
    env: null,
    list: [],
    // The browser demo's own plugins (sampleTimer): kept through every list the preview server sends.
    demoExtra: [],
    want: [],
    entries: [],
    sources: new Map(),
    // When each plugin last sent a toast, sound or copy (notifyGate), and copies sent to the host.
    notifyAt: new Map(),
    copying: new Map(),
    channelAt: new Map(),
    tokens: new Map(),
    filing: new Map(),
    layering: new Map(),
    layerOps: new Map(),
    layerNames: new Map(),
    layerTimer: 0,
    layered: new Set(),

    init(env) {
      this.env = env;
      addEventListener("message", e => {
        const ent = route(this.sources, e);
        if (ent && accept(e.data)) this.handle(ent, e.data);
      });
      setInterval(() => this.pingAll(Date.now()), PING_MS);
      // Demo mode (no host): the preview server (`axidps plugin preview`) lists the plugins and
      // says when one changes.
      if (!env.hosted && typeof fetch === "function" && /^https?:$/.test(location.protocol)) {
        this.fetchList().then(ok => {
          if (!ok || typeof EventSource !== "function") return;
          const feed = new EventSource("/_events");
          feed.addEventListener("changed", e => {
            const id = String(e.data || "");
            this.fetchList().then(() => this.changed(id));
          });
          // The overlay page or the SDK itself changed: load it again (the URL keeps the demo's state).
          feed.addEventListener("reload", () => location.reload());
        });
      }
    },
    // The preview's plugin list, then its pack fonts (/_fonts.json, the same list the host sends to
    // axidps.packFonts after each scan; none from a preview without the route).
    fetchList() {
      return fetch("/plugins.json").then(r => r.ok ? r.json() : null).then(list => {
        if (!Array.isArray(list)) return false;
        this.setList(list);
        const fonts = () => fetch("/_fonts.json").then(r => r.ok ? r.json() : null).catch(() => null);
        return fonts().then(f => {
          if (this.env && typeof this.env.packFonts === "function") this.env.packFonts(Array.isArray(f) ? f : []);
          return true;
        });
      }).catch(() => false);
    },

    // The host's plugin list (axidps.plugins): define the windows of enabled plugins, remove those
    // of plugins that are gone or disabled.
    setList(list) {
      const base = Array.isArray(list) ? list.filter(p => !this.demoExtra.includes(p)) : [];
      this.list = this.env && !this.env.hosted ? base.concat(this.demoExtra) : base;
      this.turnOnPacks();
      this.refresh();
      this.cursorActsChanged();
    },
    // Every pack is on (packsToTurnOn): saved, and the host asked to serve them.
    turnOnPacks() {
      const env = this.env;
      if (!env || typeof env.saved !== "function") return;
      const saved = env.saved();
      const ids = packsToTurnOn(this.list, saved.plugins || {}, this.store);
      if (!ids.length) return;
      if (!saved.plugins || typeof saved.plugins !== "object") saved.plugins = {};
      for (const id of ids) saved.plugins[id] = {enabled: true, granted: grantsOf(this.list.find(x => x && x.id === id))};
      env.saveNow();
      env.toHost(JSON.stringify({plugins: "scan"}));
    },
    // The installed packs ({id: "cursors" | "themes"}, packKinds).
    packs() { return packKinds(this.list, this.store); },
    // The browser demo adds a plugin of its own (never with a host).
    addDemo(p) {
      if (!this.env || this.env.hosted || !p) return;
      this.demoExtra.push(p);
      this.setList(this.list);
    },
    refresh() {
      const env = this.env;
      if (!env) return;
      const saved = env.saved();
      const sp = saved.plugins || {};
      const on = p => framed(p, saved, env.hosted);
      this.want = validManifestWindows(this.list, on);
      // A plugin updated while running (a store update) gets its new files: its frames reload.
      const updated = new Set();
      for (const ent of this.entries.slice()) {
        const w = this.want.find(x => x.fullId === ent.fullId);
        if (!w || w.alias !== ent.alias || w.win.entry !== ent.win.entry || isHub(w.win) !== !!ent.hub) this.drop(ent);
        else {
          if (String(w.plugin.version || "") !== String(ent.plugin.version || "")) updated.add(w.plugin.id);
          ent.plugin = w.plugin; ent.win = w.win; this.applyOpts(ent);
        }
      }
      for (const id of updated) this.changed(id);
      this.sendHotkeys();
      for (const w of this.want) {
        if (this.entries.some(e => e.fullId === w.fullId)) continue;
        // In the browser demo the plugin being previewed starts open.
        if (!env.hosted && w.plugin.preview === true && !own(saved.open, w.fullId)) saved.open[w.fullId] = true;
        this.add(w);
      }
      env.renderAll();
      this.debug();
    },
    // The player's OK in the hub: enabled for exactly what the plugin asks for now. Disabling keeps
    // the grants and the windows' saved positions and settings. Either saves at once (the host
    // serves only enabled plugins, by the saved enables) and then asks the host to rescan.
    // Hosted, an enabled plugin's windows appear with the list the rescan sends back: framed
    // before the host has the save, their files would not be served yet.
    enable(id) { this.choose(id, true); },
    disable(id) { this.choose(id, false); },
    choose(id, enabled) {
      const env = this.env;
      const p = this.list.find(x => x && x.id === id);
      if (!env || !p || (enabled && p.error)) return;
      const saved = env.saved();
      if (!saved.plugins || typeof saved.plugins !== "object") saved.plugins = {};
      saved.plugins[id] = {enabled, granted: grantsOf(p)};
      env.saveNow();
      env.toHost(JSON.stringify({plugins: "scan"}));
      if (enabled && env.hosted) env.renderAll();
      else this.refresh();
    },
    // The Store tab (ui.js shows `this.store`, the host's last `axidps.store` payload).
    store: null,
    // Ids the player confirmed an uninstall for: their saved enable and settings go once the host
    // says they're gone, and stay if it refuses.
    uninstalling: null,
    // The host's `axidps.store` payload. Each pending uninstall is settled by its card: busy (still
    // working) or unchanged without an error waits; gone (no card, or neither installed nor the
    // player's) forgets the plugin; an error while it's still there was a refusal, so it's kept.
    setStore(payload) {
      this.store = payload && typeof payload === "object" ? payload : null;
      this.settleJobs();
      this.settleInstalls();
      this.cursorActsChanged();
      const env = this.env, pending = this.uninstalling;
      if (!env || !pending || !pending.size || !this.store || !Array.isArray(this.store.plugins)) return;
      let forgot = false;
      for (const id of [...pending]) {
        const c = this.store.plugins.find(x => x && x.id === id);
        if (c && c.busy === true) continue;
        if (!c || (!c.installed && !c.handInstalled)) {
          pending.delete(id);
          const saved = env.saved();
          if (saved.plugins && own(saved.plugins, id)) delete saved.plugins[id];
          for (const k of Object.keys(saved.cfg || {})) if (k.startsWith(id + "/")) delete saved.cfg[k];
          forgot = true;
          // The hub lets go of what it used from it (a pack's theme in use).
          if (typeof env.removed === "function") env.removed(id);
        } else if (c.error) pending.delete(id);
      }
      if (forgot) env.saveNow();
    },
    // Installs, updates and replaces the player clicked, by id: {verb, title, seen}. Settled once the
    // card has been busy and is not any more; an error then is this job's, so the player is told why
    // (env.notice). An error from an earlier try, on a payload sent before the host took the job,
    // says nothing.
    jobs: null,
    settleJobs() {
      const env = this.env, jobs = this.jobs;
      if (!env || !jobs || !jobs.size || !this.store || !Array.isArray(this.store.plugins)) return;
      for (const [id, j] of [...jobs]) {
        const c = this.store.plugins.find(x => x && x.id === id);
        if (!c) { jobs.delete(id); continue; }
        if (c.busy === true) { j.seen = true; continue; }
        if (!j.seen) continue;
        jobs.delete(id);
        if (c.error && typeof env.notice === "function")
          env.notice(`Couldn't ${j.verb} ${j.title}. ${String(c.error).slice(0, 200)}`);
      }
    },
    // Ids whose Install saved an enable: kept once the card says installed, forgotten if the
    // install fails (an error while it is still not installed).
    installing: null,
    settleInstalls() {
      const env = this.env, pending = this.installing;
      if (!env || !pending || !pending.size || !this.store || !Array.isArray(this.store.plugins)) return;
      let forgot = false;
      for (const id of [...pending]) {
        const c = this.store.plugins.find(x => x && x.id === id);
        if (c && c.busy === true) continue;
        if (c && c.installed) { pending.delete(id); continue; }
        if (!c || c.error) {
          pending.delete(id);
          const saved = env.saved();
          if (saved.plugins && own(saved.plugins, id)) { delete saved.plugins[id]; forgot = true; }
        }
      }
      if (forgot) env.saveNow();
    },
    storeOpen() { if (this.env) this.env.toHost(JSON.stringify({store: "open"})); },
    storeRefresh() { if (this.env) this.env.toHost(JSON.stringify({store: "refresh"})); },
    // A Store card's button. Replace and Uninstall ask first (env.confirm(text, ok label, onYes));
    // the host refuses anything else that would touch a folder the player added.
    storeAct(id, act) {
      const env = this.env;
      // Every listed row, whatever the section: cards alone are Plugins, so packs were never found.
      const m = storeModel(this.store, "", this.list).listed.find(c => c.id === id);
      if (!env || !m || m.busy) return;
      const go = what => {
        if (!this.jobs) this.jobs = new Map();
        this.jobs.set(id, {verb: what === "update" ? "update" : "install", title: m.title, seen: false});
        env.toHost(JSON.stringify({store: {[what]: id}}));
      };
      // The card showed what the plugin asks for, so Install (or Update of a plugin that is on) is
      // the player's OK for exactly that: saved before it goes out, so the host serves it once it
      // lands. A manifest asking for more than the card showed still stays off (isEnabled).
      const grant = on => {
        const card = this.store.plugins.find(x => x && x.id === id);
        const saved = env.saved();
        if (!saved.plugins || typeof saved.plugins !== "object") saved.plugins = {};
        const was = own(saved.plugins, id) ? saved.plugins[id] : null;
        if (!on && !(was && was.enabled === true)) return;
        const kept = !on && Array.isArray(was.granted) ? was.granted : [];
        saved.plugins[id] = {enabled: true, granted: [...new Set(kept.concat(grantsOf(card)))]};
        env.saveNow();
      };
      if (act === "install" && m.action === "install") {
        grant(true);
        if (!this.installing) this.installing = new Set();
        this.installing.add(id);
        go("install");
      }
      else if (act === "update" && m.action === "update") { grant(false); go("update"); }
      else if (act === "replace" && m.action === "replace") {
        env.confirm(`Replace the plugin you added yourself with the store version of ${m.title}? ` +
          "Your copy is kept in the store's replaced folder.", "Replace", () => go("replace"));
      } else if (act === "uninstall" && ["installed", "update", "revoked"].includes(m.action)) {
        const out = del => {
          if (!this.uninstalling) this.uninstalling = new Set();
          this.uninstalling.add(id);
          env.toHost(JSON.stringify({store: del ? {uninstall: id, deleteFiles: true} : {uninstall: id}}));
        };
        // A pack: Remove, and what goes with it.
        const c = m.contents || {}, nt = Array.isArray(c.themes) ? c.themes.length : 0;
        const brings = [c.cursors > 0 ? "cursors" : "", nt > 1 ? "themes" : nt === 1 ? "theme" : ""].filter(Boolean);
        const ask = m.noCode ? `Remove ${m.title}? Its ${brings.join(" and ") || "files"} ${brings.length === 1 && brings[0] === "theme" ? "goes" : "go"} with it.`
          : `Uninstall ${m.title}? Its windows and settings go with it.`;
        env.confirm(ask, m.noCode ? "Remove" : "Uninstall", () => {
          // The card shows Working... from this click until the host's own answer.
          const card = this.store && Array.isArray(this.store.plugins) ? this.store.plugins.find(x => x && x.id === id) : null;
          if (card) card.busy = true;
          env.renderAll();
          const unbusy = () => {
            const c = this.store && Array.isArray(this.store.plugins) ? this.store.plugins.find(x => x && x.id === id) : null;
            if (c) c.busy = false;
            env.renderAll();
          };
          // The files folder's size is asked for now, so it is what is there at this moment.
          if (!this.sizing) this.sizing = new Map();
          this.sizing.set(id, size => {
            if (size === null) { out(false); return; }
            env.confirm(`Also delete its files (${fileSize(size)})?`, "Delete files", () => out(true), () => out(false), "Keep files", unbusy);
          });
          env.toHost(JSON.stringify({store: {filesSize: id}}));
        });
      }
    },
    // Pending files-size asks, by plugin id; the host answers with {id, size} (null: no folder).
    sizing: null,
    storeFilesSize(r) {
      const then = r && typeof r.id === "string" && this.sizing ? this.sizing.get(r.id) : null;
      if (!then) return;
      this.sizing.delete(r.id);
      then(Number.isFinite(r.size) && r.size >= 0 ? r.size : null);
    },
    // The hub card's Reload (developer mode): rescan, then reload the plugin's frames.
    reload(id) {
      if (!this.env || !this.list.some(x => x && x.id === id)) return;
      this.env.toHost(JSON.stringify({plugins: "scan"}));
      this.changed(id);
    },
    // A window asking (window.toggle) for another of its plugin's windows: opened beside it, or
    // closed when it is open from the same window with the same data, as a player click opens
    // Details. The opened window hears why (`opened`), and {from: null, data: null} once closed.
    // One of the plugin's hub pages instead: the hub opens on the plugin's page (`data` unused).
    toggleBeside(ent, id, data) {
      const env = this.env;
      const page = this.entries.find(e => e.hub && e.plugin.id === ent.plugin.id && e.win.id === id);
      if (page) {
        if (!ent.hub && ent.w && env.openPage) env.openPage(String(ent.plugin.id));
        return;
      }
      const t =this.entries.find(e => e !== ent && !e.hub && e.w && e.plugin.id === ent.plugin.id && e.win.id === id);
      if (!t || ent.hub || !ent.w) return;
      const key = JSON.stringify(data);
      if (env.isOpen(t.w) && t.beside && t.beside.from === ent.win.id && t.beside.key === key) {
        this.letGo(t);
        env.setOpen(t.w, false);
        return;
      }
      const was = t.beside || null, pos = env.saved().pos;
      const had = pos && own(pos, t.fullId) ? pos[t.fullId] : undefined;
      t.beside = {from: ent.win.id, fullId: ent.fullId, data, key};
      if (had !== undefined) delete pos[t.fullId];
      if (!env.isOpen(t.w)) env.setOpen(t.w, true);
      if (!env.isOpen(t.w)) {
        // Refused (the window cap): as it was.
        t.beside = was;
        if (had !== undefined) pos[t.fullId] = had;
        return;
      }
      if (had !== undefined) env.save();
      if (t.hello) this.post(t, "opened", {from: ent.win.id, data});
      env.renderAll();
    },
    // A window opened beside another is let go (its asker's second click, window.close, or the
    // player closing it by hand): it forgets its asker, so opened again by hand it goes to its
    // own spot, and it hears {from: null, data: null}.
    letGo(ent) {
      if (!ent || !ent.beside) return;
      ent.beside = null;
      if (ent.hello) this.post(ent, "opened", {from: null, data: null});
    },
    srcOf(w) {
      const path = w.win.entry.split("/").map(encodeURIComponent).join("/");
      // A demo plugin (addDemo) loads from the page's own folder.
      if (!this.env.hosted && typeof w.plugin.demoBase === "string") return w.plugin.demoBase + path;
      return this.env.hosted ? `axidps-plugin://${w.plugin.id}/${path}` : `/plugins/${w.plugin.id}/${path}`;
    },
    // Default spot: beside-meter windows chain right of Support in list order; below-meter ones
    // sit under the meter (as Timeline does).
    // The open window that opened `ent` beside it (window.toggle), or null.
    besideOf(ent) {
      const env = this.env;
      return (ent.beside && this.entries.find(e => e.fullId === ent.beside.fullId && e.w && env.isOpen(e.w))) || null;
    },
    at(ent) {
      const env = this.env;
      const asker = () => this.besideOf(ent);
      const base = this.defaultAt(ent);
      return (sc, el) => {
        // Windows that opened each other (or a longer ring): the one asked again keeps its own spot.
        const a = placing.has(ent) ? null : asker();
        if (!a) return base(sc, el);
        placing.add(ent);
        try { return env.besideWin(a.w, ent.w, sc); } finally { placing.delete(ent); }
      };
    },
    defaultAt(ent) {
      const env = this.env;
      if (ent.win.place === "below-meter") {
        return ([sw, sh]) => {
          const m = env.wins.find(v => v.id === "meter"), [mx, my] = env.posOf(m);
          return [Math.max(0, Math.min(mx, sw - 430)), Math.max(0, Math.min(my + m.el.offsetHeight + 6, sh - 200))];
        };
      }
      return () => {
        const before = [];
        for (const w of this.want) {
          if (w.fullId === ent.fullId) break;
          if (w.win.place !== "below-meter" && w.win.popup !== true) before.push(w.alias);
        }
        return env.besideMeter(["support"].concat(before), 0);
      };
    },
    add(w) {
      const env = this.env;
      const hub = isHub(w.win);
      const taken = !hub && nameTaken(env.wins, w);
      if (taken) {
        console.warn(`plugin window ${w.fullId}: ${taken}; not shown`);
        return;
      }
      const ent = {plugin: w.plugin, win: w.win, fullId: w.fullId, alias: w.alias, src: this.srcOf(w),
        frame: null, cw: null, w: null, size: DEFAULT_SIZE.slice(), hello: false, helloAt: 0,
        seen: Date.now(), n: 0, stalled: false, status: {text: "", live: false}, gate: logGate(), dropped: 0,
        sizeGate: resizeGate(), wantSize: null, sizeTimer: 0,
        badge: errorBadge(null, {type: "load"})};
      const title = String(w.win.title || w.plugin.name || w.plugin.id).slice(0, MAX_TEXT);
      const glyph = ICONS.includes(w.win.icon) ? w.win.icon : "plug";
      ent.title = title;
      if (hub) {
        // A hub page: its frame lives in a holder in the hub's Options tab (env.hubPage), which
        // is never rebuilt, so it keeps running while the hub is closed. No window, no bar.
        ent.hub = true;
        // No height yet (CSS fills the page), so the plugin's first resize always applies.
        ent.size = [0, 0];
        this.mount(ent, {body: env.hubPage(w.fullId)});
        this.entries.push(ent);
        this.syncCombatFlag();
        this.debug();
        return;
      }
      ent.w = env.defineWindow({
        id: w.alias, key: w.fullId, title, plugin: true, open: w.win.open === true,
        // Starts set to Only in WvW (the manifest's `wvw`), until the player switches it.
        wvw: w.win.wvw === true && w.win.popup !== true,
        blurb: [title, String(w.win.description || "").slice(0, MAX_TEXT), glyph],
        // A pop-up: no title bar, at popupAt (centred, above the game's death-screen buttons)
        // unless it placed itself (window.place), shown by its plugin and passed through by
        // clicks (FLAG_PASS).
        ...(w.win.popup === true ? {popup: true, bare: true, fixed: true} : {}),
        // It draws player rows (manifest "rows": true): its page has Rows before scroll and Compact rows.
        rows: w.win.rows === true,
        at: w.win.popup === true ? (sz, el) => popupPlaced(ent.popPos, sz, el) : this.at(ent),
        beside: () => !!this.besideOf(ent),
        closed: () => this.letGo(ent),
        mount: win => this.mount(ent, win),
      });
      this.applyOpts(ent);
      // Sideloaded: the whole window is marked (index.html .win.dev), not only its title bar.
      if (sideloaded(w.plugin) && ent.w.el && ent.w.el.classList) ent.w.el.classList.toggle("dev", true);
      const label = trustLabel(w.plugin);
      if (label) {
        const b = ent.w.el.querySelector(".bar b");
        if (b) b.dataset.tip = `${String(w.plugin.name || w.plugin.id).slice(0, MAX_TEXT)} · ${label}`;
        // A developer pass: say so on the window itself, not only in the hub.
        const bar = ent.w.bar || ent.w.el.querySelector(".bar");
        if (label === "DEV" && bar && typeof bar.querySelector === "function" && !bar.querySelector(".badge.dev")) {
          // In a zero-width slot after the title (index.html .devslot): it never widens the window.
          const slot = document.createElement("span");
          slot.className = "devslot";
          const d = document.createElement("span");
          d.className = "badge dev";
          d.textContent = "DEV";
          d.dataset.tip = "sideloaded with a developer pass: not a store build";
          slot.appendChild(d);
          if (b && b.nextSibling) bar.insertBefore(slot, b.nextSibling); else bar.appendChild(slot);
        }
      }
      this.entries.push(ent);
      this.syncCombatFlag();
      this.debug();
    },
    // The window's stored settings, with each declared setting's default under them.
    settingsOf(ent) {
      const cfg = this.env.saved().cfg;
      const mine = own(cfg, ent.fullId) && cfg[ent.fullId] && typeof cfg[ent.fullId] === "object" ? cfg[ent.fullId] : {};
      return Object.assign(settingValues(settingsModel(ent.win), {}), mine);
    },
    // A change from the hub's settings panel: merged into the window's store, saved, and the
    // whole store sent to the frame. False, with nothing changed, if it doesn't fit.
    setSetting(fullId, key, value) {
      const ent = this.entries.find(e => e.fullId === fullId);
      const field = ent && settingsModel(ent.win).find(f => f.key === key);
      const fit = field ? fitSetting(field, value) : {ok: false};
      if (!fit.ok) return false;
      const saved = this.env.saved();
      if (!saved.cfg || typeof saved.cfg !== "object") saved.cfg = {};
      const cur = own(saved.cfg, fullId) ? saved.cfg[fullId] : null;
      saved.cfg[fullId] = Object.assign({}, cur && typeof cur === "object" && !Array.isArray(cur) ? cur : {},
        {[key]: fit.value});
      this.env.save();
      if (ent.hello) this.post(ent, "settings", {value: this.settingsOf(ent)});
      return true;
    },
    // The host's own window options (title bar, transparent background), kept in saved.pwin,
    // which no frame ever sees.
    setWindowOpt(fullId, name, on) {
      const ent = this.entries.find(e => e.fullId === fullId);
      if (!ent || (name !== "bar" && name !== "clear") || typeof on !== "boolean") return false;
      const saved = this.env.saved();
      if (!saved.pwin || typeof saved.pwin !== "object") saved.pwin = {};
      saved.pwin[fullId] = Object.assign(windowOpts(saved, fullId), {[name]: on});
      this.env.save();
      this.applyOpts(ent);
      this.env.scheduleReport();
      return true;
    },
    applyOpts(ent) {
      const o = windowOpts(this.env.saved(), ent.fullId);
      if (!ent.w) return;
      const cl = ent.w.el && ent.w.el.classList;
      if (cl) { cl.toggle("nobar", !o.bar); cl.toggle("clear", o.clear); }
      ent.w.clear = o.clear;
      if (ent.hello) this.postFrame(ent);
    },
    // What the frame sits in: a see-through window (clear) or a hub page (page). The SDK marks its
    // body with them, so text stays readable straight over the game.
    // fixW / fixH: its width or height is fixed on its window page, so the SDK stops fitting the
    // body to the content that way.
    postFrame(ent) {
      const clear = !ent.hub && windowOpts(this.env.saved(), ent.fullId).clear === true;
      const fix = this.fixedOf(ent);
      const fixW = fix.w > 0, fixH = fix.h > 0;
      const key = [clear, !!ent.hub, fixW, fixH].join(",");
      if (key === ent.frameSent) return;
      ent.frameSent = key;
      this.post(ent, "frame", {clear, page: !!ent.hub, fixW, fixH});
    },
    // The window's fixed width and height (ui.js fixedSize; 0 for Auto). A hub page has none.
    fixedOf(ent) {
      const f = !ent.hub && this.env && typeof this.env.fixedSize === "function" ? this.env.fixedSize(ent.fullId) : null;
      return {w: f && f.w > 0 ? f.w : 0, h: f && f.h > 0 ? f.h : 0};
    },
    // The look for this frame: the page's, with its window's own rows and compact.
    lookOf(ent, l) {
      return lookFor(l, this.env && typeof this.env.winLook === "function" ? this.env.winLook(ent.fullId) : null);
    },
    // Apply the window's size now: what the plugin last asked for (nat), with any fixed axis over it.
    refit(ent) {
      if (ent.hub || !ent.frame) return;
      const s = frameSize(ent.nat || ent.size, this.fixedOf(ent));
      if (ent.hello) this.postFrame(ent);
      // Against ent.size, never the style read back: CSSOM rounds a fractional width, so that would
      // never match and every render would rewrite it (and re-render a window beside its asker).
      if (s[0] === ent.size[0] && s[1] === ent.size[1]) return;
      ent.size = s;
      ent.frame.style.width = s[0] + "px"; ent.frame.style.height = s[1] + "px";
      // Beside its asker, its spot depends on its size (kept on screen): place it again.
      if (this.besideOf(ent)) this.env.renderAll();
      this.env.scheduleReport();
    },
    mount(ent, win) {
      const f = document.createElement("iframe");
      f.setAttribute("sandbox", "allow-scripts");
      f.className = "plugin";
      // A hub page's frame is as wide as the page and fills it until the plugin asks for a height.
      f.style.width = ent.hub ? "100%" : ent.size[0] + "px";
      f.style.height = ent.hub ? "" : ent.size[1] + "px";
      f.style.pointerEvents = this.env.ui.editing ? "none" : "";
      f.src = ent.src;
      win.body.appendChild(f);
      ent.frame = f;
      ent.cw = f.contentWindow;
      if (ent.cw) this.sources.set(ent.cw, ent);
    },
    drop(ent) {
      if (this.typing === ent) this.endTyping(false);
      if (ent.cw) this.sources.delete(ent.cw);
      clearTimeout(ent.popTimer);
      // The plugin's last window is gone (disabled or removed): its rules go too.
      if (this.textures && !this.entries.some(e => e !== ent && e.plugin.id === ent.plugin.id)) {
        this.setTextures(ent.plugin.id, []);
      }
      if (!this.entries.some(e => e !== ent && e.plugin.id === ent.plugin.id)) {
        for (const [g, f] of this.layering) if (f.ent.plugin.id === ent.plugin.id) this.layering.delete(g);
        for (const [k, q] of [...this.layerOps]) if (q.plugin === ent.plugin.id) this.layerOps.delete(k);
        this.layerNames.delete(ent.plugin.id);
        if (this.layered.delete(ent.plugin.id)) this.env.toHost(JSON.stringify({layer: {op: "drop", plugin: ent.plugin.id}}));
      }
      if (this.world && this.world[ent.plugin.id] && !this.entries.some(e => e !== ent && e.plugin.id === ent.plugin.id)) {
        this.setWorld(ent.plugin.id, []);
      }
      if (this.outlineOwner === ent.plugin.id && !this.entries.some(e => e !== ent && e.plugin.id === ent.plugin.id)) {
        this.setOutline(ent.plugin.id, null);
      }
      // The Cursors plugin is off: the game's own cursors again.
      if (this.cursorsOwner === ent.plugin.id && !this.entries.some(e => e !== ent && e.plugin.id === ent.plugin.id)) {
        this.cursorsOwner = null;
        this.env.toHost(JSON.stringify({cursors: {pick: {set: "game", colour: null, size: 48}}}));
      }
      if (ent.w) this.env.removeWindow(ent.w);
      if (ent.hub && ent.frame && ent.frame.parentNode) ent.frame.parentNode.removeChild(ent.frame);
      const i = this.entries.indexOf(ent);
      if (i >= 0) this.entries.splice(i, 1);
      this.syncCombatFlag();
      this.debug();
    },
    // Whether the page whose field has focus is still on screen (its hub page shown).
    typingShown() {
      const f = this.typing && this.typing.frame;
      return !!f && f.isConnected !== false && f.offsetParent !== null;
    },
    // A key for the hub page whose text field has focus (true: it took it).
    key(k) {
      if (!this.typing) return false;
      this.post(this.typing, "key", {key: k});
      return true;
    },
    // Typing ends on axidps's side (the hub closed, a click outside it, another field took the
    // keys): the page's field loses focus. `tell`: tell the page too (false: it is going away).
    endTyping(tell = true) {
      const ent = this.typing;
      if (!ent) return;
      this.typing = null;
      if (tell) this.post(ent, "unfocus");
      if (this.env && this.env.typing) this.env.typing(false);
    },
    post(ent, type, body) {
      try {
        ent.cw.postMessage(Object.assign({axidps: API, type}, body || {}), "*");
      } catch (e) { /* frame gone */ }
    },
    // Whether a plugin may read the players around you (the feed's `around`).
    hasPlayers(ent) { return Array.isArray(ent.plugin.permissions) && ent.plugin.permissions.includes("enemies"); },
    // Whether a plugin may read combat events (core's combat feed).
    hasCombat(ent) { return Array.isArray(ent.plugin.permissions) && ent.plugin.permissions.includes("combat"); },
    // Core keeps its combat feed only while a `combat` plugin runs (ui.json `combat_feed`), and
    // squad positions only while a plugin with `position` and `squad` runs (`position_feed`).
    syncCombatFlag() {
      const env = this.env;
      if (!env || typeof env.saved !== "function") return;
      const want = {combat_feed: this.entries.some(e => this.hasCombat(e)),
        position_feed: this.entries.some(e => (this.hasPosition(e) || this.hasWorld(e)) && this.hasSquad(e))};
      const saved = env.saved();
      let changed = false;
      for (const k of Object.keys(want)) {
        if (!!saved[k] !== want[k]) { saved[k] = want[k]; changed = true; }
      }
      if (changed && typeof env.save === "function") env.save();
    },
    // Whether a plugin may read your position and camera.
    hasPosition(ent) { return Array.isArray(ent.plugin.permissions) && ent.plugin.permissions.includes("position"); },
    // The `position` message for a frame: your pose (the DLL's, from MumbleLink), plus your
    // squad mates' and the squad markers' positions (core's) only with `squad` too.
    positionFor(ent) {
      const pose = this.lastPose;
      if (!pose) return null;
      const out = Object.assign({}, pose);
      if (this.hasSquad(ent)) {
        const sp = this.lastPositions;
        out.squad = sp && Array.isArray(sp.squad) ? sp.squad : [];
        out.markers = sp && Array.isArray(sp.markers) ? sp.markers : [];
      }
      return out;
    },
    postPositions() {
      for (const ent of this.entries) {
        if (!ent.hello || !this.hasPosition(ent)) continue;
        if (this.fed(ent)) this.post(ent, "position", {position: this.positionFor(ent)});
        else ent.positionStale = true;
      }
    },
    // The player's pose from the host (axidps.pose), up to 20 a second.
    pose(p) {
      if (!p || typeof p !== "object") return;
      this.lastPose = p;
      this.postPositions();
    },
    // Plugin hotkeys. The bindings of the plugins that run, for the hub's Hotkeys page.
    bindings() {
      const env = this.env;
      if (!env) return {rows: [], byKey: {}};
      const saved = env.saved();
      return hotkeyBindings(this.list, saved, p => framed(p, saved, env.hosted));
    },
    // Tell the host the keys to watch for, the ones the game gets too (`pass`), and whether the hub
    // waits for a key, when that changes; and axidps's own keys (`ownKeys`: a key name each, "" for none) when they change.
    sendHotkeys() {
      if (!this.env) return;
      const b = this.bindings();
      const keys = Object.keys(b.byKey).filter(k => !b.byKey[k].own);
      const msg = JSON.stringify({hotkeys: {keys, pass: keys.filter(k => b.byKey[k].pass), capture: !!this.binding}});
      // The host starts with none: no need to say so.
      if (msg !== (this.sentHotkeys || NO_HOTKEYS)) {
        this.sentHotkeys = msg;
        this.env.toHost(msg);
      }
      const ownKeys = {};
      for (const r of b.rows) if (r.own) ownKeys[r.id] = r.key;
      const om = JSON.stringify({ownKeys});
      if (om !== (this.sentOwnKeys || OWN_DEFAULT)) {
        this.sentOwnKeys = om;
        this.env.toHost(om);
      }
    },
    // The DLL saw a plugin hotkey (axidps.hotkey): its plugin's windows get a `hotkey` event.
    hotkey(name) {
      const b = typeof name === "string" && own(this.bindings().byKey, name) ? this.bindings().byKey[name] : null;
      if (!b || b.own) return;
      for (const ent of this.entries) {
        if (ent.hello && ent.plugin.id === b.plugin) this.post(ent, "hotkey", {hotkey: {id: b.id}});
      }
    },
    // The hub waits for the key to bind to hotkey fullId (null: stop waiting). It stops by itself
    // after a while, so a forgotten wait doesn't keep taking a key from the game.
    bindStart(fullId) {
      this.binding = typeof fullId === "string" && fullId ? fullId : null;
      clearTimeout(this.bindTimer);
      if (this.binding) this.bindTimer = setTimeout(() => this.bindStart(null), BIND_MS);
      this.sendHotkeys();
      if (this.env) this.env.renderAll();
    },
    // The key pressed while the hub waited (axidps.hotkeySet; null for Esc): bound, and taken off
    // any other hotkey that had it. Delete or Backspace on its own clears the hotkey instead (the
    // hub's own key keeps one). What happened, for the hub to say: {taken: the hotkey that lost the
    // key, key}, {hubKey: key} when the key opens the hub, {keep: true} when the hub's key can't be
    // cleared; null otherwise.
    hotkeySet(name) {
      const id = this.binding;
      if (!id) return null;
      let said = null;
      if (name === "Delete" || name === "Backspace") {
        if (id === HUB_HOTKEY) said = {keep: true};
        else this.bind(id, "");
      } else if (typeof name === "string" && name) {
        const rows = this.bindings().rows;
        const hub = rows.find(r => r.fullId === HUB_HOTKEY);
        const had = rows.find(r => r.key === name && r.fullId !== id);
        if (id !== HUB_HOTKEY && hub && hub.key === name) said = {hubKey: name};
        else if (had) said = {taken: had.name, key: name};
        this.bind(id, name);
      }
      this.bindStart(null);
      return said;
    },
    // Put hotkey fullId on key name ("" for none), and save. The hub's key is never left without
    // one (nor taken by another hotkey): with the axidps button closed it is the only way in.
    bind(fullId, name) {
      const env = this.env;
      if (!env) return;
      const saved = env.saved();
      const was = this.bindings();
      const hub = was.rows.find(r => r.fullId === HUB_HOTKEY);
      if (fullId === HUB_HOTKEY ? !name : !!name && hub && hub.key === name) return;
      if (!saved.hotkeys || typeof saved.hotkeys !== "object") saved.hotkeys = {};
      if (name) {
        // Whoever had the key loses it, and keeps losing it after a restart (not back to a default).
        for (const r of was.rows) if (r.key === name && r.fullId !== fullId) saved.hotkeys[r.fullId] = "";
      }
      saved.hotkeys[fullId] = name;
      env.save();
      this.sendHotkeys();
      env.renderAll();
    },
    // A plugin may send another channel message now: at most CHANNEL_RATE in any second.
    channelGate(id, now) {
      const times = (this.channelAt.get(id) || []).filter(t => now - t < 1000);
      if (times.length >= CHANNEL_RATE) { this.channelAt.set(id, times); return false; }
      times.push(now);
      this.channelAt.set(id, times);
      return true;
    },
    // The host's answer to a token ask (axidps.gw2token): {token, permissions, expires} or null.
    gw2token(g, token, error) {
      const t = this.tokens.get(g);
      if (!t) return;
      this.tokens.delete(g);
      this.post(t.ent, "gw2token", {n: t.n, token: token && typeof token === "object" ? token : null,
        error: typeof error === "string" ? error : null});
    },
    // The host's answer to a files ask (axidps.files): the result, or the error.
    files(g, result, error) {
      const f = this.filing.get(g);
      if (!f) return;
      this.filing.delete(g);
      if (typeof error === "string") this.post(f.ent, "files", {n: f.n, error});
      else this.post(f.ent, "files", {n: f.n, ok: result === undefined ? null : result});
    },
    // Pending hide/show/clear per layer, by plugin and name: {plugin, name, clear, hide, show}.
    // A later show of an id cancels a pending hide of it and the other way round; a clear
    // supersedes what is pending for the layer.
    queueLayerOp(plugin, name, op, ids) {
      const key = plugin + "\0" + name;
      let q = this.layerOps.get(key);
      if (!q) this.layerOps.set(key, q = {plugin, name, clear: false, hide: new Set(), show: new Set()});
      if (op === "clear") { q.clear = true; q.hide.clear(); q.show.clear(); }
      else {
        const [add, drop] = op === "hide" ? [q.hide, q.show] : [q.show, q.hide];
        for (const i of ids) {
          drop.delete(i);
          if (add.size < MAX_LAYER_OP_IDS || add.has(i)) add.add(i);
        }
      }
      if (!this.layerTimer) this.layerTimer = setTimeout(() => this.flushLayerOps(), 16);
    },
    // Send the pending hide/show/clear (of one layer, or of all): a clear, then one message per op.
    flushLayerOps(plugin, name) {
      if (plugin === undefined) { clearTimeout(this.layerTimer); this.layerTimer = 0; }
      for (const [key, q] of [...this.layerOps]) {
        if (plugin !== undefined && (q.plugin !== plugin || q.name !== name)) continue;
        this.layerOps.delete(key);
        const send = o => this.env.toHost(JSON.stringify({layer: Object.assign({plugin: q.plugin, name: q.name}, o)}));
        if (q.clear) send({op: "clear"});
        for (const op of ["hide", "show"]) {
          const ids = [...q[op]];
          for (let i = 0; i < ids.length; i += 16384) send({op, ids: ids.slice(i, i + 16384)});
        }
      }
    },
    // The host's answer to a layer set (axidps.layer): the result, or the error.
    layer(g, result, error) {
      const f = this.layering.get(g);
      if (!f) return;
      this.layering.delete(g);
      if (typeof error === "string") this.post(f.ent, "layer", {n: f.n, error});
      else this.post(f.ent, "layer", {n: f.n, ok: result === undefined ? null : result});
    },
    // A download's progress (axidps.filesProgress).
    filesProgress(g, got, total) {
      const f = this.filing.get(g);
      if (f) this.post(f.ent, "files", {n: f.n, progress: [got, Number.isFinite(total) ? total : null]});
    },
    // The host's answer to a copy (axidps.copied): ok when the text is on the clipboard.
    copied(g, ok) {
      const c = this.copying.get(g);
      if (!c) return;
      this.copying.delete(g);
      this.post(c.ent, "copied", {n: c.n, ok: ok === true});
    },
    // Whether the DLL in the game watches for plugin hotkeys (axidps.hotkeysCan).
    hotkeysCan(can) { this.canHotkeys = can === true; if (this.env) this.env.renderAll(); },
    // Whether it takes axidps's own keys from the hub (axidps.ownKeysCan); older ones keep
    // Alt+Shift+M, H and L.
    ownKeysCan(can) { this.canOwnKeys = can === true; if (this.env) this.env.renderAll(); },
    // Whether a plugin may know what the game is doing (map, mode, combat; no positions).
    hasGame(ent) { return Array.isArray(ent.plugin.permissions) && ent.plugin.permissions.includes("game"); },
    // What the game is doing, from the host (axidps.game): sent on each change.
    game(g) {
      if (!g || typeof g !== "object" || Array.isArray(g)) return;
      const key = JSON.stringify(g);
      if (key === this.lastGameKey) return;
      this.lastGameKey = key;
      this.lastGame = g;
      for (const ent of this.entries) {
        if (!ent.hello || !this.hasGame(ent)) continue;
        if (this.fed(ent)) this.post(ent, "game", {game: g});
        else ent.gameStale = true;
      }
    },
    // Whether a plugin may read your build (gear, traits, skills).
    hasBuild(ent) { return Array.isArray(ent.plugin.permissions) && ent.plugin.permissions.includes("build"); },
    // The player's build from the host (axidps.build): an object in GW2 API names, or null without
    // a character. The host sends each change once; build frames hear only real changes.
    build(b) {
      const value = b && typeof b === "object" && !Array.isArray(b) ? b : null;
      const key = JSON.stringify(value);
      if (key === this.lastBuildKey) return;
      this.lastBuildKey = key;
      this.lastBuild = value;
      for (const ent of this.entries) {
        if (!ent.hello || !this.hasBuild(ent)) continue;
        if (this.fed(ent)) this.post(ent, "build", {build: value});
        else ent.buildStale = true;
      }
    },
    // Core's combat feed, as the host read it: each event once, by `seq`, to every `combat`
    // frame that answers and has an on("combat") handler (open or not: it is a stream, not a
    // state to catch up on). A plugin's other windows (a Last death list) don't get batches they
    // would only throw away: each one is a copy of up to thousands of events. A batch
    // with nothing new posts nothing; `missed` counts events that left core's window unseen.
    combat(file) {
      if (!file || typeof file !== "object" || !Array.isArray(file.events)) return;
      const seen = this.combatSeen;
      const fresh = !seen || seen.run !== file.run;
      const after = fresh ? 0 : seen.seq;
      const events = file.events.filter(e => e && typeof e.seq === "number" && e.seq > after);
      const lastSeq = typeof file.last === "number" ? file.last : after;
      const first = events.length ? events[0].seq : 0;
      const missed = !fresh && first > after + 1 ? first - after - 1 : 0;
      this.combatSeen = {run: file.run, seq: Math.max(after, lastSeq)};
      if (!events.length) return;
      const batch = {events, agents: file.agents || {}, skills: file.skills || {}, missed};
      for (const ent of this.entries) {
        if (ent.hello && !ent.stalled && this.hasCombat(ent) && ent.listens && ent.listens.has("combat")) this.post(ent, "combat", {batch});
      }
    },
    // Whether a plugin may read your squad or party (the feed's `squad`).
    hasSquad(ent) { return Array.isArray(ent.plugin.permissions) && ent.plugin.permissions.includes("squad"); },
    // Whether a plugin may read the logs core saved (the feed's `logs`, and `_logs/` files).
    hasLogs(ent) { return Array.isArray(ent.plugin.permissions) && ent.plugin.permissions.includes("logs"); },
    // A feed as four messages' payloads: `fight` is the feed without `around`, `squad` and
    // `logs` (what a `fight` plugin may see), `players` is the `around` object, `squad` the
    // `squad` one and `logs` the saved logs without their paths on disk. Each is null when
    // there is none. `log_dir` (the log folder's path on disk) is the hub's alone.
    split(feed) {
      if (!feed || typeof feed !== "object") return {fight: null, players: null, squad: null, logs: null, positions: null, wvw: null};
      const {around, squad, logs, positions, wvw, log_dir, ...fight} = feed;
      const list = Array.isArray(logs) ? logs.filter(l => l && typeof l === "object")
        .map(({path, ...l}) => l) : null;
      return {fight, players: around === undefined ? null : around, squad: squad === undefined ? null : squad,
        logs: list, positions: positions && typeof positions === "object" ? positions : null,
        wvw: wvw && typeof wvw === "object" && !Array.isArray(wvw) ? wvw : null};
    },
    // The `wvw` object a plugin gets: other teams' slotted upgrades (`tactics` on objectives
    // your team doesn't own) only with `enemies`.
    wvwFor(ent, wvw) {
      if (!wvw || this.hasPlayers(ent) || !Array.isArray(wvw.objectives)) return wvw;
      const mine = wvw.you && wvw.you.team;
      return Object.assign({}, wvw, {objectives: wvw.objectives.map(o => {
        if (!o || typeof o !== "object" || !("tactics" in o) || (mine != null && o.team === mine)) return o;
        const {tactics, ...rest} = o;
        return rest;
      })});
    },
    // Whether a plugin may read WvW objective owners and flips (the feed's `wvw`).
    hasWvw(ent) { return Array.isArray(ent.plugin.permissions) && ent.plugin.permissions.includes("wvw"); },
    hasFight(ent) {
      const p = ent.plugin.permissions;
      return Array.isArray(p) && (p.includes("fight") || p.includes("fight-live"));
    },
    // Whether a plugin gets the fight feed as it happens: built-in plugins, and ones with the
    // deeper `fight-live` (a plugin only loads once its trust grants its deeper permissions). With
    // only `fight` it comes FIGHT_LAG_MS late, like arcdps's delayed API, so it can't be turned into
    // a prompt to act mid-fight (the AxiDPS tenets).
    liveFight(ent) {
      const p = ent.plugin || {};
      return p.bundled === true || (Array.isArray(p.permissions) && p.permissions.includes("fight-live"));
    },
    // The fight feed to give `ent` now: the live one, or the one from FIGHT_LAG_MS ago
    // (undefined until there is one that old).
    fightFor(ent, sp) { return this.liveFight(ent) ? sp.fight : this.lagged; },
    // Holds each fight feed for FIGHT_LAG_MS, then hands it to the late plugins.
    lagFight(fight, now) {
      (this.lagQ || (this.lagQ = [])).push({at: now, fight});
      this.flushLag(now);
    },
    flushLag(now) {
      const q = this.lagQ || [];
      let moved = false;
      while (q.length && now - q[0].at >= FIGHT_LAG_MS) { this.lagged = q.shift().fight; moved = true; }
      if (moved) {
        for (const ent of this.entries) {
          if (!ent.hello || !this.hasFight(ent) || this.liveFight(ent)) continue;
          if (this.fed(ent)) this.post(ent, "fight", {feed: this.lagged}); else ent.feedStale = true;
        }
      }
      if (this.lagTimer) { clearTimeout(this.lagTimer); this.lagTimer = 0; }
      if (q.length) {
        // Feeds stop coming once a fight ends: the timer delivers the last ones anyway.
        this.lagTimer = setTimeout(() => { this.lagTimer = 0; this.flushLag(Date.now()); },
          Math.max(0, q[0].at + FIGHT_LAG_MS - now));
        if (this.lagTimer && this.lagTimer.unref) this.lagTimer.unref();
      }
    },
    // A window in trouble (not responding, or developer mode's error count) shows its title bar
    // even when the player hid it, so the warning isn't lost.
    showTrouble(ent) {
      if (ent.hub) {
        // A hub page shows this in its header (ui.js, hubStatusOf): redraw when it changes.
        const key = JSON.stringify(hubStatus(ent, this.env.saved().dev === true));
        if (key !== ent.hubShown) { ent.hubShown = key; this.env.renderAll(); }
        return;
      }
      const cl = ent.w && ent.w.el && ent.w.el.classList;
      if (cl) cl.toggle("trouble", ent.stalled || (this.env.saved().dev === true && ent.badge.count > 0));
    },
    hubStatusOf(fullId) {
      const ent = this.entries.find(e => e.hub && e.fullId === fullId);
      return ent && this.env ? hubStatus(ent, this.env.saved().dev === true) : null;
    },
    showStatus(ent) {
      this.showTrouble(ent);
      const st = ent.w && ent.w.state;
      if (!st) return;
      const live = !ent.stalled && ent.status.live;
      st.className = "state" + (live ? " live" : "");
      st.textContent = ent.stalled ? "not responding" : ent.status.text;
      this.debug();
    },
    // Developer mode's error count in the title bar, in --bad, the last messages in its tooltip.
    showBadge(ent) {
      this.showTrouble(ent);
      const bar = ent.w && ent.w.bar;
      if (bar && typeof bar.querySelector === "function") {
        let el = bar.querySelector(".errs");
        const on = this.env.saved().dev === true && ent.badge.count > 0;
        if (on && !el) {
          el = document.createElement("span");
          el.className = "errs";
          bar.insertBefore(el, bar.querySelector(".tools"));
        }
        if (el) {
          el.style.display = on ? "" : "none";
          el.textContent = String(ent.badge.count);
          // One line per message, short enough to stay inside a small window.
          el.dataset.tip = ent.badge.last.map(x => x.length > 60 ? x.slice(0, 59) + "…" : x).join("\n");
        }
      }
      this.debug();
    },
    // `?test` only: each plugin window's status text and error count, every listed plugin's id
    // and error, and the hub's window note, to the host log (the harness reads it). Sent when it
    // changes.
    debug() {
      const env = this.env;
      if (!env || !env.test || this.debugTimer) return;
      this.debugTimer = setTimeout(() => {
        this.debugTimer = 0;
        const windows = this.entries.map(e => ({window: e.fullId, alias: e.alias,
          status: e.stalled ? "not responding" : e.status.text, errors: e.badge.count}));
        const plugins = this.list.filter(p => p && typeof p === "object")
          .map(p => ({id: String(p.id), error: p.error ? String(p.error) : ""}));
        const notice = String((env.ui && env.ui.notice) || "");
        const msg = JSON.stringify({debug: {windows, plugins, notice}});
        if (msg !== this.debugSent) { this.debugSent = msg; env.toHost(msg); }
      }, 0);
    },
    handle(ent, m) {
      const env = this.env, now = Date.now();
      ent.seen = now;
      if (ent.stalled) { ent.stalled = false; this.showStatus(ent); this.catchUp(ent); }
      switch (m.type) {
        case "hello": {
          if (now - ent.helloAt < 250) return; // a frame repeating hello gets one answer
          ent.helloAt = now;
          ent.hello = true;
          ent.listens = new Set(); // a new document adds its handlers again
          // The SDK says hello once per document: a (re)load, the frame's own included.
          ent.badge = errorBadge(ent.badge, {type: "load"});
          this.showBadge(ent);
          this.post(ent, "ready", {plugin: ent.plugin.id, window: ent.win.id, api: API,
            permissions: (ent.plugin.permissions || []).slice()});
          this.post(ent, "settings", {value: this.settingsOf(ent)});
          this.post(ent, "look", this.lookOf(ent, env.look()));
          this.post(ent, "edit", {on: !!env.ui.editing});
          this.postFrame(ent);
          // A pop-up's document starts hidden: a reload never leaves an old card up.
          if (ent.win && ent.win.popup === true) { ent.popPos = null; this.popupShown(ent, false); }
          const sp = this.split(env.feed());
          if (this.hasFight(ent) && this.fightFor(ent, sp) !== undefined) this.post(ent, "fight", {feed: this.fightFor(ent, sp)});
          if (this.hasPlayers(ent)) this.post(ent, "players", {players: sp.players});
          if (this.hasSquad(ent)) this.post(ent, "squad", {squad: sp.squad});
          if (this.hasPosition(ent) && this.lastPose) this.post(ent, "position", {position: this.positionFor(ent)});
          if (this.hasBuild(ent)) this.post(ent, "build", {build: this.lastBuild || null});
          if (this.hasGame(ent) && this.lastGame) this.post(ent, "game", {game: this.lastGame});
          if (this.hasWvw(ent)) this.post(ent, "wvw", {wvw: this.wvwFor(ent, sp.wvw)});
          if (this.hasLogs(ent)) { ent.logsSent = JSON.stringify(sp.logs); this.post(ent, "logs", {logs: sp.logs}); }
          if (this.lastPerf) this.post(ent, "perf", {perf: this.lastPerf});
          if (ent.beside) this.post(ent, "opened", {from: ent.beside.from, data: ent.beside.data});
          if (this.lastCursors && this.hasCursors(ent))
            this.post(ent, "cursors", {state: cursorsWithActions(this.lastCursors, packActions(this.list, this.store))});
          ent.lookStale = ent.feedStale = ent.perfStale = ent.playersStale = ent.squadStale = ent.positionStale = false;
          ent.buildStale = ent.gameStale = ent.wvwStale = false;
          break;
        }
        case "listen":
          // The frame added its first handler for an event only some frames use (combat).
          (ent.listens || (ent.listens = new Set())).add(m.event);
          break;
        case "resize": {
          // The latest size wins; it is applied now or, after a recent change, once resizeGate allows.
          ent.wantSize = clampSize(m.w, m.h, !!ent.hub);
          if (ent.sizeTimer) return;
          const apply = () => {
            ent.sizeTimer = 0;
            // What the plugin asked for is kept (nat); a fixed width or height wins over it.
            if (ent.wantSize && !ent.hub) ent.nat = ent.wantSize;
            const s = ent.wantSize && !ent.hub ? frameSize(ent.wantSize, this.fixedOf(ent)) : ent.wantSize;
            if (!s || (s[0] === ent.size[0] && s[1] === ent.size[1])) return;
            const wait = ent.sizeGate(Date.now());
            if (wait > 0) { ent.sizeTimer = setTimeout(apply, wait); return; }
            ent.size = s;
            if (ent.frame && ent.hub) ent.frame.style.height = s[1] + "px";
            else if (ent.frame) { ent.frame.style.width = s[0] + "px"; ent.frame.style.height = s[1] + "px"; }
            // Beside its asker, its spot depends on its size (kept on screen): place it again.
            if (!ent.hub && this.besideOf(ent)) env.renderAll();
            env.scheduleReport();
          };
          apply();
          break;
        }
        case "title": {
          const b = ent.w && ent.w.el.querySelector(".bar b");
          if (b) b.textContent = m.text || ent.title;
          break;
        }
        case "toast": {
          // Not during a fight: a notice or sound then would be a prompt to act (docs/tenets.md).
          if (this.inCombat) break;
          const saved = env.saved();
          if (!notifyAllowed(saved, ent.plugin.id, "toast") || !notifyGate(this.notifyAt, ent.plugin.id, "toast", Date.now())) break;
          if (env.toast) env.toast({plugin: String(ent.plugin.name || ent.plugin.id).slice(0, MAX_TEXT), text: m.text.trim(), kind: m.kind || "info"});
          break;
        }
        case "sound": {
          if (this.inCombat) break;
          const saved = env.saved();
          if (!notifyAllowed(saved, ent.plugin.id, "sound") || !notifyGate(this.notifyAt, ent.plugin.id, "sound", Date.now())) break;
          const volume = typeof saved.pluginVolume === "number" ? Math.max(0, Math.min(100, Math.round(saved.pluginVolume))) : 60;
          env.toHost(JSON.stringify({sound: {plugin: ent.plugin.id, name: m.name, volume}}));
          break;
        }
        case "copy": {
          if (!notifyGate(this.notifyAt, ent.plugin.id, "copy", Date.now())) { this.post(ent, "copied", {n: m.n, ok: false}); break; }
          const g = this.copyN = (this.copyN || 0) + 1;
          this.copying.set(g, {ent, n: m.n});
          // Forget asks the host never answers (an older host): at most a few kept.
          for (const k of this.copying.keys()) if (this.copying.size > 8) this.copying.delete(k);
          env.toHost(JSON.stringify({clipboard: {n: g, text: m.text}}));
          break;
        }
        case "gw2token": {
          if (!Array.isArray(ent.plugin.permissions) || !ent.plugin.permissions.includes("gw2api")) {
            this.post(ent, "gw2token", {n: m.n, token: null, error: "no gw2api permission"});
            break;
          }
          const g = this.tokenN = (this.tokenN || 0) + 1;
          this.tokens.set(g, {ent, n: m.n});
          for (const k of this.tokens.keys()) if (this.tokens.size > 16) this.tokens.delete(k);
          env.toHost(JSON.stringify({gw2api: {token: {n: g, plugin: ent.plugin.id}}}));
          break;
        }
        case "files": {
          if (!Array.isArray(ent.plugin.permissions) || !ent.plugin.permissions.includes("files")) {
            this.post(ent, "files", {n: m.n, error: "no files permission"});
            break;
          }
          // At most MAX_FILES_PENDING asks per plugin; more are refused, and nobody else's is dropped.
          let pending = 0;
          for (const f of this.filing.values()) if (f.ent.plugin.id === ent.plugin.id) pending++;
          if (pending >= MAX_FILES_PENDING) { this.post(ent, "files", {n: m.n, error: "busy"}); break; }
          let data = m.data;
          if (data !== undefined) {
            const bytes = typeof data === "string" ? new TextEncoder().encode(data) : new Uint8Array(data);
            if (bytes.length > MAX_FILE) { this.post(ent, "files", {n: m.n, error: "too big"}); break; }
            let bin = "";
            for (let i = 0; i < bytes.length; i += 8192) bin += String.fromCharCode.apply(null, bytes.subarray(i, i + 8192));
            data = btoa(bin);
          }
          const g = this.fileN = (this.fileN || 0) + 1;
          this.filing.set(g, {ent, n: m.n});
          env.toHost(JSON.stringify({files: {n: g, plugin: ent.plugin.id, op: m.op, path: m.path, url: m.url,
            network: Array.isArray(ent.plugin.network) ? ent.plugin.network : [], data}}));
          break;
        }
        case "layer": {
          if (!this.hasWorld(ent)) {
            this.post(ent, "layer", {n: m.n, error: "no world permission"});
            break;
          }
          const plugin = ent.plugin.id, name = m.name;
          const toHost = o => env.toHost(JSON.stringify({layer: Object.assign({plugin, name}, o)}));
          if (m.op !== "set") {
            // No answer; the host ignores a layer it doesn't have. Kept and sent at most once per
            // tick per layer, so a plugin looping on hide() can't flood the host.
            // Only for a layer this plugin has set on this page (at most 4); others are ignored.
            if (this.layerNames.has(plugin) && this.layerNames.get(plugin).has(name)) this.queueLayerOp(plugin, name, m.op, m.ids);
            break;
          }
          this.flushLayerOps(plugin, name);
          if (!Number.isInteger(m.map) || m.map < 1 || m.map > 4294967295) { this.post(ent, "layer", {n: m.n, error: "bad map"}); break; }
          const icons = m.icons || [], trails = m.trails || [];
          const pts = t => t && Array.isArray(t.points) ? t.points.length : 0;
          let points = 0;
          for (const t of trails) points += pts(t);
          if (icons.length > MAX_LAYER_ICONS || trails.length > MAX_LAYER_TRAILS || points > MAX_LAYER_POINTS) { this.post(ent, "layer", {n: m.n, error: "too big"}); break; }
          const names = this.layerNames.get(plugin) || new Set();
          if (!names.has(name) && names.size >= MAX_LAYERS_PER_PLUGIN) { this.post(ent, "layer", {n: m.n, error: "too many layers"}); break; }
          let pending = 0;
          for (const f of this.layering.values()) if (f.ent.plugin.id === plugin) pending++;
          if (pending >= MAX_LAYER_PENDING) { this.post(ent, "layer", {n: m.n, error: "busy"}); break; }
          const g = this.layerN = (this.layerN || 0) + 1;
          this.layering.set(g, {ent, n: m.n});
          this.layered.add(plugin);
          names.add(name);
          this.layerNames.set(plugin, names);
          // One synchronous run: begin, the chunks, commit; the host answers on the commit.
          toHost({op: "begin", map: m.map, n: g});
          for (const items of layerChunks(icons, LAYER_ICON_CHUNK)) toHost({op: "icons", items});
          for (const items of layerChunks(trails, LAYER_TRAIL_CHUNK, pts)) toHost({op: "trails", items});
          toHost({op: "commit", n: g});
          break;
        }
        case "channel": {
          // Only on a channel the sender names, at most CHANNEL_RATE a second per plugin; to every
          // other window of a plugin that names it too (the sender's own other windows included).
          if (!channelsOf(ent.plugin).includes(m.channel) || !this.channelGate(ent.plugin.id, Date.now())) break;
          const data = m.data === undefined ? null : m.data;
          for (const o of this.entries) {
            if (o === ent || !o.hello || !channelsOf(o.plugin).includes(m.channel)) continue;
            this.post(o, "channel", {channel: m.channel, from: ent.plugin.id, data});
          }
          break;
        }
        case "status":
          ent.status = {text: m.text, live: m.live === true};
          this.showStatus(ent);
          break;
        case "settings":
          env.saved().cfg[ent.fullId] = m.value;
          env.save();
          break;
        case "log": {
          if (m.level === "error") { ent.badge = errorBadge(ent.badge, m); this.showBadge(ent); }
          const g = ent.gate(now);
          const send = (level, msg) => env.toHost(JSON.stringify({log: {plugin: ent.plugin.id, level, msg}}));
          if (g.pass) send(m.level, m.msg.slice(0, 500));
          else {
            ent.dropped = g.dropped;
            if (g.dropped === 1) setTimeout(() => send("warn", `… ${ent.dropped} lines dropped`), Math.max(0, g.resetIn));
          }
          break;
        }
        case "pong":
          break;
        case "typing":
          // One of a hub page's text fields took or lost focus: axidps forwards keys to it (the DLL
          // sends keys only while the hub is up, so a window or a popped-out page can't type).
          if (m.on && ent.hub && env.typing) {
            if (this.typing && this.typing !== ent) this.endTyping();
            this.typing = ent; // first: the page's redraw checks it
            if (!env.typing(true)) this.typing = null;
          } else if (!m.on && this.typing === ent) { this.typing = null; if (env.typing) env.typing(false); }
          break;
        case "close":
          // A pop-up closing itself only hides: closing would switch it off in the Windows tab.
          if (ent.win && ent.win.popup === true) { this.popupShown(ent, false); break; }
          // A window closing itself (window.close): one opened beside is let go, as its asker's
          // second click would, so that click opens it again.
          if (ent.hub || !ent.w || !env.isOpen(ent.w)) break;
          this.letGo(ent);
          env.setOpen(ent.w, false);
          break;
        case "toggle":
          this.toggleBeside(ent, m.window, m.data === undefined ? null : m.data);
          break;
        case "place": {
          // A pop-up puts itself where it likes (game pixels from the top-left), or back in the
          // middle with null; any other window is placed by the player.
          if (!ent.w || !ent.win || ent.win.popup !== true) {
            env.toHost(JSON.stringify({log: {plugin: ent.plugin.id, level: "warn",
              msg: 'window.place is only for a pop-up window ("popup": true); ignored'}}));
            break;
          }
          const ok = Number.isFinite(m.x) && Number.isFinite(m.y);
          const pos = ok ? [m.x, m.y] : null;
          if (JSON.stringify(pos) === JSON.stringify(ent.popPos || null)) break;
          ent.popPos = pos;
          env.renderAll();
          break;
        }
        case "show":
        case "hide": {
          // Only a pop-up shows and hides itself; any other window opens from the hub.
          if (!ent.w || !ent.win || ent.win.popup !== true) {
            env.toHost(JSON.stringify({log: {plugin: ent.plugin.id, level: "warn",
              msg: `window.${m.type} is only for a pop-up window ("popup": true); ignored`}}));
            break;
          }
          if (m.type === "hide") { this.popupShown(ent, false); break; }
          const wait = SHOW_GAP - (now - (ent.lastShow || 0));
          if (wait > 0) {
            clearTimeout(ent.popTimer);
            ent.popTimer = setTimeout(() => { ent.popTimer = 0; ent.lastShow = Date.now(); this.popupShown(ent, true); }, wait);
            break;
          }
          ent.lastShow = now;
          this.popupShown(ent, true);
          break;
        }
        case "textures": {
          if (!this.hasTextures(ent)) {
            env.toHost(JSON.stringify({log: {plugin: ent.plugin.id, level: "warn",
              msg: "textures.set without the textures permission; ignored"}}));
            return;
          }
          this.setTextures(ent.plugin.id, m.rules);
          break;
        }
        case "world": {
          if (!this.hasWorld(ent)) {
            env.toHost(JSON.stringify({log: {plugin: ent.plugin.id, level: "warn",
              msg: "world.set without the world permission; ignored"}}));
            return;
          }
          this.setWorld(ent.plugin.id, m.markers.map(worldMarker).filter(Boolean));
          break;
        }
        case "cursors": {
          if (!this.hasCursors(ent)) {
            env.toHost(JSON.stringify({log: {plugin: ent.plugin.id, level: "warn",
              msg: "cursors is only for built-in plugins; ignored"}}));
            return;
          }
          // Get more cursors: the Marketplace's Cursors section; the host has nothing to do.
          if (m.action === "more") { if (typeof env.openStore === "function") env.openStore("cursors"); break; }
          // A pack card's Update or Remove: the Marketplace's own, for an installed cursor pack that has it.
          if (own(m, "pack")) {
            const acts = packActions(this.list, this.store)[m.pack.id] || [];
            if (!acts.includes(m.pack.act)) {
              env.toHost(JSON.stringify({log: {plugin: ent.plugin.id, level: "warn",
                msg: "cursors.pack: not an installed cursor pack with that action; ignored"}}));
              break;
            }
            this.storeAct(m.pack.id, m.pack.act === "remove" ? "uninstall" : "update");
            break;
          }
          if (own(m, "pick") || own(m, "migrate")) this.cursorsOwner = ent.plugin.id;
          // A pick goes on rebuilt: set, colour and size only.
          const pick = own(m, "pick") ? {set: m.pick.set, colour: m.pick.colour, size: m.pick.size} : null;
          const rename = own(m, "rename") ? {set: m.rename.set, name: m.rename.name} : null;
          if (own(m, "preview")) { env.toHost(JSON.stringify({cursors: {preview: m.preview}})); break; }
          env.toHost(JSON.stringify({cursors: pick ? {pick} : rename ? {rename}
            : own(m, "migrate") ? {migrate: m.migrate} : {action: m.action}}));
          break;
        }
        case "outline": {
          if (!this.hasOutline(ent)) {
            env.toHost(JSON.stringify({log: {plugin: ent.plugin.id, level: "warn",
              msg: "outline.set is only for built-in plugins; ignored"}}));
            return;
          }
          this.setOutline(ent.plugin.id, m.settings);
          break;
        }
      }
    },
    hasTextures(ent) {
      return Array.isArray(ent.plugin.permissions) && ent.plugin.permissions.includes("textures");
    },
    hasCursors(ent) {
      return ent.plugin.bundled === true && Array.isArray(ent.plugin.permissions)
        && ent.plugin.permissions.includes("cursors");
    },
    hasOutline(ent) {
      return ent.plugin.bundled === true && Array.isArray(ent.plugin.permissions)
        && ent.plugin.permissions.includes("outline");
    },
    // The outline plugin's settings changed (null turns the outline off): send them if they differ.
    setOutline(id, settings) {
      this.outlineOwner = id;
      const msg = JSON.stringify({outline: settings});
      if (msg === this.outlineSent) return;
      this.outlineSent = msg;
      if (this.env) this.env.toHost(msg);
    },
    // One plugin's rules changed (an empty list removes them): send the merged list if it differs.
    setTextures(id, rules) {
      if (!this.textures) this.textures = {};
      if (Array.isArray(rules) && rules.length) this.textures[id] = rules;
      else delete this.textures[id];
      const msg = JSON.stringify({textures: mergeTextures(this.textures)});
      if (msg === this.texturesSent) return;
      this.texturesSent = msg;
      if (this.env) this.env.toHost(msg);
    },
    hasWorld(ent) { return Array.isArray(ent.plugin.permissions) && ent.plugin.permissions.includes("world"); },
    // A plugin's world markers (already checked by worldMarker); [] removes them.
    setWorld(id, markers) {
      if (!this.world) this.world = {};
      if (Array.isArray(markers) && markers.length) this.world[id] = markers;
      else delete this.world[id];
      this.syncCombatFlag();
      this.syncWorld();
    },
    // Resolve every plugin's markers and send them to the host: the sprite sheet first (ui.js
    // draws it and says where each look is), then the records. Again when squad positions or
    // the commander change.
    syncWorld() {
      const env = this.env;
      if (!env) return;
      const perms = id => {
        const e = this.entries.find(x => x.plugin.id === id);
        return e ? e.plugin.permissions || [] : [];
      };
      const sq = this.lastPositions;
      const plan = worldPlan(this.world || {}, {
        squadOk: id => perms(id).includes("squad"),
        squad: sq && Array.isArray(sq.squad) ? sq.squad : [],
        commander: this.lastCommander || null,
      });
      const rects = typeof env.worldSheet === "function" ? env.worldSheet(plan.looks) : plan.looks.map(() => null);
      const world = [];
      plan.marks.forEach(m => {
        const r = rects[m.look];
        if (!r) return;
        const rec = {anchor: m.anchor, offset: m.offset, sprite: r, max_dist: m.max_dist, fade_near: m.fade_near};
        if (m.pos) rec.pos = m.pos;
        world.push(rec);
      });
      const msg = JSON.stringify({world});
      if (msg === this.worldSent) return;
      this.worldSent = msg;
      env.toHost(msg);
    },
    pingAll(now) {
      for (const ent of this.entries) {
        if (!ent.cw) continue;
        if (!ent.stalled && now - ent.seen > STALL_MS) { ent.stalled = true; this.showStatus(ent); }
        this.post(ent, "ping", {n: ++ent.n});
      }
      this.debug(); // the hub's note can change without a plugin event
    },
    // Whether a frame is fed the live feed and look as they change: it said hello, answers, and
    // its window is open. A hung frame never drains its messages, and a closed one shows nothing,
    // so they get only what is current once they answer again or open (`catchUp`).
    // Show or hide a pop-up, and tell its frame (a waiting show is cancelled either way).
    popupShown(ent, on) {
      clearTimeout(ent.popTimer);
      ent.popTimer = 0;
      if (this.env.setPopup && ent.w) this.env.setPopup(ent.w, on);
      this.postPopup(ent);
    },
    // A pop-up hears {on, shown}: whether the player allows it (Windows tab) and whether it shows.
    postPopup(ent) {
      if (!ent.hello || !ent.win || ent.win.popup !== true) return;
      const st = this.env.popupState && ent.w ? this.env.popupState(ent.w) : {on: true, shown: false};
      this.post(ent, "popup", {on: !!st.on, shown: !!st.shown});
    },
    // The player switched a pop-up on or off in the Windows tab.
    popupChanged(w) {
      const ent = this.entries.find(e => e.w === w);
      if (ent) this.postPopup(ent);
    },
    fed(ent) {
      const isOpen = this.env && this.env.isOpen;
      // A pop-up is fed while hidden too: it decides when to show from what it hears. So is a
      // plugin with world markers: they stay up with its window closed and must follow the squad.
      const always = !!(ent.win && ent.win.popup === true) || this.hasWorld(ent);
      return ent.hello && !ent.stalled && (always || !isOpen || !ent.w || isOpen(ent.w));
    },
    catchUp(ent) {
      if (!this.fed(ent)) return;
      if (ent.lookStale) this.post(ent, "look", this.lookOf(ent, this.env.look()));
      if ((ent.feedStale && this.hasFight(ent)) || (ent.playersStale && this.hasPlayers(ent))
          || (ent.squadStale && this.hasSquad(ent))) {
        const sp = this.split(this.env.feed());
        if (ent.feedStale && this.hasFight(ent) && this.fightFor(ent, sp) !== undefined) this.post(ent, "fight", {feed: this.fightFor(ent, sp)});
        if (ent.playersStale && this.hasPlayers(ent)) this.post(ent, "players", {players: sp.players});
        if (ent.squadStale && this.hasSquad(ent)) this.post(ent, "squad", {squad: sp.squad});
      }
      if (ent.perfStale && this.lastPerf) this.post(ent, "perf", {perf: this.lastPerf});
      if (ent.positionStale && this.hasPosition(ent) && this.lastPose) this.post(ent, "position", {position: this.positionFor(ent)});
      if (ent.buildStale && this.hasBuild(ent)) this.post(ent, "build", {build: this.lastBuild || null});
      if (ent.gameStale && this.hasGame(ent) && this.lastGame) this.post(ent, "game", {game: this.lastGame});
      if (ent.wvwStale && this.hasWvw(ent)) this.post(ent, "wvw", {wvw: this.wvwFor(ent, this.split(this.env.feed()).wvw)});
      ent.lookStale = ent.feedStale = ent.perfStale = ent.playersStale = ent.squadStale = ent.positionStale = false;
      ent.buildStale = ent.gameStale = ent.wvwStale = false;
    },
    // A window opened or closed (ui.js, after each render): frames that are fed again catch up.
    sync() {
      for (const ent of this.entries) {
        if (ent.lookStale || ent.feedStale || ent.perfStale || ent.playersStale || ent.squadStale || ent.positionStale
          || ent.buildStale || ent.gameStale || ent.wvwStale) this.catchUp(ent);
        this.refit(ent);
      }
    },
    // Page state the frames follow (ui.js calls these when it changes).
    fight(feed) {
      const sp = this.split(feed);
      const pos = JSON.stringify(sp.positions);
      const commander = sp.squad && typeof sp.squad.commander === "string" ? sp.squad.commander : null;
      if (pos !== this.lastPositionsKey || commander !== this.lastCommander) {
        const moved = pos !== this.lastPositionsKey;
        this.lastPositionsKey = pos;
        this.lastPositions = sp.positions;
        this.lastCommander = commander;
        if (moved && this.lastPose) this.postPositions();
        if (this.world && Object.keys(this.world).length) this.syncWorld();
      }
      // `wvw` only when it changed: the feed is rewritten for fight numbers many times a second.
      // Whether the squad is fighting now: `around.fight.active` (in WvW, enemy-player hits in the
      // last few seconds, not guard or siege fire). Older cores lack it: the live meter's state,
      // unless it shows a look back at an ended fight (`past`), which says nothing about now.
      if (sp.players && sp.players.fight && typeof sp.players.fight.active === "boolean") this.inCombat = sp.players.fight.active;
      else if (sp.fight && !sp.fight.past) this.inCombat = sp.fight.state === "fight";
      const wvwKey = JSON.stringify(sp.wvw), wvwNew = wvwKey !== this.lastWvwKey;
      this.lastWvwKey = wvwKey;
      if (this.entries.some(e => this.hasFight(e) && !this.liveFight(e))) this.lagFight(sp.fight, Date.now());
      for (const ent of this.entries) {
        if (!ent.hello) continue;
        if (this.hasFight(ent) && this.liveFight(ent)) {
          if (this.fed(ent)) this.post(ent, "fight", {feed: sp.fight}); else ent.feedStale = true;
        }
        if (this.hasPlayers(ent)) {
          if (this.fed(ent)) this.post(ent, "players", {players: sp.players}); else ent.playersStale = true;
        }
        if (this.hasSquad(ent)) {
          if (this.fed(ent)) this.post(ent, "squad", {squad: sp.squad}); else ent.squadStale = true;
        }
        if (wvwNew && this.hasWvw(ent)) {
          if (this.fed(ent)) this.post(ent, "wvw", {wvw: this.wvwFor(ent, sp.wvw)}); else ent.wvwStale = true;
        }
        // Only when the list changed, and to closed windows too: an uploader works unseen.
        if (this.hasLogs(ent) && !ent.stalled) {
          const key = JSON.stringify(sp.logs);
          if (key !== ent.logsSent) { ent.logsSent = key; this.post(ent, "logs", {logs: sp.logs}); }
        }
      }
    },
    // The Cursors plugin's state from the host (axidps.cursors): only to built-in frames with the
    // `cursors` permission, and kept (without its one-off report) for frames that load later.
    // Each pack set says what its card's menu offers (cursorsWithActions).
    cursorsState(state) {
      this.lastCursors = state && typeof state === "object" && own(state, "report") ? Object.assign({}, state, {report: null}) : state;
      const acts = packActions(this.list, this.store);
      this.cursorActsKey = JSON.stringify(acts);
      const out = cursorsWithActions(state, acts);
      for (const ent of this.entries) {
        if (ent.hello && this.hasCursors(ent)) this.post(ent, "cursors", {state: out});
      }
    },
    // The plugin list or the store changed: the Cursors page hears again if a pack's menu did.
    cursorActsChanged() {
      if (!this.lastCursors || this.cursorActsKey === JSON.stringify(packActions(this.list, this.store))) return;
      this.cursorsState(this.lastCursors);
    },
    // The game's frame rate, ping and server tick rate, once a second: no permission needed.
    perf(p) {
      this.lastPerf = p;
      for (const ent of this.entries) {
        if (!ent.hello) continue;
        if (this.fed(ent)) this.post(ent, "perf", {perf: p}); else ent.perfStale = true;
      }
    },
    look(l) {
      for (const ent of this.entries) {
        if (!ent.hello) continue;
        if (this.fed(ent)) this.post(ent, "look", this.lookOf(ent, l)); else ent.lookStale = true;
      }
    },
    edit(on) {
      for (const ent of this.entries) {
        if (ent.frame) ent.frame.style.pointerEvents = on ? "none" : "";
        if (ent.hello) this.post(ent, "edit", {on: !!on});
      }
    },
    // Reload a plugin's frames (developer mode, preview): position, open state and settings stay.
    changed(id) {
      for (const ent of this.entries) {
        if (ent.plugin.id !== id || !ent.frame) continue;
        // The reloaded page sets its rules again.
        if (this.textures) this.setTextures(id, []);
        if (this.outlineOwner === id) this.setOutline(id, null);
        ent.hello = false;
        ent.helloAt = 0;
        ent.seen = Date.now();
        ent.stalled = false;
        ent.status = {text: "", live: false};
        ent.badge = errorBadge(ent.badge, {type: "load"});
        this.showStatus(ent);
        this.showBadge(ent);
        const b = ent.w && ent.w.el.querySelector(".bar b");
        if (b) b.textContent = ent.title;
        ent.frame.src = ent.src;
      }
    },
  };

  const pure = {packOf, packKinds, packsToTurnOn, packActions, cursorsWithActions, worldMarker, worldPlan, validManifestWindows, isEnabled, grantsOf, permissionLines, cardModel, trustLabel, storeModel, usesOf, sampleStore, sampleStoreList, sampleTimer, sampleMedia, migrateSaved, clampSize, accept,
    logGate, resizeGate, frameSize, lookFor, route, mergeTextures, overCap, nameTaken, errorBadge, settingsModel, settingValues, windowOpts,
    panelModel, fitSetting, MAX_OPEN, isHub, hubPages, hubStatus, sideloaded, OFF_BY_DEFAULT, hotkeyBindings, OWN_HOTKEYS, HUB_HOTKEY, notifyGate, notifyAllowed, muteToggle, savedPluginPrefs, channelsOf, apiScopesOf, popupOpen, popupAt, popupPlaced};
  Object.assign(host, pure);
  if (typeof window !== "undefined") window.pluginHost = host;
  if (typeof module !== "undefined" && module.exports) module.exports = Object.assign({host}, pure);
})();
