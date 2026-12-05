//! Sitemap, Middleware, Organizer, Collaborator, Intruder, Flows.

use std::collections::BTreeMap;

use crate::app::{App, Page};
use crate::theme;
use crate::ui_kit as kit;
use egui_phosphor::regular as icon;
use serde_json::json;

impl App {
    pub(crate) fn page_generic(&mut self, ui: &mut egui::Ui, page: Page) {
        match page {
            Page::Sitemap => self.sitemap_ui(ui),
            Page::Organizer => self.organizer_ui(ui),
            Page::Collaborator => self.collaborator_ui(ui),
            Page::Intruder => self.intruder_ui(ui),
            Page::Flows => self.flows_ui(ui),
            Page::Middleware => {
                kit::page_header(ui, icon::STACK, "Middleware", |_| {});
                egui::Frame::none().inner_margin(egui::Margin::same(12.0)).show(ui, |ui| self.middleware_ui(ui));
            }
            _ => { ui.weak("not implemented"); }
        }
    }

    // ── Sitemap: client-side tree from captured traffic ──────────────────
    fn sitemap_ui(&mut self, ui: &mut egui::Ui) {
        kit::page_header(ui, icon::TREE_STRUCTURE, "Sitemap", |ui| {
            ui.label(egui::RichText::new("From captured traffic").color(theme::MUTED_FG).size(12.0));
        });
        egui::Frame::none().inner_margin(egui::Margin::same(12.0)).show(ui, |ui| {
            let mut tree: BTreeMap<String, BTreeMap<String, i32>> = BTreeMap::new();
            for r in &self.requests {
                let host = if r.host.is_empty() { "(unknown)".into() } else { r.host.clone() };
                *tree.entry(host).or_default().entry(r.path.clone()).or_insert(0) += 1;
            }
            if tree.is_empty() {
                ui.weak("No traffic captured yet.");
                return;
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (host, paths) in tree {
                    egui::CollapsingHeader::new(
                        egui::RichText::new(format!("{}  {}  ({} paths)", icon::GLOBE, host, paths.len())).color(theme::FG),
                    )
                    .show(ui, |ui| {
                        for (path, count) in paths {
                            ui.horizontal(|ui| {
                                ui.monospace(if path.is_empty() { "/".into() } else { path });
                                ui.label(egui::RichText::new(format!("×{count}")).color(theme::MUTED_FG).size(11.0));
                            });
                        }
                    });
                }
            });
        });
    }

    pub(crate) fn middleware_ui(&mut self, ui: &mut egui::Ui) {
        if ui.button(format!("{}  Reload", icon::ARROWS_CLOCKWISE)).clicked() {
            self.fetch_generic("/project", "project");
        }
        ui.add_space(8.0);
        match self.generic.get("project").cloned() {
            Some(p) => {
                let enabled = p.pointer("/middleware/enabled").and_then(|x| x.as_bool()).unwrap_or(false);
                kit::banner(ui, &format!("Pipeline {}", if enabled { "enabled" } else { "disabled" }),
                    if enabled { theme::PRIMARY_TEXT } else { theme::MUTED_FG });
                ui.add_space(8.0);
                if let Some(nodes) = p.pointer("/middleware/nodes").and_then(|n| n.as_array()) {
                    if nodes.is_empty() { ui.weak("No middleware nodes."); }
                    for n in nodes {
                        let name = n.get("name").and_then(|x| x.as_str()).unwrap_or("node");
                        let ty = n.get("type").and_then(|x| x.as_str()).unwrap_or("");
                        let en = n.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false);
                        kit::card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(if en { egui::RichText::new(icon::CIRCLE).color(theme::PRIMARY_TEXT) } else { egui::RichText::new(icon::CIRCLE).color(theme::MUTED_FG) });
                                ui.strong(name);
                                ui.label(egui::RichText::new(format!("[{ty}]")).color(theme::MUTED_FG).size(11.0));
                            });
                        });
                        ui.add_space(6.0);
                    }
                }
            }
            None => { ui.weak("Loading…"); self.fetch_generic_once("/project", "project"); }
        }
    }

    fn organizer_ui(&mut self, ui: &mut egui::Ui) {
        kit::page_header(ui, icon::FOLDER_OPEN, "Organizer", |ui| {
            if ui.button(format!("{}  Create", icon::PLUS)).clicked() && !self.scratch.is_empty() {
                let name = self.scratch.clone();
                self.scratch.clear();
                self.spawn(move |c| { let _ = c.post_value("/organizer/folders", &json!({ "name": name })); Box::new(|a: &mut App| a.fetch_generic("/organizer/folders", "folders")) });
            }
            ui.add(egui::TextEdit::singleline(&mut self.scratch).hint_text("New folder name").desired_width(180.0));
            if ui.button(format!("{}  Reload", icon::ARROWS_CLOCKWISE)).clicked() {
                self.fetch_generic("/organizer/folders", "folders");
            }
        });
        egui::Frame::none().inner_margin(egui::Margin::same(12.0)).show(ui, |ui| {
            match self.generic.get("folders").cloned() {
                Some(v) => {
                    let folders = v.get("folders").and_then(|f| f.as_array()).cloned().unwrap_or_default();
                    if folders.is_empty() { ui.weak("No folders yet."); }
                    for f in folders {
                        let name = f.get("name").and_then(|x| x.as_str()).unwrap_or("folder");
                        let count = f.get("item_count").and_then(|x| x.as_i64())
                            .or_else(|| f.get("items").and_then(|i| i.as_array()).map(|a| a.len() as i64)).unwrap_or(0);
                        kit::card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(icon::FOLDER).color(theme::PRIMARY_TEXT));
                                ui.strong(name);
                                ui.label(egui::RichText::new(format!("({count})")).color(theme::MUTED_FG).size(11.0));
                            });
                        });
                        ui.add_space(6.0);
                    }
                }
                None => { ui.weak("Loading…"); self.fetch_generic_once("/organizer/folders", "folders"); }
            }
        });
    }

    fn collaborator_ui(&mut self, ui: &mut egui::Ui) {
        kit::page_header(ui, icon::BROADCAST, "Collaborator (OAST)", |ui| {
            if ui.button(format!("{}  Start session", icon::PLUS)).clicked() {
                self.spawn(|c| { let _ = c.post_value("/collaborator/sessions", &json!({})); Box::new(|a: &mut App| a.fetch_generic("/collaborator/sessions", "collab")) });
            }
            if ui.button(format!("{}  Reload", icon::ARROWS_CLOCKWISE)).clicked() {
                self.fetch_generic("/collaborator/sessions", "collab");
            }
        });
        egui::Frame::none().inner_margin(egui::Margin::same(12.0)).show(ui, |ui| {
            match self.generic.get("collab").cloned() {
                Some(v) => {
                    let sessions = v.get("sessions").and_then(|s| s.as_array()).cloned().unwrap_or_default();
                    if sessions.is_empty() { ui.weak("No active sessions."); }
                    for s in sessions {
                        let id = s.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                        let url = s.get("url").or_else(|| s.get("payload")).and_then(|x| x.as_str()).unwrap_or("");
                        kit::card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.monospace(url);
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let sid = id.clone();
                                    if kit::secondary_button(ui, "Stop", true) {
                                        let p = format!("/collaborator/sessions/{sid}/stop");
                                        self.spawn(move |c| { let _ = c.post_value(&p, &json!({})); Box::new(|a: &mut App| a.fetch_generic("/collaborator/sessions", "collab")) });
                                    }
                                    let sid2 = id.clone();
                                    if kit::primary_button(ui, "Poll", true) {
                                        let p = format!("/collaborator/sessions/{sid2}/poll");
                                        self.spawn(move |c| { let _ = c.post_value(&p, &json!({})); Box::new(|a: &mut App| a.toast_ok("polled")) });
                                    }
                                });
                            });
                        });
                        ui.add_space(6.0);
                    }
                }
                None => { ui.weak("Loading…"); self.fetch_generic_once("/collaborator/sessions", "collab"); }
            }
        });
    }

    fn intruder_ui(&mut self, ui: &mut egui::Ui) {
        kit::page_header(ui, icon::CROSSHAIR, "Intruder", |_| {});
        egui::Frame::none().inner_margin(egui::Margin::same(12.0)).show(ui, |ui| {
            kit::card(ui, |ui| {
                ui.label(egui::RichText::new("Inspect a job by id (start via CLI/agent).").color(theme::MUTED_FG).size(12.0));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Job id:");
                    ui.text_edit_singleline(&mut self.scratch);
                    if kit::secondary_button(ui, "Status", !self.scratch.is_empty()) {
                        let p = format!("/intruder/{}/status", self.scratch.trim());
                        self.fetch_generic_path(&p, "intruder");
                    }
                    if kit::primary_button(ui, "Results", !self.scratch.is_empty()) {
                        let p = format!("/intruder/{}/results", self.scratch.trim());
                        self.fetch_generic_path(&p, "intruder");
                    }
                });
            });
            ui.add_space(10.0);
            if let Some(v) = self.generic.get("intruder") {
                let pretty = serde_json::to_string_pretty(v).unwrap_or_default();
                egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut pretty.as_str()).code_editor().desired_width(f32::INFINITY));
                });
            }
        });
    }

    fn flows_ui(&mut self, ui: &mut egui::Ui) {
        kit::page_header(ui, icon::GIT_BRANCH, "Flows", |ui| {
            if ui.button(format!("{}  Reload", icon::ARROWS_CLOCKWISE)).clicked() {
                self.fetch_generic("/project", "project");
            }
        });
        egui::Frame::none().inner_margin(egui::Margin::same(12.0)).show(ui, |ui| {
            match self.generic.get("project").cloned() {
                Some(p) => {
                    let flows = p.get("flows").and_then(|f| f.as_array()).cloned().unwrap_or_default();
                    if flows.is_empty() { ui.weak("No flows defined."); }
                    for f in flows {
                        let name = f.get("name").and_then(|x| x.as_str()).unwrap_or("flow");
                        let steps = f.get("steps").and_then(|s| s.as_array()).map(|a| a.len()).unwrap_or(0);
                        kit::card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(icon::GIT_BRANCH).color(theme::PRIMARY_TEXT));
                                ui.strong(name);
                                ui.label(egui::RichText::new(format!("{steps} steps")).color(theme::MUTED_FG).size(11.0));
                            });
                        });
                        ui.add_space(6.0);
                    }
                }
                None => { ui.weak("Loading…"); self.fetch_generic_once("/project", "project"); }
            }
        });
    }

    // ── helpers ──────────────────────────────────────────────────────────
    pub(crate) fn fetch_generic(&mut self, path: &'static str, key: &'static str) {
        self.fetch_generic_path(path, key);
    }
    fn fetch_generic_once(&mut self, path: &'static str, key: &'static str) {
        if !self.generic.contains_key(key) {
            self.fetch_generic_path(path, key);
            self.generic.insert(key, serde_json::Value::Null);
        }
    }
    fn fetch_generic_path(&mut self, path: &str, key: &'static str) {
        let path = path.to_string();
        self.spawn(move |c| match c.get_value(&path) {
            Ok(v) => Box::new(move |app: &mut App| { app.generic.insert(key, v); }),
            Err(e) => Box::new(move |app: &mut App| app.toast_err(format!("{key}: {e}"))),
        });
    }
}
