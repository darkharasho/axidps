//! axidps overlay host: Servo renders the in-game UI page offscreen and publishes frames to the
//! game through a shared file (`axidps-overlay` in the shared folder: `/dev/shm/axidps-<uid>` on
//! Linux, see `axidps_protocol::shared`), which the DLL (feature `overlay`, `src/overlay.rs`)
//! maps (as `Z:\dev\shm\axidps-<uid>\axidps-overlay` under Proton), uploads to a texture and draws over the game. Mouse input
//! comes back through a ring in the same file. Live numbers come from core's
//! `axidps-live.json` beside it, pushed into the page as `axidps.update(json)`.
//!
//! Shared layout v3: `crates/axidps-overlay-shm` (shared with the DLL). The page gives each
//! window its own spot in a 2048x2048 atlas and reports them with
//! `console.log("axidps:<token>:" + JSON)`; only those rects are read back and published, with a window
//! table the DLL draws from. Layout and page settings persist in `~/.config/axidps/ui.json`.
//! While the DLL heartbeat is stale (no game) nothing is painted.

mod addons;
mod atlas;
mod files;
mod gc;
use axidps_plugins::manifest::Manifest;
mod github;
mod gw2api;
mod layers;
mod mythemes;
mod publish;
mod notify;
mod scheme;
mod outline;
mod readback;
mod store;
mod textures;
mod world;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering, fence};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, anyhow};
use servo::{
    ConsoleLogLevel, DeviceIntRect, DeviceIntSize, DevicePoint, EventLoopWaker, InputEvent,
    LoadStatus, MouseButton, MouseButtonAction, MouseButtonEvent, MouseMoveEvent,
    OffscreenRenderingContext, RenderingContext, Servo, ServoBuilder, ServoDelegate, ServoError,
    SoftwareRenderingContext, WebView, WebViewBuilder, WebViewDelegate, WheelDelta, WheelEvent,
    WheelMode, WindowRenderingContext,
};
use url::Url;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
#[cfg(target_os = "linux")]
use winit::platform::wayland::WindowAttributesExtWayland;
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{Window, WindowId};

use axidps_protocol::v2::RingHost;
use axidps_overlay_shm::{self as fmt, Input, Rect, Table, Window as ShmWindow};
use readback::{Pixels, Readback};

/// No game frame for this long: stop painting.
const DLL_STALE: Duration = Duration::from_secs(5);

struct Shm {
    map: memmap2::MmapMut,
    /// The window table last published: the one the DLL aims clicks with.
    published: Option<Table>,
}

impl Shm {
    fn create(path: &std::path::Path) -> anyhow::Result<Self> {
        let f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .with_context(|| format!("open {}", path.display()))?;
        // Never shrink: the game may have the file mapped, and reading a page past the end of a
        // shrunk file faults inside the game.
        if f.metadata()?.len() < fmt::FILE_LEN as u64 {
            f.set_len(fmt::FILE_LEN as u64)?;
        }
        let mut map = unsafe { memmap2::MmapMut::map_mut(&f)? };
        map[4..8].copy_from_slice(&fmt::VERSION.to_le_bytes());
        map[8..12].copy_from_slice(&fmt::MAX_W.to_le_bytes());
        map[12..16].copy_from_slice(&fmt::MAX_H.to_le_bytes());
        // Magic last: the DLL maps only a complete header.
        map[0..4].copy_from_slice(&fmt::MAGIC.to_le_bytes());
        Ok(Shm {
            map,
            published: None,
        })
    }

    fn atomic(&self, off: usize) -> &AtomicU64 {
        // Safety: 8-aligned offset inside a page-aligned shared mapping that lives as long as self.
        unsafe { &*(self.map.as_ptr().add(off) as *const AtomicU64) }
    }

    fn u32_at(&self, off: usize) -> u32 {
        u32::from_le_bytes(self.map[off..off + 4].try_into().unwrap())
    }

    fn put_u32(&mut self, off: usize, v: u32) {
        self.map[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    /// Next input entry from the DLL, if any.
    fn pop_input(&self) -> Option<Input> {
        let w = self.atomic(fmt::IN_WRITE_OFF).load(Ordering::Acquire);
        let r = self.atomic(fmt::IN_READ_OFF).load(Ordering::Relaxed);
        if r >= w {
            return None;
        }
        let o = fmt::ring_slot(r);
        let e = Input::decode(&self.map[o..o + fmt::INPUT_LEN]);
        self.atomic(fmt::IN_READ_OFF)
            .store(r + 1, Ordering::Release);
        Some(e)
    }

    /// Publish the windows' pixels (one image per window of `table`) at their atlas rects in
    /// the next buffer, with the table. A window whose pixels and rect match the frame published
    /// just before gets `FLAG_SAME`; when that is every window and the table is the same too,
    /// nothing is published (returns false) and the DLL has nothing to copy.
    fn publish(
        &mut self,
        table: &Table,
        images: &[Option<Pixels>],
        paint_us: u32,
        read_us: u32,
    ) -> bool {
        let seq = self.atomic(fmt::SEQ_OFF).load(Ordering::Relaxed) + 1;
        let b = (seq & 1) as usize;
        let base = fmt::FRAME_OFF + b * fmt::FRAME_LEN;
        // The frame before this one is in the other buffer.
        let prev_base = fmt::FRAME_OFF + (b ^ 1) * fmt::FRAME_LEN;
        let stride = fmt::MAX_W as usize * 4;
        let mut out = Table {
            edit_seq: table.edit_seq,
            flags: table.flags,
            snap_gap: table.snap_gap,
            windows: Vec::new(),
        };
        // The world sprite sheet only goes to a DLL that draws it as sprites: an older one would
        // put it on screen as a window.
        let world_ok = self.u32_at(fmt::DLL_CAPS_OFF) & fmt::CAP_WORLD != 0;
        let mut srcs = Vec::new();
        for (win, img) in table.windows.iter().zip(images) {
            let Some(img) = img else { continue };
            if win.flags & fmt::FLAG_WORLD != 0 && !world_ok {
                continue;
            }
            let r = win.atlas;
            let (w, h) = (
                img.w.min(r.w.max(0) as usize),
                img.h.min(r.h.max(0) as usize),
            );
            let mut win = *win;
            win.atlas = Rect::new(r.x, r.y, w as i32, h as i32);
            win.flags &= !fmt::FLAG_SAME;
            out.windows.push(win);
            srcs.push(img);
        }
        let prev = self.published.as_ref();
        let mut all_same = prev == Some(&out);
        let mut same = vec![false; out.windows.len()];
        for (i, (win, img)) in out.windows.iter().zip(&srcs).enumerate() {
            let r = win.atlas;
            let placed = prev
                .and_then(|p| p.windows.get(i))
                .is_some_and(|pw| pw.name == win.name && pw.atlas == r);
            let (w, h) = (r.w as usize, r.h as usize);
            same[i] = placed
                && (0..h).all(|row| {
                    let d = prev_base + (r.y as usize + row) * stride + r.x as usize * 4;
                    self.map[d..d + w * 4] == *img.row(row, w * 4)
                });
            all_same &= same[i];
        }
        if all_same {
            return false;
        }
        // Say which frame is being written before touching its buffer, so a DLL copying the
        // frame two before it from the same buffer sees the overlap (`fmt::frame_torn`).
        self.atomic(fmt::WRITING_OFF).store(seq, Ordering::Relaxed);
        fence(Ordering::Release);
        let mut flagged = out.clone();
        for ((win, img), &s) in flagged.windows.iter_mut().zip(&srcs).zip(&same) {
            if s {
                win.flags |= fmt::FLAG_SAME;
            }
            let r = win.atlas;
            let (w, h) = (r.w as usize, r.h as usize);
            for row in 0..h {
                let d = base + (r.y as usize + row) * stride + r.x as usize * 4;
                self.map[d..d + w * 4].copy_from_slice(img.row(row, w * 4));
            }
        }
        flagged.write(&mut self.map, b);
        self.put_u32(fmt::PAINT_US_OFF, paint_us);
        self.put_u32(fmt::READ_US_OFF, read_us);
        self.atomic(fmt::SEQ_OFF).store(seq, Ordering::Release);
        // Kept without FLAG_SAME, to compare the next frame's table with.
        self.published = Some(out);
        true
    }
}

/// Servo's wheel delta, in pixels, for `notches` from the DLL (WM_MOUSEWHEEL / 120: positive is
/// the wheel turned away from the player). Servo uses the same sign as Windows: positive scrolls up.
fn wheel_delta_y(notches: f32) -> f64 {
    f64::from(notches) * 76.0
}

/// The page call for an input from the DLL that isn't a pointer event (those go to Servo).
fn input_js(i: &fmt::Input) -> Option<String> {
    let name = || serde_json::to_string(i.name()).unwrap_or_default();
    Some(match i.kind {
        fmt::kind::MOVED => format!("axidps.moved({}, {}, {})", name(), i.x, i.y),
        fmt::kind::DRAG => {
            let (gx, gy) = fmt::unpack_grab(i.button);
            format!("axidps.dragging({}, {}, {}, {gx}, {gy})", name(), i.x, i.y)
        }
        fmt::kind::PULL => format!("axidps.pull({}, {}, {})", name(), i.x, i.y),
        fmt::kind::PULL_END => format!("axidps.pullEnd({}, {}, {})", name(), i.x, i.y),
        fmt::kind::DISMISS => "axidps.dismiss()".into(),
        fmt::kind::HUB => "axidps.hub()".into(),
        fmt::kind::KEY => format!("axidps.key({})", name()),
        fmt::kind::HOTKEY => {
            let k = axidps_plugins::hotkey::name(i.button)?;
            format!("axidps.hotkey({})", serde_json::to_string(&k).ok()?)
        }
        fmt::kind::HOTKEY_SET => {
            let k = axidps_plugins::hotkey::name(i.button);
            format!("axidps.hotkeySet({})", serde_json::to_string(&k).ok()?)
        }
        fmt::kind::LEGACY_POS => format!("axidps.legacy({}, {})", i.x, i.y),
        _ => return None,
    })
}

/// The page's hotkeys (`{"keys": ["Ctrl+Shift+K", ...], "pass": ["F", ...], "capture": bool}`)
/// as the DLL reads them: names axidps doesn't know are dropped; a key also in `pass` carries
/// `HK_PASS` (the game gets it too).
fn hotkeys_of(v: &serde_json::Value) -> fmt::Hotkeys {
    let names = |k: &str| {
        v.get(k)
            .and_then(|k| k.as_array())
            .into_iter()
            .flatten()
            .filter_map(|k| axidps_plugins::hotkey::parse(k.as_str()?))
            .collect::<Vec<u32>>()
    };
    let pass = names("pass");
    let mut keys: Vec<u32> = names("keys")
        .into_iter()
        .map(|w| if pass.contains(&w) { w | fmt::HK_PASS } else { w })
        .collect();
    keys.sort_unstable();
    keys.dedup();
    keys.truncate(fmt::MAX_HOTKEYS);
    fmt::Hotkeys {
        keys,
        capture: v.get("capture").and_then(|c| c.as_bool()) == Some(true),
    }
}

/// The hotkeys to write for a DLL with capabilities `caps`: one without `CAP_PASS_THROUGH`
/// compares whole words, so `HK_PASS` comes off (the key is then swallowed, as before).
fn hotkeys_for_dll(h: &fmt::Hotkeys, caps: u32) -> fmt::Hotkeys {
    if caps & fmt::CAP_PASS_THROUGH != 0 {
        return h.clone();
    }
    fmt::Hotkeys {
        keys: h.keys.iter().map(|w| w & !fmt::HK_PASS).collect(),
        capture: h.capture,
    }
}

/// axidps's own keys from the page (`{"hub": "Shift+Alt+M", "hide": "", "edit": "F7"}`): a key
/// name each, "" (or one axidps doesn't know) for none.
/// The folder in pasted text, for the hub's log folder: one absolute path (quotes around it, as
/// Windows' Copy as path adds, are dropped).
fn log_dir_of(text: Option<&str>) -> Result<std::path::PathBuf, &'static str> {
    let t = text.unwrap_or("").trim();
    let t = t.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or(t).trim();
    if t.is_empty() {
        return Err("The clipboard has no folder in it. Copy the folder's path first.");
    }
    if t.contains('\n') {
        return Err("Copy just one folder's path.");
    }
    let p = std::path::PathBuf::from(t);
    if !p.is_absolute() {
        return Err("That isn't a full folder path. Copy the whole path, from the drive or /.");
    }
    Ok(p)
}

/// The AxiDPS community Discord (the AxiApps server), opened from Software update.
const DISCORD_INVITE: &str = "https://discord.gg/UjzMXMGXEg";

/// Where the GitHub sign-in code is typed (the Publish sheet's Copy code and open GitHub).
const GITHUB_DEVICE: &str = "https://github.com/login/device";

/// Shows `dir` in the file manager, or opens a link in the browser (Explorer, or whatever
/// `xdg-open` picks); false when it couldn't be started.
fn open_external(dir: impl AsRef<std::ffi::OsStr>) -> bool {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(if cfg!(windows) { "explorer.exe" } else { "xdg-open" });
    cmd.arg(dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // Reaped on a thread, so it doesn't stay a zombie for the host's life.
    cmd.spawn()
        .map(|mut c| {
            let _ = std::thread::Builder::new().name("open-folder".into()).spawn(move || c.wait());
        })
        .is_ok()
}

fn own_keys_of(v: &serde_json::Value) -> fmt::OwnKeys {
    let k = |f: &str| {
        v.get(f)
            .and_then(|x| x.as_str())
            .and_then(axidps_plugins::hotkey::parse)
            .unwrap_or(0)
    };
    fmt::OwnKeys { hub: k("hub"), hide: k("hide"), edit: k("edit") }
}

/// The page's window report: `{"windows":[{name, ax, ay, w, h, sx, sy, drag:[x,y,w,h], flags,
/// r (corner radius), blur (0-3)}],
/// "edit_seq": n, "hide_zones": bool, "text_focus": bool, "snap_gap": px (optional)}`.
fn parse_windows(v: &serde_json::Value) -> Option<Table> {
    let i = |o: &serde_json::Value, k: &str| o.get(k).and_then(|x| x.as_i64()).map(|x| x as i32);
    let list = v.get("windows")?.as_array()?;
    let mut windows = Vec::new();
    for o in list.iter().take(fmt::MAX_WINDOWS) {
        let d: Vec<i32> = o
            .get("drag")
            .and_then(|d| d.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_i64())
                    .map(|x| x as i32)
                    .collect()
            })
            .unwrap_or_default();
        let mut w = ShmWindow {
            atlas: Rect::new(i(o, "ax")?, i(o, "ay")?, i(o, "w")?, i(o, "h")?),
            sx: i(o, "sx")?,
            sy: i(o, "sy")?,
            drag: if d.len() == 4 {
                Rect::new(d[0], d[1], d[2], d[3])
            } else {
                Rect::default()
            },
            flags: i(o, "flags").unwrap_or(0) as u32,
            radius: i(o, "r").unwrap_or(0).clamp(0, 255) as u8,
            blur: i(o, "blur").unwrap_or(0).clamp(0, 3) as u8,
            ..Default::default()
        };
        w.set_name(o.get("name")?.as_str()?);
        if fmt::clip_to_atlas(w.atlas).is_some() {
            windows.push(w);
        }
    }
    let on = |k: &str| v.get(k).and_then(|x| x.as_bool()) == Some(true);
    let mut flags = 0;
    if on("hide_zones") {
        flags |= fmt::TABLE_HIDE_ZONES;
    }
    if on("text_focus") {
        flags |= fmt::TABLE_TEXT_FOCUS;
    }
    // Click-through: the keys to hold to use the windows, like "alt+shift". Absent or "": off.
    for k in v.get("click_keys").and_then(|x| x.as_str()).unwrap_or("").split('+') {
        flags |= match k {
            "alt" => fmt::TABLE_CLICK_ALT,
            "ctrl" => fmt::TABLE_CLICK_CTRL,
            "shift" => fmt::TABLE_CLICK_SHIFT,
            _ => 0,
        };
    }
    // The gap between snapped windows: absent leaves the DLL's default.
    let snap_gap = i(v, "snap_gap").map(|g| g.clamp(0, fmt::MAX_SNAP_GAP) as u32);
    if snap_gap.is_some() {
        flags |= fmt::TABLE_SNAP_GAP;
    }
    Some(Table {
        edit_seq: i(v, "edit_seq").unwrap_or(0) as u32,
        flags,
        snap_gap: snap_gap.unwrap_or(0),
        windows,
    })
}

/// Where a pointer event at atlas point `(x, y)` belongs now. The DLL turns a screen point into
/// an atlas point with the table it last read (`published`); when the page has laid its windows
/// out again since (a plugin frame resized, moving every window after it), the same atlas point is
/// in another window. So: the window that holds the point in `published`, and the same spot of
/// that window in the page's `latest` report. A point in no window, or in one the page no longer
/// has, passes through unchanged.
fn remap(x: f32, y: f32, published: Option<&Table>, latest: Option<&Table>) -> (f32, f32) {
    let (Some(published), Some(latest)) = (published, latest) else {
        return (x, y);
    };
    let inside = |r: Rect| {
        x >= r.x as f32 && x < (r.x + r.w) as f32 && y >= r.y as f32 && y < (r.y + r.h) as f32
    };
    let Some(was) = published.windows.iter().find(|w| inside(w.atlas)) else {
        return (x, y);
    };
    let Some(now) = latest.windows.iter().find(|w| w.name() == was.name()) else {
        return (x, y);
    };
    (
        x - was.atlas.x as f32 + now.atlas.x as f32,
        y - was.atlas.y as f32 + now.atlas.y as f32,
    )
}

/// The page call with the game's frame rate, ping and server tick rate (0 = unknown).
fn perf_call(p: &fmt::Perf) -> String {
    format!(
        "window.axidps && window.axidps.perf && window.axidps.perf({{\"fps\":{},\"ping\":{},\"tick_rate\":{}}})",
        p.fps, p.ping_ms, p.tick_rate
    )
}

/// The page call with the addon clashes (`axidps.clash({on, off, can})`): `on` the addons
/// stopping one of ours, `off` those the DLL turns off at the next start, `can` whether this DLL
/// can (`CAP_ADDON_OFF`).
fn clash_call(word: u32, caps: u32) -> String {
    let all = fmt::CLASH_CTA | fmt::CLASH_PLAYER_OUTLINE;
    format!(
        "window.axidps && window.axidps.clash && window.axidps.clash({{\"on\":{},\"off\":{},\"can\":{}}})",
        word & all,
        (word >> fmt::CLASH_OFF_SHIFT) & all,
        caps & fmt::CAP_ADDON_OFF != 0
    )
}

/// The page call with the player's pose (`axidps.pose({map, avatar, camera, map_open})`), for
/// plugins with `position`. Mumble's metres and axes.
fn pose_call(p: &fmt::Pose, map_open: bool) -> String {
    let v = |a: [f32; 3]| serde_json::json!([a[0], a[1], a[2]]);
    let j = serde_json::json!({
        "map": p.map_id,
        "avatar": {"pos": v(p.avatar), "front": v(p.avatar_front)},
        "camera": {"pos": v(p.cam), "front": v(p.cam_front), "fov": p.fov},
        "map_open": map_open,
    });
    format!("window.axidps && window.axidps.pose && window.axidps.pose({j})")
}

