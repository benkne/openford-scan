//! Talking to an ELM327-compatible adapter (ELM327, STN11xx/21xx, vLinker,
//! OBDLink ...) over a serial / USB / Bluetooth COM port, and turning its
//! text answers into bytes. Command set from the public ELM327 datasheet.

use std::io::{Read, Write};
use std::time::{Duration, Instant};

pub trait Link: Send {
    /// Sends one command line and returns the adapter's text up to the `>` prompt.
    fn send(&mut self, cmd: &str, timeout: Duration) -> Result<String, String>;
}

pub struct SerialLink {
    port: Box<dyn serialport::SerialPort>,
}

impl SerialLink {
    pub fn open(name: &str, baud: u32) -> Result<Self, String> {
        let port = serialport::new(name, baud).timeout(Duration::from_millis(50)).open().map_err(|e| format!("Could not open {name}: {e}"))?;
        Ok(SerialLink { port })
    }
}

impl Link for SerialLink {
    fn send(&mut self, cmd: &str, timeout: Duration) -> Result<String, String> {
        // Throw away anything left over from an earlier answer.
        let _ = self.port.clear(serialport::ClearBuffer::Input);
        self.port.write_all(format!("{cmd}\r").as_bytes()).map_err(|e| format!("Write failed: {e}"))?;
        let _ = self.port.flush();
        let start = Instant::now();
        let mut out = Vec::new();
        let mut buf = [0u8; 256];
        loop {
            match self.port.read(&mut buf) {
                Ok(n) if n > 0 => {
                    out.extend_from_slice(&buf[..n]);
                    if out.contains(&b'>') {
                        break;
                    }
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => return Err(format!("Read failed: {e}")),
            }
            if start.elapsed() > timeout {
                if out.is_empty() {
                    return Err("Adapter did not answer (timeout)".into());
                }
                break;
            }
        }
        let text = String::from_utf8_lossy(&out).replace('>', "");
        // Strip a command echo in case echo is still on.
        let text = text.trim().trim_start_matches(cmd).trim().to_string();
        Ok(text)
    }
}

/// Adapter text that means "no usable answer".
pub fn error_word(text: &str) -> Option<&'static str> {
    let up = text.to_ascii_uppercase();
    for w in ["NO DATA", "UNABLE TO CONNECT", "CAN ERROR", "BUS ERROR", "BUS BUSY", "BUFFER FULL", "DATA ERROR", "FB ERROR", "STOPPED", "ERROR", "?"] {
        if up.contains(w) {
            return Some(match w {
                "NO DATA" => "NO DATA",
                "UNABLE TO CONNECT" => "UNABLE TO CONNECT",
                "CAN ERROR" => "CAN ERROR",
                "BUS ERROR" => "BUS ERROR",
                "BUS BUSY" => "BUS BUSY",
                "BUFFER FULL" => "BUFFER FULL",
                "DATA ERROR" => "DATA ERROR",
                "FB ERROR" => "FB ERROR",
                "STOPPED" => "STOPPED",
                "?" => "UNKNOWN COMMAND",
                _ => "ERROR",
            });
        }
    }
    None
}

fn hex_bytes(s: &str) -> Option<Vec<u8>> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.is_empty() || !clean.len().is_multiple_of(2) || !clean.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    (0..clean.len()).step_by(2).map(|i| u8::from_str_radix(&clean[i..i + 2], 16).ok()).collect()
}

/// Parses an answer given with headers off (ATH0) and CAN auto-formatting on.
/// Returns one byte vector per message. Multi-frame answers ("014" then
/// "0: ..", "1: ..") are joined and cut to the announced length. "Response
/// pending" frames (7F xx 78) are dropped.
pub fn parse_messages(text: &str) -> Result<Vec<Vec<u8>>, String> {
    if let Some(w) = error_word(text) {
        return Err(w.to_string());
    }
    let mut messages = Vec::new();
    let mut pending = false;
    let mut multi_len: Option<usize> = None;
    let mut multi: Vec<u8> = Vec::new();
    // ELM327 ends lines with CR (ATL0) or CR LF (ATL1).
    for raw in text.split(['\r', '\n']) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("SEARCHING") || line.starts_with("BUS INIT") {
            continue;
        }
        if let Some((idx, rest)) = line.split_once(':') {
            if idx.trim().len() == 1 && idx.trim().chars().all(|c| c.is_ascii_hexdigit()) {
                if let Some(b) = hex_bytes(rest) {
                    multi.extend(b);
                }
                continue;
            }
        }
        let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.len() == 3 && compact.chars().all(|c| c.is_ascii_hexdigit()) {
            if let Some(len) = multi_len.take() {
                multi.truncate(len);
                messages.push(std::mem::take(&mut multi));
            }
            multi_len = usize::from_str_radix(&compact, 16).ok();
            multi.clear();
            continue;
        }
        if let Some(b) = hex_bytes(line) {
            if b.len() >= 3 && b[0] == 0x7F && b[2] == 0x78 {
                pending = true;
                continue;
            }
            messages.push(b);
        }
    }
    if let Some(len) = multi_len {
        multi.truncate(len);
        messages.push(multi);
    }
    if messages.is_empty() && pending {
        return Err("RESPONSE PENDING".into());
    }
    if messages.is_empty() {
        return Err("NO DATA".into());
    }
    Ok(messages)
}

/// Ping quality words shown next to the adapter's minimal response time.
pub fn ping_rating(ms: f64) -> &'static str {
    if ms <= 15.0 {
        "Excellent"
    } else if ms <= 35.0 {
        "Good"
    } else if ms <= 70.0 {
        "Average"
    } else {
        "Bad"
    }
}

/// Human name for the ATDPN protocol number.
pub fn protocol_name(code: &str) -> &'static str {
    let c = code.trim().trim_start_matches('A');
    match c {
        "1" => "SAE J1850 PWM (41.6 kbaud)",
        "2" => "SAE J1850 VPW (10.4 kbaud)",
        "3" => "ISO 9141-2",
        "4" => "ISO 14230-4 KWP (5 baud init)",
        "5" => "ISO 14230-4 KWP (fast init)",
        "6" => "ISO 15765-4 CAN (11 bit, 500 kbaud)",
        "7" => "ISO 15765-4 CAN (29 bit, 500 kbaud)",
        "8" => "ISO 15765-4 CAN (11 bit, 250 kbaud)",
        "9" => "ISO 15765-4 CAN (29 bit, 250 kbaud)",
        "B" => "User CAN B (11 bit, 125 kbaud, MS-CAN)",
        _ => "Unknown protocol",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_frame_vin() {
        let t = "014\r0: 49 02 01 31 46 41\r1: 44 50 33 4B 32 58 47\r2: 4C 30 30 30 30 30 30";
        let m = parse_messages(t).unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].len(), 20);
        assert_eq!(&m[0][3..6], b"1FA");
    }

    #[test]
    fn single_and_pending() {
        let m = parse_messages("7F 19 78\r59 02 FF 04 20 00 2F").unwrap();
        assert_eq!(m, vec![vec![0x59, 0x02, 0xFF, 0x04, 0x20, 0x00, 0x2F]]);
        assert!(parse_messages("NO DATA").is_err());
        assert_eq!(parse_messages("7F 19 78").unwrap_err(), "RESPONSE PENDING");
    }
}
