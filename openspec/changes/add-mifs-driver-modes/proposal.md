# Proposal: performance modes in the driver

Status: Approved 2026-12-29

## Why

The firmware has five performance modes. On Linux they can be changed only through `xiaomi_mifs`, whose device node gives every user raw firmware access. Modes are the largest missing part of daily use without XiControl.

## What Changes

- Root can read and set the mode through a new file of the driver, `performance_mode`: Eco, Quiet, Auto, Turbo and Full speed.
- Add one firmware write to the allowlist: the performance mode, with these five codes only.
- Verify every change by reading it back. A mode the firmware refuses, for example on battery, is an error.
- **The driver does not register a `platform_profile`.** This changes ADR-0003 and needs ADR-0005; see `design.md`.

Not included:

- The daemon, `twingctl` and the app. They follow in the next change, which also decides what is remembered and what happens after unplugging.
- Switching modes by power source (v0.3) and the hardware key (v0.4).
- Installation and automatic loading.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `mifs-driver`: the performance mode becomes writable; the command allowlist gains one write

## Impact

- `kernel/twing-mifs/`: `protocol.h`, `twing-mifs.c`, tests and README. No Rust changes.
- `tuned`, its power profiles and the DMS profile switch keep working as they do now, and do not change the firmware mode.
- Requires `add-mifs-driver-writes` to be archived first. Its open task 1.4, the shutdown test, does not affect the driver and moves to this change.
