// The sample plugin's timer window (see timer.html).
"use strict";
let left = 45, lead = 10;
axidps.on("settings", s => {
  document.body.classList.toggle("big", s.big === true);
  lead = Number.isFinite(s.lead) ? s.lead : 10;
  document.querySelector(".next").textContent = `Next: phase 2 · warning at ${lead} s` + (s.sound && s.sound !== "None" ? ` (${s.sound})` : "");
});
axidps.on("hotkey", h => { if (h && h.id === "reset") left = 45; });
setInterval(() => {
  left = left > 0 ? left - 1 : 45;
  document.querySelector(".clock").textContent = `0:${String(left).padStart(2, "0")}`;
}, 1000);
