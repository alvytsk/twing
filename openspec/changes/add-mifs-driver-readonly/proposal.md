# Proposal: read-only MIFS driver

Status: Approved 2026-12-27

## Why

TM2424 charge limits and performance modes have no safe Linux interface in released kernels. Before Tweakwing writes to firmware, we need to confirm the protocol on the laptop and observe what the firmware does to the limit and mode by itself. A driver that can only read lets us do that at low risk.

This is the first half of `specs/002-mifs-driver`. A later change, `add-mifs-driver-writes`, covers the rest.

## What Changes

- Add `kernel/tweakwing-mifs`, an out-of-tree GPL-2.0-only module for board TM2424 (ADR-0003, ADR-0004).
- Allow three firmware reads: performance mode, charge limit code, adapter watts. The module contains no write operation.
- Report the charge limit through the standard `charge_control_end_threshold` battery attribute, read-only.
- Report the raw mode, raw limit code and adapter watts through root-only debugfs files. These are temporary diagnostics, not a stable interface.
- Record what happens to the limit across suspend and AC changes, and to the mode on battery.

Not included:

- Any firmware write, `platform_profile`, or restoring the limit
- DKMS packaging, installation or automatic loading
- Permanent removal of `xiaomi_mifs`, its service or its udev rules
- Daemon, CLI or GUI integration

## Capabilities

### New Capabilities

- `mifs-driver`: safe kernel access to the TM2424 MIFS firmware interface: device gating, command allowlist and reported values

### Modified Capabilities

None.

## Impact

- New code in `kernel/tweakwing-mifs/`; no Rust crate changes.
- Needs `kernel-devel` for the running kernel, plus `sparse` and `checkpatch` for checks.
- `xiaomi_mifs` holds the same WMI device, so it must be unloaded during each test session. `xicontrol` and its DMS widget do not work until it is restored.
- `docs/research.md` gains the hardware observations, which are inputs to `add-mifs-driver-writes`.
