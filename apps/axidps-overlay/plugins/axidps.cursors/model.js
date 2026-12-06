// Cursors: the pure parts of its hub page (rows, choices, when to import). Plain browser JS; a
// global in the page, module.exports in Node.
const cursorsModel = (() => {
  const SIZES = [32, 48, 64, 96, 128];
  const DEFAULT_SIZE = 48;
  // Names for the game's cursors, by id, as they become known. Unknown ones are "Cursor N".
  const NAMES = {};

  // A file's name without its folders (a pack lists paths like "cursors/Steel.cur").
  function fileLabel(name) {
    return String(name).split("/").pop();
  }

  // One row per game cursor the DLL has seen, in the order the host lists them. A choice with a
  // `plugin` is a file from that plugin's cursor pack; without, one from the player's folder.
  function rows(state, choices) {
    if (!state || !Array.isArray(state.game)) return [];
    const files = new Map((state.files || []).map(f => [f.name, f]));
    const packs = new Map((state.packs || []).map(p => [p.id, p]));
    const problems = state.problems || {};
    return state.game.map((g, i) => {
      const c = choices && choices[g.id];
      const plugin = c && c.plugin ? c.plugin : null;
      const pack = plugin ? packs.get(plugin) : null;
      const f = !c ? null : plugin ? pack && (pack.files || []).find(x => x.name === c.file) : files.get(c.file);
      return {
        id: g.id, label: NAMES[g.id] || "Cursor " + (i + 1), gameThumb: g.thumb,
        file: c ? c.file : null, plugin, fileLabel: c ? fileLabel(c.file) : null,
        packName: pack ? pack.name : null,
        fileThumb: f && !f.error ? f.thumb : null,
        size: c && SIZES.includes(c.size) ? c.size : DEFAULT_SIZE,
        problem: problems[g.id] || null,
      };
    });
  }

  // `choices` with game cursor `id` showing `file` at `size` (null file: the game's own), from
  // plugin `plugin`'s pack if given. The hotspot stays only for the same file of the same pack.
  function withChoice(choices, id, file, size, plugin) {
    const out = Object.assign({}, choices);
    if (file === null) { delete out[id]; return out; }
    const was = choices[id];
    const same = was && was.file === file && (was.plugin || null) === (plugin || null);
    out[id] = Object.assign({file}, plugin ? {plugin} : {},
      {size: SIZES.includes(size) ? size : DEFAULT_SIZE, hotspot: same ? was.hotspot : null});
    return out;
  }

  // Import Custom Cursors by itself once: nothing chosen yet, never imported, and a setup found.
  function shouldAutoImport(settings, state) {
    return !!state && !!state.cc && state.cc.found === true && !settings.imported
      && Object.keys(settings.choices || {}).length === 0;
  }

  function usableFiles(state) {
    return ((state && state.files) || []).filter(f => !f.error);
  }

  // The files to pick from: the player's own (plugin and name null), then each plugin's pack
  // that has a usable file, under the plugin's name.
  function groups(state) {
    const out = [{plugin: null, name: null, files: usableFiles(state)}];
    for (const p of (state && state.packs) || []) {
      const files = (p.files || []).filter(f => !f.error);
      if (files.length) out.push({plugin: p.id, name: p.name, files});
    }
    return out;
  }

  return {SIZES, NAMES, rows, withChoice, shouldAutoImport, usableFiles, groups, fileLabel};
})();
if (typeof window !== "undefined") window.cursorsModel = cursorsModel;
if (typeof module !== "undefined" && module.exports) module.exports = cursorsModel;
