//! Vehicle standards: OBD-II live data formulas (SAE J1979), fault code
//! decoding (SAE J2012 / ISO 14229) and the module address list for Ford
//! CAN vehicles. Values and their sources are listed in MECHANICS.md.

use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quantity {
    Temperature,
    Speed,
    Pressure,
    Distance,
    Plain,
}

pub struct PidDef {
    pub pid: u8,
    pub name: &'static str,
    pub short: &'static str,
    pub unit: &'static str,
    pub min: f64,
    pub max: f64,
    pub bytes: usize,
    pub quantity: Quantity,
    pub formula: fn(&[u8]) -> f64,
}

fn a(d: &[u8]) -> f64 {
    d.first().copied().unwrap_or(0) as f64
}
fn ab(d: &[u8]) -> f64 {
    let hi = d.first().copied().unwrap_or(0) as f64;
    let lo = d.get(1).copied().unwrap_or(0) as f64;
    hi * 256.0 + lo
}
fn percent(d: &[u8]) -> f64 {
    a(d) * 100.0 / 255.0
}
fn temp(d: &[u8]) -> f64 {
    a(d) - 40.0
}
fn trim(d: &[u8]) -> f64 {
    a(d) * 100.0 / 128.0 - 100.0
}

pub const PIDS: &[PidDef] = &[
    PidDef { pid: 0x0C, name: "Engine speed", short: "RPM", unit: "rpm", min: 0.0, max: 7000.0, bytes: 2, quantity: Quantity::Plain, formula: |d| ab(d) / 4.0 },
    PidDef { pid: 0x0D, name: "Vehicle speed", short: "VSS", unit: "km/h", min: 0.0, max: 220.0, bytes: 1, quantity: Quantity::Speed, formula: a },
    PidDef {
        pid: 0x05,
        name: "Coolant temperature",
        short: "ECT",
        unit: "°C",
        min: -40.0,
        max: 130.0,
        bytes: 1,
        quantity: Quantity::Temperature,
        formula: temp,
    },
    PidDef { pid: 0x04, name: "Calculated engine load", short: "LOAD", unit: "%", min: 0.0, max: 100.0, bytes: 1, quantity: Quantity::Plain, formula: percent },
    PidDef { pid: 0x11, name: "Throttle position", short: "TP", unit: "%", min: 0.0, max: 100.0, bytes: 1, quantity: Quantity::Plain, formula: percent },
    PidDef {
        pid: 0x0F,
        name: "Intake air temperature",
        short: "IAT",
        unit: "°C",
        min: -40.0,
        max: 90.0,
        bytes: 1,
        quantity: Quantity::Temperature,
        formula: temp,
    },
    PidDef {
        pid: 0x10,
        name: "Mass air flow",
        short: "MAF",
        unit: "g/s",
        min: 0.0,
        max: 200.0,
        bytes: 2,
        quantity: Quantity::Plain,
        formula: |d| ab(d) / 100.0,
    },
    PidDef { pid: 0x0B, name: "Intake manifold pressure", short: "MAP", unit: "kPa", min: 0.0, max: 255.0, bytes: 1, quantity: Quantity::Pressure, formula: a },
    PidDef {
        pid: 0x0E,
        name: "Ignition timing advance",
        short: "SPARK",
        unit: "°",
        min: -64.0,
        max: 64.0,
        bytes: 1,
        quantity: Quantity::Plain,
        formula: |d| a(d) / 2.0 - 64.0,
    },
    PidDef {
        pid: 0x06,
        name: "Short term fuel trim B1",
        short: "STFT1",
        unit: "%",
        min: -100.0,
        max: 100.0,
        bytes: 1,
        quantity: Quantity::Plain,
        formula: trim,
    },
    PidDef {
        pid: 0x07,
        name: "Long term fuel trim B1",
        short: "LTFT1",
        unit: "%",
        min: -100.0,
        max: 100.0,
        bytes: 1,
        quantity: Quantity::Plain,
        formula: trim,
    },
    PidDef {
        pid: 0x0A,
        name: "Fuel pressure",
        short: "FP",
        unit: "kPa",
        min: 0.0,
        max: 765.0,
        bytes: 1,
        quantity: Quantity::Pressure,
        formula: |d| a(d) * 3.0,
    },
    PidDef { pid: 0x2F, name: "Fuel tank level", short: "FLI", unit: "%", min: 0.0, max: 100.0, bytes: 1, quantity: Quantity::Plain, formula: percent },
    PidDef {
        pid: 0x42,
        name: "Control module voltage",
        short: "VPWR",
        unit: "V",
        min: 0.0,
        max: 18.0,
        bytes: 2,
        quantity: Quantity::Plain,
        formula: |d| ab(d) / 1000.0,
    },
    PidDef { pid: 0x33, name: "Barometric pressure", short: "BARO", unit: "kPa", min: 0.0, max: 255.0, bytes: 1, quantity: Quantity::Pressure, formula: a },
    PidDef {
        pid: 0x46,
        name: "Ambient air temperature",
        short: "AAT",
        unit: "°C",
        min: -40.0,
        max: 60.0,
        bytes: 1,
        quantity: Quantity::Temperature,
        formula: temp,
    },
    PidDef {
        pid: 0x5C,
        name: "Engine oil temperature",
        short: "EOT",
        unit: "°C",
        min: -40.0,
        max: 160.0,
        bytes: 1,
        quantity: Quantity::Temperature,
        formula: temp,
    },
    PidDef { pid: 0x49, name: "Accelerator pedal D", short: "APP_D", unit: "%", min: 0.0, max: 100.0, bytes: 1, quantity: Quantity::Plain, formula: percent },
    PidDef {
        pid: 0x45,
        name: "Relative throttle position",
        short: "TP_R",
        unit: "%",
        min: 0.0,
        max: 100.0,
        bytes: 1,
        quantity: Quantity::Plain,
        formula: percent,
    },
    PidDef {
        pid: 0x43,
        name: "Absolute load",
        short: "LOAD_ABS",
        unit: "%",
        min: 0.0,
        max: 400.0,
        bytes: 2,
        quantity: Quantity::Plain,
        formula: |d| ab(d) * 100.0 / 255.0,
    },
    PidDef {
        pid: 0x44,
        name: "Commanded lambda",
        short: "LAMBDA",
        unit: "λ",
        min: 0.0,
        max: 2.0,
        bytes: 2,
        quantity: Quantity::Plain,
        formula: |d| ab(d) * 2.0 / 65536.0,
    },
    PidDef { pid: 0x2C, name: "Commanded EGR", short: "EGR", unit: "%", min: 0.0, max: 100.0, bytes: 1, quantity: Quantity::Plain, formula: percent },
    PidDef {
        pid: 0x5E,
        name: "Engine fuel rate",
        short: "FUEL_RATE",
        unit: "L/h",
        min: 0.0,
        max: 50.0,
        bytes: 2,
        quantity: Quantity::Plain,
        formula: |d| ab(d) / 20.0,
    },
    PidDef { pid: 0x1F, name: "Run time since start", short: "RUNTM", unit: "s", min: 0.0, max: 65535.0, bytes: 2, quantity: Quantity::Plain, formula: ab },
    PidDef {
        pid: 0x21,
        name: "Distance with MIL on",
        short: "MIL_DIST",
        unit: "km",
        min: 0.0,
        max: 65535.0,
        bytes: 2,
        quantity: Quantity::Distance,
        formula: ab,
    },
    PidDef {
        pid: 0x31,
        name: "Distance since codes cleared",
        short: "CLR_DIST",
        unit: "km",
        min: 0.0,
        max: 65535.0,
        bytes: 2,
        quantity: Quantity::Distance,
        formula: ab,
    },
];

