//! Root egui application: shared state, the off-thread job system, WebSocket
//! event application, and the panel layout. Page rendering lives in `pages/*`
//! as `impl App` blocks (fields are `pub(crate)` for that reason).

use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use egui::Color32;

use crate::api::models::*;
use crate::api::ws::Envelope;
use crate::api::ApiClient;
use crate::backend::API_BASE;
use crate::widgets::BodyView;

/// A mutation to run on the UI thread, produced by a background worker.
pub type UiJob = Box<dyn FnOnce(&mut App) + Send + 'static>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    History,
    Intercept,
    Replay,
    Intruder,
    Flows,
    Converter,
    MatchReplace,
    Middleware,
    Organizer,
    Collaborator,
    Sitemap,
    Scope,
    Settings,
}

impl Page {
    pub const ALL: [Page; 13] = [
        Page::History, Page::Intercept, Page::Replay, Page::Intruder, Page::Flows,
        Page::Converter, Page::MatchReplace, Page::Middleware, Page::Organizer,
        Page::Collaborator, Page::Sitemap, Page::Scope, Page::Settings,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Page::History => "History",
            Page::Intercept => "Intercept",
            Page::Replay => "Replay",
            Page::Intruder => "Intruder",
            Page::Flows => "Flows",
            Page::Converter => "Converter",
            Page::MatchReplace => "Match & Replace",
            Page::Middleware => "Middleware",
            Page::Organizer => "Organizer",
            Page::Collaborator => "Collaborator",
            Page::Sitemap => "Sitemap",
            Page::Scope => "Scope",
            Page::Settings => "Settings",
        }
    }

    pub fn icon(self) -> &'static str {
        use egui_phosphor::regular as i;
        match self {
            Page::Intercept => i::SHIELD,
            Page::History => i::GLOBE,
            Page::Scope => i::TARGET,
            Page::MatchReplace => i::SWAP,
            Page::Sitemap => i::TREE_STRUCTURE,
            Page::Replay => i::ARROW_COUNTER_CLOCKWISE,
            Page::Converter => i::BINARY,
            Page::Intruder => i::CROSSHAIR,
            Page::Collaborator => i::BROADCAST,
            Page::Flows => i::GIT_BRANCH,
            Page::Organizer => i::FOLDER_OPEN,
            Page::Middleware => i::STACK,
            Page::Settings => i::GEAR,
        }
    }

    /// Sidebar order, matching ui/src/components/layout/Sidebar.tsx (no Middleware).
    pub const NAV: [Page; 12] = [
        Page::Intercept, Page::History, Page::Scope, Page::MatchReplace,
        Page::Sitemap, Page::Replay, Page::Converter, Page::Intruder,
        Page::Collaborator, Page::Flows, Page::Organizer, Page::Settings,
    ];
}

#[derive(Default)]
pub struct ReplayState {
    pub raw: String,
    pub host: String,
    pub scheme: String,
    pub port: u16,
    pub sending: bool,
    pub response: Option<Response>,
    pub error: String,
    pub resp_body_view: BodyView,
}

#[derive(Default)]
pub struct ConverterState {
    pub algorithm: String,
    pub algorithms: Vec<(String, String)>, // (id, label)
    pub input: String,
    pub output: String,
}

#[derive(Default)]
pub struct MatchReplaceDraft {
    pub name: String,
    pub target: String,
    pub is_regex: bool,
    pub r#match: String,
    pub replace: String,
}

pub struct App {
    pub(crate) ctx: egui::Context,
    pub(crate) client: ApiClient,
    pub(crate) ws_rx: Receiver<Envelope>,
    pub(crate) jobs_tx: Sender<UiJob>,
    pub(crate) jobs_rx: Receiver<UiJob>,

    pub(crate) page: Page,
    pub(crate) status: Option<ProxyStatus>,
    pub(crate) status_err: Option<String>,
    pub(crate) last_poll: Option<Instant>,
    pub(crate) toast: Option<(String, Color32, Instant)>,

    // History
    pub(crate) requests: Vec<Request>,
    pub(crate) total: i64,
    pub(crate) f_host: String,
    pub(crate) f_method: String,
    pub(crate) f_search: String,
    pub(crate) selected: Option<i64>,
    pub(crate) detail: Option<Request>,
    pub(crate) req_body_view: BodyView,
    pub(crate) resp_body_view: BodyView,
    pub(crate) inspector_split: f32,
    pub(crate) loading_requests: bool,

