const test = require("node:test");
const assert = require("node:assert");
const H = require("./hub-model.js");

const item = (id, kind, open, extra) => Object.assign({id, key: id, name: id[0].toUpperCase() + id.slice(1), note: "", kind, open}, extra);

test("tabFor maps old tabs", () => {
  for (const t of ["windows", "tables"]) assert.strictEqual(H.tabFor(t), "windows");
  for (const t of ["store", "plugins"]) assert.strictEqual(H.tabFor(t), "plugins");
  for (const t of ["appearance", "settings", "updates", "options"]) assert.strictEqual(H.tabFor(t), "options");
  assert.strictEqual(H.tabFor("nope"), "windows");
});

test("hubSize clamps to the screen", () => {
  assert.deepStrictEqual(H.hubSize([2560, 1440]), [1040, 680]);
  assert.deepStrictEqual(H.hubSize([1280, 720]), [1040, 640]);
  assert.deepStrictEqual(H.hubSize([1024, 600]), [944, 520]);
  assert.deepStrictEqual(H.hubSize([400, 300]), [480, 360]);
});

test("windowList orders by kind and splits hidden", () => {
  const r = H.windowList([item("meter", "builtin", true), item("p1", "plugin", true),
    item("c1", "custom", true), item("fight", "builtin", false)], []);
  assert.deepStrictEqual(r.onScreen.map(x => x.id), ["meter", "c1", "p1"]);
  assert.deepStrictEqual(r.hidden.map(x => x.id), ["fight"]);
  assert.strictEqual(r.onScreen[0].joinedTo, null);
  assert.strictEqual(r.onScreen[0].depth, 0);
});

test("windowList nests joined windows under the group head", () => {
  const items = [item("support", "builtin", true), item("fight", "builtin", true), item("meter", "builtin", true)];
  const groups = [{id: 1, cells: [{k: "support", r: 0, c: 1}, {k: "meter", r: 0, c: 0}]}];
  const r = H.windowList(items, groups).onScreen;
  assert.deepStrictEqual(r.map(x => x.id), ["fight", "meter", "support"]);
  assert.strictEqual(r[2].depth, 1);
  assert.strictEqual(r[2].joinedTo, "Meter");
  assert.strictEqual(r[2].note, "Joined to Meter");
  assert.strictEqual(r[1].depth, 0);
});

test("showBlock gives the reason", () => {
  assert.strictEqual(H.showBlock({open: false, openCount: 14, cap: 14, atlasFull: false}),
    "axidps can show 14 windows at once. Hide one first.");
  assert.strictEqual(H.showBlock({open: false, openCount: 3, cap: 14, atlasFull: true}), "No room for more windows");
  assert.strictEqual(H.showBlock({open: true, openCount: 14, cap: 14, atlasFull: true}), "");
  assert.strictEqual(H.showBlock({open: false, openCount: 3, cap: 14, atlasFull: false}), "");
});

test("moveItem moves without touching the input", () => {
  const a = ["a", "b", "c"];
  assert.deepStrictEqual(H.moveItem(a, 0, 2), ["b", "c", "a"]);
  assert.deepStrictEqual(a, ["a", "b", "c"]);
  const b = ["a"];
  const out = H.moveItem(b, 0, 5);
  assert.deepStrictEqual(out, ["a"]);
  assert.notStrictEqual(out, b);
});

test("selected falls back to the meter", () => {
  const rows = {onScreen: [{id: "meter"}, {id: "c1"}], hidden: [{id: "fight"}]};
  assert.strictEqual(H.selected("c1", rows), "c1");
  assert.strictEqual(H.selected("fight", rows), "fight");
  assert.strictEqual(H.selected("gone", rows), "meter");
});

const sc = (id, action, extra) => Object.assign({id, title: id, author: "au", version: "1.0.0", description: "d",
  trust: "verified", uses: [{text: "Reads fights.", deep: false}], action, note: "", bad: false, busy: false}, extra);
const inst = (id, bundled, extra) => ({id, bundled: !!bundled, card: Object.assign({title: id, author: "", version: "0.1.0",
  lines: ["Reads fights."], action: "disable", reason: "", label: "", reload: false}, extra)});

test("pluginRows merges an installed store plugin into one row", () => {
  const {rows} = H.pluginRows([sc("a.b", "installed")], [inst("a.b")], "all", "");
  assert.strictEqual(rows.length, 1);
  assert.strictEqual(rows[0].toggle, "disable");
  assert.strictEqual(rows[0].store, "installed");
  assert.strictEqual(rows[0].remove, true);
  assert.strictEqual(rows[0].local, false);
});

test("pluginRows keeps the testers' marks", () => {
  const {rows} = H.pluginRows([sc("a.b", "install", {hidden: true, preview: true}), sc("c.d", "install")], [], "all", "");
  assert.deepStrictEqual(rows.map(r => [r.id, r.hidden, r.preview]), [["a.b", true, true], ["c.d", false, false]]);
});

test("a local plugin gets no Remove", () => {
  const {rows} = H.pluginRows([], [inst("mine")], "all", "");
  assert.strictEqual(rows[0].local, true);
  assert.strictEqual(rows[0].remove, false);
  assert.deepStrictEqual(rows[0].uses, [{text: "Reads fights.", deep: false}]);
});

test("a store plugin not installed has no toggle", () => {
  const {rows} = H.pluginRows([sc("a.b", "install")], [], "all", "");
  assert.strictEqual(rows[0].toggle, null);
  assert.strictEqual(rows[0].store, "install");
  assert.strictEqual(rows[0].remove, false);
});

test("counts match the rows under each filter", () => {
  const cards = [sc("up", "update"), sc("in", "installed"), sc("new", "install")];
  const list = [inst("up"), inst("in"), inst("mine")];
  const r = H.pluginRows(cards, list, "all", "");
  assert.deepStrictEqual(r.counts, {all: 4, installed: 3, updates: 1, dev: 0});
  assert.deepStrictEqual(r.rows.map(x => x.id), ["up", "in", "new", "mine"]);
  assert.strictEqual(H.pluginRows(cards, list, "installed", "").rows.length, 3);
  assert.deepStrictEqual(H.pluginRows(cards, list, "updates", "").rows.map(x => x.id), ["up"]);
  assert.deepStrictEqual(H.pluginRows(cards, list, "updates", "").counts, r.counts);
});

test("a tag narrows the rows on top of the status filter; tags are counted over everything", () => {
  const cards = [sc("a", "installed", {tags: ["WvW", "Squad"]}), sc("b", "install", {tags: ["wvw"]}),
    sc("c", "install", {tags: ["PvE"]})];
  const list = [inst("a"), inst("mine")];
  const r = H.pluginRows(cards, list, "all", "", true, "WVW");
  assert.deepStrictEqual(r.tags, [{tag: "PvE", n: 1}, {tag: "Squad", n: 1}, {tag: "WvW", n: 2}]);
  assert.strictEqual(r.tag, "WvW");
  assert.deepStrictEqual(r.rows.map(x => x.id), ["a", "b"]);
  assert.deepStrictEqual(r.counts, {all: 4, installed: 2, updates: 0, dev: 0});
  assert.deepStrictEqual(H.pluginRows(cards, list, "installed", "", true, "wvw").rows.map(x => x.id), ["a"]);
  // No tag: every row. A tag no row carries (say, after a search): no rows, the tag kept as given.
  const none = H.pluginRows(cards, list, "all", "", true, "");
  assert.strictEqual(none.rows.length, 4);
  assert.strictEqual(none.tag, "");
  const gone = H.pluginRows(cards, list, "all", "", true, "Raids");
  assert.strictEqual(gone.rows.length, 0);
  assert.strictEqual(gone.tag, "Raids");
});

test("pluginRows carries the thumbnail, media, tags and page details", () => {
  const media = {thumbnail: "thumb", screenshots: ["shot0"], readme: "readme", readmeImages: {"a.png": "img0"}};
  const can = [{text: "Reads fights.", deep: false}];
  const {rows} = H.pluginRows([sc("a.b", "update", {media, tags: ["logs"], icon: "download", repo: "o/a", can,
    network: ["dps.report"], have: "0.9.0"})], [inst("a.b")], "all", "");
  assert.deepStrictEqual([rows[0].thumbnail, rows[0].media, rows[0].tags, rows[0].icon, rows[0].repo, rows[0].can,
    rows[0].network, rows[0].have], ["thumb", media, ["logs"], "download", "o/a", can, ["dps.report"], "0.9.0"]);
  // A card without media (an older host) and a local plugin: no thumbnail, the plug glyph.
  const r2 = H.pluginRows([sc("c.d", "install")], [inst("mine")], "all", "").rows;
  for (const r of r2) {
    assert.strictEqual(r.thumbnail, null);
    assert.deepStrictEqual(r.media, {thumbnail: null, screenshots: [], cursors: [], readme: null, readmeImages: {}});
    assert.deepStrictEqual(r.tags, []);
    assert.strictEqual(r.icon, "plug");
  }
  assert.deepStrictEqual(r2[0].can, r2[0].uses);
  assert.deepStrictEqual(r2[1].can, [{text: "Reads fights.", deep: false}]);
  assert.strictEqual(r2[1].have, "0.1.0");
});

test("query filters local rows by name", () => {
  const list = [inst("alpha", false, {title: "Alpha"}), inst("beta", false, {title: "Beta"})];
  assert.deepStrictEqual(H.pluginRows([], list, "all", "alp").rows.map(x => x.id), ["alpha"]);
});

test("unverified store rows are unchecked", () => {
  const {rows} = H.pluginRows([sc("x", "install", {trust: "unverified"}), sc("y", "install")], [], "all", "");
  assert.strictEqual(rows[0].unchecked, true);
  assert.strictEqual(rows[1].unchecked, false);
});

