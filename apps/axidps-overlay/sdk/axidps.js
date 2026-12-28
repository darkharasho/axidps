// axidps plugin SDK (API version 1). Plugins load it with <script src="/_sdk/axidps.js"></script>.
//
// Two modes:
// - the overlay page itself (top level): only sets `axidpsKit`, the helpers the built-in windows
//   use (fmt, clock, esc, PROF, profColor, fightStatus, emptyText);
// - a plugin frame: also sets `window.axidps`, the plugin API, which talks to the page with
//   postMessage ({axidps: 1, type, ...}; see docs/plugins/api/protocol.md).
// Frames are sandboxed (opaque origin): the page is reached only through window.parent.
(function () {
  "use strict";

  // Profession colours (ids 1-9: Guardian, Warrior, Engineer, Ranger, Thief, Elementalist,
  // Mesmer, Necromancer, Revenant).
  const PROF = ["#888", "#72c1d9", "#ffd166", "#d09c59", "#8cdc82", "#c08f95", "#f68a87",
    "#b679d5", "#52a76f", "#d16e5a"];
  const DEFAULT_PROF = Object.freeze(PROF.slice());
  const HEX = /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/;

  function fmt(n) {
    n = Number(n) || 0;
    const a = Math.abs(n);
    if (a >= 1e6) return (n / 1e6).toFixed(a >= 1e7 ? 1 : 2) + "M";
    if (a >= 1e4) return (n / 1e3).toFixed(a >= 1e5 ? 0 : 1) + "k";
    return Math.round(n).toLocaleString();
  }
  function clock(ms) {
    const s = Math.floor((ms || 0) / 1000);
    return Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0");
  }
  function esc(s) {
    return String(s ?? "").replace(/[&<>"]/g, c => ({"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;"}[c]));
  }
  function profColor(prof) { return PROF[prof] || PROF[0]; }
  // The title bar's fight state for a feed (null: no core yet; `cleared`: Clear fight applied).
  function fightStatus(feed) {
    if (!feed) return {text: "waiting for core", live: false};
    if (feed.cleared) return {text: "cleared", live: false};
    const dur = clock(feed.fight && feed.fight.duration_ms);
    if (feed.past != null) return {text: "past fight " + dur, live: false, past: true};
    if (feed.state === "fight") return {text: "in combat " + dur, live: true};
    if (feed.state === "last") return {text: "last fight " + dur, live: false};
    if (feed.game_updated) return {text: "needs an update", live: false};
    return {text: "out of combat", live: false};
  }
  // What an empty window says for a feed.
  function emptyText(feed) {
    if (!feed) return "Waiting for axidps core.";
    if (feed.cleared) return "Cleared. The next fight starts fresh.";
    // The game changed under the DLL: no fight can start until AxiDPS is updated.
    if (feed.state === "idle" && feed.game_updated) {
      return "Guild Wars 2 just updated. AxiDPS needs an update for fights and logs.";
    }
    if (feed.state === "idle") return "No fight yet.";
    return "No squad data for this fight yet.";
  }
  // The boons and conditions axidps ships icons for (axidps.buffIcon): the buff ids the feeds use
  // (`boons` keys, `strips`/`cleanses` ids, combat `buff` skills), each icon's file under
  // /_sdk/icons/buffs/, and the game's name for it.
  const BUFFS = [
    [743, "aegis", "Aegis"], [30328, "alacrity", "Alacrity"], [725, "fury", "Fury"],
    [740, "might", "Might"], [717, "protection", "Protection"], [1187, "quickness", "Quickness"],
    [718, "regeneration", "Regeneration"], [26980, "resistance", "Resistance"],
    [873, "resolution", "Resolution"], [1122, "stability", "Stability"],
    [719, "swiftness", "Swiftness"], [726, "vigor", "Vigor"],
    [736, "bleeding", "Bleeding"], [720, "blind", "Blinded"], [737, "burning", "Burning"],
    [722, "chilled", "Chilled"], [861, "confusion", "Confusion"], [721, "crippled", "Crippled"],
    [791, "fear", "Fear"], [727, "immobile", "Immobile"], [723, "poison", "Poisoned"],
    [26766, "slow", "Slow"], [27705, "taunt", "Taunt"], [19426, "torment", "Torment"],
    [738, "vulnerability", "Vulnerability"], [742, "weakness", "Weakness"],
  ].map(([id, file, name], i) => Object.freeze({id, name, file, kind: i < 12 ? "boon" : "condition"}));
  Object.freeze(BUFFS);
  const kit = {fmt, clock, esc, PROF, profColor, fightStatus, emptyText, BUFFS};

  // Text size (Settings): the meter windows' text as a percentage of the theme's size. Compact
  // mode is spacing only; rows, title bars and columns follow the text so it is never clipped.
  // The page and the SDK share these (the page as `axidpsText`).
  const TEXT_SIZES = [[80, "Smallest"], [90, "Small"], [100, "Normal"], [115, "Large"], [130, "Larger"],
    [150, "Largest"]];
  // A stored text size: any whole percent from 80 to 150 (Settings' slider; the named sizes above
  // are marks on it), else 100.
  const TEXT_MIN = 80, TEXT_MAX = 150;
  const textSize = v => typeof v === "number" && Number.isInteger(v) && v >= TEXT_MIN && v <= TEXT_MAX ? v : 100;
  const LH = 1.3; // the page's line-height
  const lineOf = (f, s) => Math.ceil(f * s * LH - 1e-6);
  // Row, title bar, table header, footer and title bar button heights (px) for a theme's style
  // ({fs, rh, bh}) at scale s. Without compact, the theme's sizes grow or shrink with the text
  // line; compact rows are the text line and nothing more, its bar, header and footer a few px over.
  function textMetrics(st, s, compact) {
    const n = (v, d) => typeof v === "number" && v > 0 ? v : d;
    const fs = n(st && st.fs, 12), rh = n(st && st.rh, 21), bh = n(st && st.bh, 32);
    const grow = f => f * (s - 1) * LH;
    const tbh = Math.round(22 * s);
    if (compact) return {rh: lineOf(fs, s), bh: Math.max(lineOf(fs, s) + 6, tbh), hh: lineOf(10.5, s) + 2,
      fh: lineOf(11, s) + 1, tbh};
    return {rh: Math.round(rh + grow(fs)), bh: Math.max(Math.round(bh + grow(fs)), tbh + 4),
      hh: Math.round(22 + grow(10.5)), fh: Math.round(22 + grow(11)), tbh};
  }
  // A table column w px wide at Normal without compact: its text part (w less 6 px padding a side)
  // scales with the text; compact pads 4 px a side.
  const colWidth = (w, s, compact) => Math.round((w - 12) * s + (compact ? 8 : 12));
  // A box sized for its text (a name column, a window's body, a chart): scales with the text, and
  // compact takes 80% of it.
  const boxWidth = (n, s, compact) => Math.round(n * s * (compact ? 0.8 : 1));
  const text = {SIZES: TEXT_SIZES, MIN: TEXT_MIN, MAX: TEXT_MAX, size: textSize, metrics: textMetrics, col: colWidth, box: boxWidth};

  // Where a tooltip goes inside a frame of W x H for an element at rect r: centred under it, above
  // it when there is no room below, and always kept inside the frame (an autosized frame is only
  // as big as its content, so the tip may overlap the element rather than be cut off).
  function tipPos(r, tw, h, W, H) {
    let x = r.left + (r.width - tw) / 2, y = r.bottom + 2;
    if (y + h > H - 2) y = r.top - h - 2;
    x = Math.max(2, Math.min(x, W - tw - 2));
    y = Math.max(2, Math.min(y, H - h - 2));
    return [x, y];
  }

  // The page's fonts and base look, so plain HTML in a frame matches the built-in windows.
  const FONTS = [["IBM Plex Sans", "IBMPlexSans-Regular", "400"], ["IBM Plex Sans", "IBMPlexSans-SemiBold", "600 700"],
    ["Fira Code", "FiraCode-Regular", "400"], ["Fira Code", "FiraCode-SemiBold", "600 700"],
    ["Lato", "Lato-Regular", "400"], ["Lato", "Lato-Bold", "600 700"], ["Cinzel", "Cinzel-Bold", "400 700"]];
  const BASE_CSS = FONTS.map(([f, file, wt]) =>
    `@font-face { font-family: "${f}"; src: url(/_sdk/fonts/${file}.ttf); font-weight: ${wt}; }`).join("\n") + `
:root { --bg: #12151b; --bar: #12151b; --raise: #1a1e26; --raise-hi: #222833; --btn: #232a35;
  --btn-hi: #2e3746; --line: #242a34; --line-hi: #343c49; --text: #e8eaee; --title: #f2f4f7;
  --dim: #8d96a5; --faint: #646d7a; --accent: #7aa2f7; --accent-hi: #a9c1ff; --accent-line: #34456a;
  --accent-soft: rgba(122,162,247,.13); --good: #9ece6a; --bad: #f7768e; --tip: #0b0d11;
  --font: "IBM Plex Sans", system-ui, sans-serif; --fs: 12px; --r: 10px; --rs: 6px; --bw: 1px;
  --rh: 21px; --bh: 32px; --text-scale: 1; }
* { user-select: none; -webkit-user-select: none; cursor: default; box-sizing: border-box; }
html, body { margin: 0; background: transparent; overflow: hidden; color: var(--text); font: var(--fs)/1.3 var(--font); }
body { display: inline-block; width: max-content; vertical-align: top; }
/* In a see-through window, straight over the game: light text with a dark edge, on any theme. */
body.axidps-clear { --text: #eef1f5; --title: #ffffff; --dim: #d3d8e0; --faint: #b9c0cb; color: var(--text);
  text-shadow: 0 0 2px #000, 0 1px 2px #000, 0 0 4px rgba(0,0,0,.6); }
/* A page in the hub's Options: as wide as the page. */
body.axidps-page { display: block; width: auto; }
/* A window whose width is fixed on its page: the body fills it, so the content reflows. */
body.axidps-fixw { display: block; width: auto; }
/* A fixed height: what doesn't fit scrolls. */
html.axidps-fixh, body.axidps-fixh { overflow-y: auto; }
b, strong { font-weight: 600; }
.axidps-tip { position: fixed; display: none; padding: 3px 8px; background: var(--tip); color: var(--text);
  border: 1px solid var(--line-hi); border-radius: var(--rs); white-space: nowrap; pointer-events: none;
  font-size: calc(11px * var(--text-scale)); z-index: 2147483647; }`;

  const TYPES = ["fight", "players", "squad", "combat", "logs", "position", "build", "game", "wvw", "hotkey", "channel", "look", "edit", "settings", "perf", "frame", "opened", "cursors", "popup"];
  const clone = v => v === undefined ? undefined : JSON.parse(JSON.stringify(v));
  function str(v) {
    if (typeof v === "string") return v;
    if (v instanceof Error) return v.stack || String(v);
    try { const j = JSON.stringify(v); return j === undefined ? String(v) : j; } catch (e) { return String(v); }
  }

  // The game icons a `textures` rule can name (the wire list, axidps_overlay_shm::texstyle).
  const TEXTURE_TARGETS = ["commander.red", "commander.orange", "commander.yellow", "commander.green",
    "commander.cyan", "commander.blue", "commander.purple", "commander.magenta", "commander.white",
    "squad.commander", "squad.lieutenant", "mentor", "marker.arrow", "marker.circle", "marker.heart",
    "marker.square", "marker.star", "marker.spiral", "marker.triangle", "marker.cross",
    "selection.orange", "selection.blue", "selection.green", "selection.red", "target",
    "target.personal", "target.combined", "target.attack", "target.attack-selected"];
  const MAX_TEXTURE_RULES = 64;
  // The largest settings object the page saves, in bytes of JSON (the page's MAX_SETTINGS).
  const MAX_SETTINGS = 16384;
  function utf8Len(s) {
    if (typeof TextEncoder === "function") return new TextEncoder().encode(s).length;
    return unescape(encodeURIComponent(s)).length;
  }

  // The plugin API for a frame's window `win` (its parent is the overlay page).
  function makeSdk(win) {
    const parent = win.parent;
    const post = (type, body) => {
      try { parent.postMessage(Object.assign({axidps: 1, type}, body || {}), "*"); return true; } catch (e) { return false; /* page gone */ }
    };
    const log = (level, msg) => post("log", {level, msg: String(msg).slice(0, 1000)});
    const handlers = {fight: [], players: [], squad: [], combat: [], logs: [], position: [], build: [], game: [], wvw: [], hotkey: [], channel: [], look: [], edit: [], settings: [], perf: [], frame: [], opened: [], cursors: [], popup: []};
    const last = {};
    let info = null;
    const readyQ = [];
    let settings = {};
    let auto = true, lastSize = "";
    const call = (fn, v) => { try { fn(v); } catch (e) { log("error", str(e)); } };
    // `combat` and `hotkey` are streams of new events, not a state: a late handler isn't given an
    // old one.
    const emit = (type, v) => {
      if (type !== "combat" && type !== "hotkey" && type !== "channel") last[type] = {v};
      for (const fn of handlers[type].slice()) call(fn, clone(v));
    };

    const doc = win.document;
    // A pack theme's fonts (look.fonts: [{family, data}], data: URLs): one <style>, replaced each look.
    let fontStyle = null;
    const FONT_DATA = /^data:font\/(woff2|ttf);base64,[A-Za-z0-9+/]+=*$/;
    const goodFonts = fs => (Array.isArray(fs) ? fs : []).filter(f => f && typeof f === "object" &&
      typeof f.family === "string" && typeof f.data === "string" && FONT_DATA.test(f.data));
    function applyFonts(fonts) {
      if (!doc || !doc.createElement) return;
      const css = goodFonts(fonts).map(f => `@font-face { font-family: "${f.family.replace(/[^\w .-]/g, "")}"; ` +
        `src: url(${f.data}) format("${FONT_DATA.exec(f.data)[1] === "woff2" ? "woff2" : "truetype"}"); }`).join("\n");
      if (!fontStyle) {
        if (!css) return;
        fontStyle = doc.createElement("style");
        (doc.head || doc.documentElement).appendChild(fontStyle);
      }
      if (fontStyle.textContent !== css) fontStyle.textContent = css;
    }
    let inPage = false; // a page in the hub's Options (the `frame` event): the hub's own text size
    // The latest `frame` flags, as body classes. The page can send them before the body exists
    // (the document still loading a <script src>), so start() applies them again.
    let frameFlags = null;
    function markBody() {
      if (!frameFlags || !doc || !doc.body) return;
      doc.body.classList.toggle("axidps-clear", frameFlags.clear);
      doc.body.classList.toggle("axidps-page", frameFlags.page);
      doc.body.classList.toggle("axidps-fixw", frameFlags.fixW);
      doc.body.classList.toggle("axidps-fixh", frameFlags.fixH);
      const root = doc.documentElement;
      if (root && root.classList) root.classList.toggle("axidps-fixh", frameFlags.fixH);
    }
    function applyLook(l) {
      if (!doc || !doc.documentElement) return;
      const root = doc.documentElement.style;
      for (const [k, v] of Object.entries(l.tokens || {})) {
        if (/^[a-z-]+$/.test(k) && typeof v === "string") root.setProperty("--" + k, v);
      }
      const st = l.style || {};
      applyFonts(l.fonts);
      if (typeof st.font === "string") root.setProperty("--font", st.font);
      for (const k of ["r", "rs", "bw"]) if (typeof st[k] === "number") root.setProperty("--" + k, st[k] + "px");
      // The text size and compact mode: --fs, --rh and --bh as the page's own windows have them.
      const s = inPage ? 1 : l.textScale, m = textMetrics(st, s, !!l.compact);
      root.setProperty("--text-scale", String(s));
      root.setProperty("--fs", Math.round((typeof st.fs === "number" ? st.fs : 12) * s * 100) / 100 + "px");
      root.setProperty("--rh", m.rh + "px");
      root.setProperty("--bh", m.bh + "px");
      for (let i = 1; i < PROF.length; i++) root.setProperty("--prof-" + i, PROF[i]);
      if (doc.body) {
        doc.body.classList.toggle("compact", !!l.compact);
        doc.body.classList.toggle("caps", !!st.caps);
      }
    }
    function measure() {
      if (!auto || !doc || !doc.body) return;
      // The exact size, fractions included: the window around the frame then lays out as the
      // same content would in the page itself (rounded up, it could be a pixel taller).
      const r = doc.body.getBoundingClientRect();
      const key = r.width + "x" + r.height;
      if (key === lastSize) return;
      lastSize = key;
      post("resize", {w: r.width, h: r.height});
    }

    win.addEventListener("message", e => {
      if (e.source !== parent) return;
      const m = e.data;
      if (!m || typeof m !== "object" || m.axidps !== 1) return;
      switch (m.type) {
        case "ready":
          info = {plugin: m.plugin, window: m.window, api: m.api, permissions: clone(m.permissions) || []};
          lastSize = ""; measure();
          for (const fn of readyQ.splice(0)) call(fn, clone(info));
          break;
        case "fight": emit("fight", m.feed); break;
        case "players": emit("players", m.players); break;
        case "squad": emit("squad", m.squad); break;
        case "combat": emit("combat", m.batch); break;
        case "logs": emit("logs", m.logs); break;
        case "position": emit("position", m.position); break;
        case "build": emit("build", m.build === undefined ? null : m.build); break;
        case "game": emit("game", m.game); break;
        case "wvw": emit("wvw", m.wvw); break;
        case "hotkey": emit("hotkey", m.hotkey); break;
        case "channel": emit("channel", {channel: m.channel, from: m.from, data: m.data === undefined ? null : m.data}); break;
        case "look": {
          // textScale: the text size as a factor (1 = Normal; a page without the setting sends none).
          const ts = typeof m.textScale === "number" ? textSize(Math.round(m.textScale * 100)) / 100 : 1;
          const l = {theme: m.theme, tokens: m.tokens, style: m.style, opacity: m.opacity, compact: m.compact, rows: m.rows,
            textScale: ts, fonts: goodFonts(m.fonts).map(f => ({family: f.family, data: f.data}))};
          // The class colours, in place (a plugin may hold PROF): a bad or missing one is the default.
          for (let i = 0; i < PROF.length; i++) {
            const c = Array.isArray(m.prof) ? m.prof[i] : undefined;
            PROF[i] = typeof c === "string" && HEX.test(c) ? c : DEFAULT_PROF[i];
          }
          l.prof = PROF.slice();
          applyLook(l);
          emit("look", l);
          break;
        }
        case "edit": emit("edit", !!m.on); break;
        case "frame": {
          const f = {clear: m.clear === true, page: m.page === true, fixW: m.fixW === true, fixH: m.fixH === true};
          const fixed = !frameFlags || frameFlags.fixW !== f.fixW || frameFlags.fixH !== f.fixH;
          frameFlags = f;
          markBody();
          if (inPage !== f.page) { inPage = f.page; if (last.look) applyLook(last.look.v); }
          emit("frame", f);
          // The body's size changes with a hub page or a fixed width: tell the page at once.
          if (f.page || fixed) { lastSize = ""; measure(); }
          break;
        }
        case "perf": emit("perf", m.perf); break;
        case "cursors": emit("cursors", m.state); break;
        case "popup": emit("popup", {on: m.on === true, shown: m.shown === true}); break;
        case "opened": emit("opened", {from: typeof m.from === "string" ? m.from : null, data: m.data === undefined ? null : m.data}); break;
        case "settings":
          settings = m.value && typeof m.value === "object" ? m.value : {};
          emit("settings", settings);
          break;
        case "ping": post("pong", {n: m.n}); break;
        case "gw2token": {
          const done = tokens.get(m.n);
          if (done) {
            tokens.delete(m.n);
            done(m.token && typeof m.token === "object" ? m.token : {token: null, error: typeof m.error === "string" ? m.error : "no token"});
          }
          break;
        }
        case "files": {
          const f = filing.get(m.n);
          if (!f) break;
          if (Array.isArray(m.progress)) {
            if (f.onProgress) { try { f.onProgress(m.progress[0], m.progress[1]); } catch (e) { log("error", str(e)); } }
          } else if (typeof m.error === "string") {
            filing.delete(m.n);
            f.reject(new Error(m.error));
          } else if ("ok" in m) {
            filing.delete(m.n);
            f.resolve(m.ok);
          }
          break;
        }
        case "layer": {
          const f = layering.get(m.n);
          if (!f) break;
          layering.delete(m.n);
          if (typeof m.error === "string") f.reject(new Error(m.error));
          else f.resolve(m.ok === undefined ? null : m.ok);
          break;
        }
        case "copied": {
          const done = copies.get(m.n);
          if (done) { copies.delete(m.n); done(m.ok === true); }
          break;
        }
        case "key": typeKey(m.key); break;
        case "unfocus": if (doc && typable(doc.activeElement)) doc.activeElement.blur(); break;
      }
    });

    // Typing in a page in the hub. The game keeps the keyboard, so while one of the page's text
    // fields has focus (an <input> of type text, search, url or tel, or a <textarea>) the page
    // says so ("typing") and axidps sends it each key: a character or an editing key's name
    // (Backspace, Delete, ArrowLeft, ArrowRight, Home, End, Enter, Escape). Each one fires a
    // keydown on the field first (preventDefault skips it), then edits the field and fires
    // "input", as a browser would. Escape also takes the focus away.
    const typable = el => !!el && !el.disabled && !el.readOnly && (el.tagName === "TEXTAREA" ||
      (el.tagName === "INPUT" && /^(text|search|url|tel)?$/i.test(el.getAttribute("type") || "")));
    let typing = false;
    const typingNow = () => {
      const on = !!doc && typable(doc.activeElement);
      if (on !== typing) { typing = on; post("typing", {on}); }
    };
    if (doc && doc.addEventListener) {
      doc.addEventListener("focusin", typingNow);
      // After the blur, focus may land on another field of the page.
      doc.addEventListener("focusout", () => setTimeout(typingNow, 0));
    }
    function typeKey(k) {
      const el = doc && doc.activeElement;
      if (!typable(el) || typeof k !== "string" || !k) return;
      const KE = win.KeyboardEvent || win.Event;
      if (!el.dispatchEvent(new KE("keydown", {key: k, bubbles: true, cancelable: true}))) return;
      const v = String(el.value);
      let a = typeof el.selectionStart === "number" ? el.selectionStart : v.length;
      let b = typeof el.selectionEnd === "number" ? el.selectionEnd : a;
      if (b < a) [a, b] = [b, a];
      const caret = c => { try { el.setSelectionRange(c, c); } catch (e) { /* no selection on this field */ } };
      const edit = (nv, c) => {
        el.value = nv;
        caret(c);
        el.dispatchEvent(new win.Event("input", {bubbles: true}));
      };
      switch (k) {
        case "Backspace":
          if (a !== b) edit(v.slice(0, a) + v.slice(b), a);
          else if (a > 0) edit(v.slice(0, a - 1) + v.slice(a), a - 1);
          return;
        case "Delete":
          if (a !== b) edit(v.slice(0, a) + v.slice(b), a);
          else if (a < v.length) edit(v.slice(0, a) + v.slice(a + 1), a);
          return;
        case "ArrowLeft": return caret(a !== b ? a : Math.max(0, a - 1));
        case "ArrowRight": return caret(a !== b ? b : Math.min(v.length, b + 1));
        case "Home": return caret(0);
        case "End": return caret(v.length);
        case "Escape": el.blur(); return;
        case "Enter":
          if (el.tagName !== "TEXTAREA") {
            // As a browser does: Enter in a form's field submits it.
            const f = el.form;
            if (f && typeof f.requestSubmit === "function") f.requestSubmit();
            return;
          }
          k = "\n";
      }
      if ([...k].length !== 1) return;
      const max = typeof el.maxLength === "number" && el.maxLength >= 0 ? el.maxLength : Infinity;
      if (v.length - (b - a) + k.length > max) return;
      edit(v.slice(0, a) + k + v.slice(b), a + k.length);
    }

    // console.warn / console.error and uncaught errors reach the axidps log as `plugin <id>: ...`.
    const con = win.console;
    if (con) for (const level of ["warn", "error"]) {
      const orig = con[level];
      con[level] = function (...a) {
        log(level, a.map(str).join(" "));
        if (typeof orig === "function") return orig.apply(con, a);
      };
    }
    win.addEventListener("error", e => {
      log("error", (e && e.message || "error") + (e && e.filename ? ` (${e.filename}:${e.lineno || 0})` : ""));
    });
    win.addEventListener("unhandledrejection", e => log("error", "unhandled rejection: " + str(e && e.reason)));

    // The frame's DOM: base styles now, then the size reports and tooltips once the body exists.
    if (doc && doc.createElement) {
      const style = doc.createElement("style");
      style.textContent = BASE_CSS;
      (doc.head || doc.documentElement).appendChild(style);
      const start = () => {
        const tip = doc.createElement("div");
        tip.className = "axidps-tip";
        doc.body.appendChild(tip);
        // Tooltips for [data-tip] (placed by tipPos).
        win.addEventListener("mouseover", e => {
          const el = e.target && e.target.closest && e.target.closest("[data-tip]");
          if (!el || !el.dataset.tip) { tip.style.display = "none"; return; }
          tip.textContent = el.dataset.tip;
          tip.style.display = "block";
          const W = doc.documentElement.clientWidth, H = doc.documentElement.clientHeight;
          const [x, y] = tipPos(el.getBoundingClientRect(), tip.offsetWidth, tip.offsetHeight, W, H);
          tip.style.left = x + "px"; tip.style.top = y + "px";
        });
        win.addEventListener("mouseout", e => { if (!e.relatedTarget) tip.style.display = "none"; });
        win.addEventListener("wheel", () => { tip.style.display = "none"; }, {passive: true});
        if (typeof win.ResizeObserver === "function") new win.ResizeObserver(measure).observe(doc.body);
        else win.setInterval(measure, 250);
        markBody();
        measure();
        if (last.look) applyLook(last.look.v);
      };
      if (doc.readyState === "loading") doc.addEventListener("DOMContentLoaded", start);
      else if (doc.body) start();
    }

    // Copies and GW2 API token asks waiting for the page's answer, by number.
    const copies = new Map(), tokens = new Map(), filing = new Map(), layering = new Map();
    let copyN = 0, tokenN = 0, fileN = 0, layerN = 0;
    const layers = new Map();
    const LAYER_NAME = /^[a-z0-9_-]{1,32}$/;
    // One world layer: set() waits as long as the host takes (a big pack); the rest don't wait.
    const makeLayer = name => {
      const clean = list => Array.isArray(list) ? list.filter(i => Number.isInteger(i) && i >= 0 && i <= 4294967295) : [];
      return {
        set(contents) {
          const c = contents && typeof contents === "object" ? contents : {};
          if (!Number.isInteger(c.map) || c.map < 1) return Promise.reject(new Error("layer.set needs a map id"));
          const icons = c.icons === undefined ? [] : c.icons, trails = c.trails === undefined ? [] : c.trails;
          if (!Array.isArray(icons)) return Promise.reject(new Error("layer.set: icons must be an array"));
          if (!Array.isArray(trails)) return Promise.reject(new Error("layer.set: trails must be an array"));
          const n = ++layerN;
          return new Promise((resolve, reject) => {
            layering.set(n, {resolve, reject});
            if (!post("layer", {n, op: "set", name, map: c.map, icons, trails})) {
              layering.delete(n);
              reject(new Error("layer.set: can't send: no page to take it"));
            }
          });
        },
        hide(list) { post("layer", {n: ++layerN, op: "hide", name, ids: clean(list)}); },
        show(list) { post("layer", {n: ++layerN, op: "show", name, ids: clean(list)}); },
        clear() { post("layer", {n: ++layerN, op: "clear", name}); },
      };
    };
    // One files call: resolves with the page's answer. download and import wait as long as they
    // take; the rest give up after 20 s.
    const fileAsk = (op, fields, onProgress) => {
      const n = ++fileN;
      return new Promise((resolve, reject) => {
        filing.set(n, {resolve, reject, onProgress});
        post("files", Object.assign({n, op}, fields));
        if (op !== "download" && op !== "import") {
          setTimeout(() => { if (filing.delete(n)) reject(new Error("no answer")); }, 20000);
        }
      });
    };
    const sdk = Object.assign({}, kit, {
      api: 1,
      // A short notice at the top of the screen, with your plugin's name on it: kind "info"
      // (default), "good" or "bad". At most one every 2 seconds; the player can turn them off.
      toast(text, kind) {
        const t = String(text ?? "").trim().slice(0, 140);
        if (!t) return;
        post("toast", Object.assign({text: t}, ["info", "good", "bad"].includes(kind) ? {kind} : {}));
      },
      // Play a sound: "ping", "alert", "done" or "error", or a 16-bit PCM .wav file in your
      // plugin's folder ("sounds/pull.wav", at most 512 KB and 10 s). At most one a second; the
      // player sets the volume or turns them off.
      // The GW2 API, with the `gw2api` permission: token() resolves to {token, permissions,
      // expires} (a subtoken of the player's key, limited to the manifest's `gw2api` list and
      // what the key allows, good until `expires`), or {token: null, error} (no key saved, ...).
      gw2api: {
        token() {
          const n = ++tokenN;
          return new Promise(resolve => {
            tokens.set(n, resolve);
            post("gw2token", {n});
            setTimeout(() => { if (tokens.delete(n)) resolve({token: null, error: "no answer"}); }, 20000);
          });
        },
      },
      // Files kept for this plugin, with the `files` permission (the player is offered to delete
      // them when uninstalling). Paths are relative, like "packs/a.taco". All calls return Promises that
      // reject with an Error(message). A FileInfo is {name, size, dir, modified}.
      files: {
        // Download a URL on the manifest's `network` list into `path`; onProgress(got, total)
        // runs as it goes (total may be null).
        download(url, path, opts) {
          const onProgress = opts && typeof opts.onProgress === "function" ? opts.onProgress : null;
          return fileAsk("download", {url: String(url), path: String(path)}, onProgress);
        },
        // The player picks a file on their computer; it is copied to `path`. Call it from a click handler.
        import(path) { return fileAsk("import", {path: String(path)}); },
        list(dir) { return fileAsk("list", {path: String(dir ?? "")}); },
        stat(path) { return fileAsk("stat", {path: String(path)}); },
        usage() { return fileAsk("usage", {}); },
        // The file as "text" or (default) "bytes" (an ArrayBuffer).
        read(path, as) {
          const enc = String(path).split("/").map(encodeURIComponent).join("/");
          return win.fetch("/_files/" + enc).then(r => {
            if (!r.ok) throw new Error("not found");
            return as === "text" ? r.text() : r.arrayBuffer();
          });
        },
        // A string, an ArrayBuffer or a typed array/view, at most 8 MB; anything else rejects "bad data".
        write(path, data) {
          const tag = Object.prototype.toString.call(data);
          if (typeof data !== "string" && tag !== "[object ArrayBuffer]") {
            if (!(win.ArrayBuffer && win.ArrayBuffer.isView(data) || ArrayBuffer.isView(data))) return Promise.reject(new Error("bad data"));
            data = new Uint8Array(data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength));
          }
          return fileAsk("write", {path: String(path), data});
        },
        remove(path) { return fileAsk("remove", {path: String(path)}); },
      },
      // Send data (anything JSON, at most 16 KB) on one of the manifest's `channels`, to every
      // other window of the plugins that name the same channel. At most 20 a second.
      send(channel, data) {
        let j;
        try { j = JSON.stringify(data === undefined ? null : data); } catch (e) { j = undefined; }
        if (typeof j !== "string") { log("error", "send: the data can't be sent as JSON"); return; }
        post("channel", {channel: String(channel), data: JSON.parse(j)});
      },
      sound(name) {
        if (typeof name === "string" && name) post("sound", {name: name.slice(0, 120)});
      },
      // Put text on the clipboard. Only right after the player clicks in the overlay (call it
      // from a click handler). Resolves to whether it worked.
      copy(text) {
        const n = ++copyN;
        return new Promise(resolve => {
          copies.set(n, resolve);
          post("copy", {n, text: String(text ?? "").slice(0, 4096)});
          setTimeout(() => { if (copies.delete(n)) resolve(false); }, 3000);
        });
      },
      // The event types this axidps can send (`on` ignores any other): a plugin checks here for
      // an event added after its own minimum axidps, like "squad".
      events: TYPES.slice(),
      // The `type`s a `combat` event can have, for the same check ("siege" came later).
      combatTypes: ["strike", "condi", "heal", "buff", "buff_end", "cast", "state", "target", "siege"],
      // The logs axidps saved (the `logs` event lists them): `fetch(name)` resolves to the
      // file's bytes as an ArrayBuffer. Needs the `logs` permission.
      logs: {
        fetch(name) {
          if (typeof name !== "string" || !name) return Promise.reject(new Error("logs.fetch needs a log name"));
          return win.fetch("/_logs/" + encodeURIComponent(name)).then(r => {
            if (!r.ok) throw new Error("log " + name + ": " + r.status);
            return r.arrayBuffer();
          });
        },
      },
      // The URL of a specialization's icon (the feed's `spec`, like "Firebrand"), the same icons
      // the built-in tables show; "" for none. specIcon(spec, "svg") is the vector one, sharp at
      // any size (axidps 1.0.13 and later; older builds have only the 40px PNGs).
      specIcon(spec, kind) {
        if (typeof spec !== "string" || !spec) return "";
        return "/_sdk/icons/" + encodeURIComponent(spec) + (kind === "svg" ? ".svg" : ".png");
      },
      // The URL of a boon's or condition's icon (an SVG, sharp at any size), by buff id (a number
      // or numeric string, as the `boons` keys are) or by name ("Might", "might"); "" for a buff
      // axidps has no icon for (axidps 1.1.5 and later). axidps.BUFFS lists them.
      buffIcon(buff) {
        const k = typeof buff === "number" || (typeof buff === "string" && /^\d+$/.test(buff)) ? Number(buff) : null;
        const n = k === null && typeof buff === "string" ? buff.trim().toLowerCase() : "";
        const b = BUFFS.find(x => k !== null ? x.id === k : n && (x.file === n || x.name.toLowerCase() === n));
        return b ? "/_sdk/icons/buffs/" + b.file + ".svg" : "";
      },
      ready(fn) {
        if (typeof fn !== "function") return;
        if (info) call(fn, clone(info)); else readyQ.push(fn);
      },
      // on(type, fn): "fight" (the live feed), "players" (the players around you; needs `enemies`),
      // "squad" (your squad or party; needs `squad`), "combat" (new combat events, a batch at a
      // time; needs `combat`), "logs" (the logs axidps saved, newest first; needs `logs`),
      // "position" (your position and camera, your squad's with `squad` too; needs `position`),
      // "build" (your gear, traits and skill bar in GW2 API ids, null without a character; needs
      // `build`), "game" ({map, type, mode, in_world, map_open, typing, combat, mount, ui_size,
      // ui_scale, screen, character, shard}; needs `game`), "wvw" ({map, you: {team, colour, world,
      // supply}, worlds: {red, blue, green}, objectives: [{id, owner, team, progress, flipped_at,
      // tactics}]} or null off WvW; other teams' `tactics` need `enemies` too; needs `wvw`),
      // "hotkey" ({id}: one of the manifest's
      // `hotkeys` was pressed), "channel" ({channel, from, data}: a message from another plugin on
      // one of the manifest's `channels`), "look" (theme and display), "edit" (bool), "settings"
      // (this window's settings), "perf" ({fps, ping, tick_rate}, once a second; 0 = unknown),
      // "frame" ({clear, page}: a see-through window or a page in the hub's Options; the body gets
      // the classes axidps-clear and axidps-page too). A handler added late gets the latest value
      // at once (not for "combat", "hotkey" and "channel").
      on(type, fn) {
        if (!TYPES.includes(type) || typeof fn !== "function") return;
        handlers[type].push(fn);
        // The host sends combat batches only to windows that listen for them.
        if (type === "combat" && handlers.combat.length === 1) post("listen", {event: "combat"});
        if (last[type]) call(fn, clone(last[type].v));
      },
      settings: {
        get() { return clone(settings); },
        // An object, at most 16 KB as JSON. A larger one (or one that isn't JSON) is not saved:
        // an error is logged and the settings stay as they were.
        set(obj) {
          if (!obj || typeof obj !== "object" || Array.isArray(obj)) { log("error", "settings.set needs an object"); return; }
          let size = -1;
          try { const j = JSON.stringify(obj); if (typeof j === "string") size = utf8Len(j); } catch (e) { /* cyclic */ }
          if (size < 0) { log("error", "settings.set: the object can't be saved as JSON; not saved"); return; }
          if (size > MAX_SETTINGS) {
            log("error", `settings.set: ${size} bytes as JSON, at most ${MAX_SETTINGS}; not saved`);
            return;
          }
          settings = clone(obj);
          post("settings", {value: clone(settings)});
        },
      },
      // Restyling the game's own icons. Needs the `textures` permission; without it the page
      // ignores these. set(rules) replaces this plugin's rules (see
      // docs/plugins/api/world-and-files.md#axidpstextures for a rule's fields); clear() removes
      // them. Rules stay while the plugin is enabled.
      textures: {
        targets: TEXTURE_TARGETS.slice(),
        set(rules) {
          if (!Array.isArray(rules)) { log("error", "textures.set needs an array of rules"); return; }
          const ok = rules.filter(r => r && typeof r === "object" && TEXTURE_TARGETS.includes(r.target));
          if (ok.length !== rules.length) log("warn", `textures.set: ${rules.length - ok.length} rules without a known target dropped`);
          if (ok.length > MAX_TEXTURE_RULES) log("warn", `textures.set: only the first ${MAX_TEXTURE_RULES} rules are used`);
          let copy;
          try { copy = JSON.parse(JSON.stringify(ok.slice(0, MAX_TEXTURE_RULES))); } catch (e) {
            log("error", "textures.set: the rules can't be sent as JSON"); return;
          }
          post("textures", {rules: copy});
        },
        clear() { post("textures", {rules: []}); },
      },
      // Markers over the game world. Needs the `world` permission; without it the page ignores
      // these. set(markers) replaces this plugin's markers (at most 64; see
      // docs/plugins/api/world-and-files.md#axidpsworld for a marker's fields); clear() removes
      // them. Markers stay while the plugin is enabled.
      world: {
        shapes: ["circle", "ring", "square", "diamond"],
        set(markers) {
          if (!Array.isArray(markers)) { log("error", "world.set needs an array of markers"); return; }
          if (markers.length > 64) log("warn", "world.set: only the first 64 markers are used");
          let copy;
          try { copy = JSON.parse(JSON.stringify(markers.slice(0, 64))); } catch (e) {
            log("error", "world.set: the markers can't be sent as JSON"); return;
          }
          post("world", {markers: copy});
        },
        clear() { post("world", {markers: []}); },
        // A layer of icons and trails in the world (the `world` permission): `layer(name)` is the
        // same object every time for a name (1-32 of a-z 0-9 _ -, at most 4 per plugin).
        // set({map, icons, trails}) replaces what it shows and resolves to {icons, trails, points,
        // dropped, missing}; hide(ids), show(ids) and clear() don't wait. See
        // docs/plugins/api/world-and-files.md#world-layers.
        layer(name) {
          if (typeof name !== "string" || !LAYER_NAME.test(name)) throw new Error("layer name: 1-32 of a-z 0-9 _ -");
          if (!layers.has(name)) layers.set(name, makeLayer(name));
          return layers.get(name);
        },
      },
      // The player outline. Works only in plugins built into axidps (it needs the `outline`
      // permission and a bundled plugin; the page ignores it otherwise). set(obj) sends the
      // outline settings, clear() turns the outline off.
      outline: {
        set(obj) {
          if (!obj || typeof obj !== "object" || Array.isArray(obj)) { log("error", "outline.set needs an object"); return; }
          let copy;
          try { copy = JSON.parse(JSON.stringify(obj)); } catch (e) {
            log("error", "outline.set: the object can't be sent as JSON"); return;
          }
          post("outline", {settings: copy});
        },
        clear() { post("outline", {settings: null}); },
      },
      // Swapping the game's mouse cursors, a whole set at a time. Works only in plugins built into
      // axidps (the `cursors` permission and a bundled plugin). pick({set, colour, size}) applies a
      // set (colour null if it has no colours); migrate(choices) turns old per-cursor choices into a
      // set; add() asks for a folder, rename(set, name) renames a folder set ("folder:<name>"),
      // preview(name) shows that cursor in the game for a moment (call again to keep it, null to stop),
      // more() opens the Marketplace's Cursors section, pack(id, "update" | "remove") updates or
      // removes an installed cursor pack (a set whose `actions` list it; Remove asks first). The state
      // comes back as the "cursors" event.
      cursors: {
        pick(p) {
          p = p || {};
          post("cursors", {pick: {set: String(p.set ?? ""), colour: p.colour == null ? null : String(p.colour), size: Number(p.size)}});
        },
        migrate(choices) {
          if (!choices || typeof choices !== "object" || Array.isArray(choices)) { log("error", "cursors.migrate needs an object"); return; }
          let copy;
          try { copy = JSON.parse(JSON.stringify(choices)); } catch (e) {
            log("error", "cursors.migrate: the choices can't be sent as JSON"); return;
          }
          post("cursors", {migrate: copy});
        },
        add() { post("cursors", {action: "add"}); },
        preview(name) { post("cursors", {preview: name == null ? null : String(name).slice(0, 40)}); },
        rename(set, name) { post("cursors", {rename: {set: String(set ?? ""), name: String(name ?? "")}}); },
        more() { post("cursors", {action: "more"}); },
        pack(id, act) { post("cursors", {pack: {id: String(id ?? ""), act: String(act ?? "")}}); },
        import() { post("cursors", {action: "import"}); },
        openFolder() { post("cursors", {action: "open"}); },
        refresh() { post("cursors", {action: "refresh"}); },
      },
      window: {
        setTitle(text) { post("title", {text: String(text ?? "").slice(0, 80)}); },
        setStatus(text, opts) {
          post("status", {text: String(text ?? "").slice(0, 80), live: !!(opts && opts.live)});
        },
        resize(w, h) { post("resize", {w: Math.ceil(Number(w) || 0), h: Math.ceil(Number(h) || 0)}); },
        // Open another of this plugin's windows beside this one, or close it when this window
        // opened it with the same data (as clicking a player opens Details). It hears
        // on("opened", {from, data}); {from: null, data: null} when closed this way.
        toggle(id, data) {
          if (typeof id !== "string" || !id) { log("error", "window.toggle needs a window id"); return; }
          let copy = null, size = -1;
          try { const j = JSON.stringify(data === undefined ? null : data); copy = JSON.parse(j); size = utf8Len(j); } catch (e) { /* cyclic */ }
          if (size < 0 || size > MAX_SETTINGS) { log("error", "window.toggle: data must be JSON, at most 16 KB; not sent"); return; }
          post("toggle", {window: id.slice(0, 80), data: copy});
        },
        // Close this window (the player opens it again from the hub, or the window that opened
        // it with toggle does). One opened beside hears on("opened", {from: null, data: null}).
        close() { post("close", {}); },
        // A pop-up window ("popup": true) shows or hides itself: centred over the game, clicks
        // passing through. Other windows ignore these (the log says so).
        show() { post("show", {}); },
        // A pop-up puts its top-left corner at (x, y) in game pixels (game.screen's), kept on
        // screen; place(null) puts it back in the middle. Other windows ignore it.
        place(x, y) {
          const ok = x !== null && Number.isFinite(Number(x)) && Number.isFinite(Number(y));
          post("place", ok ? {x: Math.round(Number(x)), y: Math.round(Number(y))} : {x: null, y: null});
        },
        hide() { post("hide", {}); },
        autoSize(on) { auto = on !== false; if (auto) { lastSize = ""; measure(); } },
        tip(el, text) { if (el && el.dataset) el.dataset.tip = String(text ?? ""); },
      },
    });
    post("hello");
    return sdk;
  }

  const root = typeof globalThis !== "undefined" ? globalThis : this;
  root.axidpsKit = kit;
  root.axidpsText = text;
  if (typeof window !== "undefined" && window.parent && window.parent !== window) window.axidps = makeSdk(window);
  if (typeof module !== "undefined" && module.exports) module.exports = {kit, makeSdk, tipPos, text};
})();
