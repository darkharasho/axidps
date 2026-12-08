// Cursors: pick a cursor set (its pointer colour and one size for every cursor), save it and hand
// the pick to axidps, which swaps the game's cursors.
(function () {
  "use strict";
  const M = window.cursorsModel;
  const $ = id => document.getElementById(id);
  const esc = axidps.esc;
  // The game's cursors in the host's order (`game` is a picture per name, in this order).
  const NAMES = ["Pointer", "Attack", "Interact", "Talk", "Inspect", "Spirit", "Friendly", "Interact off", "Text",
    "Resize left-right", "Resize up-down", "Resize diagonal NE-SW", "Resize diagonal NW-SE", "Hand", "Grab", "Grab off",
    "Target", "Target off", "Spirit blue", "Rotate", "Rotate friendly", "Split", "Brush", "Dropper"];
  const TRY = ["Pointer", "Attack", "Interact", "Talk", "Hand", "Text"];
  const TOAST_MS = 6000;
  // The chosen card's check (Lucide's check, drawn here: the page has no icon font).
  const CHECK = `<svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3.5" ` +
    `stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>`;
  // A pack card's menu button (Lucide's more-horizontal, drawn here too).
  const DOTS = `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" ` +
    `stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>` +
    `<circle cx="5" cy="12" r="1"/></svg>`;
  // The answer each request waits for, and the words before its error.
  const WANTS = {migrate: "migrated", import: "imported", add: "added", rename: "renamed"};
  const FAILED = {migrate: "Couldn't move your cursors over: ", import: "Couldn't import: ", add: "Couldn't add that folder: ",
    rename: "Couldn't rename it: "};
  const NAME_SUB = "Your own set. Press Enter to rename it";

  let settings = null;    // cursorsModel.settingsOf(saved), once the saved settings arrive
  let shownRecent = null; // settings.recent as it was on arrival: cards don't move while the page is open
  let state = null;       // the host's state
  let all = false, query = "", gridOpen = false;
  let pending = null;     // "migrate" | "import" | "add": what was last asked of the host
  let undo = null, toastTimer = 0;
  let menuFor = null;     // the pack whose card menu is open
  let removing = null;    // the pack asked to be removed: once it's gone, if it was the set, Game's own

  const setId = () => settings.set || "game";
  function pick() {
    axidps.cursors.pick({set: setId(), colour: settings.colours[setId()] || null, size: settings.size});
  }
  function save(next) {
    settings = next;
    // A set picked while the page is open keeps its card after switching away.
    if (shownRecent && settings.set && settings.set !== "game" && !shownRecent.includes(settings.set)) shownRecent.push(settings.set);
    axidps.settings.set(settings);
    pick();
    render();
  }
  const img = (src, cls) => src ? `<img class="${cls || ""}" src="${esc(src)}" alt="">` : `<span class="q ${cls || ""}">?</span>`;

  // The chosen set's cursors by name; the game's own when the set isn't there.
  function cursorsNow() {
    const ch = state && state.chosen;
    if (ch && Array.isArray(ch.cursors)) return ch.cursors;
    const game = (state && state.game) || [];
    return NAMES.map((name, i) => ({name, thumb: game[i] || null, own: false}));
  }
  const thumbOf = name => (cursorsNow().find(c => c.name === name) || {}).thumb || null;
  // The chosen set with the colour just picked (the host's answer may not be back yet).
  function chosenNow() {
    const ch = state && state.chosen;
    if (!ch) return {id: "game", colours: [], colour: null, cursors: cursorsNow()};
    return Object.assign({}, ch, {colour: settings.colours[ch.id] || ch.colour});
  }

  // A pack's … menu: Update (when there's a newer version) and Remove, as the host offers them.
  function packMenu(s) {
    const acts = M.packActs(s);
    if (!acts.length) return "";
    const open = menuFor === s.id;
    return `<button class="dots${open ? " on" : ""}" data-menu="${esc(s.id)}" title="Update or remove">${DOTS}</button>` +
      (open ? `<div class="menu">${acts.map(a => `<button data-pack="${a}"${a === "remove" ? ' class="danger"' : ""}>` +
        `${a === "update" ? "Update" : "Remove"}</button>`).join("")}</div>` : "");
  }

  function renderSets() {
    const sets = (state && state.sets) || [];
    const cards = M.gallery(sets, shownRecent, setId(), {all, query});
    let h = cards.map(s => {
      const c = s.card || [];
      return `<div class="set${s.id === setId() ? " on" : ""}${M.packActs(s).length ? " hasmenu" : ""}" data-set="${esc(s.id)}">` +
        `<div class="art">${img(c[0])}${img(c[1], "big")}${img(c[2])}</div>` +
        (s.id === setId() ? `<div class="ck">${CHECK}</div>` : "") +
        (s.kind === "folder" ? `<div class="tag">Custom</div>` : "") + packMenu(s) +
        `<div class="nm">${esc(s.name)}</div><div class="sub">${esc(M.cardLine(s))}</div></div>`;
    }).join("");
    const q = query.trim();
    if (q && !cards.length) h = `<div class="empty">No set called "${esc(q)}". <a class="link" data-more>Look in the Marketplace</a></div>`;
    if (!q && sets.length > M.MAX_CARDS) h += `<div class="showall"><button class="link" data-all>${all ? "Show fewer" : `Show all ${sets.length} sets`}</button></div>`;
    $("sets").innerHTML = h;
  }

  function render() {
    if (!settings) return;
    const s = state || {};
    const cc = s.cc || {};
    $("note").hidden = !cc.enabled;
    $("ccrow").hidden = !cc.found;
    renderSets();

    const size = settings.size;
    // In the game the real cursor turns into the spot's (cursors.preview); in a plain browser the
    // CSS cursor does it.
    $("spots").innerHTML = TRY.map(n => {
      const t = thumbOf(n);
      return `<div class="spot" data-spot="${esc(n)}"${t ? ` style="cursor:url('${esc(t)}') 0 0, auto"` : ""}>` +
        `${t ? `<img class="pic" src="${esc(t)}" alt="">` : `<span class="q">?</span>`}<span>${esc(n)}</span></div>`;
    }).join("");

    const ch = chosenNow();
    // No swatches until the host's chosen set is the picked one: a click would save the old
    // set's colour under the new set.
    const ready = !!(state && state.chosen) && state.chosen.id === settings.set;
    const cols = ready && Array.isArray(ch.colours) ? ch.colours : [];
    const curCol = (cols.find(c => c.key === ch.colour) || cols[0] || {}).key;
    $("colsub").textContent = M.colourLine(ch);
    $("swatches").innerHTML = cols.length >= 2 ? cols.map(c => `<button class="swc${c.key === curCol ? " on" : ""}" ` +
      `data-col="${esc(c.key)}" title="${esc(c.label)}">${img(c.thumb)}</button>`).join("") : "";

    const ptr = thumbOf("Pointer");
    $("size").value = String(Math.max(0, M.SIZES.indexOf(size)));
    $("sizev").textContent = size + " px";
    $("sm").innerHTML = ptr ? `<img class="sm" src="${esc(ptr)}" alt="">` : "";
    $("well").innerHTML = ptr ? `<img src="${esc(ptr)}" alt="" style="width:${size}px;height:${size}px">` : `<span class="q">?</span>`;

    // In this set: no count for the game's own (everything is the game's).
    const entry = (s.sets || []).find(x => x.id === ch.id);
    // Your own sets can be renamed; the field keeps what's being typed.
    const own = !!entry && entry.kind === "folder";
    $("namerow").hidden = !own;
    if (own && document.activeElement !== $("name")) $("name").value = entry.name;
    $("badge").hidden = ch.id === "game" || !entry;
    if (entry) $("badge").textContent = M.badge(entry);
    $("disc").classList.toggle("open", gridOpen);
    $("grid").hidden = !gridOpen;
    const from = entry ? entry.name : "";
    const problems = s.problems || {};
    $("grid").innerHTML = gridOpen ? cursorsNow().map(c => {
      const bad = problems[c.name];
      return `<div class="cell${c.own ? "" : " dim"}"><div class="im">${img(c.thumb)}</div>` +
        `<div class="t"><div title="${esc(c.name)}">${esc(c.name)}</div>${bad ? `<small class="bad">${esc(bad)}</small>`
          : `<small>${esc(c.own ? from : "Game's own")}</small>`}</div></div>`;
    }).join("") : "";
  }

  function showReport(text, bad) {
    const el = $("report");
    el.hidden = false;
    el.className = "info" + (bad ? " bad" : "");
    el.innerHTML = text;
  }

  function toast(text, undoFn) {
    undo = undoFn;
    $("tmsg").textContent = text;
    $("toast").hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { $("toast").hidden = true; undo = null; }, TOAST_MS);
  }

  function ask(what) {
    pending = what;
    if (what === "import") axidps.cursors.import(); else axidps.cursors.add();
  }

  // The host's answer to a migrate, import or add: pick the set it made, or say what went wrong.
  function onReport(r) {
    const what = pending;
    if (!what || !r) return;
    // The folder picker closed without a folder (or couldn't open): stop waiting, say nothing.
    if (r.cancelled === what) { pending = null; return; }
    if (!r.error && !r[WANTS[what]]) return;
    pending = null;
    if (r.error && what === "rename") {
      $("namesub").textContent = FAILED.rename + r.error;
      $("namesub").className = "bad";
      return;
    }
    if (r.error) {
      showReport(esc(FAILED[what] + r.error), true);
      // Don't try again on every load.
      if (what === "migrate") save(Object.assign({}, settings, {set: "game"}));
      else if (what === "import" && !settings.imported) save(Object.assign({}, settings, {imported: true}));
      return;
    }
    $("report").hidden = true;
    if (r.renamed) {
      const {from, to} = r.renamed;
      if (typeof from !== "string" || typeof to !== "string") return;
      if (shownRecent) shownRecent = shownRecent.map(x => x === from ? to : x);
      $("namesub").textContent = NAME_SUB;
      $("namesub").className = "";
      save(M.withRename(settings, from, to));
      return;
    }
    const rep = r.migrated || r.imported;
    const id = rep ? rep.set : r.added;
    if (typeof id !== "string") return;
    let next = M.withPick(settings, id);
    if (rep && M.SIZES.includes(rep.size)) next.size = rep.size;
    if (r.migrated && typeof r.migrated.colour === "string") next = M.withColour(next, r.migrated.colour);
    if (r.imported) {
      next.imported = true;
      const n = (r.imported.copied || []).length;
      showReport(`Imported ${n} cursor${n === 1 ? "" : "s"}.` +
        (r.imported.skipped || []).map(x => `<div>Skipped ${esc(x)}</div>`).join(""), false);
    }
    save(next);
  }

  function maybeAutoImport() {
    if (!settings || !state || pending || !M.shouldAutoImport(settings, state)) return;
    ask("import");
  }

  document.addEventListener("click", e => {
    if (!settings) return;
    // A pack card's menu: open or close it, or Update / Remove (the hub asks before removing).
    const mb = e.target.closest("[data-menu], [data-pack]");
    if (mb && mb.dataset.menu !== undefined) { menuFor = menuFor === mb.dataset.menu ? null : mb.dataset.menu; renderSets(); return; }
    if (mb) {
      const id = menuFor;
      menuFor = null;
      if (id) {
        if (mb.dataset.pack === "remove") removing = id;
        axidps.cursors.pack(id, mb.dataset.pack);
      }
      renderSets();
      return;
    }
    if (menuFor) { menuFor = null; renderSets(); }
    const t = e.target.closest("[data-set], [data-col], [data-all], [data-more], #disc, button");
    if (!t) return;
    if (t.dataset.set !== undefined) {
      const id = t.dataset.set;
      if (id === setId()) return;
      const before = settings;
      const set = ((state && state.sets) || []).find(x => x.id === id);
      save(M.withPick(settings, id));
      toast(`Switched to ${set ? set.name : id}.`, () => save(before));
      return;
    }
    if (t.dataset.col !== undefined) {
      if (settings.set) save(M.withColour(settings, t.dataset.col));
      return;
    }
    if (t.dataset.all !== undefined) { all = !all; renderSets(); return; }
    if (t.dataset.more !== undefined) { axidps.cursors.more(); return; }
    if (t.id === "disc") { gridOpen = !gridOpen; render(); return; }
    switch (t.id) {
      case "undo":
        if (undo) undo();
        undo = null; clearTimeout(toastTimer); $("toast").hidden = true;
        break;
      case "add": ask("add"); break;
      case "more": axidps.cursors.more(); break;
      case "open": axidps.cursors.openFolder(); break;
      case "import": ask("import"); break;
    }
  });

  function rename() {
    const el = $("name");
    const set = setId();
    const entry = ((state && state.sets) || []).find(x => x.id === set);
    if (!entry || entry.kind !== "folder" || pending) return;
    const name = el.value.trim();
    if (name === entry.name) { $("namesub").textContent = NAME_SUB; $("namesub").className = ""; return; }
    const why = M.nameProblem(name);
    $("namesub").textContent = why || NAME_SUB;
    $("namesub").className = why ? "bad" : "";
    if (why) return;
    pending = "rename";
    axidps.cursors.rename(set, name);
  }
  document.addEventListener("keydown", e => {
    if (e.key === "Escape" && menuFor) { menuFor = null; renderSets(); return; }
    if (e.target.id !== "name") return;
    if (e.key === "Enter") { e.preventDefault(); rename(); e.target.blur(); }
    if (e.key === "Escape") {
      const entry = ((state && state.sets) || []).find(x => x.id === setId());
      if (entry) e.target.value = entry.name;
      e.target.blur();
    }
  });
  document.addEventListener("change", e => { if (e.target.id === "name") rename(); });

  document.addEventListener("input", e => {
    if (!settings) return;
    if (e.target.id === "q") { query = e.target.value; renderSets(); return; }
    if (e.target.id === "size") {
      const size = M.SIZES[Number(e.target.value)];
      if (size && size !== settings.size) save(Object.assign({}, settings, {size}));
    }
  });

  // Try it: while the mouse is on a spot the game's cursor is that one, at the chosen size. The
  // host ends it by itself unless asked again, so it's asked again while the mouse stays.
  const PREVIEW_AGAIN_MS = 500;
  let previewing = null, previewAt = 0;
  function preview(name) {
    const now = Date.now();
    if (name === previewing && (!name || now - previewAt < PREVIEW_AGAIN_MS)) return;
    previewing = name; previewAt = now;
    axidps.cursors.preview(name);
  }
  document.addEventListener("mousemove", e => {
    const sp = e.target.closest && e.target.closest("[data-spot]");
    preview(sp ? sp.dataset.spot : null);
  });
  document.addEventListener("mouseleave", () => preview(null));
  window.addEventListener("blur", () => preview(null));

  axidps.on("settings", raw => {
    const first = settings === null;
    settings = M.settingsOf(raw);
    if (first) {
      shownRecent = settings.recent.slice();
      if (M.needsMigration(settings)) { pending = "migrate"; axidps.cursors.migrate(settings.choices); }
      else pick();
    }
    maybeAutoImport();
    render();
  });
  axidps.on("cursors", s => {
    state = s && typeof s === "object" ? s : null;
    if (state && state.report && settings) onReport(state.report);
    // The pack asked to be removed has gone: when it was the set, Game's own again.
    if (state && removing && settings && M.packGone(state.sets, removing)) {
      const was = removing;
      removing = null;
      if (settings.set === was) save(Object.assign({}, settings, {set: "game"}));
    }
    maybeAutoImport();
    render();
  });
})();