test("bundled plugins are not local and credit axidps", () => {
  const {rows} = H.pluginRows([], [inst("core", true)], "all", "");
  assert.strictEqual(rows[0].local, false);
  assert.strictEqual(rows[0].author, "axidps");
  assert.strictEqual(rows[0].remove, false);
});

test("an offline store does not mark installed plugins local", () => {
  const {rows} = H.pluginRows([], [inst("a.b")], "all", "", false);
  assert.strictEqual(rows[0].local, false);
  assert.strictEqual(rows[0].remove, false);
  assert.strictEqual(rows[0].store, null);
  assert.strictEqual(H.pluginRows([], [inst("a.b")], "all", "", true).rows[0].local, true);
});

test("installed counts plugins that can't be turned on", () => {
  // A local plugin that needs verification, and a revoked store install with no plugin entry.
  const local = inst("mine", false, {action: null, reason: "Needs verification"});
  const r = H.pluginRows([sc("bad", "revoked"), sc("new", "install")], [local], "all", "");
  assert.deepStrictEqual(r.counts, {all: 3, installed: 2, updates: 0, dev: 0});
  assert.deepStrictEqual(r.rows.map(x => [x.id, x.installed]), [["bad", true], ["new", false], ["mine", true]]);
  assert.deepStrictEqual(H.pluginRows([sc("bad", "revoked"), sc("new", "install")], [local], "installed", "").rows
    .map(x => x.id), ["bad", "mine"]);
  // A revoked store install whose plugin entry carries the error: installed, no toggle.
  const rv = H.pluginRows([sc("zed", "revoked")], [inst("zed", false, {action: null, reason: "Revoked"})], "installed", "");
  assert.deepStrictEqual(rv.rows.map(x => [x.id, x.installed, x.toggle]), [["zed", true, null]]);
});

test("notice says why windows are held back, and clears with its cause", () => {
  const cap = "axidps can show 14 windows at once. Hide one first.";
  assert.strictEqual(H.notice({overCap: 1, overAtlas: false, refused: false, cap: 14}), cap);
  assert.strictEqual(H.notice({overCap: 0, overAtlas: false, refused: true, cap: 14}), cap);
  assert.strictEqual(H.notice({overCap: 0, overAtlas: true, refused: false, cap: 14}), "No room for more windows; close one first");
  assert.strictEqual(H.notice({overCap: 0, overAtlas: false, refused: false, cap: 14}), "");
});

test("groupHead is the lowest row, then the lowest column", () => {
  assert.deepStrictEqual(H.groupHead([{k: "b", r: 0, c: 1}, {k: "c", r: 1, c: 0}, {k: "a", r: 0, c: 0}]), {k: "a", r: 0, c: 0});
  assert.deepStrictEqual(H.groupHead([{k: "b", r: 1, c: 1}, {k: "c", r: 1, c: 0}]), {k: "c", r: 1, c: 0});
  assert.strictEqual(H.groupHead([]), null);
});

test("hubFit shrinks the hub to the room left in the atlas", () => {
  assert.deepStrictEqual(H.hubFit([1040, 680], 2000), [1040, 680]);
  assert.deepStrictEqual(H.hubFit([1040, 680], 500), [1040, 500]);
  // Never below the hub's smallest height; then the atlas has to drop a window instead.
  assert.deepStrictEqual(H.hubFit([1040, 680], 100), [1040, 360]);
  assert.deepStrictEqual(H.hubFit([944, 520], 1000), [944, 520]);
});

test("scrollThumb: none when it all fits, else at least 40px and in proportion", () => {
  assert.strictEqual(H.scrollThumb({view: 400, content: 400, top: 0, track: 400}), null);
  assert.strictEqual(H.scrollThumb({view: 400, content: 300, top: 0, track: 400}), null);
  assert.deepStrictEqual(H.scrollThumb({view: 400, content: 800, top: 0, track: 400}), {size: 200, pos: 0});
  assert.deepStrictEqual(H.scrollThumb({view: 400, content: 800, top: 400, track: 400}), {size: 200, pos: 200});
  assert.deepStrictEqual(H.scrollThumb({view: 400, content: 800, top: 200, track: 400}), {size: 200, pos: 100});
  // Very long content: the thumb stays grabbable.
  const t = H.scrollThumb({view: 100, content: 10000, top: 9900, track: 100});
  assert.deepStrictEqual(t, {size: 40, pos: 60});
  // Out-of-range scroll positions stay on the track.
  assert.deepStrictEqual(H.scrollThumb({view: 400, content: 800, top: 999, track: 400}), {size: 200, pos: 200});
});

test("scrollForThumb maps a dragged thumb back to a scroll position", () => {
  assert.strictEqual(H.scrollForThumb({view: 400, content: 800, track: 400, size: 200, pos: 100}), 200);
  assert.strictEqual(H.scrollForThumb({view: 400, content: 800, track: 400, size: 200, pos: -50}), 0);
  assert.strictEqual(H.scrollForThumb({view: 400, content: 800, track: 400, size: 200, pos: 500}), 400);
  assert.strictEqual(H.scrollForThumb({view: 100, content: 10000, track: 100, size: 40, pos: 30}), 4950);
});

test("pageScroll moves one page toward a click on the track", () => {
  const thumb = {size: 100, pos: 100};
  assert.strictEqual(H.pageScroll({view: 400, content: 1600, top: 400, at: 50, thumb}), 40);
  assert.strictEqual(H.pageScroll({view: 400, content: 1600, top: 400, at: 300, thumb}), 760);
  assert.strictEqual(H.pageScroll({view: 400, content: 1600, top: 400, at: 150, thumb}), 400);
  assert.strictEqual(H.pageScroll({view: 400, content: 1600, top: 1100, at: 390, thumb}), 1200);
  assert.strictEqual(H.pageScroll({view: 400, content: 1600, top: 100, at: 10, thumb}), 0);
});

test("rows under a standing approval aren't unchecked", () => {
  const {rows} = H.pluginRows([sc("x", "install", {trust: "approved"})], [], "all", "");
  assert.strictEqual(rows[0].unchecked, false);
  assert.strictEqual(rows[0].trust, "approved");
});

test("optionNav lists built-ins then plugin pages", () => {
  const n = H.optionNav([{ fullId: "a/s", title: "Tag Colours", icon: "grid", on: true }], "look");
  assert.deepStrictEqual(n.items.map(i => i.id), ["look", "profiles", "counted", "hotkeys", "notifications", "gw2api", "addons", "updates", "theme", "p:a/s"]);
  assert.deepStrictEqual(n.items.slice(0, 9).map(i => i.label), ["Look", "Profiles", "Counting and logs", "Hotkeys", "Notifications", "GW2 API keys", "arcdps & Nexus", "Updates", "Theme editor"]);
  assert.strictEqual(n.items[9].label, "Tag Colours");
  assert.strictEqual(n.items[9].group, "Plugins");
  assert.strictEqual(n.items[0].group, undefined);
  assert.strictEqual(n.sel, "look");
});

test("addonRows: arcdps first, then its plugins, with what the next start changes", () => {
  const st = {can: true, dir: true, arcdps: {on: true, want: false},
    plugins: [{file: "arcdps_a.dll", on: true, want: true}, {file: "arcdps_b.dll", on: false, want: true},
      {file: "arcdps_c.dll", on: false, want: false}, {nope: 1}]};
  const {msg, rows} = H.addonRows(st);
  assert.strictEqual(msg, "");
  assert.deepStrictEqual(rows.map(r => [r.file, r.label, r.want]), [["arcdps", "arcdps", false],
    ["arcdps_a.dll", "A", true], ["arcdps_b.dll", "B", true], ["arcdps_c.dll", "C", false]]);
  assert.deepStrictEqual(rows.map(r => r.note), ["Off from the next game start.", "Doesn't load while arcdps is off.",
    "On from the next game start.", ""]);
  assert.strictEqual(H.addonRows({...st, arcdps: {on: true, want: true}}).rows[0].note, "Its plugins load with it.");
});

test("addonName: a plugin's plain name, its file name under it", () => {
  assert.strictEqual(H.addonName("arcdps_healing_stats.dll"), "Healing stats");
  assert.strictEqual(H.addonName("d3d9_arcdps_sct.dll"), "Scrolling combat text");
  assert.strictEqual(H.addonName("arcdps_mechanics.dll"), "Mechanics");
  assert.strictEqual(H.addonName("arcdps_unofficial_extras.dll"), "Unofficial extras");
  assert.strictEqual(H.addonName("d3d9_arcdps_some_new_thing.dll"), "Some new thing");
  assert.strictEqual(H.addonName("toolbar.dll"), "Toolbar");
  assert.strictEqual(H.addonName("arcdps_.dll"), "arcdps_");
  const {rows} = H.addonRows({can: true, dir: true, plugins: [{file: "arcdps_healing_stats.dll", on: true, want: true}]});
  assert.deepStrictEqual([rows[0].label, rows[0].fileName], ["Healing stats", "arcdps_healing_stats.dll"]);
});

test("addonRows: Nexus first, and the arcdps plugins it takes with it", () => {
  const st = {can: true, dir: true, arcdps: null, nexus: {on: true, want: false, arcdps: true},
    plugins: [{file: "arcdps_a.dll", on: true, want: true}, {file: "arcdps_b.dll", on: true, want: false}]};
  const {rows} = H.addonRows(st);
  assert.deepStrictEqual(rows.map(r => [r.file, r.label, r.want]), [["nexus", "Nexus", false],
    ["arcdps_a.dll", "A", true], ["arcdps_b.dll", "B", false]]);
  assert.deepStrictEqual(rows.map(r => r.note), ["Off from the next game start.", "Doesn't load while Nexus is off.",
    "Off from the next game start."]);
  const on = H.addonRows({...st, nexus: {on: true, want: true, arcdps: true}}).rows;
  assert.strictEqual(on[0].note, "Its addons, arcdps among them, load with it.");
  assert.strictEqual(on[1].note, "");
  const alone = H.addonRows({...st, nexus: {on: true, want: false, arcdps: false}}).rows;
  assert.strictEqual(alone[1].note, "", "plugins of an arcdps Nexus doesn't load are not Nexus's");
  assert.strictEqual(H.addonRows({dir: true, can: true, nexus: {on: true, want: true}, plugins: []}).rows[0].note,
    "Its addons load with it.");
});

