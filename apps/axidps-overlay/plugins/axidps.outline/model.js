// The outline settings: defaults and limits. Loads under node (tests) and in the frame (window.outlineModel).
(function (root) {
  "use strict";
  const DEFAULT = [0.2, 1, 0.9];
  const SWATCHES = [DEFAULT, [1, 1, 1], [1, 1, 0.2], [1, 0.55, 0.1], [1, 0.2, 0.2], [1, 0.2, 1], [0.25, 0.4, 1], [0.2, 1, 0.3]];
  const num = v => typeof v === "number" && Number.isFinite(v);
  const clamp = (v, lo, hi, d) => (num(v) ? Math.min(hi, Math.max(lo, v)) : d);
  // Three numbers, each clamped to 0-1; anything else takes the default whole.
  const colour = (v, d = DEFAULT) => (Array.isArray(v) && v.length === 3 && v.every(num) ? v.map(c => clamp(c, 0, 1, 0)) : d.slice());
  const flag = (v, d) => (typeof v === "boolean" ? v : d);
  const MARKER_DEFAULT = [0.16, 0.92, 0.78];
  const MARKER_SWATCHES = [MARKER_DEFAULT, ...SWATCHES.slice(1)];
  const RACES = ["Asura", "Charr", "Human", "Norn", "Sylvari"];
  const RACE_HEIGHTS = [1.05, 2.35, 2.05, 2.75, 2.0];

  // The on-screen markers. Ranges match the host's; a missing object means every element off.
  function normalizeMarkers(o) {
    o = o && typeof o === "object" && !Array.isArray(o) ? o : {};
    const fadeNear = clamp(o.fadeNear, 0.5, 30, 3);
    return {
      ring: flag(o.ring, false), glow: flag(o.glow, false), chevron: flag(o.chevron, false),
      beam: flag(o.beam, false), pip: flag(o.pip, false),
      color: colour(o.color, MARKER_DEFAULT), opacity: clamp(o.opacity, 0.05, 1, 0.9),
      border: flag(o.border, true), borderColor: colour(o.borderColor, [1, 1, 1]),
      borderWidth: clamp(o.borderWidth, 0.5, 8, 2),
      ringRadius: clamp(o.ringRadius, 0.2, 2.5, 0.6),
      glowWidth: clamp(o.glowWidth, 0.4, 2, 1), glowAmount: clamp(o.glowAmount, 0, 2, 0.5),
      glowHeight: clamp(o.glowHeight, 0.8, 3.2, 1.9),
      fitRace: flag(o.fitRace, true),
      raceHeights: Array.isArray(o.raceHeights) && o.raceHeights.length === 5 && o.raceHeights.every(num)
        ? o.raceHeights.map(h => clamp(h, 0.5, 3.5, 2.05)) : RACE_HEIGHTS.slice(),
      pipBase: clamp(o.pipBase, 0, 3.5, 2.2), chevronBase: clamp(o.chevronBase, 0, 3.5, 2.2),
      pipNudge: clamp(o.pipNudge, -0.5, 1.5, 0.2), chevronNudge: clamp(o.chevronNudge, -0.5, 1.5, 0.45),
      chevronSize: clamp(o.chevronSize, 8, 80, 24),
      beamHeight: clamp(o.beamHeight, 0.5, 6, 3), beamWidth: clamp(o.beamWidth, 2, 40, 12),
      fade: flag(o.fade, true), fadeNear,
      fadeFar: Math.max(clamp(o.fadeFar, 1, 60, 14), fadeNear + 0.5),
      arrow: flag(o.arrow, true), arrowSize: clamp(o.arrowSize, 8, 48, 18),
      hideMap: flag(o.hideMap, true), hideUnfocused: flag(o.hideUnfocused, true),
    };
  }

  // `on` is always true: the plugin's switch in the hub turns the outline on and off (switched off,
  // this page doesn't run). An `on` saved before that is ignored.
  function normalize(o) {
    o = o && typeof o === "object" && !Array.isArray(o) ? o : {};
    return {
      on: true, color: colour(o.color), thickness: clamp(o.thickness, 1, 8, 3),
      fill: clamp(o.fill, 0, 0.6, 0.15), fillColor: colour(o.fillColor), pve: flag(o.pve, true), wvw: flag(o.wvw, true),
      outline: flag(o.outline, true), markers: normalizeMarkers(o.markers),
    };
  }

  // HSL with saturation 1: h in degrees (0-360), l 0-1. Channels rounded to 3 decimals.
  function color(h, l) {
    const f = n => {
      const k = (n + h / 30) % 12;
      const v = l - (1 - Math.abs(2 * l - 1)) / 2 * Math.max(-1, Math.min(k - 3, 9 - k, 1));
      return Math.round(Math.min(1, Math.max(0, v)) * 1000) / 1000 + 0;
    };
    return [f(0), f(8), f(4)];
  }

  // What gets saved: the settings without `on`.
  function toSave(o) {
    const out = Object.assign({}, o);
    delete out.on;
    return out;
  }

  const api = { normalize, toSave, color, SWATCHES, MARKER_SWATCHES, RACES };
  if (typeof module !== "undefined" && module.exports) module.exports = api; else root.outlineModel = api;
})(typeof window !== "undefined" ? window : this);
