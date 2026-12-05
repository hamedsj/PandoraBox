//! History page: live traffic table + request/response inspector.

use egui_extras::{Column, TableBuilder};

use crate::api::models::Request;
use crate::app::{App, Page};
use crate::theme::{self, badge};
use crate::widgets::{body_ui, headers_ui, icon_button, method_color, status_color};
use egui_phosphor::regular as icon;

impl App {
    pub(crate) fn page_history(&mut self, ui: &mut egui::Ui) {
        // Filter bar
        ui.horizontal(|ui| {
            ui.label("Host:");
            ui.add(egui::TextEdit::singleline(&mut self.f_host).desired_width(160.0));
            ui.label("Method:");
            ui.add(egui::TextEdit::singleline(&mut self.f_method).desired_width(70.0));
            ui.label("Search:");
            ui.add(egui::TextEdit::singleline(&mut self.f_search).desired_width(180.0));
            if ui.button(format!("{}  Apply", icon::CHECK)).clicked() {
                self.load_requests();
            }
            if ui.button(format!("{}  Reset", icon::ARROW_COUNTER_CLOCKWISE)).clicked() {
                self.f_host.clear();
                self.f_method.clear();
                self.f_search.clear();
                self.load_requests();
            }
            if ui.button(format!("{}  Refresh", icon::ARROWS_CLOCKWISE)).clicked() {
                self.load_requests();
            }
            ui.separator();
            if ui.button(format!("{}  Clear all", icon::TRASH)).clicked() {
                self.spawn(|c| match c.clear_requests() {
                    Ok(_) => Box::new(|app: &mut App| {
                        app.requests.clear();
                        app.detail = None;
                        app.selected = None;
                        app.toast_ok("cleared traffic");
                    }),
                    Err(e) => Box::new(move |app: &mut App| app.toast_err(format!("clear: {e}"))),
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.weak(format!("{} shown / {} total", self.requests.len(), self.total));
                if self.loading_requests {
                    ui.spinner();
                }
            });
        });
        ui.separator();

        let avail = ui.available_height();
        let table_h = if self.selected.is_some() { (avail * 0.45).max(120.0) } else { avail };

        let mut clicked: Option<i64> = None;
        let selected = self.selected;
        ui.push_id("traffic_table", |ui| {
            ui.set_max_height(table_h);
            let reqs = &self.requests;
            TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .sense(egui::Sense::click())
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::exact(50.0))
                .column(Column::exact(64.0))
                .column(Column::initial(170.0).clip(true))
                .column(Column::remainder().clip(true))
                .column(Column::exact(56.0))
                .column(Column::exact(70.0))
                .header(20.0, |mut h| {
                    h.col(|ui| { ui.strong("ID"); });
                    h.col(|ui| { ui.strong("Method"); });
                    h.col(|ui| { ui.strong("Host"); });
                    h.col(|ui| { ui.strong("Path"); });
                    h.col(|ui| { ui.strong("Status"); });
                    h.col(|ui| { ui.strong("Time"); });
                })
                .body(|mut body| {
                    body.rows(18.0, reqs.len(), |mut row| {
                        let r: &Request = &reqs[row.index()];
                        row.set_selected(selected == Some(r.id));
                        row.col(|ui| { ui.monospace(r.id.to_string()); });
                        row.col(|ui| {
                            badge(ui, &r.method, method_color(&r.method));
                        });
                        row.col(|ui| { ui.label(&r.host); });
                        row.col(|ui| {
                            let mut p = r.full_path();
                            if r.is_websocket() { p = format!("🔌 {p}"); }
                            ui.monospace(p);
                        });
                        row.col(|ui| match &r.response {
                            Some(resp) => {
                                badge(ui, &resp.status_code.to_string(), status_color(resp.status_code));
                            }
                            None => { ui.weak("—"); }
                        });
                        row.col(|ui| {
                            let t = r.response.as_ref().map(|x| x.duration_ms).unwrap_or(0);
                            ui.weak(format!("{t}ms"));
                        });
                        if row.response().clicked() {
                            clicked = Some(r.id);
                        }
                    });
                });
        });

        if let Some(id) = clicked {
            self.open_request(id);
        }

        if self.selected.is_some() {
            ui.separator();
            self.inspector(ui);
        }
    }

