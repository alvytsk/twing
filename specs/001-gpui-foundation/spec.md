# 001: GPUI Foundation

Status: Approved 2026-12-27

## Problem

We need a working GPUI application that proves the state model, design system and charge policy before any real hardware is involved.

## Goals

- A polished, keyboard-usable app with Overview and Battery screens
- Deterministic simulated hardware, including failures
- The complete temporary full charge flow

## Non-goals

Real hardware access, daemon, D-Bus, Polkit, CLI, persistence, charts, history, tray, packaging, light theme.

## User stories

1. As a user I see battery, power source and charge limit at a glance.
2. As a user I set a charge limit and can tell requested from applied.
3. As a user I charge fully before travel and get my limit back after unplugging.
4. As a developer I reproduce charging, unplugging and failures on demand.

## Requirements

### Application and UI

- **UI-001** The app opens one window on Wayland and Windows; closing it exits the process.
- **UI-002** The sidebar navigates between Overview and Battery.
- **UI-003** A "Simulated hardware" badge is visible on every screen.
- **UI-004** Every action is reachable by keyboard with visible focus. `Ctrl+1` and `Ctrl+2` select screens; `Ctrl+Q` quits.
- **UI-005** Interactive elements expose an AccessKit role, name and state.
- **UI-006** Layout remains usable from 480 × 480 logical pixels and at scale 1.7.
- **UI-007** Overview shows charge, status, power source, power draw, limit and full charge mode.
- **UI-008** Battery adds health, capacities, cycle count, limit control and full charge control.
- **UI-009** Missing values read "Not available", never zero.

### Battery behaviour

- **BAT-001** The limit control offers only levels reported by the backend.
- **BAT-002** A limit change stays pending until confirmed. The confirmed value remains visible meanwhile.
- **BAT-003** A failed change keeps the confirmed value and shows the reason and a retry.
- **BAT-004** Setting the current value performs no write.
- **BAT-005** Only one limit operation runs at a time; controls are disabled while it is pending.
- **BAT-006** Full charge mode sets the limit to 100% and remembers the previous limit.
- **BAT-007** Disconnecting AC during full charge mode restores the remembered limit.
- **BAT-008** Started on battery, the mode waits for AC and ends at the next disconnect.
- **BAT-009** Cancelling the mode restores the remembered limit.
- **BAT-010** A failed restore is shown with a retry, and the remembered limit is kept.
- **BAT-011** An external change to a level below 100% ends the mode and is accepted as the new limit.
- **BAT-012** If the limit is already 100%, the mode is unavailable and says why.
- **BAT-013** Health above 100% is displayed as measured.
- **BAT-014** Outside full charge mode, an unexpected drop to 100% is treated as a lost limit and the requested level is reapplied.

### Simulator

- **SIM-001** The same initial state and inputs always give the same snapshots.
- **SIM-002** Charging stops at the limit. A battery above the limit on AC does not charge.
- **SIM-003** Controls: connect or disconnect AC, fail the next write, change the limit externally, make the firmware drop the limit, time speed 1× or 60×.
- **SIM-004** The controls are in a separate, clearly labelled panel.
- **SIM-006** The simulated levels match TM2424: 40, 50, 60, 70, 80 and 100%.
- **SIM-005** The default scenario includes unsupported (fan speed), read-only (cycle count without data) and unverified (charge limit) capabilities.

### Quality

- **PERF-010** No periodic redraw while the simulator is paused or its visible values are unchanged.
- **PERF-011** The simulator tick stops while the window is hidden and catches up when it is shown.
- **PERF-012** Startup time, memory, idle CPU and wakeups are measured and recorded with the method.
- **SEC-010** The build contains no code that opens `/sys`, `/dev` or D-Bus for hardware access.

## Data model

```
Snapshot    { revision, battery, power_source, charge_limit, policy, capabilities }
Battery     { percent, status, power_mw?, energy_now, energy_full, energy_design, cycles? }
Status      Charging | Discharging | NotCharging | Full | Unknown
ChargeLimit { current, supported_levels }
Policy      Limited | TopUp { restore, phase: WaitingForAc | Active } | Restoring { target } | RestoreFailed { target, error }
Command     SetLimit(level) | StartTopUp | CancelTopUp | RetryRestore
OpError     InvalidValue | Unsupported | Denied | Busy | WriteFailed | VerifyMismatch
```

Units are integers: mW, mWh and whole percent. State transitions are in `docs/architecture.md`.

## Failure scenarios

| Scenario | Expected result |
|---|---|
| Limit write fails | BAT-003 |
| Read-back differs from the request | `VerifyMismatch`; the actual value is shown |
| Restore fails after unplugging | BAT-010 |
| AC toggled quickly during restore | One final state, limit restored |
| Backend task stops | Controls disabled; "Backend unavailable" shown |

## Acceptance criteria

1. **Limit:** from 80%, choosing 60% shows pending, then 60% confirmed.
2. **Failure:** with "fail next write" on, choosing 60% keeps 80%, shows an error, and retry succeeds.
3. **Travel:** at 80% on AC, start full charge; the battery reaches 100%; after unplugging, the limit is 80% again.
4. **External change:** during full charge, an external change to 70% ends the mode with a 70% limit.
5. **Lost limit:** at 80%, when the firmware drops the limit, it returns to 80% without user action.
6. **Keyboard:** criteria 1 to 3 can be completed without a pointer.
7. **Capabilities:** fan speed is shown as unsupported with a reason.
8. **Checks:** formatting, clippy and tests pass on Linux; build and tests pass on Windows CI.

## Verification

| Layer | Method |
|---|---|
| Policy, simulator | Unit and property tests in `tweakwing-core` |
| Store, views, keyboard | GPUI tests with the virtual clock |
| Appearance, scaling | Manual check on niri at scale 1.7 |
| Screen reader | Manual check with Orca |
| Performance | Documented measurement on the reference laptop |

## Open questions

- License: see ADR-0004. Needed before publishing.
