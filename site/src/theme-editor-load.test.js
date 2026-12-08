// node --test site/src/theme-editor-load.test.js
import {test} from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {createRequire} from "node:module";
import vm from "node:vm";

const require = createRequire(import.meta.url);
const PAGE = new URL("../../apps/axidps-overlay/page/", import.meta.url);
const T = require(new URL("themes.js", PAGE).pathname);
const E = require(new URL("theme-edit.js", PAGE).pathname);
// The site's package is ESM, so the browser script is run as the page runs it.
const L = vm.runInNewContext(readFileSync(new URL("theme-editor-load.js", import.meta.url), "utf8") + ";axidpsThemeEditorLoad", {});

const midnight = () => JSON.parse(JSON.stringify(T.BUILTIN[0]));
const mine = () => Object.assign(midnight(), {id: "my-dusk", label: "My dusk"});

test("nothing kept starts a new theme from Midnight", () => {
  for (const kept of [null, undefined, ""]) {
    const r = L.startFile(kept, E, T);
    assert.equal(r.from, "new");
    assert.equal(r.lost, undefined);
    assert.equal(r.file.id, "my-theme");
    assert.deepEqual(r.file.colours, T.BUILTIN[0].colours);
  }
});

test("a kept theme that checks comes back as it was", () => {
  const f = mine();
  const r = L.startFile(JSON.stringify(f), E, T);
  assert.equal(r.from, "kept");
  assert.deepEqual(r.file, f);
});

test("a kept theme that no longer checks but compiles is kept", () => {
  // A font the check refuses (not bundled), which compile still draws with a fallback.
  const f = Object.assign(mine(), {font: "Comic Sans", size: 99});
  assert.ok(E.fromFileText(JSON.stringify(f)).error);
  const r = L.startFile(JSON.stringify(f), E, T);
  assert.equal(r.from, "kept");
  assert.equal(r.file.font, "Comic Sans");
});

test("a kept theme that doesn't compile, or isn't JSON, gives Midnight, never a blank page", () => {
  const broken = Object.assign(mine(), {colours: {bg: "#000000"}});
  for (const kept of [JSON.stringify(broken), "{not json", "[1,2]", "42", "null", JSON.stringify(Object.assign(mine(), {id: "Bad Id!"}))]) {
    const r = L.startFile(kept, E, T);
    assert.equal(r.from, "lost", kept);
    assert.equal(r.lost, kept, "the unreadable text comes back to be kept aside");
    assert.equal(r.file.id, "my-theme");
    assert.ok(T.compile(r.file).id === "my-theme");
  }
});

test("files over 8 KB are too big", () => {
  assert.equal(L.MAX_FILE_BYTES, 8192);
  assert.equal(L.tooBig(0), false);
  assert.equal(L.tooBig(8192), false);
  assert.equal(L.tooBig(8193), true);
  assert.equal(L.tooBig(9 * 1024), true);
  assert.equal(L.tooBig(NaN), true);
});

test("start from a built-in theme gives an editable copy that checks", () => {
  for (const b of T.BUILTIN) {
    const r = L.fromBuiltin(b.id, E, T);
    assert.equal(r.label, b.label);
    assert.equal(r.file.id, b.id + "-copy");
    assert.equal(r.file.label, b.label + " copy");
    assert.deepEqual(r.file.colours, b.colours);
    assert.notEqual(r.file, b);
    // It opens as kept work after a reload.
    assert.equal(L.startFile(JSON.stringify(r.file), E, T).from, "kept", b.id);
  }
  assert.equal(L.fromBuiltin("nope", E, T), null);
});
