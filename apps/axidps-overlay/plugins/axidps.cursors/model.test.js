const test = require("node:test");
const assert = require("node:assert");
const M = require("./model.js");

const state = {
  files: [{ name: "a.cur", thumb: "data:a", error: null }, { name: "bad.cur", thumb: null, error: "damaged" }],
  game: [{ id: "00000000000000aa", thumb: "data:g1" }, { id: "00000000000000bb", thumb: "data:g2" }],
  problems: { "00000000000000bb": "file missing" },
  cc: { found: true, enabled: false },
};

test("rows: one per game cursor, in order, with the choice and any problem", () => {
  const r = M.rows(state, { "00000000000000bb": { file: "gone.cur", size: 64, hotspot: null } });
  assert.deepStrictEqual(r.map(x => x.id), ["00000000000000aa", "00000000000000bb"]);
  assert.deepStrictEqual(r[0], { id: "00000000000000aa", label: "Cursor 1", gameThumb: "data:g1", file: null, fileThumb: null, size: 48, problem: null });
  assert.deepStrictEqual(r[1], { id: "00000000000000bb", label: "Cursor 2", gameThumb: "data:g2", file: "gone.cur", fileThumb: null, size: 64, problem: "file missing" });
  const named = Object.assign({}, M.NAMES); M.NAMES["00000000000000aa"] = "Arrow";
  assert.strictEqual(M.rows(state, {})[0].label, "Arrow");
  for (const k of Object.keys(M.NAMES)) if (!(k in named)) delete M.NAMES[k];
  assert.deepStrictEqual(M.rows(null, {}), []);
});

test("rows: a chosen file's thumbnail comes from the folder list", () => {
  const r = M.rows(state, { "00000000000000aa": { file: "a.cur", size: 48, hotspot: null } });
  assert.strictEqual(r[0].fileThumb, "data:a");
});

test("withChoice sets, keeps the hotspot only for the same file, and removes", () => {
  const c0 = { "00000000000000aa": { file: "a.cur", size: 48, hotspot: [3, 4] } };
  assert.deepStrictEqual(M.withChoice(c0, "00000000000000aa", "a.cur", 64)["00000000000000aa"], { file: "a.cur", size: 64, hotspot: [3, 4] });
  assert.deepStrictEqual(M.withChoice(c0, "00000000000000aa", "b.cur", 48)["00000000000000aa"], { file: "b.cur", size: 48, hotspot: null });
  assert.deepStrictEqual(M.withChoice(c0, "00000000000000aa", null, 48), {});
  assert.deepStrictEqual(c0["00000000000000aa"].hotspot, [3, 4], "the old object is untouched");
  assert.deepStrictEqual(M.withChoice({}, "00000000000000cc", "a.cur", 50)["00000000000000cc"].size, 48, "bad size: 48");
});

test("shouldAutoImport: only a fresh setup with Custom Cursors found", () => {
  assert.strictEqual(M.shouldAutoImport({}, state), true);
  assert.strictEqual(M.shouldAutoImport({ imported: true }, state), false);
  assert.strictEqual(M.shouldAutoImport({ choices: { x: {} } }, state), false);
  assert.strictEqual(M.shouldAutoImport({}, Object.assign({}, state, { cc: { found: false, enabled: false } })), false);
  assert.strictEqual(M.shouldAutoImport({}, null), false);
});

test("usable files: those without an error", () => {
  assert.deepStrictEqual(M.usableFiles(state).map(f => f.name), ["a.cur"]);
});
