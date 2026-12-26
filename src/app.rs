//! The main window: sidebar navigation and one page per task.

use crate::obd::{self, Bus};
use crate::widgets::*;
use crate::worker::{self, AdapterInfo, Cmd, DtcEntry, DtcKind, Event, LogKind, ModuleState, PortChoice, VehicleInfo};
use eframe::egui::{self, Color32, RichText, Vec2};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Modules,
    Codes,
    Live,
    Tests,
    Service,
    Terminal,
    Log,
    Settings,
}

const PAGES: &[(Page, &str, &str)] = &[
    (Page::Home, "🔌", "Connection"),
    (Page::Modules, "🗄", "Modules"),
    (Page::Codes, "⚠", "Fault codes"),
    (Page::Live, "📈", "Live data"),
    (Page::Tests, "✔", "Readiness"),
    (Page::Service, "🔧", "Service"),
    (Page::Terminal, "⌨", "Terminal"),
    (Page::Log, "📋", "Session log"),
    (Page::Settings, "⚙", "Settings"),
];

const BAUDS: &[u32] = &[38_400, 57_600, 115_200, 230_400, 500_000, 1_000_000, 2_000_000];
const HISTORY_SECS: f64 = 60.0;

struct Settings {
    imperial: bool,
    ms_can: bool,
    confirm_clear: bool,
    auto_scan: bool,
}

struct LogLine {
    t: f64,
    kind: LogKind,
    text: String,
}

