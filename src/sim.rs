//! The practice car: a pretend ELM327 adapter plugged into a pretend Ford.
//! It answers with the same text a real adapter sends, so every screen and
//! the parser are exercised exactly as with a real vehicle.

use crate::elm::Link;
use crate::obd;
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub struct SimLink {
    start: Instant,
    header: u16,
    /// CAN receive filter (mask, id), as set by ATCRA or ATCM / ATCF.
    filter: (u16, u16),
    ms_can: bool,
    echo: bool,
    headers_on: bool,
    obd_codes: Vec<(u8, u8)>,
    pending_codes: Vec<(u8, u8)>,
    module_codes: HashMap<u16, Vec<(u8, u8, u8, u8)>>,
    cleared_at: Option<Instant>,
}

const VIN: &str = "1FADP3K20GL000001"; // sample VIN, not a real car
const PRESENT: &[u16] = &[0x7E0, 0x7E1, 0x760, 0x737, 0x730, 0x720, 0x726, 0x716, 0x7D0, 0x724, 0x733, 0x740, 0x741, 0x727, 0x736];

impl SimLink {
    pub fn new() -> Self {
        let mut module_codes = HashMap::new();
        // (DTC hi, DTC lo, failure type, status)
        module_codes.insert(0x7E0, vec![(0x04, 0x20, 0x00, 0x2F), (0x01, 0x71, 0x00, 0x24)]);
        module_codes.insert(0x760, vec![(0x40, 0x40, 0x64, 0x2A)]);
        module_codes.insert(0x726, vec![(0xC1, 0x40, 0x00, 0x28), (0x92, 0x54, 0x51, 0x40)]);
        module_codes.insert(0x740, vec![(0x90, 0xC9, 0x23, 0x08)]);
        SimLink {
            start: Instant::now(),
            header: 0x7DF,
            filter: (0, 0),
            ms_can: false,
            echo: true,
            headers_on: false,
            obd_codes: vec![(0x04, 0x20), (0x01, 0x71)],
            pending_codes: vec![(0x03, 0x00)],
            module_codes,
            cleared_at: None,
        }
    }

