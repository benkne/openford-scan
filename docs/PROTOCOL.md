# OpenFord Scan — protocol notes

How the app talks to the adapter and the car, and where each value comes from.
Values marked **estimated** are reasonable defaults, not taken from a specification.

## Sources

* **Public standards:** ELM327 datasheet (AT commands, `>` prompt, multi-frame output),
  SAE J1979 / ISO 15031-5 (OBD-II services and PID formulas), SAE J2012 (DTC letters),
  ISO 14229 UDS (services 0x19/0x14/0x22/0x3E, DTC status bits), ISO 15765-4 (CAN 11-bit
  500 kbaud), community-documented Ford 11-bit addressing (reply id = request id + 8).
* **Publicly documented features of existing Ford diagnostic tools** (adapter types,
  HS-CAN / MS-CAN, baud rates up to several Mbps on STN chips, a connection-quality
  rating, PID charts with CSV export) informed the feature set. No code or data from any
  other tool is used.

## Connection (worker.rs `connect`)

| Step | Command | Why |
|---|---|---|
| reset | `ATZ` (3 s timeout, retried once) | answer must contain "ELM"/"STN" |
| setup | `ATE0 ATL0 ATS1 ATH0 ATAT1` | echo off, CR only, spaces, no headers, adaptive timing |
| identify | `ATI`, `STI` (STN chips), `AT@1`, `ATRV` | version, chip, description, battery voltage |
| ping | 5 × `ATRV`, minimum round-trip | rating: ≤15 ms Excellent, ≤35 Good, ≤70 Average, else Bad (**thresholds estimated**) |
| protocol | `ATSP6` then `0100`; fallback `ATSP0` + `0100` | Ford HS-CAN = ISO 15765-4 11-bit 500 kbaud |
| supported PIDs | `0100`, `0120`, `0140` bitmaps | bit 7 of byte 1 = PID base+1 |
| VIN | `0902`, fallback UDS `22F190` on PCM | model year from VIN digit 10 (30-year cycle) |

Serial: 8N1, read until `>`; per-command timeout 1.5 s (AT) / 3 s (requests) (**estimated**).
Baud choices: 38400, 57600, 115200, 230400, 500000, 1 M, 2 M (38400 is the ELM327 factory
default; STN-based adapters support the higher rates).

## Networks and modules (obd.rs `MODULES`)

* HS-CAN: protocol 6. MS-CAN: `ATPB8104` + `ATSPB` = user CAN, 11-bit, ISO 15765 framing,
  500/4 = **125 kbaud** (adapter must reach the MS pins — switch or STN chip).
* Module select: `ATSH<tx>` + `ATCRA<tx+8>`; broadcast OBD: `ATSH7DF` + `ATCRA`
  (if the adapter rejects a bare `ATCRA`, as many clones do: `ATCM7F8` + `ATCF7E8`).
* Presence probe: UDS `3E00` (Tester Present) → `7E 00`; part number `22F113`, software
  `22F188`. Probe timeout `ATST32` (50 × 4 ms = 200 ms).
* Second network speed: a 2022 Focus (Mk4) was seen running it at **500 kbaud**, reached with the
  adapter's HS/MS switch on MS. So all modules are probed at 500k first, then the MS ones at 125k.
* Module ids: PCM 7E0, TCM 7E1, ABS 760, RCM 737, PSCM 730, IPC 720, BCM 726, GWM 716,
  APIM 7D0, IPMA 706, SCCM 724 (HS); HVAC 733, DDM 740, PDM 741, ACM 727, PAM 736,
  RFA 731, FCIM 7A7 (MS). Community Ford addressing — **estimated per model**.

## Fault codes

* OBD-II: service `03` stored, `07` pending, `0A` permanent; answer `43/47/4A` + count
  byte (CAN) + 2-byte codes. Letters from the top two bits: 00 P, 01 C, 10 B, 11 U.
