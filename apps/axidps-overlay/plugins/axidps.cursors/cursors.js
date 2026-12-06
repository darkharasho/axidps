// Cursors: lists the game's cursors with the file chosen for each, saves each change and hands
// the choices to axidps, which swaps the cursors in game.
(function () {
  "use strict";
  const M = window.cursorsModel;
  const $ = id => document.getElementById(id);
  const esc = axidps.esc;
  let settings = null; // {choices, imported}, once the saved settings arrive
  let state = null;    // the host's state
  let open = null;     // the game cursor id whose file grid is open
  let importing = false;

  function save(next) {
    settings = Object.assign({}, settings, next);
    axidps.settings.set(settings);
    axidps.cursors.set(settings.choices || {});
    render();
  }

  function thumb(src, alt) {
    return src ? `<img src="${esc(src)}" alt="">` : esc(alt);
  }

  function render() {
    const s = state || {};
    const cc = s.cc || {};
    $("note").hidden = !cc.enabled;
    $("import").hidden = !cc.found;
    const choices = (settings && settings.choices) || {};
    const rows = M.rows(state, choices);
    $("empty").hidden = rows.length > 0;
    const groups = M.groups(state);
    const any = groups.some(g => g.files.length);
    $("rows").innerHTML = rows.map(r => {
      const sub = r.problem ? `<small class="bad">${esc(r.problem)}</small>`
        : `<small>${esc(r.file ? r.fileLabel + (r.packName ? " · " + r.packName : "") : "game's own")}</small>`;
      const sizes = r.file ? `<div class="sizes">${M.SIZES.map(z =>
        `<button data-size="${z}" data-id="${esc(r.id)}" class="${z === r.size ? "on" : ""}">${z}</button>`).join("")}</div>` : "<div></div>";
      const row = `<div class="row">
        <div class="thumb" data-tip="the game's cursor">${thumb(r.gameThumb, "?")}</div>
        <div class="arrow">→</div>
        <div class="thumb" data-pick="${esc(r.id)}" data-tip="pick a file">${r.file ? thumb(r.fileThumb, "?") : "game"}</div>
        <div class="name">${esc(r.label)}${sub}</div>
        ${sizes}
      </div>`;
      if (open !== r.id) return row;
      // The player's own files, then each plugin's pack under its name (only once there is one).
      const pick = (f, plugin) => {
        const on = f.name === r.file && plugin === r.plugin;
        return `<div class="pick ${on ? "on" : ""}" data-id="${esc(r.id)}" data-file="${esc(f.name)}" data-plugin="${esc(plugin || "")}">
          <div class="thumb">${thumb(f.thumb, "?")}</div><span>${esc(M.fileLabel(f.name))}</span></div>`;
      };
      const picks = [`<div class="pick ${r.file ? "" : "on"}" data-id="${esc(r.id)}" data-file=""><div class="thumb">game</div><span>Game's own</span></div>`];
      for (const g of groups) {
        if (!g.files.length) continue;
        if (groups.length > 1) picks.push(`<div class="ghead">${esc(g.name || "Your files")}</div>`);
        for (const f of g.files) picks.push(pick(f, g.plugin));
      }
      const none = any ? "" : `<div class="info">No cursor files yet. Put .cur or .png files in the folder (Open folder), or get a cursor pack from the plugin store.</div>`;
      return row + `<div class="grid">${picks.join("")}${none}</div>`;
    }).join("");
  }

  function showReport(r) {
    const el = $("report");
    el.hidden = false;
    if (r.error) { el.textContent = "Couldn't import: " + r.error; return; }
    const n = Object.keys(r.choices || {}).length;
    const skipped = (r.skipped || []).map(x => `<div>Skipped ${esc(x)}</div>`).join("");
    el.innerHTML = `Imported ${n} cursor${n === 1 ? "" : "s"}.${skipped}`;
  }

  document.addEventListener("click", e => {
    const t = e.target.closest("[data-pick], [data-file], [data-size], button");
    if (!t || !settings) return;
    const choices = settings.choices || {};
    if (t.dataset.pick) { open = open === t.dataset.pick ? null : t.dataset.pick; render(); return; }
    if (t.dataset.file !== undefined) {
      const id = t.dataset.id, was = choices[id];
      open = null;
      save({choices: M.withChoice(choices, id, t.dataset.file || null, was ? was.size : 48, t.dataset.plugin || null)});
      return;
    }
    if (t.dataset.size) {
      const id = t.dataset.id, was = choices[id];
      if (was) save({choices: M.withChoice(choices, id, was.file, Number(t.dataset.size), was.plugin || null)});
      return;
    }
    switch (t.id) {
      case "open": axidps.cursors.openFolder(); break;
      case "refresh": axidps.cursors.refresh(); break;
      case "import":
        if (Object.keys(choices).length) { $("ask").hidden = false; break; }
        importing = true; axidps.cursors.import(); break;
      case "yes": $("ask").hidden = true; importing = true; axidps.cursors.import(); break;
      case "no": $("ask").hidden = true; break;
    }
  });

  axidps.on("settings", s => {
    const first = settings === null;
    settings = {choices: (s && s.choices) || {}, imported: !!(s && s.imported)};
    if (first) axidps.cursors.set(settings.choices);
    maybeAutoImport();
    render();
  });
  axidps.on("cursors", s => {
    state = s;
    if (s && s.report && importing) {
      importing = false;
      showReport(s.report);
      if (!s.report.error) save({choices: s.report.choices || {}, imported: true});
    }
    maybeAutoImport();
    render();
  });

  function maybeAutoImport() {
    if (!settings || !state || importing || !M.shouldAutoImport(settings, state)) return;
    importing = true;
    axidps.cursors.import();
  }
})();
