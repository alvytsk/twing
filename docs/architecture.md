# Architecture

Status: Approved 2026-12-27

## Workspace

```
crates/twing         GPUI binary: window, screens, components, store
        | Command, Refresh        ^ Snapshot, OperationFinished
        v                         |
  simulator (--simulate)   or   laptop: twingd through twing-client, UPower
crates/twing-client  calls, errors and state of the twingd D-Bus interface
crates/twing-cli     twingctl, through twing-client
crates/twing-daemon  twingd: policy, sysfs, Polkit
crates/twing-core    domain types, capabilities, charge policy, simulator
```

`twing-core` has no GPUI dependency and no clock of its own: time enters as input.

| Added in | Crate | Reason |
|---|---|---|
| v0.2, exists | `twing-daemon` (`twingd`) | Policy, sysfs access and privileged writes behind D-Bus |
| v0.2, exists | `twing-cli` (`twingctl`) | Charge limit from a terminal |
| v0.2, exists | `twing-client` | The D-Bus client, shared by `twingctl` and the GUI |
| v0.2, exists | `kernel/twing-mifs` (C, not a crate) | Firmware access with a standard ABI (ADR-0003) |
| v0.3 | Session agent, form to be decided | niri, keys and brightness need the user session |

## Target system

```
GUI, twingctl, DMS plugin
        | D-Bus
twingd (root) ---- policy, persistence, Polkit
        | sysfs
twing-mifs, power_supply, powercap
        | WMI (allowlist)
firmware
```

The session agent handles niri, keys and brightness. It holds no privileges.

## Boundary

The UI and backend exchange messages (ADR-0002):

- `Command`: set charge limit, start or cancel a full charge
- `Snapshot`: complete confirmed state with a revision number
- `OperationFinished`: outcome for one operation ID

The limit is either a complete `ChargeControl` or the reason why there is none. Battery values are optional one by one. The real backend reads the limit from `twingd` and the battery from UPower, follows their signals and never polls. It never replaces missing data with simulated data.

Simulator controls (AC, failure injection, time speed) use a separate `SimCommand`, so they cannot leak into the product API.

## Capabilities

Support, access and evidence are separate questions:

```
Capability
  availability: ReadWrite | ReadOnly | Unsupported | Unavailable | Denied | Failed  (+ reason)
  evidence:     Verified | Unverified
  source:       provider name
```

Only the first three availability values exist so far, and only the simulator reports capabilities. On the real laptop a missing charge limit is described by its reason in the snapshot.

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

The simulator runs in a GPUI background task using executor timers, so tests drive it with the virtual clock. A foreground task receives messages and updates the store. The real backend also runs as a background task; `zbus` brings its own small executor, so no crate needs Tokio.

## Ownership conflicts

Detected from v0.2, resolved by the user:

| Resource | Possible owners |
|---|---|
| MIFS WMI device | `xiaomi_mifs`, `bitland-mifs-wmi`, `twing-mifs` |
| Charge limit | UPower, `xiaomi_mifs` service, TLP, Twing |
| Processor profile (`platform_profile`) | tuned, DMS automation. Twing does not write it (ADR-0005) |
| Firmware performance mode | `xiaomi_mifs` with `xicontrol`, kernel hotkey, Twing |
| Refresh rate | DMS automation, niri config, Twing |
