// Window profiles (Options > Profiles): named layouts to switch between, say a healer's windows and
// a DPS's. A profile keeps which windows are open, where, their widths, their own display settings
// (saved.win), fight state and merged windows. Custom windows themselves, names and every other
// setting are shared by all profiles. The active profile (saved.profile) follows the player's
// changes as they make them; it can also switch by itself when they log in a character or enter a
// game mode (WvW, PvP, PvE) it lists, and back to the home profile (saved.profileHome) after.
const axidpsProfiles = (() => {
  const MAX = 12, NAME_MAX = 32, CHARS_MAX = 20;
  // What a profile holds, from saved.
  const KEYS = ["open", "pos", "width", "win", "noFight", "groups"];
  // The game modes a profile can switch in for (axidpsWinOpts.gameMode).
  const MODES = ["wvw", "pvp", "pve"], MODE_NAME = {wvw: "WvW", pvp: "PvP", pve: "PvE"};
  const modesOf = p => p && Array.isArray(p.modes) ? p.modes : [];
  const charsOf = p => p && Array.isArray(p.chars) ? p.chars : [];
  const cleanModes = v => Array.isArray(v) ? MODES.filter(m => v.includes(m)) : [];
  const isObj = v => !!v && typeof v === "object" && !Array.isArray(v);
  const clone = v => JSON.parse(JSON.stringify(v === undefined ? null : v));

  function snapshot(saved) {
    const out = {};
    for (const k of KEYS) {
      const v = saved[k];
      out[k] = clone(k === "groups" ? (Array.isArray(v) ? v : []) : isObj(v) ? v : {});
    }
    return out;
  }

  // Put profile `p`'s layout into saved (in place). Keys it lacks are emptied.
  function apply(saved, p) {
    const l = p && isObj(p.layout) ? p.layout : {};
    for (const k of KEYS) {
      const v = l[k];
      saved[k] = clone(k === "groups" ? (Array.isArray(v) ? v : []) : isObj(v) ? v : {});
    }
  }

  // Text (or a number) only: a crafted name like {toString: 1} would throw in String().
  const cleanName = n => (typeof n === "string" || typeof n === "number" ? String(n) : "").trim().slice(0, NAME_MAX);

  // saved.profiles from disk: [{id, name, chars, modes, layout}], unknown or broken entries
  // dropped. A mode is on one profile only: the first that lists it keeps it.
  function normalize(list) {
    if (!Array.isArray(list)) return [];
    const seen = new Set(), taken = new Set(), out = [];
    for (const p of list) {
      if (!isObj(p) || typeof p.id !== "string" || !p.id || seen.has(p.id)) continue;
      seen.add(p.id);
      const chars = Array.isArray(p.chars)
        ? [...new Set(p.chars.filter(c => typeof c === "string").map(c => c.trim()).filter(Boolean))].slice(0, CHARS_MAX) : [];
      const layout = {};
      for (const k of KEYS) {
        const v = isObj(p.layout) ? p.layout[k] : undefined;
        layout[k] = k === "groups" ? (Array.isArray(v) ? v : []) : isObj(v) ? v : {};
      }
      const modes = cleanModes(p.modes).filter(m => !taken.has(m));
      modes.forEach(m => taken.add(m));
      out.push({id: p.id, name: cleanName(p.name) || "Profile", chars, modes, layout});
      if (out.length >= MAX) break;
    }
    return out;
  }

  // A name not taken yet: `base`, else `base 2`, `base 3`, ...
  function freeName(list, base) {
    const names = new Set(list.map(p => p.name));
    if (!names.has(base)) return base;
    for (let i = 2; ; i++) if (!names.has(`${base} ${i}`)) return `${base} ${i}`;
  }
  const nextId = list => "p" + (Math.max(0, ...list.map(p => Number(String(p.id).slice(1)) || 0)) + 1);

  // A new profile from the current layout (null when there are MAX already).
  function create(list, saved, name) {
    if (list.length >= MAX) return null;
    return {id: nextId(list), name: freeName(list, cleanName(name) || "Profile"), chars: [], modes: [], layout: snapshot(saved)};
  }

  // The profile for character `char` in game mode `mode`: the one with the most conditions met.
  // 3: lists both and both match; 2: lists only modes, this one among them; 1: lists only
  // characters, this one among them. A profile listing neither never matches. A tie keeps the
  // active profile, else the first in the list. null when none matches.
  function score(p, char, mode) {
    const c = charsOf(p), m = modesOf(p);
    const hasC = !!char && c.includes(char), hasM = !!mode && m.includes(mode);
    if (c.length && m.length) return hasC && hasM ? 3 : 0;
    if (m.length) return hasM ? 2 : 0;
    if (c.length) return hasC ? 1 : 0;
    return 0;
  }
  function match(list, char, mode, active) {
    let best = null, top = 0;
    for (const p of list) {
      const n = score(p, char, mode);
      if (n > top || (n === top && n > 0 && p.id === active)) { best = p; top = n; }
    }
    return best;
  }

  // What to switch to on a character or mode change: null (stay), or {id, home, auto} to switch to
  // profile id and store home (saved.profileHome) and auto (saved.profileAuto: the active profile
  // came in by itself). Waits until the character is known, and the mode too when a profile lists
  // one. Nothing matching after an automatic switch goes back home: the home profile if it lists no
  // modes, else the first profile that lists none, else home anyway, else any other profile (never
  // strands the player in an empty profile).
  function decide(list, {char, mode, active, home, auto}) {
    if (!char) return null;
    if (mode == null && list.some(p => modesOf(p).length)) return null;
    const best = match(list, char, mode, active);
    if (best) return best.id === active ? null : {id: best.id, home: auto ? home : (active || home), auto: true};
    if (!auto) return null;
    const plain = p => p && !modesOf(p).length;
    const back = list.find(p => p.id === home && plain(p)) || list.find(plain) ||
      list.find(p => p.id === home) || list.find(p => p.id !== active);
    return back && back.id !== active ? {id: back.id, home: back.id, auto: false} : null;
  }

  // The key profiles switch on: one switch per change of character or mode. "" (wait) while the
  // character isn't known, as during a map load, so it doesn't count as a change.
  const autoKey = (char, mode) => char ? char + "|" + mode : "";
  // The character being played from core's live feed (its own row). "" while a past fight from the
  // fight picker is shown: that fight's own row is whoever recorded it.
  function liveChar(live) {
    if (!isObj(live) || live.past != null) return "";
    const me = (Array.isArray(live.players) ? live.players : []).find(p => p && p.me);
    return me && typeof me.name === "string" ? me.name : "";
  }

  // The player chose profile `id` by hand: {home, auto} to store. A profile listing a mode never
  // becomes home (leaving the mode would otherwise keep, say, the empty PvP profile).
  function useManually(list, id, home) {
    const p = list.find(x => x.id === id);
    return p && !modesOf(p).length ? {home: id, auto: false} : {home, auto: true};
  }

  // `mode` listed on profile `id` (and taken off every other one: a mode has one profile), or taken
  // off it when it was there. Returns the new list.
  function toggleMode(list, id, mode) {
    const on = list.some(p => p.id === id && modesOf(p).includes(mode));
    return list.map(p => {
      const rest = modesOf(p).filter(m => m !== mode);
      return Object.assign({}, p, {modes: p.id === id && !on ? cleanModes(rest.concat(mode)) : rest});
    });
  }

  // A profile row's sub line: when it switches in.
  function describe(p) {
    const c = charsOf(p), m = cleanModes(modesOf(p)).map(x => MODE_NAME[x]);
    const modes = m.length > 1 ? m.slice(0, -1).join(", ") + " and " + m[m.length - 1] : m.join("");
    if (c.length && m.length) return `Switches in for ${c.join(", ")} in ${modes}`;
    if (c.length) return `Switches in for ${c.join(", ")}`;
    if (m.length) return `Switches in for ${modes}`;
    return "Any character";
  }

  // `name` listed on profile `id` (and taken off every other one: a character has one profile),
  // or taken off it when it was there. Returns the new list.
  function toggleChar(list, id, name) {
    const on = list.some(p => p.id === id && p.chars.includes(name));
    return list.map(p => {
      const rest = p.chars.filter(c => c !== name);
      return Object.assign({}, p, {chars: p.id === id && !on ? rest.concat(name).slice(0, CHARS_MAX) : rest});
    });
  }

  // Window `id` removed (a custom window): out of every profile's layout too, so a later window
  // (or an import) that takes the id again doesn't inherit its place, width or merge (in place).
  function dropId(saved, id) {
    for (const p of Array.isArray(saved.profiles) ? saved.profiles : []) {
      const l = isObj(p) && isObj(p.layout) ? p.layout : null;
      if (!l) continue;
      for (const k of KEYS) {
        const v = l[k];
        if (k === "groups") {
          if (Array.isArray(v)) l.groups = v.map(g => isObj(g) && Array.isArray(g.cells)
            ? Object.assign({}, g, {cells: g.cells.filter(c => !(isObj(c) && c.k === id))}) : g);
        } else if (isObj(v) && id in v) {
          const n = Object.assign({}, v);
          delete n[id];
          l[k] = n;
        }
      }
    }
  }

  // "Hide in PvP matches" (saved.pvpHide) becomes a profile "PvP" with no windows open that
  // switches in for PvP (in place). keys: every window key but the hub's. With no profiles yet,
  // the current layout is first kept as "Default", the home profile, so leaving PvP brings the
  // windows back. At the profile limit pvpHide stays on until there is room. true when it changed.
  function migratePvpHide(saved, keys) {
    if (saved.pvpHide !== true) return false;
    const list = Array.isArray(saved.profiles) ? saved.profiles : [];
    if (list.some(p => modesOf(p).includes("pvp"))) { saved.pvpHide = false; return true; }
    if (list.length + (list.length ? 1 : 2) > MAX) return false;
    if (!list.length) {
      const def = create(list, saved, "Default");
      list.push(def);
      saved.profile = def.id;
      saved.profileHome = def.id;
    }
    const pvp = create(list, saved, "PvP");
    pvp.modes = ["pvp"];
    for (const k of keys.concat(Object.keys(pvp.layout.open))) pvp.layout.open[k] = false;
    list.push(pvp);
    saved.profiles = list;
    saved.pvpHide = false;
    return true;
  }

  // ---- a profile as a text code to send someone: "axidps-profile:1:" + base64(utf8 JSON) ----
  // The JSON is {name, layout, custom, cfg}: the custom window specs the layout uses (they are
  // shared, not part of the layout) and their views (saved.cfg by id), so the windows arrive whole.
  const CODE_PREFIX = "axidps-profile:", CODE_VERSION = 1;
  const CUSTOM_RE = /^c\d+$/;
  const ERR = {
    notCode: "That isn't an axidps profile code.",
    newer: "That code is from a newer axidps; update first.",
    full: `You already have ${MAX} profiles; delete one first.`,
  };
  const toB64 = s => {
    const bytes = new TextEncoder().encode(s);
    let bin = "";
    for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
    return btoa(bin);
  };
  const fromB64 = b => {
    const bin = atob(b), bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    return new TextDecoder("utf-8", {fatal: true}).decode(bytes);
  };
  // The custom window ids a layout names: map keys and merged-window cells.
  function customIds(layout) {
    const ids = new Set();
    for (const k of KEYS) {
      const v = layout[k];
      if (k === "groups") {
        for (const g of Array.isArray(v) ? v : [])
          for (const c of isObj(g) && Array.isArray(g.cells) ? g.cells : []) if (isObj(c) && CUSTOM_RE.test(c.k)) ids.add(c.k);
      } else if (isObj(v)) for (const id of Object.keys(v)) if (CUSTOM_RE.test(id)) ids.add(id);
    }
    return ids;
  }

  // Profile `id` of saved as a code ("" when there is no such profile).
  function exportCode(saved, id) {
    const p = (Array.isArray(saved.profiles) ? saved.profiles : []).find(x => x && x.id === id);
    if (!p) return "";
    const layout = isObj(p.layout) ? p.layout : {};
    const ids = customIds(layout);
    const custom = (Array.isArray(saved.custom) ? saved.custom : []).filter(c => isObj(c) && ids.has(c.id));
    const cfg = {};
    for (const c of custom) if (isObj(saved.cfg) && isObj(saved.cfg[c.id])) cfg[c.id] = saved.cfg[c.id];
    return CODE_PREFIX + CODE_VERSION + ":" + toB64(JSON.stringify({name: p.name, modes: cleanModes(p.modes), layout, custom: clone(custom), cfg: clone(cfg)}));
  }

  // A code read against saved (which it never changes): {profile, custom, cfg, idMap} to add, or
  // {error} (a sentence for the player). The profile gets a new id and a free name; its custom
  // windows take free ids c1..c<maxCustom> (idMap old -> new), and every layout key follows.
  // Never throws: anything unexpected in a crafted code is "not a profile code".
  function importCode(saved, text, maxCustom) {
    try { return readCode(saved, text, maxCustom); } catch (_) { return {error: ERR.notCode}; }
  }
  function readCode(saved, text, maxCustom) {
    const m = /^axidps-profile:(\d+):([\s\S]*)$/.exec(String(text == null ? "" : text).trim());
    if (!m) return {error: ERR.notCode};
    const v = Number(m[1]);
    if (v > CODE_VERSION) return {error: ERR.newer};
    if (v !== CODE_VERSION) return {error: ERR.notCode};
    const b = m[2].replace(/\s+/g, "");
    let data;
    try {
      if (!b || !/^[A-Za-z0-9+/]+={0,2}$/.test(b)) throw 0;
      data = JSON.parse(fromB64(b));
    } catch (_) { return {error: ERR.notCode}; }
    if (!isObj(data) || !isObj(data.layout) || (data.name != null && typeof data.name !== "string")) return {error: ERR.notCode};
    const list = Array.isArray(saved.profiles) ? saved.profiles : [];
    if (list.length >= MAX) return {error: ERR.full};

    const seen = new Set(), incoming = [];
    for (const c of Array.isArray(data.custom) ? data.custom : []) {
      if (!isObj(c) || typeof c.id !== "string" || !CUSTOM_RE.test(c.id) || seen.has(c.id)) continue;
      seen.add(c.id);
      incoming.push(c);
    }
    const used = new Set((Array.isArray(saved.custom) ? saved.custom : []).map(c => c && c.id));
    const free = [];
    for (let i = 1; i <= maxCustom; i++) if (!used.has("c" + i)) free.push("c" + i);
    if (incoming.length > free.length) {
      const n = incoming.length;
      return {error: `There's no room for ${n} more custom window${n === 1 ? "" : "s"}. Remove ${n - free.length} of yours first.`};
    }
    const idMap = {};
    incoming.forEach((c, i) => { idMap[c.id] = free[i]; });
    // A custom window's key follows idMap; one the code doesn't carry is dropped.
    const key = k => CUSTOM_RE.test(k) ? idMap[k] || null : k;

    const src = normalize([{id: "x", name: data.name, layout: data.layout}])[0].layout, layout = {};
    for (const k of KEYS) {
      if (k === "groups") {
        layout.groups = src.groups.filter(g => isObj(g) && Array.isArray(g.cells)).map(g => Object.assign({}, g, {
          cells: g.cells.filter(c => isObj(c) && typeof c.k === "string" && key(c.k)).map(c => Object.assign({}, c, {k: key(c.k)})),
        }));
        continue;
      }
      layout[k] = {};
      for (const [id, val] of Object.entries(src[k])) if (key(id)) layout[k][key(id)] = val;
    }
    const cfgIn = isObj(data.cfg) ? data.cfg : {}, cfg = {};
    for (const c of incoming) if (isObj(cfgIn[c.id])) cfg[idMap[c.id]] = clone(cfgIn[c.id]);
    return {
      // Its modes, but never one another profile already lists (a mode has one profile).
      profile: {id: nextId(list), name: freeName(list, cleanName(data.name) || "Profile"), chars: [],
        modes: cleanModes(data.modes).filter(m => !list.some(p => modesOf(p).includes(m))), layout: clone(layout)},
      custom: incoming.map(c => Object.assign(clone(c), {id: idMap[c.id]})),
      cfg, idMap,
    };
  }

  return {MAX, NAME_MAX, KEYS, snapshot, apply, normalize, create, match, decide, autoKey, liveChar, useManually, toggleMode, describe, MODES, MODE_NAME, toggleChar, migratePvpHide, cleanName, dropId, exportCode, importCode};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsProfiles;
