//! Theme files: the JSON a content pack ships under `themes`, one theme per file. A theme is
//! pure data (colours, fonts, sizes and a few named effects), so it can't run code or load
//! anything. Format 1 is the original; format 2 adds the bar colour and finish, your own bar,
//! class colours, class-coloured names and hidden effect icons, all optional. [`check_theme`] is shared by the plugin scan, `axidps plugin check` and the store
//! index; the registry ports the same rules and runs the same `tests/theme-fixtures.json`.

use serde_json::{Map, Value};

/// The colour tokens a theme sets, in `ui.js` TOKENS order.
pub const TOKENS: [&str; 19] = [
    "bg",
    "bar",
    "raise",
    "raise-hi",
    "btn",
    "btn-hi",
    "line",
    "line-hi",
    "text",
    "title",
    "dim",
    "faint",
    "accent",
    "accent-hi",
    "accent-line",
    "accent-soft",
    "good",
    "bad",
    "tip",
];
/// Fonts AxiDPS ships, usable by any theme. `system` is the platform's UI font.
pub const BUNDLED_FONTS: [&str; 5] = ["IBM Plex Sans", "Fira Code", "Lato", "Cinzel", "system"];

/// The newest theme file format this build reads.
pub const FORMAT: u64 = 2;
/// The professions, in id order 1-9, as `classColours` names them.
pub const CLASSES: [&str; 9] = [
    "guardian",
    "warrior",
    "engineer",
    "ranger",
    "thief",
    "elementalist",
    "mesmer",
    "necromancer",
    "revenant",
];
/// The profession colours a theme gets when it sets none, in [`CLASSES`] order.
pub const DEFAULT_CLASS: [&str; 9] = [
    "#72c1d9", "#ffd166", "#d09c59", "#8cdc82", "#c08f95", "#f68a87", "#b679d5", "#52a76f",
    "#d16e5a",
];
/// How strongly a flat bar is mixed into the background (the old `38` hex alpha).
pub const FLAT_STRENGTH: f64 = 56.0 / 255.0;
/// The same for a glass bar (the old `55` hex alpha).
pub const GLASS_STRENGTH: f64 = 85.0 / 255.0;
/// At most this many themes in one pack.
pub const MAX_THEMES: usize = 8;
/// At most this many fonts in one pack.
pub const MAX_FONTS: usize = 4;
/// The largest font file.
pub const MAX_FONT_BYTES: usize = 512 * 1024;
/// All of a pack's fonts together.
pub const MAX_FONTS_BYTES: usize = 1024 * 1024;
/// The largest theme file.
pub const MAX_THEME_BYTES: usize = 8 * 1024;

/// Text on a surface needs this contrast ratio (WCAG AA for normal text).
const TEXT_CONTRAST: f64 = 4.5;
/// Class-coloured names on their own class bar need this much (large-text level: the bar
/// behind is the same hue, so a name only has to stand apart, not read as body text).
const BAR_NAME_CONTRAST: f64 = 3.0;
/// `faint` (hints, empty states) on `bg` needs this much.
const FAINT_CONTRAST: f64 = 3.0;

/// The top-level keys a theme file may have. Others are warned about and dropped. The last eight
/// (`barColour` on) need `"format": 2`.
const KEYS: [&str; 31] = [
    "format",
    "id",
    "label",
    "colours",
    "font",
    "titleFont",
    "size",
    "corners",
    "controlCorners",
    "border",
    "rowHeight",
    "titleHeight",
    "titleBar",
    "rows",
    "caps",
    "bars",
    "blood",
    "effects",
    "titleSpacing",
    "titleScale",
    "meName",
    "nameEdge",
    "look",
    "barColour",
    "barOne",
    "finish",
    "barStrength",
    "meBar",
    "meBarColour",
    "classColours",
    "names",
];
/// Numeric keys and their ranges. Values outside are clamped, with a warning.
const NUMBERS: [(&str, f64, f64); 9] = [
    ("size", 10.0, 15.0),
    ("corners", 0.0, 16.0),
    ("controlCorners", 0.0, 10.0),
    ("border", 0.0, 2.0),
    ("rowHeight", 16.0, 26.0),
    ("titleHeight", 22.0, 40.0),
    ("titleSpacing", 0.0, 0.4),
    ("titleScale", 0.8, 1.4),
    ("barStrength", 0.2, 1.0),
];
/// The stops of blood row bars: your own row (`me*`) burns brighter.
const BLOOD: [&str; 6] = ["from", "to", "end", "meFrom", "meTo", "meEnd"];
const EFFECTS: [&str; 4] = ["windowLight", "edgeGlow", "titleSeam", "icons"];

