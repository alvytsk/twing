# Roadmap

Status: Approved 2026-12-27

| Version | Outcome | Notes |
|---|---|---|
| **v0.1 GPUI Foundation** | Simulated app with Overview and Battery | Baseline performance measurements included |
| **v0.2 Core Control** | `tweakwing-mifs` driver, daemon, `tweakwingctl`, charge limit, travel charge, five modes, `doctor` | Replaces xicontrol for daily use; security review |
| **v0.3 Automation** | Modes, refresh rate and brightness by power source; owl mode | Requires DMS automation to be off for the same function |
| **v0.4 Desktop** | Hardware keys, DMS plugin with quick controls, OSD | |
| **v0.5 Touchpad** | Vibration, click force, edge sliders, force press, dead zone | Separate protocol; own research first |
| **v0.6 Monitoring** | Live graphs, history, suspend drain, experimental power limits | |
| **v1.0 Stable** | Stable interfaces, Fedora RPM and DKMS packages through COPR | |

Feature details are in `feature-parity.md`.

**v0.2 order:** driver read-only, driver writes, daemon, then GUI on the real backend. The driver does not depend on v0.1 and can start earlier.

**Upstream:** once a released kernel covers TM2424 charge limits and modes, `tweakwing-mifs` becomes optional.
