//! Settings page — proxy control, CA cert, backend info (card layout).

use crate::app::App;
use crate::backend::{Backend, API_BASE};
use crate::theme;
use crate::ui_kit as kit;
use egui_phosphor::regular as icon;

impl App {
    pub(crate) fn page_settings(&mut self, ui: &mut egui::Ui) {
        kit::page_header(ui, icon::GEAR, "Settings", |_ui| {});
        kit::page_scroll(ui, 760.0, |ui| {
            ui.spacing_mut().item_spacing.y = 16.0;

            let (running, port, intercept) = self
                .status
                .as_ref()
                .map(|s| (s.running, s.port, s.intercept_enabled))
                .unwrap_or((false, 0, false));

            // Proxy
            kit::card(ui, |ui| {
                kit::section_header(ui, icon::SHIELD, "Proxy");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(format!("Listening on :{port}")).color(theme::MUTED_FG));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if running {
                            if kit::secondary_button(ui, &format!("{}  Stop", icon::STOP), true) {
                                self.spawn(|c| { let _ = c.proxy_stop(); Box::new(|_a: &mut App| {}) });
                            }
                        } else if kit::primary_button(ui, &format!("{}  Start", icon::PLAY), true) {
                            self.spawn(|c| { let _ = c.proxy_start(); Box::new(|_a: &mut App| {}) });
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let mut e = intercept;
                    if kit::toggle_switch(ui, &mut e).changed() {
                        self.spawn(move |c| { let _ = c.set_intercept_enabled(e); Box::new(|_a: &mut App| {}) });
                    }
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Intercept enabled").color(theme::FG).size(13.0));
                });
            });

            // CA certificate
            kit::card(ui, |ui| {
                kit::section_header(ui, icon::CERTIFICATE, "CA certificate");
                ui.add_space(6.0);
                ui.label(egui::RichText::new("Install this CA in your browser/OS to intercept HTTPS.").color(theme::MUTED_FG).size(12.0));
                ui.add_space(8.0);
                if kit::primary_button(ui, &format!("{}  Save CA certificate…", icon::DOWNLOAD_SIMPLE), true) {
                    self.save_ca_cert();
                }
            });

            // Backend
            kit::card(ui, |ui| {
                kit::section_header(ui, icon::GEAR_SIX, "Backend");
                ui.add_space(6.0);
                egui::Grid::new("backend_info").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
                    ui.label(egui::RichText::new("API base").color(theme::MUTED_FG));
                    ui.monospace(API_BASE);
                    ui.end_row();
                    ui.label(egui::RichText::new("Binary").color(theme::MUTED_FG));
                    ui.monospace(Backend::resolve_binary().display().to_string());
                    ui.end_row();
                    if let Some(p) = &self.project {
                        ui.label(egui::RichText::new("Project").color(theme::MUTED_FG));
                        ui.monospace(format!("{} ({})", p.name, p.path));
                        ui.end_row();
                    }
                });
            });

            // About
            kit::card(ui, |ui| {
                kit::section_header(ui, icon::INFO, "About");
                ui.add_space(6.0);
                ui.label(egui::RichText::new("PandoraBox v2.0 — native Rust desktop GUI (egui).").color(theme::FG).size(13.0));
                ui.label(egui::RichText::new("The Go backend runs as a sidecar; this app is a REST + WebSocket client.").color(theme::MUTED_FG).size(12.0));
            });
        });
    }

    fn save_ca_cert(&mut self) {
        self.spawn(|_c| {
            let pem = reqwest::blocking::get(format!("{API_BASE}/api/ca/cert"))
                .and_then(|r| r.text())
                .unwrap_or_default();
            Box::new(move |app: &mut App| {
                if pem.is_empty() {
                    app.toast_err("could not fetch CA cert");
                    return;
                }
                let path = dirs_download_fallback().join("pandorabox-ca.crt");
                match std::fs::write(&path, pem.as_bytes()) {
                    Ok(_) => app.toast_ok(format!("saved CA to {}", path.display())),
                    Err(e) => app.toast_err(format!("save CA: {e}")),
                }
            })
        });
    }
}

fn dirs_download_fallback() -> std::path::PathBuf {
    if let Some(home) = std::env::var_os("HOME") {
        let dl = std::path::Path::new(&home).join("Downloads");
        if dl.is_dir() {
            return dl;
        }
        return std::path::PathBuf::from(home);
    }
    std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
}
