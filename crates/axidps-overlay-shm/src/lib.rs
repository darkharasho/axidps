//! Shared memory between the overlay host (`apps/axidps-overlay`, Servo) and the DLL,
//! version 3, plus the window snapping both rely on.
//!
//! ```text
//! 0     u32 magic, u32 version, u32 max_w, u32 max_h (atlas buffer size)
//! 16    u64 seq (completed frames; latest is buffer seq&1)
//! 24    u32 paint_us, u32 read_us, u64 frame being written (host; 0 from older hosts),
//!       u64 host heartbeat ms
//! 48    u64 input write counter (DLL), u64 input read counter (host)
//! 64    input ring: RING entries of INPUT_LEN bytes (see `Input`)
//! 12352 DLL -> host: u64 DLL heartbeat (frames presented), u32 screen_w, u32 screen_h,
//!       u32 edit (1 while the DLL is in edit mode)
//! 12372 DLL -> host: the game's UI from MumbleLink (see `GameUi`): u32 bit 31 known | uiState,
//!       u32 interface size (0 small .. 3 larger), u16 compass width, u16 compass height
//! 12384 DLL -> host: performance over the last second (see `Perf`): u32 frames per second,
//!       u32 ping ms, u32 server ticks per second (each 0 while unknown)
//! 12416 window table of buffer 0, 13504 of buffer 1 (see `Table`): u32 count, u32 edit_seq,
//!       u32 table flags (`TABLE_HIDE_ZONES`, `TABLE_TEXT_FOCUS`, `TABLE_SNAP_GAP`, `TABLE_CLICK_*`),
//!       u32 snap gap,
//!       then per window name[16],
//!       i32 atlas x/y/w/h, i32 sx/sy, i32 drag x/y/w/h, u32 flags, u8 radius, u8 blur, u16 pad
//! 14592 DLL -> host: the player's pose from MumbleLink (see `Pose`): u32 seq (0 = none yet,
//!       bumped each write), u32 map id, then f32 avatar position and front, camera position and
//!       front (3 each, Mumble's metres and axes), f32 vertical fov (radians). Older DLLs leave
//!       it zero.
//! 14656 DLL -> host: u32 capabilities (`CAP_*`; 0 from older DLLs)
//! 14660 DLL -> host: u32 addon clashes (`CLASH_*`): another addon is loaded that stops one of
//!       ours, and the player has ours turned on (0 from older DLLs); the same bits shifted by
//!       `CLASH_OFF_SHIFT` are the addons the DLL turns off at the next game start
//! 14664 host -> DLL: u32 the addons to turn off at the next game start: `CLASH_OFF_ASK` | the
//!       `CLASH_*` bits, written when the player asks (0 = nothing asked)
//! 14668 DLL -> host: what the game is doing (see `GameState`): u32 bit 31 known, bit 30 in the
//!       world (not a loading screen or menu), bits 8..15 mount, bits 0..7 MumbleLink map type
//!       (0 from older DLLs)
//! 14720 DLL -> host: the player's build (see `build`): u32 seq (seqlock, odd while writing,
//!       0 = never written), then gear, specializations and traits and the skill bar as game
//!       ids, `build::BUILD_LEN` bytes in all. Older DLLs leave it zero.
//! 15616 host -> DLL: the plugin hotkeys (see `Hotkeys`): u32 bits 0..7 count, bit 31 capture
//!       the next key, then `MAX_HOTKEYS` u32 key words (virtual-key code | `HK_*` modifiers |
//!       `HK_PASS`)
//! 15880 host -> DLL: axidps's own keys (see `OwnKeys`): u32 bit 31 written, then the key words
//!       of the hub, hide and move keys (0 = none). Older hosts leave it zero: the DLL keeps
//!       Alt+Shift+M, H and L.
//! 15904 DLL -> host: your character (see `Identity`): u32 seq (0 = none yet, written last),
//!       u32 shard, u32 name length, 64 bytes UTF-8 name. Older DLLs leave it zero.
//! 16384 frame buffers 0 and 1: max_w x max_h RGBA8 premultiplied, row stride max_w*4
//! ```
//!
//! Every multi-byte value is little-endian. Only the window rects of a buffer are meaningful;
//! the rest of the atlas is undefined.

pub mod atlas;
pub mod build;
pub mod cursors;
pub mod layers;
pub mod outline;
pub mod texstyle;
pub mod world;

pub const MAGIC: u32 = 0x5645_4f41; // public-check:ok
pub const VERSION: u32 = 3;
pub const MAX_W: u32 = 2048;
pub const MAX_H: u32 = 2048;

pub const SEQ_OFF: usize = 16;
pub const PAINT_US_OFF: usize = 24;
pub const READ_US_OFF: usize = 28;
/// The seq of the frame the host is writing, stored before it touches the buffer (see
/// [`frame_torn`]).
pub const WRITING_OFF: usize = 32;
pub const HOST_HB_OFF: usize = 40;
pub const IN_WRITE_OFF: usize = 48;
pub const IN_READ_OFF: usize = 56;
pub const RING_OFF: usize = 64;
pub const RING: u64 = 256;
pub const INPUT_LEN: usize = 48;
pub const DLL_HB_OFF: usize = 12352;
pub const SCREEN_OFF: usize = 12360;
pub const EDIT_OFF: usize = 12368;
pub const GAMEUI_OFF: usize = 12372;
pub const PERF_OFF: usize = 12384;
pub const TABLE_OFF: [usize; 2] = [12416, 13504];
pub const POSE_OFF: usize = 14592;
pub const POSE_WORDS: usize = 15;
pub const DLL_CAPS_OFF: usize = 14656;
/// The addons that stop one of ours (`CLASH_*` bits).
pub const DLL_CLASH_OFF: usize = 14660;
/// The player's build block (`build`).
pub const BUILD_OFF: usize = 14720;
/// DLL capability: it draws world markers from a `FLAG_WORLD` sprite sheet. A host only reports
/// that sheet to a DLL with this set; an older one would draw the sheet as a window.
pub const CAP_WORLD: u32 = 1;
/// DLL capability: it draws world layers (icons and trails) from `axidps-layers` and
/// `axidps-atlas`.
pub const CAP_LAYERS: u32 = 32;
/// DLL capability: it turns clashing addons off at the next start when `HOST_CLASH_OFF` asks.
pub const CAP_ADDON_OFF: u32 = 2;
/// DLL capability: it carries out the hub's arcdps and plugin switches at the next start
/// (`axidps_protocol::addons`).
pub const CAP_ADDON_SWITCHES: u32 = 4;
/// Clash: Commander Tag Accessibility is loaded, so a plugin's texture styling stays off.
pub const CLASH_CTA: u32 = 1;
/// Clash: arcdps Player Outline is loaded, so our outline and markers stay off.
pub const CLASH_PLAYER_OUTLINE: u32 = 2;
/// The clashing addons the DLL turns off at the next start sit this far up `DLL_CLASH_OFF`.
pub const CLASH_OFF_SHIFT: u32 = 16;
/// What the player asked to turn off at the next start (`CLASH_OFF_ASK` | `CLASH_*` bits).
pub const HOST_CLASH_OFF: usize = 14664;
/// Set in `HOST_CLASH_OFF` with every ask, so an ask to turn nothing off is not "no ask".
pub const CLASH_OFF_ASK: u32 = 1 << 31;
/// What the game is doing (`GameState`).
pub const GAME_STATE_OFF: usize = 14668;
/// DLL capability: it watches for the plugin hotkeys in `HOTKEYS_OFF`.
pub const CAP_HOTKEYS: u32 = 8;
/// The plugin hotkeys (`Hotkeys`).
pub const HOTKEYS_OFF: usize = 15616;
pub const MAX_HOTKEYS: usize = 64;
/// The modifiers of a hotkey word, above its virtual-key code (`axidps_plugins::hotkey`).
pub const HK_CTRL: u32 = 1 << 8;
pub const HK_SHIFT: u32 = 1 << 9;
pub const HK_ALT: u32 = 1 << 10;
const HK_CAPTURE: u32 = 1 << 31;
/// DLL capability: it takes its own keys from `OWN_KEYS_OFF`.
pub const CAP_OWN_KEYS: u32 = 16;
/// axidps's own keys (`OwnKeys`).
pub const OWN_KEYS_OFF: usize = 15880;
/// DLL capability: it writes your character and shard to `IDENTITY_OFF`.
pub const CAP_IDENTITY: u32 = 64;
/// DLL capability: it lets a hotkey flagged `HK_PASS` reach the game too.
pub const CAP_PASS_THROUGH: u32 = 128;
/// Hotkey word flag: the game gets the key too.
pub const HK_PASS: u32 = 1 << 11;
/// The key part of a hotkey word: the virtual key and its modifiers, without flags.
pub const HK_KEY_MASK: u32 = 0x7ff;
/// Your character and shard (`Identity`).
pub const IDENTITY_OFF: usize = 15904;
/// The longest character name stored, in bytes.
pub const IDENTITY_NAME_MAX: usize = 64;
/// Bytes in the identity block: seq, shard and name length, then the name.
pub const IDENTITY_LEN: usize = 12 + IDENTITY_NAME_MAX;
/// The identity block as u32 words (`Identity::encode`).
pub const IDENTITY_WORDS: usize = IDENTITY_LEN / 4;
const OWN_KEYS_SET: u32 = 1 << 31;
pub const MAX_WINDOWS: usize = 16;
pub const WIN_LEN: usize = 64;
pub const FRAME_OFF: usize = 16384;
pub const FRAME_LEN: usize = (MAX_W * MAX_H * 4) as usize;
pub const FILE_LEN: usize = FRAME_OFF + 2 * FRAME_LEN;

