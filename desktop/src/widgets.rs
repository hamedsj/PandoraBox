//! Shared UI helpers matching the React components: method/status colors,
//! a line-based headers view (red names, cookie coloring, like HeadersView),
//! a segmented Pretty/Raw/Hex body viewer, and a JSON syntax highlighter.

use eframe::egui;
use egui::text::LayoutJob;
use egui::{Color32, FontId, FontFamily, Response, RichText, TextFormat, Ui};

use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BodyView {
    #[default]
    Pretty,
    Raw,
    Hex,
}

pub fn method_color(method: &str) -> Color32 {
    // Tailwind *-400 text shades, matching the React MethodBadge.
    match method.to_ascii_uppercase().as_str() {
        "GET" => Color32::from_rgb(52, 211, 153),      // emerald-400
        "POST" => Color32::from_rgb(96, 165, 250),     // blue-400
        "PUT" => Color32::from_rgb(251, 191, 36),      // amber-400
        "PATCH" => Color32::from_rgb(251, 146, 60),    // orange-400
        "DELETE" => Color32::from_rgb(248, 113, 113),  // red-400
        "OPTIONS" => Color32::from_rgb(192, 132, 252), // purple-400
        _ => Color32::from_rgb(148, 163, 184),         // slate-400
    }
}

pub fn status_color(code: i32) -> Color32 {
    match code {
        c if c >= 500 => Color32::from_rgb(248, 113, 113), // red-400
        c if c >= 400 => Color32::from_rgb(251, 146, 60),  // orange-400
        c if c >= 300 => Color32::from_rgb(250, 204, 21),  // yellow-400
        c if c >= 200 => Color32::from_rgb(52, 211, 153),  // emerald-400
        _ => Color32::from_rgb(148, 163, 184),             // slate-400
    }
}

fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// A small borderless icon/text button (matches btnClass: muted → fg on hover).
pub fn icon_button(ui: &mut Ui, label: &str, tip: &str) -> Response {
    let resp = ui.add(
        egui::Button::new(RichText::new(label).color(theme::MUTED_FG).font(mono(14.0)))
            .frame(false)
            .min_size(egui::vec2(22.0, 22.0)),
    );
    if resp.hovered() {
        // repaint label in fg on hover by overlaying
        ui.painter().text(
            resp.rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            mono(14.0),
            theme::FG,
        );
    }
    resp.on_hover_text(tip)
}

/// Line-based headers view: `Name` in red, `: `, value in fg; cookies colored.
pub fn headers_ui(ui: &mut Ui, pairs: &[(String, String)]) {
    if pairs.is_empty() {
        ui.weak("(no headers)");
        return;
    }
    let amber = Color32::from_rgb(251, 191, 36);
    let sky = Color32::from_rgb(125, 211, 252);
    for (k, v) in pairs {
        let mut job = LayoutJob::default();
        job.append(k, 0.0, TextFormat::simple(mono(12.5), theme::PRIMARY_TEXT));
        job.append(": ", 0.0, TextFormat::simple(mono(12.5), theme::MUTED_FG));
        let is_cookie = k.eq_ignore_ascii_case("cookie") || k.eq_ignore_ascii_case("set-cookie");
        if is_cookie {
            for (i, pair) in v.split(';').enumerate() {
                let pair = if i > 0 {
                    job.append(";", 0.0, TextFormat::simple(mono(12.5), theme::MUTED_FG));
                    pair.trim_start()
                } else {
                    pair
                };
                if let Some(eq) = pair.find('=') {
                    job.append(&pair[..eq], 0.0, TextFormat::simple(mono(12.5), amber));
                    job.append("=", 0.0, TextFormat::simple(mono(12.5), theme::MUTED_FG));
                    job.append(&pair[eq + 1..], 0.0, TextFormat::simple(mono(12.5), sky));
                } else {
                    job.append(pair, 0.0, TextFormat::simple(mono(12.5), sky));
                }
            }
        } else {
            job.append(v, 0.0, TextFormat::simple(mono(12.5), theme::FG));
        }
        job.wrap.max_width = ui.available_width();
        ui.label(job);
    }
}

/// A hex dump (offset + hex + ascii), capped to keep the UI responsive.
pub fn hexdump(bytes: &[u8], max: usize) -> String {
    let n = bytes.len().min(max);
    let mut out = String::with_capacity(n * 4);
    for (i, chunk) in bytes[..n].chunks(16).enumerate() {
        out.push_str(&format!("{:08x}  ", i * 16));
        for (j, b) in chunk.iter().enumerate() {
            out.push_str(&format!("{b:02x} "));
            if j == 7 {
                out.push(' ');
            }
        }
        for _ in chunk.len()..16 {
            out.push_str("   ");
        }
        out.push_str(" |");
        for b in chunk {
            let c = *b;
            out.push(if (0x20..=0x7e).contains(&c) { c as char } else { '.' });
        }
        out.push_str("|\n");
    }
    if bytes.len() > max {
        out.push_str(&format!("\n… [truncated: showing {} of {} bytes]\n", max, bytes.len()));
    }
    out
}