/// A theme that passed: `theme` is normalized (numbers clamped, colours lower-case, unknown keys
/// dropped, optional keys that were left out still left out). `warnings` are for `plugin check`.
#[derive(Debug, Clone)]
pub struct Checked {
    pub theme: Value,
    pub warnings: Vec<String>,
}

/// Check a theme file. `pack_fonts` are the family names of the pack's own fonts
/// ([`font_family`] of each font file). Every problem found comes back, each naming its field.
pub fn check_theme(bytes: &[u8], pack_fonts: &[String]) -> Result<Checked, Vec<String>> {
    if bytes.len() > MAX_THEME_BYTES {
        return Err(vec![format!(
            "theme: {} bytes, at most {MAX_THEME_BYTES}",
            bytes.len()
        )]);
    }
    let v: Value =
        serde_json::from_slice(bytes).map_err(|e| vec![format!("theme: not valid JSON ({e})")])?;
    let Some(o) = v.as_object() else {
        return Err(vec!["theme: must be a JSON object".into()]);
    };
    let mut out = Vec::new();
    let mut warn = Vec::new();
    let mut t = Map::new();

    match o.get("format") {
        None => out.push("format: missing".into()),
        Some(f) => match f.as_u64() {
            Some(n) if n > FORMAT => return Err(vec!["format: needs a newer AxiDPS".into()]),
            Some(n @ (1 | 2)) => {
                t.insert("format".into(), n.into());
            }
            _ => out.push("format: must be 1 or 2".into()),
        },
    }
    let fmt = o.get("format").and_then(Value::as_u64).filter(|n| matches!(n, 1 | 2));
    let v2 = fmt == Some(2);
    if fmt == Some(1) {
        for k in &KEYS[23..] {
            if o.contains_key(*k) {
                out.push(format!("format: \"{k}\" needs \"format\": 2"));
            }
        }
    }
    if v2 && o.contains_key("bars") {
        out.push("bars: not in format 2 (use barColour and finish)".into());
    }

    if let Some(id) = required_str(o, "id", &mut out) {
        if valid_theme_id(id) {
            t.insert("id".into(), id.into());
        } else {
            out.push(format!("id: \"{id}\" must be 1-32 characters of a-z 0-9 -"));
        }
    }
    match o.get("label") {
        None => out.push("label: missing".into()),
        Some(Value::String(s)) if valid_label(s) => {
            t.insert("label".into(), s.as_str().into());
        }
        Some(_) => out.push("label: must be 1-32 characters with no < or >".into()),
    }

    let colours = parse_colours(o.get("colours"), &mut out, &mut warn);

    let font_ok = |f: &str| BUNDLED_FONTS.contains(&f) || pack_fonts.iter().any(|p| p == f);
    if let Some(f) = required_str(o, "font", &mut out) {
        font_field("font", f, font_ok(f), &mut t, &mut out);
    }
    match o.get("titleFont") {
        None => {}
        Some(Value::String(f)) => font_field("titleFont", f, font_ok(f), &mut t, &mut out),
        Some(_) => out.push("titleFont: must be a string".into()),
    }

    for (k, lo, hi) in NUMBERS {
        if k == "barStrength" && !v2 {
            continue;
        }
        if let Some(v) = o.get(k)
            && let Some(n) = clamp(k, v, lo, hi, &mut out, &mut warn) {
                t.insert(k.into(), n);
            }
    }

    let mut choices_list = vec![
        ("titleBar", &["fill", "flat", "line"][..]),
        ("rows", &["fill", "line", "row"][..]),
    ];
    if v2 {
        choices_list.extend([
            ("barColour", &["class", "one", "gradient"][..]),
            ("finish", &["flat", "glass"][..]),
            ("meBar", &["same", "bright", "own"][..]),
            ("names", &["text", "class"][..]),
        ]);
    } else {
        choices_list.push(("bars", &["plain", "glass", "blood"][..]));
    }
    for (k, choices) in choices_list {
        if let Some(v) = o.get(k)
            && let Some(s) = choice(k, v, choices, &mut out) {
                t.insert(k.into(), s.into());
            }
    }
    for k in ["caps", "nameEdge"] {
        match o.get(k) {
            None => {}
            Some(Value::Bool(b)) => {
                t.insert(k.into(), (*b).into());
            }
            Some(_) => out.push(format!("{k}: must be true or false")),
        }
    }
    match o.get("meName") {
        None => {}
        Some(Value::String(s)) if TOKENS.contains(&s.as_str()) => {
            t.insert("meName".into(), s.as_str().into());
        }
        Some(Value::String(s)) => out.push(format!("meName: \"{s}\" is not a colour name")),
        Some(_) => out.push("meName: must be a colour name".into()),
    }

    // Format 2 only: the bar colour pairs.
    let bar_colour = if v2 { o.get("barColour").and_then(Value::as_str) } else { None };
    let me_bar = if v2 { o.get("meBar").and_then(Value::as_str) } else { None };
    let mut bar_one = None;
    let mut me_bar_colour = None;
    if v2 {
        for (k, owner, mode, slot) in [
            ("barOne", "barColour", bar_colour, &mut bar_one),
            ("meBarColour", "meBar", me_bar, &mut me_bar_colour),
        ] {
            let want = if k == "barOne" { "one" } else { "own" };
            match o.get(k) {
                Some(_) if mode != Some(want) => {
                    out.push(format!("{k}: only with {owner} \"{want}\""));
                }
                Some(v) => {
                    if let Some(h) = hex_field(k, v, &mut out) {
                        t.insert(k.into(), h.clone().into());
                        *slot = Some(h);
                    }
                }
                None if mode == Some(want) => {
                    out.push(format!("{k}: missing ({owner} \"{want}\" needs it)"));
                }
                None => {}
            }
        }
    }

    let blood_bars = if v2 {
        bar_colour == Some("gradient")
    } else {
        o.get("bars").and_then(Value::as_str) == Some("blood")
    };
    let blood = match o.get("blood") {
        None => None,
        Some(_) if !blood_bars => {
            out.push(if v2 {
                "blood: only with barColour \"gradient\"".into()
            } else {
                "blood: only with bars \"blood\"".into()
            });
            None
        }
        Some(b) => parse_blood(b, &mut out, &mut warn),
    };
    if let Some(b) = &blood {
        t.insert("blood".into(), Value::Object(b.clone()));
    }

    let mut class_colours = Map::new();
    if v2
        && let Some(cc) = o.get("classColours")
    {
        match cc.as_object() {
            None => out.push("classColours: must be an object".into()),
            Some(m) => {
                for k in CLASSES {
                    if let Some(v) = m.get(k)
                        && let Some(h) = hex_field(&format!("classColours.{k}"), v, &mut out)
                    {
                        class_colours.insert(k.into(), h.into());
                    }
                }
                unknown(m, "classColours.", &CLASSES, &mut warn);
                t.insert("classColours".into(), Value::Object(class_colours.clone()));
            }
        }
    }

    if let Some(e) = o.get("effects")
        && let Some(e) = parse_effects(e, fmt, &mut out, &mut warn) {
            t.insert("effects".into(), Value::Object(e));
        }
    if let Some(l) = o.get("look")
        && let Some(l) = parse_look(l, &mut out, &mut warn) {
            t.insert("look".into(), Value::Object(l));
        }

    for k in o.keys() {
        if !KEYS.contains(&k.as_str()) {
            warn.push(format!("{k}: not a theme key (ignored)"));
        }
    }

    // Contrast, once every colour it needs is known to be good.
    if let Some(c) = &colours {
        let col = |k: &str| c[k].as_str().unwrap_or_default().to_owned();
        for fg in ["text", "dim", "title"] {
            for bg in ["bg", "bar", "raise"] {
                floor(&mut out, fg, bg, &col(fg), &col(bg), TEXT_CONTRAST);
            }
        }
        floor(
            &mut out,
            "faint",
            "bg",
            &col("faint"),
            &col("bg"),
            FAINT_CONTRAST,
        );
        let blood_ok = o.get("blood").is_none() || blood.is_some();
        let mut gradient = None;
        if blood_bars && blood_ok {
            let b = match &blood {
                Some(b) => b.clone(),
                None => blood_from(&col("accent"), &col("accent-line")),
            };
            gradient = Some(b.clone());
            let stop = |k: &str| b[k].as_str().unwrap_or_default().to_owned();
            for k in ["from", "to"] {
                floor(
                    &mut out,
                    "text",
                    &format!("blood.{k}"),
                    &col("text"),
                    &stop(k),
                    TEXT_CONTRAST,
                );
            }
            for k in ["meFrom", "meTo"] {
                floor(
                    &mut out,
                    "white",
                    &format!("blood.{k}"),
                    "#ffffff",
                    &stop(k),
                    TEXT_CONTRAST,
                );
            }
        }
        let class_bars = v2 && matches!(bar_colour, None | Some("class"));
        let cls = |i: usize| -> String {
            class_colours
                .get(CLASSES[i])
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_CLASS[i])
                .to_owned()
        };
        // Class and one bars mix in at the theme's strength (or its finish's); gradient at full.
        let s = t.get("barStrength").and_then(Value::as_f64).unwrap_or_else(|| {
            if !matches!(bar_colour, Some("class" | "one") | None) {
                1.0
            } else if o.get("finish").and_then(Value::as_str) == Some("glass") {
                GLASS_STRENGTH
            } else {
                FLAT_STRENGTH
            }
        });
        let mix = |c: &str| bar_mix(&col("bg"), c, s);
        if bar_colour == Some("one")
            && let Some(one) = &bar_one
        {
            floor(&mut out, "text", "barOne", &col("text"), &mix(one), TEXT_CONTRAST);
        }
        if class_bars {
            for (i, name) in CLASSES.iter().enumerate() {
                let (bar, bg) = (mix(&cls(i)), format!("{name} bar"));
                floor(&mut out, "text", &bg, &col("text"), &bar, TEXT_CONTRAST);
            }
        }
        if me_bar == Some("bright") {
            if bar_colour == Some("one")
                && let Some(one) = &bar_one
            {
                let (bar, bg) = (mix(&bright(one)), "your bright bar");
                floor(&mut out, "text", bg, &col("text"), &bar, TEXT_CONTRAST);
            } else if class_bars {
                for (i, name) in CLASSES.iter().enumerate() {
                    let bar = mix(&bright(&cls(i)));
                    let bg = format!("your bright {name} bar");
                    floor(&mut out, "text", &bg, &col("text"), &bar, TEXT_CONTRAST);
                }
            }
        }
        if v2 && o.get("names").and_then(Value::as_str) == Some("class") {
            for (i, name) in CLASSES.iter().enumerate() {
                for bg in ["bg", "raise"] {
                    floor(&mut out, name, bg, &cls(i), &col(bg), TEXT_CONTRAST);
                }
            }
            for (i, name) in CLASSES.iter().enumerate() {
                let fg = cls(i);
                if bar_colour == Some("one") {
                    if let Some(one) = &bar_one {
                        floor(&mut out, name, "barOne", &fg, &mix(one), TEXT_CONTRAST);
                    }
                } else if class_bars {
                    floor(&mut out, name, "its bar", &fg, &mix(&fg), BAR_NAME_CONTRAST);
                } else if let Some(b) = &gradient {
                    let stop = |k: &str| mix(b[k].as_str().unwrap_or_default());
                    let low = contrast(&fg, &stop("from")).min(contrast(&fg, &stop("to")));
                    floor_ratio(&mut out, name, "blood", low, TEXT_CONTRAST);
                }
            }
        }
        if let Some(own) = &me_bar_colour {
            floor(&mut out, "white", "meBarColour", "#ffffff", own, TEXT_CONTRAST);
        }
        t.insert("colours".into(), Value::Object(c.clone()));
    }

    if out.is_empty() {
        Ok(Checked {
            theme: Value::Object(t),
            warnings: warn,
        })
    } else {
        Err(out)
    }
}