    // Intercept
    pub(crate) intercept_queue: Vec<InterceptEntry>,
    pub(crate) intercept_edit: Option<(i64, String)>,

    // Replay / Converter / Scope / Match&Replace
    pub(crate) replay: ReplayState,
    pub(crate) converter: ConverterState,
    pub(crate) project: Option<ProjectInfo>,
    pub(crate) scope_draft: ScopeRule,
    pub(crate) scope_draft_include: bool,
    pub(crate) scope_dirty: bool,
    pub(crate) mr_tab: usize,
    pub(crate) mr_draft: MatchReplaceDraft,

    // Generic caches + scratch inputs for the remaining pages
    pub(crate) generic: std::collections::HashMap<&'static str, serde_json::Value>,
    pub(crate) scratch: String,
    pub(crate) scratch2: String,
    pub(crate) console: Vec<String>,
    pub(crate) show_console: bool,
    pub(crate) tray: Option<crate::tray::Tray>,
    pub(crate) logo: Option<egui::TextureHandle>,
    shot_path: Option<String>,
    shot_start: Option<std::time::Instant>,
    shot_done: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::theme::apply(&cc.egui_ctx);
        let logo = crate::theme::load_logo(&cc.egui_ctx);

        let (ws_tx, ws_rx) = std::sync::mpsc::channel();
        crate::api::ws::spawn(
            format!("{API_BASE}/ws").replacen("http", "ws", 1),
            ws_tx,
            cc.egui_ctx.clone(),
        );