/// Window flag: takes normal input in edit mode (the Layout window) instead of being dragged.
pub const FLAG_EDIT_INTERACTIVE: u32 = 1;
/// Window flag: modal (the hub). Outside edit mode the DLL dims the game behind it, gives it all
/// input, and turns a click outside it or Esc into a `kind::DISMISS`.
pub const FLAG_MODAL: u32 = 2;
/// Window flag: several windows merged into one (the page's merge option). In edit mode a press
/// inside its `drag` rect (its title bar) drags it as usual; a press anywhere else starts a pull:
/// the DLL leaves the window where it is and sends `kind::PULL` on each move and `kind::PULL_END` at
/// the release, never `kind::MOVED`.
pub const FLAG_GROUP: u32 = 4;
/// Window flag: during a pull, take over the drag. The DLL drags this window from the grab point
/// (`drag.x`, `drag.y`, window-local) as if the press had been on it. Ignored outside a pull.
pub const FLAG_GRAB: u32 = 8;
/// Window flag: the world markers' sprite sheet (`world::SHEET`). The DLL never draws it as a
/// window or hands it input; it draws its sprites over the world where `world` markers say.
pub const FLAG_WORLD: u32 = 16;
/// Window flag: clicks pass through (a plugin pop-up). The DLL draws the window but never treats
/// it as under the mouse, so input goes to the game or to whatever lies under it.
pub const FLAG_PASS: u32 = 32;
/// Window flag, with `FLAG_GROUP`: outside edit mode, the page asks that the left press held on
/// this merged window become a pull (the Drag windows option, the press on a table's title bar).
/// At the next move the DLL sends the page `kind::UP` off every window (so nothing is clicked),
/// then pulls from the press point as in edit mode: `kind::PULL` on each move, the `FLAG_GRAB`
/// hand-off, `kind::PULL_END` at the release. Ignored in edit mode and without a held press.
pub const FLAG_PULL: u32 = 64;
/// Window flag: takes clicks even while click-through is on and its keys aren't held (the hub,
/// popped or not). See `clicks_pass`.
pub const FLAG_CLICK: u32 = 128;
/// Window flag: in edit mode its `drag` rect is live (a table's header row, where columns are
/// dragged and resized). A press there goes to the page as outside edit mode; anywhere else it
/// drags the window as usual. Ignored outside edit mode, where `drag` is the drag zone as always.
pub const FLAG_LIVE: u32 = 256;
/// Window flag: its pixels are the same as in the frame published just before this one (same
/// rect, same bytes). A DLL that copied that frame can leave the window as it is in its texture.
/// Older DLLs ignore it and copy every window.
pub const FLAG_SAME: u32 = 512;

/// In edit mode, does a press at (lx, ly) (window-local) on a window with `flags` and `drag` go to
/// the page instead of dragging the window (`FLAG_LIVE`)?
pub fn edit_live(flags: u32, edit: bool, drag: Rect, lx: i32, ly: i32) -> bool {
    edit && flags & FLAG_LIVE != 0 && drag.contains(lx, ly)
}

/// `kind::DRAG`'s `button`: the grab point inside the dragged window, each half clamped to 0-65535.
pub fn pack_grab(gx: i32, gy: i32) -> u32 {
    let c = |v: i32| v.clamp(0, 0xffff) as u32;
    c(gx) | c(gy) << 16
}
pub fn unpack_grab(b: u32) -> (i32, i32) {
    ((b & 0xffff) as i32, (b >> 16) as i32)
}

/// During a pull on window `pulled`, the window that takes the drag over: the first other window
/// with `FLAG_GRAB`, as (key, grab x, grab y). `windows` = (key, flags, drag zone).
pub fn grab_target(
    windows: impl IntoIterator<Item = (u64, u32, Rect)>,
    pulled: u64,
) -> Option<(u64, i32, i32)> {
    windows
        .into_iter()
        .find(|&(k, f, _)| k != pulled && f & FLAG_GRAB != 0)
        .map(|(k, _, d)| (k, d.x, d.y))
}

/// The topmost window under (x, y) that takes the mouse, as its index. `windows` = (rect, flags),
/// bottom to top. A `FLAG_PASS` window never does: clicks pass through it.
pub fn hit_index(windows: impl IntoIterator<Item = (Rect, u32)>, x: i32, y: i32) -> Option<usize> {
    let mut top = None;
    for (i, (r, f)) in windows.into_iter().enumerate() {
        if f & FLAG_PASS == 0 && r.contains(x, y) {
            top = Some(i);
        }
    }
    top
}

/// The window under (x, y) that gets hover, as its index: the one `hit_index` gives, else the
/// topmost `FLAG_PASS` pop-up there. A pop-up shows hover (tooltips) while clicks and the wheel
/// pass through it to the game.
pub fn hover_index(windows: impl IntoIterator<Item = (Rect, u32)> + Clone, x: i32, y: i32) -> Option<usize> {
    hit_index(windows.clone(), x, y).or_else(|| {
        let mut top = None;
        for (i, (r, f)) in windows.into_iter().enumerate() {
            if f & FLAG_PASS != 0 && r.contains(x, y) {
                top = Some(i);
            }
        }
        top
    })
}

/// Table flag: don't draw the game's UI areas in edit mode (the Layout window's switch). Clear
/// in tables from hosts that predate it, so those show them.
pub const TABLE_HIDE_ZONES: u32 = 1;
/// Table flag: a text field in the modal window has focus. While it is set (and the modal is up),
/// the DLL forwards keys as `kind::KEY` and keeps them from the game.
pub const TABLE_TEXT_FOCUS: u32 = 2;
/// Table flag: `Table::snap_gap` holds the gap the page wants between snapped windows. Clear in
/// tables from hosts that predate it (the field was padding), so those keep `DEFAULT_SNAP_GAP`.
pub const TABLE_SNAP_GAP: u32 = 4;
/// Table flags: click-through (Windows > Click through windows). With any of these set, windows
/// let clicks, the wheel and hover through to the game unless every key set is held. Arrange,
/// modal windows and `FLAG_CLICK` windows always take them. Clear from hosts that predate it.
pub const TABLE_CLICK_ALT: u32 = 8;
pub const TABLE_CLICK_CTRL: u32 = 16;
pub const TABLE_CLICK_SHIFT: u32 = 32;
pub const TABLE_CLICK_KEYS: u32 = TABLE_CLICK_ALT | TABLE_CLICK_CTRL | TABLE_CLICK_SHIFT;

/// Whether ordinary windows let the mouse through right now. `held` = the modifier keys down, as
/// `TABLE_CLICK_*` bits; extra keys held don't matter.
pub fn clicks_pass(table_flags: u32, held: u32) -> bool {
    let need = table_flags & TABLE_CLICK_KEYS;
    need != 0 && held & need != need
}
/// The gap between windows snapped side by side when the page names none.
pub const DEFAULT_SNAP_GAP: i32 = 6;
/// The largest snap gap honoured.
pub const MAX_SNAP_GAP: i32 = 64;

/// Input kinds (DLL -> host).
pub mod kind {
    pub const MOVE: u32 = 1;
    pub const DOWN: u32 = 2;
    pub const UP: u32 = 3;
    pub const WHEEL: u32 = 4;
    /// A window was dropped: x/y = its new screen position, name = the window.
    pub const MOVED: u32 = 5;
    /// The v1 ini's meter position (x/y), sent once per host connection.
    pub const LEGACY_POS: u32 = 6;
    /// The DLL entered (button 1) or left (button 0) edit mode by itself (hotkey, Esc).
    pub const EDIT: u32 = 7;
    /// A modal window was dismissed: a click outside it, or Esc.
    pub const DISMISS: u32 = 8;
    /// A key while a text field has focus: name = the character (UTF-8) or one of Backspace,
    /// Delete, ArrowLeft, ArrowRight, Home, End, Enter, Escape.
    pub const KEY: u32 = 9;
    /// A window is being dragged (edit mode): x/y = its position now (snapped), name = the window,
    /// button = the grab point (`pack_grab`). Sent when the position changes.
    pub const DRAG: u32 = 10;
    /// A pull on a `FLAG_GROUP` window: x/y = the pointer, window-local; name = the window.
    pub const PULL: u32 = 11;
    /// The pull ended with the button's release without a hand-off (x/y unused, 0).
    pub const PULL_END: u32 = 12;
    /// The hub hotkey (Alt+Shift+M): open the hub, or close it.
    pub const HUB: u32 = 13;
    /// A plugin hotkey was pressed: button = its word (`Hotkeys`).
    pub const HOTKEY: u32 = 14;
    /// The key pressed while `Hotkeys::capture` was asked: button = its word, 0 for Esc.
    pub const HOTKEY_SET: u32 = 15;
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn i32_at(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

fn name_bytes<const N: usize>(name: &str) -> [u8; N] {
    let mut out = [0u8; N];
    let n = name.len().min(N);
    out[..n].copy_from_slice(&name.as_bytes()[..n]);
    out
}
fn name_str(b: &[u8]) -> &str {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    std::str::from_utf8(&b[..end]).unwrap_or("")
}

/// A screen- or atlas-space rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        // In i64: a far edge past i32::MAX must not wrap.
        let (x, y) = (i64::from(x), i64::from(y));
        x >= i64::from(self.x) && y >= i64::from(self.y) && x < self.right() && y < self.bottom()
    }