/// The blood row bar stops for a theme that leaves `blood` out, from its `accent` (A) and
/// `accent-line` (L), both `#rrggbb`. Each stop is worked out per red, green and blue channel
/// (0-255), where `round(x)` is `floor(x + 0.5)` (JS `Math.round`) and every result is capped
/// at 255:
///
/// | stop     | channel value          |
/// | -------- | ---------------------- |
/// | `from`   | `round(L * 0.25)`      |
/// | `to`     | `round(L * 0.8)`       |
/// | `end`    | `round(A * 0.85)`      |
/// | `meFrom` | `round(L * 0.4)`       |
/// | `meTo`   | `round(L * 1.1)`       |
/// | `meEnd`  | `round(A + (255 - A) * 0.125)` |
///
/// Results are lower-case `#rrggbb`. Break's colours (accent `#e00000`, accent-line `#6e0000`)
/// give `#1c0000 #580000 #be0000 #2c0000 #790000 #e42020`, close to its hand-picked stops.
pub fn blood_from(accent: &str, accent_line: &str) -> Map<String, Value> {
    let a = rgb(accent);
    let l = rgb(accent_line);
    let round = |x: f64| (x + 0.5).floor().min(255.0) as u8;
    let scale = |c: [u8; 3], k: f64| hex(c.map(|x| round(f64::from(x) * k)));
    let mut m = Map::new();
    m.insert("from".into(), scale(l, 0.25).into());
    m.insert("to".into(), scale(l, 0.8).into());
    m.insert("end".into(), scale(a, 0.85).into());
    m.insert("meFrom".into(), scale(l, 0.4).into());
    m.insert("meTo".into(), scale(l, 1.1).into());
    let lift = a.map(|x| round(f64::from(x) + (255.0 - f64::from(x)) * 0.125));
    m.insert("meEnd".into(), hex(lift).into());
    m
}