    fn inspector(&mut self, ui: &mut egui::Ui) {
        let Some(d) = self.detail.clone() else {
            ui.weak("loading…");
            return;
        };

        // ── Header action bar ──
        let mut do_close = false;
        let mut do_delete = false;
        let mut do_replay = false;
        let mut do_copy = false;
        egui::Frame::none()
            .fill(theme::CARD)
            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    badge(ui, &d.method, method_color(&d.method));
                    let url = format!("{}://{}{}", d.scheme, d.host, d.path);
                    ui.label(egui::RichText::new(url).color(theme::MUTED_FG).monospace().size(12.0));
                    if !d.query.is_empty() {
                        ui.label(egui::RichText::new(format!("?{}", d.query)).color(theme::MUTED_FG).monospace().size(12.0));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(ui, icon::X, "Close").clicked() { do_close = true; }
                        if icon_button(ui, icon::TRASH, "Delete").clicked() { do_delete = true; }
                        if icon_button(ui, icon::PAPER_PLANE_TILT, "Send to Replay").clicked() { do_replay = true; }
                        if icon_button(ui, icon::COPY, "Copy raw request").clicked() { do_copy = true; }
                    });
                });
            });
        ui.painter().hline(ui.max_rect().x_range(), ui.min_rect().bottom(), egui::Stroke::new(1.0, theme::BORDER));

        if do_close { self.selected = None; self.detail = None; return; }
        if do_copy {
            let raw = Self::build_raw(&d);
            ui.ctx().copy_text(raw);
            self.toast_ok("copied raw request");
        }
        if do_replay {
            self.send_to_replay(&d);
            self.page = Page::Replay;
            self.toast_ok("loaded into Replay");
            return;
        }
        if do_delete {
            let id = d.id;
            self.spawn(move |c| match c.delete_request(id) {
                Ok(_) => Box::new(move |app: &mut App| {
                    app.requests.retain(|r| r.id != id);
                    app.detail = None;
                    app.selected = None;
                }),
                Err(e) => Box::new(move |app: &mut App| app.toast_err(format!("delete: {e}"))),
            });
            return;
        }

        // ── Resizable request/response split (vertical) ──
        let avail_h = ui.available_height();
        let sep_h = 6.0;
        let top_h = ((avail_h - sep_h) * self.inspector_split).clamp(60.0, (avail_h - sep_h - 60.0).max(60.0));

        // Request pane
        ui.scope(|ui| {
            ui.set_height(top_h);
            Self::pane_header(ui, "Request", None);
            egui::ScrollArea::both().id_salt("insp_req").auto_shrink([false, false]).show(ui, |ui| {
                egui::Frame::none().inner_margin(egui::Margin::same(10.0)).show(ui, |ui| {
                    headers_ui(ui, &d.header_pairs());
                    let body = d.body_bytes();
                    if !body.is_empty() {
                        ui.add_space(8.0);
                        body_ui(ui, &body, &mut self.req_body_view, "req_body");
                    }
                });
            });
        });

        // Divider
        let (sep_rect, sep_resp) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), sep_h), egui::Sense::drag());
        let sep_col = if sep_resp.hovered() || sep_resp.dragged() { theme::PRIMARY } else { theme::BORDER };
        ui.painter().rect_filled(sep_rect, egui::Rounding::ZERO, sep_col);
        if sep_resp.hovered() || sep_resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        if sep_resp.dragged() {
            self.inspector_split = (self.inspector_split + sep_resp.drag_delta().y / avail_h).clamp(0.15, 0.85);
        }

        // Response pane
        ui.scope(|ui| {
            match &d.response {
                Some(resp) => {
                    Self::pane_header(ui, "Response", Some(resp));
                    egui::ScrollArea::both().id_salt("insp_resp").auto_shrink([false, false]).show(ui, |ui| {
                        egui::Frame::none().inner_margin(egui::Margin::same(10.0)).show(ui, |ui| {
                            headers_ui(ui, &resp.header_pairs());
                            let body = resp.body_bytes();
                            if !body.is_empty() {
                                ui.add_space(8.0);
                                body_ui(ui, &body, &mut self.resp_body_view, "resp_body");
                            }
                        });
                    });
                }
                None => {
                    Self::pane_header(ui, "Response", None);
                    ui.add_space(10.0);
                    ui.weak("  (no response captured)");
                }
            }
        });
    }

    /// Sub-header strip for a pane: colored label + optional status badge.
    pub(crate) fn pane_header(ui: &mut egui::Ui, title: &str, resp: Option<&crate::api::models::Response>) {
        egui::Frame::none()
            .fill(egui::Color32::from_rgb(20, 23, 29))
            .inner_margin(egui::Margin::symmetric(10.0, 4.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(title).color(theme::PRIMARY_TEXT).strong().size(12.0));
                    if let Some(r) = resp {
                        badge(ui, &r.status_code.to_string(), status_color(r.status_code));
                        ui.weak(format!("{} · {} bytes · {}ms", r.status_text, r.size_bytes, r.duration_ms));
                    }
                });
            });
        ui.painter().hline(ui.max_rect().x_range(), ui.min_rect().bottom(), egui::Stroke::new(1.0, theme::BORDER));
    }

        /// Build a raw HTTP/1.1 request string from a captured request.
    pub(crate) fn build_raw(req: &Request) -> String {
        let mut raw = format!("{} {} HTTP/1.1\r\n", req.method, req.full_path());
        let mut has_host = false;
        for (k, v) in req.header_pairs() {
            if k.eq_ignore_ascii_case("host") { has_host = true; }
            raw.push_str(&format!("{k}: {v}\r\n"));
        }
        if !has_host {
            raw.push_str(&format!("Host: {}\r\n", req.host));
        }
        raw.push_str("\r\n");
        raw.push_str(&String::from_utf8_lossy(&req.body_bytes()));
        raw
    }

    /// Build a raw HTTP/1.1 request from a captured request and load it into
    /// the Replay page state.
    pub(crate) fn send_to_replay(&mut self, req: &Request) {
        self.replay.raw = Self::build_raw(req);
        self.replay.host = req.host.clone();
        self.replay.scheme = if req.scheme.is_empty() { "https".into() } else { req.scheme.clone() };
        self.replay.port = if self.replay.scheme == "https" { 443 } else { 80 };
        self.replay.response = None;
        self.replay.error.clear();
    }
}
