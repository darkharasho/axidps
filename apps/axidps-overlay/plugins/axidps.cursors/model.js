// Cursors: the pure parts of its hub page (rows, choices, when to import). Plain browser JS; a
// global in the page, module.exports in Node.
const cursorsModel = (() => {
  const SIZES = [32, 48, 64, 96, 128];
  const DEFAULT_SIZE = 48;
  // Names for the game's cursors, by id, as they become known. Unknown ones are "Cursor N".
  const NAMES = {};

  // One row per game cursor the DLL has seen, in the order the host lists them.
  function rows(state, choices) {
    if (!state || !Array.isArray(state.game)) return [];
    const files = new Map((state.files || []).map(f => [f.name, f]));
    const problems = state.problems || {};
    return state.game.map((g, i) => {
      const c = choices && choices[g.id];
      const f = c && files.get(c.file);
      return {
        id: g.id, label: NAMES[g.id] || "Cursor " + (i + 1), gameThumb: g.thumb,
        file: c ? c.file : null, fileThumb: f && !f.error ? f.thumb : null,
        size: c && SIZES.includes(c.size) ? c.size : DEFAULT_SIZE,
        problem: problems[g.id] || null,
      };
    });
  }

  // `choices` with game cursor `id` showing `file` at `size` (null file: the game's own).
  function withChoice(choices, id, file, size) {
    const out = Object.assign({}, choices);
    if (file === null) { delete out[id]; return out; }
    const was = choices[id];
    out[id] = {file, size: SIZES.includes(size) ? size : DEFAULT_SIZE,
      hotspot: was && was.file === file ? was.hotspot : null};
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

  return {SIZES, NAMES, rows, withChoice, shouldAutoImport, usableFiles};
})();
if (typeof window !== "undefined") window.cursorsModel = cursorsModel;
if (typeof module !== "undefined" && module.exports) module.exports = cursorsModel;
