# Constitution

Status: Approved 2026-12-27

Rules for every milestone. Changing one requires an ADR.

## Hardware safety

- **SEC-001** Userspace writes hardware only through kernel or D-Bus interfaces. Only our kernel driver talks to firmware, using an allowlist of commands with known meaning. No EC access, no raw passthrough, no writes to unknown functions.
- **SEC-002** Every write validates the value, checks capability and authorization, reads the current value, skips redundant writes, applies, reads back, and reports typed errors.
- **SEC-003** Privileged APIs are narrow and typed. Clients never supply paths, commands or register addresses.
- **SEC-004** The GUI never needs root. The daemon never depends on GPUI or a graphical session.
- **SEC-005** Tweakwing never silently competes with another power manager. It detects, reports, and lets the user choose the owner.
- **SEC-006** Reports omit serial numbers, account data and home paths by default.

## Truthfulness

- **HW-001** Capabilities are discovered at runtime, never inferred from the model name.
- **HW-002** Requested state is never displayed as applied before the backend confirms it.
- **HW-003** Simulated hardware is always visibly labelled.
- **HW-004** Mock-only testing is never described as hardware verification.

## Efficiency

- **PERF-001** No rendering, polling or animation while nothing changes.
- **PERF-002** No blocking work on the GPUI foreground thread.
- **PERF-003** Budgets are set from measurements, not guesses.

## Process

- Each milestone needs an approved spec and plan before code.
- Behaviour is developed test-first. Requirements trace to tasks and tests.
- Add a crate, trait or component only when something needs it now.