test("addonRows says why there is nothing to switch", () => {
  assert.match(H.addonRows(null).msg, /Looking/);
  assert.match(H.addonRows({dir: false}).msg, /which folder/);
  assert.match(H.addonRows({dir: true, arcdps: null, plugins: []}).msg, /no arcdps, Nexus/);
  const old = H.addonRows({dir: true, can: false, arcdps: {on: true, want: true}, plugins: []});
  assert.match(old.msg, /older one/);
  assert.strictEqual(old.rows[0].can, false);
  assert.strictEqual(H.addonRows({dir: true, can: true, error: "Could not save", plugins: [{file: "x.dll"}]}).msg, "Could not save");
});

test("optionNav keeps a known selection and falls back", () => {
  const pages = [{ fullId: "a/s", title: "T" }];
  assert.strictEqual(H.optionNav(pages, "p:a/s").sel, "p:a/s");
  assert.strictEqual(H.optionNav(pages, "updates").sel, "updates");
  assert.strictEqual(H.optionNav(pages, "p:gone/s").sel, "look");
  assert.strictEqual(H.optionNav(null, undefined).sel, "look");
});

test("hubAt centres the hub until it is moved", () => {
  assert.deepStrictEqual(H.hubAt([1920, 1080], [1040, 680], null), [440, 200]);
});

test("hubAt keeps a moved hub where it was dropped", () => {
  assert.deepStrictEqual(H.hubAt([1920, 1080], [1040, 680], [30, 400]), [30, 400]);
});

test("hubAt keeps a moved hub on screen, even after the screen shrinks", () => {
  assert.deepStrictEqual(H.hubAt([1920, 1080], [1040, 680], [1500, -20]), [880, 0]);
  assert.deepStrictEqual(H.hubAt([1280, 720], [1040, 640], [880, 400]), [240, 80]);
  assert.deepStrictEqual(H.hubAt([400, 300], [480, 340], [10, 10]), [0, 0]);
});

test("popSize is 400 wide and up to 85% of the screen tall", () => {
  assert.deepStrictEqual(H.popSize([1920, 1080]), [400, 918]);
  assert.deepStrictEqual(H.popSize([1280, 720]), [400, 612]);
  assert.deepStrictEqual(H.popSize([360, 300]), [344, 360]); // narrower than the screen; never under the hub's least height
});
test("popAt starts at the right edge, vertically centred", () => {
  assert.deepStrictEqual(H.popAt([1920, 1080], [400, 500], null), [1496, 290]);
});
test("popAt keeps a moved popped hub where it was dropped, on screen", () => {
  assert.deepStrictEqual(H.popAt([1920, 1080], [400, 500], [100, 50]), [100, 50]);
  assert.deepStrictEqual(H.popAt([1920, 1080], [400, 500], [1800, 900]), [1520, 580]);
  assert.deepStrictEqual(H.popAt([300, 200], [344, 400], null), [0, 0]);
});
test("popPage finds a page that is listed, on and marked", () => {
  const pg = { fullId: "a/s", on: true, popout: true };
  assert.strictEqual(H.popPage([pg], "a/s"), pg);
  assert.strictEqual(H.popPage([{ ...pg, on: false, popout: false }], "a/s"), null);
  assert.strictEqual(H.popPage([pg], "gone/s"), null);
  assert.strictEqual(H.popPage(null, "a/s"), null);
});
test("popPlace keeps the first centred top when the page grows, on the same screen", () => {
  const first = H.popPlace([1920, 1080], [400, 500], null, null);
  assert.deepStrictEqual(first.at, [1496, 290]);
  const grown = H.popPlace([1920, 1080], [400, 700], null, first.anchor);
  assert.deepStrictEqual(grown.at, [1496, 290]);
  // Grown past the bottom: pushed up only as far as it must be.
  assert.deepStrictEqual(H.popPlace([1920, 1080], [400, 900], null, first.anchor).at, [1496, 180]);
});
test("popPlace re-centres on a new screen size, and a drop wins over the anchor", () => {
  const first = H.popPlace([1920, 1080], [400, 500], null, null);
  const moved = H.popPlace([1280, 720], [400, 500], null, first.anchor);
  assert.deepStrictEqual(moved.at, [856, 110]);
  assert.deepStrictEqual(H.popPlace([1920, 1080], [400, 500], [100, 50], first.anchor).at, [100, 50]);
});

test("textMatch: every word is in one of the texts, case-insensitive", () => {
  assert.strictEqual(H.textMatch("", ["Damage"]), true);
  assert.strictEqual(H.textMatch("  ", ["Damage"]), true);
  assert.strictEqual(H.textMatch("dam", ["Damage", "DMG"]), true);
  assert.strictEqual(H.textMatch("DMG", ["Damage", "dmg"]), true);
  assert.strictEqual(H.textMatch("down con", ["Down contribution"]), true);
  assert.strictEqual(H.textMatch("quick squad", ["Quickness", "Squad"]), true);
  assert.strictEqual(H.textMatch("heal", ["Damage", "DMG"]), false);
  assert.strictEqual(H.textMatch("down xyz", ["Down contribution"]), false);
});

test("dropSlot: where a dragged row lands, from its centre against the rows' midpoints", () => {
  const mids = [10, 30, 50, 70];
  assert.strictEqual(H.dropSlot(mids, 0, 10), 0);
  assert.strictEqual(H.dropSlot(mids, 0, 29), 0);
  assert.strictEqual(H.dropSlot(mids, 0, 31), 1);
  assert.strictEqual(H.dropSlot(mids, 0, 99), 3);
  assert.strictEqual(H.dropSlot(mids, 3, 69), 3);
  assert.strictEqual(H.dropSlot(mids, 3, 49), 2);
  assert.strictEqual(H.dropSlot(mids, 3, -5), 0);
  assert.strictEqual(H.dropSlot(mids, 2, 50), 2);
  assert.strictEqual(H.dropSlot([10], 0, 99), 0);
});

test("openSpot: a window opened onto another moves beside it, clear of the game UI", () => {
  const sc = [2560, 1440];
  const meter = {x: 60, y: 900, w: 400, h: 200};
  const healing = {x: 466, y: 900, w: 380, h: 220}; // moved by the player to Support's default spot
  const support = {x: 466, y: 900, w: 300, h: 150};
  // Nothing under it: it stays.
  assert.strictEqual(H.openSpot(support, [meter], [], sc), null);
  // Under Healing: beside it, the nearest free spot (right of Healing, or below it).
  const at = H.openSpot(support, [meter, healing], [], sc);
  assert.ok(at);
  const r = {x: at[0], y: at[1], w: support.w, h: support.h};
  for (const o of [meter, healing]) assert.ok(r.x >= o.x + o.w || r.x + r.w <= o.x || r.y >= o.y + o.h || r.y + r.h <= o.y);
  assert.deepStrictEqual(at, [466, 744]); // above Healing: the nearest
  // A spot covering game UI loses to one that doesn't: below Healing.
  const above = {x: 400, y: 700, w: 500, h: 190};
  assert.deepStrictEqual(H.openSpot(support, [meter, healing], [above], sc), [466, 1126]);
  // Below is off a shorter screen: right of Healing.
  assert.deepStrictEqual(H.openSpot(support, [meter, healing], [above], [2560, 1200]), [852, 900]);
  // No room anywhere: null.
  assert.strictEqual(H.openSpot(support, [{x: 0, y: 0, w: 800, h: 600}], [], [800, 600]), null);
});

test("clashNotes lists each clash the player hasn't dismissed", () => {
  assert.deepStrictEqual(H.clashNotes(0, []), []);
  assert.deepStrictEqual(H.clashNotes(1, []).map(n => n.key), ["cta"]);
  assert.deepStrictEqual(H.clashNotes(3, undefined).map(n => n.key), ["cta", "outline"]);
  assert.deepStrictEqual(H.clashNotes(3, ["cta"]).map(n => n.key), ["outline"]);
  // Bits from a newer DLL that this page doesn't know are left out.
  assert.deepStrictEqual(H.clashNotes(4, []), []);
  assert.match(H.clashNotes(1, [])[0].text, /Commander Tag Accessibility/);
  assert.match(H.clashNotes(2, [])[0].text, /Player Outline/);
});

test("clashNotes says which addon turns off at the next start, and clashOffAsk flips it", () => {
  const st = {on: 3, off: 1, can: true};
  const n = H.clashNotes(st, ["cta", "outline"]);
  // The one turning off shows even dismissed; the other stays dismissed.
  assert.deepStrictEqual(n.map(x => [x.key, x.off]), [["cta", true]]);
  assert.match(n[0].text, /next game start/);
  assert.deepStrictEqual(H.clashNotes({on: 2, off: 0, can: false}, []).map(x => [x.key, x.off, x.can]), [["outline", false, false]]);
  // Gone (it is off now): no note, whatever was asked.
  assert.deepStrictEqual(H.clashNotes({on: 0, off: 1, can: true}, []), []);
  assert.strictEqual(H.clashOffAsk(st, 2), 3);
  assert.strictEqual(H.clashOffAsk(st, 1), 0);
  assert.strictEqual(H.clashOffAsk({}, 1), 1);
  assert.strictEqual(H.clashOffAsk({off: 4}, 1), 1);
});

