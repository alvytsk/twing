# ADR-0003: Our own kernel driver with a standard ABI

Status: Accepted 2026-12-27

**Context.** The maintainer wants full control of the laptop. On TM2424, charge limits and firmware performance modes are reachable only through the MIFS WMI method, which needs a kernel driver on Linux. Upstream charge limit support is still a proposed patch.

**Decision.** Ship a small out-of-tree driver, `tweakwing-mifs`, through DKMS:

- C, GPL-2.0-only, in `kernel/tweakwing-mifs/`
- Binds only the MIFS control GUID, only on DMI board TM2424
- Exposes `charge_control_end_threshold` and `platform_profile`, the same ABI upstream uses
- Accepts only an allowlist of known commands; no raw device node
- Leaves hotkey events to the in-tree `redmi-wmi` driver

**Consequences.**

- UPower, tuned and DMS work with it without knowing about Tweakwing.
- When upstream support is complete, users can drop our module and userspace keeps working.
- It must replace `xiaomi_mifs`, and `bitland-mifs-wmi` must not bind the same device.
- We maintain it across kernel updates. A driver bug can crash the kernel, so changes need review and staged hardware tests.
- From the kernel release that merges `redmi-wmi` into `bitland-mifs-wmi`, hotkeys need a new arrangement.

**Alternatives.** Keep `xiaomi_mifs`: exposes raw firmware access to every user. Use `acpi_call`: the same problem. Backport the upstream driver with the proposed patch: viable fallback, but includes many models we cannot test.
