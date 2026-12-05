//! PandoraBox native desktop GUI (Rust / egui).
//!
//! Replaces the Electron shell: spawns the Go `pandorabox serve` sidecar,
//! waits for it to come up, then runs the native UI as a REST + WebSocket
//! client of that backend.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod app;
mod backend;
mod pages;
mod theme;
mod tray;
mod ui_kit;
mod widgets;

use backend::{Backend, LaunchOptions};

fn main() -> eframe::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    // Phase 1: launch the backend on the default temp project. The launcher
    // (recent projects / port selection) arrives in a later phase.
    let opts = LaunchOptions {
        verbose: std::env::var("PANDORABOX_VERBOSE").is_ok(),
        ..Default::default()
    };

    let backend = match Backend::spawn(&opts) {
        Ok(b) => {
            if let Err(e) = b.wait_ready(30) {
                log::error!("backend readiness failed: {e}");
            }
            Some(b)
        }
        Err(e) => {
            log::error!("failed to spawn backend ({e}); starting UI anyway (will show unreachable)");
            None
        }
    };

    // Ensure the backend is killed on SIGINT/SIGTERM too — `Drop` alone does
    // not run on signal termination, which would orphan the Go process and
    // leave ports 7777/8080 held.
    if let Some(b) = &backend {
        let handle = b.handle();
        if let Err(e) = ctrlc::set_handler(move || {
            log::info!("signal received; shutting down backend");
            Backend::kill(&handle);
            std::process::exit(0);
        }) {
            log::warn!("could not install signal handler: {e}");
        }
    }

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1400.0, 900.0])
            .with_min_inner_size([900.0, 600.0])
            .with_title("PandoraBox"),
        ..Default::default()
    };

    let result = eframe::run_native(
        "PandoraBox",
        native_options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    );

    // Normal quit path: window closed → run_native returned → kill backend.
    drop(backend);
    result
}
