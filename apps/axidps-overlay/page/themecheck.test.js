const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const C = require("./themecheck.js");
const FIX = path.join(__dirname, "../../../crates/axidps-plugins/tests/theme-fixtures.json");

test("every shared fixture", () => {
  const cases = JSON.parse(fs.readFileSync(FIX, "utf8"));
  assert.ok(cases.length >= 60);
  for (const c of cases) {
    const r = C.check(JSON.stringify(c.theme), c.packFonts);
    assert.strictEqual(r.ok, c.ok, c.name);
    if (r.ok) assert.deepStrictEqual(r.warnings, c.warnings || [], c.name);
    else assert.deepStrictEqual(r.problems, c.problems || [], c.name);
  }
});
test("bar mix", () => {
  assert.strictEqual(C.barMix("#000000", "#ffffff", 1), "#ffffff");
  assert.strictEqual(C.barMix("#12151b", "#7aa2f7", C.FLAT_STRENGTH), "#29344b");
});
test("not JSON", () => {
  assert.deepStrictEqual(C.check("{", []).ok, false);
  assert.match(C.check("{", []).problems[0], /^theme: not valid JSON/);
});
test("size is UTF-8 bytes", () => {
  const r = C.check(JSON.stringify({label: "é".repeat(5000)}), []);
  assert.deepStrictEqual(r.problems, ["theme: 10012 bytes, at most 8192"]);
});
test("format, booleans and non-objects", () => {
  assert.deepStrictEqual(C.check("[]", []).problems, ["theme: must be a JSON object"]);
  assert.deepStrictEqual(C.check('{"format":true}', []).problems.slice(0, 1), ["format: must be 1 or 2"]);
  assert.deepStrictEqual(C.check('{"format":3}', []).problems, ["format: needs a newer AxiDPS"]);
  assert.deepStrictEqual(C.check('{"format":-1}', []).problems.slice(0, 1), ["format: must be 1 or 2"]);
});
test("contrast and blood", () => {
  assert.strictEqual(Math.round(C.contrast("#000000", "#ffffff")), 21);
  assert.deepStrictEqual(C.bloodFrom("#e00000", "#6e0000"),
    {from: "#1c0000", to: "#580000", end: "#be0000", meFrom: "#2c0000", meTo: "#790000", meEnd: "#e42020"});
  assert.strictEqual(C.CLASSES.length, 9);
  assert.strictEqual(C.DEFAULT_CLASS.length, 9);
});
