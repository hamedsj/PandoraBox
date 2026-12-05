//! Scope page — matches ui/src/pages/ScopePage.tsx: centered card layout with
//! an enable toggle, include/exclude rule cards, and Reset/Save actions.

use crate::api::models::{ScopeConfig, ScopeRule};
use crate::app::App;
use crate::theme;
use crate::ui_kit as kit;
use egui_phosphor::regular as icon;
use serde_json::json;

const AMBER: egui::Color32 = egui::Color32::from_rgb(251, 191, 36);
const RED: egui::Color32 = egui::Color32::from_rgb(248, 113, 113);

impl App {
    pub(crate) fn page_scope(&mut self, ui: &mut egui::Ui) {
        if self.project.is_none() {
            ui.weak("loading project…");
            self.refresh_project();
            return;
        }

        kit::page_scroll(ui, 720.0, |ui| {
            ui.spacing_mut().item_spacing.y = 16.0;

            // Header
            ui.horizontal(|ui| {
                kit::section_header(ui, icon::TARGET, "Scope Rules");
                if self.scope_dirty {
                    kit::pill(ui, "Unsaved changes", AMBER);
                }
            });

            let mut scope = self.project.as_ref().unwrap().scope.clone();
            let mut changed = false;

            // Enable card
            kit::card(ui, |ui| {
                ui.horizontal(|ui| {
                    if kit::toggle_switch(ui, &mut scope.enabled).changed() {
                        changed = true;
                    }
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Enable Scope").color(theme::FG).strong().size(13.0));
                        ui.label(
                            egui::RichText::new("When enabled, only in-scope traffic is captured and stored.")
                                .color(theme::MUTED_FG)
                                .size(12.0),
                        );
                    });
                });
                if !scope.enabled {
                    ui.add_space(8.0);
                    kit::banner(ui, "Scope is inactive — all traffic is being captured.", theme::MUTED_FG);
                }
            });

            // Include rules card
            kit::card(ui, |ui| {
                changed |= Self::rule_list(ui, "Include Rules", &mut scope.include_rules);
            });
            // Exclude rules card
            kit::card(ui, |ui| {
                changed |= Self::rule_list(ui, "Exclude Rules", &mut scope.exclude_rules);
            });

            // Add-rule row
            kit::card(ui, |ui| {
                ui.label(egui::RichText::new("Add rule").color(theme::FG).strong().size(13.0));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut self.scope_draft_include, true, "Include");
                    ui.selectable_value(&mut self.scope_draft_include, false, "Exclude");
                    egui::ComboBox::from_id_salt("ptype")
                        .selected_text(&self.scope_draft.pattern_type)
                        .show_ui(ui, |ui| {
                            for t in ["exact", "contains", "wildcard", "regex"] {
                                ui.selectable_value(&mut self.scope_draft.pattern_type, t.into(), t);
                            }
                        });
                    ui.label("Host:");
                    ui.add(egui::TextEdit::singleline(&mut self.scope_draft.host).desired_width(160.0).hint_text("example.com"));
                    ui.label("Path:");
                    ui.add(egui::TextEdit::singleline(&mut self.scope_draft.path).desired_width(120.0).hint_text("/api"));
                    if ui.button(format!("{}  Add", icon::PLUS)).clicked() && !self.scope_draft.host.is_empty() {
                        let mut rule = self.scope_draft.clone();
                        rule.enabled = true;
                        if self.scope_draft_include {
                            scope.include_rules.push(rule);
                        } else {
                            scope.exclude_rules.push(rule);
                        }
                        self.scope_draft.host.clear();
                        self.scope_draft.path.clear();
                        changed = true;
                    }
                });
            });

            if changed {
                self.project.as_mut().unwrap().scope = scope;
                self.scope_dirty = true;
            }

            // Actions
            ui.add_space(4.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::primary_button(ui, "Save Changes", self.scope_dirty) {
                    let s = self.project.as_ref().unwrap().scope.clone();
                    self.save_scope(s);
                    self.scope_dirty = false;
                }
                if kit::secondary_button(ui, "Reset", self.scope_dirty) {
                    self.refresh_project();
                    self.scope_dirty = false;
                }
            });
        });
    }

    fn rule_list(ui: &mut egui::Ui, title: &str, rules: &mut Vec<ScopeRule>) -> bool {
        let mut changed = false;
        ui.label(egui::RichText::new(title).color(theme::FG).strong().size(13.0));
        ui.add_space(4.0);
        if rules.is_empty() {
            ui.weak("No rules.");
        }
        let mut remove: Option<usize> = None;
        for (i, r) in rules.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                if ui.checkbox(&mut r.enabled, "").changed() {
                    changed = true;
                }
                let tag = egui::RichText::new(format!("[{}]", r.pattern_type)).color(theme::MUTED_FG).monospace();
                ui.label(tag);
                ui.monospace(&r.host);
                if !r.path.is_empty() {
                    ui.label(egui::RichText::new(&r.path).color(theme::MUTED_FG).monospace());
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(egui::RichText::new(egui_phosphor::regular::TRASH).color(RED)).frame(false)).clicked() {
                        remove = Some(i);
                    }
                });
            });
        }
        if let Some(i) = remove {
            rules.remove(i);
            changed = true;
        }
        changed
    }

    fn save_scope(&mut self, scope: ScopeConfig) {
        let body = json!({ "scope": scope });
        self.spawn(move |c| match c.update_project(&body) {
            Ok(_) => Box::new(|app: &mut App| app.toast_ok("scope saved")),
            Err(e) => Box::new(move |app: &mut App| app.toast_err(format!("save scope: {e}"))),
        });
    }
}