    /// The far edges, in i64 so that hostile sizes cannot wrap.
    fn right(&self) -> i64 {
        i64::from(self.x) + i64::from(self.w)
    }

    fn bottom(&self) -> i64 {
        i64::from(self.y) + i64::from(self.h)
    }
}

/// One window in a buffer's table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Window {
    pub name: [u8; 16],
    /// Where the window's pixels are in the atlas buffer.
    pub atlas: Rect,
    /// Saved screen position (top-left), in backbuffer pixels.
    pub sx: i32,
    pub sy: i32,
    /// Drag zone, window-local (the title bar minus its buttons).
    pub drag: Rect,
    pub flags: u32,
    /// Corner radius in pixels: the DLL clips the window (and its backdrop blur) to it.
    pub radius: u8,
    /// Backdrop blur strength behind the window: 0 none, 1 soft, 2 medium, 3 strong.
    pub blur: u8,
}

impl Window {
    pub fn name(&self) -> &str {
        name_str(&self.name)
    }
    pub fn set_name(&mut self, name: &str) {
        self.name = name_bytes(name);
    }
    fn read(b: &[u8]) -> Self {
        let i = |k: usize| i32_at(b, 16 + 4 * k);
        Window {
            name: b[..16].try_into().unwrap(),
            atlas: Rect::new(i(0), i(1), i(2), i(3)),
            sx: i(4),
            sy: i(5),
            drag: Rect::new(i(6), i(7), i(8), i(9)),
            flags: u32_at(b, 56),
            radius: b[60],
            blur: b[61].min(3),
        }
    }
    fn write(&self, b: &mut [u8]) {
        b[..16].copy_from_slice(&self.name);
        let v = [
            self.atlas.x,
            self.atlas.y,
            self.atlas.w,
            self.atlas.h,
            self.sx,
            self.sy,
            self.drag.x,
            self.drag.y,
            self.drag.w,
            self.drag.h,
        ];
        for (k, x) in v.iter().enumerate() {
            b[16 + 4 * k..20 + 4 * k].copy_from_slice(&x.to_le_bytes());
        }
        b[56..60].copy_from_slice(&self.flags.to_le_bytes());
        b[60] = self.radius;
        b[61] = self.blur;
        b[62..64].fill(0);
    }
}

/// A buffer's window table: `u32 count, u32 edit_seq, u32 flags, u32 snap gap`, then
/// `MAX_WINDOWS` entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    /// The page's edit-mode requests: odd = on, even = off. The DLL follows changes.
    pub edit_seq: u32,
    /// `TABLE_HIDE_ZONES`, `TABLE_TEXT_FOCUS`, `TABLE_SNAP_GAP`.
    pub flags: u32,
    /// Pixels between windows snapped side by side; meaningful with `TABLE_SNAP_GAP`.
    pub snap_gap: u32,
    pub windows: Vec<Window>,
}

impl Table {
    /// The gap to keep between snapped windows: the page's (0 to `MAX_SNAP_GAP`), else the default.
    pub fn gap(&self) -> i32 {
        if self.flags & TABLE_SNAP_GAP != 0 {
            (self.snap_gap.min(MAX_SNAP_GAP as u32)) as i32
        } else {
            DEFAULT_SNAP_GAP
        }
    }

    /// Read the table at `TABLE_OFF[b]` of a mapped file (`shm` is the whole file).
    pub fn read(shm: &[u8], b: usize) -> Self {
        let t = &shm[TABLE_OFF[b]..];
        let n = (u32_at(t, 0) as usize).min(MAX_WINDOWS);
        Table {
            edit_seq: u32_at(t, 4),
            flags: u32_at(t, 8),
            snap_gap: u32_at(t, 12),
            windows: (0..n)
                .map(|i| Window::read(&t[16 + i * WIN_LEN..16 + (i + 1) * WIN_LEN]))
                .filter(|w| clip_to_atlas(w.atlas) == Some(w.atlas))
                .collect(),
        }
    }

    pub fn write(&self, shm: &mut [u8], b: usize) {
        let t = &mut shm[TABLE_OFF[b]..TABLE_OFF[b] + 16 + MAX_WINDOWS * WIN_LEN];
        let n = self.windows.len().min(MAX_WINDOWS);
        t[0..4].copy_from_slice(&(n as u32).to_le_bytes());
        t[4..8].copy_from_slice(&self.edit_seq.to_le_bytes());
        t[8..12].copy_from_slice(&self.flags.to_le_bytes());
        t[12..16].copy_from_slice(&self.snap_gap.to_le_bytes());
        for (i, w) in self.windows.iter().take(n).enumerate() {
            w.write(&mut t[16 + i * WIN_LEN..16 + (i + 1) * WIN_LEN]);
        }
    }
}

/// `r` if it lies inside the atlas with a positive size.
pub fn clip_to_atlas(r: Rect) -> Option<Rect> {
    (r.w > 0
        && r.h > 0
        && r.x >= 0
        && r.y >= 0
        && r.right() <= MAX_W as i64
        && r.bottom() <= MAX_H as i64)
        .then_some(r)
}

/// One input ring entry: `u32 kind, u32 button, f32 x, f32 y, f32 wheel, u32 pad, name[24]`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    pub kind: u32,
    pub button: u32,
    pub x: f32,
    pub y: f32,
    pub wheel: f32,
    pub name: [u8; 24],
}

impl Input {
    pub fn new(kind: u32, button: u32, x: f32, y: f32, wheel: f32) -> Self {
        Input {
            kind,
            button,
            x,
            y,
            wheel,
            name: [0; 24],
        }
    }
    pub fn named(mut self, name: &str) -> Self {
        self.name = name_bytes(name);
        self
    }
    pub fn name(&self) -> &str {
        name_str(&self.name)
    }
    pub fn encode(&self) -> [u8; INPUT_LEN] {
        let mut b = [0u8; INPUT_LEN];
        b[0..4].copy_from_slice(&self.kind.to_le_bytes());
        b[4..8].copy_from_slice(&self.button.to_le_bytes());
        b[8..12].copy_from_slice(&self.x.to_le_bytes());
        b[12..16].copy_from_slice(&self.y.to_le_bytes());
        b[16..20].copy_from_slice(&self.wheel.to_le_bytes());
        b[24..48].copy_from_slice(&self.name);
        b
    }
    pub fn decode(b: &[u8]) -> Self {
        Input {
            kind: u32_at(b, 0),
            button: u32_at(b, 4),
            x: f32_at(b, 8),
            y: f32_at(b, 12),
            wheel: f32_at(b, 16),
            name: b[24..48].try_into().unwrap(),
        }
    }
}

/// The counter the DLL writes its next input entry at, from the ring's write and read counters,
/// or `None` while the ring is full (the host is not keeping up). A read counter ahead of the
/// write counter (two game clients pushing to one file can leave it so) restarts writing at the
/// read counter: wrapping it into a huge distance would read as "full" and drop every input.
pub fn input_push_at(write: u64, read: u64) -> Option<u64> {
    if read > write {
        return Some(read);
    }
    (write - read < RING).then_some(write)
}

/// Whether the DLL's copy of frame `seq` (buffer `seq & 1`) may be torn, from `SEQ_OFF` and
/// `WRITING_OFF` read after the copy (behind an acquire fence). The host writes frame `seq + 2`
/// into the same buffer, so the copy is torn once that write may have started.
/// `SEQ_OFF` alone only shows a rewrite that was published: the host stores the next frame's
/// seq at `WRITING_OFF` before it writes, so a rewrite still in progress shows there.
pub fn frame_torn(seq: u64, seq_after: u64, writing_after: u64) -> bool {
    let rewrite = seq.saturating_add(2);
    seq_after >= rewrite || writing_after >= rewrite
}

/// Byte offset of ring slot `n` (a monotonically increasing counter).
pub fn ring_slot(n: u64) -> usize {
    RING_OFF + (n % RING) as usize * INPUT_LEN
}

/// What the game is doing, beyond the UI bits in `GameUi`: the map type and mount from
/// MumbleLink's context, and whether the player is in the world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameState {
    /// MumbleLink's map type (2 PvP, 5 public PvE, 9..=15 WvW, ...), clamped to 255.
    pub map_type: u8,
    /// MumbleLink's mount index: 0 none.
    pub mount: u8,
    /// In the world: not on a loading screen, character select or a menu.
    pub in_world: bool,
}

const GAME_KNOWN: u32 = 1 << 31;
const GAME_IN_WORLD: u32 = 1 << 30;

impl GameState {
    /// The state in `b`, or `None` from an older DLL.
    pub fn read(b: &[u8]) -> Option<Self> {
        Self::decode(u32_at(b, GAME_STATE_OFF))
    }
    /// The state in the word `encode` gives, or `None` for 0.
    pub fn decode(w: u32) -> Option<Self> {
        (w & GAME_KNOWN != 0).then_some(GameState {
            map_type: w as u8,
            mount: (w >> 8) as u8,
            in_world: w & GAME_IN_WORLD != 0,
        })
    }
    pub fn encode(&self) -> u32 {
        GAME_KNOWN
            | if self.in_world { GAME_IN_WORLD } else { 0 }
            | u32::from(self.mount) << 8
            | u32::from(self.map_type)
    }
}

/// The game mode of a MumbleLink map type: `"wvw"`, `"pvp"` or `"pve"` (everything else).
pub fn game_mode(map_type: u32) -> &'static str {
    match map_type {
        9..=15 | 19 => "wvw",
        2 | 6 | 8 => "pvp",
        _ => "pve",
    }
}

