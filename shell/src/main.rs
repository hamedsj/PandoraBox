//! PandoraBox native webview shell.
//!
//! Renders the REAL React UI (served by the Go backend at :7777) inside the
//! OS-native webview (WKWebView / WebView2 / WebKitGTK) via wry — so the UI is
//! pixel-for-pixel the production web UI, with no bundled Chromium. The Go
//! `pandorabox serve` binary runs as a sidecar, exactly as under Electron.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

const API_BASE: &str = "http://localhost:7777";

/// Custom event-loop message carrying one parsed bridge call from the webview.
enum UserEvent {
    Ipc(bridge::IpcCall),
}

fn resolve_backend() -> PathBuf {
    let name = if cfg!(windows) { "pandorabox.exe" } else { "pandorabox" };
    if let Ok(p) = std::env::var("PANDORABOX_BIN") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let next = dir.join(name);
            if next.exists() {
                return next;
            }
            let res = dir.join("..").join("Resources").join(name); // macOS .app
            if res.exists() {
                return res;
            }
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("bin").join(name)
}

// On macOS a downloaded app's nested sidecar carries the com.apple.quarantine
// flag; Gatekeeper SIGKILLs it on exec (even ad-hoc signed), so the backend
// never starts. The shell already passed Gatekeeper, so strip the flag before
// spawning. No-op if absent or on a read-only mount.
#[cfg(target_os = "macos")]
fn clear_quarantine(bin: &std::path::Path) {
    let _ = Command::new("xattr")
        .args(["-dr", "com.apple.quarantine"])
        .arg(bin)
        .status();
}
#[cfg(not(target_os = "macos"))]
fn clear_quarantine(_bin: &std::path::Path) {}

fn spawn_backend() -> Option<Child> {
    let bin = resolve_backend();
    eprintln!("[shell] spawning backend: {}", bin.display());
    clear_quarantine(&bin);
    match Command::new(&bin)
        .arg("serve")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => Some(c),
        Err(e) => {
            eprintln!("[shell] failed to spawn backend: {e}");
            None
        }
    }
}

fn wait_ready(retries: u32) {
    let url = format!("{API_BASE}/api/proxy/status");
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(800))
        .build()
        .expect("client");
    for _ in 0..=retries {
        if client.get(&url).send().map(|r| r.status().is_success()).unwrap_or(false) {
            eprintln!("[shell] backend ready");
            return;
        }
        thread::sleep(Duration::from_millis(400));
    }
    eprintln!("[shell] backend not ready in time; loading UI anyway");
}

fn main() -> wry::Result<()> {
    let mut backend = spawn_backend();
    wait_ready(40);

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    // Start small, sized for the launcher (the project chooser the shell opens
    // to). It grows to the full app size on the `enterApp` bridge call, fired
    // when a project is chosen.
    let window = WindowBuilder::new()
        .with_title("PandoraBox")
        .with_decorations(false) // frameless: the web UI draws its own header + window controls
        .with_transparent(true) // lets the web UI round the window corners
        .with_inner_size(LogicalSize::new(540.0, 450.0))
        .with_min_inner_size(LogicalSize::new(460.0, 360.0))
        .build(&event_loop)
        .expect("window");

    // The IPC handler runs on the webview thread; it only parses and forwards
    // each call into the event loop (via the proxy), where the webview is in
    // scope and native dialogs / CLI install can run and resolve the JS promise.
    let proxy = event_loop.create_proxy();
    let webview = WebViewBuilder::new(&window)
        .with_transparent(true) // so the rounded-corner CSS reveals the window edges
        // Open to the project chooser; it switches the backend to the chosen
        // project and then enters the app (SPA-navigates to /history).
        .with_url(&format!("{API_BASE}/launcher"))
        .with_initialization_script(bridge::INIT_SCRIPT)
        .with_ipc_handler(move |req| {
            if let Some(call) = bridge::parse(req.body()) {
                let _ = proxy.send_event(UserEvent::Ipc(call));
            }
        })
        .build()?;

    let backend_bin = resolve_backend();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::Ipc(call)) => {
                let value = match call.method.as_str() {
                    // Entering the app: grow from the small launcher to the full
                    // app window, then raise the minimum so it can't be shrunk
                    // back to launcher size.
                    "enterApp" => {
                        // Grow to a large, centered, floating window (not
                        // maximized) so the rounded corners stay visible.
                        window.set_min_inner_size(Some(LogicalSize::new(900.0, 600.0)));
                        if let Some(mon) = window.current_monitor() {
                            let scale = mon.scale_factor();
                            let msize = mon.size().to_logical::<f64>(scale);
                            let mpos = mon.position().to_logical::<f64>(scale);
                            let w = (msize.width * 0.9).max(900.0);
                            let h = (msize.height * 0.9).max(600.0);
                            window.set_inner_size(LogicalSize::new(w, h));
                            window.set_outer_position(LogicalPosition::new(
                                mpos.x + (msize.width - w) / 2.0,
                                mpos.y + (msize.height - h) / 2.0,
                            ));
                        } else {
                            window.set_inner_size(LogicalSize::new(1400.0, 900.0));
                        }
                        serde_json::Value::Null
                    }
                    // Custom window controls (the window is frameless).
                    "minimizeWindow" => {
                        window.set_minimized(true);
                        serde_json::Value::Null
                    }
                    "maximizeWindow" => {
                        window.set_maximized(!window.is_maximized());
                        serde_json::Value::Null
                    }
                    "startDrag" => {
                        let _ = window.drag_window();
                        serde_json::Value::Null
                    }
                    "closeWindow" => {
                        if let Some(mut c) = backend.take() {
                            let _ = c.kill();
                        }
                        *control_flow = ControlFlow::Exit;
                        serde_json::Value::Null
                    }
                    _ => bridge::handle(&call.method, &backend_bin),
                };
                // __pbResolve(id, "<json>") — serialize the result to JSON, then
                // again as a JS string literal so the shim can JSON.parse it.
                let json = value.to_string();
                if let Ok(lit) = serde_json::to_string(&json) {
                    let _ = webview.evaluate_script(&format!("window.__pbResolve({},{})", call.id, lit));
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                if let Some(mut c) = backend.take() {
                    let _ = c.kill();
                }
                *control_flow = ControlFlow::Exit;
            }
            Event::LoopDestroyed => {
                if let Some(mut c) = backend.take() {
                    let _ = c.kill();
                }
            }
            _ => {}
        }
    });
}
