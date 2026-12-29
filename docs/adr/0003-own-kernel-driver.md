# ADR-0003: Our own kernel driver with a standard ABI

Status: Accepted 2026-12-27. Changed for performance modes by [ADR-0005](0005-separate-performance-modes.md).

**Context.** The maintainer wants full control of the laptop. On TM2424, charge limits and firmware performance modes are reachable only through the MIFS WMI method, which needs a kernel driver on Linux. Upstream charge limit support is still a proposed patch.

**Decision.** Ship a small out-of-tree driver, `twing-mifs`, through DKMS:

- C, GPL-2.0-only, in `kernel/twing-mifs/`
- Binds only the MIFS control GUID, only on DMI board TM2424
- Exposes `charge_control_end_threshold`, the same ABI upstream uses. Performance modes have their own files (ADR-0005)
- Accepts only an allowlist of known commands; no raw device node
- Leaves hotkey events to the in-tree `redmi-wmi` driver

**Consequences.**

- UPower and DMS can show the charge limit without knowing about Twing.
- When upstream support is complete, users can drop our module and keep the charge limit. Upstream has three profiles for this laptop, not five modes.
- It must replace `xiaomi_mifs`, and `bitland-mifs-wmi` must not bind the same device.
- We maintain it across kernel updates. A driver bug can crash the kernel, so changes need review and staged hardware tests.
- From the kernel release that merges `redmi-wmi` into `bitland-mifs-wmi`, hotkeys need a new arrangement.

**Alternatives.** Keep `xiaomi_mifs`: exposes raw firmware access to every user. Use `acpi_call`: the same problem. Backport the upstream driver with the proposed patch: viable fallback, but includes many models we cannot test.