/// A bar over `bg`: `colour` mixed in at `strength` (0-1). The alpha is rounded to a whole
/// 0-255 step first, `a = round(strength * 255) / 255`, then each channel is
/// `round(bg + (c - bg) * a)`, with `round(x)` = `floor(x + 0.5)`. Lower-case `#rrggbb`.
pub fn bar_mix(bg: &str, colour: &str, strength: f64) -> String {
    let a = (strength * 255.0 + 0.5).floor() / 255.0;
    let (b, c) = (rgb(bg), rgb(colour));
    let mix = |i: usize| {
        let (b, c) = (f64::from(b[i]), f64::from(c[i]));
        (b + (c - b) * a + 0.5).floor().clamp(0.0, 255.0) as u8
    };
    hex([mix(0), mix(1), mix(2)])
}

/// Your own bar with `meBar` "bright": each channel lifted 35% of the way to white,
/// `round(c + (255 - c) * 0.35)` with `round(x)` = `floor(x + 0.5)`. Lower-case `#rrggbb`.
pub fn bright(colour: &str) -> String {
    hex(rgb(colour).map(|c| {
        (f64::from(c) + (255.0 - f64::from(c)) * 0.35 + 0.5)
            .floor()
            .min(255.0) as u8
    }))
}

/// The WCAG contrast ratio of two `#rrggbb` colours, from 1 to 21.
pub fn contrast(a: &str, b: &str) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The family name of a pack font: its file name without the extension
/// (`fonts/Grenze-Bold.woff2` is `Grenze-Bold`).
pub fn font_family(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match name.rfind('.') {
        Some(i) if i > 0 => name[..i].to_owned(),
        _ => name.to_owned(),
    }
}

