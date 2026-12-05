//! Match & Replace page — Rules / Middleware tabs (matches MatchReplacePage.tsx).

use crate::api::models::MatchReplaceRule;
use crate::app::App;
use crate::theme;
use crate::theme::badge;
use crate::ui_kit as kit;
use egui_phosphor::regular as icon;
use serde_json::json;

const TARGETS: [&str; 5] = ["req-url", "req-header", "req-body", "res-header", "res-body"];
const RED: egui::Color32 = egui::Color32::from_rgb(248, 113, 113);

impl App {
    pub(crate) fn page_matchreplace(&mut self, ui: &mut egui::Ui) {
        // Header with icon + title + underline tabs
        egui::Frame::none()
            .inner_margin(egui::Margin { left: 16.0, right: 16.0, top: 12.0, bottom: 0.0 })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(icon::SWAP).color(theme::PRIMARY_TEXT).size(17.0));
                    ui.label(egui::RichText::new("Match & Replace").color(theme::FG).strong().size(15.0));
                    ui.add_space(12.0);
                    kit::tab_bar(ui, &mut self.mr_tab, &["Rules", "Middleware"]);
                });
            });
        ui.painter().hline(ui.max_rect().x_range(), ui.min_rect().bottom(), egui::Stroke::new(1.0, theme::BORDER));

        if self.mr_tab == 1 {
            egui::Frame::none().inner_margin(egui::Margin::same(12.0)).show(ui, |ui| {
                self.middleware_ui(ui);
            });
            return;
        }

        // Rules tab
        if self.project.is_none() {
            ui.weak("loading project…");
            self.refresh_project();
            return;
        }
        kit::page_scroll(ui, 820.0, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            let mut rules = self.project.as_ref().unwrap().match_replace.clone();
            let mut changed = false;

            if rules.is_empty() {
                ui.weak("No rules yet.");
            }
            let mut remove: Option<usize> = None;
            for (i, r) in rules.iter_mut().enumerate() {
                kit::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut r.enabled, "").changed() { changed = true; }
                        badge(ui, &r.target, theme::MUTED_FG);
                        if !r.name.is_empty() { ui.label(egui::RichText::new(&r.name).color(theme::FG)); }
                        if r.is_regex { kit::pill(ui, "regex", theme::PRIMARY_TEXT); }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::new(egui::RichText::new(icon::TRASH).color(RED)).frame(false)).clicked() {
                                remove = Some(i);
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(format!("match:   {}", r.r#match)).color(theme::MUTED_FG).monospace().size(12.0));
                    ui.label(egui::RichText::new(format!("replace: {}", r.replace)).color(theme::MUTED_FG).monospace().size(12.0));
                });
            }
            if let Some(i) = remove { rules.remove(i); changed = true; }

            // Add rule card
            kit::card(ui, |ui| {
                ui.label(egui::RichText::new("Add rule").color(theme::FG).strong().size(13.0));
                ui.add_space(6.0);
                egui::Grid::new("mr_add").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label("Name");
                    ui.text_edit_singleline(&mut self.mr_draft.name);
                    ui.end_row();
                    ui.label("Target");
                    egui::ComboBox::from_id_salt("mr_target").selected_text(&self.mr_draft.target).show_ui(ui, |ui| {
                        for t in TARGETS { ui.selectable_value(&mut self.mr_draft.target, t.into(), t); }
                    });
                    ui.end_row();
                    ui.label("Match");
                    ui.text_edit_singleline(&mut self.mr_draft.r#match);
                    ui.end_row();
                    ui.label("Replace");
                    ui.text_edit_singleline(&mut self.mr_draft.replace);
                    ui.end_row();
                    ui.label("Regex");
                    ui.checkbox(&mut self.mr_draft.is_regex, "");
                    ui.end_row();
                });
                ui.add_space(6.0);
                if kit::primary_button(ui, &format!("{}  Add rule", icon::PLUS), !self.mr_draft.r#match.is_empty()) {
                    let next_id = rules.iter().map(|r| r.id).max().unwrap_or(0) + 1;
                    rules.push(MatchReplaceRule {
                        id: next_id, enabled: true,
                        name: self.mr_draft.name.clone(), target: self.mr_draft.target.clone(),
                        is_regex: self.mr_draft.is_regex, r#match: self.mr_draft.r#match.clone(),
                        replace: self.mr_draft.replace.clone(),
                    });
                    self.mr_draft.name.clear(); self.mr_draft.r#match.clear(); self.mr_draft.replace.clear();
                    changed = true;
                }
            });

            if changed {
                self.project.as_mut().unwrap().match_replace = rules.clone();
                self.save_match_replace(rules);
            }
        });
    }

    fn save_match_replace(&mut self, rules: Vec<MatchReplaceRule>) {
        let body = json!({ "match_replace": rules });
        self.spawn(move |c| match c.update_project(&body) {
            Ok(_) => Box::new(|app: &mut App| app.toast_ok("rules saved")),
            Err(e) => Box::new(move |app: &mut App| app.toast_err(format!("save rules: {e}"))),
        });
    }
}
