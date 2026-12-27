//! `axidps-plugin.json`: parsing and validation. `problems` reports every problem at once.

use crate::theme::{MAX_FONTS, MAX_THEMES};
use crate::{MAX_API, NEEDS_NEWER};
use serde_json::Value;
use std::path::Path;

pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
pub const ICONS: [&str; 13] = [
    "chart", "users", "shield", "swords", "activity", "x", "grid", "layers", "sliders", "plug",
    "download", "columns", "plus",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    BesideMeter,
    BelowMeter,
}

impl Place {
    pub fn as_str(self) -> &'static str {
        match self {
            Place::BesideMeter => "beside-meter",
            Place::BelowMeter => "below-meter",
        }
    }
}

/// Where a window is drawn: as an overlay window, or as a page in the hub's Options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    Overlay,
    Hub,
}

impl Shown {
    pub fn as_str(self) -> &'static str {
        match self {
            Shown::Overlay => "overlay",
            Shown::Hub => "hub",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowDef {
    pub id: String,
    pub title: String,
    pub entry: String,
    pub description: String,
    pub icon: String,
    pub open: bool,
    /// A hub page that asked for a Pop out button (the page only honours it on hub windows).
    pub popout: bool,
    /// A pop-up: centred, bare, clicks pass through it, shown and hidden by the plugin itself.
    pub popup: bool,
    /// Starts set to Only in WvW: hidden off WvW maps until the player switches it off.
    pub wvw: bool,
    /// It draws player rows: its window page has Rows before scroll and Compact rows, and its
    /// `look` carries that window's own `rows` and `compact`.
    pub rows: bool,
    pub place: Place,
    pub shown: Shown,
    /// The settings the hub shows for this window, checked and with defaults filled in.
    pub settings: Vec<Value>,
}

/// The longest `summary` the hub's sidebar has room for.
pub const SUMMARY_MAX: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    /// A short line for the hub's sidebar (`summary`, at most SUMMARY_MAX characters), or empty:
    /// the hub then uses the first clause of the store description.
    pub summary: String,
    /// The plugin's colour in the hub (`accent`, "#rrggbb"), or empty: the hub then picks one from
    /// its id.
    pub accent: String,
    /// The plugin's icon in the hub (`icon`: a Lucide name the hub has, docs/plugins/icons.md), or
    /// empty. The hub shows a plug for a name it doesn't have.
    pub icon: String,
    pub api: u32,
    pub permissions: Vec<String>,
    pub network: Vec<String>,
    pub windows: Vec<WindowDef>,
    /// The keys the player can bind for this plugin (none bound until the player does, or a
    /// free `default`).
    pub hotkeys: Vec<HotkeyDef>,
    /// Named channels the plugin talks to other plugins on: a message reaches the plugins that
    /// name the same channel.
    pub channels: Vec<String>,
    /// With the `gw2api` permission: the GW2 API permissions its subtokens are limited to.
    pub gw2api: Vec<String>,
    /// Cursor files the plugin brings (`.cur`/`.png` paths inside its folder): the Cursors page
    /// lists them beside the player's own. No permission: the player still picks each one.
    pub cursors: Vec<String>,
    /// Theme files the plugin brings (`.json` paths inside its folder, at most
    /// [`MAX_THEMES`]). Needs `api` 2. No permission: the player still picks each one.
    pub themes: Vec<String>,
    /// Font files the themes use (`.woff2`/`.ttf` paths inside its folder, at most
    /// [`MAX_FONTS`]). Needs `api` 2.
    pub fonts: Vec<String>,
}

/// A hotkey a plugin offers: the player binds a key to it in the hub, and the plugin's windows
/// get a `hotkey` event when it is pressed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyDef {
    pub id: String,
    /// What it does, in the hub's list ("Show or hide the timer").
    pub name: String,
    /// The key it starts on when no other plugin has it, as `hotkey::name` gives it.
    pub default: Option<String>,
    /// The game gets the key too (manifest `passThrough`), as for F to interact.
    pub pass_through: bool,
}

/// At most this many hotkeys per plugin.
pub const MAX_HOTKEYS: usize = 8;
/// At most this many cursor files per plugin.
pub const MAX_CURSORS: usize = 64;
/// At most this many channels per plugin.
pub const MAX_CHANNELS: usize = 8;
/// The GW2 API's permissions, the ones `gw2api` may list.
pub const GW2API_SCOPES: [&str; 11] = [
    "account", "builds", "characters", "guilds", "inventories", "progression", "pvp",
    "tradingpost", "unlocks", "wallet", "wvw",
];

/// A channel name: 3-48 characters of a-z 0-9 . - (like a plugin id).
pub fn valid_channel(s: &str) -> bool {
    valid_id(s)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Basic,
    Deeper,
    /// Only for built-in plugins: never granted to a player plugin, whatever it is approved for.
    Privileged,
}

/// The permission table: `fight`, `squad`, `game` and `gw2api` are basic; most of the rest need verification
/// (`fight-live`: the fight feed as it happens; with only `fight` it comes 3 s late);
/// `outline` and `cursors` are privileged (built-in plugins only).
pub fn level(name: &str) -> Option<Level> {
    match name {
        // gw2api: a one-hour, read-only subtoken limited to the scopes on the plugin's card.
        "fight" | "squad" | "game" | "gw2api" | "wvw" => Some(Level::Basic),
        "fight-live" | "world" | "position" | "enemies" | "textures" | "combat" | "logs" | "build" | "files" => Some(Level::Deeper),
        "outline" | "cursors" => Some(Level::Privileged),
        _ => None,
    }
}

impl Manifest {
    /// The deeper permissions this plugin names, in manifest order.
    pub fn deeper(&self) -> Vec<String> {
        self.permissions
            .iter()
            .filter(|p| level(p) == Some(Level::Deeper))
            .cloned()
            .collect()
    }

    /// The privileged permissions this plugin names, in manifest order.
    pub fn privileged(&self) -> Vec<String> {
        self.permissions
            .iter()
            .filter(|p| level(p) == Some(Level::Privileged))
            .cloned()
            .collect()
    }
}

pub fn valid_id(s: &str) -> bool {
    (3..=48).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
}

