// Window profiles (Options > Profiles): named layouts to switch between, say a healer's windows and
// a DPS's. A profile keeps which windows are open, where, their widths, their own display settings
// (saved.win), fight state and merged windows. Custom windows themselves, names and every other
// setting are shared by all profiles. The active profile (saved.profile) follows the player's
// changes as they make them; it can also switch by itself when they log in a character it lists.
const axidpsProfiles = (() => {
  const MAX = 12, NAME_MAX = 32, CHARS_MAX = 20;
  // What a profile holds, from saved.
  const KEYS = ["open", "pos", "width", "win", "noFight", "groups"];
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

  const cleanName = n => String(n == null ? "" : n).trim().slice(0, NAME_MAX);

  // saved.profiles from disk: [{id, name, chars, layout}], unknown or broken entries dropped.
  function normalize(list) {
    if (!Array.isArray(list)) return [];
    const seen = new Set(), out = [];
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
      out.push({id: p.id, name: cleanName(p.name) || "Profile", chars, layout});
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
    return {id: nextId(list), name: freeName(list, cleanName(name) || "Profile"), chars: [], layout: snapshot(saved)};
  }

  // The profile to switch to for character `name`: the one listing it, if it isn't active already.
  function forCharacter(list, name, active) {
    if (!name) return null;
    const p = list.find(x => x.chars.includes(name));
    return p && p.id !== active ? p : null;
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

  return {MAX, NAME_MAX, KEYS, snapshot, apply, normalize, create, forCharacter, toggleChar, cleanName};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsProfiles;
