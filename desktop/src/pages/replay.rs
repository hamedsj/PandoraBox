//! Replay page: raw request editor → send → response.

use crate::app::App;
use egui_phosphor::regular as icon;
use crate::widgets::body_ui;

impl App {
    pub(crate) fn page_replay(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Host:");
            ui.add(egui::TextEdit::singleline(&mut self.replay.host).desired_width(200.0));
            ui.label("Scheme:");
            egui::ComboBox::from_id_salt("scheme")
                .selected_text(if self.replay.scheme.is_empty() { "https" } else { &self.replay.scheme })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.replay.scheme, "https".into(), "https");
                    ui.selectable_value(&mut self.replay.scheme, "http".into(), "http");
                });
            ui.label("Port:");
            ui.add(egui::DragValue::new(&mut self.replay.port).range(1..=65535));
            if ui.add_enabled(!self.replay.sending, egui::Button::new(format!("{}  Send", icon::PAPER_PLANE_TILT))).clicked() {
                self.do_replay();
            }
            if self.replay.sending {
                ui.spinner();
            }
        });
        ui.separator();

        ui.columns(2, |cols| {
            cols[0].label("Raw request");
            egui::ScrollArea::both().id_salt("replay_raw").show(&mut cols[0], |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.replay.raw)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(26),
                );
            });

            let view = &mut self.replay.resp_body_view;
            egui::ScrollArea::vertical().id_salt("replay_resp").show(&mut cols[1], |ui| {
                if !self.replay.error.is_empty() {
                    ui.colored_label(egui::Color32::from_rgb(230, 110, 110), &self.replay.error);
                }
                match &self.replay.response {
                    Some(resp) => {
                        App::pane_header(ui, "Response", Some(resp));
                        ui.add_space(6.0);
                        crate::widgets::headers_ui(ui, &resp.header_pairs());
                        ui.add_space(8.0);
                        body_ui(ui, &resp.body_bytes(), view, "replay_body");
                    }
                    None => { ui.weak("No response yet."); }
                }
            });
        });
    }

    fn do_replay(&mut self) {
        self.replay.sending = true;
        self.replay.error.clear();
        let (raw, host, scheme, port) = (
            self.replay.raw.clone(),
            self.replay.host.clone(),
            if self.replay.scheme.is_empty() { "https".to_string() } else { self.replay.scheme.clone() },
            self.replay.port,
        );
        self.spawn(move |c| match c.replay(&raw, &host, &scheme, port) {
            Ok(r) => Box::new(move |app: &mut App| {
                app.replay.sending = false;
                if let Some(resp) = r.response {
                    app.replay.response = Some(resp);
                } else if !r.error.is_empty() {
                    app.replay.error = r.error;
                }
            }),
            Err(e) => Box::new(move |app: &mut App| {
                app.replay.sending = false;
                app.replay.error = format!("replay failed: {e}");
            }),
        });
    }
}