* Modules: UDS `1902AF` (every status bit except the two "not completed" ones, which mark
  tests that have not run rather than faults) → `59 02 <mask>` then 4-byte records (code hi, code lo, failure
  type, status). Shown Ford-style, e.g. `C0040-64`. "Response pending" `7F xx 78` frames
  are skipped while waiting.
* Status bits (ISO 14229): 0 failed now, 1 failed this cycle, 2 pending, 3 confirmed,
  4 not completed since clear, 5 failed since clear, 6 not completed this cycle,
  7 warning lamp on.
* Descriptions: `assets/dtc_generic.tsv`, 9,533 standardised titles from
  [OBDex](https://github.com/foerbsnavi/OBDex) (CC0-1.0). Ford-specific codes (P1xxx, B1xxx, …)
  are mostly not public; `assets/dtc_ford.tsv` has those found in public documents. The failure type (ISO 15031-6) is shown in words as well.
* Clear: OBD `04` → `44`; each found module `14FFFFFF` → `54`; then read again.
  Asks first (setting on by default).

## Live data (obd.rs `PIDS`, worker.rs `poll`)

Up to **6 PIDs per request** (`01 0C 0D 05 …`, ELM327 multi-PID); falls back to one per
request if the car answers NO DATA. Formulas (A, B = data bytes):

| PID | Value | Formula | Unit |
|---|---|---|---|
| 04 | engine load | A·100/255 | % |
| 05 | coolant temp | A−40 | °C |
| 06/07 | short/long fuel trim | A·100/128−100 | % |
| 0A | fuel pressure | 3A | kPa |
| 0B | manifold pressure | A | kPa |
| 0C | engine speed | (256A+B)/4 | rpm |
| 0D | vehicle speed | A | km/h |
| 0E | timing advance | A/2−64 | ° |
| 0F | intake air temp | A−40 | °C |
| 10 | mass air flow | (256A+B)/100 | g/s |
| 11 | throttle | A·100/255 | % |
| 1F | run time | 256A+B | s |
| 21/31 | distance MIL on / since clear | 256A+B | km |
| 2C | commanded EGR | A·100/255 | % |
| 2F | fuel level | A·100/255 | % |
| 33 | barometric pressure | A | kPa |
| 42 | module voltage | (256A+B)/1000 | V |
| 43 | absolute load | (256A+B)·100/255 | % |
| 44 | commanded lambda | (256A+B)·2/65536 | λ |
| 45 | relative throttle | A·100/255 | % |
| 46 | ambient temp | A−40 | °C |
| 49 | pedal D | A·100/255 | % |
| 5C | oil temp | A−40 | °C |
| 5E | fuel rate | (256A+B)/20 | L/h |

Imperial: °F = °C·9/5+32, mph = km/h·0.621371, psi = kPa·0.145038, mi = km·0.621371.
Chart keeps 60 s of history and shows the last 30 s; CSV recording saves to
Documents › OpenFord Scan.

## Readiness (service 01 PID 01)

Byte A: bit 7 = check-engine lamp, bits 0–6 = code count. Byte B bit 3 = diesel. B bits
0–2 = misfire/fuel/components supported, bits 4–6 = incomplete. C = supported, D =
incomplete for the 8 spark (or compression) monitors.

## Practice car (sim.rs)

A pretend ELM327 v1.5 on a pretend 2016 Ford (sample VIN 1FADP3K20GL000001): 15 of 18
modules answer, sample codes P0420/P0171 (stored), P0300 (pending), C0040-64 (ABS),
U0140-00 (BCM), B10C9-23 (DDM); 40-second drive cycle; 18 ms per request, 4 ms per AT
command. All its values are made up for practice.

## Not built yet (the Service page lists these as "Planned")

Service functions, key programming, module configuration (As-Built), firmware updates,
J2534 pass-through adapters, Ford VCM II, vehicle profiles. They need per-model vehicle
data and per-module security access that are not publicly documented.