/// The page call with what the game is doing (`axidps.game({map, type, mode, in_world,
/// map_open, typing, combat, mount, ui_size, ui_scale, screen, character, shard})`), for plugins
/// with `game`. No positions. `type`, `mode` and `mount` are null from an older DLL, `map`
/// before the first pose; `ui_size` and `ui_scale` before the link was read; `screen` ({w, h},
/// the game's backbuffer in pixels) before the first frame. `character` and `shard` (your own,
/// from `who`) are null before the DLL has reported them.
fn game_call(
    g: Option<fmt::GameState>,
    map: Option<u32>,
    ui: &fmt::GameUi,
    screen: (u32, u32),
    who: Option<&fmt::Identity>,
) -> String {
    let bit = |b: u32| ui.known && ui.ui_state & b != 0;
    let scale = (f64::from(fmt::ui_scale(ui)) * 100.0).round() / 100.0;
    let j = serde_json::json!({
        "map": map,
        "type": g.map(|g| g.map_type),
        "mode": g.map(|g| fmt::game_mode(g.map_type.into())),
        "in_world": g.map_or(ui.known, |g| g.in_world),
        "map_open": bit(1),
        "typing": bit(1 << 5),
        "combat": bit(1 << 6),
        "mount": g.map(|g| g.mount),
        "ui_size": ui.known.then(|| fmt::ui_size_name(ui.uisz)),
        "ui_scale": ui.known.then_some(scale),
        "screen": (screen.0 > 0 && screen.1 > 0).then(|| serde_json::json!({"w": screen.0, "h": screen.1})),
        "character": who.map(|w| &w.name),
        "shard": who.map(|w| w.shard),
    });
    format!("window.axidps && window.axidps.game && window.axidps.game({j})")
}

/// The identity block, read twice: `Some` only when the DLL reports `CAP_IDENTITY` and both
/// reads agree (so never a mix of two names while it is rewritten).
fn identity_of(b: &[u8], caps: u32) -> Option<fmt::Identity> {
    if caps & fmt::CAP_IDENTITY == 0 {
        return None;
    }
    let first = fmt::Identity::read(b)?;
    (fmt::Identity::read(b).as_ref() == Some(&first)).then_some(first)
}

/// Keeps the last identity read: a torn or missing read does not clear it.
fn keep_identity(last: &mut Option<fmt::Identity>, now: Option<fmt::Identity>) {
    if now.is_some() {
        *last = now;
    }
}

/// The player's build for the page, in GW2 API v2 names, or null without a character.
/// Positional lists (traits, skill slots) keep null for an empty place; upgrades and infusions
/// list only what is slotted.
fn build_json(b: Option<&fmt::build::Build>) -> serde_json::Value {
    use fmt::build::*;
    use serde_json::{Value, json};
    let Some(b) = b else { return Value::Null };
    let id = |v: u32| if v == 0 { Value::Null } else { json!(v) };
    let ids = |vs: &[u32]| Value::Array(vs.iter().map(|&v| id(v)).collect());
    let some = |vs: &[u32]| vs.iter().filter(|&&v| v != 0).copied().collect::<Vec<_>>();
    let specs: Vec<Value> = b.specializations.iter()
        .map(|s| json!({"id": id(s.id.into()), "traits": ids(&s.traits.map(u32::from))}))
        .collect();
    let k = &b.skills;
    let equipment: Vec<Value> = b.equipment().iter()
        .filter(|e| e.item != 0)
        .filter_map(|e| Some(json!({"slot": slot::name(e.slot)?, "id": e.item, "stats": id(e.stats),
            "upgrades": some(&e.upgrades), "infusions": some(&e.infusions)})))
        .collect();
    let weapon_set = match b.weapon_set {
        WEAPON_SET_A => json!("A"),
        WEAPON_SET_B => json!("B"),
        WEAPON_SET_AQUATIC_A => json!("AquaticA"),
        WEAPON_SET_AQUATIC_B => json!("AquaticB"),
        _ => Value::Null,
    };
    json!({
        "profession": profession_name(b.profession),
        "specializations": specs,
        "skills": {"heal": id(k.heal), "utilities": ids(&k.utilities), "elite": id(k.elite),
            "weapon": ids(&k.weapon), "profession": ids(&k.profession)},
        "weaponSet": weapon_set,
        "underwater": b.underwater,
        "equipment": equipment,
    })
}

/// The page call with the player's build (`axidps.build(build | null)`), for plugins with `build`.
fn build_call(b: Option<&fmt::build::Build>) -> String {
    format!("window.axidps && window.axidps.build && window.axidps.build({})", build_json(b))
}

/// The pose in the shared file, if two reads in a row agree (the DLL writes it at any time).
fn read_pose(map: &[u8]) -> Option<fmt::Pose> {
    let a = fmt::Pose::read(map)?;
    (fmt::Pose::read(map) == Some(a)).then_some(a)
}

/// The page call that tells it where the game's UI is: `axidps.gameui([{id, label, x, y, w,
/// h}])`, or an empty list when that isn't known.
fn gameui_call(ui: &fmt::GameUi, screen: (u32, u32)) -> String {
    let zones: Vec<serde_json::Value> = fmt::zones(ui, (screen.0 as i32, screen.1 as i32))
        .iter()
        .map(|z| {
            serde_json::json!({"id": z.id, "label": z.label, "x": z.rect.x, "y": z.rect.y,
                "w": z.rect.w, "h": z.rect.h})
        })
        .collect();
    format!("axidps.gameui({})", serde_json::Value::Array(zones))
}

/// The plugin folders and what the last scan of them found.
struct PluginHost {
    bundled: PathBuf,
    /// The player's plugin folder; none without a config folder (never the working directory).
    user: Option<PathBuf>,
    state: Arc<scheme::PluginState>,
    /// Developer mode as read at start (switching it restarts the host).
    dev: bool,
    /// The plugin store; none without a config folder or player plugin folder.
    store: Option<store::Store>,
}

impl PluginHost {
    /// Scan both folders, print the scan's log lines, refresh what the scheme handler serves and
    /// what the network backstop allows, and return the call that gives the page the list.
    fn scan(&self) -> String {
        // No player folder: an empty path, which lists nothing (as `axidps plugin preview` does).
        let user = self.user.as_deref().unwrap_or(std::path::Path::new(""));
        let ctx = self.store.as_ref().map_or_else(
            axidps_plugins::trust::Ctx::none,
            |s| s.ctx(self.dev),
        );
        let (plugins, log) = axidps_plugins::scan::scan_trusted(&self.bundled, user, &ctx);
        for line in log {
            println!("{line}");
        }
        self.state.set(&plugins);
        let on = self.state.enabled_plugins();
        let fonts = axidps_plugins::scan::pack_fonts(&on);
        // A pack that's off brings no themes to the page.
        let mut listed = plugins;
        for p in &mut listed {
            if !on.iter().any(|e| e.dir == p.dir) {
                p.themes.clear();
            }
        }
        format!(
            "axidps.plugins({});axidps.packFonts({})",
            axidps_plugins::scan::to_page_json(&listed),
            serde_json::Value::Array(fonts)
        )
    }
}

/// `id` if it looks like a plugin id (safe in a log line or a page call), else "?".
fn log_id(id: &str) -> &str {
    if !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    {
        id
    } else {
        "?"
    }
}

/// A plugin's own log line, one line of at most 500 characters.
fn plugin_log_line(id: &str, msg: &str) -> String {
    format!(
        "plugin {}: {}",
        log_id(id),
        axidps_plugins::logline::clean(msg)
    )
}

/// Developer mode's view of the player plugin folder: which plugins changed, and whether a
/// manifest did (then the list must be rescanned before the frames reload).
struct DevWatch {
    dir: PathBuf,
    watcher: axidps_plugins::watch::Watcher,
    /// Each plugin id's manifest bytes, as last seen.
    manifests: std::collections::HashMap<String, Option<Vec<u8>>>,
}

impl DevWatch {
    fn new(dir: PathBuf) -> Self {
        let mut w = DevWatch {
            dir,
            watcher: axidps_plugins::watch::Watcher::new(),
            manifests: Default::default(),
        };
        // The baseline: the first snapshot reports nothing.
        let snap = axidps_plugins::watch::Snapshot::take(&w.dir);
        for id in snap
            .plugins
            .values()
            .map(|p| p.id.clone())
            .collect::<Vec<_>>()
        {
            let m = w.manifest(&snap, &id);
            w.manifests.insert(id, m);
        }
        w.watcher.tick(Instant::now(), snap);
        w
    }

    /// The manifest bytes of the folder(s) holding plugin `id` (the first, by folder name).
    fn manifest(&self, snap: &axidps_plugins::watch::Snapshot, id: &str) -> Option<Vec<u8>> {
        let (folder, _) = snap.plugins.iter().find(|(_, p)| p.id == id)?;
        // Capped, and never a FIFO or device (this runs on the main thread at start).
        let path = self.dir.join(folder).join(axidps_plugins::MANIFEST_FILE);
        axidps_plugins::scan::read_manifest(&path).ok()
    }

    /// One poll: the plugins whose files changed and then stayed still, each with whether its
    /// manifest changed.
    fn poll(&mut self) -> Vec<(String, bool)> {
        let snap = axidps_plugins::watch::Snapshot::take(&self.dir);
        let ids = self.watcher.tick(Instant::now(), snap.clone());
        ids.into_iter()
            .map(|id| {
                let m = self.manifest(&snap, &id);
                let changed = self.manifests.get(&id) != Some(&m);
                self.manifests.insert(id.clone(), m);
                (id, changed)
            })
            .collect()
    }

    /// Poll every 250 ms on a thread of its own; send what changed and wake the event loop.
    fn spawn(mut self, tx: mpsc::Sender<(String, bool)>, waker: Waker) {
        std::thread::Builder::new()
            .name("plugin-watch".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_millis(250));
                    let changed = self.poll();
                    if changed.is_empty() {
                        continue;
                    }
                    for c in changed {
                        if tx.send(c).is_err() {
                            return;
                        }
                    }
                    waker.wake();
                }
            })
            .expect("spawn the plugin watcher");
    }
}

/// End the process at once with `code`, skipping Servo's teardown (it segfaults in a
/// constellation thread). `_exit`, not `process::exit`: the atexit handlers run SpiderMonkey's
/// static destructors, whose MutexImpl teardown segfaults (core dump on every game close).
fn exit_now(code: i32) -> ! {
    use std::io::Write;
    let _ = std::io::stdout().flush();
    unsafe extern "C" {
        fn _exit(code: i32) -> !;
    }
    // SAFETY: ends the process at once; nothing after this needs to run.
    unsafe { _exit(code) }
}

#[derive(Default)]
struct Delegate {
    /// The per-run token every page -> host console message must carry (`axidps:<token>:`).
    token: String,
    /// An untokened `axidps:` message was seen and logged.
    forged_logged: Cell<bool>,
    /// The page asked for a rescan of the plugin folders (`{"plugins":"scan"}`).
    rescan: Cell<bool>,
    state: Arc<scheme::PluginState>,
    frame_ready: Cell<bool>,
    loaded: Cell<bool>,
    /// Untokened warnings and errors (the page's own, or any plugin frame's: they share the
    /// console) printed as `page: ...`: capped and rate-limited so a frame can't flood the log.
    page_lines: RefCell<Option<axidps_plugins::logline::Gate>>,
    /// The page's latest window report.
    table: RefCell<Option<Table>>,
    /// A layout/settings payload to persist.
    save: RefCell<Option<String>>,
    /// The page switched developer mode (`{"dev": bool}`).
    dev: Cell<Option<bool>>,
    /// The page switched the developer-tools server (`{"devtools": bool}`).
    devtools: Cell<Option<bool>>,
    /// The trail clear radius from the latest save (`trailClear` in the saved settings).
    trail_clear: Cell<Option<f32>>,
    /// The merged texture styling rules of plugins granted `textures` (`{"textures": [...]}`).
    textures: RefCell<Option<Vec<axidps_overlay_shm::texstyle::Rule>>>,
    /// The world markers of plugins granted `world`, resolved by the page (`{"world": [...]}`).
    world: RefCell<Option<Vec<axidps_overlay_shm::world::Marker>>>,
    /// Store requests (`{"store": ...}`), for the store.
    store: RefCell<Vec<serde_json::Value>>,
    /// The character outline's settings (`{"outline": {...} | null}`).
    outline: RefCell<Option<axidps_overlay_shm::outline::Settings>>,
    /// Messages from the Cursors plugin (`{"cursors": {...}}`), for `axidps_cursors::host`.
    cursors: RefCell<Vec<serde_json::Value>>,
    /// The clashing addons the player wants off at the next start (`{"clashOff": bits}`).
    clash_off: Cell<Option<u32>>,
    /// The hub's arcdps and plugin switch asks (`{"addons": ...}`).
    addons: RefCell<Vec<addons::Ask>>,
    /// The plugin hotkeys to watch for (`{"hotkeys": {"keys": [names], "capture": bool}}`).
    hotkeys: RefCell<Option<fmt::Hotkeys>>,
    /// axidps's own keys (`{"ownKeys": {"hub", "hide", "edit"}}`).
    own_keys: Cell<Option<fmt::OwnKeys>>,
    /// Plugin sounds to play (`{"sound": {"plugin", "name", "volume"}}`): (plugin, name, volume).
    sounds: RefCell<Vec<(String, String, u32)>>,
    /// Plugin copies to the clipboard (`{"clipboard": {"n", "text"}}`): (n, text).
    copies: RefCell<Vec<(u64, String)>>,
    /// The GW2 API keys page's asks and plugins' token asks (`{"gw2api": ...}`).
    gw2: RefCell<Vec<serde_json::Value>>,
    /// Plugins' file asks (`{"files": ...}`).
    files: RefCell<Vec<serde_json::Value>>,
    /// Plugins' world layer messages (`{"layer": ...}`), in order.
    layers: RefCell<LayerQueue>,
    /// The hub's Paste folder for the log folder (`{"logDir": "paste"}`).
    log_dir_paste: Cell<bool>,
    /// The hub's Choose folder (`{"logDir": "choose", "from": path}`): where the picker starts.
    log_dir_choose: RefCell<Option<String>>,
    /// The hub's Open folder (`{"logDirOpen": path}`): the log folder to show in the file manager.
    log_dir_open: RefCell<Option<String>>,
    /// Software update's Discord row (`{"openDiscord": true}`): our Discord invite in the browser.
    /// The page never names the link; the host opens only [`DISCORD_INVITE`].
    open_discord: Cell<bool>,
    /// Options > Profiles' Export: a profile code to put on the clipboard (`{"copyText": code}`).
    copy_text: RefCell<Option<String>>,
    /// Options > Profiles' Import (`{"profilePaste": true}`): the clipboard's text goes to the page.
    profile_paste: Cell<bool>,
    /// The hub's My themes asks (`{"myTheme": "list" | {"save": file} | {"remove": id}}`).
    my_theme: RefCell<Vec<serde_json::Value>>,
    /// The theme editor's save dialog (`{"themeFile": {"save": file}}`).
    theme_file_save: RefCell<Option<serde_json::Value>>,
    /// The theme editor's open dialog (`{"themeFile": "open"}`).
    theme_file_open: Cell<bool>,
    /// The theme editor's paste (`{"themePaste": true}`): the clipboard's text goes to the page.
    theme_paste: Cell<bool>,
    /// The theme editor's Publish sheet (`{"publish": ...}`) and the GitHub sign-in asks
    /// (`{"github": "status" | "signout"}`), for the publish worker.
    publish: RefCell<Vec<serde_json::Value>>,
    github: RefCell<Vec<serde_json::Value>>,
    /// The Publish sheet's **Copy code and open GitHub** (`{"openUrl": GITHUB_DEVICE}`): only
    /// that address opens.
    open_github: Cell<bool>,
    /// Software update's **Update now** (`{"updateNow": true}`): asks the launcher to install the
    /// waiting update although the game runs.
    update_now: Cell<bool>,
    /// The page's script thread panicked: Servo put its crash page in place of ours, which can't
    /// run anything, so the host restarts.
    crashed: Cell<bool>,
}

impl WebViewDelegate for Delegate {
    fn notify_new_frame_ready(&self, _webview: WebView) {
        self.frame_ready.set(true);
    }

    fn notify_crashed(&self, _webview: WebView, reason: String, _backtrace: Option<String>) {
        println!("page crashed: {}", axidps_plugins::logline::clean(&reason));
        self.crashed.set(true);
    }

    fn notify_load_status_changed(&self, _webview: WebView, status: LoadStatus) {
        if matches!(status, LoadStatus::Complete) {
            self.loaded.set(true);
        }
    }

    fn load_web_resource(&self, _webview: WebView, load: servo::WebResourceLoad) {
        self.state.guard(load);
    }

