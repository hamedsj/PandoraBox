//! System tray icon + menu (replaces Electron's `Tray`). Created on the main
//! thread from within eframe's `CreationContext`, where the event loop already
//! exists. Menu clicks are delivered on a global channel that the UI polls each
//! frame. A tray failure is logged and ignored — the app still runs.

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// What the user picked in the tray menu.
pub enum TrayAction {
    Show,
    OpenBrowser,
    Quit,
}

pub struct Tray {
    _icon: TrayIcon,
    show_id: MenuId,
    browser_id: MenuId,
    quit_id: MenuId,
}

impl Tray {
    pub fn new() -> Option<Self> {
        let menu = Menu::new();
        let show = MenuItem::new("Show PandoraBox", true, None);
        let browser = MenuItem::new("Open in Browser", true, None);
        let quit = MenuItem::new("Quit", true, None);
        if menu
            .append_items(&[
                &show,
                &PredefinedMenuItem::separator(),
                &browser,
                &PredefinedMenuItem::separator(),
                &quit,
            ])
            .is_err()
        {
            return None;
        }

        let icon = make_icon();
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("PandoraBox")
            .with_icon(icon)
            .build();

        match tray {
            Ok(icon) => Some(Self {
                _icon: icon,
                show_id: show.id().clone(),
                browser_id: browser.id().clone(),
                quit_id: quit.id().clone(),
            }),
            Err(e) => {
                log::warn!("tray icon unavailable: {e}");
                None
            }
        }
    }

    /// Drain pending menu clicks into actions.
    pub fn poll(&self) -> Vec<TrayAction> {
        let mut out = Vec::new();
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.show_id {
                out.push(TrayAction::Show);
            } else if ev.id == self.browser_id {
                out.push(TrayAction::OpenBrowser);
            } else if ev.id == self.quit_id {
                out.push(TrayAction::Quit);
            }
        }
        out
    }
}

/// A 32×32 RGBA app glyph (rounded purple square) so we don't ship an asset.
fn make_icon() -> Icon {
    const S: usize = 32;
    let mut rgba = vec![0u8; S * S * 4];
    for y in 0..S {
        for x in 0..S {
            let i = (y * S + x) * 4;
            let edge = x < 2 || y < 2 || x >= S - 2 || y >= S - 2;
            let (r, g, b, a) = if edge {
                (0, 0, 0, 0)
            } else {
                (220, 40, 40, 255) // accent red
            };
            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = a;
        }
    }
    Icon::from_rgba(rgba, S as u32, S as u32).expect("valid icon")
}

/// Open a URL in the user's default browser (best-effort, cross-platform).
pub fn open_url(url: &str) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}
