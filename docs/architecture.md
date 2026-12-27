# Architecture

Status: Approved 2026-12-27

## v0.1 workspace

```
crates/tweakwing       GPUI binary: window, screens, components, store
        | Command                 ^ Snapshot, OperationFinished
        v                         |
crates/tweakwing-core  domain types, capabilities, charge policy, simulator
```

`tweakwing-core` has no GPUI dependency and no clock of its own: time enters as input.

| Added in | Crate | Reason |
|---|---|---|
| v0.2 | `tweakwing-hardware`, `tweakwing-cli` (`tweakwingctl`) | Real sysfs discovery and a second front end |
| v0.2 | `tweakwing-daemon` (`tweakwingd`), `tweakwing-client` | Privileged writes over D-Bus |
| v0.2 | `kernel/tweakwing-mifs` (C, not a crate) | Firmware access with a standard ABI (ADR-0003) |
| v0.3 | Session agent, form to be decided | niri, keys and brightness need the user session |

## Target system

```
GUI, tweakwingctl, DMS plugin
        | D-Bus
tweakwingd (root) ---- policy, persistence, Polkit
        | sysfs
tweakwing-mifs, power_supply, platform_profile, powercap
        | WMI (allowlist)
firmware
```

The session agent handles niri, keys and brightness. It holds no privileges.

## Boundary

The UI and backend exchange messages (ADR-0002):

- `Command`: set charge limit, start or cancel a full charge
- `Snapshot`: complete confirmed state with a revision number
- `OperationFinished`: outcome for one operation ID

Simulator controls (AC, failure injection, time speed) use a separate `SimCommand`, so they cannot leak into the product API.

## Capabilities

Support, access and evidence are separate questions:

```
Capability
  availability: ReadWrite | ReadOnly | Unsupported | Unavailable | Denied | Failed  (+ reason)
  evidence:     Verified | Unverified
  source:       provider name
```

v0.1 implements only the first three availability values. The others arrive with real hardware.

## State ownership in the UI

| State | Owner |
|---|---|
| Confirmed hardware state | `Entity<HardwareStore>`, latest `Snapshot` |
| Pending operations and last errors | `HardwareStore` |
| Selected screen, focus, open panels | The view |
| Labels, percentages, colours | Computed during render, never stored |

Views use `cx.observe` on the store. The store calls `cx.notify()` only when visible state changes.

An operation goes `Pending -> Confirmed | Failed`. While pending, the UI keeps the confirmed value and marks the requested one. A snapshot older than the current revision is ignored.

## Charge policy

```
Limited(L) --start--> TopUp{restore: L} --AC removed--> Restoring --> Limited(L)
                          |                                 |
                          | cancel --> Restoring            +-- error --> RestoreFailed --retry--> Restoring
                          +-- changed externally to another level --> Limited(new)
```

- Started on battery, top-up waits for AC, then ends at the next disconnect.
- The policy runs beside the backend, never in a view. Closing the window must not affect it once the daemon exists.
- XiControl reports that firmware drops the limit to 100% after sleep and AC changes. An unexpected 100% is therefore treated as a lost limit and the requested level is reapplied. Only other levels count as an external change.
- From v0.2 the intent is persisted. On start and resume the daemon compares it with hardware and restores the limit if AC is gone.

## Async execution

The simulator runs in a GPUI background task using executor timers, so tests drive it with the virtual clock. A foreground task receives messages and updates the store. v0.1 needs no Tokio; the daemon runtime is decided in v0.2.

## Ownership conflicts

Detected from v0.2, resolved by the user:

| Resource | Possible owners |
|---|---|
| MIFS WMI device | `xiaomi_mifs`, `bitland-mifs-wmi`, `tweakwing-mifs` |
| Charge limit | UPower, `xiaomi_mifs` service, TLP, Tweakwing |
| Power profile | tuned, DMS automation, kernel hotkey, Tweakwing |
| Refresh rate | DMS automation, niri config, Tweakwing |