test("hotkeyRows: axidps's keys, then each plugin's, and why they may not work", () => {
  const b = {rows: [
    {fullId: "a.a/go", plugin: "a.a", pluginName: "Timer", id: "go", name: "Start", key: "F7"},
    {fullId: "a.a/stop", plugin: "a.a", pluginName: "Timer", id: "stop", name: "Stop", key: ""},
    {fullId: "b.b/x", plugin: "b.b", pluginName: "Tags", id: "x", name: "Mark", key: "Ctrl+K"}]};
  const m = H.hotkeyRows(b, "a.a/stop", true);
  assert.deepStrictEqual(m.groups.map(g => g.name), ["AxiDPS", "Timer", "Tags"]);
  assert.ok(m.groups[0].rows.every(r => r.fixed));
  assert.deepStrictEqual(m.groups[1].rows.map(r => [r.key, r.waiting]), [["F7", false], ["", true]]);
  assert.strictEqual(m.msg, "");
  assert.match(H.hotkeyRows(b, null, false).msg, /older one/);
  assert.strictEqual(H.hotkeyRows(null, null, true).msg, "None of your plugins has hotkeys.");
  assert.strictEqual(H.hotkeyRows(null, null, true).groups.length, 1);
  // A DLL that takes axidps's keys from the hub: they can be set, and the hub's can't be cleared.
  const own = [{fullId: "axidps:hub", own: true, name: "Open or close the hub", key: "F9"},
    {fullId: "axidps:hide", own: true, name: "Hide or show the overlay", key: ""}];
  const o = H.hotkeyRows({rows: own.concat(b.rows)}, "axidps:hide", true, true);
  assert.deepStrictEqual(o.groups[0].rows.map(r => [r.key, r.fixed, !!r.keep, !!r.waiting]),
    [["F9", false, true, false], ["", false, false, true]]);
  assert.strictEqual(o.msg, "");
  assert.ok(H.hotkeyRows({rows: own}, null, true, false).groups[0].rows.every(r => r.fixed), "an older DLL: fixed");
  assert.strictEqual(H.hotkeyRows({rows: own}, null, true, true).msg, "None of your plugins has hotkeys.");
});

test("hotkeyRows: a key moved from its default offers Reset (its default, def)", () => {
  const b = {rows: [
    {fullId: "axidps:hub", own: true, name: "Open or close the hub", key: "F9", def: "Shift+Alt+M"},
    {fullId: "axidps:hide", own: true, name: "Hide or show the overlay", key: "Shift+Alt+H", def: "Shift+Alt+H"},
    {fullId: "a.a/go", plugin: "a.a", pluginName: "Timer", id: "go", name: "Start", key: "", def: "F7"},
    {fullId: "a.a/x", plugin: "a.a", pluginName: "Timer", id: "x", name: "Mark", key: "F8", def: ""}]};
  const m = H.hotkeyRows(b, null, true, true);
  assert.deepStrictEqual(m.groups.flatMap(g => g.rows.map(r => [r.fullId, r.def || "", !!r.reset])),
    [["axidps:hub", "Shift+Alt+M", true], ["axidps:hide", "Shift+Alt+H", false], ["a.a/go", "F7", true], ["a.a/x", "", false]]);
  // Waiting for a key: no Reset beside it.
  assert.strictEqual(H.hotkeyRows(b, "a.a/go", true, true).groups[1].rows[0].reset, false);
  // An older DLL: its keys are fixed, so nothing to reset.
  assert.ok(H.hotkeyRows(b, null, true, false).groups[0].rows.every(r => !r.reset));
});

test("keyLabel and hubKeyNote: Alt before Shift, as the hub has always shown it", () => {
  assert.strictEqual(H.keyLabel("Shift+Alt+M"), "Alt+Shift+M");
  assert.strictEqual(H.keyLabel("Ctrl+Shift+Alt+K"), "Ctrl+Alt+Shift+K");
  assert.strictEqual(H.keyLabel("F7"), "F7");
  assert.strictEqual(H.keyLabel(null), "");
  assert.strictEqual(H.hubKeyNote("F9"), "F9");
  assert.strictEqual(H.hubKeyNote(""), "Alt+Shift+M");
});

test("pluginRows marks sideloaded (DEV) plugins and counts them", () => {
  const {rows, counts} = H.pluginRows([sc("a.b", "available")],
    [inst("a.b", false, {label: "DEV"}), inst("mine", false, {label: "DEV"}), inst("other")], "all", "");
  assert.deepStrictEqual(rows.map(r => [r.id, r.dev]), [["a.b", true], ["mine", true], ["other", false]]);
  assert.strictEqual(counts.dev, 2);
});

test("gw2Keys lists the saved keys and marks the one plugins get", () => {
  const st = {keys: [{id: 1, name: "Main", account: "Someone.1234", masked: "ABCD…6789", permissions: ["account", "wallet"], used: false},
    {id: 2, name: "Alt", account: "Other.5678", masked: "1111…EEEE", permissions: ["account"], used: true}],
    account: "Other.5678", error: null};
  const m = H.gw2Keys(st);
  assert.deepStrictEqual(m.rows.map(r => [r.id, r.name, r.used]), [[1, "Main", false], [2, "Alt", true]]);
  assert.strictEqual(m.rows[0].detail, "Someone.1234 · ABCD…6789");
  assert.strictEqual(m.rows[0].reads, "account, wallet");
  assert.match(m.note, /Other\.5678/);
  assert.strictEqual(m.msg, "");
  assert.strictEqual(m.loading, false);
});

test("gw2Keys says when plugins fall back to the first key", () => {
  const keys = [{id: 1, name: "Main", account: "Someone.1234", masked: "x", permissions: [], used: true},
    {id: 2, name: "Alt", account: "Other.5678", masked: "y", permissions: [], used: false}];
  assert.match(H.gw2Keys({keys, account: null}).note, /first key/);
  const none = H.gw2Keys({keys, account: "Nobody.0001"}).note;
  assert.match(none, /Nobody\.0001/);
  assert.match(none, /first key/);
  // One key: it is the one, whatever account is played.
  assert.match(H.gw2Keys({keys: keys.slice(0, 1), account: null}).note, /this key/);
});

