// The theme editor on dps.axi.link (/theme-editor/): the in-game hub's editor (theme-editor.js and the
// files it uses, copied by build.mjs, never forked) with the website as its host. This file is the
// host: the hub's markup helpers (G, as ui.js draws them), the wiring ui.js does for the editor
// (clicks, sliders, keys for the typed fields, outside clicks), and what the game's host does
// elsewhere: Copy code, Save file…, Open file…, a pasted code, Undo after a bulk change, and the
// work kept in localStorage["axidps-theme-editor"] (the file's JSON only). No Publish here.
import {ICONS} from "/hub-icons.js";

// The classic scripts' globals (top-level consts, so not on window).
/* global axidpsThemeEditor, axidpsThemeEdit, axidpsThemes, axidpsThemeEditorLoad */
const TED = axidpsThemeEditor, E = axidpsThemeEdit, T = axidpsThemes, L = axidpsThemeEditorLoad;
const KEY = "axidps-theme-editor";
const esc = v => String(v == null ? "" : v).replace(/[&<>"']/g, c =>
  ({"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"})[c]);

// ---- G: the hub's grouped lists and controls (ui.js G), with Lucide SVGs for its canvas icons ----
const TINT = {dim: "var(--h-dim)", faint: "var(--h-faint)", accent: "var(--h-acc)", good: "var(--h-good)"};
const icon = (name, size, colour) => `<svg class="lu" viewBox="0 0 24 24" width="${size}" height="${size}" aria-hidden="true"` +
  `${colour ? ` style="color:${TINT[colour] || colour}"` : ""}>` +
  (ICONS[name] || []).map(([tag, a]) => `<${tag} ${Object.entries(a).map(([k, v]) => `${k}="${v}"`).join(" ")}/>`).join("") + `</svg>`;
const G = {
  group: (title, rows, foot, extra) => (title ? `<h4 class="gh"><span>${esc(title)}</span>${extra || ""}</h4>` : `<div class="gsp"></div>`) +
    `<div class="gl">${rows.filter(Boolean).join("")}</div>` + (foot ? `<p class="gfoot">${esc(foot)}</p>` : ""),
  row: (label, ctl, o = {}) => `<div class="gr${o.go ? " go" : ""}${o.dis ? " dis" : ""}${o.ind ? " ind" : ""}"${o.attrs ? " " + o.attrs : ""}` +
    `${o.anchor ? ` data-anchor="${esc(o.anchor)}"` : ""}${o.tip ? ` data-tip="${esc(o.tip)}"` : ""}>${o.lead || ""}` +
    `<div class="gla">${o.labelHtml ? label : esc(label)}${o.sub ? `<small>${esc(o.sub)}</small>` : ""}</div>` +
    `<div class="gctl">${ctl || ""}${o.go ? icon("chevron-right", 15, "faint") : ""}</div></div>`,
  tog: (on, attrs) => `<span class="tog${on ? " on" : ""}"${attrs ? " " + attrs : ""}><i></i></span>`,
  seg: (opts, v, attrs) => `<div class="seg"${attrs ? " " + attrs : ""}>${opts.map(([o, l]) =>
    `<button data-v="${esc(o)}"${String(o) === String(v) ? ' class="on"' : ""}>${esc(l)}</button>`).join("")}</div>`,
  pop: (w, id, opts, v) => {
    const cur = opts.find(([o]) => String(o) === String(v)) || opts[0];
    const open = w.popOpen === id;
    return `<button class="popbtn${open ? " on" : ""}" data-popopen="${esc(id)}">${esc(cur[1])}${icon("chevrons-up-down", 13, "dim")}</button>` +
      (open ? `<div class="gmenu">${opts.map(([o, l]) => `<button data-v="${esc(String(o))}"${String(o) === String(cur[0]) ? ' class="on"' : ""}>` +
        `<span class="ck">${String(o) === String(cur[0]) ? icon("check", 13, "accent") : ""}</span>${esc(l)}</button>`).join("")}</div>` : "");
  },
  disc: (w, id, label, body, sub) => {
    const open = !!(w.disc && w.disc[id]);
    return `<div class="gdisc${open ? " open" : ""}" data-gdisc="${esc(id)}">${icon("chevron-right", 15, "dim")}<span>${esc(label)}</span>` +
      `${sub ? `<small>${esc(sub)}</small>` : ""}</div>` +
      (open ? body : "");
  },
};

// ---- the work, kept --------------------------------------------------------------------------
const read = () => { try { return localStorage.getItem(KEY); } catch (e) { return null; } };
const keep = TED.debounce(file => { try { localStorage.setItem(KEY, JSON.stringify(file)); } catch (e) { /* private mode: not kept */ } }, 300);
addEventListener("pagehide", () => keep.flush());
document.addEventListener("visibilitychange", () => { if (document.hidden) keep.flush(); });

const start = L.startFile(read(), E, T);
let state = {file: start.file, tab: "colours", advanced: {}, host: {publish: false, online: true}};
// msg: the line by the tabs (a file that couldn't be opened); copyBox: the code to copy by hand.
let msg = start.from === "lost" ? "Your saved theme couldn't be opened, so this is a new one from Midnight." : "";
let copyBox = null, live = false, frame = 0;
// Unreadable kept work is put aside (under KEY + ":lost") before the new theme takes its place.
if (start.from === "lost") { try { localStorage.setItem(KEY + ":lost", start.lost); } catch (e) { /* not kept */ } }
if (start.from !== "kept") keep(state.file);

// ---- drawing ---------------------------------------------------------------------------------
const page = document.querySelector("[data-tedpage]");
const host = page.querySelector(".tedhost");
const PUB = `<p class="gfoot tedpub"><a href="/docs/guide/themes/">To publish, import it in AxiDPS.</a></p>`;
// The website's parts of the toolbar: Open file… after Save file…, the publish line under it, and
// the code to copy by hand when the browser won't let the page copy.
const MAC = [navigator.userAgentData && navigator.userAgentData.platform, navigator.platform].some(v => /mac|iphone|ipad/i.test(v || ""));
// A row's label (the text before its <small> line), for the controls in it.
const rowLabel = el => { const g = el.closest(".gr"); const l = g && g.querySelector(".gla"); return l && l.firstChild ? l.firstChild.textContent.trim() : ""; };
// Names and roles the drawn controls need for keyboards and screen readers (the hub draws them for a mouse).
function label(root) {
  root.querySelectorAll(".tog").forEach(t => {
    Object.assign(t, {tabIndex: 0});
    t.setAttribute("role", "switch");
    t.setAttribute("aria-checked", String(t.classList.contains("on")));
    t.setAttribute("aria-label", rowLabel(t));
  });
  root.querySelectorAll(".gdisc").forEach(d => {
    d.tabIndex = 0;
    d.setAttribute("role", "button");
    d.setAttribute("aria-expanded", String(d.classList.contains("open")));
  });
  root.querySelectorAll('.field[data-ted="textStart"]').forEach(f => {
    f.tabIndex = 0;
    f.setAttribute("role", "textbox");
    f.setAttribute("aria-label", "Name");
  });
  root.querySelectorAll(".tsw").forEach(sw => sw.setAttribute("aria-label", `${rowLabel(sw) || sw.dataset.tip || "Colour"}, ${sw.dataset.v}`));
  root.querySelectorAll(".tpkown button").forEach(b => b.setAttribute("aria-label", `Use ${b.dataset.v}`));
  root.querySelectorAll(".tsl input").forEach(i => i.setAttribute("aria-label", rowLabel(i)));
  root.querySelectorAll(".ttabs button").forEach(b => { if (b.classList.contains("on")) b.setAttribute("aria-current", "true"); });
}
function decorate(root) {
  label(root);
  const bar = root.querySelector(".tedbar");
  if (!bar) return;
  bar.insertAdjacentHTML("beforeend", `<button data-site="open">Open file…</button>`);
  if (copyBox) bar.insertAdjacentHTML("afterend", `<div class="tedcopy"><input class="field" readonly aria-label="Theme code" ` +
    `value="${esc(copyBox)}"><p class="gfoot">Press ${MAC ? "Cmd" : "Ctrl"}+C to copy.</p></div>`);
  bar.insertAdjacentHTML("afterend", PUB);
}
// Focus survives a full render: the control it was on is found again by what it does (data-ted,
// data-path, data-v and the like). The text proxy has it while a field is typed in.
const sigOf = el => { const c = el.closest("[data-ted]"); return [el.tagName, c && c.dataset.ted, c && c.dataset.path, el.dataset.v,
  el.dataset.gdisc, el.dataset.popopen, el.dataset.site, el.dataset.ted, el.dataset.path].join("|"); };
const FOCUSABLE = "button, input, [tabindex]";
let textWas = null;
// The whole editor, or while a slider is dragged everything but the controls (as ui.js renderTed).
function render() {
  const tpl = document.createElement("template");
  tpl.innerHTML = TED.html(Object.assign({}, state, {note: msg || undefined}), G);
  decorate(tpl.content);
  if (!live || !host.firstElementChild) {
    const a = document.activeElement, had = a && host.contains(a) ? sigOf(a) : null, inMenu = had && a.closest(".gmenu");
    const wasOpen = state.popOpen;
    host.replaceChildren(tpl.content);
    const pk = state.pick && state.pick.path, box = pk && pk !== host._pickShown && host.querySelector(".tpk");
    host._pickShown = pk || null;
    if (box) box.scrollIntoView({block: "nearest"});
    if (state.text) {
      textWas = {id: state.text.id, pick: pk};
      // A picker slider keeps the focus (its arrow keys); anything else hands it to the proxy.
      const sl = had && a.matches("input[type=range]") && [...host.querySelectorAll(".tpk input[type=range]")].find(el => sigOf(el) === had);
      if (sl) sl.focus({preventScroll: true}); else proxyOn();
      return;
    }
    let to = null;
    if (textWas && document.activeElement === proxy || textWas && document.activeElement === document.body) {
      // A typed field ended: back to the name, or the swatch its picker opened from.
      to = textWas.id === "name" ? host.querySelector('[data-ted="textStart"]') :
        host.querySelector(`.tsw[data-path="${CSS.escape(textWas.pick || "")}"]`);
    } else if (wasOpen && !inMenu && host.querySelector(".gmenu")) {
      // A menu just opened: into it, on the current choice.
      to = host.querySelector(".gmenu button.on") || host.querySelector(".gmenu button");
    } else if (had) {
      to = [...host.querySelectorAll(FOCUSABLE)].find(el => sigOf(el) === had) ||
        (inMenu ? host.querySelector("[data-popopen]") : null);
    }
    textWas = null;
    proxyOff();
    if (to) to.focus({preventScroll: true});
    return;
  }
  if (!copyBox) { const old = host.querySelector(".tedcopy"); if (old) old.remove(); }
  for (const sel of [".tedbar", ".tedright", ".tednote", ".tpkhd"]) {
    const from = tpl.content.querySelector(sel), to = host.querySelector(sel);
    if (from && to && to.innerHTML !== from.innerHTML) to.replaceWith(from);
  }
  tpl.content.querySelectorAll(".tsl input[data-path]").forEach(i => {
    const cur = host.querySelector(`.tsl input[data-path="${CSS.escape(i.dataset.path)}"]`);
    if (!cur) return;
    const b = cur.nextElementSibling;
    if (b) b.textContent = i.nextElementSibling ? i.nextElementSibling.textContent : "";
    cur.parentElement.setAttribute("style", i.parentElement.getAttribute("style") || "");
  });
  tpl.content.querySelectorAll(".tsw[data-path]").forEach(nw => {
    const sw = host.querySelector(`.tsw[data-path="${CSS.escape(nw.dataset.path)}"]`);
    if (!sw) return;
    sw.dataset.v = nw.dataset.v;
    sw.querySelector("i").style.background = nw.querySelector("i").style.background;
    const c = sw.querySelector("code"), nc = nw.querySelector("code");
    if (c && nc) c.textContent = nc.textContent;
    sw.setAttribute("aria-label", nw.getAttribute("aria-label"));
  });
  tpl.content.querySelectorAll(".tpk .trk[data-k]").forEach(nt => {
    const t = host.querySelector(`.tpk .trk[data-k="${nt.dataset.k}"]`);
    if (t) t.style.background = nt.style.background;
  });
}

// ---- a short note with Undo (the hub's toast) -------------------------------------------------
const toastEl = page.querySelector(".htoast");
let toastUndo = null, toastT = 0;
function toast(text, undo) {
  toastEl.querySelector("span").textContent = text;
  const u = toastEl.querySelector(".hundo");
  toastUndo = typeof undo === "function" ? undo : null;
  u.style.display = toastUndo ? "" : "none";
  toastEl.classList.add("show");
  clearTimeout(toastT);
  toastT = setTimeout(hideToast, toastUndo ? 5000 : 2200);
}
function hideToast() { toastEl.classList.remove("show"); toastUndo = null; }
toastEl.querySelector(".hundo").onclick = () => { const f = toastUndo; hideToast(); if (f) f(); };

// ---- the editor's actions --------------------------------------------------------------------
// Changes to many colours at once get a note with Undo (ui.js TED_BULK).
const BULK = {fill: "Filled in the other colours.", colourBlind: "Using the colour-blind friendly set.",
  classReset: "Class colours are back to the usual ones.", fix: "Made it easier to read."};
function act(a, drag) {
  if (a.kind === "copy") { copyCode(); return; }
  if (a.kind === "save") { saveFile(); return; }
  if (a.kind === "publish" || a.kind === "use") return;
  const before = state.file;
  const r = TED.handle(state, a);
  state = r.state;
  live = !!drag;
  if (r.changed) {
    msg = "";
    copyBox = null;
    keep(state.file);
    if (BULK[a.kind]) toast(BULK[a.kind], () => act({kind: "replace", value: before}));
  }
  if (drag) { if (!frame) frame = requestAnimationFrame(() => { frame = 0; render(); }); return; }
  render();
}
// A whole theme in place of the work (Open file…, a pasted code), with Undo.
function load(file, text) {
  const before = state.file;
  state = Object.assign({}, state, {pick: null, text: null, popOpen: null, keep: null, fixShort: false});
  act({kind: "replace", value: file});
  toast(text, () => act({kind: "replace", value: before}));
}

// Copy code: the clipboard, else the code in a field, selected, to copy by hand.
async function copyCode() {
  const code = E.toCode(state.file);
  try {
    await navigator.clipboard.writeText(code);
    copyBox = null;
    render();
    toast("Copied the theme code.");
  } catch (e) {
    copyBox = code;
    live = false;
    render();
    const f = host.querySelector(".tedcopy input");
    if (f) { f.focus(); f.select(); }
  }
}
// Save file…: <id>.json, as AxiDPS writes it (2-space indent).
function saveFile() {
  keep.flush();
  const url = URL.createObjectURL(new Blob([JSON.stringify(state.file, null, 2)], {type: "application/json"}));
  const a = document.createElement("a");
  a.href = url;
  a.download = `${state.file.id || "theme"}.json`;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
// Open file…: the size first (a file bigger than a theme can be isn't read), then the import rules.
const fileInput = page.querySelector("[data-tedopen]");
fileInput.addEventListener("change", () => {
  const f = fileInput.files && fileInput.files[0];
  fileInput.value = "";
  if (!f) return;
  const fail = text => { msg = text; live = false; render(); };
  if (L.tooBig(f.size)) { fail("That file is bigger than a theme can be."); return; }
  f.text().then(text => {
    const r = E.fromFileText(text);
    if (r.error) { fail(E.importMessage(r.error)); return; }
    load(r.file, `Opened ${r.file.label || r.file.id}.`);
  }, () => fail("That file couldn't be read."));
});
// Paste a theme code: line breaks and spaces from chat are fine (fromCode strips them).
const codeIn = page.querySelector("[data-tedcode]"), codeMsg = page.querySelector("[data-tedcodemsg]");
function importCode() {
  const v = codeIn.value;
  if (!v.trim()) { codeMsg.textContent = "Paste a theme code first."; codeMsg.hidden = false; return; }
  const r = E.fromCode(v);
  if (r.error) { codeMsg.textContent = E.importMessage(r.error); codeMsg.hidden = false; return; }
  codeMsg.hidden = true;
  codeIn.value = "";
  load(r.file, `Imported ${r.file.label || r.file.id}.`);
}
page.querySelector("[data-tedimport]").addEventListener("click", importCode);
codeIn.addEventListener("keydown", e => { if (e.key === "Enter") { e.preventDefault(); importCode(); } });
codeIn.addEventListener("input", () => { codeMsg.hidden = true; });

// Start from: an editable copy of a built-in theme in place of the work, with Undo. The menu is the
// hub's pop-up (G.pop); its button asks rather than showing a current choice.
const startEl = page.querySelector("[data-tedstart]");
let startOpen = false;
function drawStart() {
  const opts = [["", "Choose a theme"]].concat(T.BUILTIN.map(b => [b.id, b.label]));
  startEl.innerHTML = `<div class="seg pop">${G.pop({popOpen: startOpen ? "start" : null}, "start", opts, "")}</div>`;
  const ph = startEl.querySelector('.gmenu button[data-v=""]');
  if (ph) ph.remove();
  // Opened: the focus goes into the menu.
  const first = startOpen && startEl.querySelector(".gmenu button");
  if (first) first.focus();
}
const closeStart = refocus => { startOpen = false; drawStart(); if (refocus) startEl.querySelector("[data-popopen]").focus(); };
startEl.addEventListener("click", e => {
  if (e.target.closest("[data-popopen]")) { if (startOpen) closeStart(true); else { startOpen = true; drawStart(); } return; }
  const v = e.target.closest(".gmenu [data-v]");
  if (!v) return;
  closeStart(true);
  const r = L.fromBuiltin(v.dataset.v, E, T);
  if (!r) return;
  load(r.file, `Started from ${r.label}.`);
  if (r.note) { msg = r.note; render(); }
});
drawStart();

// ---- wiring (ui.js tedClick, tedInput, hubKey and the outside clicks) -------------------------
host.addEventListener("click", e => {
  const t = e.target;
  if (t.closest("[data-site=open]")) { fileInput.click(); return; }
  const d = t.closest("[data-gdisc]");
  if (d) { act({kind: "advanced", value: d.dataset.gdisc}); return; }
  const po = t.closest("[data-popopen]");
  if (po) { act({kind: "pop", value: po.dataset.popopen}); return; }
  const el = t.closest("[data-ted]");
  if (!el || el.tagName === "INPUT" || el.disabled) return;
  const v = el.hasAttribute("data-v") ? el : t.closest("[data-v]");
  if (el.classList.contains("seg") && (!v || !el.contains(v))) return;
  act({kind: el.dataset.ted, path: el.dataset.path, value: v ? v.dataset.v : undefined});
});
const slider = (e, done) => {
  const i = e.target;
  if (!i.matches || !i.matches("input[data-ted]")) return;
  act({kind: i.dataset.ted, path: i.dataset.path, value: i.hasAttribute("data-num") ? Number(i.value) : i.value}, !done);
};
host.addEventListener("input", e => slider(e, false));
host.addEventListener("change", e => slider(e, true));
// A click elsewhere closes the font menu, and the colour picker (keeping a typed name). On click,
// not mousedown: drawing again on mousedown would replace what's under the pointer, and the click
// that should also switch a tab or press Copy code would land on nothing.
document.addEventListener("click", e => {
  const t = e.target.closest ? e.target : null;
  if (t === proxy) return;
  if (startOpen && !(t && t.closest("[data-tedstart] .seg.pop"))) { startOpen = false; drawStart(); }
  if (state.popOpen && !(t && t.closest(".tedhost .seg.pop"))) { state = Object.assign({}, state, {popOpen: null}); live = false; render(); }
  if ((state.pick || state.text) && !(t && t.closest(".tedhost .tpk, .tedhost .tsw, [data-tedfield]"))) act({kind: "blur"});
}, true);
// The typed fields (a colour's hex, the name) are drawn, so the page takes their keys (ui.js hubKey):
// the editing keys typeKey knows and single characters; Enter and Esc end the typing. Other keys
// (F5, Page Down…), keys with Ctrl, Alt or Cmd, and keys on real fields and sliders stay the browser's.
const EDIT_KEYS = new Set(["Backspace", "Delete", "ArrowLeft", "ArrowRight", "Home", "End", "Enter", "Escape"]);
const printable = k => typeof k === "string" && [...k].length === 1;
const ownKeys = t => !!(t && t.closest && t.closest("input, textarea, select, [contenteditable]"));
function typeKeys(keys) {
  live = false;
  for (const k of keys) { if (!state.text) break; act({kind: "key", value: k}); }
}
document.addEventListener("keydown", e => {
  if (e.ctrlKey || e.metaKey || e.altKey) return;
  const t = e.target;
  if (state.text && t === proxy) {
    // Characters come through the proxy's input events (on-screen keyboards send no usable keys).
    if (e.key === "Tab") { act({kind: "blur"}); return; }
    if (EDIT_KEYS.has(e.key)) { e.preventDefault(); typeKeys([e.key]); }
    return;
  }
  if (ownKeys(t)) return;
  if (state.text || state.pick) {
    if (e.key === "Tab") { act({kind: "blur"}); return; }
    if (!state.text) { if (e.key === "Escape") { e.preventDefault(); act({kind: "blur"}); } return; }
    if (!EDIT_KEYS.has(e.key) && !printable(e.key)) return;
    e.preventDefault();
    typeKeys([e.key]);
    return;
  }
  // Menus: Enter on an item chooses it (the button's own click); Esc closes without choosing.
  if (e.key === "Escape" && startOpen) { e.preventDefault(); closeStart(true); return; }
  if (e.key === "Escape" && state.popOpen) {
    e.preventDefault();
    const id = state.popOpen;
    state = Object.assign({}, state, {popOpen: null});
    live = false;
    render();
    const b = host.querySelector(`[data-popopen="${CSS.escape(id)}"]`);
    if (b) b.focus();
    return;
  }
  // The drawn switches, Advanced and the Name field: Enter and Space press them.
  if ((e.key === "Enter" || e.key === " ") && t && t.matches && t.matches('.tedhost .tog, .tedhost .gdisc, .tedhost .field[data-ted="textStart"]')) {
    e.preventDefault();
    t.click();
  }
});
// The proxy: an off-screen field that has the focus while a drawn field is typed in, so phones show
// their keyboard. What goes in becomes the same key actions; it's emptied after each one.
const proxy = page.querySelector("[data-tedproxy]");
function proxyOn() {
  proxy.setAttribute("aria-label", state.text.id === "hex" ? "Colour" : "Name");
  if (document.activeElement !== proxy) proxy.focus({preventScroll: true});
}
function proxyOff() { if (document.activeElement === proxy) proxy.blur(); proxy.value = ""; }
proxy.addEventListener("beforeinput", e => {
  if (!state.text || !e.cancelable) return;
  const k = e.inputType === "insertText" ? [...(e.data || "")] : e.inputType === "deleteContentBackward" ? ["Backspace"]
    : e.inputType === "deleteContentForward" ? ["Delete"] : /^insert(LineBreak|Paragraph)$/.test(e.inputType) ? ["Enter"] : null;
  if (!k) return;
  e.preventDefault();
  typeKeys(k);
});
// What a keyboard put in without a cancellable beforeinput (a composition, an autocorrect).
const flushProxy = () => { const v = proxy.value; proxy.value = ""; if (v && state.text) typeKeys([...v]); };
proxy.addEventListener("input", e => { if (!e.isComposing) flushProxy(); });
proxy.addEventListener("compositionend", flushProxy);
// Pasting into a typed field types what was pasted.
document.addEventListener("paste", e => {
  if (!state.text || (ownKeys(e.target) && e.target !== proxy)) return;
  e.preventDefault();
  const text = (e.clipboardData && e.clipboardData.getData("text")) || "";
  typeKeys([...text.replace(/\s+/g, " ").trim()]);
});

render();
