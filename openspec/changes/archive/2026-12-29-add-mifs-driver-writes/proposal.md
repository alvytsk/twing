# Proposal: charge limit writes

Status: Approved 2026-12-28

## Why

The read-only driver confirmed the protocol on TM2424, and the firmware enforces the limit it reports. Setting the limit still needs `xiaomi_mifs`, whose device node gives every user raw firmware access.

## What Changes

- Make `charge_control_end_threshold` writable by root, for the levels 40, 50, 60, 70, 80 and 100%.
- Add one firmware write to the allowlist: the charge limit. Everything else stays read-only.
- Skip redundant writes and verify every change by reading it back.

Not included:

- **Performance modes.** They move to a later change, `add-mifs-driver-modes`. A second `platform_profile` handler would let `tuned` change firmware modes, and Quiet and Turbo fall back to Auto on battery. Both need their own design.
- **Restoring the limit in the driver (DRV-006).** The daemon does this; see `design.md`.
- Installation, automatic loading and boot ownership. These belong to packaging.
- Daemon, CLI or GUI integration.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `mifs-driver`: the charge limit becomes writable; the command allowlist gains one write

## Impact

- `kernel/twing-mifs/`: `protocol.h`, `twing-mifs.c`, tests and README. No Rust changes.
- UPower may start offering a charge limit once the attribute is writable, and becomes a second possible owner.
- Requires `add-mifs-driver-readonly` to be archived first, so that its requirements can be modified.