/// The keys the DLL watches for the plugins, and whether the hub waits for a key to bind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hotkeys {
    /// Key words: bits 0..7 the virtual-key code, then `HK_CTRL`, `HK_SHIFT`, `HK_ALT`.
    pub keys: Vec<u32>,
    /// The next key press (that isn't only a modifier) goes to the host as `kind::HOTKEY_SET`
    /// instead of the game.
    pub capture: bool,
}

impl Hotkeys {
    pub fn read(b: &[u8]) -> Self {
        let head = u32_at(b, HOTKEYS_OFF);
        let n = ((head & 0xff) as usize).min(MAX_HOTKEYS);
        Hotkeys {
            keys: (0..n).map(|i| u32_at(b, HOTKEYS_OFF + 4 + 4 * i)).collect(),
            capture: head & HK_CAPTURE != 0,
        }
    }
    /// The words to write at `HOTKEYS_OFF`: the keys first, the head last (the DLL reads the
    /// head first, so it never counts a key not written yet).
    pub fn encode(&self) -> Vec<u32> {
        let n = self.keys.len().min(MAX_HOTKEYS);
        let mut w = vec![n as u32 | if self.capture { HK_CAPTURE } else { 0 }];
        w.extend(&self.keys[..n]);
        w
    }
    /// Whether the press of `vk` with these modifiers is one of the keys.
    pub fn matches(b: &[u8], word: u32) -> bool {
        Self::find(b, word).is_some()
    }
    /// The stored word (flags included) for the key of `word`, ignoring flags on both sides.
    pub fn find(b: &[u8], word: u32) -> Option<u32> {
        let n = ((u32_at(b, HOTKEYS_OFF) & 0xff) as usize).min(MAX_HOTKEYS);
        (0..n)
            .map(|i| u32_at(b, HOTKEYS_OFF + 4 + 4 * i))
            .find(|w| w & HK_KEY_MASK == word & HK_KEY_MASK)
    }
}

/// axidps's own keys, as hotkey words (`Hotkeys`; 0 = none): open or close the hub, hide or show
/// the overlay, move windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnKeys {
    pub hub: u32,
    pub hide: u32,
    pub edit: u32,
}

impl Default for OwnKeys {
    /// Alt+Shift+M, Alt+Shift+H and Alt+Shift+L.
    fn default() -> Self {
        let a = HK_ALT | HK_SHIFT;
        OwnKeys { hub: a | 0x4D, hide: a | 0x48, edit: a | 0x4C }
    }
}

impl OwnKeys {
    /// The keys the host wrote, or the defaults while it wrote none (an older host).
    pub fn read(b: &[u8]) -> Self {
        if u32_at(b, OWN_KEYS_OFF) & OWN_KEYS_SET == 0 {
            return OwnKeys::default();
        }
        let k = |i: usize| u32_at(b, OWN_KEYS_OFF + 4 * i);
        OwnKeys { hub: k(1), hide: k(2), edit: k(3) }
    }
    /// The words to write at `OWN_KEYS_OFF`: the keys first, the head last.
    pub fn encode(&self) -> [u32; 4] {
        [OWN_KEYS_SET, self.hub, self.hide, self.edit]
    }
}

/// What MumbleLink tells about the game's own UI: enough to estimate where its parts are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameUi {
    /// The link was read (the game is in gameplay); everything else is meaningless without it.
    pub known: bool,
    /// MumbleLink `uiState`: bit 0 map open, bit 1 compass at the top right, bit 2 compass
    /// rotation, bit 3 game has focus, bit 4 competitive mode, bit 5 textbox focus, bit 6 combat.
    pub ui_state: u32,
    /// Interface size (identity `uisz`): 0 small, 1 normal, 2 large, 3 larger.
    pub uisz: u8,
    /// The compass (minimap) size in pixels, as the game reports it.
    pub compass_w: u16,
    pub compass_h: u16,
    /// Blish HUD runs: its corner icons sit in a row right after the game's menu icons.
    pub blish: bool,
    /// Nexus is loaded: its quick-access icons sit in the same row as Blish's.
    pub nexus: bool,
    /// The game's own DPI scaling (its "Use DPI Scaling" option times the window's DPI), in
    /// percent: 150 at 144 dpi with the option on. 0: not known or off (100%).
    pub dpi: u16,
}

/// Bit of the first GameUi word (above `uiState`) set while Blish HUD runs.
const BLISH_BIT: u32 = 1 << 16;
/// Bit of the first GameUi word set while Nexus is loaded.
const NEXUS_BIT: u32 = 1 << 17;
/// Bits 18-30 of the first GameUi word: [`GameUi::dpi`]. Hosts from before it ignore them.
const DPI_SHIFT: u32 = 18;
const DPI_MASK: u32 = 0x1fff;

pub const UI_MAP_OPEN: u32 = 1;
pub const UI_COMPASS_TOP_RIGHT: u32 = 2;

impl GameUi {
    pub fn read(b: &[u8]) -> Self {
        let f = u32_at(b, GAMEUI_OFF);
        let c = u32_at(b, GAMEUI_OFF + 8);
        GameUi {
            known: f & 1 << 31 != 0,
            ui_state: f & 0xffff,
            blish: f & BLISH_BIT != 0,
            nexus: f & NEXUS_BIT != 0,
            dpi: (f >> DPI_SHIFT & DPI_MASK) as u16,
            uisz: u32_at(b, GAMEUI_OFF + 4).min(3) as u8,
            compass_w: c as u16,
            compass_h: (c >> 16) as u16,
        }
    }
    pub fn encode(&self) -> [u32; 3] {
        [
            if self.known { 1 << 31 } else { 0 }
                | if self.blish { BLISH_BIT } else { 0 }
                | if self.nexus { NEXUS_BIT } else { 0 }
                | (u32::from(self.dpi) & DPI_MASK) << DPI_SHIFT
                | (self.ui_state & 0xffff),
            u32::from(self.uisz.min(3)),
            u32::from(self.compass_w) | u32::from(self.compass_h) << 16,
        ]
    }
}

/// The game's frame rate, ping and server tick rate. 0 = unknown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Perf {
    pub fps: u32,
    pub ping_ms: u32,
    pub tick_rate: u32,
}

impl Perf {
    pub fn read(b: &[u8]) -> Self {
        Perf {
            fps: u32_at(b, PERF_OFF),
            ping_ms: u32_at(b, PERF_OFF + 4),
            tick_rate: u32_at(b, PERF_OFF + 8),
        }
    }
    pub fn encode(&self) -> [u32; 3] {
        [self.fps, self.ping_ms, self.tick_rate]
    }
}

/// The player's avatar and camera from MumbleLink, as the DLL last wrote them: positions in
/// Mumble's metres and axes (x east, y up, z north), fronts as unit vectors.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    /// Bumped by every write; 0 = no pose yet (or an older DLL).
    pub seq: u32,
    pub map_id: u32,
    pub avatar: [f32; 3],
    pub avatar_front: [f32; 3],
    pub cam: [f32; 3],
    pub cam_front: [f32; 3],
    /// Vertical field of view, radians.
    pub fov: f32,
}

impl Pose {
    /// The pose in `b`, or `None` before the DLL wrote one.
    pub fn read(b: &[u8]) -> Option<Self> {
        let w = |i: usize| u32_at(b, POSE_OFF + 4 * i);
        let f = |i: usize| f32::from_bits(w(i));
        let v = |i: usize| [f(i), f(i + 1), f(i + 2)];
        let p = Pose {
            seq: w(0),
            map_id: w(1),
            avatar: v(2),
            avatar_front: v(5),
            cam: v(8),
            cam_front: v(11),
            fov: f(14),
        };
        (p.seq != 0).then_some(p)
    }

    /// The words to write at `POSE_OFF`, `seq` first.
    pub fn encode(&self) -> [u32; POSE_WORDS] {
        let mut out = [0u32; POSE_WORDS];
        out[0] = self.seq;
        out[1] = self.map_id;
        let floats = self
            .avatar
            .iter()
            .chain(&self.avatar_front)
            .chain(&self.cam)
            .chain(&self.cam_front)
            .chain(std::iter::once(&self.fov));
        for (o, v) in out[2..].iter_mut().zip(floats) {
            *o = v.to_bits();
        }
        out
    }
}

/// Your own character's name and MumbleLink's shard id. `seq` is word 0; writers store it last.
/// A writer sets `seq` to 0 while it rewrites the block, so a reader then gets `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    /// Bumped by every change; 0 = never written, being rewritten or an older DLL.
    pub seq: u32,
    pub shard: u32,
    pub name: String,
}

impl Identity {
    /// The identity in `b`, or `None` before the DLL wrote one or when it is malformed.
    pub fn read(b: &[u8]) -> Option<Self> {
        let seq = u32_at(b, IDENTITY_OFF);
        let len = u32_at(b, IDENTITY_OFF + 8) as usize;
        if seq == 0 || len > IDENTITY_NAME_MAX {
            return None;
        }
        let start = IDENTITY_OFF + 12;
        let name = std::str::from_utf8(&b[start..start + len])
            .ok()?
            .to_string();
        Some(Identity {
            seq,
            shard: u32_at(b, IDENTITY_OFF + 4),
            name,
        })
    }