pub struct App {
    tx: Sender<Cmd>,
    rx: Receiver<Event>,
    start: Instant,
    page: Page,
    ports: Vec<(String, String)>,
    port: PortChoice,
    baud: u32,
    adapter: Option<AdapterInfo>,
    connecting: bool,
    last_error: Option<String>,
    vehicle: Option<VehicleInfo>,
    modules: Vec<ModuleState>,
    dtcs: Vec<DtcEntry>,
    dtcs_read: bool,
    /// Modules whose fault codes could not be read.
    dtcs_failed: Vec<String>,
    dtc_filter: String,
    readiness: Option<Vec<u8>>,
    live_on: bool,
    live_sel: Vec<u8>,
    live_vals: HashMap<u8, f64>,
    history: HashMap<u8, VecDeque<(f64, f64)>>,
    live_rate: f64,
    pid_search: String,
    recording: bool,
    rec_rows: Vec<(f64, Vec<(u8, f64)>)>,
    log: Vec<LogLine>,
    log_raw: bool,
    busy: Option<String>,
    progress: f32,
    term_input: String,
    term: Vec<(String, String)>,
    settings: Settings,
    confirm_clear: bool,
    toast: Option<(String, Instant, Color32)>,
    shot: Option<(PathBuf, u32)>,
    demo: Option<Page>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, shot: Option<PathBuf>, demo: Option<String>, theme: Option<String>) -> Self {
        // Start in the system's theme unless --theme says otherwise.
        let light = match theme.as_deref() {
            Some(t) => t.eq_ignore_ascii_case("light"),
            None => cc.integration_info.system_theme == Some(eframe::Theme::Light),
        };
        apply_theme(&cc.egui_ctx, light);
        let (ctx_tx, worker_rx) = channel();
        let (worker_tx, ctx_rx) = channel();
        let ctx = cc.egui_ctx.clone();
        worker::spawn(worker_rx, worker_tx, Box::new(move || ctx.request_repaint()));
        let mut app = App {
            tx: ctx_tx,
            rx: ctx_rx,
            start: Instant::now(),
            page: Page::Home,
            ports: Vec::new(),
            port: PortChoice::Practice,
            baud: 38_400,
            adapter: None,
            connecting: false,
            last_error: None,
            vehicle: None,
            modules: Vec::new(),
            dtcs: Vec::new(),
            dtcs_read: false,
            dtcs_failed: Vec::new(),
            dtc_filter: String::new(),
            readiness: None,
            live_on: false,
            live_sel: vec![0x0C, 0x0D, 0x05, 0x04, 0x11, 0x42],
            live_vals: HashMap::new(),
            history: HashMap::new(),
            live_rate: 0.0,
            pid_search: String::new(),
            recording: false,
            rec_rows: Vec::new(),
            log: Vec::new(),
            log_raw: true,
            busy: None,
            progress: 0.0,
            term_input: String::new(),
            term: Vec::new(),
            settings: Settings { imperial: false, ms_can: true, confirm_clear: true, auto_scan: true },
            confirm_clear: false,
            toast: None,
            shot: shot.map(|p| (p, 0)),
            demo: None,
        };
        app.refresh_ports();
        app.push_log(LogKind::Info, "Ready. Pick your adapter's port, or the practice car, then press Connect.");
        // --demo <page>: connect to the practice car and open a page (for previews).
        if let Some(d) = demo {
            let page = PAGES.iter().find(|(_, _, l)| l.to_ascii_lowercase().starts_with(&d.to_ascii_lowercase())).map(|p| p.0).unwrap_or(Page::Home);
            app.page = page;
            app.demo = Some(page);
            app.port = PortChoice::Practice;
            app.connect_clicked();
        }
        app
    }

    fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    fn push_log(&mut self, kind: LogKind, text: impl Into<String>) {
        let t = self.now();
        self.log.push(LogLine { t, kind, text: text.into() });
        if self.log.len() > 5000 {
            self.log.drain(..1000);
        }
    }

    fn toast(&mut self, text: impl Into<String>, color: Color32) {
        self.toast = Some((text.into(), Instant::now(), color));
    }

    fn refresh_ports(&mut self) {
        self.ports = serialport::available_ports()
            .unwrap_or_default()
            .into_iter()
            .map(|p| {
                let label = match &p.port_type {
                    serialport::SerialPortType::UsbPort(u) => format!("{} — {}", p.port_name, u.product.clone().unwrap_or_else(|| "USB serial".into())),
                    serialport::SerialPortType::BluetoothPort => format!("{} — Bluetooth", p.port_name),
                    _ => p.port_name.clone(),
                };
                (p.port_name, label)
            })
            .collect();
    }

    fn connected(&self) -> bool {
        self.adapter.is_some()
    }

    fn send(&mut self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    fn handle_events(&mut self) {
        while let Ok(e) = self.rx.try_recv() {
            match e {
                Event::Log(k, s) => self.push_log(k, s),
                Event::Busy(b) => {
                    if b.is_none() {
                        self.progress = 0.0;
                    }
                    self.busy = b;
                }
                Event::Progress(p) => self.progress = p,
                Event::Connected(info) => {
                    self.connecting = false;
                    self.last_error = None;
                    self.adapter = Some(info);
                }
                Event::Disconnected(why) => {
                    self.connecting = false;
                    self.adapter = None;
                    self.vehicle = None;
                    self.live_on = false;
                    self.modules.clear();
                    self.busy = None;
                    if let Some(w) = why {
                        self.last_error = Some(w.clone());
                        self.toast(w, pal().bad);
                    }
                }
                Event::Vehicle(v) => {
                    self.vehicle = Some(v);
                    if self.settings.auto_scan {
                        let ms = self.settings.ms_can;
                        self.send(Cmd::ScanModules { ms_can: ms });
                    }
                }
                Event::Modules(m) => {
                    self.modules = m;
                    match self.demo.take() {
                        Some(Page::Codes) => {
                            let ms = self.settings.ms_can;
                            self.send(Cmd::ReadDtcs { ms_can: ms });
                        }
                        Some(Page::Live) => self.start_live(),
                        Some(Page::Tests) => self.send(Cmd::ReadReadiness),
                        Some(Page::Terminal) => {
                            for c in ["ATI", "ATRV", "0902"] {
                                self.send(Cmd::Raw(c.into()));
                            }
                        }
                        _ => {}
                    }
                }
                Event::Dtcs(d, failed) => {
                    self.dtcs = d;
                    self.dtcs_failed = failed;
                    self.dtcs_read = true;
                    let n = self.dtcs.len();
                    self.toast(format!("{n} fault codes found"), if n == 0 && self.dtcs_failed.is_empty() { pal().good } else { pal().warn });
                }
                Event::Cleared(n) => self.toast(format!("Clear request accepted by {n} modules"), pal().good),
                Event::Readiness(r) => self.readiness = Some(r),
                Event::Live(vals, rate) => {
                    let t = self.now();
                    self.live_rate = rate;
                    for (pid, v) in &vals {
                        self.live_vals.insert(*pid, *v);
                        let h = self.history.entry(*pid).or_default();
                        h.push_back((t, *v));
                        while h.front().map(|(ht, _)| t - ht > HISTORY_SECS).unwrap_or(false) {
                            h.pop_front();
                        }
                    }
                    if self.recording {
                        self.rec_rows.push((t, vals));
                    }
                }
                Event::Raw(c, r) => self.term.push((c, r)),
            }
        }
    }

    fn connect_clicked(&mut self) {
        self.connecting = true;
        self.last_error = None;
        let (port, baud) = (self.port.clone(), self.baud);
        self.send(Cmd::Connect { port, baud });
    }

    fn start_live(&mut self) {
        self.live_on = true;
        let pids = self.live_sel.clone();
        self.send(Cmd::StartLive(pids));
    }

    fn stop_live(&mut self) {
        self.live_on = false;
        self.send(Cmd::StopLive);
    }

    fn output_dir() -> PathBuf {
        let base = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        let docs = base.join("Documents");
        let dir = if docs.exists() { docs } else { base }.join("OpenFord Scan");
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn stamp() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
    }

    fn save_csv(&mut self) {
        let mut pids: Vec<u8> = self.rec_rows.iter().flat_map(|r| r.1.iter().map(|x| x.0)).collect();
        pids.sort();
        pids.dedup();
        let mut s = String::from("time_s");
        for p in &pids {
            if let Some(d) = obd::pid_def(*p) {
                let (_, unit) = obd::display_value(d, 0.0, self.settings.imperial);
                s.push_str(&format!(",{} ({})", d.short, unit));
            }
        }
        s.push('\n');
        let t0 = self.rec_rows.first().map(|r| r.0).unwrap_or(0.0);
        for (t, vals) in &self.rec_rows {
            s.push_str(&format!("{:.3}", t - t0));
            for p in &pids {
                s.push(',');
                if let (Some(d), Some((_, v))) = (obd::pid_def(*p), vals.iter().find(|x| x.0 == *p)) {
                    s.push_str(&format!("{:.3}", obd::display_value(d, *v, self.settings.imperial).0));
                }
            }
            s.push('\n');
        }
        let path = Self::output_dir().join(format!("live-data-{}.csv", Self::stamp()));
        match std::fs::write(&path, s) {
            Ok(_) => {
                self.push_log(LogKind::Good, format!("Saved {} rows to {}", self.rec_rows.len(), path.display()));
                self.toast("Recording saved to Documents › OpenFord Scan", pal().good);
            }
            Err(e) => self.push_log(LogKind::Error, format!("Could not save recording: {e}")),
        }
    }

    fn save_log(&mut self) {
        let s: String = self.log.iter().map(|l| format!("{:>9.3}  {:?}  {}\n", l.t, l.kind, l.text)).collect();
        let path = Self::output_dir().join(format!("session-log-{}.txt", Self::stamp()));
        match std::fs::write(&path, s) {
            Ok(_) => self.toast("Log saved to Documents › OpenFord Scan", pal().good),
            Err(e) => self.push_log(LogKind::Error, format!("Could not save log: {e}")),
        }
    }

    // ───────────────────────── frame parts ─────────────────────────

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            ui.add_space(4.0);
            logo(ui, 40.0);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.add_space(3.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("OpenFord Scan").font(display(20.0)));
                ui.label(RichText::new("Open-source diagnostics for ELM327 / STN adapters").size(13.0).color(pal().muted));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                theme_switch(ui);
                if let Some(a) = self.adapter.clone() {
                    if danger_button(ui, "Disconnect", true) {
                        self.send(Cmd::Disconnect);
                    }
                    chip(ui, &format!("{}  ·  {}  ·  {}", a.port, a.version, a.voltage), pal().good);
                    status_dot(ui, pal().good);
                } else if self.connecting {
                    chip(ui, "Connecting…", pal().warn);
                    ui.add(egui::Spinner::new().size(16.0));
                } else {
                    if primary_button(ui, "Connect", true) {
                        self.connect_clicked();
                    }
                    chip(ui, "Not connected", pal().muted);
                    status_dot(ui, pal().muted);
                }
            });
        });
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        for (page, icon, label) in PAGES {
            let selected = self.page == *page;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), egui::Sense::click());
            let p = ui.painter();
            if selected {
                p.rect_filled(rect, egui::Rounding::same(8.0), pal().accent.gamma_multiply(0.16));
                p.rect_filled(egui::Rect::from_min_size(rect.min + Vec2::new(0.0, 8.0), Vec2::new(3.0, 22.0)), egui::Rounding::same(2.0), pal().accent);
            } else if resp.hovered() {
                p.rect_filled(rect, egui::Rounding::same(8.0), pal().card);
            }
            let col = if selected { pal().text } else { pal().muted };
            p.text(
                rect.min + Vec2::new(24.0, 19.0),
                egui::Align2::CENTER_CENTER,
                *icon,
                egui::FontId::proportional(16.0),
                if selected { pal().accent } else { pal().muted },
            );
            p.text(
                rect.min + Vec2::new(44.0, 19.0),
                egui::Align2::LEFT_CENTER,
                *label,
                if selected { strong(15.0) } else { egui::FontId::proportional(15.0) },
                col,
            );
            // little count badges
            let badge = match page {
                Page::Codes if self.dtcs_read => Some((self.dtcs.len().to_string(), if self.dtcs.is_empty() { pal().good } else { pal().warn })),
                Page::Modules if !self.modules.is_empty() => Some((self.modules.iter().filter(|m| m.present).count().to_string(), pal().accent)),
                Page::Live if self.live_on => Some(("Live".into(), pal().good)),
                _ => None,
            };
            if let Some((t, c)) = badge {
                let pos = egui::pos2(rect.max.x - 12.0, rect.center().y);
                let g = p.layout_no_wrap(t, egui::FontId::proportional(12.5), c);
                let r = egui::Rect::from_center_size(pos - Vec2::new(g.size().x / 2.0, 0.0), g.size() + Vec2::new(12.0, 4.0));
                p.rect_filled(r, egui::Rounding::same(9.0), c.gamma_multiply(0.18));
                p.galley(r.min + Vec2::new(6.0, 2.0), g, c);
            }
            if resp.clicked() {
                self.page = *page;
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
        // Vehicle summary pinned to the bottom of the sidebar.
        let card_h = 96.0;
        let gap = ui.available_height() - card_h - 12.0;
        if gap > 0.0 {
            ui.add_space(gap);
        }
        {
            egui::Frame::none()
                .fill(pal().card)
                .rounding(egui::Rounding::same(10.0))
                .stroke(egui::Stroke::new(1.0_f32, pal().border))
                .inner_margin(egui::Margin::same(12.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 4.0;
                    {
                        ui.label(RichText::new("Vehicle").size(12.5).color(pal().muted));
                        match &self.vehicle {
                            Some(v) => {
                                ui.label(RichText::new(format!("{} {}", v.model_year.map(|y| y.to_string()).unwrap_or_default(), v.maker)).font(strong(15.0)));
                                ui.label(RichText::new(&v.vin).monospace().size(11.5).color(pal().muted));
                            }
                            None => {
                                ui.label(RichText::new("No vehicle").font(strong(15.0)));
                                ui.label(RichText::new("Connect to identify it").size(13.0).color(pal().muted));
                            }
                        }
                    }
                });
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            if let Some(b) = &self.busy {
                ui.add(egui::Spinner::new().size(14.0));
                ui.label(RichText::new(b).size(13.5));
                if self.progress > 0.0 && self.progress < 1.0 {
                    ui.add(egui::ProgressBar::new(self.progress).desired_width(160.0).desired_height(8.0));
                }
            } else {
                let last = self.log.iter().rev().find(|l| !matches!(l.kind, LogKind::Tx | LogKind::Rx));
                if let Some(l) = last {
                    ui.label(RichText::new(&l.text).size(13.5).color(kind_color(l.kind)));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(if self.settings.imperial { "Imperial units" } else { "Metric units" }).size(13.0).color(pal().muted));
                if let Some(a) = &self.adapter {
                    ui.label(RichText::new(&a.protocol).size(13.0).color(pal().muted));
                    ui.label(RichText::new(format!("Ping {:.0} ms · {}", a.ping_ms, a.rating)).size(13.0).color(rating_color(&a.rating)));
                }
                if self.live_on {
                    ui.label(RichText::new(format!("{:.1} samples/s", self.live_rate)).size(13.0).color(pal().good));
                }
            });
        });
    }

    // ───────────────────────── pages ─────────────────────────

    fn page_home(&mut self, ui: &mut egui::Ui) {
        section_title(
            ui,
            "Connection",
            "Plug the adapter into the car's OBD port, switch the ignition on, then connect. No car nearby? Pick the practice car.",
        );
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            card_title(ui, "Adapter");
            ui.horizontal(|ui| {
                ui.label(RichText::new("Port").color(pal().muted));
                let sel = match &self.port {
                    PortChoice::Practice => "🚗  Practice car (no vehicle needed)".to_string(),
                    PortChoice::Serial(p) => self.ports.iter().find(|x| &x.0 == p).map(|x| x.1.clone()).unwrap_or_else(|| p.clone()),
                };
                let enabled = !self.connected() && !self.connecting;
                ui.add_enabled_ui(enabled, |ui| {
                    egui::ComboBox::from_id_source("port").selected_text(sel).width(320.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.port, PortChoice::Practice, "🚗  Practice car (no vehicle needed)");
                        for (name, label) in self.ports.clone() {
                            ui.selectable_value(&mut self.port, PortChoice::Serial(name.clone()), label);
                        }
                        if self.ports.is_empty() {
                            ui.label(RichText::new("No COM ports found — is the adapter plugged in / paired?").color(pal().muted));
                        }
                    });
                    if ghost_button(ui, "⟳ Refresh", enabled) {
                        self.refresh_ports();
                        let n = self.ports.len();
                        self.toast(format!("{n} COM ports found"), pal().accent);
                    }
                    ui.add_space(12.0);
                    ui.label(RichText::new("Speed").color(pal().muted));
                    egui::ComboBox::from_id_source("baud").selected_text(format!("{} baud", self.baud)).width(130.0).show_ui(ui, |ui| {
                        for b in BAUDS {
                            ui.selectable_value(&mut self.baud, *b, format!("{b} baud"));
                        }
                    });
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.connected() {
                        if danger_button(ui, "Disconnect", true) {
                            self.send(Cmd::Disconnect);
                        }
                    } else if self.connecting {
                        ui.add(egui::Spinner::new().size(18.0));
                    } else if primary_button(ui, "   Connect   ", true) {
                        self.connect_clicked();
                    }
                });
            });
            ui.add_space(2.0);
            ui.label(RichText::new("Most USB ELM327 adapters use 38400 baud; OBDLink / vLinker / STN-based adapters work at 115200 and above. The adapter's own speed to the car is set automatically.").size(13.0).color(pal().muted));
            if let Some(e) = &self.last_error {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("⚠ {e}")).color(pal().bad));
            }
        });
        ui.add_space(12.0);

        let w = ui.available_width();
        let tile_w = ((w - 3.0 * 12.0) / 4.0).max(150.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
            let sz = Vec2::new(tile_w, 96.0);
            match &self.adapter {
                Some(a) => {
                    stat_tile(ui, sz, "Adapter", &a.version, &a.chip, pal().muted);
                    stat_tile(ui, sz, "Response time", &format!("{:.0} ms", a.ping_ms), &a.rating, rating_color(&a.rating));
                    let volts: f64 = a.voltage.trim_end_matches(['V', 'v']).parse().unwrap_or(0.0);
                    let (vf, vc) = if volts >= 12.2 {
                        ("Battery OK", pal().good)
                    } else if volts >= 11.8 {
                        ("Battery low", pal().warn)
                    } else {
                        ("Check battery", pal().bad)
                    };
                    stat_tile(ui, sz, "Battery voltage", &a.voltage, vf, vc);
                    stat_tile(ui, sz, "Protocol", &a.protocol, &format!("{} baud to adapter", a.baud), pal().muted);
                }
                None => {
                    stat_tile(ui, sz, "Adapter", "—", "Not connected", pal().muted);
                    stat_tile(ui, sz, "Response time", "—", "Measured on connect", pal().muted);
                    stat_tile(ui, sz, "Battery voltage", "—", "Read from the OBD port", pal().muted);
                    stat_tile(ui, sz, "Protocol", "—", "HS-CAN 500k tried first", pal().muted);
                }
            }
        });
        ui.add_space(12.0);

        card(ui, |ui| {
            ui.set_width(ui.available_width());
            card_title(ui, "Vehicle");
            match &self.vehicle {
                Some(v) => {
                    egui::Grid::new("veh").num_columns(2).spacing([24.0, 6.0]).show(ui, |ui| {
                        ui.label(RichText::new("VIN").color(pal().muted));
                        ui.label(RichText::new(&v.vin).monospace().size(15.0));
                        ui.end_row();
                        ui.label(RichText::new("Make").color(pal().muted));
                        ui.label(&v.maker);
                        ui.end_row();
                        ui.label(RichText::new("Model year").color(pal().muted));
                        ui.label(v.model_year.map(|y| y.to_string()).unwrap_or_else(|| "unknown".into()));
                        ui.end_row();
                        ui.label(RichText::new("Live values offered").color(pal().muted));
                        ui.label(format!("{} standard values", v.supported_pids.len()));
                        ui.end_row();
                        ui.label(RichText::new("Modules found").color(pal().muted));
                        ui.label(if self.modules.is_empty() {
                            "not scanned yet".to_string()
                        } else {
                            format!("{} of {}", self.modules.iter().filter(|m| m.present).count(), self.modules.len())
                        });
                        ui.end_row();
                    });
                }
                None => {
                    ui.label(RichText::new("The vehicle identification number and model year appear here after connecting.").color(pal().muted));
                }
            }
        });
        ui.add_space(12.0);

        ui.label(RichText::new("What would you like to do?").font(strong(16.0)));
        ui.add_space(4.0);
        let on = self.connected();
        let tw = ((w - 3.0 * 12.0) / 4.0).max(170.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
            let sz = Vec2::new(tw, 136.0);
            if action_tile(ui, sz, "🗄", "Scan modules", "Find every control unit in the car and its part numbers.", pal().accent, on) {
                self.page = Page::Modules;
                let ms = self.settings.ms_can;
                self.send(Cmd::ScanModules { ms_can: ms });
            }
            if action_tile(ui, sz, "⚠", "Read fault codes", "Read stored, pending and module codes from all modules.", pal().warn, on) {
                self.page = Page::Codes;
                let ms = self.settings.ms_can;
                self.send(Cmd::ReadDtcs { ms_can: ms });
            }
            if action_tile(ui, sz, "📈", "Live data", "Watch engine speed, temperatures, trims and more as dials and charts.", pal().good, on) {
                self.page = Page::Live;
                self.start_live();
            }
            if action_tile(ui, sz, "✔", "Readiness", "Check the emission self-tests before an inspection.", pal().purple, on) {
                self.page = Page::Tests;
                self.send(Cmd::ReadReadiness);
            }
        });
    }

    fn page_modules(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| section_title(ui, "Modules", "Control units on the high-speed (HS) and medium-speed (MS) CAN networks."));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let on = self.connected() && self.busy.is_none();
                if primary_button(ui, "Scan modules", on) {
                    let ms = self.settings.ms_can;
                    self.send(Cmd::ScanModules { ms_can: ms });
                }
                ui.checkbox(&mut self.settings.ms_can, "Include MS-CAN");
            });
        });
        let cols = ((ui.available_width() + 12.0) / 300.0).floor().max(1.0) as usize;
        let cw = (ui.available_width() - 12.0 * (cols as f32 - 1.0)) / cols as f32;
        let list: Vec<usize> = (0..obd::MODULES.len()).collect();
        for row in list.chunks(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for &i in row {
                    let m = &obd::MODULES[i];
                    let st = self.modules.iter().find(|s| s.index == i);
                    let codes = self.dtcs.iter().filter(|d| d.module == m.name).count();
                    ui.allocate_ui_with_layout(Vec2::new(cw, 150.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        egui::Frame::none()
                            .fill(pal().card)
                            .rounding(egui::Rounding::same(12.0))
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                if st.map(|s| s.present).unwrap_or(false) { pal().good.gamma_multiply(0.35) } else { pal().border },
                            ))
                            .inner_margin(egui::Margin::same(14.0))
                            .show(ui, |ui| {
                                ui.set_width(cw - 30.0);
                                ui.set_min_height(112.0);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(m.name).font(strong(18.5)));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match st {
                                        Some(s) if s.present => {
                                            chip(ui, "Found", pal().good);
                                        }
                                        Some(_) => {
                                            chip(ui, "No answer", pal().muted);
                                        }
                                        None if !self.settings.ms_can && m.bus == Bus::Ms => {
                                            chip(ui, "MS-CAN off", pal().muted);
                                        }
                                        None => {
                                            chip(ui, "Not scanned", pal().muted);
                                        }
                                    });
                                });
                                ui.label(RichText::new(m.desc).color(pal().muted));
                                ui.horizontal(|ui| {
                                    chip(ui, m.bus.label(), if m.bus == Bus::Hs { pal().accent } else { pal().teal });
                                    chip(ui, &format!("ID {:03X} / {:03X}", m.tx, m.rx()), pal().muted);
                                    if codes > 0 {
                                        chip(ui, &format!("{codes} codes"), pal().warn);
                                    }
                                });
                                if let Some(s) = st.filter(|s| s.present) {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.label(
                                        RichText::new(format!("Part      {}", s.part.clone().unwrap_or("—".into()))).size(11.5).monospace().color(pal().muted),
                                    );
                                    ui.label(
                                        RichText::new(format!("Software  {}", s.software.clone().unwrap_or("—".into())))
                                            .size(11.5)
                                            .monospace()
                                            .color(pal().muted),
                                    );
                                }
                            });
                    });
                }
            });
            ui.add_space(4.0);
        }
    }

    fn page_codes(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Fault codes", "Stored, pending and permanent OBD-II codes plus each module's own codes.");
        let on = self.connected() && self.busy.is_none();
        ui.horizontal(|ui| {
            if primary_button(ui, "Read codes", on) {
                let ms = self.settings.ms_can;
                self.send(Cmd::ReadDtcs { ms_can: ms });
            }
            if danger_button(ui, "Clear codes", on) {
                if self.settings.confirm_clear {
                    self.confirm_clear = true;
                } else {
                    let ms = self.settings.ms_can;
                    self.send(Cmd::ClearDtcs { ms_can: ms });
                }
            }
            ui.add_space(12.0);
            ui.add(egui::TextEdit::singleline(&mut self.dtc_filter).hint_text("🔍 Filter by code, module or text").desired_width(260.0));
        });
        ui.add_space(6.0);
        if self.dtcs_read {
            ui.horizontal_wrapped(|ui| {
                chip(ui, &format!("{} total", self.dtcs.len()), if self.dtcs.is_empty() { pal().good } else { pal().warn });
                let mut mods: Vec<&str> = self.dtcs.iter().map(|d| d.module.as_str()).collect();
                mods.dedup();
                mods.sort();
                mods.dedup();
                for m in mods {
                    let n = self.dtcs.iter().filter(|d| d.module == m).count();
                    chip(ui, &format!("{m}: {n}"), pal().muted);
                }
            });
            ui.add_space(6.0);
        }
        if !self.dtcs_read {
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("No codes read yet").font(strong(16.5)));
                ui.label(
                    RichText::new(if on {
                        "Press “Read codes” to ask every module for its fault codes."
                    } else {
                        "Connect to an adapter first (Connection page)."
                    })
                    .color(pal().muted),
                );
            });
            return;
        }
        if !self.dtcs_failed.is_empty() {
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(format!("Could not read: {}", self.dtcs_failed.join(", "))).font(strong(16.5)).color(pal().warn));
                ui.label(RichText::new("There may be fault codes that are not listed here. Try again; the session log has the details.").color(pal().muted));
            });
            if self.dtcs.is_empty() {
                return;
            }
            ui.add_space(6.0);
        }
        if self.dtcs.is_empty() {
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("✔  No fault codes").font(strong(16.5)).color(pal().good));
                ui.label(RichText::new("None of the modules reported a fault.").color(pal().muted));
            });
            return;
        }
        let f = self.dtc_filter.to_ascii_lowercase();
        for d in &self.dtcs {
            let desc = obd::dtc_description(&d.code);
            if !f.is_empty() && !format!("{} {} {}", d.code, d.module, desc).to_ascii_lowercase().contains(&f) {
                continue;
            }
            let color = match d.code.chars().next() {
                Some('P') => pal().warn,
                Some('C') => pal().purple,
                Some('B') => pal().teal,
                _ => pal().accent,
            };
            egui::Frame::none()
                .fill(pal().card)
                .rounding(egui::Rounding::same(10.0))
                .stroke(egui::Stroke::new(1.0_f32, pal().border))
                .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(4.0, 40.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, egui::Rounding::same(2.0), color);
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&d.code).monospace().size(15.0).color(color));
                                ui.label(RichText::new(desc).size(14.0));
                            });
                            ui.horizontal_wrapped(|ui| {
                                chip(ui, &d.module, pal().accent);
                                let (k, kc) = match d.kind {
                                    DtcKind::Stored => ("Stored", pal().warn),
                                    DtcKind::Pending => ("Pending", pal().muted),
                                    DtcKind::Permanent => ("Permanent", pal().bad),
                                    DtcKind::Module => ("Module", pal().muted),
                                };
                                chip(ui, k, kc);
                                if d.kind == DtcKind::Module {
                                    for flag in obd::status_flags(d.status) {
                                        let c = if flag == "Warning lamp on" || flag == "Failed now" { pal().bad } else { pal().muted };
                                        chip(ui, flag, c);
                                    }
                                    ui.label(RichText::new(format!("status 0x{:02X}", d.status)).size(12.5).color(pal().muted));
                                }
                            });
                        });
                    });
                });
            ui.add_space(2.0);
        }
    }

    fn page_live(&mut self, ui: &mut egui::Ui) {
        let on = self.connected();
        ui.horizontal(|ui| {
            ui.vertical(|ui| section_title(ui, "Live data", "Pick values on the left; the first two show as dials, the first four on the chart."));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.live_on {
                    if danger_button(ui, "■ Stop", true) {
                        self.stop_live();
                    }
                } else if primary_button(ui, "▶ Start", on && !self.live_sel.is_empty()) {
                    self.start_live();
                }
                if !self.rec_rows.is_empty() && !self.recording && ghost_button(ui, &format!("💾 Save CSV ({} rows)", self.rec_rows.len()), true) {
                    self.save_csv();
                }
                let rec_label = if self.recording { "⏺ Recording…" } else { "⏺ Record" };
                let b = egui::Button::new(RichText::new(rec_label).color(if self.recording { pal().bad } else { pal().text }))
                    .rounding(egui::Rounding::same(8.0))
                    .min_size(Vec2::new(0.0, 34.0));
                if ui.add(b).clicked() {
                    if !self.recording {
                        self.rec_rows.clear();
                    }
                    self.recording = !self.recording;
                }
            });
        });
        let supported = self.vehicle.as_ref().map(|v| v.supported_pids.clone()).unwrap_or_default();
        let imperial = self.settings.imperial;
        let mut changed = false;
        egui::SidePanel::left("pidlist")
            .resizable(false)
            .exact_width(270.0)
            .frame(
                egui::Frame::none()
                    .fill(pal().card)
                    .rounding(egui::Rounding::same(12.0))
                    .stroke(egui::Stroke::new(1.0_f32, pal().border))
                    .inner_margin(egui::Margin::same(12.0)),
            )
            .show_inside(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.pid_search).hint_text("🔍 Search values").desired_width(f32::INFINITY));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} selected", self.live_sel.len())).size(13.0).color(pal().muted));
                    if ui.small_button("Clear").clicked() {
                        self.live_sel.clear();
                        changed = true;
                    }
                });
                egui::ScrollArea::vertical().id_source("pidscroll").show(ui, |ui| {
                    let q = self.pid_search.to_ascii_lowercase();
                    for d in obd::PIDS {
                        if !q.is_empty() && !format!("{} {}", d.name, d.short).to_ascii_lowercase().contains(&q) {
                            continue;
                        }
                        let mut sel = self.live_sel.contains(&d.pid);
                        let offered = supported.is_empty() || supported.contains(&d.pid);
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut sel, "").changed() {
                                if sel {
                                    self.live_sel.push(d.pid);
                                } else {
                                    self.live_sel.retain(|p| *p != d.pid);
                                }
                                changed = true;
                            }
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.label(RichText::new(d.name).color(if offered { pal().text } else { pal().muted }));
                                let (_, unit) = obd::display_value(d, 0.0, imperial);
                                ui.label(
                                    RichText::new(format!("{}  ·  {}{}", d.short, unit, if offered { "" } else { "  ·  not offered" }))
                                        .size(12.5)
                                        .color(pal().muted),
                                );
                            });
                        });
                    }
                });
            });
        if changed && self.live_on {
            let p = self.live_sel.clone();
            self.send(Cmd::StartLive(p));
        }
        ui.add_space(0.0);
        egui::ScrollArea::vertical().id_source("livescroll").show(ui, |ui| {
            ui.horizontal(|ui| ui.add_space(12.0));
            let w = ui.available_width() - 12.0;
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    // dials
                    let dial_size = ((w - 12.0) / 2.0).min(230.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        for (i, pid) in self.live_sel.iter().take(2).enumerate() {
                            if let Some(d) = obd::pid_def(*pid) {
                                let v = self.live_vals.get(pid).map(|v| obd::display_value(d, *v, imperial).0);
                                let (_, unit) = obd::display_value(d, 0.0, imperial);
                                let (lo, hi) = obd::display_range(d, imperial);
                                dial(ui, dial_size, d.name, v, unit, lo, hi, pal().series()[i]);
                            }
                        }
                        // value tiles next to the dials
                        ui.vertical(|ui| {
                            let rest: Vec<u8> = self.live_sel.iter().skip(2).copied().collect();
                            let tile_w = 170.0;
                            let per_row = ((ui.available_width() + 8.0) / (tile_w + 8.0)).floor().max(1.0) as usize;
                            for row in rest.chunks(per_row) {
                                ui.horizontal(|ui| {
                                    for pid in row {
                                        if let Some(d) = obd::pid_def(*pid) {
                                            let v = self.live_vals.get(pid).map(|v| obd::display_value(d, *v, imperial).0);
                                            let (_, unit) = obd::display_value(d, 0.0, imperial);
                                            let (lo, hi) = obd::display_range(d, imperial);
                                            value_tile(ui, Vec2::new(tile_w, 66.0), d.name, v, unit, lo, hi);
                                        }
                                    }
                                });
                            }
                        });
                    });
                    ui.add_space(12.0);
                    let now = self.now();
                    let series: Vec<Series> = self
                        .live_sel
                        .iter()
                        .take(4)
                        .enumerate()
                        .filter_map(|(i, pid)| {
                            let d = obd::pid_def(*pid)?;
                            let (lo, hi) = obd::display_range(d, imperial);
                            let pts =
                                self.history.get(pid).map(|h| h.iter().map(|(t, v)| (*t, obd::display_value(d, *v, imperial).0)).collect()).unwrap_or_default();
                            Some((format!("{} ({:.0}–{:.0})", d.short, lo, hi), pal().series()[i], pts, lo, hi))
                        })
                        .collect();
                    line_chart(ui, Vec2::new(w, 260.0), &series, 30.0, now);
                    if !on {
                        ui.add_space(8.0);
                        ui.label(RichText::new("Connect first — the practice car works too.").color(pal().muted));
                    }
                });
            });
        });
    }

    fn page_tests(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                section_title(ui, "Readiness monitors", "The car's emission self-tests. All supported monitors should read “Complete” before an inspection.")
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary_button(ui, "Read monitors", self.connected() && self.busy.is_none()) {
                    self.send(Cmd::ReadReadiness);
                }
            });
        });
        let Some(r) = self.readiness.as_ref().and_then(|b| obd::decode_readiness(b)) else {
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Not read yet").font(strong(16.5)));
                ui.label(RichText::new("Connect and press “Read monitors”.").color(pal().muted));
            });
            return;
        };
        let w = ui.available_width();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let sz = Vec2::new((w - 24.0) / 3.0, 96.0);
            stat_tile(
                ui,
                sz,
                "Check engine lamp",
                if r.mil_on { "ON" } else { "Off" },
                if r.mil_on { "The car is asking for attention" } else { "No request" },
                if r.mil_on { pal().bad } else { pal().good },
            );
            stat_tile(ui, sz, "Emission codes", &r.dtc_count.to_string(), "Confirmed OBD-II codes", if r.dtc_count > 0 { pal().warn } else { pal().good });
            let sup: Vec<_> = r.monitors.iter().filter(|m| m.supported).collect();
            let done = sup.iter().filter(|m| m.complete).count();
            stat_tile(
                ui,
                sz,
                "Monitors complete",
                &format!("{done} / {}", sup.len()),
                if r.compression { "Diesel engine" } else { "Petrol engine" },
                if done == sup.len() { pal().good } else { pal().warn },
            );
        });
        ui.add_space(12.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::Grid::new("mon").num_columns(2).striped(false).spacing([40.0, 10.0]).show(ui, |ui| {
                for m in &r.monitors {
                    ui.label(m.name);
                    if !m.supported {
                        chip(ui, "Not supported", pal().muted);
                    } else if m.complete {
                        chip(ui, "Complete", pal().good);
                    } else {
                        chip(ui, "Incomplete", pal().warn);
                    }
                    ui.end_row();
                }
            });
        });
    }

    fn page_service(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Service & programming", "Procedures that write into the car. Planned for a later version — this version only reads and clears codes, so it cannot change anything else in your car.");
        const ITEMS: &[(&str, &str, &str)] = &[
            ("🔋", "Battery monitor reset", "Tell the body module a new battery was fitted (BCM)."),
            ("♻", "Reset adaptations (KAM)", "Clear the engine's learned values after repairs (PCM)."),
            ("⚙", "Transmission adaptive tables", "Clear learned shift pressures (PCM / TCM)."),
            ("🎯", "Steering angle calibration", "Re-centre the steering angle sensor (ABS / PSCM)."),
            ("🔑", "Key programming", "Add or erase keys and remotes (PATS)."),
            ("🛠", "Module configuration", "Change hidden module settings (As-Built data)."),
            ("💨", "DPF regeneration", "Start a static particulate-filter clean (diesel PCM)."),
            ("🔧", "Injector correction codes", "Enter new injector codes after a swap (diesel PCM)."),
        ];
        let w = ui.available_width();
        let tw = ((w - 3.0 * 12.0) / 4.0).max(170.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
            for (icon, title, desc) in ITEMS {
                action_tile(ui, Vec2::new(tw, 136.0), icon, title, desc, pal().muted, false);
            }
        });
        ui.add_space(12.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                chip(ui, "Planned", pal().warn);
                ui.label(
                    RichText::new(
                        "These need a vehicle-specific database and security access for each module. Until then, use Fault codes, Live data and Readiness.",
                    )
                    .color(pal().muted),
                );
            });
        });
    }

    fn page_terminal(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Terminal", "Send commands straight to the adapter. For advanced users — module commands can change settings in the car.");
        let on = self.connected() && self.busy.is_none();
        ui.horizontal(|ui| {
            for q in ["ATI", "ATRV", "ATDPN", "0100", "0902", "0101"] {
                if ghost_button(ui, q, on) {
                    self.send(Cmd::Raw(q.into()));
                }
            }
        });
        ui.add_space(6.0);
        let h = (ui.available_height() - 84.0).max(160.0);
        egui::Frame::none()
            .fill(pal().well)
            .rounding(egui::Rounding::same(10.0))
            .stroke(egui::Stroke::new(1.0_f32, pal().border))
            .inner_margin(egui::Margin::same(12.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical().id_source("term").max_height(h).stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                    if self.term.is_empty() {
                        ui.label(RichText::new("> waiting for a command").monospace().color(pal().muted));
                    }
                    for (c, r) in &self.term {
                        ui.label(RichText::new(format!("> {c}")).monospace().color(pal().accent));
                        ui.label(RichText::new(r.replace('\r', "\n")).monospace());
                    }
                });
            });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let resp = ui.add_enabled(
                on,
                egui::TextEdit::singleline(&mut self.term_input)
                    .hint_text("e.g. ATRV or 22F190")
                    .font(egui::TextStyle::Monospace)
                    .desired_width(ui.available_width() - 100.0),
            );
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (primary_button(ui, "Send", on && !self.term_input.trim().is_empty()) || enter) && !self.term_input.trim().is_empty() {
                let c = std::mem::take(&mut self.term_input);
                self.send(Cmd::Raw(c));
                resp.request_focus();
            }
        });
    }

    fn page_log(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| section_title(ui, "Session log", "Everything that happened since the app started, including the raw adapter conversation."));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ghost_button(ui, "💾 Save", true) {
                    self.save_log();
                }
                if ghost_button(ui, "Clear", true) {
                    self.log.clear();
                }
                ui.checkbox(&mut self.log_raw, "Show adapter traffic");
            });
        });
        egui::Frame::none()
            .fill(pal().well)
            .rounding(egui::Rounding::same(10.0))
            .stroke(egui::Stroke::new(1.0_f32, pal().border))
            .inner_margin(egui::Margin::same(12.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical().id_source("log").stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                    for l in &self.log {
                        if !self.log_raw && matches!(l.kind, LogKind::Tx | LogKind::Rx) {
                            continue;
                        }
                        let prefix = match l.kind {
                            LogKind::Tx => ">>",
                            LogKind::Rx => "<<",
                            LogKind::Good => "✔",
                            LogKind::Warn => "⚠",
                            LogKind::Error => "✖",
                            LogKind::Info => "•",
                        };
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{:>8.2}s", l.t)).monospace().size(12.0).color(pal().muted));
                            ui.label(RichText::new(format!("{prefix} {}", l.text)).monospace().size(12.5).color(kind_color(l.kind)));
                        });
                    }
                });
            });
    }

    fn page_settings(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Settings", "How the app talks to the adapter and shows values.");
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            card_title(ui, "Units");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.settings.imperial, false, "Metric (°C, km/h, kPa)");
                ui.selectable_value(&mut self.settings.imperial, true, "Imperial (°F, mph, psi)");
            });
        });
        ui.add_space(10.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            card_title(ui, "Connection");
            ui.checkbox(&mut self.settings.ms_can, "Scan MS-CAN modules (climate, doors, audio, parking aid…)");
            ui.label(RichText::new("Needs an adapter that can reach the medium-speed network — for example one with an HS/MS switch set to automatic, or an STN-based adapter. Plain ELM327 clones only see HS-CAN; those modules will show “No answer”.").size(13.0).color(pal().muted));
            ui.add_space(6.0);
            ui.checkbox(&mut self.settings.auto_scan, "Scan modules automatically after connecting");
            ui.horizontal(|ui| {
                ui.label("Default speed to adapter");
                egui::ComboBox::from_id_source("baud2").selected_text(format!("{} baud", self.baud)).show_ui(ui, |ui| {
                    for b in BAUDS {
                        ui.selectable_value(&mut self.baud, *b, format!("{b} baud"));
                    }
                });
            });
        });
        ui.add_space(10.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            card_title(ui, "Safety");
            ui.checkbox(&mut self.settings.confirm_clear, "Ask before clearing fault codes");
            ui.label(
                RichText::new("Clearing codes also resets the readiness monitors; the car needs a drive cycle before an inspection.")
                    .size(13.0)
                    .color(pal().muted),
            );
        });
        ui.add_space(10.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            card_title(ui, "About");
            ui.label(concat!("OpenFord Scan ", env!("CARGO_PKG_VERSION"), " — open-source (MIT / Apache-2.0), written in Rust."));
            ui.label(RichText::new("Reads and clears fault codes and shows live data using the public OBD-II and UDS standards. Recordings and logs are saved to Documents › OpenFord Scan.").size(13.0).color(pal().muted));
        });
    }

    fn clear_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm_clear {
            return;
        }
        let mut open = true;
        egui::Window::new("Clear all fault codes?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).open(&mut open).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label("This erases the stored codes in every found module and the OBD-II memory. The check-engine lamp turns off and the readiness monitors restart.");
            ui.add_space(4.0);
            ui.label(RichText::new("Do it with the ignition on and the engine off.").color(pal().warn));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if danger_button(ui, "Clear codes", true) {
                    let ms = self.settings.ms_can;
                    self.send(Cmd::ClearDtcs { ms_can: ms });
                    self.confirm_clear = false;
                }
                if ghost_button(ui, "Cancel", true) {
                    self.confirm_clear = false;
                }
            });
        });
        if !open {
            self.confirm_clear = false;
        }
    }

    fn draw_toast(&mut self, ctx: &egui::Context) {
        if let Some((t, at, c)) = self.toast.clone() {
            if at.elapsed().as_secs_f32() > 3.5 {
                self.toast = None;
                return;
            }
            egui::Area::new(egui::Id::new("toast")).anchor(egui::Align2::RIGHT_BOTTOM, [-20.0, -44.0]).show(ctx, |ui| {
                egui::Frame::none()
                    .fill(pal().card_hi)
                    .rounding(egui::Rounding::same(10.0))
                    .stroke(egui::Stroke::new(1.0_f32, c.gamma_multiply(0.6)))
                    .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                    .show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(t).color(c)).wrap(false));
                    });
            });
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }

    fn screenshot_step(&mut self, ctx: &egui::Context) {
        let Some((path, frames)) = self.shot.as_mut() else { return };
        *frames += 1;
        ctx.request_repaint();
        let ready = std::env::var_os("OPENFORD_SHOT_DELAY").is_none() || self.start.elapsed().as_secs_f32() > 8.0;
        if *frames >= 120 && ready && *frames < 100_000 {
            *frames = 100_000;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }
        let path = path.clone();
        let shot = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = shot {
            let [w, h] = img.size;
            let raw: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            match image::save_buffer(&path, &raw, w as u32, h as u32, image::ColorType::Rgba8) {
                Ok(_) => eprintln!("screenshot saved to {}", path.display()),
                Err(e) => eprintln!("screenshot failed: {e}"),
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if *frames > 100_400 {
            eprintln!("screenshot never arrived");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

fn status_dot(ui: &mut egui::Ui, c: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 5.0, c);
    ui.painter().circle_stroke(r.center(), 6.0, egui::Stroke::new(2.0_f32, c.gamma_multiply(0.3)));
}

fn kind_color(k: LogKind) -> Color32 {
    match k {
        LogKind::Tx => pal().accent,
        LogKind::Rx => pal().muted,
        LogKind::Info => pal().text,
        LogKind::Good => pal().good,
        LogKind::Warn => pal().warn,
        LogKind::Error => pal().bad,
    }
}

fn rating_color(r: &str) -> Color32 {
    match r {
        "Excellent" | "Good" => pal().good,
        "Average" => pal().warn,
        _ => pal().bad,
    }
}

fn value_tile(ui: &mut egui::Ui, size: Vec2, name: &str, v: Option<f64>, unit: &str, lo: f64, hi: f64) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, egui::Rounding::same(10.0), pal().card);
    p.rect_stroke(rect, egui::Rounding::same(10.0), egui::Stroke::new(1.0_f32, pal().border));
    p.text(rect.min + Vec2::new(12.0, 10.0), egui::Align2::LEFT_TOP, name, egui::FontId::proportional(13.0), pal().muted);
    let txt = v.map(fmt_value).unwrap_or_else(|| "—".into());
    let r = p.text(rect.min + Vec2::new(12.0, 28.0), egui::Align2::LEFT_TOP, txt, display(22.0), pal().text);
    p.text(egui::pos2(r.max.x + 5.0, r.max.y - 3.0), egui::Align2::LEFT_BOTTOM, unit, egui::FontId::proportional(13.0), pal().muted);
    let bar = egui::Rect::from_min_size(egui::pos2(rect.min.x + 12.0, rect.max.y - 9.0), Vec2::new(size.x - 24.0, 3.0));
    p.rect_filled(bar, egui::Rounding::same(2.0), pal().border);
    if let Some(v) = v {
        let f = ((v - lo) / (hi - lo).max(1e-9)).clamp(0.0, 1.0) as f32;
        p.rect_filled(egui::Rect::from_min_size(bar.min, Vec2::new(bar.width() * f, 3.0)), egui::Rounding::same(2.0), pal().accent);
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_events();
        if self.live_on || self.busy.is_some() || self.connecting {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }

        egui::TopBottomPanel::top("header")
            .exact_height(58.0)
            .frame(egui::Frame::none().fill(pal().bg).inner_margin(egui::Margin::symmetric(14.0, 8.0)).stroke(egui::Stroke::new(1.0_f32, pal().border)))
            .show(ctx, |ui| self.header(ui));
        egui::TopBottomPanel::bottom("status")
            .exact_height(30.0)
            .frame(egui::Frame::none().fill(pal().bg).inner_margin(egui::Margin::symmetric(14.0, 4.0)).stroke(egui::Stroke::new(1.0_f32, pal().border)))
            .show(ctx, |ui| self.status_bar(ui));
        egui::SidePanel::left("nav")
            .exact_width(214.0)
            .resizable(false)
            .frame(egui::Frame::none().fill(pal().bg).inner_margin(egui::Margin::symmetric(12.0, 6.0)).stroke(egui::Stroke::new(1.0_f32, pal().border)))
            .show(ctx, |ui| self.sidebar(ui));
        egui::CentralPanel::default().frame(egui::Frame::none().fill(pal().panel).inner_margin(egui::Margin::same(24.0))).show(ctx, |ui| match self.page {
            Page::Live => self.page_live(ui),
            Page::Terminal => self.page_terminal(ui),
            Page::Log => self.page_log(ui),
            _ => {
                egui::ScrollArea::vertical().id_source("page").auto_shrink([false, false]).show(ui, |ui| match self.page {
                    Page::Home => self.page_home(ui),
                    Page::Modules => self.page_modules(ui),
                    Page::Codes => self.page_codes(ui),
                    Page::Tests => self.page_tests(ui),
                    Page::Service => self.page_service(ui),
                    Page::Settings => self.page_settings(ui),
                    _ => {}
                });
            }
        });
        self.clear_dialog(ctx);
        self.draw_toast(ctx);
        self.screenshot_step(ctx);
    }
}
