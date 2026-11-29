// My Plugin: the top players by DPS. Replace the render with what your window shows.
"use strict";

const list = document.querySelector(".list");
let feed = null;
let rows = 5;

function render() {
  const players = feed && !feed.cleared ? feed.players || [] : [];
  if (!players.length) {
    list.innerHTML = `<div class="empty">${axidps.esc(axidps.emptyText(feed))}</div>`;
    return;
  }
  // Names come from other players: escape them before they go into HTML.
  list.innerHTML = players.slice(0, rows).map(p => `
    <div class="row${p.me ? " me" : ""}">
      <span class="name" style="color:${axidps.profColor(p.prof)}">${axidps.esc(p.name)}</span>
      <span class="value">${axidps.fmt(p.dps)}</span>
    </div>`).join("");
}

// The live feed (needs "fight"). null until core sends one.
axidps.on("fight", f => {
  feed = f;
  const st = axidps.fightStatus(f);
  axidps.window.setStatus(st.text, {live: st.live});
  render();
});

// This window's settings, including the manifest's hub options (here: rows).
axidps.on("settings", s => {
  rows = Number.isFinite(s.rows) ? s.rows : 5;
  render();
});

// Newer events: check they exist so the plugin still loads on an older axidps.
// if ((axidps.events || []).includes("squad")) axidps.on("squad", sq => { ... });
// if (typeof axidps.world === "object") axidps.world.set([{at: "self", shape: "ring"}]);