fn valid_window_id(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Top-level names that only ever mean this machine or the local network.
const LOCAL_TLDS: [&str; 5] = ["localhost", "local", "lan", "internal", "home.arpa"];

/// A public host name, with an optional leading `*.`; no scheme, port or path. At least two labels
/// after any `*.` (so no `localhost` or `*.com`), not an IP address (a URL parser reads a host
/// whose last label is a number, like `127.0.0.1` or `0x7f.1`, as IPv4), and not under a name
/// that only means this machine or the local network (`.localhost`, `.local`, ...). This keeps a
/// plugin off the player's own machine and LAN by name.
fn valid_host(s: &str) -> bool {
    let h = s.strip_prefix("*.").unwrap_or(s);
    let labels: Vec<&str> = h.split('.').collect();
    let last = labels.last().copied().unwrap_or("").to_ascii_lowercase();
    let numeric = last.bytes().all(|b| b.is_ascii_digit())
        || last
            .strip_prefix("0x")
            .is_some_and(|x| x.bytes().all(|b| b.is_ascii_hexdigit()));
    let lower = h.to_ascii_lowercase();
    let local = LOCAL_TLDS
        .iter()
        .any(|t| lower == *t || lower.ends_with(&format!(".{t}")));
    !h.is_empty()
        && h.len() <= 253
        && labels.len() >= 2
        && !numeric
        && !local
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn valid_entry(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('/')
        && !s.contains(['\0', '\\', ':'])
        && s.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
        && s.split('/').next() != Some("_sdk")
}

fn str_field<'a>(
    o: &'a serde_json::Map<String, Value>,
    k: &str,
    ctx: &str,
    out: &mut Vec<String>,
) -> Option<&'a str> {
    match o.get(k) {
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s),
        Some(Value::String(_)) => {
            out.push(format!("{ctx}{k}: must not be empty"));
            None
        }
        Some(_) => {
            out.push(format!("{ctx}{k}: must be a string"));
            None
        }
        None => {
            out.push(format!("{ctx}{k}: missing"));
            None
        }
    }
}

fn str_list(o: &serde_json::Map<String, Value>, k: &str, out: &mut Vec<String>) -> Vec<String> {
    match o.get(k) {
        None => Vec::new(),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|v| match v {
                Value::String(s) => Some(s.clone()),
                _ => {
                    out.push(format!("{k}: entries must be strings"));
                    None
                }
            })
            .collect(),
        Some(_) => {
            out.push(format!("{k}: must be a list"));
            Vec::new()
        }
    }
}

/// Every problem found, each a line naming its field.
pub fn problems(bytes: &[u8], folder: &Path) -> Result<Manifest, Vec<String>> {
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(vec![format!(
            "manifest: {} bytes, at most {MAX_MANIFEST_BYTES}",
            bytes.len()
        )]);
    }
    let v: Value = serde_json::from_slice(bytes)
        .map_err(|e| vec![format!("manifest: not valid JSON ({e})")])?;
    let Some(o) = v.as_object() else {
        return Err(vec!["manifest: must be a JSON object".into()]);
    };
    let mut out = Vec::new();

    let id = str_field(o, "id", "", &mut out).map(str::to_owned);
    if let Some(id) = &id
        && !valid_id(id)
    {
        out.push(format!(
            "id: \"{id}\" must be 3-48 characters of a-z 0-9 . -"
        ));
    }
    let name = str_field(o, "name", "", &mut out).map(str::to_owned);
    let version = str_field(o, "version", "", &mut out).map(str::to_owned);
    if let Some(ver) = &version
        && semver::Version::parse(ver).is_err()
    {
        out.push(format!(
            "version: \"{ver}\" is not a semantic version (like 1.0.0)"
        ));
    }
    let author = match o.get("author") {
        None => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(_) => {
            out.push("author: must be a string".into());
            String::new()
        }
    };
    let summary = match o.get("summary") {
        None => String::new(),
        Some(Value::String(s)) if s.trim().chars().count() <= SUMMARY_MAX => s.trim().to_owned(),
        Some(Value::String(_)) => {
            out.push(format!("summary: at most {SUMMARY_MAX} characters"));
            String::new()
        }
        Some(_) => {
            out.push("summary: must be a string".into());
            String::new()
        }
    };
    let accent = match o.get("accent") {
        None => String::new(),
        Some(Value::String(s))
            if s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit()) =>
        {
            s.to_ascii_lowercase()
        }
        Some(_) => {
            out.push("accent: a colour as \"#rrggbb\"".into());
            String::new()
        }
    };
    let icon = match o.get("icon") {
        None => String::new(),
        Some(Value::String(s))
            if !s.is_empty()
                && s.len() <= 40
                && s.split('-').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())) =>
        {
            s.clone()
        }
        Some(_) => {
            out.push("icon: an icon's name, like \"timer\" (docs/plugins/icons.md)".into());
            String::new()
        }
    };
    let mut newer_api = false;
    let api = match o.get("api") {
        Some(Value::Number(n)) => match n.as_u64().and_then(|n| u32::try_from(n).ok()) {
            Some(0) => {
                out.push("api: starts at 1".into());
                0
            }
            Some(n) => {
                newer_api = n > MAX_API;
                n
            }
            None => {
                out.push("api: must be a whole number".into());
                0
            }
        },
        Some(_) => {
            out.push("api: must be a number".into());
            0
        }
        None => {
            out.push("api: missing".into());
            0
        }
    };
    let permissions = str_list(o, "permissions", &mut out);
    for p in &permissions {
        if level(p).is_none() {
            out.push(format!("permissions: unknown permission \"{p}\""));
        }
    }
    let network = str_list(o, "network", &mut out);
    for n in &network {
        if !valid_host(n) {
            out.push(format!(
                "network: \"{n}\" must be a public host name like api.example.com (HTTPS only, no scheme, port or path; not an IP address, localhost or a local-network name)"
            ));
        }
    }

    let cursors = parse_cursors(o, &mut out);
    let themes = parse_themes(o, api, &mut out);
    let fonts = parse_fonts(o, api, &mut out);
    let mut windows = Vec::new();
    match o.get("windows") {
        Some(Value::Array(a)) => {
            // A cursor or theme pack may have no window of its own.
            if (a.is_empty() && cursors.is_empty() && themes.is_empty()) || a.len() > 4 {
                let limit = if a.is_empty() {
                    "at least 1"
                } else {
                    "at most 4"
                };
                out.push(format!("windows: {} given, {limit}", a.len()));
            }
            for (i, w) in a.iter().enumerate() {
                if let Some(w) = parse_window(w, i, &mut out) {
                    if windows.iter().any(|x: &WindowDef| x.id == w.id) {
                        out.push(format!("windows[{i}].id: \"{}\" is used twice", w.id));
                    }
                    windows.push(w);
                }
            }
            if windows.iter().filter(|w| w.popup).count() > 1 {
                out.push("windows: at most one pop-up window".into());
            }
        }
        Some(_) => out.push("windows: must be a list".into()),
        None => out.push("windows: missing".into()),
    }

    let hotkeys = parse_hotkeys(o.get("hotkeys"), &mut out);
    let gw2api = str_list(o, "gw2api", &mut out);
    for g in &gw2api {
        if !GW2API_SCOPES.contains(&g.as_str()) {
            out.push(format!("gw2api: \"{g}\" is not a GW2 API permission (one of {})", GW2API_SCOPES.join(", ")));
        }
    }
    let wants_api = permissions.iter().any(|p| p == "gw2api");
    if wants_api && gw2api.is_empty() {
        out.push("gw2api: the gw2api permission needs the list of GW2 API permissions it uses, like [\"account\"]".into());
    }
    if !wants_api && !gw2api.is_empty() {
        out.push("gw2api: listed without the gw2api permission".into());
    }
    let channels = str_list(o, "channels", &mut out);
    if channels.len() > MAX_CHANNELS {
        out.push(format!("channels: {} given, at most {MAX_CHANNELS}", channels.len()));
    }
    for (i, c) in channels.iter().enumerate() {
        if !valid_channel(c) {
            out.push(format!("channels: \"{c}\" must be 3-48 characters of a-z 0-9 . -"));
        } else if channels[..i].contains(c) {
            out.push(format!("channels: \"{c}\" is listed twice"));
        }
    }

    if folder.join("_sdk").exists() {
        out.push(
            "folder: a top-level \"_sdk\" folder is not allowed (the host serves /_sdk/)".into(),
        );
    }

    // A manifest for another api may use fields this build doesn't know: say so first.
    if newer_api && !out.is_empty() {
        out.insert(0, NEEDS_NEWER.into());
    }

    match (out.is_empty(), id, name, version) {
        (true, Some(id), Some(name), Some(version)) => Ok(Manifest {
            id,
            name,
            version,
            author,
            summary,
            accent,
            icon,
            api,
            permissions,
            network,
            windows,
            hotkeys,
            channels,
            gw2api,
            cursors,
            themes,
            fonts,
        }),
        _ => Err(out),
    }
}