        let (jobs_tx, jobs_rx) = std::sync::mpsc::channel();

        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            client: ApiClient::new(API_BASE),
            ws_rx,
            jobs_tx,
            jobs_rx,
            page: match std::env::var("PANDORABOX_PAGE").ok().as_deref() {
                Some("scope") => Page::Scope,
                Some("settings") => Page::Settings,
                Some("matchreplace") => Page::MatchReplace,
                Some("intercept") => Page::Intercept,
                Some("converter") => Page::Converter,
                _ => Page::History,
            },
            status: None,
            status_err: None,
            last_poll: None,
            toast: None,
            requests: Vec::new(),
            total: 0,
            f_host: String::new(),
            f_method: String::new(),
            f_search: String::new(),
            selected: None,
            detail: None,
            req_body_view: BodyView::default(),
            resp_body_view: BodyView::default(),
            inspector_split: 0.5,
            loading_requests: false,
            intercept_queue: Vec::new(),
            intercept_edit: None,
            replay: ReplayState::default(),
            converter: ConverterState::default(),
            project: None,
            scope_draft: ScopeRule { enabled: true, pattern_type: "wildcard".into(), ..Default::default() },
            scope_draft_include: true,
            scope_dirty: false,
            mr_tab: 0,
            mr_draft: MatchReplaceDraft { target: "req-header".into(), ..Default::default() },
            generic: std::collections::HashMap::new(),
            scratch: String::new(),
            scratch2: String::new(),
            console: Vec::new(),
            show_console: false,
            tray: crate::tray::Tray::new(),
            logo,
            shot_path: std::env::var("PANDORABOX_SHOT").ok().filter(|p| !p.is_empty()),
            shot_start: None,
            shot_done: false,
        };

        app.load_requests();
        app.refresh_project();
        app.load_converter_algorithms();
        app
    }

    // ── Job system ────────────────────────────────────────────────────────
    /// Run `work` on a worker thread; its returned closure mutates the App on
    /// the UI thread next frame.
    pub(crate) fn spawn<F>(&self, work: F)
    where
        F: FnOnce(&ApiClient) -> UiJob + Send + 'static,
    {
        let client = self.client.clone();
        let tx = self.jobs_tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let job = work(&client);
            let _ = tx.send(job);
            ctx.request_repaint();
        });
    }

    pub(crate) fn toast_ok(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Color32::from_rgb(120, 200, 120), Instant::now()));
    }
    pub(crate) fn toast_err(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Color32::from_rgb(230, 110, 110), Instant::now()));
    }

    // ── Data loads ──────────────────────────────────────────────────────
    pub(crate) fn load_requests(&mut self) {
        self.loading_requests = true;
        let (host, method, search) = (self.f_host.clone(), self.f_method.clone(), self.f_search.clone());
        self.spawn(move |c| {
            let mut last = String::new();
            for attempt in 0..5 {
                match c.list_requests(&host, &method, &search, 500, 0) {
                    Ok(list) => {
                        return Box::new(move |app: &mut App| {
                            app.requests = list.requests;
                            app.requests.sort_by(|a, b| b.id.cmp(&a.id));
                            app.total = list.total;
                            app.loading_requests = false;
                        });
                    }
                    Err(e) => {
                        last = e;
                        if attempt < 4 {
                            std::thread::sleep(std::time::Duration::from_millis(350));
                        }
                    }
                }
            }
            Box::new(move |app: &mut App| {
                app.loading_requests = false;
                app.toast_err(format!("load traffic: {last}"));
            })
        });
    }

    pub(crate) fn open_request(&mut self, id: i64) {
        self.selected = Some(id);
        self.spawn(move |c| match c.get_request(id) {
            Ok(req) => Box::new(move |app: &mut App| app.detail = Some(req)),
            Err(e) => Box::new(move |app: &mut App| app.toast_err(format!("open request: {e}"))),
        });
    }

    pub(crate) fn refresh_intercept(&mut self) {
        self.spawn(|c| match c.intercept_queue() {
            Ok(v) => Box::new(move |app: &mut App| {
                let entries: Vec<InterceptEntry> = v
                    .get("queue")
                    .or_else(|| v.get("entries"))
                    .and_then(|q| serde_json::from_value(q.clone()).ok())
                    .or_else(|| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                app.intercept_queue = entries;
            }),
            Err(e) => Box::new(move |app: &mut App| app.toast_err(format!("intercept queue: {e}"))),
        });
    }

    pub(crate) fn refresh_project(&mut self) {
        self.spawn(|c| match c.get_project() {
            Ok(v) => Box::new(move |app: &mut App| {
                if let Ok(info) = serde_json::from_value::<ProjectInfo>(v) {
                    app.project = Some(info);
                }
            }),
            Err(e) => Box::new(move |app: &mut App| app.toast_err(format!("project: {e}"))),
        });
    }

    pub(crate) fn load_converter_algorithms(&mut self) {
        self.spawn(|c| match c.get_converter() {
            Ok(v) => Box::new(move |app: &mut App| {
                // Best-effort: pull a list of algorithm names if present.
                if let Some(arr) = v.get("algorithms").and_then(|a| a.as_array()) {
                    app.converter.algorithms = arr
                        .iter()
                        .filter_map(|x| {
                            let id = x.get("id")?.as_str()?.to_string();
                            let label = x.get("label").and_then(|l| l.as_str()).unwrap_or(&id).to_string();
                            Some((id, label))
                        })
                        .collect();
                    if app.converter.algorithm.is_empty() {
                        if let Some((id, _)) = app.converter.algorithms.first() {
                            app.converter.algorithm = id.clone();
                        }
                    }
                }
            }),
            Err(_) => Box::new(|_app: &mut App| {}),
        });
    }

    // ── WS event application ───────────────────────────────────────────────
    fn apply_envelope(&mut self, env: Envelope) {
        match env.kind.as_str() {
            "request.captured" => {
                if let Ok(req) = serde_json::from_value::<Request>(env.data) {
                    self.upsert_request(req);
                }
            }
            "response.received" => {
                if let Ok(resp) = serde_json::from_value::<Response>(env.data) {
                    if let Some(r) = self.requests.iter_mut().find(|r| r.id == resp.request_id) {
                        r.response = Some(resp.clone());
                    }
                    if let Some(d) = self.detail.as_mut() {
                        if d.id == resp.request_id {
                            d.response = Some(resp);
                        }
                    }
                }
            }
            "request.deleted" => {
                if let Some(id) = env.data.get("id").and_then(|v| v.as_i64()) {
                    self.requests.retain(|r| r.id != id);
                }
            }
            "requests.cleared" => {
                self.requests.clear();
                self.detail = None;
                self.selected = None;
            }
            "intercept.held" | "intercept.resolved" => self.refresh_intercept(),
            "console.output" => {
                let src = env.data.get("source").and_then(|x| x.as_str()).unwrap_or("");
                let text = env.data.get("text").and_then(|x| x.as_str()).unwrap_or("");
                self.console.push(format!("[{src}] {text}"));
                if self.console.len() > 1000 {
                    let drop = self.console.len() - 1000;
                    self.console.drain(0..drop);
                }
            }
            "proxy.status" => {
                if let Ok(s) = serde_json::from_value::<ProxyStatus>(env.data) {
                    self.status = Some(s);
                }
            }
            _ => {}
        }
    }

    fn upsert_request(&mut self, req: Request) {
        if let Some(existing) = self.requests.iter_mut().find(|r| r.id == req.id) {
            *existing = req;
        } else {
            // ids increase monotonically → newest goes to the front.
            self.requests.insert(0, req);
            if self.requests.len() > 2000 {
                self.requests.truncate(2000);
            }
        }
    }

    fn maybe_poll_status(&mut self) {
        let due = self.last_poll.map(|t| t.elapsed() >= Duration::from_secs(2)).unwrap_or(true);
        if !due {
            return;
        }
        self.last_poll = Some(Instant::now());
        self.spawn(|c| match c.proxy_status() {
            Ok(s) => Box::new(move |app: &mut App| {
                app.status = Some(s);
                app.status_err = None;
            }),
            Err(e) => Box::new(move |app: &mut App| {
                app.status = None;
                app.status_err = Some(e);
            }),
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Drain background work and live events.
        while let Ok(job) = self.jobs_rx.try_recv() {
            job(self);
        }
        while let Ok(env) = self.ws_rx.try_recv() {
            self.apply_envelope(env);
        }
        self.maybe_poll_status();
        self.handle_tray(ctx);
        self.handle_shot(ctx);
        ctx.request_repaint_after(Duration::from_millis(750));

        self.top_bar(ctx);
        self.status_bar(ctx);
        self.console_panel(ctx);
        self.nav(ctx);

        egui::CentralPanel::default().show(ctx, |ui| match self.page {
            Page::History => self.page_history(ui),
            Page::Intercept => self.page_intercept(ui),
            Page::Replay => self.page_replay(ui),
            Page::Converter => self.page_converter(ui),
            Page::Scope => self.page_scope(ui),
            Page::MatchReplace => self.page_matchreplace(ui),
            Page::Settings => self.page_settings(ui),
            other => self.page_generic(ui, other),
        });
    }
}

impl App {
    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(p) = &self.project {
                    ui.label(egui::RichText::new(egui_phosphor::regular::FOLDER_OPEN).color(crate::theme::MUTED_FG));
                    ui.label(egui::RichText::new(&p.name).color(crate::theme::FG));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some((msg, color, t)) = &self.toast {
                        if t.elapsed() < Duration::from_secs(5) {
                            ui.colored_label(*color, msg);
                        }
                    }
                });
            });
        });
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| match (&self.status, &self.status_err) {
                (Some(s), _) => {
                    let dot = if s.running { "🟢" } else { "🔴" };
                    ui.label(format!(
                        "{dot} proxy :{}  ·  {} requests  ·  intercept {}  ·  queue {}",
                        s.port,
                        s.request_count,
                        if s.intercept_enabled { "on" } else { "off" },
                        s.queue_length
                    ));
                }
                (None, Some(err)) => {
                    ui.colored_label(Color32::from_rgb(230, 110, 110), format!("⚠ backend unreachable: {err}"));
                }
                (None, None) => {
                    ui.label("… connecting to backend");
                }
            });
        });
    }

    fn nav(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(208.0)
            .frame(egui::Frame::none().fill(crate::theme::CARD).inner_margin(egui::Margin {
                left: 10.0, right: 10.0, top: 8.0, bottom: 8.0,
            }))
            .show(ctx, |ui| {
                // Logo block (bg-primary/20 rounded) like the React sidebar.
                egui::Frame::none()
                    .fill(crate::theme::ACTIVE_BG)
                    .rounding(egui::Rounding::same(8.0))
                    .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if let Some(tex) = &self.logo {
                                ui.add(egui::Image::new(tex).fit_to_exact_size(egui::vec2(20.0, 20.0)));
                            }
                            ui.label(egui::RichText::new("PandoraBox").color(crate::theme::FG).strong());
                        });
                    });
                ui.add_space(8.0);

                for page in Page::NAV {
                    let active = self.page == page;
                    let queue = if page == Page::Intercept {
                        self.status.as_ref().map(|s| s.queue_length).unwrap_or(0)
                    } else {
                        0
                    };
                    if self.nav_item(ui, page, active, queue).clicked() {
                        self.page = page;
                        if page == Page::Intercept {
                            self.refresh_intercept();
                        }
                        if page == Page::Scope || page == Page::MatchReplace {
                            self.refresh_project();
                        }
                    }
                }

                // Bottom: console toggle.
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.add_space(4.0);
                    let txt = format!("{}  Console", egui_phosphor::regular::TERMINAL_WINDOW);
                    if ui
                        .add_sized([ui.available_width(), 30.0], egui::SelectableLabel::new(self.show_console, txt))
                        .clicked()
                    {
                        self.show_console = !self.show_console;
                    }
                });
            });
    }

    /// One sidebar row: icon + label, with the React active (red) / hover look.
    fn nav_item(&self, ui: &mut egui::Ui, page: Page, active: bool, queue: i64) -> egui::Response {
        let h = 34.0;
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
        let rounding = egui::Rounding::same(8.0);
        if active {
            ui.painter().rect_filled(rect, rounding, crate::theme::ACTIVE_BG);
        } else if resp.hovered() {
            ui.painter().rect_filled(rect, rounding, crate::theme::HOVER_BG);
        }
        let color = if active { crate::theme::PRIMARY_TEXT } else if resp.hovered() { crate::theme::FG } else { crate::theme::MUTED_FG };
        let text = format!("{}   {}", page.icon(), page.label());
        let pos = rect.left_center() + egui::vec2(12.0, 0.0);
        ui.painter().text(
            pos,
            egui::Align2::LEFT_CENTER,
            text,
            egui::FontId::new(13.0, egui::FontFamily::Monospace),
            color,
        );
        if queue > 0 {
            let bpos = rect.right_center() - egui::vec2(14.0, 0.0);
            ui.painter().text(
                bpos,
                egui::Align2::RIGHT_CENTER,
                format!("{queue}"),
                egui::FontId::new(12.0, egui::FontFamily::Monospace),
                crate::theme::PRIMARY_TEXT,
            );
        }
        resp
    }

    fn handle_shot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.shot_path.clone() else { return };
        if self.shot_done {
            return;
        }
        ctx.request_repaint();
        let start = *self.shot_start.get_or_insert_with(std::time::Instant::now);
        let secs = start.elapsed().as_secs_f32();
        // Auto-open the latest request so the inspector is visible in the shot.
        if secs >= 2.0 && self.selected.is_none() && self.page == Page::History {
            if let Some(first) = self.requests.first() {
                let id = first.id;
                self.open_request(id);
            }
        }
        if (4.0..4.2).contains(&secs) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }
        if secs >= 4.0 {
            let img = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(image) = img {
                let [w, h] = image.size;
                let mut buf = Vec::with_capacity(w * h * 4);
                for px in &image.pixels {
                    buf.extend_from_slice(&[px.r(), px.g(), px.b(), px.a()]);
                }
                if let Some(im) = image::RgbaImage::from_raw(w as u32, h as u32, buf) {
                    let _ = im.save(&path);
                    log::info!("screenshot saved: {path}");
                }
                self.shot_done = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn handle_tray(&mut self, ctx: &egui::Context) {
        let Some(tray) = &self.tray else { return };
        for action in tray.poll() {
            match action {
                crate::tray::TrayAction::Show => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                crate::tray::TrayAction::OpenBrowser => {
                    crate::tray::open_url(crate::backend::API_BASE);
                }
                crate::tray::TrayAction::Quit => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn console_panel(&mut self, ctx: &egui::Context) {
        if !self.show_console {
            return;
        }
        egui::TopBottomPanel::bottom("console")
            .resizable(true)
            .default_height(160.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Console").strong());
                    if ui.button("Clear").clicked() {
                        self.console.clear();
                    }
                });
                egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                    for line in &self.console {
                        ui.monospace(line);
                    }
                });
            });
    }
}