    /// The words to write at `IDENTITY_OFF`, `seq` first.
    pub fn encode(&self) -> [u32; IDENTITY_WORDS] {
        let mut cut = self.name.len().min(IDENTITY_NAME_MAX);
        while !self.name.is_char_boundary(cut) {
            cut -= 1;
        }
        let mut bytes = [0u8; IDENTITY_NAME_MAX];
        bytes[..cut].copy_from_slice(&self.name.as_bytes()[..cut]);
        let mut out = [0u32; IDENTITY_WORDS];
        out[0] = self.seq;
        out[1] = self.shard;
        out[2] = cut as u32;
        for (o, c) in out[3..].iter_mut().zip(bytes.chunks(4)) {
            *o = u32::from_le_bytes(c.try_into().unwrap());
        }
        out
    }
}

/// Turns presented frames and the latest server tick into a [`Perf`] once a second.
#[derive(Debug, Default)]
pub struct PerfCounter {
    /// Start of the current window (ms) and the server tick then.
    since: Option<(u64, u32)>,
    frames: u32,
}

impl PerfCounter {
    /// One presented frame at `now_ms`, with the newest server tick (0 = none yet) and ping.
    /// Returns the second's numbers when one has passed.
    pub fn frame(&mut self, now_ms: u64, tick: u32, ping_ms: u32) -> Option<Perf> {
        let Some((t0, tick0)) = self.since else {
            self.since = Some((now_ms, tick));
            self.frames = 0;
            return None;
        };
        self.frames += 1;
        let dt = now_ms.saturating_sub(t0);
        if dt < 1000 {
            return None;
        }
        let per_s = |n: u64| u32::try_from((n * 1000 + dt / 2) / dt).unwrap_or(u32::MAX);
        // A tick that is unknown or went backwards (a map change) gives no rate this second.
        let tick_rate = if tick0 != 0 && tick > tick0 {
            per_s(u64::from(tick - tick0))
        } else {
            0
        };
        let perf = Perf {
            fps: per_s(u64::from(self.frames)),
            ping_ms,
            tick_rate,
        };
        self.since = Some((now_ms, tick));
        self.frames = 0;
        Some(perf)
    }
}

/// Whether Nexus puts its quick-access icons in the row after the game's menu icons, from its
/// `addons/Nexus/Settings.json`: `QALocation` 0 (extend the menu bar) or 3 (a custom spot, which
/// may be there). 1 (under the menu bar) and 2 (bottom) leave that row free. Unreadable: assume
/// it does.
pub fn nexus_qa_in_menu_row(settings: &str) -> bool {
    let Some(at) = settings.find("\"QALocation\"") else { return true };
    let rest = settings[at + "\"QALocation\"".len()..].trim_start();
    let Some(rest) = rest.strip_prefix(':') else { return true };
    let digits: String = rest.trim_start().chars().take_while(char::is_ascii_digit).collect();
    !matches!(digits.as_str(), "1" | "2")
}

/// A part of the game's UI that windows should not cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zone {
    /// Stable id (`minimap`, `skills`, ...); `label` is for people.
    pub id: &'static str,
    pub label: &'static str,
    pub rect: Rect,
}

/// The game's menu bar at the top left at "normal" interface size: 11 icons, one every 30 px
/// (measured in game; the Hall of Monuments icon, added 2026-12-08, made it 11). Blish HUD and
/// Nexus put their icons right after it.
pub const MENU_BAR_W: f32 = 30.0 * 11.0;

/// The game's UI scale per interface size (small, normal, large, larger), relative to normal.
const UI_SCALE: [f32; 4] = [0.9, 1.0, 1.11, 1.22];

/// How much larger than "normal" at 100% the game draws its UI: the interface size times the
/// game's DPI scaling.
pub fn ui_scale(ui: &GameUi) -> f32 {
    let dpi = if ui.dpi >= 50 { f32::from(ui.dpi) / 100.0 } else { 1.0 };
    UI_SCALE[usize::from(ui.uisz.min(3))] * dpi
}

/// The name of an interface size (identity `uisz`).
pub fn ui_size_name(uisz: u8) -> &'static str {
    ["small", "normal", "large", "larger"][usize::from(uisz.min(3))]
}

/// Where the game's fixed UI parts are on a `screen`-sized backbuffer: estimates from the
/// interface size, scaled from sizes measured at "normal" (3440x1440, 2026-11-26), except the
/// minimap when the game reports its size. In WvW and PvP (competitive mode) the game reports
/// the compass as 0x0, so the minimap falls back to its measured default size. Chat is at its
/// default size (the player can resize it). None while the map is open (it covers the screen)
/// or before the link was read.
pub fn zones(ui: &GameUi, screen: (i32, i32)) -> Vec<Zone> {
    let (sw, sh) = screen;
    if !ui.known || ui.ui_state & UI_MAP_OPEN != 0 || sw <= 0 || sh <= 0 {
        return Vec::new();
    }
    // With the game's DPI scaling on, every part of its UI is that much larger again.
    let k = ui_scale(ui);
    let px = |n: f32| (n * k).round() as i32;
    let top_right = ui.ui_state & UI_COMPASS_TOP_RIGHT != 0;
    let mut out = Vec::new();
    let mut add = |id, label, x: i32, y: i32, w: i32, h: i32| {
        let (x0, y0) = (x.clamp(0, sw), y.clamp(0, sh));
        let (x1, y1) = ((x + w).clamp(0, sw), (y + h).clamp(0, sh));
        if x1 > x0 && y1 > y0 {
            out.push(Zone {
                id,
                label,
                rect: Rect::new(x0, y0, x1 - x0, y1 - y0),
            });
        }
    };
    // The minimap and the strip of buttons on its inner edge. With the minimap at the bottom
    // the event tracker starts at the top of the screen; at the top, below the minimap.
    let (cw, h) = if ui.compass_w > 0 && ui.compass_h > 0 {
        let ch = i32::from(ui.compass_h);
        (i32::from(ui.compass_w), ch + px(36.0))
    } else {
        (px(362.0), px(450.0))
    };
    let tracker_y = if top_right {
        add("minimap", "Minimap", sw - cw, 0, cw, h);
        h + px(16.0)
    } else {
        add("minimap", "Minimap", sw - cw, sh - h, cw, h);
        0
    };
    let skills = (px(800.0), px(175.0));
    add(
        "skills",
        "Skill bar",
        (sw - skills.0) / 2,
        sh - skills.1,
        skills.0,
        skills.1,
    );
    add(
        "chat",
        "Chat (default size)",
        0,
        sh - px(290.0),
        px(550.0),
        px(290.0),
    );
    add("menu", "Menu bar", 0, 0, px(MENU_BAR_W), px(42.0));
    // Blish HUD's corner icons: a row of 32 px icons after the menu, as many as its modules add.
    if ui.blish {
        add("blish", "Blish HUD icons", px(MENU_BAR_W), 0, px(32.0 * 12.0), px(42.0));
    }
    // Nexus's quick-access row: one icon per addon with a shortcut, in the same slot.
    if ui.nexus {
        add("nexus", "Nexus quick access", px(MENU_BAR_W), 0, px(32.0 * 12.0), px(42.0));
    }
    // Wide enough for the squad panel, which is wider than the party one.
    add("party", "Party / squad", 0, px(44.0), px(400.0), px(330.0));
    let target = (px(560.0), px(120.0));
    add(
        "target",
        "Target",
        (sw - target.0) / 2,
        0,
        target.0,
        target.1,
    );
    add(
        "tracker",
        "Event tracker",
        sw - px(320.0),
        tracker_y,
        px(320.0),
        px(560.0),
    );
    out
}

/// True if `a` and `b` overlap.
pub fn overlaps(a: Rect, b: Rect) -> bool {
    let (ax, ay, bx, by) = (
        i64::from(a.x),
        i64::from(a.y),
        i64::from(b.x),
        i64::from(b.y),
    );
    ax < b.right() && bx < a.right() && ay < b.bottom() && by < a.bottom()
}

/// Snap a window being dragged to `r` (screen space) onto the screen's edges and centre lines and
/// onto the edges of `others`, if one lies within `threshold` pixels. A window placed beside,
/// above or below another keeps `gap` pixels from it; aligned edges stay flush. Each axis snaps on
/// its own to the nearest candidate.
pub fn snap(r: Rect, others: &[Rect], screen: (i32, i32), threshold: i32, gap: i32) -> (i32, i32) {
    let (sw, sh) = screen;
    // Candidate positions for the window's left (top) edge, per axis.
    let mut xs = vec![0, sw - r.w, (sw - r.w) / 2];
    let mut ys = vec![0, sh - r.h, (sh - r.h) / 2];
    for o in others {
        // Only edges the window could actually sit against or line up with: overlapping in the
        // other axis (with the threshold as slack) for side-by-side placement, any for alignment.
        let near_y = r.y < o.y + o.h + threshold + gap && o.y < r.y + r.h + threshold + gap;
        let near_x = r.x < o.x + o.w + threshold + gap && o.x < r.x + r.w + threshold + gap;
        if near_y {
            xs.extend([o.x + o.w + gap, o.x - r.w - gap, o.x, o.x + o.w - r.w]);
        }
        if near_x {
            ys.extend([o.y + o.h + gap, o.y - r.h - gap, o.y, o.y + o.h - r.h]);
        }
    }
    let pick = |v: i32, c: &[i32]| {
        c.iter()
            .copied()
            .filter(|&p| (p - v).abs() <= threshold)
            .min_by_key(|&p| (p - v).abs())
            .unwrap_or(v)
    };
    (pick(r.x, &xs), pick(r.y, &ys))
}

