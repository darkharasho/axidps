//! The Windows tray icon: check for updates, open the fight logs folder or the app log, quit;
//! a status line and a notification when axidps doesn't work in the running game.

use std::path::PathBuf;

use std::time::{Duration, Instant};

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

const ICON_PNG: &[u8] = include_bytes!("../../../packaging/icon.png");

/// What the user chose from the tray menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCmd {
    CheckUpdate,
    OpenLogs,
    OpenAppLog,
    Quit,
}

/// The tray icon. Create it on the thread that pumps Windows messages.
pub struct Tray {
    /// Kept alive: dropping it removes the icon. `None` if it could not be created.
    icon: Option<TrayIcon>,
    menu: Menu,
    /// The status line, at the top of the menu while there is a problem.
    status: MenuItem,
    status_shown: bool,
    check: MenuId,
    logs: MenuId,
    app_log: MenuId,
    quit: MenuId,
    /// The notification icon of the last [`Tray::notify`], removed after [`NOTICE_FOR`].
    notice: Option<Notice>,
}

/// How long a notification's own icon stays (the notification itself goes to the Action Center).
const NOTICE_FOR: Duration = Duration::from_secs(20);

fn icon() -> Result<Icon, String> {
    let img = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?
        .into_rgba8();
    let (w, h) = img.dimensions();
    Icon::from_rgba(img.into_raw(), w, h).map_err(|e| e.to_string())
}

impl Tray {
    pub fn new() -> Tray {
        let check = MenuItem::new("Check for updates", true, None);
        let logs = MenuItem::new("Open fight logs folder", true, None);
        let app_log = MenuItem::new("Open app log", true, None);
        let quit = MenuItem::new("Quit", true, None);
        let status = MenuItem::new("", false, None);
        let menu = Menu::new();
        let built = (|| -> Result<TrayIcon, String> {
            menu.append_items(&[&check, &logs, &app_log, &quit])
                .map_err(|e| e.to_string())?;
            TrayIconBuilder::new()
                .with_menu(Box::new(menu.clone()))
                .with_tooltip("AxiDPS")
                .with_icon(icon()?)
                .build()
                .map_err(|e| e.to_string())
        })();
        let icon = match built {
            Ok(i) => Some(i),
            Err(e) => {
                eprintln!("axidps: cannot create the tray icon: {e}");
                None
            }
        };
        Tray {
            icon,
            menu,
            status,
            status_shown: false,
            check: check.id().clone(),
            logs: logs.id().clone(),
            app_log: app_log.id().clone(),
            quit: quit.id().clone(),
            notice: None,
        }
    }

    /// Shows `problem` as the menu's first line and in the tooltip, or clears them.
    pub fn set_problem(&mut self, problem: Option<&crate::health::Problem>) {
        match problem {
            Some(p) => {
                self.status.set_text(format!("⚠ {}", p.title()));
                if !self.status_shown {
                    let _ = self.menu.prepend(&self.status);
                    self.status_shown = true;
                }
            }
            None if self.status_shown => {
                let _ = self.menu.remove(&self.status);
                self.status_shown = false;
            }
            None => {}
        }
        if let Some(i) = &self.icon {
            let tip = problem.map_or("AxiDPS".to_string(), |p| format!("AxiDPS: {}", p.title()));
            let _ = i.set_tooltip(Some(tip));
        }
    }

    /// Shows a Windows notification. It comes from an icon of its own, since the tray icon's
    /// handle isn't reachable; that icon goes after [`NOTICE_FOR`] (see [`Tray::tick`]).
    pub fn notify(&mut self, title: &str, text: &str) {
        self.notice = None;
        match Notice::show(title, text) {
            Ok(n) => self.notice = Some(n),
            Err(e) => eprintln!("axidps: cannot show a notification: {e}"),
        }
    }

    /// Removes a notification's icon once it has been up long enough.
    pub fn tick(&mut self) {
        if self
            .notice
            .as_ref()
            .is_some_and(|n| n.shown.elapsed() >= NOTICE_FOR)
        {
            self.notice = None;
        }
    }

    /// The next menu choice, if any.
    pub fn poll(&self) -> Option<TrayCmd> {
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.check {
                return Some(TrayCmd::CheckUpdate);
            } else if event.id == self.logs {
                return Some(TrayCmd::OpenLogs);
            } else if event.id == self.app_log {
                return Some(TrayCmd::OpenAppLog);
            } else if event.id == self.quit {
                return Some(TrayCmd::Quit);
            }
        }
        None
    }
}

