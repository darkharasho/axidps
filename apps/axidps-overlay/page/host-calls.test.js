// Every `window.axidps.<name>(...)` the overlay host calls must exist on the page's window.axidps
// (ui.js). A missing one drops the host's answers silently: files and layer asks then time out
// with "no answer" in the game, while the plugin preview (its own bridge) still works.
const test = require("node:test");
const assert = require("node:assert");
const fs = require("fs");
const path = require("path");

const src = path.join(__dirname, "..", "src");
const called = new Set();
for (const f of fs.readdirSync(src).filter(f => f.endsWith(".rs"))) {
  for (const m of fs.readFileSync(path.join(src, f), "utf8").matchAll(/window\.axidps\.([A-Za-z]+)\(/g)) called.add(m[1]);
}

const ui = fs.readFileSync(path.join(__dirname, "ui.js"), "utf8");
const start = ui.indexOf("\nwindow.axidps = {");
const end = ui.indexOf("\n};", start);
const defined = new Set([...ui.slice(start, end).matchAll(/^  ([A-Za-z]+)\s*[(:]/gm)].map(m => m[1]));

test("the host's calls all have a receiver on window.axidps", () => {
  assert.ok(start > 0 && end > start, "window.axidps block not found in ui.js");
  assert.ok(called.has("files") && called.has("layer"), "host calls not found in src/*.rs");
  assert.deepStrictEqual([...called].filter(n => !defined.has(n)).sort(), []);
});