/// Keep at least `keep` pixels of a `w`x`h` window at (x, y) on a `sw`x`sh` screen, with its top
/// edge (the title bar) always on screen.
pub fn keep_on_screen(x: i32, y: i32, w: i32, h: i32, sw: i32, sh: i32, keep: i32) -> (i32, i32) {
    let keep_x = keep.min(w.max(1));
    let x = x.clamp(keep_x - w, (sw - keep_x).max(0));
    let y = y.clamp(0, (sh - keep.min(h.max(1))).max(0));
    (x, y)
}

#[cfg(test)]
mod tests {
    #[test]
    fn nexus_quick_access_row() {
        let s = |v: &str| format!("{{\"QAShowArcDPS\": true, \"QALocation\": {v}, \"QAOffsetX\": 25.0}}");
        assert!(nexus_qa_in_menu_row(&s("0")));
        assert!(!nexus_qa_in_menu_row(&s("1")));
        assert!(!nexus_qa_in_menu_row(&s("2")));
        assert!(nexus_qa_in_menu_row(&s("3")));
        assert!(!nexus_qa_in_menu_row("{\"QALocation\":1}"));
        assert!(nexus_qa_in_menu_row("{}"));
        assert!(nexus_qa_in_menu_row("garbage"));
    }

    #[test]
    fn hit_skips_pass_windows() {
        let r = |x| Rect::new(x, 0, 100, 100);
        // Bottom to top: the pass-through pop-up on top lets the window under it take the click.
        let ws = [(r(0), 0), (r(50), FLAG_PASS)];
        assert_eq!(hit_index(ws, 60, 10), Some(0));
        assert_eq!(hit_index(ws, 120, 10), None, "nothing under the pop-up");
        assert_eq!(hit_index([(r(0), 0), (r(50), 0)], 60, 10), Some(1), "topmost wins");
    }

    #[test]
    fn hover_falls_back_to_a_pop_up() {
        let r = |x| Rect::new(x, 0, 100, 100);
        // Bottom to top: a window, a pop-up over part of it, a second pop-up on top.
        let ws = [(r(0), 0), (r(50), FLAG_PASS), (r(120), FLAG_PASS)];
        assert_eq!(hover_index(ws, 60, 10), Some(0), "the window that takes clicks keeps hover");
        assert_eq!(hover_index(ws, 110, 10), Some(1), "nothing else here: the pop-up shows hover");
        assert_eq!(hover_index(ws, 130, 10), Some(2), "topmost pop-up wins");
        assert_eq!(hover_index(ws, 300, 10), None);
        assert_eq!(hit_index(ws, 110, 10), None, "clicks still pass through the pop-up");
    }

    #[test]
    fn grab_target_finds_the_hand_off() {
        let r = |x, y| Rect::new(x, y, 0, 0);
        let ws = [(1u64, FLAG_GROUP, r(0, 0)), (2, 0, r(0, 0)), (3, FLAG_GRAB, r(171, 12))];
        assert_eq!(grab_target(ws, 1), Some((3, 171, 12)));
        // The pulled window itself never takes it; nothing flagged: none.
        assert_eq!(grab_target([(1u64, FLAG_GROUP | FLAG_GRAB, r(5, 5))], 1), None);
        assert_eq!(grab_target([(2u64, 0, r(0, 0))], 1), None);
    }

    #[test]
    fn window_flags_are_distinct_bits() {
        let fs = [FLAG_EDIT_INTERACTIVE, FLAG_MODAL, FLAG_GROUP, FLAG_GRAB, FLAG_WORLD, FLAG_PASS, FLAG_PULL, FLAG_CLICK, FLAG_LIVE];
        for (i, a) in fs.iter().enumerate() {
            assert_eq!(a.count_ones(), 1);
            for b in &fs[i + 1..] {
                assert_eq!(a & b, 0);
            }
        }
    }

    #[test]
    fn live_header_takes_the_press_only_in_edit_mode() {
        let head = Rect::new(0, 22, 300, 20);
        assert!(edit_live(FLAG_LIVE, true, head, 10, 30), "on the header in edit mode: the page's");
        assert!(!edit_live(FLAG_LIVE, true, head, 10, 60), "below it: drags the window");
        assert!(!edit_live(FLAG_LIVE, false, head, 10, 30), "outside edit mode: as always");
        assert!(!edit_live(0, true, head, 10, 30), "no flag: drags the window");
    }

    #[test]
    fn click_through_needs_every_key() {
        let (a, s) = (TABLE_CLICK_ALT, TABLE_CLICK_SHIFT);
        assert!(!clicks_pass(0, 0), "off: windows take clicks");
        assert!(!clicks_pass(TABLE_HIDE_ZONES | TABLE_SNAP_GAP, 0), "other flags don't turn it on");
        assert!(clicks_pass(a, 0));
        assert!(!clicks_pass(a, a));
        assert!(!clicks_pass(a, a | s), "extra keys held are fine");
        assert!(clicks_pass(a | s, a), "a combo needs both");
        assert!(!clicks_pass(a | s, a | s));
        let ts = [TABLE_HIDE_ZONES, TABLE_TEXT_FOCUS, TABLE_SNAP_GAP, a, TABLE_CLICK_CTRL, s];
        for (i, x) in ts.iter().enumerate() {
            assert!(ts[i + 1..].iter().all(|y| x & y == 0), "table flags are distinct bits");
        }
    }

    #[test]
    fn grab_packs_round_trip() {
        assert_eq!(unpack_grab(pack_grab(5, 300)), (5, 300));
        assert_eq!(unpack_grab(pack_grab(0, 0)), (0, 0));
        assert_eq!(unpack_grab(pack_grab(-4, 70_000)), (0, 65535), "clamped");
    }

    use super::*;

    /// A rect whose far edge overflows i32 is refused, not wrapped into the atlas: the DLL copies
    /// pixels by these numbers on the game's render thread.
    #[test]
    fn huge_rects_are_refused() {
        let r = |x, y, w, h| Rect { x, y, w, h };
        assert_eq!(clip_to_atlas(r(i32::MAX - 255, 0, 512, 1)), None);
        assert_eq!(clip_to_atlas(r(0, i32::MAX - 255, 1, 512)), None);
        assert_eq!(clip_to_atlas(r(0, 0, i32::MAX, i32::MAX)), None);
        assert_eq!(clip_to_atlas(r(0, 0, 10, 10)), Some(r(0, 0, 10, 10)));
        assert!(!r(i32::MAX - 1, 0, 10, 10).contains(0, 5));
        assert!(!overlaps(r(i32::MAX - 1, 0, 10, 10), r(0, 0, 5, 5)));
    }

    #[test]
    fn layout_fits_header_area() {
        assert!(RING_OFF + RING as usize * INPUT_LEN <= DLL_HB_OFF);
        const { assert!(EDIT_OFF + 4 <= GAMEUI_OFF) };
        assert!(GAMEUI_OFF + 12 <= TABLE_OFF[0]);
        assert!(TABLE_OFF[0] + 16 + MAX_WINDOWS * WIN_LEN <= TABLE_OFF[1]);
        assert!(TABLE_OFF[1] + 16 + MAX_WINDOWS * WIN_LEN <= FRAME_OFF);
    }

    #[test]
    fn table_round_trip() {
        let mut shm = vec![0u8; FRAME_OFF];
        let mut w = Window {
            atlas: Rect::new(10, 0, 530, 400),
            sx: 60,
            sy: -5,
            drag: Rect::new(0, 0, 400, 28),
            flags: FLAG_EDIT_INTERACTIVE,
            radius: 12,
            blur: 2,
            ..Default::default()
        };
        w.set_name("meter");
        let t = Table {
            edit_seq: 3,
            flags: TABLE_HIDE_ZONES | TABLE_TEXT_FOCUS | TABLE_SNAP_GAP,
            snap_gap: 2,
            windows: vec![w],
        };
        t.write(&mut shm, 1);
        assert_eq!(Table::read(&shm, 1), t);
        assert_eq!(Table::read(&shm, 1).gap(), 2);
        assert_eq!(Table::read(&shm, 1).windows[0].name(), "meter");
        assert_eq!(Table::read(&shm, 0), Table::default());
    }

    #[test]
    fn snap_gap_defaults_without_its_flag() {
        let t = |flags, snap_gap| Table {
            flags,
            snap_gap,
            ..Default::default()
        };
        // An older host left the field zero and the flag clear: today's gap.
        assert_eq!(t(0, 0).gap(), DEFAULT_SNAP_GAP);
        assert_eq!(t(0, 20).gap(), DEFAULT_SNAP_GAP);
        assert_eq!(t(TABLE_SNAP_GAP, 0).gap(), 0);
        assert_eq!(t(TABLE_SNAP_GAP, 9999).gap(), MAX_SNAP_GAP);
    }

    #[test]
    fn key_input_round_trips() {
        for name in ["a", "M", "é", "€", "Backspace", "ArrowRight"] {
            let i = Input::new(kind::KEY, 0, 0.0, 0.0, 0.0).named(name);
            let back = Input::decode(&i.encode());
            assert_eq!(back, i);
            assert_eq!(back.kind, kind::KEY);
            assert_eq!(back.name(), name);
        }
    }