    fn show_console_message(&self, _webview: WebView, level: ConsoleLogLevel, message: String) {
        if message.starts_with("axidps:")
            && !message.starts_with(&format!("axidps:{}:", self.token))
        {
            // A plugin frame (or anything else) writing to the shared console: never act on it,
            // never echo it.
            if !self.forged_logged.replace(true) {
                println!("dropped untokened host message");
            }
            return;
        }
        let Some(json) = message
            .strip_prefix("axidps:")
            .and_then(|m| m.strip_prefix(self.token.as_str()))
            .and_then(|m| m.strip_prefix(':'))
        else {
            if matches!(level, ConsoleLogLevel::Warn | ConsoleLogLevel::Error) {
                let mut gate = self.page_lines.borrow_mut();
                let (pass, dropped) = gate
                    .get_or_insert_with(|| axidps_plugins::logline::Gate::new(20))
                    .pass(Instant::now());
                if let Some(d) = dropped {
                    println!("page: {d}");
                }
                if pass {
                    println!("page: {}", axidps_plugins::logline::clean(&message));
                }
            }
            return;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else {
            println!("page: bad message {}", axidps_plugins::logline::clean(json));
            return;
        };
        if v.get("plugins").and_then(|x| x.as_str()) == Some("scan") {
            self.rescan.set(true);
        }
        if let Some(l) = v.get("log")
            && let (Some(id), Some(msg)) = (
                l.get("plugin").and_then(|x| x.as_str()),
                l.get("msg").and_then(|x| x.as_str()),
            )
            && matches!(l.get("level").and_then(|x| x.as_str()), Some("warn" | "error"))
        {
            println!("{}", plugin_log_line(id, msg));
        }
        if let Some(s) = v.get("save") {
            // What the scheme serves and the backstop allows follows the player's enables at once
            // (the page saves before it asks for a rescan).
            self.state
                .set_saved(s.get("plugins").cloned().unwrap_or_default());
            *self.save.borrow_mut() = Some(s.to_string());
            self.trail_clear.set(Some(trail_clear_of(s)));
        }
        if let Some(d) = v.get("dev").and_then(|x| x.as_bool()) {
            self.dev.set(Some(d));
        }
        if let Some(d) = v.get("devtools").and_then(|x| x.as_bool()) {
            self.devtools.set(Some(d));
        }
        if let Some(m) = v.get("store") {
            self.store.borrow_mut().push(m.clone());
        }
        if let Some(t) = v.get("textures") {
            *self.textures.borrow_mut() = Some(textures::rules(t));
        }
        if let Some(w) = v.get("world") {
            *self.world.borrow_mut() = Some(world::markers(w));
        }
        if let Some(o) = v.get("outline") {
            *self.outline.borrow_mut() = Some(outline::settings(o));
        }
        if let Some(c) = v.get("cursors") {
            self.cursors.borrow_mut().push(c.clone());
        }
        if let Some(b) = v.get("clashOff").and_then(|x| x.as_u64()) {
            let bits = b as u32 & (fmt::CLASH_CTA | fmt::CLASH_PLAYER_OUTLINE);
            self.clash_off.set(Some(fmt::CLASH_OFF_ASK | bits));
        }
        if let Some(a) = v.get("addons").and_then(addons::ask) {
            self.addons.borrow_mut().push(a);
        }
        if let Some(h) = v.get("hotkeys") {
            *self.hotkeys.borrow_mut() = Some(hotkeys_of(h));
        }
        if let Some(o) = v.get("ownKeys") {
            self.own_keys.set(Some(own_keys_of(o)));
        }
        if let Some(o) = v.get("sound")
            && let (Some(id), Some(name)) = (
                o.get("plugin").and_then(|x| x.as_str()),
                o.get("name").and_then(|x| x.as_str()),
            )
        {
            let volume = o.get("volume").and_then(|x| x.as_u64()).unwrap_or(100).min(100) as u32;
            let mut q = self.sounds.borrow_mut();
            if q.len() < 8 {
                q.push((id.to_string(), name.to_string(), volume));
            }
        }
        match v.get("logDir").and_then(|x| x.as_str()) {
            Some("paste") => self.log_dir_paste.set(true),
            Some("choose") => {
                let from = v.get("from").and_then(|x| x.as_str()).unwrap_or_default();
                *self.log_dir_choose.borrow_mut() = Some(from.to_string());
            }
            _ => {}
        }
        if let Some(p) = v.get("logDirOpen").and_then(|x| x.as_str()) {
            *self.log_dir_open.borrow_mut() = Some(p.to_string());
        }
        if v.get("openDiscord").and_then(|x| x.as_bool()) == Some(true) {
            self.open_discord.set(true);
        }
        if let Some(t) = v.get("copyText").and_then(|x| x.as_str()) {
            *self.copy_text.borrow_mut() = Some(t.chars().take(notify::MAX_CODE).collect());
        }
        if v.get("profilePaste").and_then(|x| x.as_bool()) == Some(true) {
            self.profile_paste.set(true);
        }
        if v.get("updateNow").and_then(|x| x.as_bool()) == Some(true) {
            self.update_now.set(true);
        }
        if let Some(m) = v.get("myTheme") {
            let mut q = self.my_theme.borrow_mut();
            if q.len() < 16 {
                q.push(m.clone());
            }
        }
        match v.get("themeFile") {
            Some(f) if f.as_str() == Some("open") => self.theme_file_open.set(true),
            Some(f) => {
                if let Some(file) = f.get("save") {
                    *self.theme_file_save.borrow_mut() = Some(file.clone());
                }
            }
            None => {}
        }
        if let Some(m) = v.get("publish") {
            let mut q = self.publish.borrow_mut();
            if q.len() < 16 {
                q.push(m.clone());
            }
        }
        if let Some(m) = v.get("github") {
            let mut q = self.github.borrow_mut();
            if q.len() < 16 {
                q.push(m.clone());
            }
        }
        if v.get("openUrl").and_then(|x| x.as_str()) == Some(GITHUB_DEVICE) {
            self.open_github.set(true);
        }
        if v.get("themePaste").and_then(|x| x.as_bool()) == Some(true) {
            self.theme_paste.set(true);
        }
        if let Some(g) = v.get("gw2api") {
            let mut q = self.gw2.borrow_mut();
            if q.len() < 16 {
                q.push(g.clone());
            }
        }
        if let Some(f) = v.get("files") {
            // Never drop an ask silently: past 64 in one tick it is answered "busy" (a hard cap
            // of 1024 keeps the queue itself small; the page limits each plugin to 64 pending).
            let mut q = self.files.borrow_mut();
            if q.len() < 64 {
                q.push(f.clone());
            } else if q.len() < 1024
                && let Some(n) = f.get("n").and_then(|x| x.as_u64())
            {
                q.push(serde_json::json!({"n": n, "busy": true}));
            }
        }
        if let Some(l) = v.get("layer") {
            self.layers.borrow_mut().push(l, json.len());
        }
        if let Some(o) = v.get("clipboard")
            && let (Some(n), Some(text)) = (
                o.get("n").and_then(|x| x.as_u64()),
                o.get("text").and_then(|x| x.as_str()),
            )
        {
            let mut q = self.copies.borrow_mut();
            if q.len() < 8 {
                q.push((n, text.chars().take(notify::MAX_COPY).collect()));
            }
        }
        // `?test` pages only (tools/overlay-fake-dll.py): the plugin windows' status and error
        // counts, as one log line.
        if let Some(d) = v.get("debug") {
            let line: String = d.to_string().chars().take(4000).collect();
            println!("debug {line}");
        }
        if let Some(t) = parse_windows(&v) {
            *self.table.borrow_mut() = Some(t);
            self.frame_ready.set(true);
        }
    }
}

/// The garbage collection page's webview (gc.rs): nothing to hear from it but a crash.
struct GcDelegate;

impl WebViewDelegate for GcDelegate {
    fn notify_crashed(&self, _webview: WebView, reason: String, _backtrace: Option<String>) {
        println!("gc page crashed: {}", axidps_plugins::logline::clean(&reason));
    }
}

/// Servo-wide events: the developer-tools server (`--devtools`, developer mode).
struct HostDelegate {
    state: Arc<scheme::PluginState>,
}

impl ServoDelegate for HostDelegate {
    fn load_web_resource(&self, load: servo::WebResourceLoad) {
        self.state.guard(load);
    }

    fn notify_error(&self, error: ServoError) {
        match error {
            ServoError::DevtoolsFailedToStart => println!("devtools: server failed to start"),
            e => println!("servo error: {e:?}"),
        }
    }

    fn notify_devtools_server_started(&self, port: u16, _token: String) {
        println!("devtools: server started on 127.0.0.1:{port}");
    }

    fn request_devtools_connection(&self, request: servo::AllowOrDenyRequest) {
        // Localhost only, and only with --devtools or developer mode: allow without a prompt.
        println!("devtools: client connected");
        request.allow();
    }
}

#[derive(Clone)]
struct Waker(EventLoopProxy<()>);

impl EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }
    fn wake(&self) {
        let _ = self.0.send_event(());
    }
}

enum Ctx {
    Gpu {
        _window: Window,
        _parent: Rc<WindowRenderingContext>,
        ctx: Rc<OffscreenRenderingContext>,
    },
    Soft(Rc<SoftwareRenderingContext>),
}

impl Ctx {
    fn rc(&self) -> Rc<dyn RenderingContext> {
        match self {
            Ctx::Gpu { ctx, .. } => ctx.clone(),
            Ctx::Soft(c) => c.clone(),
        }
    }
}

struct Running {
    servo: Servo,
    ctx: Ctx,
    webview: WebView,
    /// The hidden privileged page the host collects garbage through (gc.rs).
    gc_view: WebView,
    delegate: Rc<Delegate>,
    /// Frames read back without waiting on the GPU (made on the first frame).
    readback: RefCell<Option<Readback>>,
}

/// Core's live feed: re-read when its modification time or length changes.
struct LiveFeed {
    path: PathBuf,
    seen: Option<(SystemTime, u64)>,
    last_check: Instant,
    /// The page has not been given the current feed yet (new page, or the feed changed).
    pending: Option<String>,
}

impl LiveFeed {
    fn poll(&mut self) {
        if self.last_check.elapsed() < Duration::from_millis(200) {
            return;
        }
        self.last_check = Instant::now();
        let meta = std::fs::metadata(&self.path).ok();
        let key = meta.and_then(|m| Some((m.modified().ok()?, m.len())));
        if key == self.seen {
            return;
        }
        self.seen = key;
        self.pending = Some(match key {
            None => "null".into(),
            Some(_) => match std::fs::read_to_string(&self.path) {
                Ok(s) if serde_json::from_str::<serde_json::Value>(&s).is_ok() => s,
                _ => return, // mid-write or garbage: try again next poll
            },
        });
    }
}

/// The combat file cut down to the events the page hasn't been given (`sent`: the run and newest
/// `seq` handed over). Core repeats the last 1.5 s in every write (twice a second), so passing the
/// whole file had the page parse, and post to every combat frame, each event about three times;
/// in a big fight that is hundreds of KB a second the overlay's memory grew with. `None` when
/// nothing is new; "null" (the feed is gone) passes through and starts over.
fn combat_fresh(text: &str, sent: &mut Option<(u64, u64)>) -> Option<String> {
    let mut v: serde_json::Value = serde_json::from_str(text).ok()?;
    if v.is_null() {
        *sent = None;
        return Some("null".into());
    }
    let run = v.get("run").and_then(|x| x.as_u64()).unwrap_or(0);
    let after = match *sent {
        Some((r, seq)) if r == run => seq,
        _ => 0,
    };
    let last = v.get("last").and_then(|x| x.as_u64()).unwrap_or(after);
    let events = v.get_mut("events")?.as_array_mut()?;
    events.retain(|e| e.get("seq").and_then(|x| x.as_u64()).is_some_and(|q| q > after));
    *sent = Some((run, after.max(last)));
    let first = events.first()?.get("seq").cloned()?;
    v["first"] = first;
    Some(v.to_string())
}

/// The request file the launcher installs a waiting update on, although the game runs
/// (`UPDATE_NOW` in crates/axidps-app/src/run.rs).
const UPDATE_NOW_FILE: &str = "update-now";

/// The launcher's self-update status (`update-status.json` in the config folder): re-read when its
/// modification time changes, checked every 5 s.
struct UpdateFeed {
    path: PathBuf,
    seen: Option<SystemTime>,
    last_check: Option<Instant>,
    /// The page has not been given the current status yet (new page, or the file changed).
    pending: Option<String>,
}

impl UpdateFeed {
    fn poll(&mut self) {
        if self.last_check.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
            return;
        }
        self.last_check = Some(Instant::now());
        let key = std::fs::metadata(&self.path)
            .ok()
            .and_then(|m| m.modified().ok());
        if key == self.seen {
            return;
        }
        self.pending = Some(match key {
            None => "null".into(),
            Some(_) => match std::fs::read_to_string(&self.path) {
                Ok(s) if serde_json::from_str::<serde_json::Value>(&s).is_ok() => s,
                _ => return, // mid-write or garbage: try again next poll
            },
        });
        self.seen = key;
    }
}

#[derive(Default)]
struct Stats {
    frames: u32,
    paint_us: u64,
    read_us: u64,
    /// Frames that matched the one before and were not published.
    same: u32,
}

/// Publish a frame read back, and count it.
fn publish_frame(
    shm: &RefCell<Shm>,
    stats: &mut Stats,
    table: &Table,
    px: &[Option<Pixels>],
    paint_us: u32,
    read_us: u32,
) {
    if !shm.borrow_mut().publish(table, px, paint_us, read_us) {
        stats.same += 1;
    }
    stats.frames += 1;
    stats.paint_us += u64::from(paint_us);
    stats.read_us += u64::from(read_us);
}

struct App {
    url: Url,
    software: bool,
    plugins: PluginHost,
    /// `<overlay>/sdk`: served as `axidps-plugin://<id>/_sdk/...`.
    sdk: PathBuf,
    /// This run's page token, in the page URL's fragment.
    token: String,
    /// `AXIDPS_TEST_FORGE`: once loaded, write forged untokened `axidps:` messages to the page's
    /// console (tools/overlay-fake-dll.py checks that the host drops them).
    forge_test: bool,
    forged: bool,
    /// `--devtools`, or Developer tools in developer mode: start Servo's developer-tools server
    /// on 127.0.0.1:6080.
    devtools: bool,
    /// Developer mode (`dev` in ui.json) as read at start; switching it restarts the host.
    dev: bool,
    /// Developer tools (`devtools` in ui.json, with `dev`) as read at start; switching it
    /// restarts the host.
    saved_devtools: bool,
    /// Developer mode: the player plugins that changed (id, manifest changed), from the watcher.
    dev_changes: Option<mpsc::Receiver<(String, bool)>>,
    waker: Waker,
    shm: RefCell<Shm>,
    /// The texture styling rules file (beside the frame file).
    textures: Option<textures::File>,
    world: Option<world::File>,
    outline: Option<outline::File>,
    outline_on: bool,
    /// The Cursors plugin's replacements and the game cursors the DLL saw.
    cursors: Option<axidps_cursors::host::Cursors>,
    /// The plugin generation (`PluginState::generation`) the Cursors host last got packs for.
    cursor_packs_gen: Option<u64>,
    /// Nexus's settings file, whether its quick access sits in the row after the game's menu
    /// icons (`fmt::nexus_qa_in_menu_row`), and when that was last read.
    nexus_settings: Option<PathBuf>,
    /// The game folder, for the hub's arcdps and plugin switches.
    game_dir: Option<PathBuf>,
    nexus_row: bool,
    nexus_checked: Option<Instant>,
    start: Instant,
    state: Option<Running>,
    live: LiveFeed,
    /// Core's combat feed (`axidps-combat.json` beside the live feed), for `combat` plugins.
    combat: LiveFeed,
    /// The combat feed's run and newest `seq` already given to the page (`combat_fresh`).
    combat_sent: Option<(u64, u64)>,
    update: UpdateFeed,
    /// Last DLL heartbeat value and when it last changed.
    dll_hb: (u64, Instant),
    active: bool,
    stats: Stats,
    /// Read frames back with `read_to_image` (waits for the GPU): set when the async readback
    /// fails, or by AXIDPS_SYNC_READBACK=1.
    sync_readback: bool,
    last_report: Instant,
    /// `AXIDPS_MEM_REPORT=<folder>`: write Servo's memory report there as `mem-<n>.json` every
    /// 30 s (tools/overlay-soak.py reads them). Off unless set.
    mem_report: Option<(PathBuf, u32, Instant)>,
    /// A full garbage collection this often (gc.rs), and when the last one was asked for.
    gc: Option<(Duration, Instant)>,
    /// Saved layout and page settings.
    ui_path: PathBuf,
    /// The page has been given its saved state.
    restored: bool,
    /// Screen size and edit state last told to the page.
    told: Option<(u32, u32, u32)>,
    /// The game UI zones last told to the page (screen size and game UI).
    told_ui: Option<((u32, u32), fmt::GameUi)>,
    /// The last frame rate, ping and tick rate given to the page.
    told_perf: Option<fmt::Perf>,
    /// The addon clashes (`fmt::CLASH_*`) last given to the page.
    told_clash: Option<String>,
    /// Whether the DLL carries out addon switches, as last given to the page; `None` until the
    /// page first asks.
    told_addons_can: Option<bool>,
    /// The plugin hotkeys the page asked for, kept written for the DLL (it may come back).
    hotkeys: fmt::Hotkeys,
    /// axidps's own keys as the page set them, kept written for the DLL; None until it does.
    own_keys: Option<fmt::OwnKeys>,
    /// The last mouse press on the overlay: a plugin's copy to the clipboard must follow one.
    last_click: Option<Instant>,
    /// The hub's folder picker while it is open: its answer (`None`: closed without a folder).
    log_dir_picked: Option<std::sync::mpsc::Receiver<Option<PathBuf>>>,
    /// The Cursors plugin's Add your own folder picker, while it is open.
    cursor_dir_picked: Option<std::sync::mpsc::Receiver<Option<PathBuf>>>,
    /// A theme file dialog running off the main thread: the page call to make when it closes.
    theme_dialog: Option<std::sync::mpsc::Receiver<String>>,
    /// Skipped My themes files already printed to the log.
    my_themes_logged: std::collections::HashSet<String>,
    /// The player's GW2 API key and plugins' subtokens (started with the first ask).
    gw2: Option<gw2api::Gw2Api>,
    /// The account the player is logged into, from the live feed (`:Name.1234`); the last seen.
    me_account: Option<String>,
    /// Plugins' stored files and downloads; None when there is no data folder.
    files: Option<files::Files>,
    /// Publishing My themes, and the GitHub sign-in; None without a config folder.
    publish: Option<publish::Worker>,
    /// World layers (icons and trails); None without a data folder or when the files can't be made.
    layers: Option<layers::Layers>,
    /// The `world` plugins last told to the layers worker.
    told_layers: Option<Vec<String>>,
    /// The player's map last told to the layers worker (0: none yet).
    told_layers_map: u32,
    /// Metres around the character where trails fade out (the player's setting), and the value
    /// last told to the layers worker.
    trail_clear: f32,
    told_trail_clear: Option<f32>,
    /// Whether the DLL watches for plugin hotkeys, as last told to the page.
    told_hotkeys_can: Option<bool>,
    /// Whether the DLL takes its own keys from the page, as last told to it.
    told_own_keys_can: Option<bool>,
    /// The pose seq last given to the page, and when (at most 20 a second).
    told_pose: Option<(u32, Instant)>,
    /// The game state (`game_call`) last given to the page.
    told_game: Option<String>,
    /// The last identity the DLL gave (a torn read keeps it).
    identity: Option<fmt::Identity>,
    /// The build seq last given to the page, and when (at most 10 a second).
    told_build: Option<(u32, Instant)>,
}

/// The job for one files ask, or the error to answer with. The permission and the `network` list
/// come from the plugin's manifest (`m`, None if unknown), never from the page's message.
fn files_job(n: u64, a: &serde_json::Value, m: Option<Manifest>, storage: bool) -> Result<files::Job, String> {
    use base64::Engine;
    let bad = || "bad request".to_string();
    let id = a.get("plugin").and_then(|x| x.as_str()).ok_or_else(bad)?;
    let m = m.filter(|m| m.permissions.iter().any(|p| p == "files")).ok_or("no files permission")?;
    if !storage {
        return Err("no storage".into());
    }
    let plugin = id.to_string();
    let text = |k: &str| a.get(k).and_then(|x| x.as_str()).map(str::to_string);
    Ok(match (a.get("op").and_then(|x| x.as_str()), text("path")) {
        (Some("download"), Some(path)) => files::Job::Download { n, plugin, network: m.network, url: text("url").ok_or_else(bad)?, path },
        (Some("import"), Some(path)) => files::Job::Import { n, plugin, path },
        (Some("list"), Some(path)) => files::Job::List { n, plugin, path },
        (Some("stat"), Some(path)) => files::Job::Stat { n, plugin, path },
        (Some("remove"), Some(path)) => files::Job::Remove { n, plugin, path },
        (Some("usage"), _) => files::Job::Usage { n, plugin },
        (Some("write"), Some(path)) => {
            let b64 = text("data").ok_or_else(bad)?;
            // Base64 is 4/3 the size: refuse an oversized one before decoding it.
            if b64.len() / 4 * 3 > axidps_plugins::files::MAX_WRITE + 3 {
                return Err("too big".into());
            }
            let data = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|_| bad())?;
            if data.len() > axidps_plugins::files::MAX_WRITE {
                return Err("too big".into());
            }
            files::Job::Write { n, plugin, path, data }
        }
        _ => return Err(bad()),
    })
}