    fn t(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    /// A gentle 40-second drive cycle: idle, pull away, cruise, slow down.
    fn engine(&self) -> (f64, f64, f64) {
        let t = self.t();
        let phase = t % 40.0;
        let speed = if phase < 8.0 {
            0.0
        } else if phase < 16.0 {
            (phase - 8.0) / 8.0 * 70.0
        } else if phase < 30.0 {
            70.0 + 6.0 * ((phase - 16.0) * 0.6).sin()
        } else {
            (1.0 - (phase - 30.0) / 10.0).max(0.0) * 70.0
        };
        let accel = (8.0..16.0).contains(&phase);
        let gear_ratio = if speed < 20.0 {
            95.0
        } else if speed < 45.0 {
            55.0
        } else {
            32.0
        };
        let mut rpm = 780.0 + speed * gear_ratio * 0.3 + 25.0 * (t * 3.1).sin();
        // Smooth pull-away bump so charts don't show steps.
        let pull = if accel { (std::f64::consts::PI * (phase - 8.0) / 8.0).sin() } else { 0.0 };
        rpm += 900.0 * pull;
        let cruise = if speed > 1.0 { 16.0 } else { 3.5 };
        let throttle = cruise + (34.0 + 6.0 * (t * 2.0).sin()) * pull;
        (rpm.min(6500.0), speed, throttle)
    }

    fn coolant(&self) -> f64 {
        (20.0 + self.t() * 1.2).min(90.0) + (self.t() * 0.2).sin()
    }

    fn pid_bytes(&self, pid: u8) -> Option<Vec<u8>> {
        let (rpm, speed, tp) = self.engine();
        let t = self.t();
        let load = 18.0 + tp * 0.9;
        let v = |x: f64| x.round().clamp(0.0, 255.0) as u8;
        let w = |x: f64| {
            let x = x.round().clamp(0.0, 65535.0) as u16;
            vec![(x >> 8) as u8, x as u8]
        };
        Some(match pid {
            0x00 => vec![0xBE, 0x3F, 0xB8, 0x13],
            0x20 => vec![0xA0, 0x07, 0xB0, 0x11],
            0x40 => vec![0xFE, 0xD0, 0x84, 0x00],
            0x01 => {
                let n = self.obd_codes.len() as u8;
                let mil = if n > 0 { 0x80 } else { 0 };
                let cleared = self.cleared_at.map(|c| c.elapsed().as_secs() < 600).unwrap_or(false);
                // spark engine; catalyst + EVAP incomplete after a clear
                let d = if cleared { 0x25 } else { 0x04 };
                vec![mil | n, 0x07, 0x65, d]
            }
            0x04 => vec![v(load * 255.0 / 100.0)],
            0x05 => vec![v(self.coolant() + 40.0)],
            0x06 => vec![v(128.0 + 4.0 * (t * 1.7).sin() * 1.28)],
            0x07 => vec![v(128.0 + 3.1 * 1.28)],
            0x0A => vec![v(110.0 + 3.0 * (t).sin())],
            0x0B => vec![v(32.0 + tp * 1.4)],
            0x0C => w(rpm * 4.0),
            0x0D => vec![v(speed)],
            0x0E => vec![v((12.0 + 6.0 * (t * 0.9).sin() + 64.0) * 2.0)],
            0x0F => vec![v(24.0 + 40.0)],
            0x10 => w((2.5 + rpm / 1000.0 * tp * 0.35) * 100.0),
            0x11 => vec![v(tp * 255.0 / 100.0)],
            0x1F => w(t),
            0x21 => w(0.0),
            0x2C => vec![v(if tp < 20.0 { 12.0 } else { 0.0 } * 2.55)],
            0x2F => vec![v(62.0 * 2.55)],
            0x31 => w(if self.cleared_at.is_some() { 0.0 } else { 1843.0 }),
            0x33 => vec![101],
            0x42 => w((14.1 + 0.1 * (t * 0.5).sin()) * 1000.0),
            0x43 => w(load * 255.0 / 100.0),
            0x44 => w(32768.0),
            0x45 => vec![v(tp * 0.9 * 2.55)],
            0x46 => vec![v(9.0 + 40.0)],
            0x49 => vec![v((tp + 12.0) * 2.55)],
            0x5C => vec![v(self.coolant() * 0.95 + 40.0)],
            0x5E => w((0.7 + tp * 0.12) * 20.0),
            _ => return None,
        })
    }

    fn fmt(bytes: &[u8]) -> String {
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ");
        if bytes.len() <= 7 {
            return hex(bytes);
        }
        // ISO-TP multi-frame as the ELM prints it with headers off.
        let mut out = format!("{:03X}\r", bytes.len());
        let mut idx = 0u8;
        let mut pos = 0;
        let first = 6;
        out.push_str(&format!("{:X}: {}\r", idx, hex(&bytes[..first.min(bytes.len())])));
        pos += first;
        while pos < bytes.len() {
            idx = (idx + 1) & 0x0F;
            let end = (pos + 7).min(bytes.len());
            let mut chunk = bytes[pos..end].to_vec();
            chunk.resize(7, 0x00);
            out.push_str(&format!("{:X}: {}\r", idx, hex(&chunk)));
            pos = end;
        }
        out.trim_end().to_string()
    }

    fn module_present(&self) -> bool {
        let on_ms = obd::MODULES.iter().find(|m| m.tx == self.header).map(|m| m.bus == obd::Bus::Ms).unwrap_or(false);
        PRESENT.contains(&self.header) && on_ms == self.ms_can
    }

    fn uds(&mut self, req: &[u8]) -> String {
        if !self.module_present() {
            return "NO DATA".into();
        }
        match req {
            [0x3E, 0x00] => "7E 00".into(),
            [0x22, 0xF1, 0x90] => {
                let mut b = vec![0x62, 0xF1, 0x90];
                b.extend(VIN.bytes());
                Self::fmt(&b)
            }
            [0x22, 0xF1, did] if [0x88u8, 0x11, 0x13].contains(did) => {
                let name = obd::MODULES.iter().find(|m| m.tx == self.header).map(|m| m.name).unwrap_or("XX");
                let prefix = match did {
                    0x88 => "GV6A",
                    0x11 => "F1FT",
                    _ => "G1FT",
                };
                let tag = match name.len() {
                    0..=3 => format!("{name:X<3}"),
                    _ => name[..3].to_string(),
                };
                let text = format!("{prefix}-14{}-AB", &tag[..3]);
                let mut b = vec![0x62, 0xF1, *did];
                b.extend(text.bytes());
                Self::fmt(&b)
            }
            [0x19, 0x02, mask] => {
                let mut b = vec![0x59, 0x02, 0xFF];
                for (h, l, ft, st) in self.module_codes.get(&self.header).cloned().unwrap_or_default() {
                    // Like some real modules, also report tests that have not run yet.
                    if st & (mask | 0x40) != 0 {
                        b.extend([h, l, ft, st]);
                    }
                }
                // a little "response pending" now and then, like busy modules do
                let busy = if self.header == 0x7E0 { "7F 19 78\r" } else { "" };
                format!("{busy}{}", Self::fmt(&b))
            }
            [0x14, 0xFF, 0xFF, 0xFF] => {
                self.module_codes.remove(&self.header);
                "54".into()
            }
            [sid, ..] => format!("7F {sid:02X} 11"),
            [] => "?".into(),
        }
    }
}

fn hex_req(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

impl Link for SimLink {
    fn send(&mut self, cmd: &str, _timeout: Duration) -> Result<String, String> {
        let c: String = cmd.to_ascii_uppercase().chars().filter(|c| !c.is_whitespace()).collect();
        // Real adapters take a few milliseconds per request.
        std::thread::sleep(Duration::from_millis(if c.starts_with("AT") { 4 } else { 18 }));
        let reply = if let Some(at) = c.strip_prefix("AT") {
            match at {
                "Z" => {
                    std::thread::sleep(Duration::from_millis(300));
                    self.echo = true;
                    self.headers_on = false;
                    self.header = 0x7DF;
                    self.filter = (0, 0);
                    self.ms_can = false;
                    "ELM327 v1.5".to_string()
                }
                "I" => "ELM327 v1.5".into(),
                "@1" => "Practice adapter (simulated)".into(),
                "RV" => format!("{:.1}V", 12.5 + 0.1 * (self.t() * 0.7).sin()),
                "DPN" => {
                    if self.ms_can {
                        "B".into()
                    } else {
                        "6".into()
                    }
                }
                "E0" => {
                    self.echo = false;
                    "OK".into()
                }
                "H1" => {
                    self.headers_on = true;
                    "OK".into()
                }
                "H0" => {
                    self.headers_on = false;
                    "OK".into()
                }
                "SPB" => {
                    self.ms_can = true;
                    "OK".into()
                }
                s if s.starts_with("SP") => {
                    self.ms_can = false;
                    "OK".into()
                }
                s if s.starts_with("SH") => {
                    self.header = u16::from_str_radix(&s[2..], 16).unwrap_or(0x7DF);
                    "OK".into()
                }
                // Clones often reject ATCRA without an id and keep the old filter.
                "CRA" => "?".into(),
                s if s.starts_with("CRA") => {
                    self.filter = (0x7FF, u16::from_str_radix(&s[3..], 16).unwrap_or(0));
                    "OK".into()
                }
                s if s.starts_with("CM") => {
                    self.filter.0 = u16::from_str_radix(&s[2..], 16).unwrap_or(0);
                    "OK".into()
                }
                s if s.starts_with("CF") => {
                    self.filter.1 = u16::from_str_radix(&s[2..], 16).unwrap_or(0);
                    "OK".into()
                }
                _ => "OK".into(),
            }
        } else if c.starts_with("ST") {
            "?".into()
        } else if let Some(req) = hex_req(&c) {
            if self.header == 0x7DF || (self.header == 0x7E0 && !self.ms_can && req[0] < 0x10) {
                // The engine module answers from id 7E8.
                let heard = 0x7E8 & self.filter.0 == self.filter.1 & self.filter.0;
                if self.ms_can || !heard {
                    "NO DATA".into()
                } else {
                    self.obd(&req)
                }
            } else {
                self.uds(&req)
            }
        } else {
            "?".into()
        };
        Ok(if self.echo { format!("{cmd}\r{reply}") } else { reply })
    }
}

impl SimLink {
    fn obd(&mut self, req: &[u8]) -> String {
        match req[0] {
            0x01 => {
                let mut out = vec![0x41];
                for pid in &req[1..] {
                    if let Some(b) = self.pid_bytes(*pid) {
                        out.push(*pid);
                        out.extend(b);
                    }
                }
                if out.len() == 1 {
                    "NO DATA".into()
                } else {
                    Self::fmt(&out)
                }
            }
            0x03 | 0x07 | 0x0A => {
                let codes = match req[0] {
                    0x03 => self.obd_codes.clone(),
                    0x07 => self.pending_codes.clone(),
                    _ => vec![],
                };
                let mut out = vec![req[0] + 0x40, codes.len() as u8];
                for (h, l) in codes {
                    out.extend([h, l]);
                }
                Self::fmt(&out)
            }
            0x04 => {
                self.obd_codes.clear();
                self.pending_codes.clear();
                self.cleared_at = Some(Instant::now());
                if let Some(pcm) = self.module_codes.get_mut(&0x7E0) {
                    pcm.clear();
                }
                "44".into()
            }
            0x09 if req.get(1) == Some(&0x02) => {
                let mut b = vec![0x49, 0x02, 0x01];
                b.extend(VIN.bytes());
                Self::fmt(&b)
            }
            _ => "NO DATA".into(),
        }
    }
}