    #[test]
    fn table_drops_rects_outside_the_atlas() {
        let mut shm = vec![0u8; FRAME_OFF];
        let ok = Window {
            atlas: Rect::new(0, 0, 10, 10),
            ..Default::default()
        };
        let bad = Window {
            atlas: Rect::new(2040, 0, 10, 10),
            ..Default::default()
        };
        Table {
            edit_seq: 0,
            flags: 0,
            windows: vec![ok, bad],
            ..Default::default()
        }
        .write(&mut shm, 0);
        assert_eq!(Table::read(&shm, 0).windows, vec![ok]);
    }

    #[test]
    fn game_ui_round_trip() {
        let mut shm = vec![0u8; FRAME_OFF];
        let ui = GameUi {
            known: true,
            ui_state: UI_COMPASS_TOP_RIGHT | 8,
            uisz: 2,
            compass_w: 362,
            compass_h: 330,
            blish: true,
            nexus: false,
            dpi: 150,
        };
        for (i, v) in ui.encode().iter().enumerate() {
            shm[GAMEUI_OFF + 4 * i..GAMEUI_OFF + 4 * i + 4].copy_from_slice(&v.to_le_bytes());
        }
        assert_eq!(GameUi::read(&shm), ui);
        assert_eq!(GameUi::read(&vec![0u8; FRAME_OFF]), GameUi::default());
        // Nexus has a bit of its own, independent of Blish's.
        for (blish, nexus) in [(false, true), (true, true)] {
            let ui = GameUi { blish, nexus, ..ui };
            for (i, v) in ui.encode().iter().enumerate() {
                shm[GAMEUI_OFF + 4 * i..GAMEUI_OFF + 4 * i + 4].copy_from_slice(&v.to_le_bytes());
            }
            assert_eq!(GameUi::read(&shm), ui);
        }
    }

    #[test]
    fn zones_follow_the_compass_corner_and_interface_size() {
        let s = (2560, 1440);
        let mut ui = GameUi {
            known: true,
            ui_state: 0,
            uisz: 1,
            compass_w: 360,
            compass_h: 340,
            blish: false,
            nexus: false,
            dpi: 0,
        };
        let z = zones(&ui, s);
        let get = |z: &[Zone], id: &str| z.iter().find(|z| z.id == id).unwrap().rect;
        assert_eq!(get(&z, "minimap"), Rect::new(2200, 1440 - 376, 360, 376));
        assert_eq!(
            get(&z, "skills"),
            Rect::new((2560 - 800) / 2, 1440 - 175, 800, 175)
        );
        assert_eq!(get(&z, "chat").x, 0);
        assert_eq!(get(&z, "tracker").y, 0);
        ui.ui_state = UI_COMPASS_TOP_RIGHT;
        let z = zones(&ui, s);
        assert_eq!(get(&z, "minimap").y, 0);
        assert!(get(&z, "tracker").y >= 376);
        ui.uisz = 3;
        assert_eq!(get(&zones(&ui, s), "skills").w, 976);
        // The game's DPI scaling makes everything larger again: the menu bar at 150%.
        ui.uisz = 1;
        ui.dpi = 150;
        assert_eq!(get(&zones(&ui, s), "menu").w, 495);
        ui.dpi = 0;
        // Every zone lies on screen; none while the map is open or the link is unknown.
        assert!(
            zones(&ui, s).iter().all(|z| z.rect.x >= 0
                && z.rect.x + z.rect.w <= 2560
                && z.rect.y + z.rect.h <= 1440)
        );
        ui.ui_state |= UI_MAP_OPEN;
        assert!(zones(&ui, s).is_empty());
        assert!(zones(&GameUi::default(), s).is_empty());
    }

    // Measured in WvW at normal interface size, 3440x1440, where the game reports a 0x0 compass.
    #[test]
    fn zones_measured_in_wvw() {
        let ui = GameUi {
            known: true,
            ui_state: 0b11000,
            uisz: 1,
            compass_w: 0,
            compass_h: 0,
            blish: false,
            nexus: false,
            dpi: 0,
        };
        let z = zones(&ui, (3440, 1440));
        let get = |id: &str| z.iter().find(|z| z.id == id).unwrap().rect;
        assert_eq!(z.len(), 7);
        assert_eq!(get("minimap"), Rect::new(3440 - 362, 1440 - 450, 362, 450));
        assert_eq!(get("tracker"), Rect::new(3440 - 320, 0, 320, 560));
        assert_eq!(get("skills"), Rect::new(1320, 1440 - 175, 800, 175));
        assert_eq!(get("party"), Rect::new(0, 44, 400, 330));
        assert_eq!(get("chat"), Rect::new(0, 1440 - 290, 550, 290));
        assert!(z.iter().all(|z| z.id != "blish" && z.id != "nexus"));
        let z = zones(&GameUi { blish: true, ..ui }, (3440, 1440));
        assert_eq!(
            z.iter().find(|z| z.id == "blish").unwrap().rect,
            Rect::new(330, 0, 384, 42)
        );
        assert!(z.iter().all(|z| z.id != "nexus"));
        // Nexus's quick-access icons take the same slot.
        let z = zones(&GameUi { nexus: true, ..ui }, (3440, 1440));
        assert_eq!(
            z.iter().find(|z| z.id == "nexus").unwrap().rect,
            Rect::new(330, 0, 384, 42)
        );
        assert!(z.iter().all(|z| z.id != "blish"));
        let z = zones(&GameUi { blish: true, nexus: true, ..ui }, (3440, 1440));
        assert!(z.iter().any(|z| z.id == "blish") && z.iter().any(|z| z.id == "nexus"));
    }

    #[test]
    fn perf_counts_a_second() {
        let mut c = PerfCounter::default();
        assert_eq!(c.frame(0, 1000, 80), None);
        // 60 frames over one second, 25 server ticks.
        let mut out = None;
        for i in 1..=60u64 {
            out = c.frame(i * 1000 / 60, 1000 + (i as u32 * 25 / 60), 80);
            if i < 60 {
                assert_eq!(out, None);
            }
        }
        assert_eq!(
            out,
            Some(Perf {
                fps: 60,
                ping_ms: 80,
                tick_rate: 25
            })
        );
        // A tick reset (map change) gives no rate; no tick yet gives none either.
        for i in 1..=30u64 {
            out = c.frame(1000 + i * 1000 / 30, 5, 90);
        }
        assert_eq!(out.unwrap().tick_rate, 0);
        assert_eq!(out.unwrap().fps, 30);
        let mut shm = vec![0u8; FRAME_OFF];
        let p = Perf {
            fps: 60,
            ping_ms: 80,
            tick_rate: 25,
        };
        for (i, v) in p.encode().iter().enumerate() {
            shm[PERF_OFF + 4 * i..PERF_OFF + 4 * i + 4].copy_from_slice(&v.to_le_bytes());
        }
        assert_eq!(Perf::read(&shm), p);
        assert!(PERF_OFF + 12 <= TABLE_OFF[0]);
    }

    #[test]
    fn hotkeys_round_trip() {
        let mut shm = vec![0u8; FRAME_OFF];
        assert_eq!(Hotkeys::read(&shm), Hotkeys::default(), "an older host writes nothing");
        let h = Hotkeys { keys: vec![HK_CTRL | 0x4B, 0x76], capture: true };
        for (i, w) in h.encode().iter().enumerate() {
            shm[HOTKEYS_OFF + 4 * i..HOTKEYS_OFF + 4 * i + 4].copy_from_slice(&w.to_le_bytes());
        }
        assert_eq!(Hotkeys::read(&shm), h);
        assert!(Hotkeys::matches(&shm, 0x76));
        assert!(!Hotkeys::matches(&shm, HK_SHIFT | 0x76));
        let many = Hotkeys { keys: (0..100).collect(), capture: false };
        assert_eq!(many.encode().len(), 1 + MAX_HOTKEYS);
    }

    fn put(shm: &mut [u8], off: usize, words: &[u32]) {
        for (i, w) in words.iter().enumerate() {
            shm[off + 4 * i..off + 4 * i + 4].copy_from_slice(&w.to_le_bytes());
        }
    }

    #[test]
    fn hotkeys_find_ignores_flags() {
        let mut shm = vec![0u8; FRAME_OFF];
        let h = Hotkeys {
            keys: vec![0x46 | HK_PASS, HK_CTRL | 0x4B],
            capture: false,
        };
        put(&mut shm, HOTKEYS_OFF, &h.encode());
        assert_eq!(Hotkeys::find(&shm, 0x46), Some(0x46 | HK_PASS));
        assert_eq!(Hotkeys::find(&shm, HK_CTRL | 0x4B), Some(HK_CTRL | 0x4B));
        assert_eq!(Hotkeys::find(&shm, 0x47), None);
        assert!(Hotkeys::matches(&shm, 0x46));
    }

    #[test]
    fn identity_round_trip() {
        let mut shm = vec![0u8; FRAME_OFF];
        assert_eq!(Identity::read(&shm), None);
        let id = Identity {
            seq: 3,
            shard: 1234,
            name: "Zo\u{eb} \u{c6}ther".into(),
        };
        put(&mut shm, IDENTITY_OFF, &id.encode());
        assert_eq!(Identity::read(&shm), Some(id));
        put(&mut shm, IDENTITY_OFF + 8, &[65]);
        assert_eq!(Identity::read(&shm), None);
        put(&mut shm, IDENTITY_OFF + 8, &[2, 0xfeff]);
        assert_eq!(Identity::read(&shm), None);
    }