/// The job for one layer message from the page, or the error to answer with. The permission and
/// `files` (may textures and trail files be named) come from the plugin's manifest (`m`, None if
/// unknown), never from the page's message. A drop needs no permission.
fn layer_job(a: &serde_json::Value, m: Option<Manifest>) -> Result<layers::LayerJob, String> {
    use layers::LayerJob as J;
    let bad = || "bad request".to_string();
    let text = |k: &str| a.get(k).and_then(|x| x.as_str()).map(str::to_string);
    let plugin = text("plugin").ok_or_else(bad)?;
    let op = a.get("op").and_then(|x| x.as_str()).unwrap_or("");
    if op == "drop" {
        return Ok(J::Drop { plugin });
    }
    let m = m.filter(|m| m.permissions.iter().any(|p| p == "world")).ok_or("no world permission")?;
    let files = m.permissions.iter().any(|p| p == "files");
    let name = text("name").ok_or_else(bad)?;
    let items = || a.get("items").and_then(|x| x.as_array()).cloned().ok_or_else(bad);
    let ids = || -> Result<Vec<u32>, String> {
        let l = a.get("ids").and_then(|x| x.as_array()).ok_or_else(bad)?;
        Ok(l.iter().filter_map(|x| x.as_u64().and_then(|i| u32::try_from(i).ok())).collect())
    };
    let n = || a.get("n").and_then(|x| x.as_u64()).ok_or_else(bad);
    Ok(match op {
        "begin" => {
            let map = a.get("map").and_then(|x| x.as_u64()).and_then(|x| u32::try_from(x).ok()).ok_or_else(bad)?;
            J::Begin { plugin, name, map, n: n()?, files }
        }
        "icons" => J::Icons { plugin, name, items: items()? },
        "trails" => J::Trails { plugin, name, items: items()? },
        "commit" => J::Commit { n: n()?, plugin, name },
        "hide" => J::Hide { plugin, name, ids: ids()? },
        "show" => J::Show { plugin, name, ids: ids()? },
        "clear" => J::Clear { plugin, name },
        _ => return Err(bad()),
    })
}

/// Most layer messages waiting for the main thread at once.
const LAYER_QUEUE: usize = 4096;
/// Most bytes of layer messages (as the page sent them) waiting at once.
const LAYER_QUEUE_BYTES: usize = 64 << 20;

/// The layer messages waiting for the main thread.
#[derive(Default)]
struct LayerQueue {
    q: Vec<serde_json::Value>,
    /// The raw length of the messages in `q`.
    bytes: usize,
    /// Layers (plugin, name) whose set lost a chunk to a full queue: their commit fails "busy".
    poisoned: std::collections::HashSet<(String, String)>,
}

impl LayerQueue {
    /// Queue one layer message (`len`: the raw message's length). A `drop` and a commit always get
    /// in. Past `LAYER_QUEUE` messages or `LAYER_QUEUE_BYTES` a set's begin/icons/trails are
    /// dropped and poison that layer, so its commit becomes a `busy` marker (answered, and the
    /// worker's half-collected set is aborted): a set is never committed with chunks missing.
    /// hide/show/clear past the cap are dropped (the page sends them once a tick and gets no
    /// answer for them; the docs say so).
    fn push(&mut self, l: &serde_json::Value, len: usize) {
        let text = |k: &str| l.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let key = (text("plugin"), text("name"));
        let full = self.q.len() >= LAYER_QUEUE || self.bytes.saturating_add(len) > LAYER_QUEUE_BYTES;
        let msg = match l.get("op").and_then(|x| x.as_str()) {
            Some("drop") => l.clone(),
            Some("begin" | "icons" | "trails") if full => {
                self.poisoned.insert(key);
                return;
            }
            Some("begin") => {
                self.poisoned.remove(&key);
                l.clone()
            }
            Some("commit") => {
                if self.poisoned.remove(&key) {
                    let mut m = l.clone();
                    m["op"] = "busy".into();
                    m
                } else {
                    l.clone()
                }
            }
            Some(_) if full => return,
            Some(_) => l.clone(),
            None => return,
        };
        self.q.push(msg);
        self.bytes = self.bytes.saturating_add(len);
    }

    /// Everything queued, in order; the queue is empty again (what is poisoned stays).
    fn take(&mut self) -> Vec<serde_json::Value> {
        self.bytes = 0;
        std::mem::take(&mut self.q)
    }
}

/// The page call that carries one layer set's answer.
fn layer_call_js(done: &layers::LayerDone) -> String {
    let safe = |j: String| j.replace('<', "\\u003c").replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029");
    let (ok, err) = match &done.result {
        Ok(v) => (serde_json::to_string(v).unwrap_or_else(|_| "null".into()), "null".to_string()),
        Err(e) => ("null".to_string(), serde_json::to_string(e).unwrap_or_else(|_| "\"failed\"".into())),
    };
    format!("window.axidps && window.axidps.layer && window.axidps.layer({}, {}, {})", done.n, safe(ok), safe(err))
}

/// An import opens a picker on the player's screen, so it only runs right after a click on the
/// overlay (as a clipboard copy does); every other call goes on.
fn files_gate(job: files::Job, last_click: Option<Instant>, now: Instant) -> Result<files::Job, String> {
    match job {
        files::Job::Import { .. } if !notify::copy_allowed(last_click, now) => Err("needs a click".into()),
        job => Ok(job),
    }
}

/// The page call that carries one files answer or progress report.
fn files_call_js(call: &files::Call) -> String {
    match call {
        files::Call::Progress { n, got, total } => {
            let total = total.map_or("null".to_string(), |t| t.to_string());
            format!("window.axidps && window.axidps.filesProgress && window.axidps.filesProgress({n}, {got}, {total})")
        }
        files::Call::Done { n, result } => {
            let safe = |j: String| j.replace('<', "\\u003c").replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029");
            let (ok, err) = match result {
                Ok(v) => (serde_json::to_string(v).unwrap_or_else(|_| "null".into()), "null".to_string()),
                Err(e) => ("null".to_string(), serde_json::to_string(e).unwrap_or_else(|_| "\"failed\"".into())),
            };
            format!("window.axidps && window.axidps.files && window.axidps.files({n}, {}, {})", safe(ok), safe(err))
        }
    }
}

impl App {
    fn start(&mut self, el: &ActiveEventLoop) -> anyhow::Result<Running> {
        let size = PhysicalSize::new(fmt::MAX_W, fmt::MAX_H);
        let ctx = if self.software {
            Ctx::Soft(Rc::new(
                SoftwareRenderingContext::new(size)
                    .map_err(|e| anyhow!("software context: {e:?}"))?,
            ))
        } else {
            let attrs = Window::default_attributes()
                .with_title("axidps overlay host")
                .with_visible(false)
                .with_inner_size(size);
            // install.sh adds a KWin rule keeping this app id off the taskbar.
            #[cfg(target_os = "linux")]
            let attrs = attrs.with_name("axidps-overlay", "axidps-overlay");
            let window = el.create_window(attrs).context("hidden window")?;
            let parent = Rc::new(
                WindowRenderingContext::new(el.display_handle()?, window.window_handle()?, size)
                    .map_err(|e| anyhow!("window context: {e:?}"))?,
            );
            let ctx = Rc::new(parent.offscreen_context(size));
            Ctx::Gpu {
                _window: window,
                _parent: parent,
                ctx,
            }
        };
        let rc = ctx.rc();
        rc.make_current()
            .map_err(|e| anyhow!("make_current: {e:?}"))?;
        // A transparent canvas: window pixels keep the page's own alpha (premultiplied), so the
        // DLL can draw see-through windows and rounded corners.
        let mut prefs = servo::Preferences::default();
        prefs.shell_background_color_rgba = [0.0, 0.0, 0.0, 0.0];
        if self.devtools {
            prefs.devtools_server_enabled = true;
            prefs.devtools_server_listen_address = "127.0.0.1:6080".into();
        }
        let mut protocols = servo::protocol_handler::ProtocolRegistry::default();
        protocols
            .register(
                scheme::SCHEME,
                scheme::PluginScheme::new(self.plugins.state.clone(), self.sdk.clone()),
            )
            .map_err(|e| anyhow!("register {}: {e:?}", scheme::SCHEME))?;
        protocols
            .register(gc::SCHEME, gc::GcScheme)
            .map_err(|e| anyhow!("register {}: {e:?}", gc::SCHEME))?;
        let servo = ServoBuilder::default()
            .preferences(prefs)
            .protocol_registry(protocols)
            .event_loop_waker(Box::new(self.waker.clone()))
            .build();
        servo.set_delegate(Rc::new(HostDelegate {
            state: self.plugins.state.clone(),
        }));
        let delegate = Rc::new(Delegate {
            token: self.token.clone(),
            state: self.plugins.state.clone(),
            ..Default::default()
        });
        let webview = WebViewBuilder::new(&servo, rc.clone())
            .url(self.url.clone())
            .delegate(delegate.clone())
            .build();
        // Hidden at once: a shown webview would be drawn over the overlay's frame.
        let gc_view = WebViewBuilder::new(&servo, rc)
            .url(Url::parse(gc::URL)?)
            .delegate(Rc::new(GcDelegate))
            .build();
        gc_view.hide();
        Ok(Running {
            servo,
            ctx,
            webview,
            gc_view,
            delegate,
            readback: RefCell::new(None),
        })
    }

    /// Follow the game's DLL heartbeat. Servo and its (hidden, but taskbar-visible on Wayland)
    /// window exist only while the game runs: they start when the DLL attaches, and the process
    /// exits when it goes away, so systemd restarts it as a windowless watcher.
    fn follow_game(&mut self, el: &ActiveEventLoop) {
        let hb = self
            .shm
            .borrow()
            .atomic(fmt::DLL_HB_OFF)
            .load(Ordering::Relaxed);
        if hb != self.dll_hb.0 {
            self.dll_hb = (hb, Instant::now());
        }
        let active = self.dll_hb.1.elapsed() < DLL_STALE && hb != 0;
        if active == self.active {
            return;
        }
        self.active = active;
        if !active {
            println!(
                "game gone; exiting (heartbeat {hb}, unchanged for {:.1} s)",
                self.dll_hb.1.elapsed().as_secs_f32()
            );
            // systemd (or the app's supervisor) restarts us.
            exit_now(0)
        }
        println!("game attached");
        if self.state.is_none() {
            match self.start(el) {
                Ok(s) => self.state = Some(s),
                Err(e) => {
                    eprintln!("start failed: {e:#}");
                    el.exit();
                    return;
                }
            }
        }
        if let Some(st) = &self.state {
            st.delegate.frame_ready.set(true);
        }
    }

    /// The page call that gives the hub the player's own themes (logging the files it skipped).
    fn my_themes_call(logged: &mut std::collections::HashSet<String>) -> String {
        let Some(config) = axidps_protocol::paths::config_dir() else {
            return "window.axidps && window.axidps.myThemes && window.axidps.myThemes([])".into();
        };
        let (list, log) = mythemes::list(&mythemes::dir(&config));
        for line in mythemes::new_lines(logged, log) {
            println!("{line}");
        }
        format!(
            "window.axidps && window.axidps.myThemes && window.axidps.myThemes({})",
            serde_json::Value::Array(list)
        )
    }

    fn js(st: &Running, script: String) {
        st.webview.evaluate_javascript(script, |r| {
            if let Err(e) = r {
                println!("page call failed: {e:?}");
            }
        });
    }

    /// One plugin's file ask from the page.
    fn files_ask(&self, st: &Running, a: &serde_json::Value) {
        let Some(n) = a.get("n").and_then(|x| x.as_u64()) else { return };
        let job = if a.get("busy").is_some() {
            Err("busy".to_string())
        } else {
            let m = a.get("plugin").and_then(|x| x.as_str()).and_then(|id| self.plugins.state.manifest(id));
            files_job(n, a, m, self.files.is_some())
        };
        let job = job.and_then(|j| files_gate(j, self.last_click, Instant::now()));
        match (job, &self.files) {
            (Ok(job), Some(f)) => f.ask(job),
            (Err(e), _) => Self::js(st, files_call_js(&files::Call::Done { n, result: Err(e) })),
            _ => {}
        }
    }

    /// One plugin's world layer message from the page. Only a commit is answered when refused (the
    /// page's set waits on it); the rest of a refused set's messages are dropped silently.
    fn layer_ask(&self, st: &Running, a: &serde_json::Value) {
        let op = a.get("op").and_then(|x| x.as_str());
        let commit_n = (op == Some("commit") || op == Some("busy")).then(|| a.get("n").and_then(|x| x.as_u64())).flatten();
        if op == Some("busy") {
            // The set lost chunks: abort what the worker holds for it (a begin with no map makes
            // its commit fail), and answer now. The worker then answers the same `n` too ("no map");
            // the page deleted `n` on this first answer, so the second is ignored.
            if let (Some(l), Some(n), Some(p), Some(name)) = (&self.layers, commit_n, a.get("plugin").and_then(|x| x.as_str()), a.get("name").and_then(|x| x.as_str())) {
                l.ask(layers::LayerJob::Begin { plugin: p.into(), name: name.into(), map: 0, n, files: false });
                l.ask(layers::LayerJob::Commit { n, plugin: p.into(), name: name.into() });
            }
            if let Some(n) = commit_n {
                Self::js(st, layer_call_js(&layers::LayerDone { n, result: Err("busy".into()) }));
            }
            return;
        }
        let m = a.get("plugin").and_then(|x| x.as_str()).and_then(|id| self.plugins.state.manifest(id));
        match (layer_job(a, m), &self.layers) {
            (Ok(job), Some(l)) => l.ask(job),
            (Err(e), _) => {
                if let Some(n) = commit_n {
                    Self::js(st, layer_call_js(&layers::LayerDone { n, result: Err(e) }));
                }
            }
            (Ok(_), None) => {
                if let Some(n) = commit_n {
                    Self::js(st, layer_call_js(&layers::LayerDone { n, result: Err("no layers".into()) }));
                }
            }
        }
    }

    fn tick(&mut self) {
        self.shm
            .borrow()
            .atomic(fmt::HOST_HB_OFF)
            .store(self.start.elapsed().as_millis() as u64, Ordering::Relaxed);
        if let Some(t) = &mut self.textures {
            t.heartbeat();
        }
        if let Some(w) = &mut self.world {
            w.heartbeat();
        }
        if let Some(l) = &mut self.layers {
            l.heartbeat();
        }
        if let Some(o) = &mut self.outline {
            o.heartbeat();
        }
        if let Some(s) = &mut self.plugins.store {
            s.tick(Instant::now());
        }
        let Some(st) = &self.state else { return };
        if let (Some(rules), Some(t)) = (st.delegate.textures.borrow_mut().take(), &mut self.textures)
        {
            println!("texture rules: {}", rules.len());
            t.set(&rules);
        }
        if let (Some(m), Some(w)) = (st.delegate.world.borrow_mut().take(), &mut self.world) {
            w.set(&m);
        }
        if let (Some(s), Some(o)) = (st.delegate.outline.borrow_mut().take(), &mut self.outline) {
            if s.on != self.outline_on {
                self.outline_on = s.on;
                println!("outline: {}", if s.on { "on" } else { "off" });
            }
            o.set(&s);
        }
        let loaded = st.delegate.loaded.get();
        if let (true, Some(c)) = (loaded, &mut self.cursors) {
            let now = textures::now_ms();
            // The enabled plugins changed: hand over their cursor packs.
            let plugin_gen = self.plugins.state.generation();
            if self.cursor_packs_gen != Some(plugin_gen) {
                self.cursor_packs_gen = Some(plugin_gen);
                c.set_packs(self.plugins.state.cursor_packs(), now);
            }
            let msgs = std::mem::take(&mut *st.delegate.cursors.borrow_mut());
            // Every state goes to the page in order: each may carry a one-off report.
            let mut tell = Vec::new();
            let mut add = false;
            for m in &msgs {
                // Add your own: the folder picker, taken out here; the host never sees it.
                if m.get("action").and_then(|a| a.as_str()) == Some("add") {
                    add = true;
                    continue;
                }
                tell.extend(c.on_page(m, now));
            }
            // Off the main thread so the overlay keeps drawing, and only just after a click. A
            // picker already open answers this click too; otherwise the page hears it didn't open.
            if add && self.cursor_dir_picked.is_none() {
                let mut opened = false;
                if notify::copy_allowed(self.last_click, Instant::now()) {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let spawned = std::thread::Builder::new().name("cursor-folder".into()).spawn(move || {
                        let _ = tx.send(rfd::FileDialog::new().set_title("Folder of cursors").pick_folder());
                    });
                    if spawned.is_ok() {
                        self.cursor_dir_picked = Some(rx);
                        opened = true;
                    }
                }
                if !opened {
                    tell.push(c.add_cancelled());
                }
            }
            if let Some(got) = self.cursor_dir_picked.as_ref().map(|rx| rx.try_recv()) {
                use std::sync::mpsc::TryRecvError;
                match got {
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) | Ok(None) => {
                        self.cursor_dir_picked = None;
                        tell.push(c.add_cancelled());
                    }
                    Ok(Some(p)) => {
                        self.cursor_dir_picked = None;
                        tell.push(c.add_folder(&p, now));
                    }
                }
            }
            tell.extend(c.tick(now));
            for s in tell {
                Self::js(st, format!("axidps.cursors({s})"));
            }
        }
        let shm = &self.shm;
        if let Some(d) = st
            .delegate
            .page_lines
            .borrow_mut()
            .as_mut()
            .and_then(|g| g.flush(Instant::now()))
        {
            println!("page: {d}");
        }

        while let Some(i) = shm.borrow().pop_input() {
            let p = match i.kind {
                fmt::kind::MOVE | fmt::kind::DOWN | fmt::kind::UP | fmt::kind::WHEEL => {
                    let (x, y) = remap(
                        i.x,
                        i.y,
                        shm.borrow().published.as_ref(),
                        st.delegate.table.borrow().as_ref(),
                    );
                    DevicePoint::new(x, y)
                }
                _ => DevicePoint::new(i.x, i.y),
            };
            let button = match i.button {
                1 => MouseButton::Secondary,
                2 => MouseButton::Auxiliary,
                _ => MouseButton::Primary,
            };
            let ev = match i.kind {
                fmt::kind::MOVE => InputEvent::MouseMove(MouseMoveEvent::new(p.into())),
                fmt::kind::DOWN => InputEvent::MouseButton({
                    self.last_click = Some(Instant::now());
                    MouseButtonEvent::new(MouseButtonAction::Down, button, p.into())
                }),
                fmt::kind::UP => InputEvent::MouseButton(MouseButtonEvent::new(
                    MouseButtonAction::Up,
                    button,
                    p.into(),
                )),
                fmt::kind::WHEEL => InputEvent::Wheel(WheelEvent::new(
                    WheelDelta {
                        x: 0.0,
                        y: wheel_delta_y(i.wheel),
                        z: 0.0,
                        mode: WheelMode::DeltaPixel,
                    },
                    p.into(),
                    servo::Modifiers::default(),
                )),
                _ => {
                    if loaded && let Some(js) = input_js(&i) {
                        Self::js(st, js);
                    }
                    continue;
                }
            };
            st.webview.notify_input_event(ev);
        }

