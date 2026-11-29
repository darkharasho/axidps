const test = require("node:test");
const assert = require("node:assert");
const m = require("./model.js");

const OFF_MARKERS = {
  ring: false, glow: false, chevron: false, beam: false, pip: false,
  color: [0.16, 0.92, 0.78], opacity: 0.9, border: true, borderColor: [1, 1, 1], borderWidth: 2,
  ringRadius: 0.6, glowWidth: 1, glowAmount: 0.5, glowHeight: 1.9, fitRace: true,
  raceHeights: [1.05, 2.35, 2.05, 2.75, 2.0], pipBase: 2.2, chevronBase: 2.2, pipNudge: 0.2,
  chevronNudge: 0.45, chevronSize: 24, beamHeight: 3, beamWidth: 12, fade: true, fadeNear: 3, fadeFar: 14,
  arrow: true, arrowSize: 18, hideMap: true, hideUnfocused: true,
};

test("normalize fills defaults and clamps", () => {
  assert.deepStrictEqual(m.normalize({}), { on: true, color: [0.2, 1, 0.9], thickness: 3, fill: 0.15,
    fillColor: [0.2, 1, 0.9], pve: true, wvw: true, outline: true, markers: OFF_MARKERS });
  const n = m.normalize({ on: true, thickness: 20, fill: -1, color: [2, "x", 0.5] });
  assert.strictEqual(n.thickness, 8); assert.strictEqual(n.fill, 0);
  assert.deepStrictEqual(n.color, [0.2, 1, 0.9]);   // a bad colour takes the default whole
});
test("normalize clamps colour channels and ignores wrong types", () => {
  const n = m.normalize({ color: [2, -1, 0.5], on: "yes", pve: 0, wvw: false, thickness: "5", fill: 9 });
  assert.deepStrictEqual(n.color, [1, 0, 0.5]);
  assert.strictEqual(n.on, true); assert.strictEqual(n.pve, true); assert.strictEqual(n.wvw, false);
  assert.strictEqual(n.thickness, 3); assert.strictEqual(n.fill, 0.6);
  assert.deepStrictEqual(m.normalize(null).color, [0.2, 1, 0.9]);
  assert.deepStrictEqual(m.normalize({ color: [1, 1] }).color, [0.2, 1, 0.9]);
});
test("color(h, l) is HSL at full saturation", () => {
  assert.deepStrictEqual(m.color(0, 0.5), [1, 0, 0]);
  assert.deepStrictEqual(m.color(120, 0.5), [0, 1, 0]);
  assert.deepStrictEqual(m.color(0, 1), [1, 1, 1]);
});
test("first swatch is the default colour", () => {
  assert.deepStrictEqual(m.SWATCHES[0], [0.2, 1, 0.9]);
  assert.strictEqual(m.SWATCHES.length, 8);
});
test("the hub switch turns the outline on and off, so on is always true and never saved", () => {
  assert.strictEqual(m.normalize({ on: false }).on, true);
  const kept = m.toSave(m.normalize({ on: false, thickness: 5 }));
  assert.ok(!("on" in kept));
  assert.strictEqual(kept.thickness, 5);
});

test("marker defaults: every element off, the rest as the arcdps addon", () => {
  const n = m.normalize({});
  assert.deepStrictEqual(n.markers, OFF_MARKERS);
  assert.strictEqual(n.outline, true);
});
test("markers clamp and keep fadeFar above fadeNear", () => {
  const n = m.normalize({ markers: { opacity: 0, fadeNear: 30, fadeFar: 2, raceHeights: [9, 9, 9, 9, 9] } }).markers;
  assert.strictEqual(n.opacity, 0.05);
  assert.strictEqual(n.fadeFar, 30.5);
  assert.deepStrictEqual(n.raceHeights, [3.5, 3.5, 3.5, 3.5, 3.5]);
});
test("raceHeights and marker colours that are malformed take the default whole", () => {
  const n = m.normalize({ markers: { raceHeights: [1, 1, 1, 1], color: [1, 1], borderColor: [0, "x", 0], ring: "yes", pipNudge: -9 } }).markers;
  assert.deepStrictEqual(n.raceHeights, OFF_MARKERS.raceHeights);
  assert.deepStrictEqual(n.color, [0.16, 0.92, 0.78]);
  assert.deepStrictEqual(n.borderColor, [1, 1, 1]);
  assert.strictEqual(n.ring, false);
  assert.strictEqual(n.pipNudge, -0.5);
});
test("a settings object saved before markers normalises with the outline on and no markers", () => {
  const n = m.normalize({ color: [1, 0, 0], thickness: 4 });
  assert.deepStrictEqual(n.color, [1, 0, 0]); assert.strictEqual(n.thickness, 4);
  assert.strictEqual(n.outline, true);
  for (const k of ["ring", "glow", "chevron", "beam", "pip"]) assert.strictEqual(n.markers[k], false);
  assert.strictEqual(m.normalize({ outline: false }).outline, false);
});
test("MARKER_SWATCHES starts with the marker default, then the other seven", () => {
  assert.deepStrictEqual(m.MARKER_SWATCHES[0], [0.16, 0.92, 0.78]);
  assert.deepStrictEqual(m.MARKER_SWATCHES.slice(1), m.SWATCHES.slice(1));
  assert.deepStrictEqual(m.RACES, ["Asura", "Charr", "Human", "Norn", "Sylvari"]);
});