    #[test]
    fn identity_name_is_cut_at_a_char_boundary() {
        let mut shm = vec![0u8; FRAME_OFF];
        let id = Identity {
            seq: 1,
            shard: 0,
            name: "\u{e9}".repeat(35),
        };
        assert_eq!(id.name.len(), 70);
        put(&mut shm, IDENTITY_OFF, &id.encode());
        let back = Identity::read(&shm).unwrap();
        assert_eq!(back.name.len(), 64);
        assert_eq!(back.name.chars().count(), 32);
        let odd = Identity {
            seq: 1,
            shard: 0,
            name: format!("a{}", "\u{e9}".repeat(35)),
        };
        put(&mut shm, IDENTITY_OFF, &odd.encode());
        assert_eq!(Identity::read(&shm).unwrap().name.len(), 63);
    }

    #[test]
    fn identity_layout() {
        assert!(OWN_KEYS_OFF + 16 <= IDENTITY_OFF);
        assert!(IDENTITY_OFF + IDENTITY_LEN <= FRAME_OFF);
        assert_eq!(IDENTITY_OFF % 4, 0);
        let caps = [
            CAP_WORLD,
            CAP_ADDON_OFF,
            CAP_ADDON_SWITCHES,
            CAP_HOTKEYS,
            CAP_OWN_KEYS,
            CAP_LAYERS,
            CAP_IDENTITY,
            CAP_PASS_THROUGH,
        ];
        for (i, a) in caps.iter().enumerate() {
            assert!(a.is_power_of_two());
            for b in &caps[i + 1..] {
                assert_ne!(a, b);
            }
        }
        assert_eq!(HK_PASS & HK_KEY_MASK, 0);
        assert_eq!(HK_KEY_MASK, 0x7ff);
    }

    #[test]
    fn own_keys_round_trip() {
        let mut shm = vec![0u8; FRAME_OFF];
        let d = OwnKeys::read(&shm);
        assert_eq!(d, OwnKeys::default(), "an older host writes nothing");
        assert_eq!(d.hub, HK_ALT | HK_SHIFT | 0x4D);
        let k = OwnKeys { hub: 0x76, hide: 0, edit: HK_CTRL | 0x4C };
        let w = k.encode();
        for (i, v) in w.iter().enumerate() {
            shm[OWN_KEYS_OFF + 4 * i..OWN_KEYS_OFF + 4 * i + 4].copy_from_slice(&v.to_le_bytes());
        }
        assert_eq!(OwnKeys::read(&shm), k);
        assert!(HOTKEYS_OFF + 4 + 4 * MAX_HOTKEYS <= OWN_KEYS_OFF);
        assert!(OWN_KEYS_OFF + 16 <= FRAME_OFF);
    }

    #[test]
    fn game_state_round_trips() {
        let mut shm = vec![0u8; FRAME_OFF];
        assert_eq!(GameState::read(&shm), None, "an older DLL writes nothing");
        for g in [
            GameState::default(),
            GameState {
                map_type: 11,
                mount: 5,
                in_world: true,
            },
            GameState {
                map_type: 255,
                mount: 255,
                in_world: false,
            },
        ] {
            shm[GAME_STATE_OFF..GAME_STATE_OFF + 4].copy_from_slice(&g.encode().to_le_bytes());
            assert_eq!(GameState::read(&shm), Some(g));
        }
        assert_eq!(game_mode(9), "wvw");
        assert_eq!(game_mode(19), "wvw");
        assert_eq!(game_mode(6), "pvp");
        assert_eq!(game_mode(5), "pve");
    }

    #[test]
    fn pose_round_trips_and_fits() {
        assert!(TABLE_OFF[1] + 16 + MAX_WINDOWS * WIN_LEN <= POSE_OFF);
        assert!(POSE_OFF + 4 * POSE_WORDS <= DLL_CAPS_OFF);
        assert!(DLL_CAPS_OFF + 4 <= DLL_CLASH_OFF);
        assert!(DLL_CLASH_OFF + 4 <= HOST_CLASH_OFF);
        assert!(HOST_CLASH_OFF + 4 <= GAME_STATE_OFF);
        assert!(GAME_STATE_OFF + 4 <= BUILD_OFF);
        assert!(BUILD_OFF + build::BUILD_LEN <= HOTKEYS_OFF);
        assert!(HOTKEYS_OFF + 4 + 4 * MAX_HOTKEYS <= FRAME_OFF);
        assert!(DLL_CAPS_OFF + 4 <= FRAME_OFF);
        let mut shm = vec![0u8; FRAME_OFF];
        assert_eq!(Pose::read(&shm), None, "an older DLL writes nothing");
        let p = Pose {
            seq: 7,
            map_id: 38,
            avatar: [1.5, -20.25, 300.0],
            avatar_front: [0.0, 0.0, 1.0],
            cam: [1.0, -18.0, 296.0],
            cam_front: [0.1, -0.2, 0.97],
            fov: 1.222,
        };
        for (i, v) in p.encode().iter().enumerate() {
            shm[POSE_OFF + 4 * i..POSE_OFF + 4 * i + 4].copy_from_slice(&v.to_le_bytes());
        }
        assert_eq!(Pose::read(&shm), Some(p));
    }

    #[test]
    fn overlap_is_strict() {
        let a = Rect::new(0, 0, 10, 10);
        assert!(overlaps(a, Rect::new(9, 9, 5, 5)));
        assert!(!overlaps(a, Rect::new(10, 0, 5, 5)));
    }

    #[test]
    fn input_push_waits_only_while_full() {
        assert_eq!(input_push_at(0, 0), Some(0));
        assert_eq!(input_push_at(RING - 1, 0), Some(RING - 1));
        assert_eq!(input_push_at(RING, 0), None, "full");
        assert_eq!(input_push_at(RING + 7, 8), Some(RING + 7));
    }

    /// The host read past the DLL's write counter (two game clients pushing to one file raced on
    /// it): the DLL resumes at the host's counter instead of finding the ring "full" forever.
    #[test]
    fn input_push_resumes_behind_a_reader_ahead() {
        assert_eq!(input_push_at(6, 7), Some(7));
        assert_eq!(input_push_at(0, u64::MAX - 3), Some(u64::MAX - 3));
    }

    #[test]
    fn frame_copy_torn_when_its_buffer_is_rewritten() {
        // Untouched, or only the other buffer written meanwhile: whole.
        assert!(!frame_torn(5, 5, 5));
        assert!(!frame_torn(5, 6, 6));
        // Frame 7 (same buffer as 5) published during the copy: torn.
        assert!(frame_torn(5, 7, 7));
        assert!(frame_torn(5, 9, 9));
        // An older host never sets the writing counter: seq alone decides, as before.
        assert!(!frame_torn(5, 6, 0));
        assert!(frame_torn(5, 7, 0));
    }

    /// The overlap the seq check alone misses: frame 6 was published and the host is already
    /// writing frame 7 into the buffer being copied, but has not published it yet.
    #[test]
    fn frame_copy_torn_while_the_next_write_is_unpublished() {
        assert!(frame_torn(5, 6, 7));
        assert!(frame_torn(5, 5, 7), "host wrote 6 and started 7 during the copy");
    }

    #[test]
    fn input_round_trip() {
        let i = Input::new(kind::MOVED, 2, 61.0, 220.0, 0.0).named("support");
        let d = Input::decode(&i.encode());
        assert_eq!(d, i);
        assert_eq!(d.name(), "support");
    }

    #[test]
    fn snaps_to_screen_edges_and_centre() {
        let s = (2560, 1440);
        assert_eq!(snap(Rect::new(7, 300, 200, 100), &[], s, 12, 0), (0, 300));
        assert_eq!(
            snap(Rect::new(2355, 1335, 200, 100), &[], s, 12, 0),
            (2360, 1340)
        );
        assert_eq!(
            snap(Rect::new(1175, 300, 200, 100), &[], s, 12, 0),
            (1180, 300)
        );
        assert_eq!(
            snap(Rect::new(500, 300, 200, 100), &[], s, 12, 0),
            (500, 300)
        );
    }

    #[test]
    fn snaps_beside_and_in_line_with_other_windows() {
        let s = (2560, 1440);
        let meter = Rect::new(60, 220, 530, 400);
        // Right of the meter, tops nearly level: sits against it, tops aligned.
        assert_eq!(
            snap(Rect::new(596, 226, 300, 200), &[meter], s, 12, 0),
            (590, 220)
        );
        // Below the meter, left edges nearly level.
        assert_eq!(
            snap(Rect::new(64, 628, 300, 200), &[meter], s, 12, 0),
            (60, 620)
        );
        // With a gap: beside and below keep it, aligned edges stay flush.
        assert_eq!(
            snap(Rect::new(600, 226, 300, 200), &[meter], s, 12, 6),
            (596, 220)
        );
        assert_eq!(
            snap(Rect::new(64, 630, 300, 200), &[meter], s, 12, 6),
            (60, 626)
        );
        assert_eq!(
            snap(Rect::new(52, 220, 300, 200), &[meter], s, 12, 6).1,
            220
        );
        // Far away in y: no side-by-side snap to the meter's right edge.
        assert_eq!(
            snap(Rect::new(596, 900, 300, 200), &[meter], s, 12, 0),
            (596, 900)
        );
    }

    #[test]
    fn keeps_title_bar_on_screen() {
        assert_eq!(
            keep_on_screen(-600, -20, 530, 400, 1920, 1080, 40),
            (-490, 0)
        );
        assert_eq!(
            keep_on_screen(1900, 1070, 530, 400, 1920, 1080, 40),
            (1880, 1040)
        );
        assert_eq!(
            keep_on_screen(100, 100, 530, 400, 1920, 1080, 40),
            (100, 100)
        );
    }
}