        if loaded {
            if !self.restored {
                self.restored = true;
                let saved = std::fs::read_to_string(&self.ui_path)
                    .ok()
                    .filter(|s| serde_json::from_str::<serde_json::Value>(s).is_ok())
                    .unwrap_or_else(|| "null".into());
                Self::js(st, format!("axidps.restore({saved})"));
                Self::js(st, self.plugins.scan());
                Self::js(st, Self::my_themes_call(&mut self.my_themes_logged));
                if self.forge_test && !self.forged {
                    self.forged = true;
                    for m in [
                        r#"axidps:{"save":{"v":1,"forged":true}}"#,
                        r#"axidps:00:{"save":{"v":1,"forged":true}}"#,
                    ] {
                        Self::js(st, format!("console.log({})", serde_json::json!(m)));
                    }
                }
                self.told = None;
                self.told_ui = None;
                self.told_perf = None;
                self.told_clash = None;
                self.told_addons_can = None;
                self.told_hotkeys_can = None;
                self.told_own_keys_can = None;
                self.told_pose = None;
                self.told_game = None;
                self.told_build = None;
                self.combat_sent = None;
                self.update.seen = None;
                self.update.last_check = None;
            }
            let now = {
                let m = shm.borrow();
                (
                    m.u32_at(fmt::SCREEN_OFF),
                    m.u32_at(fmt::SCREEN_OFF + 4),
                    m.u32_at(fmt::EDIT_OFF),
                )
            };
            if self.told != Some(now) {
                let (sw, sh, edit) = now;
                if sw > 0 && sh > 0 && self.told.map(|t| (t.0, t.1)) != Some((sw, sh)) {
                    Self::js(st, format!("axidps.screen({sw}, {sh})"));
                }
                if self.told.map(|t| t.2) != Some(edit) {
                    Self::js(st, format!("axidps.edit({})", edit == 1));
                }
                self.told = Some(now);
            }
            let mut ui = fmt::GameUi::read(&shm.borrow().map);
            if ui.nexus && self.nexus_checked.is_none_or(|t| t.elapsed() >= Duration::from_secs(5)) {
                self.nexus_checked = Some(Instant::now());
                self.nexus_row = self.nexus_settings.as_ref().and_then(|p| std::fs::read_to_string(p).ok())
                    .is_none_or(|s| fmt::nexus_qa_in_menu_row(&s));
            }
            // Nexus's icons elsewhere (under the menu bar, at the bottom): the row is free.
            ui.nexus &= self.nexus_row;
            let key = ((now.0, now.1), ui);
            if self.told_ui != Some(key) {
                self.told_ui = Some(key);
                Self::js(st, gameui_call(&ui, (now.0, now.1)));
            }
            let perf = fmt::Perf::read(&shm.borrow().map);
            if self.told_perf != Some(perf) {
                self.told_perf = Some(perf);
                Self::js(st, perf_call(&perf));
            }
            // Another addon stopping one of ours, for the hub's note (0 from older DLLs), and the
            // ones the DLL turns off at the next start.
            if let Some(ask) = st.delegate.clash_off.take() {
                shm.borrow_mut().put_u32(fmt::HOST_CLASH_OFF, ask);
            }
            let clash = clash_call(
                shm.borrow().u32_at(fmt::DLL_CLASH_OFF),
                shm.borrow().u32_at(fmt::DLL_CAPS_OFF),
            );
            if self.told_clash.as_ref() != Some(&clash) {
                Self::js(st, clash.clone());
                self.told_clash = Some(clash);
            }
            // The hub's arcdps and plugin switches: on its asks, and again when the DLL comes
            // or goes.
            let asks = std::mem::take(&mut *st.delegate.addons.borrow_mut());
            let can = shm.borrow().u32_at(fmt::DLL_CAPS_OFF) & fmt::CAP_ADDON_SWITCHES != 0;
            if !asks.is_empty() || self.told_addons_can.is_some_and(|c| c != can) {
                let state = addons::run(self.game_dir.as_deref(), &asks, can);
                Self::js(st, addons::call(&state));
                self.told_addons_can = Some(can);
            }
            // Plugin sounds and copies to the clipboard (the page checked the plugin and its rate).
            let sounds = std::mem::take(&mut *st.delegate.sounds.borrow_mut());
            for (id, name, volume) in sounds {
                let pcm = if notify::TONES.contains(&name.as_str()) {
                    notify::tone(&name).ok_or_else(|| "unknown sound".to_string())
                } else if name.to_ascii_lowercase().ends_with(".wav") {
                    self.plugins
                        .state
                        .plugin_file(&id, &name)
                        .ok_or_else(|| "no such file in the plugin".to_string())
                        .and_then(|f| notify::read_wav_file(&f))
                } else {
                    Err("not a sound name or a .wav file".to_string())
                };
                match pcm {
                    Ok(p) => notify::play(notify::wav_bytes(&p, volume)),
                    Err(e) => println!("{}", plugin_log_line(&id, &format!("sound {name}: {e}"))),
                }
            }
            // The GW2 API key (the hub's page) and plugins' subtokens.
            // The hub's Paste folder: the clipboard's folder for logs, or why it can't be one.
            if st.delegate.log_dir_paste.take() {
                let r = log_dir_of(notify::paste().as_deref()).and_then(|p| {
                    std::fs::create_dir_all(&p).map_err(|_| "AxiDPS can't make or open that folder.")?;
                    Ok(p)
                });
                let (dir, why) = match r {
                    Ok(p) => (serde_json::to_string(&p.to_string_lossy()).unwrap_or_default(), "null".to_string()),
                    Err(e) => ("null".to_string(), serde_json::to_string(e).unwrap_or_default()),
                };
                Self::js(st, format!("window.axidps && window.axidps.logDirPasted && window.axidps.logDirPasted({dir}, {why})"));
            }
            // The hub's Choose folder: the system's folder picker, off the main thread so the
            // overlay keeps drawing. Like Paste, the folder goes to the page; closing it does nothing.
            if let Some(from) = st.delegate.log_dir_choose.take()
                && self.log_dir_picked.is_none()
                && notify::copy_allowed(self.last_click, Instant::now())
            {
                let (tx, rx) = std::sync::mpsc::channel();
                let from = PathBuf::from(from.trim());
                let spawned = std::thread::Builder::new().name("log-folder".into()).spawn(move || {
                    let mut d = rfd::FileDialog::new().set_title("Folder for logs");
                    if from.is_absolute() && from.is_dir() {
                        d = d.set_directory(&from);
                    }
                    let _ = tx.send(d.pick_folder());
                });
                if spawned.is_ok() {
                    self.log_dir_picked = Some(rx);
                }
            }
            if let Some(got) = self.log_dir_picked.as_ref().map(|rx| rx.try_recv()) {
                use std::sync::mpsc::TryRecvError;
                match got {
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) | Ok(None) => self.log_dir_picked = None,
                    Ok(Some(p)) => {
                        self.log_dir_picked = None;
                        let dir = serde_json::to_string(&p.to_string_lossy()).unwrap_or_default();
                        Self::js(st, format!("window.axidps && window.axidps.logDirPasted && window.axidps.logDirPasted({dir}, null)"));
                    }
                }
            }
            // The hub's Open folder: the log folder in the file manager (made first if missing:
            // the folder may not exist before the first log). Only right after a click.
            if let Some(p) = st.delegate.log_dir_open.take()
                && notify::copy_allowed(self.last_click, Instant::now())
            {
                let p = PathBuf::from(p.trim());
                if p.is_absolute() && std::fs::create_dir_all(&p).is_ok() && !open_external(&p) {
                    println!("open folder: cannot open {}", p.display());
                }
            }
            // Software update's Discord row: our invite in the browser. Only right after a click.
            if st.delegate.open_discord.take()
                && notify::copy_allowed(self.last_click, Instant::now())
                && !open_external(DISCORD_INVITE)
            {
                println!("open discord: cannot start the browser");
            }
            // Options > Profiles: Export copies a profile code; Import hands the page the clipboard.
            if let Some(text) = st.delegate.copy_text.take() {
                let ok = notify::copy_allowed(self.last_click, Instant::now()) && notify::copy(&text);
                Self::js(st, format!("window.axidps && window.axidps.profileCopied && window.axidps.profileCopied({ok})"));
            }
            if st.delegate.profile_paste.take() {
                let text = notify::paste().map(|t| t.chars().take(notify::MAX_CODE + 1).collect::<String>());
                let arg = serde_json::to_string(&text).unwrap_or_else(|_| "null".to_string());
                Self::js(st, format!("window.axidps && window.axidps.profilePasted && window.axidps.profilePasted({arg})"));
            }
            // The theme editor: My themes, theme files and theme codes. Dialogs and the
            // clipboard only right after a click.
            let asks = std::mem::take(&mut *st.delegate.my_theme.borrow_mut());
            if !asks.is_empty() {
                // A save that fails is told to the page (before the list, which still has the old file).
                let dir = axidps_protocol::paths::config_dir().map(|c| mythemes::dir(&c));
                for a in &asks {
                    let done = match (&dir, a.get("save"), a.get("remove").and_then(|x| x.as_str())) {
                        (Some(dir), Some(f), _) => mythemes::save(dir, f),
                        (None, Some(_), _) => Err("cannot save: no config folder".to_string()),
                        (Some(dir), None, Some(id)) => mythemes::remove(dir, id),
                        _ => Ok(()),
                    };
                    if let Err(e) = done {
                        println!("my themes: {}", axidps_plugins::logline::clean(&e));
                        if let Some(f) = a.get("save") {
                            Self::js(st, mythemes::save_failed_call(f, &e));
                        }
                    }
                }
                Self::js(st, Self::my_themes_call(&mut self.my_themes_logged));
            }
            if let Some(file) = st.delegate.theme_file_save.take() {
                use mythemes::FileSaved;
                let text = mythemes::file_text(&file);
                // Not started: a file that can't be one says why; a dialog already open (or no
                // click just before) is as if cancelled.
                let mut answer = Some(match &text {
                    Err(e) => FileSaved::Error(mythemes::file_text_words(e)),
                    Ok(_) => FileSaved::Cancelled,
                });
                if self.theme_dialog.is_none()
                    && notify::copy_allowed(self.last_click, Instant::now())
                    && let Ok(text) = text
                {
                let (tx, rx) = std::sync::mpsc::channel();
                let name = file.get("id").and_then(|x| x.as_str()).unwrap_or("theme").to_string();
                let spawned = std::thread::Builder::new().name("theme-save".into()).spawn(move || {
                    let r = match rfd::FileDialog::new()
                        .set_title("Save theme")
                        .set_file_name(format!("{name}.json"))
                        .add_filter("Theme", &["json"])
                        .save_file()
                    {
                        None => FileSaved::Cancelled,
                        Some(p) => match std::fs::write(p, text) {
                            Ok(()) => FileSaved::Ok,
                            Err(_) => FileSaved::Error(mythemes::WRITE_FAILED),
                        },
                    };
                    let _ = tx.send(mythemes::file_saved_call(r));
                });
                if spawned.is_ok() {
                    self.theme_dialog = Some(rx);
                    answer = None;
                }
                }
                if let Some(r) = answer {
                    Self::js(st, mythemes::file_saved_call(r));
                }
            }
            if st.delegate.theme_file_open.take() {
                let mut started = false;
                if self.theme_dialog.is_none() && notify::copy_allowed(self.last_click, Instant::now()) {
                let (tx, rx) = std::sync::mpsc::channel();
                let spawned = std::thread::Builder::new().name("theme-open".into()).spawn(move || {
                    use std::io::Read;
                    let result = match rfd::FileDialog::new()
                        .set_title("Open theme")
                        .add_filter("Theme", &["json"])
                        .pick_file()
                    {
                        None => serde_json::json!({"cancelled": true}),
                        Some(p) => {
                            let mut bytes = Vec::new();
                            let read = std::fs::File::open(p).and_then(|f| {
                                f.take(axidps_plugins::theme::MAX_THEME_BYTES as u64 + 1).read_to_end(&mut bytes)
                            });
                            if read.is_err() {
                                serde_json::json!({"error": "AxiDPS can't read that file."})
                            } else if bytes.len() > axidps_plugins::theme::MAX_THEME_BYTES {
                                serde_json::json!({"error": "That file is bigger than a theme can be."})
                            } else {
                                match String::from_utf8(bytes) {
                                    Ok(text) => serde_json::json!({"text": text}),
                                    Err(_) => serde_json::json!({"error": "AxiDPS can't read that file."}),
                                }
                            }
                        }
                    };
                    let _ = tx.send(format!(
                        "window.axidps && window.axidps.themeFileOpened && window.axidps.themeFileOpened({result})"
                    ));
                });
                if spawned.is_ok() {
                    self.theme_dialog = Some(rx);
                    started = true;
                }
                }
                if !started {
                    Self::js(st, "window.axidps && window.axidps.themeFileOpened && window.axidps.themeFileOpened({\"cancelled\":true})".into());
                }
            }
            if let Some(got) = self.theme_dialog.as_ref().map(|rx| rx.try_recv()) {
                use std::sync::mpsc::TryRecvError;
                match got {
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => self.theme_dialog = None,
                    Ok(call) => {
                        self.theme_dialog = None;
                        Self::js(st, call);
                    }
                }
            }
            if st.delegate.theme_paste.take() {
                let ok = notify::copy_allowed(self.last_click, Instant::now());
                let text = if ok { notify::paste() } else { None }
                    .map(|t| t.chars().take(16 * 1024).collect::<String>());
                let arg = serde_json::to_string(&text).unwrap_or_else(|_| "null".to_string());
                Self::js(st, format!("window.axidps && window.axidps.themePasted && window.axidps.themePasted({arg})"));
            }
            // Update now: the launcher picks up `update-now` in the config folder within a second
            // and installs only if its status offers it (the right release, the right DLL).
            if st.delegate.update_now.take()
                && let Some(dir) = axidps_protocol::paths::config_dir()
                && let Err(e) = std::fs::write(dir.join(UPDATE_NOW_FILE), b"")
            {
                println!("update now: cannot ask the launcher ({e})");
            }
            let asks = std::mem::take(&mut *st.delegate.gw2.borrow_mut());
            if !asks.is_empty() && self.gw2.is_none() {
                let config = axidps_protocol::paths::config_dir().unwrap_or_else(std::env::temp_dir);
                let g = gw2api::Gw2Api::new(&config, Box::new(gw2api::UreqApi::new()));
                g.ask(gw2api::Job::Account(self.me_account.clone()));
                self.gw2 = Some(g);
            }
            for a in asks {
                let Some(g) = &self.gw2 else { break };
                let id = |v: &serde_json::Value| v.get("id").and_then(|x| x.as_u64()).and_then(|x| u32::try_from(x).ok());
                let name = |v: &serde_json::Value| v.get("name").and_then(|x| x.as_str()).unwrap_or_default().to_string();
                match (a.as_str(), a.get("token")) {
                    (Some("state"), _) => g.ask(gw2api::Job::State),
                    // {"add": {"name"}}: the key is the clipboard's, never the page's.
                    _ if a.get("add").is_some() => {
                        let n = name(&a["add"]);
                        g.ask(gw2api::Job::Add { text: notify::paste().unwrap_or_default(), name: n });
                    }
                    _ if a.get("remove").is_some() => {
                        if let Some(i) = id(&a["remove"]) {
                            g.ask(gw2api::Job::Remove(i));
                        }
                    }
                    _ if a.get("rename").is_some() => {
                        if let Some(i) = id(&a["rename"]) {
                            g.ask(gw2api::Job::Rename { id: i, name: name(&a["rename"]) });
                        }
                    }
                    (_, Some(t)) => {
                        let (Some(n), Some(id)) = (t.get("n").and_then(|x| x.as_u64()), t.get("plugin").and_then(|x| x.as_str())) else { continue };
                        // The scopes come from the plugin's manifest on disk, never from the page.
                        match self.plugins.state.manifest(id).filter(|m| m.permissions.iter().any(|p| p == "gw2api")) {
                            Some(m) => g.ask(gw2api::Job::Token { n, plugin: id.to_string(), scopes: m.gw2api }),
                            None => Self::js(st, format!("window.axidps && window.axidps.gw2token && window.axidps.gw2token({n}, null, \"no gw2api permission\")")),
                        }
                    }
                    _ => {}
                }
            }
            if let Some(g) = &self.gw2 {
                for call in g.poll() {
                    Self::js(st, call);
                }
            }
            for a in std::mem::take(&mut *st.delegate.files.borrow_mut()) {
                self.files_ask(st, &a);
            }
            if let Some(f) = &mut self.files {
                for call in f.poll() {
                    Self::js(st, files_call_js(&call));
                }
            }
            // The layers worker is told which plugins may have layers whenever that list changes.
            if let Some(l) = &self.layers {
                let now = self.plugins.state.world_plugins();
                if self.told_layers.as_ref() != Some(&now) {
                    l.ask(layers::LayerJob::Enabled(now.clone()));
                    self.told_layers = Some(now);
                }
                if let Some(c) = st.delegate.trail_clear.take() {
                    self.trail_clear = c;
                }
                if self.told_trail_clear != Some(self.trail_clear) {
                    l.ask(layers::LayerJob::ClearAround(self.trail_clear));
                    self.told_trail_clear = Some(self.trail_clear);
                }
            }
            let queued = st.delegate.layers.borrow_mut().take();
            for a in queued {
                self.layer_ask(st, &a);
            }
            if let Some(l) = &mut self.layers {
                for done in l.poll() {
                    Self::js(st, layer_call_js(&done));
                }
            }
            let copies = std::mem::take(&mut *st.delegate.copies.borrow_mut());
            for (n, text) in copies {
                let ok = notify::copy_allowed(self.last_click, Instant::now()) && notify::copy(&text);
                Self::js(st, format!("window.axidps && window.axidps.copied && window.axidps.copied({n}, {ok})"));
            }
            // Plugin hotkeys: kept in place for the DLL, and whether it watches for them.
            if let Some(h) = st.delegate.hotkeys.take() {
                self.hotkeys = h;
            }
            let for_dll = hotkeys_for_dll(&self.hotkeys, shm.borrow().u32_at(fmt::DLL_CAPS_OFF));
            if fmt::Hotkeys::read(&shm.borrow().map) != for_dll {
                let words = for_dll.encode();
                let mut m = shm.borrow_mut();
                for (i, w) in words.iter().enumerate().skip(1) {
                    m.put_u32(fmt::HOTKEYS_OFF + 4 * i, *w);
                }
                m.put_u32(fmt::HOTKEYS_OFF, words[0]);
            }
            let hk_can = shm.borrow().u32_at(fmt::DLL_CAPS_OFF) & fmt::CAP_HOTKEYS != 0;
            if self.told_hotkeys_can != Some(hk_can) {
                Self::js(st, format!("window.axidps && window.axidps.hotkeysCan && window.axidps.hotkeysCan({hk_can})"));
                self.told_hotkeys_can = Some(hk_can);
            }
            // axidps's own keys: the same, once the page has set them.
            if let Some(k) = st.delegate.own_keys.take() {
                self.own_keys = Some(k);
            }
            if let Some(k) = self.own_keys
                && fmt::OwnKeys::read(&shm.borrow().map) != k
            {
                let words = k.encode();
                let mut m = shm.borrow_mut();
                for (i, w) in words.iter().enumerate().skip(1) {
                    m.put_u32(fmt::OWN_KEYS_OFF + 4 * i, *w);
                }
                m.put_u32(fmt::OWN_KEYS_OFF, words[0]);
            }
            let own_can = shm.borrow().u32_at(fmt::DLL_CAPS_OFF) & fmt::CAP_OWN_KEYS != 0;
            if self.told_own_keys_can != Some(own_can) {
                Self::js(st, format!("window.axidps && window.axidps.ownKeysCan && window.axidps.ownKeysCan({own_can})"));
                self.told_own_keys_can = Some(own_can);
            }
            let due = self
                .told_pose
                .is_none_or(|(_, at)| at.elapsed() >= Duration::from_millis(50));
            if due
                && let Some(p) = read_pose(&shm.borrow().map)
                && self.told_pose.map(|(seq, _)| seq) != Some(p.seq)
            {
                self.told_pose = Some((p.seq, Instant::now()));
                Self::js(st, pose_call(&p, ui.known && ui.ui_state & 1 != 0));
            }
            // The layers table follows the player's map (0, no map yet, is not told).
            let pose_map = read_pose(&shm.borrow().map).map(|p| p.map_id);
            if let (Some(l), Some(m)) = (&self.layers, pose_map)
                && m != 0
                && m != self.told_layers_map
            {
                l.ask(layers::LayerJob::Map(m));
                self.told_layers_map = m;
            }
            // What the game is doing, for plugins with `game`: on each change.
            let who = identity_of(&shm.borrow().map, shm.borrow().u32_at(fmt::DLL_CAPS_OFF));
            keep_identity(&mut self.identity, who);
            let game = game_call(
                fmt::GameState::read(&shm.borrow().map),
                pose_map,
                &ui,
                (now.0, now.1),
                self.identity.as_ref(),
            );
            if self.told_game.as_ref() != Some(&game) {
                Self::js(st, game.clone());
                self.told_game = Some(game);
            }
            // The build: on each new write (the DLL writes only changes), at most 10 a second.
            let due = self
                .told_build
                .is_none_or(|(_, at)| at.elapsed() >= Duration::from_millis(100));
            if due
                && let Some((seq, b)) = fmt::build::read(&shm.borrow().map)
                && self.told_build.map(|(s, _)| s) != Some(seq)
            {
                self.told_build = Some((seq, Instant::now()));
                Self::js(st, build_call(b.as_ref()));
            }
            self.live.poll();
            if let Some(json) = self.live.pending.take() {
                // The logs core saved, for `_logs/` (plugins with `logs`).
                let feed = serde_json::from_str(&json).unwrap_or(serde_json::Value::Null);
                self.plugins.state.set_logs(&feed);
                // The account being played picks the GW2 API key plugins get; the last one seen
                // stays (the feed drops the player between squads).
                if let Some(a) = gw2api::feed_account(&feed)
                    && self.me_account.as_deref() != Some(a.as_str())
                {
                    if let Some(g) = &self.gw2 {
                        g.ask(gw2api::Job::Account(Some(a.clone())));
                    }
                    self.me_account = Some(a);
                }
                Self::js(st, format!("window.axidps && window.axidps.update({json})"));
            }
            self.combat.poll();
            let combat = self.combat.pending.take();
            if let Some(json) = combat.and_then(|j| combat_fresh(&j, &mut self.combat_sent)) {
                Self::js(st, format!("window.axidps && window.axidps.combat && window.axidps.combat({json})"));
            }
            self.update.poll();
            if let Some(json) = self.update.pending.take() {
                Self::js(st, format!("window.axidps && window.axidps.updateStatus({json})"));
            }
        }
        if st.delegate.rescan.take() {
            Self::js(st, self.plugins.scan());
        }
        // The theme editor's Publish sheet and the GitHub sign-in. A publish starts, and GitHub
        // opens, only right after a click.
        let clicked = notify::copy_allowed(self.last_click, Instant::now());
        if st.delegate.open_github.take() && clicked && !open_external(GITHUB_DEVICE) {
            println!("open github: cannot start the browser");
        }
        let gh_asks: Vec<_> = st.delegate.github.borrow_mut().drain(..).collect();
        let pub_asks: Vec<_> = st.delegate.publish.borrow_mut().drain(..).collect();
        // Every start is answered: refused here (no click just before, no settings folder) or by
        // the worker. Without a worker nobody is signed in.
        for a in &pub_asks {
            match (&self.publish, a.get("start")) {
                (_, Some(s)) if !clicked => Self::js(st, publish::start_refused(s, publish::PRESS_AGAIN)),
                (Some(p), _) => p.publish(a),
                (None, Some(s)) => Self::js(st, publish::start_refused(s, publish::NO_SETTINGS)),
                (None, None) => {}
            }
        }
        match &self.publish {
            Some(p) => {
                for a in &gh_asks {
                    p.github(a);
                }
                // Answers wait in the worker until the page is there to take them.
                if loaded {
                    for call in p.poll() {
                        Self::js(st, call);
                    }
                }
            }
            None if !gh_asks.is_empty() => {
                Self::js(st, "window.axidps && window.axidps.github && window.axidps.github(null)".to_string());
            }
            None => {}
        }
        let asked: Vec<_> = st.delegate.store.borrow_mut().drain(..).collect();
        let events = match &mut self.plugins.store {
            Some(s) => {
                for m in &asked {
                    s.request(m);
                }
                s.poll()
            }
            None => Vec::new(),
        };
        for e in events {
            match e {
                store::Event::Rescan => Self::js(st, self.plugins.scan()),
                store::Event::Page(call) if loaded => Self::js(st, call),
                store::Event::Page(_) => {}
            }
        }
        if let Some(rx) = &self.dev_changes {
            let changed: Vec<(String, bool)> = rx.try_iter().collect();
            if loaded && !changed.is_empty() {
                if changed.iter().any(|(_, m)| *m) {
                    Self::js(st, self.plugins.scan());
                }
                let mut seen = std::collections::HashSet::new();
                for (id, _) in changed {
                    if !seen.insert(id.clone()) {
                        continue;
                    }
                    println!("dev: pluginChanged {}", log_id(&id));
                    let arg = serde_json::to_string(&id).unwrap_or_default();
                    Self::js(
                        st,
                        format!("window.axidps && window.axidps.pluginChanged({arg})"),
                    );
                }
            }
        }
        if let Some(body) = st.delegate.save.borrow_mut().take() {
            let tmp = self.ui_path.with_extension("json.tmp");
            let r = self
                .ui_path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|_| std::fs::write(&tmp, body))
                .and_then(|_| std::fs::rename(&tmp, &self.ui_path));
            if let Err(e) = r {
                println!("saving {}: {e}", self.ui_path.display());
            }
        }
        // After the save above: the page saves before it sends `{"dev": ...}`.
        if let Some(d) = st.delegate.dev.take()
            && d != self.dev
        {
            println!(
                "developer mode {}; restarting",
                if d { "on" } else { "off" }
            );
            exit_now(0);
        }
        if let Some(d) = st.delegate.devtools.take()
            && d != self.saved_devtools
            && self.dev
        {
            println!(
                "developer tools {}; restarting",
                if d { "on" } else { "off" }
            );
            exit_now(0);
        }
        if st.delegate.crashed.get() {
            // The supervisor (or systemd) starts a fresh host, with a backoff if it keeps crashing.
            println!("restarting after the page crashed");
            exit_now(1);
        }

        st.servo.spin_event_loop();
        if let Some((dir, n, at)) = self.mem_report.as_mut()
            && at.elapsed() >= Duration::from_secs(30)
        {
            *at = Instant::now();
            *n += 1;
            let path = dir.join(format!("mem-{n}.json"));
            type Report = servo::profile_traits::mem::MemoryReportResult;
            let cb = servo_base::generic_channel::GenericCallback::new(
                move |r: Result<Report, _>| match r.map(|r| serde_json::to_vec(&r)) {
                    Ok(Ok(b)) => {
                        let _ = std::fs::write(&path, b);
                    }
                    _ => println!("memory report {} failed", path.display()),
                },
            );
            match cb {
                Ok(cb) => st.servo.create_memory_report(cb),
                Err(e) => println!("memory report: {e:?}"),
            }
        }
        if let Some((every, at)) = self.gc.as_mut()
            && at.elapsed() >= *every
        {
            *at = Instant::now();
            st.gc_view.evaluate_javascript(gc::COLLECT, |r| {
                if let Err(e) = r {
                    println!("gc: {e:?}");
                }
            });
        }
        let mut rb = st.readback.borrow_mut();
        if !self.active {
            if let Some(r) = rb.as_mut() {
                r.cancel();
            }
        }
        // The frame read back on an earlier tick, once the GPU has it ready.
        if let Some(r) = rb.as_mut().filter(|r| r.busy()) {
            let _ = st.ctx.rc().make_current();
            r.finish(false, |t, px, p, rd| {
                publish_frame(&self.shm, &mut self.stats, t, px, p, rd)
            });
        }
        let table = st.delegate.table.borrow().clone();
        if self.active
            && st.delegate.frame_ready.get()
            && let Some(table) = table
        {
            st.delegate.frame_ready.set(false);
            let rc = st.ctx.rc();
            let _ = rc.make_current();
            let t0 = Instant::now();
            st.webview.paint();
            let t1 = Instant::now();
            let paint_us = (t1 - t0).as_micros() as u32;
            if rb.is_none() && !self.sync_readback {
                match Readback::new(rc.glow_gl_api()) {
                    Ok(r) => *rb = Some(r),
                    Err(e) => {
                        println!("readback: {e}; reading frames the slow way");
                        self.sync_readback = true;
                    }
                }
            }
            let mut sync = true;
            if let Some(r) = rb.as_mut() {
                // Frames go out in order: one still on its way is waited for first.
                r.finish(true, |t, px, p, rd| {
                    publish_frame(&self.shm, &mut self.stats, t, px, p, rd)
                });
                rc.prepare_for_rendering();
                match r.start(table.clone(), paint_us) {
                    Ok(()) => sync = false,
                    Err(e) => {
                        println!("readback: {e}; reading frames the slow way");
                        *rb = None;
                        self.sync_readback = true;
                    }
                }
            }
            if sync {
                // GL reads from the bottom-left of the viewport.
                let images: Vec<_> = table
                    .windows
                    .iter()
                    .map(|w| {
                        let r = w.atlas;
                        rc.read_to_image(DeviceIntRect::from_origin_and_size(
                            euclid::point2(r.x, fmt::MAX_H as i32 - r.y - r.h),
                            DeviceIntSize::new(r.w, r.h),
                        ))
                    })
                    .collect();
                let read_us = t1.elapsed().as_micros() as u32;
                let px: Vec<_> = images
                    .iter()
                    .map(|i| {
                        i.as_ref().map(|i| Pixels {
                            data: i.as_raw(),
                            w: i.width() as usize,
                            h: i.height() as usize,
                            flip: false,
                        })
                    })
                    .collect();
                publish_frame(&self.shm, &mut self.stats, &table, &px, paint_us, read_us);
            }
            rc.present();
        }
        if self.last_report.elapsed() >= Duration::from_secs(60) {
            let s = std::mem::take(&mut self.stats);
            if s.frames > 0 {
                println!(
                    "60s: {} frames ({} unchanged), paint avg {:.2} ms, readback avg {:.2} ms",
                    s.frames,
                    s.same,
                    s.paint_us as f64 / 1000.0 / f64::from(s.frames),
                    s.read_us as f64 / 1000.0 / f64::from(s.frames)
                );
            }
            self.last_report = Instant::now();
        }
    }
}