/// The `cursors` list: paths inside the plugin folder ending in .cur or .png, each once.
fn parse_cursors(o: &serde_json::Map<String, Value>, out: &mut Vec<String>) -> Vec<String> {
    let list = str_list(o, "cursors", out);
    if list.len() > MAX_CURSORS {
        out.push(format!("cursors: {} given, at most {MAX_CURSORS}", list.len()));
    }
    for (i, c) in list.iter().enumerate() {
        let lower = c.to_ascii_lowercase();
        if !valid_entry(c) {
            out.push(format!("cursors: \"{c}\" must be a path inside the plugin folder"));
        } else if !lower.ends_with(".cur") && !lower.ends_with(".png") {
            out.push(format!("cursors: \"{c}\" must be a .cur or .png file"));
        } else if list[..i].contains(c) {
            out.push(format!("cursors: \"{c}\" is listed twice"));
        }
    }
    list
}

/// The `themes` list: `.json` paths inside the plugin folder, each once. Needs `api` 2.
fn parse_themes(o: &serde_json::Map<String, Value>, api: u32, out: &mut Vec<String>) -> Vec<String> {
    let list = str_list(o, "themes", out);
    if !list.is_empty() && api == 1 {
        out.push("themes: a theme pack needs \"api\": 2".into());
    }
    if list.len() > MAX_THEMES {
        out.push(format!("themes: {} given, at most {MAX_THEMES}", list.len()));
    }
    for (i, t) in list.iter().enumerate() {
        if !valid_entry(t) {
            out.push(format!("themes: \"{t}\" must be a path inside the plugin folder"));
        } else if !t.to_ascii_lowercase().ends_with(".json") {
            out.push(format!("themes: \"{t}\" must be a .json file"));
        } else if list[..i].contains(t) {
            out.push(format!("themes: \"{t}\" is listed twice"));
        }
    }
    list
}

/// The `fonts` list: `.woff2` or `.ttf` paths inside the plugin folder, each once. Needs `api` 2.
fn parse_fonts(o: &serde_json::Map<String, Value>, api: u32, out: &mut Vec<String>) -> Vec<String> {
    let list = str_list(o, "fonts", out);
    if !list.is_empty() && api == 1 {
        out.push("fonts: a theme pack needs \"api\": 2".into());
    }
    if list.len() > MAX_FONTS {
        out.push(format!("fonts: {} given, at most {MAX_FONTS}", list.len()));
    }
    for (i, f) in list.iter().enumerate() {
        let lower = f.to_ascii_lowercase();
        if !valid_entry(f) {
            out.push(format!("fonts: \"{f}\" must be a path inside the plugin folder"));
        } else if !lower.ends_with(".woff2") && !lower.ends_with(".ttf") {
            out.push(format!("fonts: \"{f}\" must be a .woff2 or .ttf file"));
        } else if list[..i].contains(f) {
            out.push(format!("fonts: \"{f}\" is listed twice"));
        }
    }
    list
}

fn parse_hotkeys(v: Option<&Value>, out: &mut Vec<String>) -> Vec<HotkeyDef> {
    let a = match v {
        None => return Vec::new(),
        Some(Value::Array(a)) => a,
        Some(_) => {
            out.push("hotkeys: must be a list".into());
            return Vec::new();
        }
    };
    if a.len() > MAX_HOTKEYS {
        out.push(format!("hotkeys: {} given, at most {MAX_HOTKEYS}", a.len()));
    }
    let mut list: Vec<HotkeyDef> = Vec::new();
    for (i, h) in a.iter().enumerate() {
        let ctx = format!("hotkeys[{i}].");
        let Some(o) = h.as_object() else {
            out.push(format!("hotkeys[{i}]: must be an object"));
            continue;
        };
        let id = str_field(o, "id", &ctx, out).map(str::to_owned);
        if let Some(id) = &id
            && (!valid_window_id(id) || id.len() > 32)
        {
            out.push(format!("{ctx}id: \"{id}\" must be 1-32 characters of a-z 0-9 -"));
        }
        let name = str_field(o, "name", &ctx, out).map(str::to_owned);
        if let Some(n) = &name
            && n.chars().count() > 60
        {
            out.push(format!("{ctx}name: at most 60 characters"));
        }
        let default = match o.get("default") {
            None | Some(Value::Null) => None,
            Some(Value::String(k)) => match crate::hotkey::parse(k).filter(|w| !crate::hotkey::reserved(*w)) {
                Some(w) => crate::hotkey::name(w),
                None => {
                    out.push(format!(
                        "{ctx}default: \"{k}\" is not a key axidps knows (like Ctrl+Shift+K or F7; Alt+Shift+M, H and L are axidps's)"
                    ));
                    None
                }
            },
            Some(_) => {
                out.push(format!("{ctx}default: must be a string"));
                None
            }
        };
        let pass_through = match o.get("passThrough") {
            None => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => {
                out.push(format!("{ctx}passThrough: must be true or false"));
                false
            }
        };
        if let (Some(id), Some(name)) = (id, name) {
            if list.iter().any(|x| x.id == id) {
                out.push(format!("{ctx}id: \"{id}\" is used twice"));
            }
            list.push(HotkeyDef { id, name, default, pass_through });
        }
    }
    list
}

