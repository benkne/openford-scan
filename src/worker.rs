//! Background worker: owns the adapter link, runs one job at a time and
//! reports back to the window through events. Keeps the window responsive
//! while slow vehicle requests are in flight.

use crate::elm::{self, Link};
use crate::obd::{self, Bus};
use crate::sim::SimLink;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub enum PortChoice {
    Practice,
    Serial(String),
}

pub enum Cmd {
    Connect { port: PortChoice, baud: u32 },
    Disconnect,
    ScanModules { ms_can: bool },
    ReadDtcs { ms_can: bool },
    ClearDtcs { ms_can: bool },
    ReadReadiness,
    StartLive(Vec<u8>),
    StopLive,
    Raw(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LogKind {
    Tx,
    Rx,
    Info,
    Good,
    Warn,
    Error,
}

#[derive(Clone, Debug, Default)]
pub struct AdapterInfo {
    pub port: String,
    pub version: String,
    pub chip: String,
    #[allow(dead_code)]
    pub description: String,
    pub voltage: String,
    pub protocol: String,
    pub ping_ms: f64,
    pub rating: String,
    pub baud: u32,
}

#[derive(Clone, Debug, Default)]
pub struct VehicleInfo {
    pub vin: String,
    pub maker: String,
    pub model_year: Option<u32>,
    pub supported_pids: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct ModuleState {
    pub index: usize,
    pub present: bool,
    pub part: Option<String>,
    pub software: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DtcKind {
    Stored,
    Pending,
    Permanent,
    Module,
}

#[derive(Clone, Debug)]
pub struct DtcEntry {
    pub module: String,
    pub code: String,
    pub status: u8,
    pub kind: DtcKind,
}

pub enum Event {
    Log(LogKind, String),
    Busy(Option<String>),
    Progress(f32),
    Connected(AdapterInfo),
    Disconnected(Option<String>),
    Vehicle(VehicleInfo),
    Modules(Vec<ModuleState>),
    /// The codes, and the names of modules whose codes could not be read.
    Dtcs(Vec<DtcEntry>, Vec<String>),
    Cleared(usize),
    Readiness(Vec<u8>),
    Live(Vec<(u8, f64)>, f64),
    Raw(String, String),
}

pub fn spawn(rx: Receiver<Cmd>, tx: Sender<Event>, wake: Box<dyn Fn() + Send>) {
    std::thread::spawn(move || {
        let mut w = Worker { link: None, tx, wake, bus: Bus::Hs, header: 0, quiet: false, multi_pid: true, present: Vec::new() };
        w.run(rx);
    });
}

struct Worker {
    link: Option<Box<dyn Link>>,
    tx: Sender<Event>,
    wake: Box<dyn Fn() + Send>,
    bus: Bus,
    header: u16,
    quiet: bool,
    multi_pid: bool,
    /// Modules that answered, and the network each was found on.
    present: Vec<(usize, Bus)>,
}

const T_AT: Duration = Duration::from_millis(1500);
const T_REQ: Duration = Duration::from_millis(3000);
/// The adapter's own protocol search; a command sent too early would abort it.
const T_SEARCH: Duration = Duration::from_millis(15000);

impl Worker {
    fn emit(&self, e: Event) {
        let _ = self.tx.send(e);
        (self.wake)();
    }
    fn log(&self, k: LogKind, s: impl Into<String>) {
        self.emit(Event::Log(k, s.into()));
    }

    fn run(&mut self, rx: Receiver<Cmd>) {
        let mut live: Option<Vec<u8>> = None;
        let mut samples = 0u32;
        let mut window = Instant::now();
        let mut rate = 0.0;
        loop {
            let cmd = if live.is_some() {
                match rx.try_recv() {
                    Ok(c) => Some(c),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => return,
                }
            } else {
                match rx.recv() {
                    Ok(c) => Some(c),
                    Err(_) => return,
                }
            };
            match cmd {
                Some(Cmd::StartLive(pids)) => {
                    if self.link.is_some() {
                        self.log(LogKind::Info, format!("Live data started ({} values)", pids.len()));
                        let _ = self.set_obd();
                        live = Some(pids);
                        samples = 0;
                        window = Instant::now();
                    }
                }
                Some(Cmd::StopLive) => {
                    if live.take().is_some() {
                        self.log(LogKind::Info, "Live data stopped");
                    }
                    self.quiet = false;
                }
                Some(Cmd::Disconnect) => {
                    live = None;
                    self.disconnect(None);
                }
                Some(other) => {
                    let was_live = live.take();
                    self.quiet = false;
                    self.handle(other);
                    self.emit(Event::Busy(None));
                    if let Some(p) = was_live {
                        if self.link.is_some() {
                            let _ = self.set_obd();
                            live = Some(p);
                        }
                    }
                }
                None => {
                    if let Some(pids) = live.clone() {
                        self.quiet = true;
                        match self.poll(&pids) {
                            Ok(vals) => {
                                samples += 1;
                                let el = window.elapsed().as_secs_f64();
                                if el >= 1.0 {
                                    rate = samples as f64 / el;
                                    samples = 0;
                                    window = Instant::now();
                                }
                                self.emit(Event::Live(vals, rate));
                            }
                            Err(e) => {
                                self.log(LogKind::Warn, format!("Live data read failed: {e}"));
                                if self.link.is_none() {
                                    live = None;
                                }
                                std::thread::sleep(Duration::from_millis(250));
                            }
                        }
                    }
                }
            }
        }
    }

    fn handle(&mut self, c: Cmd) {
        match c {
            Cmd::Connect { port, baud } => {
                if let Err(e) = self.connect(port, baud) {
                    self.log(LogKind::Error, e.clone());
                    self.disconnect(Some(e));
                }
            }
            Cmd::ScanModules { ms_can } => {
                if self.need_link() {
                    self.scan(ms_can);
                    let _ = self.set_obd();
                }
            }
            Cmd::ReadDtcs { ms_can } => {
                if self.need_link() {
                    self.read_dtcs(ms_can);
                    let _ = self.set_obd();
                }
            }
            Cmd::ClearDtcs { ms_can } => {
                if self.need_link() {
                    self.clear_dtcs(ms_can);
                    let _ = self.set_obd();
                }
            }
            Cmd::ReadReadiness => {
                if self.need_link() {
                    self.emit(Event::Busy(Some("Reading readiness monitors…".into())));
                    let _ = self.set_obd();
                    match self.request("0101") {
                        Ok(msgs) => {
                            if let Some(m) = msgs.iter().find(|m| m.len() >= 6 && m[0] == 0x41 && m[1] == 0x01) {
                                self.emit(Event::Readiness(m[2..6].to_vec()));
                                self.log(LogKind::Good, "Readiness monitors read");
                            }
                        }
                        Err(e) => self.log(LogKind::Error, format!("Readiness read failed: {e}")),
                    }
                }
            }
            Cmd::Raw(s) => {
                if self.need_link() {
                    let s = s.trim().to_string();
                    let res = self.cmd(&s, T_REQ).unwrap_or_else(|e| e);
                    // A raw command may change the adapter state behind our back.
                    self.header = 0;
                    self.emit(Event::Raw(s, res));
                }
            }
            _ => {}
        }
    }

    fn need_link(&self) -> bool {
        if self.link.is_none() {
            self.log(LogKind::Warn, "Not connected — connect to an adapter first");
            false
        } else {
            true
        }
    }

    fn disconnect(&mut self, why: Option<String>) {
        if self.link.take().is_some() {
            self.log(LogKind::Info, "Disconnected");
        }
        self.present.clear();
        self.header = 0;
        self.emit(Event::Disconnected(why));
    }

    fn cmd(&mut self, c: &str, timeout: Duration) -> Result<String, String> {
        let link = self.link.as_mut().ok_or("Not connected")?;
        if !self.quiet {
            let _ = self.tx.send(Event::Log(LogKind::Tx, c.to_string()));
        }
        let r = link.send(c, timeout);
        match &r {
            Ok(t) if !self.quiet => {
                let one = t.replace(['\r', '\n'], " | ");
                let _ = self.tx.send(Event::Log(LogKind::Rx, one));
            }
            Err(e) => {
                let _ = self.tx.send(Event::Log(LogKind::Error, e.clone()));
            }
            _ => {}
        }
        (self.wake)();
        r
    }

    fn request(&mut self, hex: &str) -> Result<Vec<Vec<u8>>, String> {
        let t = self.cmd(hex, T_REQ)?;
        elm::parse_messages(&t)
    }

    fn switch_bus(&mut self, bus: Bus) -> Result<(), String> {
        if self.bus == bus {
            return Ok(());
        }
        match bus {
            Bus::Hs => {
                self.cmd("ATSP6", T_AT)?;
            }
            Bus::Ms => {
                // User CAN protocol B: 11-bit ids, ISO 15765 framing, 500/4 = 125 kbaud.
                self.cmd("ATPB8104", T_AT)?;
                self.cmd("ATSPB", T_AT)?;
            }
        }
        self.bus = bus;
        self.header = 0;
        Ok(())
    }

    fn set_obd(&mut self) -> Result<(), String> {
        self.switch_bus(Bus::Hs)?;
        if self.header != 0x7DF {
            self.cmd("ATSH7DF", T_AT)?;
            let r = self.cmd("ATCRA", T_AT)?;
            if elm::error_word(&r).is_some() {
                // Many clones reject a bare ATCRA and would keep listening only to the
                // last module. Set the filter to the OBD-II reply ids 7E8-7EF instead.
                self.cmd("ATCM7F8", T_AT)?;
                self.cmd("ATCF7E8", T_AT)?;
            }
            self.header = 0x7DF;
        }
        Ok(())
    }

    fn set_module(&mut self, m: &obd::ModuleDef, bus: Bus) -> Result<(), String> {
        self.switch_bus(bus)?;
        if self.header != m.tx {
            self.cmd(&format!("ATSH{:03X}", m.tx), T_AT)?;
            self.cmd(&format!("ATCRA{:03X}", m.rx()), T_AT)?;
            self.header = m.tx;
        }
        Ok(())
    }

    fn connect(&mut self, port: PortChoice, baud: u32) -> Result<(), String> {
        self.link = None;
        let port_name = match &port {
            PortChoice::Practice => "Practice car".to_string(),
            PortChoice::Serial(p) => p.clone(),
        };
        self.emit(Event::Busy(Some(format!("Connecting to {port_name}…"))));
        self.log(LogKind::Info, format!("Opening {port_name} at {baud} baud"));
        let link: Box<dyn Link> = match port {
            PortChoice::Practice => Box::new(SimLink::new()),
            PortChoice::Serial(p) => Box::new(elm::SerialLink::open(&p, baud)?),
        };
        self.link = Some(link);
        self.bus = Bus::Hs;
        self.header = 0;
        self.present.clear();

        let reset = self.cmd("ATZ", Duration::from_millis(3000))?;
        if !reset.to_ascii_uppercase().contains("ELM") && !reset.to_ascii_uppercase().contains("STN") {
            // Some clones answer ATZ slowly; give it one more try.
            std::thread::sleep(Duration::from_millis(500));
            self.cmd("ATZ", Duration::from_millis(3000))?;
        }
        for c in ["ATE0", "ATL0", "ATS1", "ATH0", "ATAT1"] {
            self.cmd(c, T_AT)?;
        }
        let version = self.cmd("ATI", T_AT)?.trim().to_string();
        let chip = match self.cmd("STI", T_AT) {
            Ok(s) if elm::error_word(&s).is_none() && !s.trim().is_empty() => s.trim().to_string(),
            _ => "ELM327-compatible".to_string(),
        };
        let description = self.cmd("AT@1", T_AT).map(|s| s.trim().to_string()).unwrap_or_default();
        let voltage = self.cmd("ATRV", T_AT).map(|s| s.trim().to_string()).unwrap_or_default();

        // Minimal response time ("ping") over five plain commands.
        let mut best = f64::MAX;
        for _ in 0..5 {
            let t0 = Instant::now();
            self.cmd("ATRV", T_AT)?;
            best = best.min(t0.elapsed().as_secs_f64() * 1000.0);
        }

        self.emit(Event::Busy(Some("Talking to the vehicle…".into())));
        self.cmd("ATSP6", T_AT)?;
        self.header = 0;
        self.set_obd()?;
        let mut supported = Vec::new();
        let mut first = self.request("0100");
        if matches!(&first, Err(e) if e == "CAN ERROR") {
            // Some clones fail the first request after a pause.
            first = self.request("0100");
        }
        let ok = match first {
            Ok(m) => {
                supported.extend(Self::bitmap(&m, 0x00));
                true
            }
            Err(e) => {
                self.log(LogKind::Warn, format!("No answer on HS-CAN 500k ({e}); trying automatic protocol search"));
                self.cmd("ATSP0", T_AT)?;
                self.header = 0;
                match self.cmd("0100", T_SEARCH).and_then(|t| elm::parse_messages(&t)) {
                    Ok(m) => {
                        supported.extend(Self::bitmap(&m, 0x00));
                        true
                    }
                    Err(e) => {
                        self.log(
                            LogKind::Warn,
                            format!("The engine module did not answer ({e}). Is the ignition on, and the adapter's HS/MS switch (if it has one) on HS?"),
                        );
                        // Leave search mode, or every later request would start a new search.
                        self.cmd("ATSP6", T_AT)?;
                        self.header = 0;
                        false
                    }
                }
            }
        };
        let protocol = self.cmd("ATDPN", T_AT).map(|s| elm::protocol_name(&s).to_string()).unwrap_or_default();
        let info = AdapterInfo {
            port: port_name,
            version,
            chip,
            description,
            voltage,
            protocol: if ok { protocol } else { "No vehicle answer".into() },
            ping_ms: best,
            rating: elm::ping_rating(best).to_string(),
            baud,
        };
        self.log(LogKind::Good, format!("Adapter ready: {} — ping {:.0} ms ({})", info.version, info.ping_ms, info.rating));
        self.emit(Event::Connected(info));

        if ok {
            for base in [0x20u8, 0x40] {
                if supported.contains(&base) {
                    if let Ok(m) = self.request(&format!("01{base:02X}")) {
                        supported.extend(Self::bitmap(&m, base));
                    }
                }
            }
            let mut vin = String::new();
            if let Ok(m) = self.request("0902") {
                if let Some(msg) = m.iter().find(|m| m.len() > 3 && m[0] == 0x49) {
                    vin = msg[3..].iter().filter(|b| b.is_ascii_alphanumeric()).map(|b| *b as char).collect();
                }
            }
            if vin.len() != 17 {
                if let Some(pcm) = obd::MODULES.iter().find(|m| m.name == "PCM") {
                    if self.set_module(pcm, Bus::Hs).is_ok() {
                        if let Ok(m) = self.request("22F190") {
                            if let Some(msg) = m.iter().find(|m| m.len() > 3 && m[0] == 0x62) {
                                vin = msg[3..].iter().filter(|b| b.is_ascii_alphanumeric()).map(|b| *b as char).collect();
                            }
                        }
                    }
                }
                let _ = self.set_obd();
            }
            let v = VehicleInfo { maker: obd::vin_maker(&vin).to_string(), model_year: obd::vin_model_year(&vin), vin, supported_pids: supported };
            self.log(LogKind::Good, format!("Vehicle: {} {} VIN {}", v.model_year.map(|y| y.to_string()).unwrap_or_default(), v.maker, v.vin));
            self.emit(Event::Vehicle(v));
        }
        Ok(())
    }

    /// Supported-PID bitmap: bit 7 of the first byte is PID base+1.
    fn bitmap(msgs: &[Vec<u8>], base: u8) -> Vec<u8> {
        let mut out = Vec::new();
        for m in msgs {
            if m.len() >= 6 && m[0] == 0x41 && m[1] == base {
                for (i, byte) in m[2..6].iter().enumerate() {
                    for bit in 0..8 {
                        if byte & (0x80 >> bit) != 0 {
                            out.push(base + (i * 8 + bit) as u8 + 1);
                        }
                    }
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    fn read_text(msgs: &[Vec<u8>], sid: u8) -> Option<String> {
        let m = msgs.iter().find(|m| m.len() > 3 && m[0] == sid)?;
        let s: String = m[3..].iter().filter(|b| b.is_ascii_graphic()).map(|b| *b as char).collect();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }

    fn scan(&mut self, ms_can: bool) {
        self.emit(Event::Busy(Some("Scanning modules…".into())));
        self.log(LogKind::Info, if ms_can { "Module scan on HS-CAN and MS-CAN" } else { "Module scan on HS-CAN (MS-CAN off in settings)" });
        let list: Vec<usize> = (0..obd::MODULES.len()).filter(|i| ms_can || obd::MODULES[*i].bus == Bus::Hs).collect();
        let mut states = Vec::new();
        self.present.clear();
        // Answer timeout 50 × 4 ms = 200 ms. Real modules were seen answering after 117 ms
        // through a clone adapter, so a shorter one can miss modules that are there.
        let _ = self.cmd("ATST32", T_AT);
        for (n, &i) in list.iter().enumerate() {
            let m = &obd::MODULES[i];
            self.emit(Event::Progress(n as f32 / list.len() as f32));
            self.emit(Event::Busy(Some(format!("Scanning modules… {} ({}/{})", m.name, n + 1, list.len()))));
            // Newer cars (seen on a 2022 Focus) run the second network at 500k too, so
            // every module is tried at that speed first.
            states.push(self.probe(i, Bus::Hs).0);
        }
        // Older cars: the second network at 125k, if the adapter can reach it.
        let mut answered = false;
        for (n, &i) in list.iter().enumerate() {
            if obd::MODULES[i].bus != Bus::Ms || states[n].present {
                continue;
            }
            let (st, can_error) = self.probe(i, Bus::Ms);
            answered |= st.present;
            if st.present {
                states[n] = st;
            } else if can_error && !answered {
                self.log(LogKind::Info, "No network at 125k (CAN ERROR), skipping the older MS-CAN speed");
                break;
            }
        }
        let has = |w: &Self, name: &str| w.present.iter().any(|p| obd::MODULES[p.0].name == name);
        if !self.present.is_empty() && !has(self, "PCM") {
            self.log(
                LogKind::Warn,
                "Engine module not found. If the adapter has an HS/MS switch it is probably on MS: set it to HS for engine codes and live data",
            );
        } else if ms_can && has(self, "PCM") && !has(self, "ABS") {
            self.log(LogKind::Info, "ABS not found. If the adapter has an HS/MS switch, set it to MS and scan again to see the other modules");
        }
        self.emit(Event::Progress(1.0));
        self.log(LogKind::Good, format!("Found {} of {} modules", self.present.len(), list.len()));
        self.emit(Event::Modules(states));
    }

    /// Asks one module on one network whether it is there, and for its part numbers.
    /// Also returns whether the adapter reported a CAN error (no such network).
    fn probe(&mut self, i: usize, bus: Bus) -> (ModuleState, bool) {
        let mut st = ModuleState { index: i, present: false, part: None, software: None };
        if self.set_module(&obd::MODULES[i], bus).is_err() {
            return (st, false);
        }
        let mut res = self.request("3E00");
        if matches!(&res, Err(e) if e == "CAN ERROR") {
            // Some clones fail the first request after a pause.
            res = self.request("3E00");
        }
        let can_error = matches!(&res, Err(e) if e == "CAN ERROR");
        if matches!(&res, Ok(r) if r.iter().any(|x| x.first() == Some(&0x7E))) {
            st.present = true;
            st.part = self.request("22F113").ok().and_then(|r| Self::read_text(&r, 0x62));
            st.software = self.request("22F188").ok().and_then(|r| Self::read_text(&r, 0x62));
            self.present.push((i, bus));
        }
        (st, can_error)
    }

    /// A request that waits longer if the module only answers "response pending".
    fn request_patient(&mut self, hex: &str) -> Result<Vec<Vec<u8>>, String> {
        let res = self.request(hex);
        if !matches!(&res, Err(e) if e == "RESPONSE PENDING") {
            return res;
        }
        // Fixed timeout of 255 × 4 ms = 1 s instead of the adaptive 200 ms.
        self.cmd("ATAT0", T_AT)?;
        self.cmd("ATSTFF", T_AT)?;
        let res = self.request(hex);
        self.cmd("ATAT1", T_AT)?;
        self.cmd("ATST32", T_AT)?;
        res
    }

    fn read_dtcs(&mut self, ms_can: bool) {
        if self.present.is_empty() {
            self.scan(ms_can);
        }
        self.emit(Event::Busy(Some("Reading fault codes…".into())));
        let mut all = Vec::new();
        let mut failed: Vec<String> = Vec::new();
        let _ = self.set_obd();
        for (mode, kind) in [(0x03u8, DtcKind::Stored), (0x07, DtcKind::Pending), (0x0A, DtcKind::Permanent)] {
            let req = format!("{mode:02X}");
            let mut res = self.request(&req);
            if matches!(&res, Err(e) if e == "CAN ERROR") {
                // Some clones fail the first request after a pause.
                res = self.request(&req);
            }
            // Every car must answer mode 03, even without codes; 07 and 0A are optional.
            if kind == DtcKind::Stored && !matches!(&res, Ok(r) if r.iter().any(|m| m.first() == Some(&0x43))) {
                failed.push("OBD-II".into());
            }
            match res {
                Ok(msgs) => {
                    for m in msgs.iter().filter(|m| m.first() == Some(&(mode + 0x40))) {
                        // CAN answers carry a count byte after the service id.
                        let data = if m.len() % 2 == 0 { &m[2..] } else { &m[1..] };
                        for pair in data.chunks(2) {
                            if pair.len() == 2 && (pair[0] != 0 || pair[1] != 0) {
                                let status = match kind {
                                    DtcKind::Stored => 0x08,
                                    DtcKind::Pending => 0x04,
                                    _ => 0x88,
                                };
                                all.push(DtcEntry { module: "OBD-II".into(), code: obd::decode_dtc(pair[0], pair[1]), status, kind });
                            }
                        }
                    }
                }
                Err(e) if e == "NO DATA" => {}
                Err(e) => self.log(LogKind::Warn, format!("Mode {mode:02X} failed: {e}")),
            }
        }
        let present = self.present.clone();
        for (n, (i, bus)) in present.iter().enumerate() {
            let m = &obd::MODULES[*i];
            self.emit(Event::Progress(n as f32 / present.len().max(1) as f32));
            self.emit(Event::Busy(Some(format!("Reading fault codes… {}", m.name))));
            if self.set_module(m, *bus).is_err() {
                failed.push(m.name.to_string());
                continue;
            }
            // Ask only for codes whose test has failed. Asking for all (FF) also returns
            // every test that has not run yet, often more than the adapter can buffer.
            match self.request_patient(&format!("1902{:02X}", obd::STATUS_FAULT_MASK)) {
                Ok(msgs) if !msgs.iter().any(|x| x.len() >= 3 && x[0] == 0x59 && x[1] == 0x02) => {
                    failed.push(m.name.to_string());
                    self.log(LogKind::Warn, format!("{}: fault code read refused {:02X?}", m.name, msgs.first()));
                }
                Ok(msgs) => {
                    for msg in msgs.iter().filter(|x| x.len() >= 3 && x[0] == 0x59 && x[1] == 0x02) {
                        for rec in msg[3..].chunks(4) {
                            if rec.len() == 4 && (rec[0] | rec[1] | rec[2]) != 0 && obd::is_fault(rec[3]) {
                                let code = format!("{}-{:02X}", obd::decode_dtc(rec[0], rec[1]), rec[2]);
                                all.push(DtcEntry { module: m.name.to_string(), code, status: rec[3], kind: DtcKind::Module });
                            }
                        }
                    }
                }
                Err(e) => {
                    failed.push(m.name.to_string());
                    self.log(LogKind::Warn, format!("{}: fault code read failed ({e})", m.name));
                }
            }
        }
        self.emit(Event::Progress(1.0));
        self.log(LogKind::Good, format!("{} fault codes read", all.len()));
        self.emit(Event::Dtcs(all, failed));
    }

    fn clear_dtcs(&mut self, ms_can: bool) {
        if self.present.is_empty() {
            self.scan(ms_can);
        }
        self.emit(Event::Busy(Some("Clearing fault codes…".into())));
        let mut ok = 0;
        let _ = self.set_obd();
        match self.request("04") {
            Ok(m) if m.iter().any(|x| x.first() == Some(&0x44)) => {
                ok += 1;
                self.log(LogKind::Good, "OBD-II codes cleared");
            }
            Ok(_) | Err(_) => self.log(LogKind::Warn, "OBD-II clear was not confirmed"),
        }
        let present = self.present.clone();
        for (i, bus) in present {
            let m = &obd::MODULES[i];
            self.emit(Event::Busy(Some(format!("Clearing fault codes… {}", m.name))));
            if self.set_module(m, bus).is_err() {
                continue;
            }
            match self.request_patient("14FFFFFF") {
                Ok(r) if r.iter().any(|x| x.first() == Some(&0x54)) => ok += 1,
                Ok(r) => self.log(LogKind::Warn, format!("{}: clear refused {:02X?}", m.name, r.first())),
                Err(e) => self.log(LogKind::Warn, format!("{}: clear failed ({e})", m.name)),
            }
        }
        self.emit(Event::Cleared(ok));
        // Read back so the list shows what is left.
        self.read_dtcs(ms_can);
    }

    fn poll(&mut self, pids: &[u8]) -> Result<Vec<(u8, f64)>, String> {
        let mut out = Vec::new();
        let chunk = if self.multi_pid { 6 } else { 1 };
        for group in pids.chunks(chunk) {
            let req: String = std::iter::once("01".to_string()).chain(group.iter().map(|p| format!("{p:02X}"))).collect();
            let msgs = match self.request(&req) {
                Ok(m) => m,
                Err(e) if group.len() > 1 && e == "NO DATA" => {
                    self.multi_pid = false;
                    self.log(LogKind::Warn, "Adapter or car does not accept several values per request — reading one at a time");
                    return Ok(out);
                }
                Err(e) => return Err(e),
            };
            for m in msgs.iter().filter(|m| m.first() == Some(&0x41)) {
                let mut i = 1;
                while i < m.len() {
                    let pid = m[i];
                    let Some(def) = obd::pid_def(pid) else { break };
                    if i + 1 + def.bytes > m.len() {
                        break;
                    }
                    out.push((pid, (def.formula)(&m[i + 1..i + 1 + def.bytes])));
                    i += 1 + def.bytes;
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn wait<F: Fn(&Event) -> bool>(rx: &Receiver<Event>, f: F) -> Event {
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end {
            if let Ok(e) = rx.recv_timeout(Duration::from_millis(200)) {
                if let Event::Log(LogKind::Error, s) = &e {
                    panic!("error: {s}");
                }
                if f(&e) {
                    return e;
                }
            }
        }
        panic!("timed out");
    }

    /// A 2022 Focus as logged, with the adapter's switch on MS: the second network runs
    /// at 500k, the engine module is not on it, and ABS needs a long timeout.
    #[derive(Default)]
    struct FocusMs {
        proto: String,
        header: String,
        slow: bool,
    }

    impl Link for FocusMs {
        fn send(&mut self, cmd: &str, _t: Duration) -> Result<String, String> {
            if let Some(p) = cmd.strip_prefix("ATSP") {
                self.proto = p.into();
            } else if let Some(h) = cmd.strip_prefix("ATSH") {
                self.header = h.into();
            } else if let Some(t) = cmd.strip_prefix("ATST") {
                self.slow = t == "FF";
            }
            Ok(match cmd {
                "ATCRA" => "?",
                c if c.starts_with("AT") => "OK",
                _ if self.proto == "B" => "CAN ERROR",
                _ if self.proto == "0" => "UNABLE TO CONNECT",
                "3E00" if ["760", "740"].contains(&self.header.as_str()) => "7E 00",
                "1902AF" if self.header == "760" && !self.slow => "7F 19 78",
                "1902AF" if self.header == "760" => "7F 19 78\r59 02 FF C1 00 87 08",
                "1902AF" if self.header == "740" => "59 02 FF",
                _ => "NO DATA",
            }
            .into())
        }
    }

    #[test]
    fn second_network_at_500k() {
        let (tx, rx) = channel();
        let link: Box<dyn Link> = Box::<FocusMs>::default();
        let mut w = Worker { link: Some(link), tx, wake: Box::new(|| {}), bus: Bus::Hs, header: 0, quiet: false, multi_pid: true, present: Vec::new() };
        w.read_dtcs(true);
        let names: Vec<&str> = w.present.iter().map(|p| obd::MODULES[p.0].name).collect();
        assert_eq!(names, ["ABS", "DDM"]);
        let Event::Dtcs(d, failed) = wait(&rx, |e| matches!(e, Event::Dtcs(..))) else { unreachable!() };
        assert_eq!(d.iter().map(|x| x.code.as_str()).collect::<Vec<_>>(), ["U0100-87"]);
        assert_eq!(failed, ["OBD-II"]);
    }

    #[test]
    fn practice_car_end_to_end() {
        let (ctx, wrx) = channel();
        let (wtx, rx) = channel();
        spawn(wrx, wtx, Box::new(|| {}));
        ctx.send(Cmd::Connect { port: PortChoice::Practice, baud: 38400 }).unwrap();
        let Event::Connected(a) = wait(&rx, |e| matches!(e, Event::Connected(_))) else { unreachable!() };
        assert_eq!(a.version, "ELM327 v1.5");
        let Event::Vehicle(v) = wait(&rx, |e| matches!(e, Event::Vehicle(_))) else { unreachable!() };
        assert_eq!(v.vin, "1FADP3K20GL000001");
        assert_eq!(v.model_year, Some(2016));
        assert!(v.supported_pids.contains(&0x0C));

        ctx.send(Cmd::ReadDtcs { ms_can: true }).unwrap();
        let Event::Modules(m) = wait(&rx, |e| matches!(e, Event::Modules(_))) else { unreachable!() };
        assert_eq!(m.iter().filter(|s| s.present).count(), 15);
        let Event::Dtcs(d, failed) = wait(&rx, |e| matches!(e, Event::Dtcs(..))) else { unreachable!() };
        assert!(failed.is_empty(), "{failed:?}");
        let codes: Vec<&str> = d.iter().map(|x| x.code.as_str()).collect();
        for want in ["P0420", "P0300", "P0420-00", "C0040-64", "U0140-00", "B10C9-23"] {
            assert!(codes.contains(&want), "{want} missing in {codes:?}");
        }
        assert!(!codes.contains(&"B1254-51"), "untested code listed as a fault");

        ctx.send(Cmd::ClearDtcs { ms_can: true }).unwrap();
        wait(&rx, |e| matches!(e, Event::Cleared(_)));
        let Event::Dtcs(d, failed) = wait(&rx, |e| matches!(e, Event::Dtcs(..))) else { unreachable!() };
        assert!(failed.is_empty(), "{failed:?}");
        assert!(d.is_empty(), "{:?}", d.iter().map(|x| &x.code).collect::<Vec<_>>());

        ctx.send(Cmd::StartLive(vec![0x0C, 0x0D, 0x05, 0x04, 0x11, 0x42, 0x10])).unwrap();
        let Event::Live(vals, _) = wait(&rx, |e| matches!(e, Event::Live(..))) else { unreachable!() };
        assert_eq!(vals.len(), 7);
        let rpm = vals.iter().find(|v| v.0 == 0x0C).unwrap().1;
        assert!(rpm > 600.0 && rpm < 7000.0, "rpm {rpm}");
        ctx.send(Cmd::StopLive).unwrap();
    }
}