/// What a font file really is, from its first bytes: `"woff2"`, `"ttf"`, or `None` for anything
/// else (whatever its extension says).
pub fn sniff_font(bytes: &[u8]) -> Option<&'static str> {
    match bytes.get(..4)? {
        b"wOF2" => Some("woff2"),
        [0, 1, 0, 0] | b"true" => Some("ttf"),
        _ => None,
    }
}

fn valid_theme_id(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn valid_label(s: &str) -> bool {
    (1..=32).contains(&s.chars().count()) && !s.contains(['<', '>'])
}

fn required_str<'a>(o: &'a Map<String, Value>, k: &str, out: &mut Vec<String>) -> Option<&'a str> {
    match o.get(k) {
        None => {
            out.push(format!("{k}: missing"));
            None
        }
        Some(Value::String(s)) => Some(s),
        Some(_) => {
            out.push(format!("{k}: must be a string"));
            None
        }
    }
}

fn font_field(k: &str, f: &str, ok: bool, t: &mut Map<String, Value>, out: &mut Vec<String>) {
    if ok {
        t.insert(k.into(), f.into());
    } else {
        out.push(format!(
            "{k}: \"{f}\" is not a bundled font or one of this pack's fonts"
        ));
    }
}

/// A number in `lo..=hi`, clamped (with a warning) when outside.
fn clamp(
    k: &str,
    v: &Value,
    lo: f64,
    hi: f64,
    out: &mut Vec<String>,
    warn: &mut Vec<String>,
) -> Option<Value> {
    let Some(n) = v.as_f64() else {
        out.push(format!("{k}: must be a number"));
        return None;
    };
    let c = n.clamp(lo, hi);
    if c == n {
        return Some(v.clone());
    }
    let c = json_num(c);
    warn.push(format!("{k}: {v} clamped to {c}"));
    Some(c)
}