/// Where core writes its logs: the folder set in the hub (`core.log_dir` in ui.json), else
/// `<Documents>/Guild Wars 2/addons/arcdps/arcdps.cbtlogs`.
fn logs_dir() -> Option<PathBuf> {
    let hub = axidps_protocol::paths::config_dir()
        .and_then(|d| std::fs::read_to_string(d.join("ui.json")).ok())
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v["core"]["log_dir"].as_str().map(|s| PathBuf::from(s.trim())))
        .filter(|p| p.is_absolute());
    if hub.is_some() {
        return hub;
    }
    dirs::document_dir().map(|d| {
        d.join("Guild Wars 2")
            .join("addons")
            .join("arcdps")
            .join("arcdps.cbtlogs")
    })
}

/// Opens the logs folder in Explorer, creating it first if it is missing.
pub fn open_logs() {
    let Some(dir) = logs_dir() else {
        eprintln!("axidps: cannot find the Documents folder");
        return;
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("axidps: cannot create {}: {e}", dir.display());
        return;
    }
    if let Err(e) = std::process::Command::new("explorer.exe").arg(&dir).spawn() {
        eprintln!("axidps: cannot open {}: {e}", dir.display());
    }
}

/// Opens the launcher's own log (`axidps.log` in the config folder) with the program Windows
/// opens `.log` files with.
pub fn open_app_log(config_dir: &std::path::Path) {
    let log = config_dir.join("axidps.log");
    if let Err(e) = std::process::Command::new("explorer.exe").arg(&log).spawn() {
        eprintln!("axidps: cannot open {}: {e}", log.display());
    }
}

/// A notification shown through a notification-area icon of its own, on a message-only window.
/// Dropping it removes the icon and the window.
struct Notice {
    hwnd: windows::Win32::Foundation::HWND,
    shown: Instant,
}

impl Notice {
    fn data(hwnd: windows::Win32::Foundation::HWND) -> windows::Win32::UI::Shell::NOTIFYICONDATAW {
        windows::Win32::UI::Shell::NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<windows::Win32::UI::Shell::NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            ..Default::default()
        }
    }

    fn show(title: &str, text: &str) -> Result<Notice, String> {
        use windows::Win32::UI::Shell::{
            NIF_ICON, NIF_INFO, NIF_TIP, NIIF_WARNING, NIM_ADD, Shell_NotifyIconW,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, HWND_MESSAGE, IDI_WARNING, LoadIconW, WINDOW_EX_STYLE,
            WINDOW_STYLE,
        };
        use windows::core::w;
        // SAFETY: a message-only STATIC window, destroyed in Drop (or below on failure).
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("AxiDPS notice"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                None,
                None,
                None,
            )
        }
        .map_err(|e| e.to_string())?;
        let mut data = Notice::data(hwnd);
        data.uFlags = NIF_ICON | NIF_TIP | NIF_INFO;
        data.dwInfoFlags = NIIF_WARNING;
        // SAFETY: a stock icon.
        data.hIcon = unsafe { LoadIconW(None, IDI_WARNING) }.unwrap_or_default();
        copy_wide(&mut data.szTip, "AxiDPS");
        copy_wide(&mut data.szInfoTitle, title);
        copy_wide(&mut data.szInfo, text);
        // SAFETY: data is filled in and lives through the call.
        if !unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool() {
            // SAFETY: the window made above.
            let _ = unsafe { DestroyWindow(hwnd) };
            return Err("Shell_NotifyIconW failed".into());
        }
        Ok(Notice {
            hwnd,
            shown: Instant::now(),
        })
    }
}

impl Drop for Notice {
    fn drop(&mut self) {
        use windows::Win32::UI::Shell::{NIM_DELETE, Shell_NotifyIconW};
        use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;
        let data = Notice::data(self.hwnd);
        // SAFETY: the icon and window this Notice made.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Copies `s` into the fixed UTF-16 field `dst`, cut to fit, NUL-terminated.
fn copy_wide(dst: &mut [u16], s: &str) {
    let mut n = 0;
    for u in s.encode_utf16() {
        if n + 1 >= dst.len() {
            break;
        }
        dst[n] = u;
        n += 1;
    }
    dst[n] = 0;
}
