# Feature parity with XiControl

Reference: [XiControl](https://github.com/Oksion/XiControl) at `db8168b` (2026-12-04). The goal is equivalent function on Linux, not an identical interface.

| Feature | Linux path | Version |
|---|---|---|
| Charge limit 40 to 80% and 100% | Our driver | v0.2 |
| Reapply the limit after sleep and AC changes | Our driver, with the daemon as a check | v0.2 |
| Travel charge | Daemon policy | v0.2 |
| Modes: Eco, Quiet, Auto, Turbo, Full speed | Our driver, `platform_profile` | v0.2 |
| Charger wattage and weak charger warning | Our driver, read-only | v0.2 |
| Battery health | `power_supply` | v0.2 |
| Separate modes on AC and battery | Daemon; DMS automation must be off | v0.3 |
| Refresh rate by power source, hold rate | niri IPC, session agent | v0.3 |
| Brightness memory and OLED brightness cap | `backlight` through logind | v0.3 |
| Owl mode (stay awake) | logind inhibitor | v0.3 |
| Mi, AI, Settings and Projection keys; click, double click, hold | `redmi-wmi` input events, session agent | v0.4 |
| OSD | DMS notifications or plugin | v0.4 |
| Quick panel, tray indicator | DMS plugin | v0.4 |
| Touchpad vibration, click force, haptic pulse | HID vendor channel; transport to be decided | v0.5 |
| Edge sliders, force press, bottom dead zone | HID input and a virtual touchpad | v0.5 |
| Touchpad and touchscreen on/off | niri config or kernel `inhibited` attribute | v0.5 |
| Monitor: power, CPU, GPU, NPU, RAM, temperature | hwmon, RAPL, `xe`, `/proc` | v0.6 |

## Beyond XiControl

CPU power limits. XiControl cannot set them without a Windows driver. Linux exposes standard powercap limits that root can write on this laptop. Whether firmware honours them is unverified. Experimental, v0.6 or later.

## Not planned

| Feature | Reason |
|---|---|
| Auto-brightness | No light sensor is visible to Linux on this laptop |
| Fan speed, fan control, keyboard backlight level | TM2424 firmware rejects these commands |
| Xiaomi driver and BIOS checks | Windows packages; use fwupd where supported |
| HTTP API and webhook | Outside the brief; reconsider on request |
| Software charge reminder | Only for models without a hardware limit |