fn choice<'a>(k: &str, v: &'a Value, choices: &[&str], out: &mut Vec<String>) -> Option<&'a str> {
    let list = match choices {
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
        [] => String::new(),
    };
    match v.as_str() {
        Some(s) if choices.contains(&s) => Some(s),
        Some(s) => {
            out.push(format!("{k}: \"{s}\" must be {list}"));
            None
        }
        None => {
            out.push(format!("{k}: must be {list}"));
            None
        }
    }
}

/// All 19 tokens, lower-cased; `None` when any is missing or bad.
fn parse_colours(
    v: Option<&Value>,
    out: &mut Vec<String>,
    warn: &mut Vec<String>,
) -> Option<Map<String, Value>> {
    let o = match v {
        None => {
            out.push("colours: missing".into());
            return None;
        }
        Some(Value::Object(o)) => o,
        Some(_) => {
            out.push("colours: must be an object".into());
            return None;
        }
    };
    let before = out.len();
    let mut c = Map::new();
    for k in TOKENS {
        match o.get(k) {
            None => out.push(format!("colours: missing \"{k}\"")),
            Some(Value::String(s)) => {
                if let Some(h) = hex_colour(s) {
                    c.insert(k.into(), h.into());
                } else if k == "accent-soft" {
                    match rgba_colour(s) {
                        Some(r) => {
                            c.insert(k.into(), r.into());
                        }
                        None => out.push(format!(
                            "colours.{k}: \"{s}\" must be #rrggbb or rgba(r,g,b,a)"
                        )),
                    }
                } else {
                    out.push(format!("colours.{k}: \"{s}\" must be #rrggbb"));
                }
            }
            Some(_) => out.push(format!("colours.{k}: must be a string")),
        }
    }
    unknown(o, "colours.", &TOKENS, warn);
    (out.len() == before).then_some(c)
}

fn parse_blood(
    v: &Value,
    out: &mut Vec<String>,
    warn: &mut Vec<String>,
) -> Option<Map<String, Value>> {
    let Some(o) = v.as_object() else {
        out.push("blood: must be an object".into());
        return None;
    };
    let before = out.len();
    let mut b = Map::new();
    for k in BLOOD {
        match o.get(k) {
            None => out.push(format!("blood: missing \"{k}\"")),
            Some(v) => {
                if let Some(h) = hex_field(&format!("blood.{k}"), v, out) {
                    b.insert(k.into(), h.into());
                }
            }
        }
    }
    unknown(o, "blood.", &BLOOD, warn);
    (out.len() == before).then_some(b)
}

fn parse_effects(
    v: &Value,
    fmt: Option<u64>,
    out: &mut Vec<String>,
    warn: &mut Vec<String>,
) -> Option<Map<String, Value>> {
    let Some(o) = v.as_object() else {
        out.push("effects: must be an object".into());
        return None;
    };
    let mut e = Map::new();
    if let Some(v) = o.get("windowLight")
        && let Some(h) = hex_field("effects.windowLight", v, out) {
            e.insert("windowLight".into(), h.into());
        }
    for (k, max) in [("edgeGlow", 3), ("titleSeam", 2)] {
        let Some(v) = o.get(k) else { continue };
        let list: Option<Vec<Value>> = v
            .as_array()
            .filter(|a| (1..=max).contains(&a.len()))
            .and_then(|a| {
                a.iter()
                    .map(|c| c.as_str().and_then(hex_colour).map(Value::from))
                    .collect()
            });
        match list {
            Some(l) => {
                e.insert(k.into(), Value::Array(l));
            }
            None => out.push(format!("effects.{k}: must be 1-{max} #rrggbb colours")),
        }
    }
    if let Some(v) = o.get("icons") {
        if fmt == Some(1) && v.as_str() == Some("hidden") {
            out.push("effects.icons: \"hidden\" needs \"format\": 2".into());
        } else {
            let list: &[&str] = if fmt == Some(2) {
                &["colour", "bleach", "hidden"]
            } else {
                &["colour", "bleach"]
            };
            if let Some(s) = choice("effects.icons", v, list, out) {
                e.insert("icons".into(), s.into());
            }
        }
    }
    unknown(o, "effects.", &EFFECTS, warn);
    Some(e)
}