pub fn pid_def(pid: u8) -> Option<&'static PidDef> {
    PIDS.iter().find(|p| p.pid == pid)
}

/// Converts a metric value to the chosen display units; returns (value, unit).
pub fn display_value(def: &PidDef, metric: f64, imperial: bool) -> (f64, &'static str) {
    if !imperial {
        return (metric, def.unit);
    }
    match def.quantity {
        Quantity::Temperature => (metric * 9.0 / 5.0 + 32.0, "°F"),
        Quantity::Speed => (metric * 0.621_371, "mph"),
        Quantity::Distance => (metric * 0.621_371, "mi"),
        Quantity::Pressure => (metric * 0.145_038, "psi"),
        Quantity::Plain => (metric, def.unit),
    }
}

pub fn display_range(def: &PidDef, imperial: bool) -> (f64, f64) {
    (display_value(def, def.min, imperial).0, display_value(def, def.max, imperial).0)
}

/// Two raw bytes to a five-character code such as P0420 (SAE J2012).
pub fn decode_dtc(b0: u8, b1: u8) -> String {
    let letter = ['P', 'C', 'B', 'U'][(b0 >> 6) as usize];
    format!("{}{}{:X}{:02X}", letter, (b0 >> 4) & 0x03, b0 & 0x0F, b1)
}

