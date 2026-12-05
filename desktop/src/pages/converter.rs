//! Converter page — algorithm picker + input/output panes.

use crate::app::App;
use crate::theme;
use crate::ui_kit as kit;
use egui_phosphor::regular as icon;

impl App {
    pub(crate) fn page_converter(&mut self, ui: &mut egui::Ui) {
        kit::page_header(ui, icon::BINARY, "Converter", |ui| {
            if ui.button(format!("{}  Transform", icon::ARROW_RIGHT)).clicked() {
                self.run_transform();
            }
            let current = self
                .converter
                .algorithms
                .iter()
                .find(|(id, _)| *id == self.converter.algorithm)
                .map(|(_, l)| l.clone())
                .unwrap_or_else(|| self.converter.algorithm.clone());
            egui::ComboBox::from_id_salt("algo")
                .selected_text(if current.is_empty() { "select…".into() } else { current })
                .width(200.0)
                .show_ui(ui, |ui| {
                    let algos = self.converter.algorithms.clone();
                    for (id, label) in algos {
                        ui.selectable_value(&mut self.converter.algorithm, id, label);
                    }
                });
            ui.label(egui::RichText::new("Algorithm:").color(theme::MUTED_FG));
        });

        egui::Frame::none().inner_margin(egui::Margin::same(12.0)).show(ui, |ui| {
            ui.columns(2, |cols| {
                cols[0].label(egui::RichText::new("Input").color(theme::MUTED_FG).strong().size(12.0));
                egui::ScrollArea::both().id_salt("conv_in").auto_shrink([false, false]).show(&mut cols[0], |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.converter.input)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .desired_rows(22),
                    );
                });
                cols[1].label(egui::RichText::new("Output").color(theme::MUTED_FG).strong().size(12.0));
                egui::ScrollArea::both().id_salt("conv_out").auto_shrink([false, false]).show(&mut cols[1], |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.converter.output.as_str())
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .desired_rows(22),
                    );
                });
            });
        });
    }

    fn run_transform(&mut self) {
        let (algo, input) = (self.converter.algorithm.clone(), self.converter.input.clone());
        if algo.is_empty() {
            self.toast_err("pick an algorithm");
            return;
        }
        self.spawn(move |c| match c.converter_transform(&algo, &input) {
            Ok(v) => Box::new(move |app: &mut App| {
                app.converter.output = v.get("output").and_then(|o| o.as_str()).unwrap_or("").to_string();
            }),
            Err(e) => Box::new(move |app: &mut App| app.toast_err(format!("transform: {e}"))),
        });
    }
}