fn parse_look(
    v: &Value,
    out: &mut Vec<String>,
    warn: &mut Vec<String>,
) -> Option<Map<String, Value>> {
    let Some(o) = v.as_object() else {
        out.push("look: must be an object".into());
        return None;
    };
    let mut l = Map::new();
    if let Some(v) = o.get("opacity")
        && let Some(n) = clamp("look.opacity", v, 0.2, 1.0, out, warn) {
            l.insert("opacity".into(), n);
        }
    if let Some(v) = o.get("blur") {
        if v.as_f64().is_some_and(|n| n.fract() == 0.0) {
            if let Some(n) = clamp("look.blur", v, 0.0, 3.0, out, warn) {
                l.insert("blur".into(), n);
            }
        } else {
            out.push("look.blur: must be 0, 1, 2 or 3".into());
        }
    }
    unknown(o, "look.", &["opacity", "blur"], warn);
    Some(l)
}

fn unknown(o: &Map<String, Value>, ctx: &str, known: &[&str], warn: &mut Vec<String>) {
    for k in o.keys() {
        if !known.contains(&k.as_str()) {
            warn.push(format!("{ctx}{k}: not a theme key (ignored)"));
        }
    }
}

fn hex_field(k: &str, v: &Value, out: &mut Vec<String>) -> Option<String> {
    match v.as_str() {
        Some(s) => {
            let h = hex_colour(s);
            if h.is_none() {
                out.push(format!("{k}: \"{s}\" must be #rrggbb"));
            }
            h
        }
        None => {
            out.push(format!("{k}: must be #rrggbb"));
            None
        }
    }
}

/// `#rrggbb` (either case), lower-cased.
fn hex_colour(s: &str) -> Option<String> {
    let h = s.strip_prefix('#')?;
    (h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| s.to_ascii_lowercase())
}

/// `rgba(r,g,b,a)` with r, g, b 0-255 and a 0-1, spaces allowed around each part; written back
/// without the spaces.
fn rgba_colour(s: &str) -> Option<String> {
    let inner = s.strip_prefix("rgba(")?.strip_suffix(')')?;
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    let [r, g, b, a] = parts[..] else { return None };
    for c in [r, g, b] {
        let ok = (1..=3).contains(&c.len()) && c.bytes().all(|x| x.is_ascii_digit());
        if !ok || c.parse::<u16>().ok()? > 255 {
            return None;
        }
    }
    let digits = a.bytes().filter(u8::is_ascii_digit).count();
    let dots = a.bytes().filter(|&x| x == b'.').count();
    if digits == 0 || dots > 1 || digits + dots != a.len() || a.ends_with('.') {
        return None;
    }
    let av: f64 = a.parse().ok()?;
    (0.0..=1.0)
        .contains(&av)
        .then(|| format!("rgba({r},{g},{b},{a})"))
}