fn pretty_text(bytes: &[u8]) -> (String, bool) {
    let s = String::from_utf8_lossy(bytes);
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) {
        if let Ok(p) = serde_json::to_string_pretty(&v) {
            return (p, true);
        }
    }
    (s.into_owned(), false)
}

/// Build a highlighted LayoutJob for JSON text.
pub fn highlight_json(text: &str, size: f32) -> LayoutJob {
    let key_c = Color32::from_rgb(125, 211, 252); // sky — keys
    let str_c = Color32::from_rgb(134, 239, 172); // green — strings
    let num_c = Color32::from_rgb(251, 191, 36); // amber — numbers
    let kw_c = Color32::from_rgb(192, 132, 252); // purple — true/false/null
    let punct_c = theme::MUTED_FG;
    let def_c = theme::FG;
    let f = mono(size);

    let mut job = LayoutJob::default();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c == '"' {
            // string literal — scan to closing quote
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            let lit = &text[start..i.min(text.len())];
            // key if the next non-space char is ':'
            let mut j = i;
            while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\n' || bytes[j] == b'\t') {
                j += 1;
            }
            let color = if j < bytes.len() && bytes[j] == b':' { key_c } else { str_c };
            job.append(lit, 0.0, TextFormat::simple(f.clone(), color));
        } else if c.is_ascii_digit() || (c == '-' && i + 1 < bytes.len() && (bytes[i + 1] as char).is_ascii_digit()) {
            let start = i;
            i += 1;
            while i < bytes.len() {
                let d = bytes[i] as char;
                if d.is_ascii_digit() || d == '.' || d == 'e' || d == 'E' || d == '+' || d == '-' {
                    i += 1;
                } else {
                    break;
                }
            }
            job.append(&text[start..i], 0.0, TextFormat::simple(f.clone(), num_c));
        } else if c.is_ascii_alphabetic() {
            let start = i;
            while i < bytes.len() && (bytes[i] as char).is_ascii_alphabetic() {
                i += 1;
            }
            let word = &text[start..i];
            let col = if matches!(word, "true" | "false" | "null") { kw_c } else { def_c };
            job.append(word, 0.0, TextFormat::simple(f.clone(), col));
        } else if matches!(c, '{' | '}' | '[' | ']' | ':' | ',') {
            job.append(&text[i..i + 1], 0.0, TextFormat::simple(f.clone(), punct_c));
            i += 1;
        } else {
            job.append(&text[i..i + 1], 0.0, TextFormat::simple(f.clone(), def_c));
            i += 1;
        }
    }
    job
}

/// Segmented Pretty/Raw/Hex selector + a syntax-highlighted, selectable view.
pub fn body_ui(ui: &mut Ui, bytes: &[u8], mode: &mut BodyView, salt: &str) {
    ui.horizontal(|ui| {
        segmented(ui, mode);
        ui.add_space(6.0);
        ui.weak(format!("{} bytes", bytes.len()));
    });
    ui.add_space(4.0);

    if bytes.is_empty() {
        ui.weak("(empty body)");
        return;
    }

    let (text, is_json) = match mode {
        BodyView::Pretty => pretty_text(bytes),
        BodyView::Raw => (String::from_utf8_lossy(bytes).into_owned(), false),
        BodyView::Hex => (hexdump(bytes, 64 * 1024), false),
    };

    egui::ScrollArea::both()
        .id_salt(salt)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if is_json && matches!(mode, BodyView::Pretty) {
                let mut layouter = |ui: &egui::Ui, s: &str, wrap: f32| {
                    let mut job = highlight_json(s, 12.5);
                    job.wrap.max_width = wrap;
                    ui.fonts(|f| f.layout_job(job))
                };
                ui.add(
                    egui::TextEdit::multiline(&mut text.as_str())
                        .desired_width(f32::INFINITY)
                        .frame(false)
                        .layouter(&mut layouter),
                );
            } else {
                ui.add(
                    egui::TextEdit::multiline(&mut text.as_str())
                        .code_editor()
                        .frame(false)
                        .desired_width(f32::INFINITY)
                        .font(egui::TextStyle::Monospace),
                );
            }
        });
}

/// A small segmented control for the body mode (Pretty | Raw | Hex).
fn segmented(ui: &mut Ui, mode: &mut BodyView) {
    egui::Frame::none()
        .fill(theme::INPUT)
        .rounding(egui::Rounding::same(6.0))
        .inner_margin(egui::Margin::same(2.0))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                for (m, label) in [(BodyView::Pretty, "Pretty"), (BodyView::Raw, "Raw"), (BodyView::Hex, "Hex")] {
                    let selected = *mode == m;
                    let text = if selected {
                        RichText::new(label).color(Color32::WHITE)
                    } else {
                        RichText::new(label).color(theme::MUTED_FG)
                    };
                    let btn = egui::Button::new(text)
                        .fill(if selected { theme::PRIMARY } else { Color32::TRANSPARENT })
                        .frame(true)
                        .rounding(egui::Rounding::same(4.0))
                        .min_size(egui::vec2(52.0, 20.0));
                    if ui.add(btn).clicked() {
                        *mode = m;
                    }
                }
            });
        });
}
