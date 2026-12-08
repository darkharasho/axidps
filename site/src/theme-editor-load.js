// The website theme editor's two rules that don't need a page (theme-editor-page.js uses them, and
// theme-editor-load.test.js checks them): where the work starts, and which files are too big to open.
// Plain browser JS; a global in the page, module.exports in Node.
const axidpsThemeEditorLoad = (() => {
  // A theme file is at most 8 KB (themecheck.js and the host's MAX_THEME_BYTES).
  const MAX_FILE_BYTES = 8 * 1024;
  const tooBig = size => !(Number(size) <= MAX_FILE_BYTES);

  // The file the editor starts on, from the work kept in localStorage (its JSON text, or null):
  // the kept file when it still passes the check's import rules; else the kept file as it is when it
  // still compiles (the check then lists what's wrong, with Fix it); else a new theme from Midnight,
  // never a blank page; then `lost` is the kept text, for the page to put aside before it's overwritten.
  // E: axidpsThemeEdit; T: axidpsThemes.
  function startFile(text, E, T) {
    if (typeof text === "string" && text) {
      const r = E.fromFileText(text);
      if (r.file) return {file: r.file, from: "kept"};
      let o = null;
      try { o = JSON.parse(text); } catch (e) { /* a new theme below */ }
      // compile falls back to Midnight for a file it can't use, so "compiles" is "keeps its own id".
      const c = o && typeof o === "object" && !Array.isArray(o) ? T.compile(o) : null;
      if (c && c.id === o.id) return {file: o, from: "kept"};
      return {file: E.newTheme([]), from: "lost", lost: text};
    }
    return {file: E.newTheme([]), from: "new"};
  }

  // Start from: an editable copy of built-in theme `id` (as the hub's Make an editable copy makes
  // one), {file, note, label}; null for an id that isn't built in.
  function fromBuiltin(id, E, T) {
    const b = T.BUILTIN.find(x => x.id === id);
    if (!b) return null;
    const r = E.editableCopy(b, []);
    return {file: r.file, note: r.note, label: b.label};
  }

  return {MAX_FILE_BYTES, tooBig, startFile, fromBuiltin};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsThemeEditorLoad;