/// ISO 14229 DTC status byte bits, in order bit0..bit7.
pub const STATUS_BITS: [&str; 8] = [
    "Failed now",
    "Failed this cycle",
    "Pending",
    "Confirmed",
    "Not completed since clear",
    "Failed since clear",
    "Not completed this cycle",
    "Warning lamp on",
];

pub fn status_flags(status: u8) -> Vec<&'static str> {
    (0..8).filter(|i| status & (1 << i) != 0).map(|i| STATUS_BITS[i]).collect()
}

/// Status bits that mean a test has failed: now, this cycle, pending, confirmed,
/// since the last clear, or with the warning lamp on. The other two bits (0x10 and
/// 0x40) only say that a test has not run yet, which is not a fault.
pub const STATUS_FAULT_MASK: u8 = 0xAF;

pub fn is_fault(status: u8) -> bool {
    status & STATUS_FAULT_MASK != 0
}

/// Titles of the standardised and the known Ford-specific codes, one `code<TAB>title` per line.
static GENERIC_DTCS: &str = include_str!("../assets/dtc_generic.tsv");
static FORD_DTCS: &str = include_str!("../assets/dtc_ford.tsv");

fn known_dtc(code: &str) -> Option<&'static str> {
    static MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| GENERIC_DTCS.lines().chain(FORD_DTCS.lines()).filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')).collect())
        .get(code)
        .copied()
}

/// Description of a code such as `P0420` or `C0040-64`. Codes with a failure type
/// also get its meaning, which helps most with undocumented Ford-specific codes.
pub fn dtc_description(code: &str) -> String {
    let (base, ftb) = code.split_once('-').unwrap_or((code, ""));
    let text = known_dtc(base).unwrap_or(match base {
        "P1000" => "OBD systems readiness test not complete",
        "C1095" => "ABS hydraulic pump motor circuit",
        "B1317" => "Battery voltage high",
        "B1342" => "ECU is defective",
        "B10C9" => "Driver door ajar input",
        _ => match (base.chars().next(), base.chars().nth(1)) {
            (Some('P'), Some('1' | '3')) => "Ford-specific powertrain code (no public description)",
            (Some('C'), Some('1' | '2')) => "Ford-specific chassis code (no public description)",
            (Some('B'), Some('1' | '2')) => "Ford-specific body code (no public description)",
            (Some('U'), Some('1' | '2')) => "Ford-specific network code (no public description)",
            _ => "Unknown code",
        },
    });
    match u8::from_str_radix(ftb, 16).ok().and_then(failure_type) {
        Some(f) => format!("{text}: {f}"),
        None => text.to_string(),
    }
}

