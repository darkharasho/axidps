// Character Outline settings: shows the saved settings, saves each change and hands the result to the outline.
(function () {
  "use strict";
  const M = window.outlineModel;
  const $ = id => document.getElementById(id);
  const all = sel => [...document.querySelectorAll(sel)];
  let cur = M.normalize({});
  // Settings are addressed by path: "color", "markers.opacity", "markers.raceHeights.2".
  const get = p => p.split(".").reduce((o, k) => o[k], cur);
  function set(p, v) {
    const ks = p.split("."), last = ks.pop();
    ks.reduce((o, k) => o[k], cur)[last] = v;
  }
  // The four colour pickers: path, swatches and a title. The block's elements are ids "<path>-sw/-h/-l/-p".
  const COLOURS = [
    { p: "color", sw: M.SWATCHES }, { p: "fillColor", sw: M.SWATCHES },
    { p: "markers.color", sw: M.MARKER_SWATCHES }, { p: "markers.borderColor", sw: M.MARKER_SWATCHES },
  ];
  // The hue and lightness the sliders show, kept apart from the colour so a grey (lightness 0 or 1)
  // doesn't lose the hue and rounding doesn't make it drift.
  const hl = {};
  COLOURS.forEach(c => { hl[c.p] = [0, 0.5]; });
  const same = (a, b) => a.every((v, i) => v === b[i]);
  // Re-derive hue/lightness only when the colour isn't the one those sliders would give.
  function sync(p) { if (!same(get(p), M.color(hl[p][0], hl[p][1]))) hl[p] = toHL(get(p)); }
  const syncAll = () => COLOURS.forEach(c => sync(c.p));

  const css = c => "rgb(" + c.map(v => Math.round(v * 255)).join(",") + ")";
  // Hue and lightness that give back (about) this colour, so the sliders show where a swatch sits.
  function toHL(c) {
    const mx = Math.max(...c), mn = Math.min(...c), d = mx - mn;
    let h = 0;
    if (d > 0) {
      if (mx === c[0]) h = ((c[1] - c[2]) / d + 6) % 6;
      else if (mx === c[1]) h = (c[2] - c[0]) / d + 2;
      else h = (c[0] - c[1]) / d + 4;
    }
    return [Math.round(h * 60), (mx + mn) / 2];
  }

  function apply() {
    cur = M.normalize(cur);
    axidps.outline.set(cur);
  }
  function save() {
    apply();
    axidps.settings.set(M.toSave(cur));
    render();
  }

  // A slider's readout: whole numbers, fixed decimals, or fixed decimals with a sign.
  function fmt(el, v) {
    const f = el.dataset.fmt || "2", unit = el.dataset.unit || "";
    return (f[0] === "+" ? (v >= 0 ? "+" : "-") + Math.abs(v).toFixed(Number(f.slice(1))) : v.toFixed(Number(f))) + unit;
  }

  function render() {
    const m = cur.markers;
    for (const el of all("input[data-k]")) {
      const v = get(el.dataset.k);
      if (el.type === "checkbox") { el.checked = v; continue; }
      if (document.activeElement !== el) el.value = v;
      el.nextElementSibling.textContent = fmt(el, v);
    }
    for (const { p, sw } of COLOURS) {
      if (document.activeElement !== $(p + "-h")) $(p + "-h").value = hl[p][0];
      if (document.activeElement !== $(p + "-l")) $(p + "-l").value = hl[p][1];
      $(p + "-p").style.background = css(get(p));
      [...$(p + "-sw").children].forEach((b, i) => b.classList.toggle("on", sw[i].every((v, j) => v === get(p)[j])));
    }
    const show = {
      outline: cur.outline, border: m.border, ring: m.ring, glow: m.glow, glowHeight: m.glow && !m.fitRace,
      chevron: m.chevron, beam: m.beam, fit: m.fitRace, nofit: !m.fitRace, pip: m.pip, chevNudge: m.chevron,
      fade: m.fade, arrow: m.arrow,
    };
    for (const k in show) $("w-" + k).hidden = !show[k];
  }

  // The five race sliders, in MumbleLink order.
  M.RACES.forEach((name, i) => {
    const d = document.createElement("div");
    d.className = "row";
    d.innerHTML = '<label for="markers.raceHeights.' + i + '">' + name + '</label><input type="range" id="markers.raceHeights.' + i +
      '" data-k="markers.raceHeights.' + i + '" min="0.5" max="3.5" step="0.01" data-fmt="2"><output></output>';
    $("races").appendChild(d);
  });

  for (const el of all("input[data-k]")) {
    const p = el.dataset.k;
    if (el.type === "checkbox") el.addEventListener("change", e => { set(p, e.target.checked); save(); });
    else el.addEventListener("input", e => { set(p, Number(e.target.value)); save(); });
  }
  for (const { p, sw } of COLOURS) {
    const box = document.querySelector('.colour[data-k="' + p + '"]');
    box.innerHTML = "<h4></h4>" +
      '<div class="swatches" id="' + p + '-sw"></div>' +
      '<div class="row"><label for="' + p + '-h">Hue</label><input type="range" id="' + p + '-h" min="0" max="360" step="1"></div>' +
      '<div class="row"><label for="' + p + '-l">Lightness</label><input type="range" id="' + p + '-l" min="0" max="1" step="0.01"></div>' +
      '<div class="preview" id="' + p + '-p"></div>';
    box.firstChild.textContent = box.dataset.title;
    sw.forEach(c => {
      const b = document.createElement("button");
      b.className = "sw"; b.style.background = css(c); b.title = css(c);
      b.addEventListener("click", () => { set(p, c.slice()); hl[p] = toHL(get(p)); save(); });
      $(p + "-sw").appendChild(b);
    });
    const fromSliders = () => {
      hl[p] = [Number($(p + "-h").value), Number($(p + "-l").value)];
      set(p, M.color(hl[p][0], hl[p][1])); save();
    };
    $(p + "-h").addEventListener("input", fromSliders);
    $(p + "-l").addEventListener("input", fromSliders);
  }

  // The saved settings arrive on load and whenever they change; apply them every time.
  axidps.on("settings", s => { cur = M.normalize(s); syncAll(); apply(); render(); });
  cur = M.normalize(axidps.settings.get());
  syncAll();
  apply();
  render();
})();