fn parse_window(w: &Value, i: usize, out: &mut Vec<String>) -> Option<WindowDef> {
    let ctx = format!("windows[{i}].");
    let Some(o) = w.as_object() else {
        out.push(format!("windows[{i}]: must be an object"));
        return None;
    };
    let before = out.len();
    let id = str_field(o, "id", &ctx, out).map(str::to_owned);
    if let Some(id) = &id
        && !valid_window_id(id)
    {
        out.push(format!("{ctx}id: \"{id}\" must be a-z 0-9 -"));
    }
    let title = str_field(o, "title", &ctx, out).map(str::to_owned);
    let entry = str_field(o, "entry", &ctx, out).map(str::to_owned);
    if let Some(e) = &entry
        && !valid_entry(e)
    {
        out.push(format!(
            "{ctx}entry: \"{e}\" must be a path inside the plugin folder"
        ));
    }
    let description = match o.get("description") {
        Some(Value::String(s)) => s.clone(),
        None => String::new(),
        Some(_) => {
            out.push(format!("{ctx}description: must be a string"));
            String::new()
        }
    };
    let icon = match o.get("icon") {
        Some(Value::String(s)) if ICONS.contains(&s.as_str()) => s.clone(),
        _ => "plug".to_owned(),
    };
    let open = match o.get("open") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            out.push(format!("{ctx}open: must be true or false"));
            false
        }
    };
    let popout = match o.get("popout") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            out.push(format!("{ctx}popout: must be true or false"));
            false
        }
    };
    let popup = match o.get("popup") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            out.push(format!("{ctx}popup: must be true or false"));
            false
        }
    };
    let wvw = match o.get("wvw") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            out.push(format!("{ctx}wvw: must be true or false"));
            false
        }
    };
    let rows = match o.get("rows") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            out.push(format!("{ctx}rows: must be true or false"));
            false
        }
    };
    let place = match o.get("place") {
        None => Place::BesideMeter,
        Some(Value::String(s)) if s == "beside-meter" => Place::BesideMeter,
        Some(Value::String(s)) if s == "below-meter" => Place::BelowMeter,
        Some(_) => {
            out.push(format!(
                "{ctx}place: must be \"beside-meter\" or \"below-meter\""
            ));
            Place::BesideMeter
        }
    };
    let shown = match o.get("in") {
        None => Shown::Overlay,
        Some(Value::String(s)) if s == "overlay" => Shown::Overlay,
        Some(Value::String(s)) if s == "hub" => Shown::Hub,
        Some(_) => {
            out.push(format!("{ctx}in: must be \"overlay\" or \"hub\""));
            Shown::Overlay
        }
    };
    if popup && shown == Shown::Hub {
        out.push(format!("{ctx}popup: a hub page can't be a pop-up"));
    }
    let settings = parse_settings(o.get("settings"), &format!("windows[{i}].settings"), out);
    if out.len() != before {
        return None;
    }
    Some(WindowDef {
        id: id?,
        title: title?,
        entry: entry?,
        description,
        icon,
        open,
        popout,
        popup,
        wvw,
        rows,
        place,
        shown,
        settings,
    })
}

pub const MAX_SETTINGS: usize = 16;
const MAX_LABEL: usize = 60;
const MAX_OPTION: usize = 40;
const MAX_OPTIONS: usize = 12;

/// A window's `settings` list. Each entry comes back with only the known fields and its
/// `default` filled in; anything wrong goes into `out`.
fn parse_settings(v: Option<&Value>, ctx: &str, out: &mut Vec<String>) -> Vec<Value> {
    let list = match v {
        None => return Vec::new(),
        Some(Value::Array(a)) => a,
        Some(_) => {
            out.push(format!("{ctx}: must be a list"));
            return Vec::new();
        }
    };
    if list.len() > MAX_SETTINGS {
        out.push(format!("{ctx}: at most {MAX_SETTINGS} settings"));
        return Vec::new();
    }
    let mut keys = std::collections::HashSet::new();
    let mut res = Vec::new();
    for (n, s) in list.iter().enumerate() {
        let c = format!("{ctx}[{n}]");
        let Some(o) = s.as_object() else {
            out.push(format!("{c}: must be an object"));
            continue;
        };
        let before = out.len();
        let key = match o.get("key") {
            Some(Value::String(k)) if valid_window_id(k) => {
                if !keys.insert(k.clone()) {
                    out.push(format!("{c}.key: \"{k}\" is used twice"));
                }
                k.clone()
            }
            _ => {
                out.push(format!("{c}.key: must be a-z 0-9 -"));
                String::new()
            }
        };
        let label = match o.get("label") {
            Some(Value::String(l)) if !l.is_empty() && l.chars().count() <= MAX_LABEL => l.clone(),
            _ => {
                out.push(format!("{c}.label: must be 1-{MAX_LABEL} characters"));
                String::new()
            }
        };
        let def = o.get("default");
        let entry = match o.get("type").and_then(Value::as_str) {
            Some("toggle") => {
                let d = match def {
                    None => false,
                    Some(Value::Bool(b)) => *b,
                    Some(_) => {
                        out.push(format!("{c}.default: must be true or false"));
                        false
                    }
                };
                serde_json::json!({"key": key, "type": "toggle", "label": label, "default": d})
            }
            Some("choice") => {
                let opts: Vec<String> = match o.get("options") {
                    Some(Value::Array(a))
                        if (1..=MAX_OPTIONS).contains(&a.len())
                            && a.iter().all(|x| {
                                x.as_str().is_some_and(|t| {
                                    !t.is_empty() && t.chars().count() <= MAX_OPTION
                                })
                            }) =>
                    {
                        a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()
                    }
                    _ => {
                        out.push(format!(
                            "{c}.options: must be 1-{MAX_OPTIONS} names of 1-{MAX_OPTION} characters"
                        ));
                        Vec::new()
                    }
                };
                let d = match def {
                    None => opts.first().cloned().unwrap_or_default(),
                    Some(Value::String(t)) if opts.contains(t) => t.clone(),
                    Some(_) => {
                        out.push(format!("{c}.default: must be one of the options"));
                        String::new()
                    }
                };
                serde_json::json!({"key": key, "type": "choice", "label": label, "options": opts, "default": d})
            }
            Some("number") => {
                let num = |f: &str| o.get(f).and_then(Value::as_f64).filter(|x| x.is_finite());
                let (min, max) = match (num("min"), num("max")) {
                    (Some(a), Some(b)) if a <= b => (a, b),
                    _ => {
                        out.push(format!("{c}: a number needs min and max, with min <= max"));
                        (0.0, 0.0)
                    }
                };
                let step = match o.get("step") {
                    None => 1.0,
                    Some(_) => match num("step") {
                        Some(x) if x > 0.0 => x,
                        _ => {
                            out.push(format!("{c}.step: must be a number above 0"));
                            1.0
                        }
                    },
                };
                let d = match def {
                    None => min,
                    Some(_) => match num("default") {
                        Some(x) if (min..=max).contains(&x) => x,
                        _ => {
                            out.push(format!("{c}.default: must be a number from min to max"));
                            min
                        }
                    },
                };
                serde_json::json!({"key": key, "type": "number", "label": label,
                    "min": json_num(min), "max": json_num(max), "step": json_num(step), "default": json_num(d)})
            }
            _ => {
                out.push(format!("{c}.type: must be \"toggle\", \"choice\" or \"number\""));
                Value::Null
            }
        };
        if out.len() == before {
            res.push(entry);
        }
    }
    res
}

/// Whole numbers stay integers in the JSON, so `1` doesn't come out as `1.0`.
fn json_num(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        Value::from(x as i64)
    } else {
        Value::from(x)
    }
}

