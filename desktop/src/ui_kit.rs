//! Reusable UI primitives matching the React/Tailwind components so every page
//! shares the same look: card frames, section headers, pill toggles, underline
//! tabs, primary/secondary buttons, status pills.

use eframe::egui;
use egui::{Color32, FontFamily, FontId, Response, RichText, Rounding, Sense, Stroke, Ui};

use crate::theme;

fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Centered, padded, scrollable page column (like `p-6 max-w-3xl mx-auto`).
pub fn page_scroll(ui: &mut Ui, max_width: f32, add: impl FnOnce(&mut Ui)) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let avail = ui.available_width();
        let pad = ((avail - max_width) / 2.0).max(16.0);
        egui::Frame::none()
            .inner_margin(egui::Margin { left: pad, right: pad, top: 20.0, bottom: 24.0 })
            .show(ui, |ui| {
                ui.set_max_width(max_width.min(avail - 32.0));
                add(ui);
            });
    });
}

/// A card: `rounded-xl border bg-card p-4`.
pub fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::Frame::none()
        .fill(theme::CARD)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .rounding(Rounding::same(12.0))
        .inner_margin(egui::Margin::same(16.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// Section / page header: red icon + bold title (+ optional trailing content).
pub fn section_header(ui: &mut Ui, icon: &str, title: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(icon).color(theme::PRIMARY_TEXT).font(mono(18.0)));
        ui.add_space(2.0);
        ui.label(RichText::new(title).color(theme::FG).strong().size(16.0));
    });
}

/// A rounded-full status pill (e.g. "Unsaved changes" in amber).
pub fn pill(ui: &mut Ui, text: &str, color: Color32) {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), mono(11.0), color);
    let pad = egui::vec2(8.0, 3.0);
    let (rect, _) = ui.allocate_exact_size(galley.size() + pad * 2.0, Sense::hover());
    let bg = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 40);
    ui.painter().rect(rect, Rounding::same(999.0), bg, Stroke::NONE);
    ui.painter().galley(rect.min + pad, galley, color);
}

/// Primary (red) button. Returns true when clicked (and enabled).
pub fn primary_button(ui: &mut Ui, text: &str, enabled: bool) -> bool {
    let btn = egui::Button::new(RichText::new(text).color(Color32::WHITE))
        .fill(theme::PRIMARY)
        .rounding(Rounding::same(8.0))
        .min_size(egui::vec2(0.0, 30.0));
    ui.add_enabled(enabled, btn).clicked()
}

/// Secondary (bordered) button.
pub fn secondary_button(ui: &mut Ui, text: &str, enabled: bool) -> bool {
    let btn = egui::Button::new(RichText::new(text).color(theme::MUTED_FG))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .rounding(Rounding::same(8.0))
        .min_size(egui::vec2(0.0, 30.0));
    ui.add_enabled(enabled, btn).clicked()
}

/// A pill toggle switch (like the Tailwind peer switch). Returns the response.
pub fn toggle_switch(ui: &mut Ui, on: &mut bool) -> Response {
    let size = egui::vec2(38.0, 20.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let bg = if *on { theme::PRIMARY } else { Color32::from_gray(70) };
    ui.painter().rect_filled(rect, Rounding::same(10.0), bg);
    let t = if *on { 1.0 } else { 0.0 };
    let knob_x = egui::lerp((rect.left() + 10.0)..=(rect.right() - 10.0), t);
    ui.painter().circle_filled(egui::pos2(knob_x, rect.center().y), 7.5, Color32::WHITE);
    resp
}

/// Underline tab bar (border-b-2 primary when active). Updates `selected`.
pub fn tab_bar(ui: &mut Ui, selected: &mut usize, tabs: &[&str]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (i, label) in tabs.iter().enumerate() {
            let active = *selected == i;
            let color = if active { theme::PRIMARY_TEXT } else { theme::MUTED_FG };
            let resp = ui.add(
                egui::Button::new(RichText::new(*label).color(color).size(12.5))
                    .frame(false)
                    .min_size(egui::vec2(0.0, 28.0)),
            );
            if active {
                ui.painter().hline(
                    resp.rect.x_range(),
                    resp.rect.bottom() + 1.0,
                    Stroke::new(2.0, theme::PRIMARY),
                );
            }
            if resp.clicked() {
                *selected = i;
            }
        }
    });
}

/// Top page header strip: red icon + title, with a bottom border.
pub fn page_header(ui: &mut Ui, icon: &str, title: &str, right: impl FnOnce(&mut Ui)) {
    egui::Frame::none()
        .inner_margin(egui::Margin { left: 16.0, right: 16.0, top: 12.0, bottom: 10.0 })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon).color(theme::PRIMARY_TEXT).font(mono(17.0)));
                ui.label(RichText::new(title).color(theme::FG).strong().size(15.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
            });
        });
    ui.painter().hline(ui.max_rect().x_range(), ui.min_rect().bottom(), Stroke::new(1.0, theme::BORDER));
}

/// Small info/warning banner (bg tint + border), e.g. the "scope inactive" note.
pub fn banner(ui: &mut Ui, text: &str, color: Color32) {
    egui::Frame::none()
        .fill(Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 24))
        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 70)))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(10.0, 7.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(color).size(12.0));
        });
}