fn rgb(h: &str) -> [u8; 3] {
    let ch = |i: usize| {
        h.get(i..i + 2)
            .and_then(|x| u8::from_str_radix(x, 16).ok())
            .unwrap_or(0)
    };
    [ch(1), ch(3), ch(5)]
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn luminance(h: &str) -> f64 {
    let lin = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let [r, g, b] = rgb(h);
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

/// Push a problem when `fg` on `bg` is under `need`. The ratio shows rounded down to one decimal,
/// so a failing 4.47 reads 4.4, never 4.5.
fn floor(out: &mut Vec<String>, fg_name: &str, bg_name: &str, fg: &str, bg: &str, need: f64) {
    floor_ratio(out, fg_name, bg_name, contrast(fg, bg), need);
}

/// [`floor`] for a ratio already worked out.
fn floor_ratio(out: &mut Vec<String>, fg_name: &str, bg_name: &str, r: f64, need: f64) {
    if r < need {
        let shown = (r * 10.0).floor() / 10.0;
        out.push(format!(
            "contrast: {fg_name} on {bg_name} is {shown:.1}:1, needs {need}:1"
        ));
    }
}

/// Whole numbers stay integers in the JSON, so `15` doesn't come out as `15.0`.
fn json_num(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        Value::from(x as i64)
    } else {
        Value::from(x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn fixtures() {
        let cases: Vec<Value> =
            serde_json::from_str(include_str!("../tests/theme-fixtures.json")).unwrap();
        let mut bad = Vec::new();
        for c in &cases {
            let name = c["name"].as_str().unwrap();
            let bytes = serde_json::to_vec(&c["theme"]).unwrap();
            let fonts: Vec<String> = c["packFonts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f.as_str().unwrap().to_owned())
                .collect();
            let strs = |k: &str| -> Vec<String> {
                c.get(k)
                    .and_then(Value::as_array)
                    .map(|a| a.iter().map(|s| s.as_str().unwrap().to_owned()).collect())
                    .unwrap_or_default()
            };
            let want_ok = c["ok"].as_bool().unwrap();
            match check_theme(&bytes, &fonts) {
                Ok(_) if !want_ok => bad.push(format!(
                    "{name}: passed, expected {:?}",
                    strs("problems")
                )),
                Ok(got) if got.warnings != strs("warnings") => {
                    bad.push(format!("{name}: warnings {:?}", got.warnings));
                }
                Err(p) if want_ok || p != strs("problems") => {
                    bad.push(format!("{name}: refused with {p:?}"));
                }
                _ => {}
            }
        }
        assert!(bad.is_empty(), "fixtures that differ:\n{}", bad.join("\n"));
    }

    #[test]
    fn bar_mix_values() {
        assert_eq!(bar_mix("#000000", "#ffffff", 1.0), "#ffffff");
        assert_eq!(bar_mix("#000000", "#ffffff", 0.0), "#000000");
        assert_eq!(bar_mix("#12151b", "#7aa2f7", FLAT_STRENGTH), "#29344b");
    }

    #[test]
    fn contrast_known_values() {
        assert_eq!((contrast("#000000", "#ffffff") * 10.0).round() / 10.0, 21.0);
        assert!((contrast("#777777", "#ffffff") - 4.48).abs() < 0.01);
    }

    #[test]
    fn normalized() {
        let cases: Vec<Value> =
            serde_json::from_str(include_str!("../tests/theme-fixtures.json")).unwrap();
        let mut t = cases[0]["theme"].clone();
        t["size"] = 40.into();
        t["sparkle"] = true.into();
        t["colours"]["bg"] = "#12151B".into();
        let got = check_theme(&serde_json::to_vec(&t).unwrap(), &[])
            .unwrap()
            .theme;
        assert_eq!(got["size"], 15);
        assert_eq!(got["colours"]["bg"], "#12151b");
        assert!(got.get("sparkle").is_none() && got.get("blood").is_none());
    }

    #[test]
    fn class_colours_normalized() {
        let cases: Vec<Value> =
            serde_json::from_str(include_str!("../tests/theme-fixtures.json")).unwrap();
        let mut t = cases[0]["theme"].clone();
        t["format"] = 2.into();
        t["classColours"] = serde_json::json!({"guardian": "#00AAFF", "druid": "#ffffff"});
        let got = check_theme(&serde_json::to_vec(&t).unwrap(), &[]).unwrap();
        assert_eq!(got.theme["classColours"], serde_json::json!({"guardian": "#00aaff"}));
    }

    #[test]
    fn fonts() {
        assert_eq!(font_family("fonts/Grenze-Bold.woff2"), "Grenze-Bold");
        assert_eq!(font_family("Lato.ttf"), "Lato");
        assert_eq!(sniff_font(b"wOF2...."), Some("woff2"));
        assert_eq!(sniff_font(&[0, 1, 0, 0, 9]), Some("ttf"));
        assert_eq!(sniff_font(b"true...."), Some("ttf"));
        assert_eq!(sniff_font(b"wOFF...."), None);
        assert_eq!(sniff_font(b"ab"), None);
    }

    #[test]
    fn blood_from_break() {
        let b = blood_from("#e00000", "#6e0000");
        let got: Vec<&str> = BLOOD.iter().map(|k| b[*k].as_str().unwrap()).collect();
        assert_eq!(
            got,
            [
                "#1c0000", "#580000", "#be0000", "#2c0000", "#790000", "#e42020"
            ]
        );
    }
}