impl ApplicationHandler<()> for App {
    fn resumed(&mut self, _el: &ActiveEventLoop) {}

    fn user_event(&mut self, _el: &ActiveEventLoop, _e: ()) {
        self.tick();
    }

    fn window_event(&mut self, _el: &ActiveEventLoop, _id: WindowId, _e: WindowEvent) {}

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.follow_game(el);
        self.tick();
        // Input arrives through shared memory: poll it every 2 ms in game, 250 ms without one.
        let wait = if self.active { 2 } else { 250 };
        el.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(wait),
        ));
    }
}

/// `ui.json` in axidps's config folder: `%APPDATA%\axidps` on Windows, else
/// `$XDG_CONFIG_HOME/axidps` or `~/.config/axidps`.
fn ui_path() -> PathBuf {
    axidps_protocol::paths::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ui.json")
}

/// The saved ui.json, if it reads as JSON.
fn saved_ui(ui: &std::path::Path) -> Option<serde_json::Value> {
    std::fs::read(ui)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
}

/// Metres around the player's character where plugins' trails fade out, so they don't cover it.
const TRAIL_CLEAR_M: f32 = 2.0;

/// The trail clear radius the saved settings ask for: on unless `trailClear` is false.
fn trail_clear_of(saved: &serde_json::Value) -> f32 {
    if saved.get("trailClear").and_then(|x| x.as_bool()) == Some(false) { 0.0 } else { TRAIL_CLEAR_M }
}

/// Developer mode: `dev: true` in the saved ui.json.
fn saved_dev(ui: &std::path::Path) -> bool {
    saved_ui(ui).and_then(|v| v.get("dev").and_then(|d| d.as_bool())) == Some(true)
}

/// Developer tools: `devtools: true` in the saved ui.json, and only in developer mode. Off unless
/// asked for: while the server runs, Servo's debugger keeps every script the page runs, and the
/// host's calls carry the live and combat feeds, so the overlay grows by gigabytes over a session.
fn devtools_of(saved: &serde_json::Value) -> bool {
    let on = |k: &str| saved.get(k).and_then(|d| d.as_bool()) == Some(true);
    on("dev") && on("devtools")
}

/// The player's plugin folder: `--user-plugins`, else `plugins` in the config folder; none
/// without one (plugins are never loaded from the working directory).
fn user_plugins_dir(arg: Option<PathBuf>, config: Option<PathBuf>) -> Option<PathBuf> {
    arg.or_else(|| config.map(|c| c.join("plugins")))
}

/// The page argument: a path, optionally with a `?query` for the page (`index.html?test`), kept
/// as part of the path if a file by that whole name exists.
fn split_page_arg(p: &str) -> (PathBuf, Option<String>) {
    match p.split_once('?') {
        Some((path, q)) if !std::path::Path::new(p).exists() => {
            (PathBuf::from(path), Some(q.to_string()))
        }
        _ => (PathBuf::from(p), None),
    }
}