/// Meaning of the failure type byte, the `-64` in `C0040-64` (common values).
fn failure_type(ftb: u8) -> Option<&'static str> {
    Some(match ftb {
        0x01 => "general electrical failure",
        0x02 => "general signal failure",
        0x04 => "system internal failure",
        0x05 => "system programming failure",
        0x07 => "mechanical failure",
        0x11 => "circuit short to ground",
        0x12 => "circuit short to battery",
        0x13 => "circuit open",
        0x14 => "circuit short to ground or open",
        0x15 => "circuit short to battery or open",
        0x16 => "circuit voltage below threshold",
        0x17 => "circuit voltage above threshold",
        0x18 => "circuit current below threshold",
        0x19 => "circuit current above threshold",
        0x1A => "circuit resistance below threshold",
        0x1B => "circuit resistance above threshold",
        0x1C => "circuit voltage out of range",
        0x1D => "circuit current out of range",
        0x1E => "circuit resistance out of range",
        0x1F => "circuit intermittent",
        0x21 => "signal amplitude below minimum",
        0x22 => "signal amplitude above maximum",
        0x23 => "signal stuck low",
        0x24 => "signal stuck high",
        0x29 => "signal invalid",
        0x2F => "signal erratic",
        0x31 => "no signal",
        0x41 => "general checksum failure",
        0x42 => "general memory failure",
        0x49 => "internal electronic failure",
        0x4A => "incorrect component installed",
        0x4B => "over temperature",
        0x51 => "not programmed",
        0x52 => "not activated",
        0x53 => "deactivated",
        0x54 => "missing calibration",
        0x55 => "not configured",
        0x56 => "invalid or incompatible configuration",
        0x61 => "signal calculation failure",
        0x62 => "signal compare failure",
        0x64 => "signal plausibility failure",
        0x68 => "event information",
        0x71 => "actuator stuck",
        0x72 => "actuator stuck open",
        0x73 => "actuator stuck closed",
        0x81 => "invalid serial data received",
        0x86 => "signal invalid",
        0x87 => "missing message",
        0x88 => "bus off",
        0x92 => "performance or incorrect operation",
        0x93 => "no operation",
        0x96 => "component internal failure",
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bus {
    Hs,
    Ms,
}

impl Bus {
    pub fn label(self) -> &'static str {
        match self {
            Bus::Hs => "HS-CAN",
            Bus::Ms => "MS-CAN",
        }
    }
}

pub struct ModuleDef {
    pub name: &'static str,
    pub desc: &'static str,
    pub tx: u16,
    pub bus: Bus,
}

impl ModuleDef {
    /// Ford 11-bit diagnostic addressing: the reply comes from request id + 8.
    pub fn rx(&self) -> u16 {
        self.tx + 8
    }
}

pub const MODULES: &[ModuleDef] = &[
    ModuleDef { name: "PCM", desc: "Powertrain control module", tx: 0x7E0, bus: Bus::Hs },
    ModuleDef { name: "TCM", desc: "Transmission control module", tx: 0x7E1, bus: Bus::Hs },
    ModuleDef { name: "ABS", desc: "Anti-lock brake system", tx: 0x760, bus: Bus::Hs },
    ModuleDef { name: "RCM", desc: "Restraints control module (airbags)", tx: 0x737, bus: Bus::Hs },
    ModuleDef { name: "PSCM", desc: "Power steering control module", tx: 0x730, bus: Bus::Hs },
    ModuleDef { name: "IPC", desc: "Instrument panel cluster", tx: 0x720, bus: Bus::Hs },
    ModuleDef { name: "BCM", desc: "Body control module", tx: 0x726, bus: Bus::Hs },
    ModuleDef { name: "GWM", desc: "Gateway module", tx: 0x716, bus: Bus::Hs },
    ModuleDef { name: "APIM", desc: "Infotainment (SYNC) module", tx: 0x7D0, bus: Bus::Hs },
    ModuleDef { name: "IPMA", desc: "Image processing (front camera)", tx: 0x706, bus: Bus::Hs },
    ModuleDef { name: "SCCM", desc: "Steering column control module", tx: 0x724, bus: Bus::Hs },
    ModuleDef { name: "HVAC", desc: "Climate control module", tx: 0x733, bus: Bus::Ms },
    ModuleDef { name: "DDM", desc: "Driver door module", tx: 0x740, bus: Bus::Ms },
    ModuleDef { name: "PDM", desc: "Passenger door module", tx: 0x741, bus: Bus::Ms },
    ModuleDef { name: "ACM", desc: "Audio control module", tx: 0x727, bus: Bus::Ms },
    ModuleDef { name: "PAM", desc: "Parking aid module", tx: 0x736, bus: Bus::Ms },
    ModuleDef { name: "RFA", desc: "Remote function actuator (keys)", tx: 0x731, bus: Bus::Ms },
    ModuleDef { name: "FCIM", desc: "Front controls interface module", tx: 0x7A7, bus: Bus::Ms },
];

/// Readiness monitors from mode 01 PID 01 byte B (common) and C/D (spark engines).
pub struct Monitor {
    pub name: &'static str,
    pub supported: bool,
    pub complete: bool,
}

pub struct Readiness {
    pub mil_on: bool,
    pub dtc_count: u8,
    pub compression: bool,
    pub monitors: Vec<Monitor>,
}

pub fn decode_readiness(d: &[u8]) -> Option<Readiness> {
    if d.len() < 4 {
        return None;
    }
    let (a_, b, c, dd) = (d[0], d[1], d[2], d[3]);
    let compression = b & 0x08 != 0;
    let mut monitors = vec![
        Monitor { name: "Misfire", supported: b & 0x01 != 0, complete: b & 0x10 == 0 },
        Monitor { name: "Fuel system", supported: b & 0x02 != 0, complete: b & 0x20 == 0 },
        Monitor { name: "Comprehensive components", supported: b & 0x04 != 0, complete: b & 0x40 == 0 },
    ];
    let names: [&str; 8] = if compression {
        ["NMHC catalyst", "NOx/SCR aftertreatment", "Reserved", "Boost pressure", "Reserved", "Exhaust gas sensor", "PM filter", "EGR/VVT system"]
    } else {
        [
            "Catalyst",
            "Heated catalyst",
            "Evaporative system",
            "Secondary air system",
            "A/C refrigerant",
            "Oxygen sensor",
            "Oxygen sensor heater",
            "EGR/VVT system",
        ]
    };
    for (i, n) in names.iter().enumerate() {
        if *n == "Reserved" {
            continue;
        }
        monitors.push(Monitor { name: n, supported: c & (1 << i) != 0, complete: dd & (1 << i) == 0 });
    }
    Some(Readiness { mil_on: a_ & 0x80 != 0, dtc_count: a_ & 0x7F, compression, monitors })
}

/// Model year from the 10th VIN character (ISO 3779, 30-year cycle; picks the
/// newest year not in the future).
pub fn vin_model_year(vin: &str) -> Option<u32> {
    let c = vin.chars().nth(9)?;
    const CODES: &str = "ABCDEFGHJKLMNPRSTVWXY123456789";
    let idx = CODES.find(c)? as u32;
    let mut year = 2010 + idx;
    if year > 2027 {
        year -= 30;
    }
    Some(year)
}

pub fn vin_maker(vin: &str) -> &'static str {
    let wmi = vin.get(0..3).unwrap_or("");
    match wmi {
        "1FA" | "1FB" | "1FC" | "1FD" | "1FM" | "1FT" | "1FV" | "2FA" | "2FM" | "2FT" | "3FA" | "3FE" | "3FM" | "3FT" | "MAJ" | "MNB" | "NM0" | "PE1"
        | "SFA" | "VS6" | "WF0" | "WF1" | "6FP" | "8AF" | "9BF" | "LVS" | "X9F" => "Ford",
        "1LN" | "2LM" | "3LN" | "5LM" | "5LT" => "Lincoln",
        "4M2" | "2ME" | "1ME" => "Mercury",
        _ if wmi.starts_with("JM") => "Mazda",
        _ => "Unknown maker",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions() {
        assert_eq!(dtc_description("P0721"), "Output Shaft Speed Sensor Circuit Range/Performance");
        assert_eq!(dtc_description("P0721-00"), dtc_description("P0721"));
        assert!(dtc_description("P1637-68").ends_with("ABS Module: event information"));
        assert!(dtc_description("U1013-86").ends_with("Transmission Module: signal invalid"));
        assert!(dtc_description("U0100-87").ends_with(": missing message"));
        assert_eq!(dtc_description("B1254-51"), "Ford-specific body code (no public description): not programmed");
        assert!(GENERIC_DTCS.lines().chain(FORD_DTCS.lines()).filter(|l| !l.starts_with('#')).all(|l| l.contains('\t')));
    }

    #[test]
    fn untested_is_not_a_fault() {
        // Seen on a real 2022 Focus: "not completed" bits only.
        assert!(!is_fault(0x40) && !is_fault(0x50));
        assert!(is_fault(0x08) && is_fault(0x2F) && is_fault(0x48));
    }
}
