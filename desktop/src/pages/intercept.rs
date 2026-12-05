//! Intercept page — toggle, held-request queue (cards), forward/drop, raw edit.

use crate::app::App;
use crate::theme;
use crate::ui_kit as kit;
use crate::widgets::method_color;
use crate::theme::badge;
use base64::Engine;
use egui_phosphor::regular as icon;

impl App {
    pub(crate) fn page_intercept(&mut self, ui: &mut egui::Ui) {
        let enabled = self.status.as_ref().map(|s| s.intercept_enabled).unwrap_or(false);

        kit::page_header(ui, icon::SHIELD, "Intercept", |ui| {
            if ui.button(format!("{}  Drop all", icon::X)).clicked() {
                self.spawn(|c| { let _ = c.intercept_drop_all(); Box::new(|a: &mut App| a.refresh_intercept()) });
            }
            if ui.button(format!("{}  Forward all", icon::ARROW_RIGHT)).clicked() {
                self.spawn(|c| { let _ = c.intercept_forward_all(); Box::new(|a: &mut App| a.refresh_intercept()) });
            }
            if ui.button(format!("{}  Refresh", icon::ARROWS_CLOCKWISE)).clicked() {
                self.refresh_intercept();
            }
            let mut e = enabled;
            if kit::toggle_switch(ui, &mut e).changed() {
                self.spawn(move |c| match c.set_intercept_enabled(e) {
                    Ok(_) => Box::new(move |app: &mut App| { if let Some(s)=app.status.as_mut(){s.intercept_enabled=e;} }),
                    Err(err) => Box::new(move |app: &mut App| app.toast_err(format!("toggle: {err}"))),
                });
            }
            ui.label(egui::RichText::new(if enabled { "Intercepting" } else { "Passive" }).color(if enabled { theme::PRIMARY_TEXT } else { theme::MUTED_FG }).size(12.0));
        });

        egui::Frame::none().inner_margin(egui::Margin::same(12.0)).show(ui, |ui| {
            if self.intercept_queue.is_empty() {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new(icon::SHIELD_CHECK).color(theme::MUTED_FG).size(32.0));
                    ui.label(egui::RichText::new("No held requests").color(theme::MUTED_FG));
                });
                return;
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let queue = self.intercept_queue.clone();
                for entry in queue {
                    let req = entry.request.clone().unwrap_or_default();
                    kit::card(ui, |ui| {
                        ui.horizontal(|ui| {
                            badge(ui, &req.method, method_color(&req.method));
                            ui.monospace(format!("{}{}", req.host, req.full_path()));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let id = entry.id;
                                if kit::secondary_button(ui, "Drop", true) {
                                    self.spawn(move |c| { let _ = c.intercept_drop(id); Box::new(|a: &mut App| a.refresh_intercept()) });
                                }
                                if kit::primary_button(ui, "Forward", true) {
                                    self.spawn(move |c| { let _ = c.intercept_forward(id); Box::new(|a: &mut App| a.refresh_intercept()) });
                                }
                                if ui.button("Edit…").clicked() {
                                    let raw = String::from_utf8_lossy(&req.raw_bytes()).into_owned();
                                    self.intercept_edit = Some((id, raw));
                                }
                            });
                        });
                    });
                    ui.add_space(8.0);
                }
            });
        });

        // Edit modal
        let mut open = self.intercept_edit.is_some();
        if let Some((id, mut raw)) = self.intercept_edit.take() {
            egui::Window::new(format!("Edit & forward #{id}"))
                .open(&mut open)
                .default_size([720.0, 520.0])
                .show(ui.ctx(), |ui| {
                    egui::ScrollArea::both().show(ui, |ui| {
                        ui.add(egui::TextEdit::multiline(&mut raw).code_editor().desired_width(f32::INFINITY).desired_rows(24));
                    });
                    if kit::primary_button(ui, "Forward modified", true) {
                        let b64 = base64::engine::general_purpose::STANDARD.encode(raw.as_bytes());
                        self.spawn(move |c| { let _ = c.intercept_modify(id, &b64); Box::new(|a: &mut App| a.refresh_intercept()) });
                        self.intercept_edit = None;
                        return;
                    }
                    self.intercept_edit = Some((id, raw));
                });
            if !open {
                self.intercept_edit = None;
            }
        }
    }
}