fn main() -> anyhow::Result<()> {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let mut page = None;
    let mut software = false;
    let mut bundled_dir = None;
    let mut user_dir = None;
    let mut sdk_dir = None;
    let mut devtools = false;
    let mut live = None;
    let mut shm_path = None;
    let mut ui = ui_path();
    let mut game_dir: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--software" => software = true,
            "--devtools" => devtools = true,
            "--plugins" => {
                bundled_dir = Some(PathBuf::from(
                    args.next()
                        .ok_or_else(|| anyhow!("--plugins needs a folder"))?,
                ))
            }
            "--sdk" => {
                sdk_dir = Some(PathBuf::from(
                    args.next().ok_or_else(|| anyhow!("--sdk needs a folder"))?,
                ))
            }
            "--user-plugins" => {
                user_dir = Some(PathBuf::from(
                    args.next()
                        .ok_or_else(|| anyhow!("--user-plugins needs a folder"))?,
                ))
            }
            "--live" => {
                live = Some(
                    args.next()
                        .ok_or_else(|| anyhow!("--live needs a path"))?
                        .into(),
                )
            }
            // For testing without the game (tools/overlay-fake-dll.py).
            "--shm" => {
                shm_path = Some(
                    args.next()
                        .ok_or_else(|| anyhow!("--shm needs a path"))?
                        .into(),
                )
            }
            "--ui" => {
                ui = args
                    .next()
                    .ok_or_else(|| anyhow!("--ui needs a path"))?
                    .into()
            }
            "--game-dir" => {
                game_dir = Some(PathBuf::from(
                    args.next()
                        .ok_or_else(|| anyhow!("--game-dir needs a folder"))?,
                ))
            }
            p => page = Some(p.to_string()),
        }
    }
    // The shared folder is created and checked here: one another user owns is refused.
    let host = RingHost::current_build();
    let live = match live {
        Some(p) => p,
        None => axidps_protocol::paths::live_feed_path(host).context("shared folder")?,
    };
    let shm_path = match shm_path {
        Some(p) => p,
        None => axidps_protocol::paths::overlay_frames_path(host).context("shared folder")?,
    };
    let exe_dir = std::env::current_exe()?
        .parent()
        .ok_or_else(|| anyhow!("exe has no dir"))?
        .to_path_buf();
    let (page, query) = match page {
        Some(p) => split_page_arg(&p),
        None => (exe_dir.join("page/index.html"), None),
    };
    let dev = saved_dev(&ui);
    if dev {
        println!("developer mode on");
    }
    let saved_devtools = saved_ui(&ui).is_some_and(|v| devtools_of(&v));
    let config = axidps_protocol::paths::config_dir();
    let user = user_plugins_dir(user_dir, config.clone());
    if let Some(u) = &user {
        // Scratch folders an interrupted store install or uninstall left behind.
        for line in axidps_plugins::install::sweep(u) {
            println!("store: {line}");
        }
    }
    let store = match (&config, &user) {
        (Some(c), Some(u)) => Some(store::Store::open(
            c,
            u,
            &ui,
            axidps_plugins::keys::Keys::release(),
            Box::new(store::Ureq::new()),
        )),
        _ => None,
    };
    let plugins = PluginHost {
        bundled: bundled_dir.unwrap_or_else(|| exe_dir.join("plugins")),
        user,
        state: Arc::default(),
        dev,
        store,
    };
    // The player's enables as saved, then a scan, so the scheme serves from the first frame load;
    // the page gets the list after `axidps.restore`.
    plugins.state.set_saved(
        saved_ui(&ui)
            .and_then(|v| v.get("plugins").cloned())
            .unwrap_or_default(),
    );
    plugins.scan();
    let trail_clear = saved_ui(&ui).map(|v| trail_clear_of(&v)).unwrap_or(TRAIL_CLEAR_M);
    let page = std::fs::canonicalize(&page).with_context(|| format!("{}", page.display()))?;
    let sdk = sdk_dir.unwrap_or_else(|| exe_dir.join("sdk"));
    // `file:` loads only from the page's folder and the SDK (the page loads ../sdk/axidps.js).
    let page_dir = page.parent().map(PathBuf::from).unwrap_or_default();
    let beside = page_dir.parent().map(|d| d.join("sdk")).unwrap_or_default();
    plugins
        .state
        .set_file_roots(&[page_dir, beside, sdk.clone()]);
    let url = Url::from_file_path(&page).map_err(|_| anyhow!("bad path"))?;
    let mut raw = [0u8; 16];
    getrandom::fill(&mut raw).map_err(|e| anyhow!("no random bytes for the page token: {e}"))?;
    let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    let mut url = url;
    url.set_query(query.as_deref());
    url.set_fragment(Some(&format!("t={token}")));
    let el = EventLoop::<()>::with_user_event().build()?;
    let waker = Waker(el.create_proxy());
    let dev_changes = match (dev, &plugins.user) {
        (true, Some(user)) => {
            let (tx, rx) = mpsc::channel();
            DevWatch::new(user.clone()).spawn(tx, waker.clone());
            Some(rx)
        }
        _ => None,
    };
    let shm = Shm::create(&shm_path)?;
    let tex_path = shm_path.with_file_name("axidps-texstyle");
    let textures = textures::File::create(&tex_path)
        .inspect_err(|e| println!("texture rules file {}: {e}", tex_path.display()))
        .ok();
    let world_path = shm_path.with_file_name(axidps_protocol::paths::WORLD_FILE);
    let world = world::File::create(&world_path)
        .inspect_err(|e| println!("world file {}: {e}", world_path.display()))
        .ok();
    let outline_path = shm_path.with_file_name("axidps-outline");
    let outline = outline::File::create(&outline_path)
        .inspect_err(|e| println!("outline file {}: {e}", outline_path.display()))
        .ok();
    let cursors_path = shm_path.with_file_name(axidps_protocol::paths::CURSORS_FILE);
    let game_dir = game_dir.or_else(|| config.as_deref().and_then(axidps_cursors::host::game_dir_from_app_json));
    let nexus_settings = game_dir.as_ref().map(|g| g.join("addons").join("Nexus").join("Settings.json"));
    let cursors = config.as_deref().and_then(|c| {
        axidps_cursors::host::Cursors::open(c, &cursors_path, game_dir.clone())
            .inspect_err(|e| println!("cursors file {}: {e}", cursors_path.display()))
            .ok()
    });
    // A heartbeat left over from an earlier game session must not count as a live game.
    let hb0 = shm.atomic(fmt::DLL_HB_OFF).load(Ordering::Relaxed);
    let files = files::default_root().map(|root| {
        files::Files::new(root, Box::new(files::UreqHttp::new()), Box::new(files::RfdPick))
    });
    if let Some(f) = &files {
        plugins.state.set_files(f.stores());
    }
    let layers_path = shm_path.with_file_name(axidps_protocol::paths::LAYERS_FILE);
    let atlas_path = shm_path.with_file_name(axidps_protocol::paths::ATLAS_FILE);
    let layers = files.as_ref().and_then(|f| {
        layers::Layers::create(f.stores(), &layers_path, &atlas_path)
            .inspect_err(|e| println!("layers files {}: {e:#}", layers_path.display()))
            .ok()
    });
    let mut app = App {
        url,
        software,
        plugins,
        sdk,
        token,
        forge_test: std::env::var_os("AXIDPS_TEST_FORGE").is_some(),
        forged: false,
        devtools: devtools || saved_devtools,
        dev,
        saved_devtools,
        dev_changes,
        waker,
        shm: RefCell::new(shm),
        textures,
        world,
        outline,
        outline_on: false,
        cursors,
        cursor_packs_gen: None,
        nexus_settings,
        game_dir: game_dir.clone(),
        nexus_row: true,
        nexus_checked: None,
        start: Instant::now(),
        state: None,
        combat_sent: None,
        combat: LiveFeed {
            path: live.with_file_name(axidps_protocol::paths::COMBAT_FILE),
            seen: None,
            last_check: Instant::now() - Duration::from_secs(1),
            pending: None,
        },
        live: LiveFeed {
            path: live,
            seen: None,
            last_check: Instant::now() - Duration::from_secs(1),
            pending: None,
        },
        update: UpdateFeed {
            path: axidps_protocol::paths::config_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("update-status.json"),
            seen: None,
            last_check: None,
            pending: None,
        },
        dll_hb: (hb0, Instant::now() - DLL_STALE),
        active: false,
        stats: Stats::default(),
        sync_readback: std::env::var_os("AXIDPS_SYNC_READBACK").is_some_and(|v| v == "1"),
        last_report: Instant::now(),
        mem_report: std::env::var_os("AXIDPS_MEM_REPORT")
            .map(|d| (PathBuf::from(d), 0, Instant::now())),
        gc: gc::every().map(|d| (d, Instant::now())),
        ui_path: ui,
        restored: false,
        told: None,
        told_ui: None,
        told_perf: None,
        told_clash: None,
        told_addons_can: None,
        hotkeys: fmt::Hotkeys::default(),
        own_keys: None,
        last_click: None,
        log_dir_picked: None,
        cursor_dir_picked: None,
        theme_dialog: None,
        my_themes_logged: Default::default(),
        gw2: None,
        me_account: None,
        files,
        publish: config.as_deref().map(publish::Worker::open),
        layers,
        told_layers: None,
        told_layers_map: 0,
        trail_clear,
        told_trail_clear: None,
        told_hotkeys_can: None,
        told_own_keys_can: None,
        told_pose: None,
        told_game: None,
        identity: None,
        told_build: None,
    };
    println!(
        "axidps overlay host: {} -> {} ({})",
        page.display(),
        shm_path.display(),
        if software { "software GL" } else { "GPU" }
    );
    el.run_app(&mut app)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combat_fresh_passes_each_event_once() {
        let file = |run: u64, a: u64, b: u64| {
            let ev: Vec<_> = (a..=b).map(|q| serde_json::json!({"seq": q, "type": "strike"})).collect();
            serde_json::json!({"run": run, "first": a, "last": b, "events": ev, "agents": {}, "skills": {}}).to_string()
        };
        let seqs = |s: &str| -> Vec<u64> {
            let v: serde_json::Value = serde_json::from_str(s).unwrap();
            assert_eq!(v["first"], v["events"][0]["seq"]);
            v["events"].as_array().unwrap().iter().map(|e| e["seq"].as_u64().unwrap()).collect()
        };
        let mut sent = None;
        assert_eq!(seqs(&combat_fresh(&file(1, 1, 3), &mut sent).unwrap()), [1, 2, 3]);
        // The next write repeats 2..3: only 4..5 go on.
        assert_eq!(seqs(&combat_fresh(&file(1, 2, 5), &mut sent).unwrap()), [4, 5]);
        // Nothing new: nothing to give the page.
        assert_eq!(combat_fresh(&file(1, 3, 5), &mut sent), None);
        // Events that left core's window unseen leave a gap the page counts as missed.
        assert_eq!(seqs(&combat_fresh(&file(1, 9, 10), &mut sent).unwrap()), [9, 10]);
        // A new core starts its numbering over.
        assert_eq!(seqs(&combat_fresh(&file(2, 1, 2), &mut sent).unwrap()), [1, 2]);
        // The feed going away passes through and starts over.
        assert_eq!(combat_fresh("null", &mut sent).as_deref(), Some("null"));
        assert_eq!(sent, None);
        assert_eq!(seqs(&combat_fresh(&file(2, 1, 2), &mut sent).unwrap()), [1, 2]);
        assert_eq!(combat_fresh("{not json", &mut sent), None);
    }

    /// A host over one bundled theme pack with one font; `off` switches it off in the saved ui.
    fn font_host(off: bool) -> (tempfile::TempDir, PluginHost) {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("forge.pack");
        std::fs::create_dir(&d).unwrap();
        let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
            "../../../crates/axidps-plugins/tests/theme-fixtures.json"
        ))
        .unwrap();
        let mut theme = cases[0]["theme"].clone();
        theme["id"] = "forge".into();
        std::fs::write(d.join("t.json"), theme.to_string()).unwrap();
        std::fs::write(d.join("F.woff2"), b"wOF2abcd").unwrap();
        let m = serde_json::json!({"id": "forge.pack", "name": "n", "version": "1.0.0", "api": 2,
            "windows": [], "themes": ["t.json"], "fonts": ["F.woff2"]});
        std::fs::write(d.join(axidps_plugins::MANIFEST_FILE), m.to_string()).unwrap();
        let host = PluginHost {
            bundled: t.path().to_path_buf(),
            user: None,
            state: Arc::default(),
            dev: false,
            store: None,
        };
        if off {
            host.state.set_saved(serde_json::json!({"forge.pack": {"enabled": false}}));
        }
        (t, host)
    }

    #[test]
    fn scan_sends_pack_fonts_after_the_plugin_list() {
        let (_t, host) = font_host(false);
        let call = host.scan();
        let (plugins, fonts) = call.split_once(";").unwrap();
        assert!(plugins.starts_with("axidps.plugins("), "{call}");
        assert!(fonts.starts_with("axidps.packFonts([{\"plugin\":"), "{fonts}");
        assert!(fonts.contains("\"family\":\"axp-forge.pack-F\""), "{fonts}");
        assert!(fonts.contains("data:font/woff2;base64,"), "{fonts}");
    }

    #[test]
    fn scan_sends_no_fonts_for_a_pack_that_is_off() {
        let (_t, host) = font_host(true);
        assert!(host.scan().ends_with(";axidps.packFonts([])"));
    }

    #[test]
    fn scan_lists_no_themes_for_a_pack_that_is_off() {
        let (_t, host) = font_host(true);
        let call = host.scan();
        assert!(call.contains("\"themes\":[]"), "{call}");
        assert!(!call.contains("\"forge\""), "{call}");
        let (_t, host) = font_host(false);
        assert!(host.scan().contains("\"id\":\"forge\""));
    }

    fn files_manifest(perms: &str) -> Manifest {
        let j = format!(
            r#"{{"id":"a.a","name":"A","version":"1.0.0","author":"x","api":1,"permissions":[{perms}],
            "network":["github.com"],"windows":[{{"id":"w","title":"W","entry":"w.html"}}]}}"#
        );
        axidps_plugins::manifest::parse(j.as_bytes(), std::path::Path::new("/tmp/a.a")).expect("manifest")
    }

    #[test]
    fn import_needs_a_recent_click() {
        let now = Instant::now();
        let import = || files::Job::Import { n: 1, plugin: "a.a".into(), path: "x".into() };
        assert_eq!(files_gate(import(), None, now).err().as_deref(), Some("needs a click"));
        let old = now.checked_sub(std::time::Duration::from_secs(60));
        assert_eq!(files_gate(import(), old, now).err().as_deref(), Some("needs a click"));
        assert!(matches!(files_gate(import(), Some(now), now), Ok(files::Job::Import { .. })));
        // Other calls never need one.
        let list = files::Job::List { n: 2, plugin: "a.a".into(), path: String::new() };
        assert!(matches!(files_gate(list, None, now), Ok(files::Job::List { .. })));
    }

    #[test]
    fn files_job_checks_the_manifest_not_the_page() {
        use serde_json::json;
        let with = || Some(files_manifest("\"files\""));
        let ask = |v: serde_json::Value| v;
        let list = ask(json!({"n": 1, "plugin": "a.a", "op": "list", "path": ""}));
        assert!(matches!(files_job(1, &list, with(), true), Ok(files::Job::List { .. })));
        assert_eq!(files_job(1, &list, Some(files_manifest("\"fight\"")), true).err().as_deref(), Some("no files permission"));
        assert_eq!(files_job(1, &list, None, true).err().as_deref(), Some("no files permission"));
        assert_eq!(files_job(1, &list, with(), false).err().as_deref(), Some("no storage"));
        let dl = ask(json!({"n": 2, "plugin": "a.a", "op": "download", "path": "p", "url": "https://github.com/x", "network": ["evil.example"]}));
        match files_job(2, &dl, with(), true) {
            Ok(files::Job::Download { network, .. }) => assert_eq!(network, ["github.com"]),
            _ => panic!("download"),
        }
        let bogus = ask(json!({"n": 3, "plugin": "a.a", "op": "bogus", "path": "p"}));
        assert_eq!(files_job(3, &bogus, with(), true).err().as_deref(), Some("bad request"));
        let big = "A".repeat((axidps_plugins::files::MAX_WRITE + 1000) / 3 * 4);
        let w = ask(json!({"n": 4, "plugin": "a.a", "op": "write", "path": "p", "data": big}));
        assert_eq!(files_job(4, &w, with(), true).err().as_deref(), Some("too big"));
        let ok = ask(json!({"n": 5, "plugin": "a.a", "op": "write", "path": "p", "data": "aGk="}));
        assert!(matches!(files_job(5, &ok, with(), true), Ok(files::Job::Write { data, .. }) if data == b"hi"));
    }

    #[test]
    fn devtools_only_when_asked_for_in_developer_mode() {
        use serde_json::json;
        assert!(!devtools_of(&json!({"dev": true})));
        assert!(!devtools_of(&json!({"devtools": true})));
        assert!(!devtools_of(&json!({"dev": false, "devtools": true})));
        assert!(!devtools_of(&json!({"dev": true, "devtools": "yes"})));
        assert!(devtools_of(&json!({"dev": true, "devtools": true})));
    }

    #[test]
    fn trail_clear_is_on_unless_turned_off() {
        assert_eq!(trail_clear_of(&serde_json::json!({})), TRAIL_CLEAR_M);
        assert_eq!(trail_clear_of(&serde_json::json!({"trailClear": true})), TRAIL_CLEAR_M);
        assert_eq!(trail_clear_of(&serde_json::json!({"trailClear": "no"})), TRAIL_CLEAR_M);
        assert_eq!(trail_clear_of(&serde_json::json!({"trailClear": false})), 0.0);
    }

    #[test]
    fn layer_job_checks_the_manifest_not_the_page() {
        use serde_json::json;
        use layers::LayerJob;
        let with = |p: &str| Some(files_manifest(p));
        let begin = json!({"op": "begin", "plugin": "a.a", "name": "packs", "map": 15, "n": 4, "files": true});
        // A plugin without world is refused; the page's own `files` claim means nothing.
        assert_eq!(layer_job(&begin, with("\"fight\"")).err().as_deref(), Some("no world permission"));
        assert_eq!(layer_job(&begin, None).err().as_deref(), Some("no world permission"));
        match layer_job(&begin, with("\"world\"")) {
            Ok(LayerJob::Begin { plugin, name, map, n, files }) => assert_eq!((plugin.as_str(), name.as_str(), map, n, files), ("a.a", "packs", 15, 4, false)),
            other => panic!("{other:?}"),
        }
        assert!(matches!(layer_job(&begin, with("\"world\",\"files\"")), Ok(LayerJob::Begin { files: true, .. })));
        let bad_map = json!({"op": "begin", "plugin": "a.a", "name": "p", "map": -1, "n": 4});
        assert_eq!(layer_job(&bad_map, with("\"world\"")).err().as_deref(), Some("bad request"));
        let icons = json!({"op": "icons", "plugin": "a.a", "name": "p", "items": [{"id": 1}]});
        assert!(matches!(layer_job(&icons, with("\"world\"")), Ok(LayerJob::Icons { items, .. }) if items.len() == 1));
        let hide = json!({"op": "hide", "plugin": "a.a", "name": "p", "ids": [1, 2, "x", -3]});
        assert!(matches!(layer_job(&hide, with("\"world\"")), Ok(LayerJob::Hide { ids, .. }) if ids == [1, 2]));
        let commit = json!({"op": "commit", "plugin": "a.a", "name": "p", "n": 9});
        assert!(matches!(layer_job(&commit, with("\"world\"")), Ok(LayerJob::Commit { n: 9, .. })));
        assert_eq!(layer_job(&commit, None).err().as_deref(), Some("no world permission"));
        // A plugin's layers go whatever its manifest says (it may have just been disabled).
        let drop = json!({"op": "drop", "plugin": "a.a"});
        assert!(matches!(layer_job(&drop, None), Ok(LayerJob::Drop { plugin }) if plugin == "a.a"));
        assert_eq!(layer_job(&json!({"op": "bogus", "plugin": "a.a", "name": "p"}), with("\"world\"")).err().as_deref(), Some("bad request"));
    }

    #[test]
    fn a_full_queue_never_commits_a_set_with_chunks_missing() {
        use serde_json::json;
        let mut q = LayerQueue::default();
        let msg = |op: &str, plugin: &str| json!({"op": op, "plugin": plugin, "name": "p", "n": 5});
        q.push(&msg("begin", "a.a"), 10);
        q.push(&msg("begin", "b.b"), 10);
        while q.q.len() < LAYER_QUEUE {
            q.push(&msg("hide", "c.c"), 10);
        }
        // Full: a's chunk is lost, b's set had no chunk to lose; hide/show/clear are dropped.
        q.push(&msg("icons", "a.a"), 10);
        q.push(&msg("hide", "c.c"), 10);
        assert_eq!(q.q.len(), LAYER_QUEUE);
        q.push(&msg("commit", "a.a"), 10);
        q.push(&msg("commit", "b.b"), 10);
        let ops: Vec<_> = q.q[LAYER_QUEUE..].iter().map(|m| m["op"].as_str().unwrap()).collect();
        assert_eq!(ops, ["busy", "commit"]);
        assert_eq!(q.q[LAYER_QUEUE]["plugin"], "a.a");
        assert_eq!(q.q[LAYER_QUEUE]["n"], 5);
        // Taking the queue empties it (and its bytes) but keeps what is poisoned.
        let fill = |q: &mut LayerQueue| {
            while q.q.len() < LAYER_QUEUE {
                q.push(&json!({"op": "hide"}), 10);
            }
        };
        assert_eq!(q.take().len(), LAYER_QUEUE + 2);
        assert_eq!((q.q.len(), q.bytes), (0, 0));
        // A begin lost to the cap poisons too, and a later clean set is not poisoned.
        fill(&mut q);
        q.push(&msg("begin", "d.d"), 10);
        q.push(&msg("commit", "d.d"), 10);
        assert_eq!(q.q[LAYER_QUEUE]["op"], "busy");
        q.take();
        q.push(&msg("begin", "d.d"), 10);
        q.push(&msg("commit", "d.d"), 10);
        assert_eq!(q.q[1]["op"], "commit");
        q.take();
        // A drop is never lost.
        fill(&mut q);
        q.push(&json!({"op": "drop", "plugin": "a.a"}), 10);
        assert_eq!(q.q.last().unwrap()["op"], "drop");
    }

    #[test]
    fn the_layer_queue_is_bounded_by_bytes_too() {
        use serde_json::json;
        let mut q = LayerQueue::default();
        let msg = |op: &str| json!({"op": op, "plugin": "a.a", "name": "p", "n": 5});
        q.push(&msg("begin"), 100);
        // Three big chunks fit, the fourth would pass LAYER_QUEUE_BYTES: the set is poisoned.
        let big = LAYER_QUEUE_BYTES / 4;
        for _ in 0..4 {
            q.push(&msg("trails"), big);
        }
        assert_eq!(q.q.len(), 4, "few messages, but too many bytes");
        assert!(q.bytes <= LAYER_QUEUE_BYTES);
        q.push(&msg("commit"), 100);
        assert_eq!(q.q.last().unwrap()["op"], "busy");
        // Taken by the main thread: room again.
        q.take();
        q.push(&msg("begin"), 100);
        q.push(&msg("trails"), big);
        q.push(&msg("commit"), 100);
        assert_eq!(q.q.iter().map(|m| m["op"].as_str().unwrap()).collect::<Vec<_>>(), ["begin", "trails", "commit"]);
    }

    #[test]
    fn layer_call_js_is_one_safe_call() {
        let evil = "bad \" </script> \u{2028} \u{2029} \\";
        let js = layer_call_js(&layers::LayerDone { n: 7, result: Err(evil.into()) });
        assert!(!js.contains('\u{2028}') && !js.contains('\u{2029}') && !js.contains("</script>"), "{js}");
        assert_eq!(js.lines().count(), 1);
        let arg = js.rsplit(", ").next().unwrap().trim_end_matches(')');
        assert_eq!(serde_json::from_str::<String>(arg).unwrap(), evil);
        let ok = layer_call_js(&layers::LayerDone { n: 8, result: Ok(serde_json::json!({"icons": 2})) });
        assert!(ok.contains("layer(8, {\"icons\":2}, null)"), "{ok}");
    }

    #[test]
    fn files_call_js_is_one_safe_call() {
        let evil = "bad \" </script> \u{2028} \u{2029} \\";
        let js = files_call_js(&files::Call::Done { n: 7, result: Err(evil.into()) });
        assert!(!js.contains('\u{2028}') && !js.contains('\u{2029}') && !js.contains("</script>"), "{js}");
        assert_eq!(js.lines().count(), 1);
        let arg = js.rsplit(", ").next().unwrap().trim_end_matches(')');
        assert_eq!(serde_json::from_str::<String>(arg).unwrap(), evil);
    }

    #[test]
    fn hotkeys_of_reads_the_page() {
        let h = hotkeys_of(&serde_json::json!({"keys": ["F7", "Ctrl+K", "nope", "F7", 3], "capture": true}));
        assert_eq!(h.keys, vec![0x76, fmt::HK_CTRL | 0x4B]);
        assert!(h.capture);
        assert_eq!(hotkeys_of(&serde_json::json!(null)), fmt::Hotkeys::default());
        assert_eq!(axidps_plugins::hotkey::CTRL, fmt::HK_CTRL);
        assert_eq!(axidps_plugins::hotkey::SHIFT, fmt::HK_SHIFT);
        assert_eq!(axidps_plugins::hotkey::ALT, fmt::HK_ALT);
    }

    #[test]
    fn hotkeys_of_reads_pass() {
        let h = hotkeys_of(&serde_json::json!({"keys": ["F", "Ctrl+K"], "pass": ["F"]}));
        assert!(h.keys.contains(&(0x46 | fmt::HK_PASS)), "{:x?}", h.keys);
        assert!(h.keys.contains(&(fmt::HK_CTRL | 0x4B)), "{:x?}", h.keys);
        assert_eq!(h.keys.len(), 2);
        let h = hotkeys_of(&serde_json::json!({"keys": ["Ctrl+K"], "pass": ["F", "Ctrl+K"]}));
        assert_eq!(h.keys, vec![fmt::HK_CTRL | 0x4B | fmt::HK_PASS], "a pass name not in keys adds nothing");
    }

    #[test]
    fn pass_bit_only_for_a_dll_that_knows_it() {
        let h = fmt::Hotkeys { keys: vec![0x46 | fmt::HK_PASS, fmt::HK_CTRL | 0x4B], capture: true };
        let old = hotkeys_for_dll(&h, fmt::CAP_HOTKEYS);
        assert_eq!(old.keys, vec![0x46, fmt::HK_CTRL | 0x4B]);
        assert!(old.capture);
        assert_eq!(hotkeys_for_dll(&h, fmt::CAP_HOTKEYS | fmt::CAP_PASS_THROUGH), h);
    }

    #[test]
    fn log_dir_of_takes_one_absolute_path() {
        let abs = if cfg!(windows) { r"D:\Logs\GW2" } else { "/data/gw2 logs" };
        assert_eq!(log_dir_of(Some(&format!("  \"{abs}\"\n"))), Ok(std::path::PathBuf::from(abs)));
        assert_eq!(log_dir_of(Some(abs)), Ok(std::path::PathBuf::from(abs)));
        for bad in [None, Some(""), Some("  "), Some("logs"), Some("\"\"")] {
            assert!(log_dir_of(bad).is_err(), "{bad:?}");
        }
        assert!(log_dir_of(Some(&format!("{abs}\n{abs}"))).is_err());
    }

    #[test]
    fn own_keys_of_reads_the_page() {
        let k = own_keys_of(&serde_json::json!({"hub": "F7", "hide": "", "edit": "Alt+Shift+L"}));
        assert_eq!(k, fmt::OwnKeys { hub: 0x76, hide: 0, edit: fmt::HK_ALT | fmt::HK_SHIFT | 0x4C });
        assert_eq!(own_keys_of(&serde_json::json!({"hub": "Shift+Alt+M", "hide": "Shift+Alt+H", "edit": "Shift+Alt+L"})), fmt::OwnKeys::default());
        assert_eq!(own_keys_of(&serde_json::json!({"hub": "nope"})), fmt::OwnKeys { hub: 0, hide: 0, edit: 0 });
    }

    #[test]
    fn game_call_reads_the_state_and_ui() {
        let ui = fmt::GameUi {
            known: true,
            ui_state: 1 | 1 << 5,
            uisz: 2,
            dpi: 150,
            ..Default::default()
        };
        let g = fmt::GameState {
            map_type: 11,
            mount: 0,
            in_world: true,
        };
        let c = game_call(Some(g), Some(1099), &ui, (2560, 1440), None);
        let j = c.split_once("game(").unwrap().1.trim_end_matches(')');
        let j: serde_json::Value = serde_json::from_str(j).unwrap();
        assert_eq!(
            j,
            serde_json::json!({"map": 1099, "type": 11, "mode": "wvw", "in_world": true,
                "map_open": true, "typing": true, "combat": false, "mount": 0,
                "ui_size": "large", "ui_scale": 1.66, "screen": {"w": 2560, "h": 1440},
                "character": null, "shard": null})
        );
        // An older DLL: no state word, so no type, mode or mount; in the world as the UI says.
        let old = game_call(None, None, &fmt::GameUi::default(), (0, 0), None);
        assert!(old.contains(r#""mode":null"#), "{old}");
        assert!(old.contains(r#""in_world":false"#), "{old}");
        assert!(old.contains(r#""map_open":false"#) && old.contains(r#""map":null"#), "{old}");
        assert!(old.contains(r#""ui_scale":null"#) && old.contains(r#""screen":null"#), "{old}");
    }

    #[test]
    fn game_call_has_character_and_shard() {
        let who = fmt::Identity { seq: 1, shard: 77, name: "Zoë".into() };
        let c = game_call(None, None, &fmt::GameUi::default(), (0, 0), Some(&who));
        let j = c.split_once("game(").unwrap().1.trim_end_matches(')');
        let j: serde_json::Value = serde_json::from_str(j).unwrap();
        assert_eq!(j["character"], "Zoë");
        assert_eq!(j["shard"], 77);
        let none = game_call(None, None, &fmt::GameUi::default(), (0, 0), None);
        assert!(none.contains(r#""character":null"#) && none.contains(r#""shard":null"#), "{none}");
    }

    #[test]
    fn identity_read_keeps_an_agreeing_pair() {
        let mut b = vec![0u8; fmt::IDENTITY_OFF + fmt::IDENTITY_LEN];
        let who = fmt::Identity { seq: 3, shard: 9, name: "Zoë Æther".into() };
        assert_eq!(identity_of(&b, fmt::CAP_IDENTITY), None, "seq 0");
        for (i, w) in who.encode().iter().enumerate() {
            let o = fmt::IDENTITY_OFF + i * 4;
            b[o..o + 4].copy_from_slice(&w.to_le_bytes());
        }
        assert_eq!(identity_of(&b, fmt::CAP_IDENTITY), Some(who));
        assert_eq!(identity_of(&b, 0), None, "no capability bit");
        assert_eq!(identity_of(&b, fmt::CAP_IDENTITY - 1), None);
    }

    #[test]
    fn last_identity_survives_a_none_read() {
        let a = fmt::Identity { seq: 1, shard: 2, name: "A".into() };
        let mut last = None;
        keep_identity(&mut last, None);
        assert_eq!(last, None);
        keep_identity(&mut last, Some(a.clone()));
        keep_identity(&mut last, None);
        assert_eq!(last, Some(a));
        let b = fmt::Identity { seq: 2, shard: 3, name: "B".into() };
        keep_identity(&mut last, Some(b.clone()));
        assert_eq!(last, Some(b));
    }

    #[test]
    fn clash_call_splits_the_word() {
        let c = clash_call(1 | (2 << fmt::CLASH_OFF_SHIFT) | 0x80, fmt::CAP_ADDON_OFF);
        assert!(c.contains(r#"{"on":1,"off":2,"can":true}"#), "{c}");
        assert!(clash_call(3, 0).contains(r#"{"on":3,"off":0,"can":false}"#));
    }

    #[test]
    fn input_js_forwards_page_calls() {
        let named = |k, n: &str, x, y, b| {
            let mut i = fmt::Input::new(k, b, x, y, 0.0);
            i = i.named(n);
            input_js(&i)
        };
        assert_eq!(named(fmt::kind::MOVED, "meter", 10.0, 20.0, 0).as_deref(), Some(r#"axidps.moved("meter", 10, 20)"#));
        assert_eq!(
            named(fmt::kind::DRAG, "meter", 10.0, -20.0, fmt::pack_grab(5, 300)).as_deref(),
            Some(r#"axidps.dragging("meter", 10, -20, 5, 300)"#)
        );
        assert_eq!(named(fmt::kind::PULL, "g1", 3.0, 4.0, 0).as_deref(), Some(r#"axidps.pull("g1", 3, 4)"#));
        assert_eq!(named(fmt::kind::PULL_END, "g1", 3.0, 4.0, 0).as_deref(), Some(r#"axidps.pullEnd("g1", 3, 4)"#));
        assert_eq!(named(fmt::kind::DISMISS, "", 0.0, 0.0, 0).as_deref(), Some("axidps.dismiss()"));
        assert_eq!(named(fmt::kind::HUB, "", 0.0, 0.0, 0).as_deref(), Some("axidps.hub()"));
        assert_eq!(named(fmt::kind::KEY, "a\"", 0.0, 0.0, 0).as_deref(), Some(r#"axidps.key("a\"")"#));
        assert_eq!(
            named(fmt::kind::HOTKEY, "", 0.0, 0.0, fmt::HK_CTRL | 0x4B).as_deref(),
            Some(r#"axidps.hotkey("Ctrl+K")"#)
        );
        assert_eq!(named(fmt::kind::HOTKEY, "", 0.0, 0.0, 0), None, "no key, no call");
        assert_eq!(
            named(fmt::kind::HOTKEY_SET, "", 0.0, 0.0, 0x76).as_deref(),
            Some(r#"axidps.hotkeySet("F7")"#)
        );
        assert_eq!(named(fmt::kind::HOTKEY_SET, "", 0.0, 0.0, 0).as_deref(), Some("axidps.hotkeySet(null)"));
        assert_eq!(named(fmt::kind::LEGACY_POS, "", 7.0, 8.0, 0).as_deref(), Some("axidps.legacy(7, 8)"));
        assert_eq!(named(fmt::kind::MOVE, "", 1.0, 1.0, 0), None);
    }

    #[test]
    fn build_json_uses_api_names_and_drops_empties() {
        use fmt::build::*;
        assert_eq!(build_call(None), "window.axidps && window.axidps.build && window.axidps.build(null)");
        let mut b = Build {
            profession: 1,
            specializations: [
                Spec { id: 42, traits: [1, 0, 3] },
                Spec::default(),
                Spec { id: 27, traits: [4, 5, 6] },
            ],
            skills: Skills {
                weapon: [1, 2, 3, 4, 5],
                heal: 9083,
                utilities: [9153, 0, 9093],
                elite: 0,
                profession: [9112, 9115, 9118, 0, 0],
            },
            weapon_set: WEAPON_SET_AQUATIC_B,
            ..Build::default()
        };
        b.push_equipment(Equip { slot: slot::HELM, item: 48079, stats: 1130, upgrades: [24836, 0], infusions: [0, 49432, 0] });
        b.push_equipment(Equip { slot: slot::RELIC, item: 100, stats: 0, upgrades: [0; 2], infusions: [0; 3] });
        b.push_equipment(Equip { slot: 0, item: 7, ..Equip::default() });
        b.push_equipment(Equip { slot: slot::BOOTS, item: 0, ..Equip::default() });
        assert_eq!(build_json(Some(&b)), serde_json::json!({
            "profession": "Guardian",
            "specializations": [{"id": 42, "traits": [1, null, 3]}, {"id": null, "traits": [null, null, null]},
                {"id": 27, "traits": [4, 5, 6]}],
            "skills": {"heal": 9083, "utilities": [9153, null, 9093], "elite": null, "weapon": [1, 2, 3, 4, 5],
                "profession": [9112, 9115, 9118, null, null]},
            "weaponSet": "AquaticB",
            "underwater": false,
            "equipment": [
                {"slot": "Helm", "id": 48079, "stats": 1130, "upgrades": [24836], "infusions": [49432]},
                {"slot": "Relic", "id": 100, "stats": null, "upgrades": [], "infusions": []},
            ],
        }));
        b.profession = 0;
        b.weapon_set = WEAPON_SET_UNKNOWN;
        let j = build_json(Some(&b));
        assert_eq!(j["profession"], serde_json::Value::Null);
        assert_eq!(j["weaponSet"], serde_json::Value::Null);
    }

    fn table(wins: &[(&str, i32, i32, i32, i32)]) -> Table {
        Table {
            windows: wins
                .iter()
                .map(|&(name, x, y, w, h)| {
                    let mut win = ShmWindow {
                        atlas: Rect::new(x, y, w, h),
                        ..Default::default()
                    };
                    win.set_name(name);
                    win
                })
                .collect(),
            ..Default::default()
        }
    }

    // Windows reports a wheel turned away from the player (scroll up) as positive notches, and
    // Servo's WheelDelta has the same sign (it negates it for both the DOM deltaY and scrolling).
    #[test]
    fn wheel_up_scrolls_up() {
        assert_eq!(wheel_delta_y(1.0), 76.0);
        assert_eq!(wheel_delta_y(-2.0), -152.0);
    }

    #[test]
    fn parse_windows_reads_the_snap_gap() {
        let gap = |v: serde_json::Value| parse_windows(&v).map(|t| t.gap());
        assert_eq!(gap(serde_json::json!({"windows": []})), Some(fmt::DEFAULT_SNAP_GAP));
        assert_eq!(gap(serde_json::json!({"windows": [], "snap_gap": 0})), Some(0));
        assert_eq!(gap(serde_json::json!({"windows": [], "snap_gap": 14})), Some(14));
        assert_eq!(gap(serde_json::json!({"windows": [], "snap_gap": -3})), Some(0));
        assert_eq!(gap(serde_json::json!({"windows": [], "snap_gap": 500})), Some(fmt::MAX_SNAP_GAP));
    }

    #[test]
    fn parse_windows_reads_table_flags() {
        let flags = |v: serde_json::Value| parse_windows(&v).map(|t| t.flags);
        assert_eq!(flags(serde_json::json!({"windows": []})), Some(0));
        assert_eq!(
            flags(serde_json::json!({"windows": [], "hide_zones": true})),
            Some(fmt::TABLE_HIDE_ZONES)
        );
        assert_eq!(
            flags(serde_json::json!({"windows": [], "text_focus": true})),
            Some(fmt::TABLE_TEXT_FOCUS)
        );
        assert_eq!(
            flags(serde_json::json!({"windows": [], "hide_zones": true, "text_focus": true})),
            Some(fmt::TABLE_HIDE_ZONES | fmt::TABLE_TEXT_FOCUS)
        );
        assert_eq!(
            flags(serde_json::json!({"windows": [], "text_focus": 1})),
            Some(0)
        );
        assert_eq!(
            flags(serde_json::json!({"windows": [], "click_keys": "alt+shift"})),
            Some(fmt::TABLE_CLICK_ALT | fmt::TABLE_CLICK_SHIFT)
        );
        assert_eq!(
            flags(serde_json::json!({"windows": [], "click_keys": "ctrl"})),
            Some(fmt::TABLE_CLICK_CTRL)
        );
        assert_eq!(flags(serde_json::json!({"windows": [], "click_keys": ""})), Some(0));
        assert_eq!(flags(serde_json::json!({"windows": [], "click_keys": "meta"})), Some(0));
    }

    #[test]
    fn remap_follows_the_window_to_its_latest_place() {
        // p1 grew from 100 to 300 wide since the DLL read the table: p2 moved right.
        let published = table(&[("meter", 0, 0, 200, 100), ("p1", 204, 0, 100, 50), ("p2", 308, 0, 80, 40)]);
        let latest = table(&[("meter", 0, 0, 200, 100), ("p1", 204, 0, 300, 50), ("p2", 508, 0, 80, 40)]);
        let r = |x, y| remap(x, y, Some(&published), Some(&latest));
        assert_eq!(r(320.0, 10.0), (520.0, 10.0), "a click aimed at p2 lands in p2");
        assert_eq!(r(210.5, 20.5), (210.5, 20.5), "p1 didn't move");
        assert_eq!(r(50.0, 50.0), (50.0, 50.0), "the meter didn't move");
        assert_eq!(r(1000.0, 1000.0), (1000.0, 1000.0), "in no window: unchanged");
        assert_eq!(r(388.0, 10.0), (388.0, 10.0), "just past p2's right edge: in no window");
        // p2 closed since.
        let gone = table(&[("meter", 0, 0, 200, 100), ("p1", 204, 0, 300, 50)]);
        assert_eq!(remap(320.0, 10.0, Some(&published), Some(&gone)), (320.0, 10.0));
        // Nothing published yet, or no report: unchanged.
        assert_eq!(remap(320.0, 10.0, None, Some(&latest)), (320.0, 10.0));
        assert_eq!(remap(320.0, 10.0, Some(&published), None), (320.0, 10.0));
        // Wrapped to the next row.
        let wrapped = table(&[("meter", 0, 0, 200, 100), ("p1", 204, 0, 1800, 50), ("p2", 0, 104, 80, 40)]);
        assert_eq!(remap(310.0, 39.0, Some(&published), Some(&wrapped)), (2.0, 143.0));
    }

    #[test]
    fn user_plugins_never_from_the_working_directory() {
        assert_eq!(user_plugins_dir(None, None), None);
        assert_eq!(
            user_plugins_dir(None, Some(PathBuf::from("/c/axidps"))),
            Some(PathBuf::from("/c/axidps/plugins"))
        );
        assert_eq!(
            user_plugins_dir(Some(PathBuf::from("/p")), None),
            Some(PathBuf::from("/p"))
        );
        // No player folder lists nothing, whatever the working directory holds.
        let (list, log) = axidps_plugins::scan::scan_logged(
            std::path::Path::new("/nonexistent-axidps-bundled"),
            std::path::Path::new(""),
        );
        assert!(list.is_empty() && log.is_empty(), "{log:?}");
    }
}
