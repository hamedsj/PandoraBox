//! Visual theme matching the React/Tailwind UI (tokens from ui/src/index.css):
//! dark blue-gray surfaces, red accent, monospace base font, phosphor icons.

use eframe::egui;
use egui::{Color32, FontDefinitions, FontFamily, FontId, Rounding, Stroke, TextStyle, Visuals};

// ── Palette (HSL tokens → RGB) ───────────────────────────────────────────
pub const BG: Color32 = Color32::from_rgb(16, 19, 24); //  --background 222 20% 8%
pub const CARD: Color32 = Color32::from_rgb(23, 26, 33); // --card 220 18% 11%
pub const INPUT: Color32 = Color32::from_rgb(35, 40, 47); // --input 215 15% 16%
pub const MUTED: Color32 = Color32::from_rgb(30, 35, 41); // --muted 215 15% 14%
pub const BORDER: Color32 = Color32::from_rgb(39, 45, 53); // --border 215 15% 18%
pub const FG: Color32 = Color32::from_rgb(218, 224, 231); // --foreground 210 20% 88%
pub const MUTED_FG: Color32 = Color32::from_rgb(118, 130, 147); // --muted-foreground
pub const PRIMARY: Color32 = Color32::from_rgb(220, 40, 40); // --primary 0 72% 51%
pub const PRIMARY_TEXT: Color32 = Color32::from_rgb(239, 83, 80); // readable red on dark
/// primary at ~22% over card — used for active nav / selection fill.
pub const ACTIVE_BG: Color32 = Color32::from_rgb(66, 30, 35);
pub const HOVER_BG: Color32 = Color32::from_rgb(30, 35, 41);

pub const ROUND: f32 = 6.0;

pub fn apply(ctx: &egui::Context) {
    // Fonts: phosphor icons + monospace base (the React UI uses font-mono).
    let mut fonts = FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    if let Some(keys) = fonts.families.get_mut(&FontFamily::Monospace) {
        keys.insert(1, "phosphor".into());
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    use FontFamily::Monospace as M;
    style.text_styles = [
        (TextStyle::Heading, FontId::new(17.0, M)),
        (TextStyle::Body, FontId::new(13.0, M)),
        (TextStyle::Button, FontId::new(13.0, M)),
        (TextStyle::Monospace, FontId::new(13.0, M)),
        (TextStyle::Small, FontId::new(11.0, M)),
    ]
    .into();

    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.menu_margin = egui::Margin::same(6.0);
    style.spacing.window_margin = egui::Margin::same(10.0);
    style.spacing.interact_size.y = 24.0;

    let mut v = Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.extreme_bg_color = INPUT; // TextEdit / code editors
    v.faint_bg_color = Color32::from_rgb(20, 23, 29); // striped rows
    v.override_text_color = Some(FG);
    v.hyperlink_color = PRIMARY_TEXT;
    v.window_rounding = Rounding::same(8.0);
    v.menu_rounding = Rounding::same(8.0);

    v.selection.bg_fill = ACTIVE_BG;
    v.selection.stroke = Stroke::new(1.0, FG); // selected-row text stays readable

    let r = Rounding::same(ROUND);
    // non-interactive (labels, group frames)
    v.widgets.noninteractive.bg_fill = CARD;
    v.widgets.noninteractive.weak_bg_fill = CARD;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, FG);
    v.widgets.noninteractive.rounding = r;
    // inactive (buttons at rest)
    v.widgets.inactive.bg_fill = MUTED;
    v.widgets.inactive.weak_bg_fill = MUTED;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, FG);
    v.widgets.inactive.rounding = r;
    // hovered
    v.widgets.hovered.bg_fill = Color32::from_rgb(42, 48, 56);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(42, 48, 56);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(70, 60, 62));
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, FG);
    v.widgets.hovered.rounding = r;
    // active / pressed (red accent)
    v.widgets.active.bg_fill = PRIMARY;
    v.widgets.active.weak_bg_fill = PRIMARY;
    v.widgets.active.bg_stroke = Stroke::new(1.0, PRIMARY);
    v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    v.widgets.active.rounding = r;
    // open (combo boxes)
    v.widgets.open.bg_fill = INPUT;
    v.widgets.open.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.open.rounding = r;

    style.visuals = v;
    ctx.set_style(style);
}

/// Decode the embedded logo PNG into an egui texture (once).
pub fn load_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let bytes = include_bytes!("../assets/logo.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
    Some(ctx.load_texture("logo", color, egui::TextureOptions::LINEAR))
}

/// A pill badge (colored rounded rect: bg ~15%, border ~30%, colored text) —
/// matches MethodBadge / StatusBadge in the React UI.
pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    let font = FontId::new(11.5, FontFamily::Monospace);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let pad = egui::vec2(6.0, 3.0);
    let size = galley.size() + pad * 2.0;
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::hover());
    let bg = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 38);
    let stroke = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 90);
    ui.painter().rect(rect, Rounding::same(4.0), bg, Stroke::new(1.0, stroke));
    ui.painter().galley(rect.min + pad, galley, color);
    resp
}