/// `problems`, reduced to the first line.
pub fn parse(bytes: &[u8], folder: &Path) -> Result<Manifest, String> {
    problems(bytes, folder).map_err(|mut p| p.remove(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::{Plugin, loadable, to_page_json};
    use std::path::PathBuf;

    const EXAMPLE: &str = r#"{
      "id": "example.dps-card", "name": "DPS card", "version": "1.0.0", "author": "someone",
      "api": 1, "permissions": ["fight"], "network": ["api.example.com"],
      "windows": [{"id": "card", "title": "DPS card", "entry": "card.html",
        "description": "your DPS, big", "icon": "chart", "open": false, "place": "beside-meter"}]
    }"#;

    fn tmp() -> PathBuf {
        PathBuf::from("/nonexistent-axidps-test")
    }

    fn with(edit: impl FnOnce(&mut Value)) -> Vec<u8> {
        let mut v: Value = serde_json::from_str(EXAMPLE).unwrap();
        edit(&mut v);
        serde_json::to_vec(&v).unwrap()
    }

    fn plugin(m: Manifest) -> Plugin {
        Plugin {
            dir: tmp(),
            bundled: false,
            folder: m.id.clone(),
            manifest: Some(m),
            error: None,
            trust: Default::default(),
            store: false,
            themes: Vec::new(),
        }
    }

    fn windows(n: usize) -> Value {
        (0..n)
            .map(|i| serde_json::json!({"id": format!("w{i}"), "title": "t", "entry": "a.html"}))
            .collect()
    }

    #[test]
    fn outline_is_privileged_and_never_deeper() {
        assert_eq!(level("outline"), Some(Level::Privileged));
        let mut m = problems(
            br#"{"id":"a.b","name":"n","version":"1.0.0","api":1,"permissions":["outline","textures"],"windows":[{"id":"w","title":"t","entry":"a.html"}]}"#,
            Path::new("/nonexistent"),
        )
        .unwrap();
        assert_eq!(m.privileged(), vec!["outline".to_string()]);
        // trust::decide grants from deeper() only: a privileged permission must never be in it.
        assert_eq!(m.deeper(), vec!["textures".to_string()]);
        m.permissions = vec!["outline".into()];
        assert!(m.deeper().is_empty());
    }

    #[test]
    fn reads_accent() {
        let m = parse(&with(|v| v["accent"] = serde_json::json!("#3D7BF5")), &tmp()).unwrap();
        assert_eq!(m.accent, "#3d7bf5");
        assert_eq!(parse(&with(|_| {}), &tmp()).unwrap().accent, "");
        for bad in ["red", "#3d7bf", "#3d7bf5;x"] {
            assert!(parse(&with(|v| v["accent"] = serde_json::json!(bad)), &tmp()).is_err(), "{bad}");
        }
        assert!(parse(&with(|v| v["accent"] = serde_json::json!(5)), &tmp()).is_err());
    }

    #[test]
    fn reads_plugin_icon() {
        let m = parse(&with(|v| v["icon"] = serde_json::json!("alarm-clock")), &tmp()).unwrap();
        assert_eq!(m.icon, "alarm-clock");
        assert_eq!(parse(&with(|_| {}), &tmp()).unwrap().icon, "");
        for bad in ["Timer", "alarm--clock", "-x", "x y", "a\"b", ""] {
            assert!(parse(&with(|v| v["icon"] = serde_json::json!(bad)), &tmp()).is_err(), "{bad}");
        }
        assert!(parse(&with(|v| v["icon"] = serde_json::json!("x".repeat(41))), &tmp()).is_err());
    }

    #[test]
    fn reads_summary() {
        let m = parse(&with(|v| v["summary"] = serde_json::json!("  Squad skill timers ")), &tmp()).unwrap();
        assert_eq!(m.summary, "Squad skill timers");
        assert_eq!(parse(&with(|_| {}), &tmp()).unwrap().summary, "");
        let long = "x".repeat(SUMMARY_MAX + 1);
        assert!(parse(&with(|v| v["summary"] = serde_json::json!(long)), &tmp()).is_err());
        assert!(parse(&with(|v| v["summary"] = serde_json::json!(5)), &tmp()).is_err());
        let fits = "é".repeat(SUMMARY_MAX);
        assert_eq!(parse(&with(|v| v["summary"] = serde_json::json!(fits)), &tmp()).unwrap().summary.chars().count(), SUMMARY_MAX);
    }

    #[test]
    fn reads_gw2api() {
        let m = parse(
            &with(|v| {
                v["permissions"] = serde_json::json!(["gw2api"]);
                v["gw2api"] = serde_json::json!(["account", "wallet"]);
            }),
            &tmp(),
        )
        .unwrap();
        assert_eq!(m.gw2api, vec!["account", "wallet"]);
        assert!(m.deeper().is_empty(), "gw2api is basic");
        for (perms, scopes) in [
            (serde_json::json!(["gw2api"]), serde_json::json!([])),
            (serde_json::json!(["gw2api"]), serde_json::json!(["everything"])),
            (serde_json::json!(["fight"]), serde_json::json!(["account"])),
        ] {
            let bad = with(|v| {
                v["permissions"] = perms.clone();
                v["gw2api"] = scopes.clone();
            });
            assert!(parse(&bad, &tmp()).is_err(), "{perms} {scopes}");
        }
    }

    #[test]
    fn reads_channels() {
        let m = parse(&with(|v| v["channels"] = serde_json::json!(["raid.timers", "tags"])), &tmp()).unwrap();
        assert_eq!(m.channels, vec!["raid.timers", "tags"]);
        for bad in [
            serde_json::json!("x"),
            serde_json::json!(["ab"]),
            serde_json::json!(["Caps"]),
            serde_json::json!(["dup", "dup"]),
            serde_json::json!((0..9).map(|i| format!("chan{i}")).collect::<Vec<_>>()),
        ] {
            assert!(parse(&with(|v| v["channels"] = bad.clone()), &tmp()).is_err(), "{bad}");
        }
    }

    #[test]
    fn reads_hotkeys() {
        let m = parse(
            &with(|v| {
                v["hotkeys"] = serde_json::json!([
                    {"id": "toggle", "name": "Show or hide", "default": "Shift+Ctrl+K"},
                    {"id": "reset", "name": "Reset"}
                ])
            }),
            &tmp(),
        )
        .unwrap();
        assert_eq!(m.hotkeys.len(), 2);
        assert_eq!(m.hotkeys[0].default.as_deref(), Some("Ctrl+Shift+K"), "the name as axidps writes it");
        assert_eq!(m.hotkeys[1].default, None);
        for bad in [
            serde_json::json!("x"),
            serde_json::json!([{"id": "a", "name": "n", "default": "Alt+Shift+M"}]),
            serde_json::json!([{"id": "a", "name": "n", "default": "Hyper+K"}]),
            serde_json::json!([{"id": "A", "name": "n"}]),
            serde_json::json!([{"id": "a"}]),
            serde_json::json!([{"id": "a", "name": "n"}, {"id": "a", "name": "m"}]),
            serde_json::json!((0..9).map(|i| serde_json::json!({"id": format!("k{i}"), "name": "n"})).collect::<Vec<_>>()),
        ] {
            assert!(parse(&with(|v| v["hotkeys"] = bad.clone()), &tmp()).is_err(), "{bad}");
        }
    }

    #[test]
    fn reads_pass_through() {
        let m = parse(
            &with(|v| {
                v["hotkeys"] = serde_json::json!([
                    {"id": "interact", "name": "Interact", "default": "F", "passThrough": true},
                    {"id": "reset", "name": "Reset"}
                ])
            }),
            &tmp(),
        )
        .unwrap();
        assert!(m.hotkeys[0].pass_through);
        assert!(!m.hotkeys[1].pass_through, "off unless asked for");
        let e = parse(
            &with(|v| v["hotkeys"] = serde_json::json!([{"id": "a", "name": "n", "passThrough": "yes"}])),
            &tmp(),
        )
        .unwrap_err();
        assert!(e.contains("hotkeys[0].passThrough: must be true or false"), "{e}");
    }

    #[test]
    fn game_is_basic() {
        assert_eq!(level("game"), Some(Level::Basic));
        assert_eq!(level("wvw"), Some(Level::Basic));
        assert_eq!(level("fight-live"), Some(Level::Deeper));
        let m = problems(
            br#"{"id":"a.b","name":"n","version":"1.0.0","api":1,"permissions":["game"],"windows":[{"id":"w","title":"t","entry":"a.html"}]}"#,
            Path::new("/nonexistent"),
        )
        .unwrap();
        assert!(m.deeper().is_empty() && m.privileged().is_empty());
    }

    #[test]
    fn files_is_deeper() {
        assert_eq!(level("files"), Some(Level::Deeper));
        let m = parse(
            &with(|v| v["permissions"] = serde_json::json!(["fight", "files"])),
            &tmp(),
        )
        .unwrap();
        assert_eq!(m.deeper(), vec!["files"]);
    }

    #[test]
    fn build_is_deeper() {
        assert_eq!(level("build"), Some(Level::Deeper));
        let m = problems(
            br#"{"id":"a.b","name":"n","version":"1.0.0","api":1,"permissions":["fight","build"],"windows":[{"id":"w","title":"t","entry":"a.html"}]}"#,
            Path::new("/nonexistent"),
        )
        .unwrap();
        assert_eq!(m.deeper(), vec!["build".to_string()]);
    }

    #[test]
    fn cursors_is_privileged() {
        assert_eq!(level("cursors"), Some(Level::Privileged));
        let m = problems(
            br#"{"id":"a.b","name":"n","version":"1.0.0","api":1,"permissions":["cursors","textures"],"windows":[{"id":"w","title":"t","entry":"a.html"}]}"#,
            Path::new("/nonexistent"),
        )
        .unwrap();
        assert_eq!(m.privileged(), vec!["cursors".to_string()]);
        assert_eq!(m.deeper(), vec!["textures".to_string()]);
    }

    #[test]
    fn parse_example_manifest() {
        let m = parse(EXAMPLE.as_bytes(), &tmp()).unwrap();
        assert_eq!(m.id, "example.dps-card");
        assert_eq!(m.windows[0].place, Place::BesideMeter);
        assert_eq!(m.network, ["api.example.com"]);
    }

    #[test]
    fn rejects_bad_id() {
        for id in ["Bad_ID", "ab", &"a".repeat(49)] {
            let e = parse(&with(|v| v["id"] = id.into()), &tmp()).unwrap_err();
            assert!(e.contains("id"), "{e}");
        }
    }

    #[test]
    fn rejects_unknown_permission() {
        let e = parse(
            &with(|v| v["permissions"] = serde_json::json!(["fight", "telepathy"])),
            &tmp(),
        )
        .unwrap_err();
        assert!(e.contains("telepathy"), "{e}");
    }

    #[test]
    fn deeper_permission_valid_not_loadable() {
        let m = parse(
            &with(|v| v["permissions"] = serde_json::json!(["fight", "world"])),
            &tmp(),
        )
        .unwrap();
        assert_eq!(m.deeper(), ["world"]);
        let p = plugin(m);
        let j = to_page_json(std::slice::from_ref(&p));
        assert_eq!(j[0]["error"], "needs verification");
        assert_eq!(j[0]["permissions"], serde_json::json!(["fight", "world"]));
        assert!(!loadable(&p));
    }

    #[test]
    fn problems_lists_all() {
        let e = problems(
            &with(|v| {
                v["id"] = "Bad_ID".into();
                v["windows"] = windows(5);
            }),
            &tmp(),
        )
        .unwrap_err();
        assert_eq!(e.len(), 2, "{e:?}");
        assert!(e.iter().any(|l| l.contains("id")));
        assert!(
            e.iter().any(|l| l.contains("windows: 5 given, at most 4")),
            "{e:?}"
        );
    }

    #[test]
    fn rejects_bad_network() {
        for n in [
            "https://x.com",
            "x.com/path",
            "",
            "x.com:443",
            "*",
            "localhost",
            "LocalHost",
            "api",
            "*.com",
            "*.localhost",
            "x.localhost",
            "127.0.0.1",
            "192.168.1.1",
            "10.0.0.1",
            "1.2.3.4",
            "0x7f.1",
            "0x7f.0.0.0x1",
            "2130706433",
            "*.168.1.1",
            "[::1]",
            "::1",
            "router.local",
            "nas.lan",
            "x.home.arpa",
            "svc.internal",
        ] {
            assert!(
                parse(&with(|v| v["network"] = serde_json::json!([n])), &tmp()).is_err(),
                "{n}"
            );
        }
        for n in [
            "*.example.com",
            "api.example.com",
            "a.b.example.co.uk",
            "1.example.com",
            "x.123abc",
            "allowed.invalid",
            "*.csp.invalid",
        ] {
            assert!(
                parse(&with(|v| v["network"] = serde_json::json!([n])), &tmp()).is_ok(),
                "{n}"
            );
        }
    }

    #[test]
    fn rejects_window_count() {
        for n in [0, 5] {
            let e = parse(&with(|v| v["windows"] = windows(n)), &tmp()).unwrap_err();
            assert!(e.contains("windows"), "{e}");
        }
        assert!(parse(&with(|v| v["windows"] = windows(4)), &tmp()).is_ok());
    }

    #[test]
    fn rejects_duplicate_window_id() {
        let e = parse(&with(|v| v["windows"] = serde_json::json!([
            {"id": "a", "title": "t", "entry": "a.html"}, {"id": "a", "title": "u", "entry": "b.html"}])), &tmp()).unwrap_err();
        assert!(e.contains("twice"), "{e}");
    }

    #[test]
    fn rejects_entry_outside() {
        for entry in ["../x.html", "/x.html", "a/../../x.html", "_sdk/axidps.js"] {
            let b = with(|v| v["windows"][0]["entry"] = entry.into());
            assert!(parse(&b, &tmp()).is_err(), "{entry}");
        }
        assert!(
            parse(
                &with(|v| v["windows"][0]["entry"] = "ui/card.html".into()),
                &tmp()
            )
            .is_ok()
        );
    }

    #[test]
    fn rejects_sdk_folder() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("_sdk")).unwrap();
        let e = parse(EXAMPLE.as_bytes(), d.path()).unwrap_err();
        assert!(e.contains("_sdk"), "{e}");
    }

    #[test]
    fn rejects_huge_manifest() {
        let b = vec![b' '; 65 * 1024];
        let e = problems(&b, &tmp()).unwrap_err();
        assert_eq!(e.len(), 1);
    }

    #[test]
    fn unknown_icon_falls_back() {
        let m = parse(&with(|v| v["windows"][0]["icon"] = "rocket".into()), &tmp()).unwrap();
        assert_eq!(m.windows[0].icon, "plug");
    }

    #[test]
    fn api_3_listed_not_loaded() {
        let m = parse(&with(|v| v["api"] = 3.into()), &tmp()).unwrap();
        let p = plugin(m);
        assert_eq!(
            to_page_json(std::slice::from_ref(&p))[0]["error"],
            "needs a newer axidps"
        );
        assert!(!loadable(&p));
    }

    #[test]
    fn api_zero_is_a_manifest_error() {
        let e = problems(&with(|v| v["api"] = 0.into()), &tmp()).unwrap_err();
        assert_eq!(e, vec!["api: starts at 1".to_owned()]);
    }

    #[test]
    fn newer_api_with_other_errors_says_so_first() {
        let e = problems(
            &with(|v| {
                v["api"] = 3.into();
                v["id"] = "X".into();
            }),
            &tmp(),
        )
        .unwrap_err();
        assert_eq!(e[0], "needs a newer axidps");
        assert!(e.len() > 1);
        let e = problems(&with(|v| v["id"] = "X".into()), &tmp()).unwrap_err();
        assert!(e[0].starts_with("id:"));
    }

    #[test]
    fn reads_cursor_files() {
        let m = parse(&with(|v| v["cursors"] = serde_json::json!(["cursors/Cutlass Steel.cur", "b.PNG"])), &tmp()).unwrap();
        assert_eq!(m.cursors, ["cursors/Cutlass Steel.cur", "b.PNG"]);
        assert!(parse(EXAMPLE.as_bytes(), &tmp()).unwrap().cursors.is_empty(), "none unless listed");
        for (bad, why) in [
            (serde_json::json!(["../x.cur"]), "inside the plugin folder"),
            (serde_json::json!(["/x.cur"]), "inside the plugin folder"),
            (serde_json::json!(["a\\b.cur"]), "inside the plugin folder"),
            (serde_json::json!(["x.ico"]), ".cur or .png"),
            (serde_json::json!(["a.cur", "a.cur"]), "listed twice"),
            (serde_json::json!("a.cur"), "must be a list"),
        ] {
            let e = parse(&with(|v| v["cursors"] = bad.clone()), &tmp()).unwrap_err();
            assert!(e.starts_with("cursors") && e.contains(why), "{bad}: {e}");
        }
        let many: Vec<String> = (0..=MAX_CURSORS).map(|i| format!("c{i}.cur")).collect();
        let e = parse(&with(|v| v["cursors"] = serde_json::json!(many)), &tmp()).unwrap_err();
        assert!(e.contains(&format!("at most {MAX_CURSORS}")), "{e}");
    }

    fn theme_pack(v: &mut Value, api: u32) {
        v["api"] = api.into();
        v["windows"] = serde_json::json!([]);
        v["themes"] = serde_json::json!(["t.json"]);
    }

    #[test]
    fn theme_pack_has_no_windows() {
        let m = parse(&with(|v| theme_pack(v, 2)), &tmp()).unwrap();
        assert!(m.windows.is_empty());
        assert_eq!(m.themes, ["t.json"]);
        assert!(parse(EXAMPLE.as_bytes(), &tmp()).unwrap().themes.is_empty(), "none unless listed");
    }

    #[test]
    fn themes_need_api_2() {
        let e = parse(&with(|v| theme_pack(v, 1)), &tmp()).unwrap_err();
        assert!(e.contains("themes: a theme pack needs \"api\": 2"), "{e}");
        let e = parse(&with(|v| {
            v["api"] = 1.into();
            v["fonts"] = serde_json::json!(["f.ttf"]);
        }), &tmp()).unwrap_err();
        assert!(e.contains("fonts: a theme pack needs \"api\": 2"), "{e}");
    }

    #[test]
    fn fonts_rules() {
        let ok = parse(&with(|v| {
            theme_pack(v, 2);
            v["fonts"] = serde_json::json!(["fonts/a.woff2", "B.TTF"]);
        }), &tmp()).unwrap();
        assert_eq!(ok.fonts, ["fonts/a.woff2", "B.TTF"]);
        for (bad, why) in [
            (serde_json::json!(["f.otf"]), "\"f.otf\" must be a .woff2 or .ttf file"),
            (serde_json::json!(["../f.ttf"]), "inside the plugin folder"),
            (serde_json::json!(["a.ttf", "a.ttf"]), "listed twice"),
            (serde_json::json!(["a.ttf", "b.ttf", "c.ttf", "d.ttf", "e.ttf"]), "5 given, at most 4"),
        ] {
            let e = parse(&with(|v| {
                theme_pack(v, 2);
                v["fonts"] = bad.clone();
            }), &tmp()).unwrap_err();
            assert!(e.contains("fonts: ") && e.contains(why), "{bad}: {e}");
        }
        // Fonts alone don't make a pack.
        let e = parse(&with(|v| {
            v["api"] = 2.into();
            v["windows"] = serde_json::json!([]);
            v["fonts"] = serde_json::json!(["a.ttf"]);
        }), &tmp()).unwrap_err();
        assert!(e.contains("at least 1"), "{e}");
    }

    #[test]
    fn themes_rules() {
        let nine: Vec<String> = (0..9).map(|i| format!("t{i}.json")).collect();
        let e = parse(&with(|v| {
            theme_pack(v, 2);
            v["themes"] = serde_json::json!(nine);
        }), &tmp()).unwrap_err();
        assert!(e.contains("themes: 9 given, at most 8"), "{e}");
        for (bad, why) in [
            (serde_json::json!(["t.txt"]), "\"t.txt\" must be a .json file"),
            (serde_json::json!(["/t.json"]), "inside the plugin folder"),
            (serde_json::json!(["t.json", "t.json"]), "listed twice"),
        ] {
            let e = parse(&with(|v| {
                theme_pack(v, 2);
                v["themes"] = bad.clone();
            }), &tmp()).unwrap_err();
            assert!(e.contains("themes: ") && e.contains(why), "{bad}: {e}");
        }
    }

    #[test]
    fn api_2_loads() {
        assert!(crate::api_supported(2));
        assert!(!crate::api_supported(3));
    }

    #[test]
    fn a_cursor_pack_needs_no_window() {
        let pack = |v: &mut Value| {
            v["windows"] = serde_json::json!([]);
            v["cursors"] = serde_json::json!(["a.cur"]);
        };
        assert!(parse(&with(pack), &tmp()).unwrap().windows.is_empty());
        let e = parse(&with(|v| v["windows"] = serde_json::json!([])), &tmp()).unwrap_err();
        assert!(e.contains("at least 1"), "without cursors a window is still needed: {e}");
    }

    fn win_with(extra: &str) -> Vec<u8> {
        format!(r#"{{"id":"abc","name":"n","version":"1.0.0","api":1,"windows":[{{"id":"w","title":"t","entry":"a.html"{extra}}}]}}"#).into_bytes()
    }

    #[test]
    fn window_in_defaults_to_overlay() {
        let m = parse(&win_with(""), &tmp()).unwrap();
        assert_eq!(m.windows[0].shown, Shown::Overlay);
    }

    #[test]
    fn window_in_hub() {
        let m = parse(&win_with(r#","in":"hub""#), &tmp()).unwrap();
        assert_eq!(m.windows[0].shown, Shown::Hub);
        assert_eq!(Shown::Hub.as_str(), "hub");
    }

    #[test]
    fn window_popout_defaults_false() {
        assert!(!parse(&win_with(r#","in":"hub""#), &tmp()).unwrap().windows[0].popout);
    }

    #[test]
    fn window_popout_true() {
        assert!(parse(&win_with(r#","in":"hub","popout":true"#), &tmp()).unwrap().windows[0].popout);
    }

    #[test]
    fn window_popout_bad_is_error() {
        let e = parse(&win_with(r#","in":"hub","popout":"yes""#), &tmp()).unwrap_err();
        assert!(e.contains("windows[0].popout: must be true or false"), "{e}");
    }

    #[test]
    fn popup_true_parses() {
        let m = parse(&win_with(r#","popup":true"#), &tmp()).unwrap();
        assert!(m.windows[0].popup);
        assert!(!parse(&win_with(""), &tmp()).unwrap().windows[0].popup);
    }

    #[test]
    fn rows_parses_and_must_be_bool() {
        assert!(parse(&win_with(r#","rows":true"#), &tmp()).unwrap().windows[0].rows);
        assert!(!parse(&win_with(""), &tmp()).unwrap().windows[0].rows);
        let e = parse(&win_with(r#","rows":"yes""#), &tmp()).unwrap_err();
        assert!(e.contains("windows[0].rows: must be true or false"), "{e}");
    }

    #[test]
    fn wvw_parses_and_must_be_bool() {
        assert!(parse(&win_with(r#","wvw":true"#), &tmp()).unwrap().windows[0].wvw);
        assert!(!parse(&win_with(""), &tmp()).unwrap().windows[0].wvw);
        let e = parse(&win_with(r#","wvw":"yes""#), &tmp()).unwrap_err();
        assert!(e.contains("windows[0].wvw: must be true or false"), "{e}");
    }

    #[test]
    fn popup_must_be_bool() {
        let e = parse(&win_with(r#","popup":1"#), &tmp()).unwrap_err();
        assert!(e.contains("windows[0].popup: must be true or false"), "{e}");
    }

    #[test]
    fn popup_not_in_hub() {
        let e = parse(&win_with(r#","popup":true,"in":"hub""#), &tmp()).unwrap_err();
        assert!(e.contains("windows[0].popup: a hub page can't be a pop-up"), "{e}");
    }

    #[test]
    fn one_popup_only() {
        let m = r#"{"id":"abc","name":"n","version":"1.0.0","api":1,"windows":[
            {"id":"a","title":"t","entry":"a.html","popup":true},
            {"id":"b","title":"t","entry":"a.html","popup":true}]}"#;
        let e = parse(m.as_bytes(), &tmp()).unwrap_err();
        assert!(e.contains("windows: at most one pop-up window"), "{e}");
    }

    #[test]
    fn window_in_bad_is_error() {
        let e = parse(&win_with(r#","in":"panel""#), &tmp()).unwrap_err();
        assert!(e.contains(r#"windows[0].in: must be "overlay" or "hub""#), "{e}");
    }

    #[test]
    fn defaults_and_garbage() {
        let m = parse(br#"{"id":"abc","name":"n","version":"1.0.0","api":1,"windows":[{"id":"w","title":"t","entry":"a.html","place":"below-meter"}]}"#, &tmp()).unwrap();
        assert_eq!(m.windows[0].place, Place::BelowMeter);
        assert!(parse(b"[]", &tmp()).is_err());
        assert!(parse(b"nope", &tmp()).is_err());
        assert!(
            parse(&with(|v| v["version"] = "1.0".into()), &tmp())
                .unwrap_err()
                .contains("version")
        );
    }

    fn with_settings(s: Value) -> Result<Manifest, Vec<String>> {
        problems(&with(|v| v["windows"][0]["settings"] = s), &tmp())
    }

    #[test]
    fn settings_parse_and_fill_defaults() {
        let m = with_settings(serde_json::json!([
            {"key": "big", "type": "toggle", "label": "Large numbers"},
            {"key": "unit", "type": "choice", "label": "Units", "options": ["ms", "s"]},
            {"key": "rows", "type": "number", "label": "Rows", "min": 1, "max": 20}
        ]))
        .unwrap();
        let s = &m.windows[0].settings;
        assert_eq!(s[0]["default"], false);
        assert_eq!(s[1]["default"], "ms");
        assert_eq!(s[2]["default"], 1);
        assert_eq!(s[2]["step"], 1);
    }

    #[test]
    fn settings_absent_is_empty() {
        let m = parse(EXAMPLE.as_bytes(), &tmp()).unwrap();
        assert!(m.windows[0].settings.is_empty());
    }

    #[test]
    fn rejects_bad_settings() {
        use serde_json::json;
        let toggle = |k: &str| json!({"key": k, "type": "toggle", "label": "x"});
        let many: Vec<Value> = (0..17).map(|i| toggle(&format!("k{i}"))).collect();
        let opts13: Vec<String> = (0..13).map(|i| format!("o{i}")).collect();
        let cases = [
            json!("big"),
            json!(many),
            json!([toggle("Big")]),
            json!([toggle("a"), toggle("a")]),
            json!([{"key": "a", "type": "toggle", "label": ""}]),
            json!([{"key": "a", "type": "toggle", "label": "x".repeat(61)}]),
            json!([{"key": "a", "type": "text", "label": "x"}]),
            json!([{"key": "a", "label": "x"}]),
            json!([{"key": "a", "type": "choice", "label": "x", "options": []}]),
            json!([{"key": "a", "type": "choice", "label": "x", "options": opts13}]),
            json!([{"key": "a", "type": "choice", "label": "x", "options": ["o".repeat(41)]}]),
            json!([{"key": "a", "type": "choice", "label": "x", "options": ["a"], "default": "b"}]),
            json!([{"key": "a", "type": "toggle", "label": "x", "default": "yes"}]),
            json!([{"key": "a", "type": "number", "label": "x", "min": 5, "max": 1}]),
            json!([{"key": "a", "type": "number", "label": "x", "min": 1, "max": 5, "default": 9}]),
            json!([{"key": "a", "type": "number", "label": "x", "min": 1, "max": 5, "step": 0}]),
        ];
        for (n, c) in cases.into_iter().enumerate() {
            let e = with_settings(c).expect_err(&format!("case {n} should fail"));
            assert!(
                e.iter().any(|p| p.contains("windows[0].settings")),
                "case {n}: {e:?}"
            );
        }
    }

    #[test]
    fn page_json_has_settings() {
        let m = with_settings(serde_json::json!([{"key": "big", "type": "toggle", "label": "Big"}]))
            .unwrap();
        let j = to_page_json(std::slice::from_ref(&plugin(m)));
        assert_eq!(j[0]["windows"][0]["settings"][0]["key"], "big");
    }
}
