# Design: GUI on the real backend

## Context

The store already talks to a backend through channels: requests go in, snapshots and results come out (ADR-0002). The simulator is one such backend. This change adds a second one and keeps the boundary.

The simulator always knows everything. Real hardware does not: the daemon can be missing, the battery reports no cycle count (`cycle_count` is -1 on TM2424), and UPower may be absent.

## Goals / Non-Goals

**Goals:** real values, honest gaps, no polling, the same screens for both backends.

**Non-Goals:** writing hardware from the app, reading sysfs from the app, a general backend trait.

## Decisions

### Two sources

| Data | Source | Why |
|---|---|---|
| Limit, mode, supported levels, problem | `twingd` | It owns the policy |
| Charge, status, power, energy, cycles, power source | UPower | Standard on desktops, sends signals, already reads the battery |

Alternatives:

- Battery readings through `twingd`: it would wake at every battery update, against DMN-011, and the app would show nothing without it.
- Reading sysfs in the app: the kernel does not signal every change of charge or power, so this needs polling.

The laptop battery is the first UPower device of type battery with `PowerSupply` set. This leaves out mice and headsets.

### Real by default, never mixed

`--simulate` selects the simulator with its badge, its panel and `Ctrl+J`. Without it, none of these exist. A failure of the real backend is shown as a failure; simulated values never replace it (HW-003).

### Missing values

`Snapshot` gets an optional limit with a reason when it is missing, optional battery values, and an unknown charge status. Views show "Not available", never zero (UI-009). Parts that do not depend on the missing value keep working.

The failed-restore state and the daemon's `Problem` carry the daemon's text. Errors gain "not authorized", "unavailable" and "no answer".

### Following the daemon

- At start the app reads the state once. This starts the daemon if it is installed.
- On a property change it reads all properties again in one call, so that they belong together.
- If the daemon leaves the bus, the limit becomes unavailable. The app does not call it again until it is back or the user presses Retry; otherwise the app would restart a daemon the administrator has stopped.
- After a command the app reads the state, publishes the snapshot and only then reports the result, as the store expects.
- No answer within 10 s means an unknown result. The app says so, reads the state again and never repeats the command.

### Hidden window

Battery updates are ignored while the window is hidden and read once when it is shown (PERF-011). Daemon changes are rare and always followed.

### `twing-client`

It contains the calls, errors and state now in `twing-cli/src/client.rs`, plus following changes. `twingctl` uses it without a change in behaviour. The UPower code stays in the app, its only user.

The daemon and `twingctl` tests each start their own private bus. The app would be the third, so the helper moves to a `test-support` feature of `twing-client`.

### Smaller points

- The "Unverified" badge and the fan speed row come from the simulator's scenario. The real backend reports neither, and an empty "Not supported" section is hidden.
- The daemon's `Problem` is shown as a warning when the limit still works, for example when UPower also controls it.

## Testing

- The existing view and store tests keep running on the simulator.
- Backend tests use a private bus with a fake daemon and a fake UPower: missing services, restarts, signals, refusals, no answer.
- `twingctl` tests pass unchanged, except for the shared bus helper.
- VM: not extended. It has no graphical session, and `twingctl` already covers the client crate there.
- Laptop: a supervised session with the real daemon, and one run without it. Idle cost is measured as in `docs/performance.md`.

## Risks / Trade-offs

- [UPower updates the battery only every 30 s to 2 min] → Acceptable for these screens. Live graphs in v0.6 need another source.
- [Until packaging exists, most runs show an unavailable limit] → The message says that `twingd` is not running.
- [Changing `twing-core` types affects the daemon] → Its tests and the VM test run again.
