<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <img src="assets/logo.svg" alt="OpenFord Scan" width="440">
  </picture>
</p>

<p align="center">
  <strong>Open-source diagnostics for Ford vehicles.</strong><br>
  Talks to ELM327 and STN-based adapters (OBDLink, vLinker, …) over the public OBD-II and UDS standards,<br>
  and comes with a built-in practice car, so you can try every screen without a vehicle.
</p>

<p align="center">
  <a href="https://github.com/benkne/openford-scan/releases/latest"><img src="https://img.shields.io/github/v/release/benkne/openford-scan?color=4f8cff&label=release" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-1a212b" alt="Platform: Windows, macOS, Linux">
  <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20egui-b84f30" alt="Built with Rust and egui">
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-6b665e" alt="License: MIT or Apache-2.0"></a>
</p>

<p align="center">
  <a href="https://github.com/benkne/openford-scan/releases/latest"><strong>Download</strong></a>
  &nbsp;·&nbsp; <a href="#usage">Usage</a>
  &nbsp;·&nbsp; <a href="#how-it-works">How it works</a>
</p>

![Fault codes](docs/screenshots/fault.png)

> **Status: early (0.3).** So far it has been tested with the built-in practice car and one real car, a 2022 Ford Focus with an ELM327 clone.
> Reports from real adapters and vehicles are very welcome. See [Contributing](#contributing).

## Features

- **Connection:** finds the adapter, identifies the chip (ELM327 / STN), measures response
  time, reads battery voltage, picks HS-CAN 500 kbit/s with a fall back to automatic protocol
  detection, and reads the VIN and model year.
- **Modules:** scans 18 common Ford modules on HS-CAN and MS-CAN (PCM, TCM, ABS, BCM, IPC,
  APIM, …) and reads their part and software numbers.
- **Fault codes:** stored, pending and permanent OBD-II codes, plus UDS module codes with
  decoded status bits. Clearing asks you to confirm first.
- **Live data:** about 25 standard PIDs shown as dials and a 30-second chart, with CSV
  recording. Metric or imperial units.
- **Readiness:** emission monitor status, useful before an inspection.
- **Terminal:** send raw AT / OBD / UDS commands.
- **Session log:** everything sent and received, which you can save to a file.

Not implemented yet: service functions, module configuration (As-Built), key programming,
J2534 / VCM II adapters. Apart from clearing fault codes, the app never writes to the vehicle.

| | |
|---|---|
| ![Modules](docs/screenshots/modules.png) | ![Live data](docs/screenshots/live.png) |
| ![Readiness](docs/screenshots/readiness.png) | ![Terminal](docs/screenshots/terminal.png) |

## Building

Requires Rust 1.87 or newer ([rustup.rs](https://rustup.rs)).

```sh
cargo run --release
```

On Linux you also need the usual windowing and OpenGL development packages, e.g. on
Debian / Ubuntu:

```sh
sudo apt install libxkbcommon-dev libgl1-mesa-dev
```

Your user needs access to the serial device, for example by joining the `dialout` group.

## Usage

1. Plug the adapter into the car's OBD-II port and switch the ignition on.
2. Pick the adapter's port and baud rate. Most USB ELM327 clones use 38400; STN-based
   adapters work at 115200 and above.
3. Press **Connect**.

No car nearby? Choose **Practice car** as the port.

Command-line options:

| Option | What it does |
|---|---|
| `--demo <page>` | Connect to the practice car and open a page (`modules`, `fault`, `live`, `readiness`, `terminal`, …) |
| `--theme <light\|dark>` | Start in light or dark mode (default: the system setting; the button at the top right switches it) |
| `--screenshot <file.png>` | Render one frame to a PNG file and exit (used to make the screenshots above) |

Recordings and logs are saved to `Documents/OpenFord Scan`.

## How it works

[docs/PROTOCOL.md](docs/PROTOCOL.md) describes the adapter commands, module addresses, PID
formulas and fault-code decoding the app uses, and which values come from a standard and which
are estimated.

Source layout:

| File | Contents |
|---|---|
| `src/elm.rs` | ELM327 serial link and response parsing |
| `src/obd.rs` | PID formulas, DTC decoding, Ford module table |
| `src/worker.rs` | Background thread: connect, scan, read / clear codes, live polling |
| `src/sim.rs` | Practice car: a simulated adapter and vehicle |
| `src/app.rs`, `src/widgets.rs` | egui user interface |

## Contributing

Issues and pull requests are welcome. Logs from real vehicles (the **Session log** page can
save one) help most. Please remove your VIN before posting a log.

Before you open a pull request:

```sh
cargo fmt
cargo clippy -- -D warnings
cargo test
```

## Disclaimer

Use at your own risk. Clearing fault codes does not fix the underlying problem and resets
emission readiness monitors. Do not use the app while driving.

This is an independent project. It is not affiliated with, endorsed by or connected to Ford
Motor Company. "Ford" is a trademark of Ford Motor Company and is used here only to describe
which vehicles the tool works with.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. Unless you explicitly state otherwise, any contribution you intentionally submit
for inclusion in this work, as defined in the Apache-2.0 license, is dual licensed as above,
with no additional terms or conditions.

Fault code descriptions come from [OBDex](https://github.com/foerbsnavi/OBDex) (CC0-1.0).

The bundled fonts, [Barlow](https://github.com/jpt/barlow) and
[B612 Mono](https://github.com/polarsys/b612), are licensed under the SIL Open Font License 1.1
(see [assets/fonts](assets/fonts)).
