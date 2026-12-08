// The theme file check, in JS: a line-by-line port of check_theme in
// crates/axidps-plugins/src/theme.rs (the registry's lib.py ports it too), so the theme editor
// checks a theme exactly as the host and the store do. Both run tests/theme-fixtures.json.
// Plain browser JS, no DOM; a global in the page, module.exports in Node.
const axidpsThemeCheck = (() => {
  const T = typeof require === "function" ? require("./themes.js") : axidpsThemes;
  const {TOKENS, CLASSES, DEFAULT_CLASS, FLAT_STRENGTH, GLASS_STRENGTH} = T;

  const FORMAT = 2;
  const BUNDLED_FONTS = ["IBM Plex Sans", "Fira Code", "Lato", "Cinzel", "system"];
  const MAX_THEME_BYTES = 8 * 1024;
  const TEXT_CONTRAST = 4.5, FAINT_CONTRAST = 3.0;
  // Class-coloured names on their own class bar (the same hue behind) only have to stand apart.
  const BAR_NAME_CONTRAST = 3.0;
  // The last eight (barColour on) need "format": 2.
  const KEYS = ["format", "id", "label", "colours", "font", "titleFont", "size", "corners", "controlCorners",
    "border", "rowHeight", "titleHeight", "titleBar", "rows", "caps", "bars", "blood", "effects", "titleSpacing",
    "titleScale", "meName", "nameEdge", "look", "barColour", "barOne", "finish", "barStrength", "meBar",
    "meBarColour", "classColours", "names"];
  const NUMBERS = [["size", 10, 15], ["corners", 0, 16], ["controlCorners", 0, 10], ["border", 0, 2],
    ["rowHeight", 16, 26], ["titleHeight", 22, 40], ["titleSpacing", 0, 0.4], ["titleScale", 0.8, 1.4],
    ["barStrength", 0.2, 1]];
  const BLOOD = ["from", "to", "end", "meFrom", "meTo", "meEnd"];
  const EFFECTS = ["windowLight", "edgeGlow", "titleSeam", "icons"];

  const has = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  const get = (o, k) => (has(o, k) ? o[k] : undefined);
  const isObj = v => v !== null && typeof v === "object" && !Array.isArray(v);
  const isNum = v => typeof v === "number" && Number.isFinite(v);
  const round = x => Math.floor(x + 0.5);

  const rgb = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16) || 0);
  const hex = c => "#" + c.map(x => x.toString(16).padStart(2, "0")).join("");
  const lum = h => {
    const lin = c => { c /= 255; return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); };
    const [r, g, b] = rgb(h);
    return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
  };
  function contrast(a, b) {
    const x = lum(a), y = lum(b);
    return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
  }
  // A bar over bg: colour mixed in at strength (0-1), alpha rounded to a whole 0-255 step first.
  function barMix(bg, colour, strength) {
    const a = Math.floor(strength * 255 + 0.5) / 255;
    const b = rgb(bg), c = rgb(colour);
    return hex([0, 1, 2].map(i => Math.min(255, Math.max(0, Math.floor(b[i] + (c[i] - b[i]) * a + 0.5)))));
  }
  // The blood stops for a theme that leaves blood out (themes.js bloodStops: the same maths).
  const bloodFrom = (accent, accentLine) => T.bloodStops({accent, "accent-line": accentLine});

  // Your own bar with meBar "bright": each channel lifted 35% of the way to white (theme.rs bright).
  const bright = h => hex(rgb(h).map(c => Math.min(255, round(c + (255 - c) * 0.35))));

  function floorC(out, fgName, bgName, fg, bg, need) {
    floorRatio(out, fgName, bgName, contrast(fg, bg), need);
  }
  function floorRatio(out, fgName, bgName, r, need) {
    if (r < need) out.push(`contrast: ${fgName} on ${bgName} is ${(Math.floor(r * 10) / 10).toFixed(1)}:1, needs ${need}:1`);
  }

  const hexColour = s => (typeof s === "string" && /^#[0-9a-fA-F]{6}$/.test(s) ? s.toLowerCase() : null);
  function rgbaColour(s) {
    const m = /^rgba\((.*)\)$/s.exec(s);
    if (!m) return null;
    const parts = m[1].split(",").map(x => x.trim());
    if (parts.length !== 4) return null;
    const [r, g, b, a] = parts;
    for (const c of [r, g, b]) if (!/^[0-9]{1,3}$/.test(c) || Number(c) > 255) return null;
    if (!/^(?:[0-9]+\.?[0-9]*|\.[0-9]+)$/.test(a) || a.endsWith(".")) return null;
    const av = Number(a);
    return av >= 0 && av <= 1 ? `rgba(${r},${g},${b},${a})` : null;
  }
  function hexField(k, v, out) {
    if (typeof v === "string") {
      const h = hexColour(v);
      if (h === null) out.push(`${k}: "${v}" must be #rrggbb`);
      return h;
    }
    out.push(`${k}: must be #rrggbb`);
    return null;
  }
  function unknown(o, ctx, known, warn) {
    for (const k of Object.keys(o).sort()) if (!known.includes(k)) warn.push(`${ctx}${k}: not a theme key (ignored)`);
  }
  function choice(k, v, choices, out) {
    const list = choices.length ? choices.slice(0, -1).join(", ") + " or " + choices[choices.length - 1] : "";
    if (typeof v === "string") {
      if (choices.includes(v)) return v;
      out.push(`${k}: "${v}" must be ${list}`);
      return null;
    }
    out.push(`${k}: must be ${list}`);
    return null;
  }
  function requiredStr(o, k, out) {
    const v = get(o, k);
    if (v === undefined) { out.push(`${k}: missing`); return null; }
    if (typeof v === "string") return v;
    out.push(`${k}: must be a string`);
    return null;
  }
  function fontField(k, f, ok, t, out) {
    if (ok) t[k] = f;
    else out.push(`${k}: "${f}" is not a bundled font or one of this pack's fonts`);
  }
  // A number in lo..hi, clamped (with a warning) when outside. Returns undefined on a problem.
  function clamp(k, v, lo, hi, out, warn) {
    if (!isNum(v)) { out.push(`${k}: must be a number`); return undefined; }
    const c = Math.min(hi, Math.max(lo, v));
    if (c === v) return v;
    warn.push(`${k}: ${v} clamped to ${c}`);
    return c;
  }

  function parseColours(v, out, warn) {
    if (v === undefined) { out.push("colours: missing"); return null; }
    if (!isObj(v)) { out.push("colours: must be an object"); return null; }
    const before = out.length;
    const c = {};
    for (const k of TOKENS) {
      const s = get(v, k);
      if (s === undefined) out.push(`colours: missing "${k}"`);
      else if (typeof s === "string") {
        const h = hexColour(s);
        if (h !== null) c[k] = h;
        else if (k === "accent-soft") {
          const r = rgbaColour(s);
          if (r !== null) c[k] = r;
          else out.push(`colours.${k}: "${s}" must be #rrggbb or rgba(r,g,b,a)`);
        } else out.push(`colours.${k}: "${s}" must be #rrggbb`);
      } else out.push(`colours.${k}: must be a string`);
    }
    unknown(v, "colours.", TOKENS, warn);
    return out.length === before ? c : null;
  }
  function parseBlood(v, out, warn) {
    if (!isObj(v)) { out.push("blood: must be an object"); return null; }
    const before = out.length;
    const b = {};
    for (const k of BLOOD) {
      const x = get(v, k);
      if (x === undefined) out.push(`blood: missing "${k}"`);
      else { const h = hexField(`blood.${k}`, x, out); if (h !== null) b[k] = h; }
    }
    unknown(v, "blood.", BLOOD, warn);
    return out.length === before ? b : null;
  }
  function parseEffects(v, fmt, out, warn) {
    if (!isObj(v)) { out.push("effects: must be an object"); return null; }
    const e = {};
    const wl = get(v, "windowLight");
    if (wl !== undefined) { const h = hexField("effects.windowLight", wl, out); if (h !== null) e.windowLight = h; }
    for (const [k, max] of [["edgeGlow", 3], ["titleSeam", 2]]) {
      const x = get(v, k);
      if (x === undefined) continue;
      const list = Array.isArray(x) && x.length >= 1 && x.length <= max ? x.map(hexColour) : null;
      if (list && list.every(c => c !== null)) e[k] = list;
      else out.push(`effects.${k}: must be 1-${max} #rrggbb colours`);
    }
    const ic = get(v, "icons");
    if (ic !== undefined) {
      if (fmt === 1 && ic === "hidden") out.push('effects.icons: "hidden" needs "format": 2');
      else {
        const s = choice("effects.icons", ic, fmt === 2 ? ["colour", "bleach", "hidden"] : ["colour", "bleach"], out);
        if (s !== null) e.icons = s;
      }
    }
    unknown(v, "effects.", EFFECTS, warn);
    return e;
  }
  function parseLook(v, out, warn) {
    if (!isObj(v)) { out.push("look: must be an object"); return null; }
    const l = {};
    const op = get(v, "opacity");
    if (op !== undefined) { const n = clamp("look.opacity", op, 0.2, 1, out, warn); if (n !== undefined) l.opacity = n; }
    const bl = get(v, "blur");
    if (bl !== undefined) {
      if (isNum(bl) && Number.isInteger(bl)) { const n = clamp("look.blur", bl, 0, 3, out, warn); if (n !== undefined) l.blur = n; }
      else out.push("look.blur: must be 0, 1, 2 or 3");
    }
    unknown(v, "look.", ["opacity", "blur"], warn);
    return l;
  }

  // Check a theme file's text. `packFonts`: family names of the pack's own fonts.
  function check(text, packFonts) {
    packFonts = packFonts || [];
    const size = new TextEncoder().encode(text).length;
    if (size > MAX_THEME_BYTES) return {ok: false, problems: [`theme: ${size} bytes, at most ${MAX_THEME_BYTES}`]};
    let o;
    try { o = JSON.parse(text); } catch (e) { return {ok: false, problems: [`theme: not valid JSON (${e.message})`]}; }
    if (!isObj(o)) return {ok: false, problems: ["theme: must be a JSON object"]};
    const out = [], warn = [], t = {};

    const f = get(o, "format");
    // Rust as_u64: a whole number from 0 up (a JS number can't tell 1 from 1.0).
    const u64 = n => (isNum(n) && Number.isInteger(n) && n >= 0 ? n : null);
    if (f === undefined) out.push("format: missing");
    else {
      const n = u64(f);
      if (n !== null && n > FORMAT) return {ok: false, problems: ["format: needs a newer AxiDPS"]};
      if (n === 1 || n === 2) t.format = n;
      else out.push("format: must be 1 or 2");
    }
    const fn = u64(f);
    const fmt = fn === 1 || fn === 2 ? fn : null;
    const v2 = fmt === 2;
    if (fmt === 1) {
      for (const k of KEYS.slice(23)) if (has(o, k)) out.push(`format: "${k}" needs "format": 2`);
    }
    if (v2 && has(o, "bars")) out.push("bars: not in format 2 (use barColour and finish)");

    const id = requiredStr(o, "id", out);
    if (id !== null) {
      if (/^[a-z0-9-]{1,32}$/.test(id)) t.id = id;
      else out.push(`id: "${id}" must be 1-32 characters of a-z 0-9 -`);
    }
    const label = get(o, "label");
    if (label === undefined) out.push("label: missing");
    else if (typeof label === "string" && [...label].length >= 1 && [...label].length <= 32 && !/[<>]/.test(label)) t.label = label;
    else out.push("label: must be 1-32 characters with no < or >");

    const colours = parseColours(get(o, "colours"), out, warn);

    const fontOk = x => BUNDLED_FONTS.includes(x) || packFonts.includes(x);
    const font = requiredStr(o, "font", out);
    if (font !== null) fontField("font", font, fontOk(font), t, out);
    const tf = get(o, "titleFont");
    if (tf !== undefined) {
      if (typeof tf === "string") fontField("titleFont", tf, fontOk(tf), t, out);
      else out.push("titleFont: must be a string");
    }

    for (const [k, lo, hi] of NUMBERS) {
      if (k === "barStrength" && !v2) continue;
      const v = get(o, k);
      if (v !== undefined) { const n = clamp(k, v, lo, hi, out, warn); if (n !== undefined) t[k] = n; }
    }

    const choices = [["titleBar", ["fill", "flat", "line"]], ["rows", ["fill", "line", "row"]]];
    if (v2) {
      choices.push(["barColour", ["class", "one", "gradient"]], ["finish", ["flat", "glass"]],
        ["meBar", ["same", "bright", "own"]], ["names", ["text", "class"]]);
    } else choices.push(["bars", ["plain", "glass", "blood"]]);
    for (const [k, list] of choices) {
      const v = get(o, k);
      if (v !== undefined) { const s = choice(k, v, list, out); if (s !== null) t[k] = s; }
    }
    for (const k of ["caps", "nameEdge"]) {
      const v = get(o, k);
      if (v === undefined) continue;
      if (typeof v === "boolean") t[k] = v;
      else out.push(`${k}: must be true or false`);
    }
    const me = get(o, "meName");
    if (me !== undefined) {
      if (typeof me === "string" && TOKENS.includes(me)) t.meName = me;
      else if (typeof me === "string") out.push(`meName: "${me}" is not a colour name`);
      else out.push("meName: must be a colour name");
    }

    // Format 2 only: the bar colour pairs.
    const str = k => (typeof get(o, k) === "string" ? o[k] : null);
    const barColour = v2 ? str("barColour") : null;
    const meBar = v2 ? str("meBar") : null;
    let barOne = null, meBarColour = null;
    if (v2) {
      for (const [k, owner, mode, want] of [["barOne", "barColour", barColour, "one"], ["meBarColour", "meBar", meBar, "own"]]) {
        const v = get(o, k);
        if (v !== undefined && mode !== want) out.push(`${k}: only with ${owner} "${want}"`);
        else if (v !== undefined) {
          const h = hexField(k, v, out);
          if (h !== null) { t[k] = h; if (k === "barOne") barOne = h; else meBarColour = h; }
        } else if (mode === want) out.push(`${k}: missing (${owner} "${want}" needs it)`);
      }
    }

    const bloodBars = v2 ? barColour === "gradient" : str("bars") === "blood";
    let blood = null;
    const bv = get(o, "blood");
    if (bv !== undefined) {
      if (!bloodBars) out.push(v2 ? 'blood: only with barColour "gradient"' : 'blood: only with bars "blood"');
      else blood = parseBlood(bv, out, warn);
    }
    if (blood) t.blood = blood;

    const classColours = {};
    const cc = get(o, "classColours");
    if (v2 && cc !== undefined) {
      if (!isObj(cc)) out.push("classColours: must be an object");
      else {
        for (const k of CLASSES) {
          const v = get(cc, k);
          if (v !== undefined) { const h = hexField(`classColours.${k}`, v, out); if (h !== null) classColours[k] = h; }
        }
        unknown(cc, "classColours.", CLASSES, warn);
        t.classColours = {...classColours};
      }
    }

    const ef = get(o, "effects");
    if (ef !== undefined) { const e = parseEffects(ef, fmt, out, warn); if (e) t.effects = e; }
    const lk = get(o, "look");
    if (lk !== undefined) { const l = parseLook(lk, out, warn); if (l) t.look = l; }

    for (const k of Object.keys(o).sort()) if (!KEYS.includes(k)) warn.push(`${k}: not a theme key (ignored)`);

    // Contrast, once every colour it needs is known to be good.
    if (colours) {
      const col = k => colours[k];
      for (const fg of ["text", "dim", "title"]) {
        for (const bg of ["bg", "bar", "raise"]) floorC(out, fg, bg, col(fg), col(bg), TEXT_CONTRAST);
      }
      floorC(out, "faint", "bg", col("faint"), col("bg"), FAINT_CONTRAST);
      const bloodOk = bv === undefined || blood !== null;
      let gradient = null;
      if (bloodBars && bloodOk) {
        const b = blood || bloodFrom(col("accent"), col("accent-line"));
        gradient = b;
        for (const k of ["from", "to"]) floorC(out, "text", `blood.${k}`, col("text"), b[k], TEXT_CONTRAST);
        for (const k of ["meFrom", "meTo"]) floorC(out, "white", `blood.${k}`, "#ffffff", b[k], TEXT_CONTRAST);
      }
      const classBars = v2 && (barColour === null || barColour === "class");
      const cls = i => (has(classColours, CLASSES[i]) ? classColours[CLASSES[i]] : DEFAULT_CLASS[i]);
      // Class and one bars mix in at the theme's strength (or its finish's); gradient at full.
      const s = isNum(t.barStrength) ? t.barStrength
        : !(barColour === null || barColour === "class" || barColour === "one") ? 1
        : get(o, "finish") === "glass" ? GLASS_STRENGTH : FLAT_STRENGTH;
      const mix = c => barMix(col("bg"), c, s);
      if (barColour === "one" && barOne !== null) floorC(out, "text", "barOne", col("text"), mix(barOne), TEXT_CONTRAST);
      if (classBars) {
        CLASSES.forEach((name, i) => floorC(out, "text", `${name} bar`, col("text"), mix(cls(i)), TEXT_CONTRAST));
      }
      if (meBar === "bright") {
        if (barColour === "one" && barOne !== null) {
          floorC(out, "text", "your bright bar", col("text"), mix(bright(barOne)), TEXT_CONTRAST);
        } else if (classBars) {
          CLASSES.forEach((name, i) =>
            floorC(out, "text", `your bright ${name} bar`, col("text"), mix(bright(cls(i))), TEXT_CONTRAST));
        }
      }
      if (v2 && get(o, "names") === "class") {
        CLASSES.forEach((name, i) => {
          for (const bg of ["bg", "raise"]) floorC(out, name, bg, cls(i), col(bg), TEXT_CONTRAST);
        });
        CLASSES.forEach((name, i) => {
          const fg = cls(i);
          if (barColour === "one") {
            if (barOne !== null) floorC(out, name, "barOne", fg, mix(barOne), TEXT_CONTRAST);
          } else if (classBars) floorC(out, name, "its bar", fg, mix(fg), BAR_NAME_CONTRAST);
          else if (gradient) {
            const low = Math.min(contrast(fg, mix(gradient.from)), contrast(fg, mix(gradient.to)));
            floorRatio(out, name, "blood", low, TEXT_CONTRAST);
          }
        });
      }
      if (meBarColour !== null) floorC(out, "white", "meBarColour", "#ffffff", meBarColour, TEXT_CONTRAST);
      t.colours = {...colours};
    }

    return out.length ? {ok: false, problems: out} : {ok: true, theme: t, warnings: warn};
  }

  return {check, contrast, barMix, bloodFrom, CLASSES, DEFAULT_CLASS, FLAT_STRENGTH, GLASS_STRENGTH};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsThemeCheck;