test("gw2Keys before the host answers, with no keys, and with an error", () => {
  assert.strictEqual(H.gw2Keys(null).loading, true);
  const empty = H.gw2Keys({keys: [], account: null, error: "That key is already in the list."});
  assert.deepStrictEqual(empty.rows, []);
  assert.match(empty.note, /can't read your account/);
  assert.strictEqual(empty.msg, "That key is already in the list.");
  // Junk from the host is dropped, not shown.
  assert.deepStrictEqual(H.gw2Keys({keys: [null, {name: "x"}], account: null}).rows, []);
});

test("gw2Ask builds the host's add, rename and remove asks", () => {
  assert.deepStrictEqual(H.gw2Ask("add", null, "  Main  "), {gw2api: {add: {name: "Main"}}});
  assert.deepStrictEqual(H.gw2Ask("add", null, ""), {gw2api: {add: {name: ""}}});
  assert.deepStrictEqual(H.gw2Ask("rename", 3, " Alt "), {gw2api: {rename: {id: 3, name: "Alt"}}});
  assert.deepStrictEqual(H.gw2Ask("remove", 3), {gw2api: {remove: {id: 3}}});
  assert.strictEqual(H.gw2Ask("remove", "x"), null);
});

// ---- the sidebar hub ----

test("pageKind splits page ids", () => {
  assert.deepStrictEqual(H.pageKind("windows"), {kind: "page", id: "windows"});
  assert.deepStrictEqual(H.pageKind("win:meter"), {kind: "win", id: "meter"});
  assert.deepStrictEqual(H.pageKind("plugin:a.b"), {kind: "plugin", id: "a.b"});
  assert.deepStrictEqual(H.pageKind("store:x:y"), {kind: "store", id: "x:y"});
  assert.deepStrictEqual(H.pageKind("nope"), {kind: "none", id: ""});
  assert.deepStrictEqual(H.pageKind(null), {kind: "none", id: ""});
});

test("sidebarFor lights up the parent item", () => {
  assert.strictEqual(H.sidebarFor("win:meter"), "windows");
  assert.strictEqual(H.sidebarFor("store:a"), "store");
  assert.strictEqual(H.sidebarFor("plugin:a"), "plugin:a");
  assert.strictEqual(H.sidebarFor("hotkeys"), "hotkeys");
  assert.strictEqual(H.sidebarFor("bogus"), "");
});

test("pageFallback keeps live pages and falls back for gone ones", () => {
  const ctx = {windows: ["meter"], plugins: ["a"], store: ["a", "b"]};
  assert.strictEqual(H.pageFallback("win:meter", ctx), "win:meter");
  assert.strictEqual(H.pageFallback("win:gone", ctx), "windows");
  assert.strictEqual(H.pageFallback("plugin:a", ctx), "plugin:a");
  assert.strictEqual(H.pageFallback("plugin:b", ctx), "store:b");
  assert.strictEqual(H.pageFallback("plugin:c", ctx), "store");
  assert.strictEqual(H.pageFallback("store:b", ctx), "store:b");
  assert.strictEqual(H.pageFallback("store:a", {plugins: ["a"]}), "store:a");
  assert.strictEqual(H.pageFallback("store:z", ctx), "store");
  assert.strictEqual(H.pageFallback("accounts", ctx), "accounts");
  assert.strictEqual(H.pageFallback("bogus", ctx), "windows");
  assert.strictEqual(H.pageFallback("win:x"), "windows");
});

test("theme:<id> is the theme editor's page, under Appearance", () => {
  assert.deepStrictEqual(H.pageKind("theme:my-blue"), {kind: "theme", id: "my-blue"});
  assert.strictEqual(H.sidebarFor("theme:my-blue"), "appearance");
  assert.strictEqual(H.homePage("theme:my-blue"), "appearance");
  assert.strictEqual(H.pageFallback("theme:my-blue", {themes: ["my-blue"]}), "theme:my-blue");
  assert.strictEqual(H.pageFallback("theme:gone", {themes: ["my-blue"]}), "appearance");
  assert.strictEqual(H.pageFallback("theme:x"), "appearance");
  assert.strictEqual(H.pageFor("theme:my-blue"), "theme:my-blue");
  assert.strictEqual(H.themePageTitle("My blue"), "Appearance › My blue");
});

test("pageFor maps old tab and Options names", () => {
  assert.strictEqual(H.pageFor("plugins"), "store");
  assert.strictEqual(H.pageFor("tables"), "windows");
  assert.strictEqual(H.pageFor("look"), "appearance");
  assert.strictEqual(H.pageFor("gw2api"), "accounts");
  assert.strictEqual(H.pageFor("counted"), "combat");
  assert.strictEqual(H.pageFor("updates"), "updates");
  assert.strictEqual(H.pageFor("plugin:a"), "plugin:a");
  assert.strictEqual(H.pageFor("nope"), "windows");
});

test("pluginSummary uses the summary, else the description's first clause, clipped", () => {
  assert.strictEqual(H.pluginSummary("  Squad   skill timers ", "x"), "Squad skill timers");
  assert.strictEqual(H.pluginSummary("", "What killed you. And more."), "What killed you");
  assert.strictEqual(H.pluginSummary(null, "Frame rate, ping and tick rate (live)"), "Frame rate, ping and tick rate");
  assert.strictEqual(H.pluginSummary(undefined, "Markers — TacO and Blish"), "Markers");
  const long = H.pluginSummary("", "Objective timers, Righteous Indignation and the live World vs World feed");
  assert.ok(long.length <= 40, long);
  assert.ok(long.endsWith("…"), long);
  assert.ok(!/\s…$/.test(long), long);
  assert.strictEqual(H.pluginSummary("", ""), "");
});

test("sidebar lists top pages, plugins (on first) and General", () => {
  const s = H.sidebar({updates: 2, clash: true, plugins: [
    {id: "off1", title: "Outline", description: "Find yourself. More.", on: false},
    {id: "a", title: "Cooldowns", summary: "Squad timers", icon: "timer", on: true, dev: true},
  ]});
  assert.deepStrictEqual(s.map(x => x.title), ["", "Plugins", "General"]);
  assert.deepStrictEqual(s[0].items.map(i => i.id), ["windows", "appearance", "profiles", "store"]);
  assert.strictEqual(s[0].items[3].badge, 2);
  assert.strictEqual(s[0].items[0].badge, 0);
  assert.deepStrictEqual(s[1].items.map(i => [i.id, i.sub, i.off, i.dev]),
    [["plugin:a", "Squad timers", false, true], ["plugin:off1", "Find yourself", true, false]]);
  assert.strictEqual(s[1].items[1].icon, "plug");
  assert.deepStrictEqual(s[2].items.map(i => i.id), ["hotkeys", "combat", "notifications", "accounts", "addons", "updates"]);
  assert.deepStrictEqual(s[2].items.filter(i => i.dot).map(i => i.id), ["addons"]);
});

test("sidebar tiles: the mockup's per page, a plugin's from its glyph and id, grey when off", () => {
  const s = H.sidebar({plugins: [
    {id: "axidps.perf", title: "Performance", icon: "activity", on: true},
    {id: "x.y", title: "X", icon: "users", on: true},
    {id: "x.z", title: "Z", icon: "nonsense", accent: "#A1B2C3", on: true},
    {id: "x.off", title: "Off", icon: "bell", on: false},
  ]});
  assert.deepStrictEqual(s[0].items[0].tile, {icon: "layout-dashboard", colour: "#3d6fd9"});
  assert.deepStrictEqual(s[2].items.find(i => i.id === "addons").tile, {icon: "puzzle", colour: "#4a8a5a"});
  const t = Object.fromEntries(s[1].items.map(i => [i.id, i.tile]));
  assert.deepStrictEqual(t["plugin:axidps.perf"], {icon: "gauge", colour: "#c98a12"});
  assert.strictEqual(t["plugin:x.y"].icon, "users");
  assert.match(t["plugin:x.y"].colour, /^#[0-9a-f]{6}$/);
  assert.deepStrictEqual(t["plugin:x.z"], {icon: "plug", colour: "#a1b2c3"});
  assert.deepStrictEqual(t["plugin:x.off"], {icon: "bell", colour: "#3a414d"});
  // The same id always gets the same colour; an accent that isn't #rrggbb is ignored.
  assert.strictEqual(H.pluginTile({id: "x.y", icon: "users"}).colour, t["plugin:x.y"].colour);
  assert.strictEqual(H.pluginTile({id: "x.y", accent: "red; background:url(x)"}).colour, t["plugin:x.y"].colour);
  assert.strictEqual(H.pluginTile({id: "x.y", icon: "__proto__"}).icon, "plug");
});

test("a plugin's chosen icon comes first, if the page has it", () => {
  const has = n => ["timer", "gauge"].includes(n);
  assert.strictEqual(H.pluginTile({id: "x.y", icon: "chart", pick: "timer"}, has).icon, "timer");
  assert.strictEqual(H.pluginTile({id: "x.y", icon: "chart", pick: "nope"}, has).icon, "bar-chart-3", "unknown pick: its glyph");
  assert.strictEqual(H.pluginTile({id: "axidps.perf", icon: "activity", pick: "timer"}, has).icon, "timer", "even over a bundled default");
  assert.strictEqual(H.pluginTile({id: "x.y", icon: "gauge"}, has).icon, "gauge", "a listing's Lucide name");
  assert.strictEqual(H.pluginTile({id: "x.y", icon: "nope"}, has).icon, "plug");
  assert.strictEqual(H.pluginTile({id: "x.y", icon: "chart", pick: "__proto__"}, () => false).icon, "bar-chart-3");
});

test("every tile icon is one the page has", () => {
  const L = require("./icons-lucide.js");
  for (const [icon] of Object.values(H.PAGE_TILE)) assert.ok(L.has(icon), icon);
  for (const icon of Object.values(H.GLYPH_LUCIDE)) assert.ok(L.has(icon), icon);
  for (const id of ["axidps.perf", "axidps.cursors", "axidps.outline"]) assert.ok(L.has(H.pluginTile({id}).icon), id);
});

test("sidebar with no plugins, no updates and no clash", () => {
  const s = H.sidebar();
  assert.deepStrictEqual(s.map(x => x.title), ["", "General"]);
  assert.strictEqual(s[0].items[3].badge, 0);
  assert.ok(s[1].items.every(i => !i.dot));
});

test("navGo, navBack and navForward work like a browser", () => {
  let h = H.navStart();
  assert.strictEqual(h.page, "windows");
  h = H.navGo(h, "appearance");
  h = H.navGo(h, "appearance");
  h = H.navGo(h, "win:meter");
  assert.deepStrictEqual(h, {back: ["windows", "appearance"], page: "win:meter", fwd: []});
  h = H.navBack(h);
  assert.deepStrictEqual(h, {back: ["windows"], page: "appearance", fwd: ["win:meter"]});
  h = H.navForward(h);
  assert.strictEqual(h.page, "win:meter");
  h = H.navBack(h);
  h = H.navGo(h, "hotkeys");
  assert.deepStrictEqual(h.fwd, []);
  assert.deepStrictEqual(h.back, ["windows", "appearance"]);
});

test("navBack skips pages that have gone and stays put at the start", () => {
  let h = {back: ["windows", "win:gone", "plugin:gone"], page: "hotkeys", fwd: []};
  h = H.navBack(h, p => !p.endsWith("gone"));
  assert.deepStrictEqual(h, {back: [], page: "windows", fwd: ["hotkeys"]});
  const same = H.navBack(h);
  assert.strictEqual(same.page, "windows");
  assert.deepStrictEqual(H.navForward({back: [], page: "a", fwd: ["x"]}, () => false), {back: [], page: "a", fwd: []});
});

test("navGo keeps at most 50 pages back", () => {
  let h = H.navStart("p0");
  for (let i = 1; i <= 60; i++) h = H.navGo(h, "p" + i);
  assert.strictEqual(h.back.length, 50);
  assert.strictEqual(h.back[0], "p10");
});

test("SETTINGS entries all point at a known page with its title", () => {
  for (const e of H.SETTINGS) {
    // The Cursors plugin's page is built in, so its settings are found too.
    if (e.page === "plugin:axidps.cursors") { assert.strictEqual(e.where, "Cursors", e.label); continue; }
    assert.strictEqual(H.pageKind(e.page).kind, "page", e.label);
    assert.strictEqual(e.where, H.PAGE_TITLE[e.page]);
  }
});

test("search finds the cursor set, pointer colour and cursor size on the Cursors page", () => {
  for (const [q, label] of [["cursor set", "Cursor set"], ["pointer colour", "Pointer colour"], ["cursor size", "Cursor size"]]) {
    const hit = H.searchSettings(q, H.searchEntries({}))[0];
    assert.deepStrictEqual([hit.label, hit.where, hit.page], [label, "Cursors", "plugin:axidps.cursors"], q);
  }
});

test("minEnemies reads saved.core.min_enemies as core does: 0 (off) unless a number, clamped 0-50", () => {
  assert.strictEqual(H.minEnemies(undefined), 0);
  assert.strictEqual(H.minEnemies({}), 0);
  assert.strictEqual(H.minEnemies({min_enemies: 12}), 12);
  assert.strictEqual(H.minEnemies({min_enemies: 999}), 50);
  assert.strictEqual(H.minEnemies({min_enemies: -3}), 0);
  assert.strictEqual(H.minEnemies({min_enemies: 2.6}), 3);
  assert.strictEqual(H.minEnemies({min_enemies: "7"}), 0);
  assert.strictEqual(H.minEnemies({min_enemies: null}), 0);
  assert.strictEqual(H.minEnemiesText(0), "Off");
  assert.strictEqual(H.minEnemiesText(15), "15");
});

test("minEnemiesStep goes by ones up to 10, fives above, within 0-50", () => {
  assert.strictEqual(H.minEnemiesStep(0, 1), 1);
  assert.strictEqual(H.minEnemiesStep(0, -1), 0);
  assert.strictEqual(H.minEnemiesStep(9, 1), 10);
  assert.strictEqual(H.minEnemiesStep(10, 1), 15);
  assert.strictEqual(H.minEnemiesStep(15, -1), 10);
  assert.strictEqual(H.minEnemiesStep(10, -1), 9);
  assert.strictEqual(H.minEnemiesStep(50, 1), 50);
  assert.strictEqual(H.minEnemiesStep(1, -1), 0);
});

test("enemyGap reads saved.core.enemy_gap_s as core does: 30 unless a number, clamped 0-120", () => {
  assert.strictEqual(H.enemyGap(undefined), 30);
  assert.strictEqual(H.enemyGap({}), 30);
  assert.strictEqual(H.enemyGap({enemy_gap_s: 0}), 0);
  assert.strictEqual(H.enemyGap({enemy_gap_s: 45}), 45);
  assert.strictEqual(H.enemyGap({enemy_gap_s: 999}), 120);
  assert.strictEqual(H.enemyGap({enemy_gap_s: -3}), 0);
  assert.strictEqual(H.enemyGap({enemy_gap_s: 14.6}), 15);
  assert.strictEqual(H.enemyGap({enemy_gap_s: "7"}), 30);
  assert.strictEqual(H.enemyGapText(0), "Off");
  assert.strictEqual(H.enemyGapText(30), "30 s");
});

test("enemyGapStep goes by fives within 0-120 and lands on a five from any value", () => {
  assert.strictEqual(H.enemyGapStep(30, 1), 35);
  assert.strictEqual(H.enemyGapStep(30, -1), 25);
  assert.strictEqual(H.enemyGapStep(5, -1), 0);
  assert.strictEqual(H.enemyGapStep(0, -1), 0);
  assert.strictEqual(H.enemyGapStep(0, 1), 5);
  assert.strictEqual(H.enemyGapStep(120, 1), 120);
  assert.strictEqual(H.enemyGapStep(17, 1), 20);
  assert.strictEqual(H.enemyGapStep(17, -1), 15);
});

test("the enemy gap is in the settings search, on Combat & logs", () => {
  const hit = H.searchSettings("split log", H.searchEntries({}));
  assert.ok(hit.some(e => e.anchor === "enemy-gap" && e.page === "combat"));
});

test("developer tools are in the settings search, on Developer mode (their row shows only in it)", () => {
  for (const q of ["devtools", "developer tools", "debugger"]) {
    const hit = H.searchSettings(q, H.searchEntries({}));
    assert.strictEqual(hit[0] && hit[0].anchor, "dev-mode", q);
    assert.strictEqual(hit[0].page, "updates", q);
  }
});

test("the enemies minimum is in the settings search, on Combat & logs", () => {
  const all = H.searchEntries({});
  const hit = H.searchSettings("minimum enemies", all);
  assert.strictEqual(hit[0].anchor, "min-enemies");
  assert.strictEqual(hit[0].page, "combat");
});

test("searchEntries adds windows, plugin settings, hotkeys and store plugins", () => {
  const all = H.searchEntries({
    windows: [{id: "meter", name: "Meter", note: "Damage"}],
    plugins: [{id: "a", title: "Cooldowns", summary: "Squad timers", tags: ["WvW"], fields: ["Icon size"], keys: [{name: "Toggle", fullId: "a/t"}]}],
    storeOnly: [{id: "b", title: "Objectives", description: "RI timers", tags: ["WvW"]}],
  });
  const find = l => all.find(e => e.label === l);
  assert.deepStrictEqual(find("Meter"), {label: "Meter", where: "Windows · Damage", page: "win:meter", anchor: "", kw: "window"});
  assert.strictEqual(find("Cooldowns").page, "plugin:a");
  assert.deepStrictEqual([find("Icon size").page, find("Icon size").anchor, find("Icon size").where], ["plugin:a", "pf:0", "Cooldowns"]);
  assert.deepStrictEqual([find("Toggle").page, find("Toggle").anchor], ["hotkeys", "hk:a/t"]);
  assert.strictEqual(find("Objectives").page, "store:b");
  assert.strictEqual(all.length, H.SETTINGS.length + 5);
});

test("searchEntries takes anchored fields and axidps's own hotkeys", () => {
  const all = H.searchEntries({
    ownKeys: [{name: "Open the hub", fullId: "axidps:hub"}],
    plugins: [{id: "a", title: "Cooldowns", fields: [{label: "Icon size", anchor: "pf:a/main/size"}, "Bars", null]}],
  });
  const find = l => all.find(e => e.label === l);
  assert.deepStrictEqual([find("Open the hub").page, find("Open the hub").anchor, find("Open the hub").where],
    ["hotkeys", "hk:axidps:hub", "Hotkeys · AxiDPS"]);
  assert.strictEqual(find("Icon size").anchor, "pf:a/main/size");
  assert.strictEqual(find("Bars").anchor, "pf:1");
  assert.strictEqual(all.length, H.SETTINGS.length + 4);
});

test("searchSettings matches all words and ranks label hits first", () => {
  const all = H.searchEntries({windows: [{id: "blurwin", name: "My blur window"}]});
  const r = H.searchSettings("blur", all);
  assert.strictEqual(r[0].label, "Blur behind");
  assert.ok(r.some(e => e.page === "win:blurwin"));
  assert.strictEqual(H.searchSettings("opacity", all)[0].label, "Transparency");
  assert.strictEqual(H.searchSettings("SEE through", all)[0].label, "Transparency");
  assert.deepStrictEqual(H.searchSettings("wvw npc", all).map(e => e.label), ["WvW guards and NPCs"]);
  assert.deepStrictEqual(H.searchSettings("  ", all), []);
  assert.deepStrictEqual(H.searchSettings("zzzz", all), []);
  assert.strictEqual(H.searchSettings("e", all, 3).length, 3);
});

test("searchSettings finds plugins by their store words", () => {
  const all = H.searchEntries({storeOnly: [{id: "b", title: "Objectives", description: "Righteous Indignation timers", tags: ["WvW"]}]});
  assert.deepStrictEqual(H.searchSettings("indignation", all).map(e => e.page), ["store:b"]);
  // The setting named Install… first, then the Marketplace and the store plugin.
  assert.deepStrictEqual(H.searchSettings("install", all).map(e => e.page), ["updates", "store", "store:b"]);
});

test("search finds column header alignment and each window's own size settings", () => {
  const all = H.searchEntries({windows: [{id: "meter", name: "Meter", note: "Damage", sets: ["width", "grow", "nope"]},
    {id: "fights", name: "Fights", sets: ["width", "height", "grow"]}]});
  assert.deepStrictEqual(H.searchSettings("column headers", all)[0], H.SETTINGS.find(e => e.anchor === "head-align"));
  assert.strictEqual(H.searchSettings("header", all)[0].page, "appearance");
  assert.deepStrictEqual(H.searchSettings("grow up", all).map(e => [e.label, e.where, e.page, e.anchor]),
    [["Grows", "Windows · Meter", "win:meter", "grow"], ["Grows", "Windows · Fights", "win:fights", "grow"]]);
  assert.deepStrictEqual(H.searchSettings("height", all).map(e => [e.page, e.anchor]), [["win:fights", "height"]]);
  // Two windows and five of their settings (an unknown one is left out).
  assert.strictEqual(all.length, H.SETTINGS.length + 2 + 5);
});

test("search finds every window's title bar and see-through background", () => {
  const all = H.searchEntries({windows: [{id: "timeline", name: "Timeline", sets: ["grow", "look"]}]});
  assert.ok(H.searchSettings("see-through", all).some(e => e.label === "Title bar" && e.page === "win:timeline" && e.anchor === "look"));
  assert.deepStrictEqual(H.searchSettings("grow up", all).map(e => [e.label, e.page]), [["Grows", "win:timeline"]]);
});

test("settings search finds a custom table's Percentages option (colour red to green)", () => {
  const all = H.searchEntries({windows: [{id: "c1", name: "Boon table", note: "Your window", sets: ["width", "pcts"]}]});
  for (const q of ["percentages", "red green", "uptime colour"]) {
    assert.deepStrictEqual(H.searchSettings(q, all).map(e => [e.label, e.where, e.page, e.anchor]),
      [["Percentages", "Windows · Boon table", "win:c1", "pcts"]], q);
  }
});

test("noticeSpot: each choice sits clear of its game UI area and on the screen", () => {
  const sc = [2560, 1440], size = [340, 60];
  const zones = [{id: "minimap", x: 2200, y: 1064, w: 360, h: 376}, {id: "skills", x: 880, y: 1265, w: 800, h: 175},
    {id: "target", x: 1000, y: 0, w: 560, h: 120}, {id: "tracker", x: 2240, y: 0, w: 320, h: 560}];
  assert.deepStrictEqual(H.noticeSpot("top", zones, sc, size), [1110, 132]);
  assert.deepStrictEqual(H.noticeSpot("topRight", zones, sc, size), [1888, 12]);
  assert.deepStrictEqual(H.noticeSpot("bottom", zones, sc, size), [1110, 1193]);
  assert.deepStrictEqual(H.noticeSpot("bottomRight", zones, sc, size), [2208, 992]);
  // Unknown choices are the default; with no zones known each still has a sensible spot.
  assert.deepStrictEqual(H.noticeSpot("nope", zones, sc, size), [1110, 132]);
  assert.deepStrictEqual(H.noticeSpot("top", [], sc, size), [1110, 96]);
  assert.deepStrictEqual(H.noticeSpot("topRight", [], sc, size), [2208, 12]);
  assert.deepStrictEqual(H.noticeSpot("bottomRight", null, sc, size), [2208, 1368]);
  // A tall stack stays on a small screen.
  assert.deepStrictEqual(H.noticeSpot("bottom", [], [800, 300], [340, 400]), [230, 0]);
  assert.deepStrictEqual(H.NOTICE_AT[0][0], "top");
});

test("shortPath keeps the last folders of a long path", () => {
  assert.strictEqual(H.shortPath("D:\\Logs"), "D:\\Logs");
  assert.strictEqual(H.shortPath("C:\\Users\\me\\Documents\\Guild Wars 2\\addons\\arcdps\\arcdps.cbtlogs"),
    "\u2026\\addons\\arcdps\\arcdps.cbtlogs");
  assert.strictEqual(H.shortPath("/home/me/.local/share/Steam/steamapps/compatdata/1284210/pfx/drive_c/users/steamuser/Documents/Guild Wars 2/addons/arcdps/arcdps.cbtlogs"),
    "\u2026/addons/arcdps/arcdps.cbtlogs");
  assert.strictEqual(H.shortPath(""), "");
  assert.strictEqual(H.shortPath(null), "");
});

test("homePage: the sidebar page to open on next time (a window's or plugin's page: its section)", () => {
  assert.strictEqual(H.homePage("combat"), "combat");
  assert.strictEqual(H.homePage("updates"), "updates");
  assert.strictEqual(H.homePage("win:meter"), "windows");
  assert.strictEqual(H.homePage("plugin:a.b"), "store");
  assert.strictEqual(H.homePage("store:a.b"), "store");
  assert.strictEqual(H.homePage("nope"), "windows");
  assert.strictEqual(H.homePage(undefined), "windows");
});

test("search finds Get more themes on Appearance", () => {
  const hit = H.searchSettings("more themes", H.searchEntries({}))[0];
  assert.deepStrictEqual([hit.label, hit.page, hit.anchor], ["Get more themes", "appearance", "more-themes"]);
});

// ---- the Marketplace ----

test("the store page is the Marketplace", () => {
  assert.deepStrictEqual(H.TOP_PAGES.find(p => p[0] === "store"), ["store", "Marketplace"]);
  assert.strictEqual(H.PAGE_TITLE.store, "Marketplace");
  assert.ok(H.sidebar({})[0].items.some(i => i.id === "store" && i.label === "Marketplace"));
});

test("an old saved page \"store\" still opens the Marketplace", () => {
  assert.deepStrictEqual(H.pageKind("store"), {kind: "page", id: "store"});
  assert.strictEqual(H.homePage("store"), "store");
  assert.strictEqual(H.pageFallback("store", {windows: [], plugins: [], store: []}), "store");
});

test("search finds the Marketplace by themes, cursors and plugins", () => {
  for (const q of ["themes", "cursors", "plugins", "marketplace", "store"]) {
    const hits = H.searchSettings(q, H.searchEntries({}));
    assert.ok(hits.some(e => e.page === "store" && e.label === "Marketplace"), q);
  }
  // Store-only listings say where they are.
  const e = H.searchEntries({storeOnly: [{id: "a.b", title: "Forge", description: "", tags: [], sections: ["themes"]}]});
  const hit = H.searchSettings("forge", e)[0];
  assert.deepStrictEqual([hit.where, hit.page], ["Marketplace", "store:a.b"]);
  assert.ok(H.searchSettings("themes", e).some(x => x.page === "store:a.b"), "a theme pack is found by 'themes'");
});

test("search finds Get more cursors: the Marketplace's Cursors section", () => {
  const hit = H.searchSettings("more cursors", H.searchEntries({}))[0];
  assert.deepStrictEqual([hit.label, hit.where, hit.page, hit.sec], ["Get more cursors", "Marketplace", "store", "cursors"]);
  // Get more themes stays on Appearance, beside the themes.
  assert.strictEqual(H.searchSettings("more themes", H.searchEntries({}))[0].page, "appearance");
});

test("pluginRows carries the Marketplace's fields", () => {
  const c = {id: "t.p", title: "T", author: "a", description: "", version: "1.0.0", trust: "verified", uses: [], action: "install",
    note: "", bad: false, busy: false, sections: ["themes", "cursors"], noCode: true, themes: [{id: "x"}],
    trustLabel: "No code: themes and cursors", media: {thumbnail: null, screenshots: [], cursors: ["cursor0"], readme: null, readmeImages: {}}};
  const r = H.pluginRows([c], [], "all", "").rows[0];
  assert.deepStrictEqual([r.sections, r.noCode, r.themes, r.trustLabel], [["themes", "cursors"], true, [{id: "x"}], "No code: themes and cursors"]);
  // Installed only on this computer: Plugins.
  const local = H.pluginRows([], [{id: "m", card: {title: "M", lines: []}, bundled: false}], "all", "").rows[0];
  assert.deepStrictEqual([local.sections, local.noCode, local.themes], [["plugins"], false, []]);
});

// A Marketplace theme card: the pack's first theme drawn as a small meter, scoped to the card.
const Th = require("./themes.js");
const card = extra => Object.assign({id: "morph.forge", title: "Forge", author: "morph", noCode: true,
  trustLabel: "No code: themes only", themes: [Object.assign({}, Th.BUILTIN[0], {id: "forge", label: "Forge"})]}, extra);
const bar = (c, f) => `linear-gradient(to right, ${c} ${f}%, transparent ${f}%)`;

test("theme card: name, author, how many themes, and the action", () => {
  const html = H.marketThemeCard(card(), {compile: Th.compile, bar, action: "<button>GET</button>"});
  assert.match(html, /^<div class="mkcard"/);
  assert.match(html, /data-s="morph\.forge"/);
  assert.match(html, /<b>Forge<\/b>/);
  assert.match(html, /morph · 1 theme</);
  assert.match(html, /<button>GET<\/button>/);
  // The theme's colours, set on the card's own sample only.
  assert.match(html, /class="mkpv" style="--bg:#12151b;/);
  const two = H.marketThemeCard(card({themes: [card().themes[0], Object.assign({}, card().themes[0], {id: "b"})]}), {compile: Th.compile, bar});
  assert.match(two, /morph · 2 themes</);
});

test("theme card escapes the pack's name, author and theme labels", () => {
  const html = H.marketThemeCard(card({title: "<i>T</i>", author: "<u>a</u>",
    themes: [Object.assign({}, Th.BUILTIN[0], {id: "forge", label: "<b>x</b>"})]}), {compile: Th.compile, bar});
  assert.ok(!html.includes("<b>x</b>"), "the label isn't markup");
  assert.ok(html.includes("&lt;b&gt;x&lt;/b&gt;"));
  assert.ok(!html.includes("<i>T</i>") && !html.includes("<u>a</u>"));
  // A big sample on the pack page, too.
  const big = H.themeSampleHtml(Th.compile(Object.assign({}, Th.BUILTIN[0], {id: "forge", label: "<b>x</b>"})), {bar});
  assert.ok(!big.includes("<b>x</b>") && big.includes("&lt;b&gt;x&lt;/b&gt;"));
});

test("theme card: a pack font the page doesn't have falls back to IBM Plex Sans", () => {
  const t = Object.assign({}, Th.BUILTIN[0], {id: "forge", label: "Forge", font: "Grenze-Bold", titleFont: "Grenze-Bold"});
  const html = H.marketThemeCard(card({themes: [t]}), {compile: Th.compile, bar});
  const style = /class="mkpv" style="([^"]*)"/.exec(html)[1];
  assert.match(style, /--font:&quot;IBM Plex Sans&quot;/);
  assert.match(style, /--tfont:&quot;IBM Plex Sans&quot;/);
  assert.ok(!/Grenze/.test(html));
  // Installed and on, the pack's own font (its scoped family) is used.
  const fams = {"Grenze-Bold": "axp-morph.forge-Grenze-Bold"};
  const mine = H.marketThemeCard(card({themes: [t]}), {compile: Th.compile, bar, fontFamilies: fams});
  assert.match(mine, /--font:&quot;axp-morph\.forge-Grenze-Bold&quot;/);
});

test("theme card: a theme file compile can't use still draws (as Midnight), with no throw", () => {
  const html = H.marketThemeCard(card({themes: [{id: "x", colours: {bg: "url(x)"}}]}), {compile: Th.compile, bar});
  assert.match(html, /--bg:#12151b/);
  assert.ok(!html.includes("url("));
  // No themes at all: the card still shows (no sample).
  assert.match(H.marketThemeCard(card({themes: []}), {compile: Th.compile, bar}), /mkcard/);
});

// Fix round 1: a theme card for code (not No code) says how far it is trusted, quietly; a No code
// pack's card doesn't (its page has the badge).
test("theme card: code shows its trust label; No code doesn't", () => {
  const code = H.marketThemeCard(card({noCode: false, trustLabel: "Unverified"}), {compile: Th.compile, bar});
  assert.match(code, /<small>morph · 1 theme · <span class="mktrust">Unverified<\/span><\/small>/);
  const esc = H.marketThemeCard(card({noCode: false, trustLabel: "<i>x</i>"}), {compile: Th.compile, bar});
  assert.ok(!esc.includes("<i>x</i>"));
  assert.doesNotMatch(H.marketThemeCard(card(), {compile: Th.compile, bar}), /mktrust/);
});

test("pluginRows_passes_popularity_and_listed", () => {
  const {rows} = H.pluginRows([sc("a.b", "install", {popularity: 4, listed: "2026-12-01T10:00:00Z"})], [inst("mine")], "all", "");
  assert.strictEqual(rows[0].popularity, 4);
  assert.strictEqual(rows[0].listed, "2026-12-01T10:00:00Z");
  assert.strictEqual(rows[1].popularity, 0);
  assert.strictEqual(rows[1].listed, "");
});

const srow = (id, title, extra) => Object.assign({id, title, store: "install", installed: false, busy: false, trust: "unverified", popularity: 0, listed: ""}, extra);

test("sortRows_popular", () => {
  const rows = [srow("c", "C", {popularity: 3}), srow("b", "B", {popularity: 9}), srow("a", "A", {popularity: 9})];
  const copy = rows.slice();
  assert.deepStrictEqual(H.sortRows(rows, "popular").map(r => r.title), ["A", "B", "C"]);
  assert.deepStrictEqual(rows, copy);
});

test("sortRows_newest", () => {
  const rows = [srow("a", "A", {listed: "2026-12-02T00:00:00Z"}), srow("b", "B"), srow("c", "C", {listed: "2026-12-05T00:00:00Z"})];
  assert.deepStrictEqual(H.sortRows(rows, "newest").map(r => r.title), ["C", "A", "B"]);
});

test("sortRows_ties_by_title", () => {
  const rows = [srow("l", "Local", {store: null}), srow("c", "C"), srow("a", "A"), srow("b", "B")];
  assert.deepStrictEqual(H.sortRows(rows, "popular").map(r => r.title), ["A", "B", "C", "Local"]);
});

test("heroPick_prefers_reviewed_newest", () => {
  const rows = [srow("a", "A", {listed: "2026-12-05T00:00:00Z"}), srow("b", "B", {listed: "2026-12-02T00:00:00Z", trust: "approved"}),
    srow("c", "C", {listed: "2026-12-06T00:00:00Z", trust: "verified", installed: true})];
  assert.strictEqual(H.heroPick(rows, "newest").id, "b");
  assert.strictEqual(H.heroPick(rows.slice(0, 1), "newest").id, "a");
});

test("heroPick_popular_reviewed_first_and_skips_busy_installed", () => {
  const rows = [srow("a", "A", {popularity: 50}), srow("b", "B", {popularity: 5, trust: "approved"}),
    srow("c", "C", {popularity: 90, trust: "verified", installed: true}), srow("d", "D", {popularity: 80, trust: "verified", busy: true})];
  assert.strictEqual(H.heroPick(rows, "popular").id, "b");
  assert.strictEqual(H.heroPick(rows.filter(r => r.id !== "b"), "popular").id, "a");
});

test("heroPick_ties_go_by_title_then_id", () => {
  const rows = [srow("z", "Same", {popularity: 4}), srow("y", "Same", {popularity: 4})];
  assert.strictEqual(H.heroPick(rows, "popular").id, "y");
  assert.strictEqual(H.heroPick(rows.slice().reverse(), "popular").id, "y");
});

test("heroStep_counts_a_visit_once", () => {
  let st = null;
  const go = (page, opened) => { const r = H.heroStep(st, page, opened); st = r; return r.flip; };
  assert.strictEqual(go("store"), false);        // first visit: newest, no flip
  assert.strictEqual(go("plugin:a"), false);     // into a plugin from the store
  assert.strictEqual(go("store"), false);        // Back: the same visit
  assert.strictEqual(go("store:cursors"), false);
  assert.strictEqual(go("look"), false);
  assert.strictEqual(go("store"), true);         // from elsewhere: a new visit
  assert.strictEqual(go("store", true), true);   // the hub opened onto it again
  assert.strictEqual(go("plugin:a", true), false);
  assert.strictEqual(go("store"), true);         // plugin page opened from outside the store is not in a visit
});

test("heroPick_popular_picks_highest", () => {
  const rows = [srow("a", "A", {popularity: 5, trust: "verified"}), srow("b", "B", {popularity: 9, trust: "approved"})];
  assert.strictEqual(H.heroPick(rows, "popular").id, "b");
});

test("heroPick_none_without_data", () => {
  const rows = [srow("a", "A"), srow("b", "B")];
  assert.strictEqual(H.heroPick(rows, "newest"), null);
  assert.strictEqual(H.heroPick(rows, "popular"), null);
});

// ---- packs: no page or sidebar entry of their own ------------------------------------------------
test("packTarget sends a pack's page to where it's used", () => {
  const packs = { "pip.crisp-cursors": "cursors", "ivy.dusk-theme": "themes" };
  assert.strictEqual(H.packTarget("plugin:pip.crisp-cursors", packs), "plugin:axidps.cursors");
  assert.strictEqual(H.packTarget("plugin:ivy.dusk-theme", packs), "appearance");
  assert.strictEqual(H.packTarget("plugin:jo.dps-log", packs), "plugin:jo.dps-log");
  assert.strictEqual(H.packTarget("store:pip.crisp-cursors", packs), "store:pip.crisp-cursors", "its store page stays");
  assert.strictEqual(H.packTarget("plugin:x.y", { "x.y": "nope" }), "plugin:x.y");
  assert.strictEqual(H.packTarget("plugin:x.y", null), "plugin:x.y");
  assert.strictEqual(H.packTarget("windows", packs), "windows");
  // The page shown for one (a remembered page, history): the same.
  const ctx = { plugins: ["pip.crisp-cursors", "ivy.dusk-theme", "axidps.cursors"], store: [], packs };
  assert.strictEqual(H.pageFallback("plugin:pip.crisp-cursors", ctx), "plugin:axidps.cursors");
  assert.strictEqual(H.pageFallback("plugin:ivy.dusk-theme", ctx), "appearance");
  assert.strictEqual(H.pageFallback("plugin:axidps.cursors", ctx), "plugin:axidps.cursors");
});

test("sidebar leaves packs out", () => {
  const sec = H.sidebar({ plugins: [{ id: "a.code", title: "Code", on: true }, { id: "b.pack", title: "Pack", on: true }],
    packs: { "b.pack": "cursors" } });
  const plugins = sec.find(s => s.title === "Plugins");
  assert.deepStrictEqual(plugins.items.map(i => i.id), ["plugin:a.code"]);
  // Only packs: no Plugins heading at all.
  const only = H.sidebar({ plugins: [{ id: "b.pack", title: "Pack", on: true }], packs: { "b.pack": "themes" } });
  assert.strictEqual(only.some(s => s.title === "Plugins"), false);
});

test("searchEntries finds a pack by name and opens where it's used", () => {
  const out = H.searchEntries({ plugins: [
    { id: "pip.crisp-cursors", title: "Crisp Cursors", pack: "cursors", fields: ["ignored"] },
    { id: "ivy.dusk-theme", title: "Dusk", pack: "themes", tags: ["dark"] }] });
  const crisp = out.filter(e => e.label === "Crisp Cursors");
  assert.deepStrictEqual(crisp.map(e => [e.page, e.where]), [["plugin:axidps.cursors", "Cursors"]]);
  assert.strictEqual(out.some(e => e.label === "ignored"), false);
  const dusk = out.find(e => e.label === "Dusk");
  assert.deepStrictEqual([dusk.page, dusk.where, dusk.anchor], ["appearance", "Appearance", "theme"]);
  assert.match(dusk.kw, /theme/);
  assert.match(dusk.kw, /dark/);
  assert.strictEqual(H.searchSettings("crisp", out)[0].page, "plugin:axidps.cursors");
});

test("My themes and Import theme are in the settings search, on Appearance", () => {
  const all = H.searchEntries({});
  assert.ok(H.searchSettings("new theme", all).some(e => e.anchor === "my-themes"));
  for (const [q, anchor] of [["my themes", "my-themes"], ["theme editor", "my-themes"],
    ["import", "import-theme"], ["theme code", "import-theme"]]) {
    const hit = H.searchSettings(q, all);
    assert.strictEqual(hit[0] && hit[0].anchor, anchor, q);
    assert.strictEqual(hit[0].page, "appearance", q);
  }
  assert.strictEqual(H.searchSettings("import", all)[0].label, "Import theme");
  const copy = H.searchSettings("editable copy", all)[0];
  assert.deepStrictEqual([copy.label, copy.page, copy.anchor], ["Make an editable copy", "appearance", "theme"]);
});

test("downloads: the store's count, grouped, singular at one, none for a local plugin", () => {
  assert.deepStrictEqual(H.downloads({popularity: 39}), {n: "39", long: "39 downloads"});
  assert.deepStrictEqual(H.downloads({popularity: 1}), {n: "1", long: "1 download"});
  assert.deepStrictEqual(H.downloads({popularity: 0}), {n: "0", long: "0 downloads"});
  assert.deepStrictEqual(H.downloads({}), {n: "0", long: "0 downloads"});
  assert.deepStrictEqual(H.downloads({popularity: 12045.7}), {n: "12,045", long: "12,045 downloads"});
  assert.deepStrictEqual(H.downloads({popularity: -3}), {n: "0", long: "0 downloads"});
  assert.strictEqual(H.downloads({popularity: 9, local: true}), null);
  assert.strictEqual(H.downloads(null), null);
});

test("lineUpTargets: every widthable window but Fights, plugins included", () => {
  assert.deepStrictEqual(H.lineUpTargets([
    { key: "meter", id: "meter", widthable: true }, { key: "fights", id: "fights", widthable: true },
    { key: "darkharasho.conditions/conditions-1", id: "p3", widthable: true }, { key: "timeline", id: "timeline", widthable: false },
  ]), ["meter", "darkharasho.conditions/conditions-1"]);
});

test("settings search finds what a window counts in WvW", () => {
  const all = H.searchEntries({windows: [{id: "meter", name: "Meter", note: "Damage", sets: ["counts"]}]});
  for (const q of ["counts", "guards", "siege gates"])
    assert.ok(H.searchSettings(q, all).some(e => e.label === "Counts" && e.page === "win:meter" && e.anchor === "counts"), q);
});
