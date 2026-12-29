# Design: charge daemon

## Context

See `proposal.md` for motivation. `docs/architecture.md` defines the state model and messages, `specs/001-gpui-foundation` the behaviour BAT-004 to BAT-014. Both stay valid; this change gives them a real backend.

Facts this design relies on:

- The limit survived AC changes and sleep on the laptop (`docs/research.md`). After a shutdown the firmware may report 100% while it enforces a lower limit (XiControl; task 1.4 of `add-mifs-driver-writes` is open).
- The driver sends no event when the limit changes. Battery events from the kernel carry the current limit.
- Registering the driver's attribute sends no power supply event.
- UPower lets an active local user set its charge limit without a password and gives others no access.

## Goals / Non-Goals

**Goals:** the limit is right without any client running; no wakeups while nothing happens; an API too narrow to misuse.

**Non-Goals:** a general hardware abstraction, other laptops, a stable public API before v1.0.

## Decisions

### One crate

`twing-daemon` contains sysfs access, events, storage and D-Bus as modules. `docs/architecture.md` plans `twing-hardware` and `twing-client` crates as well. They are split out when `twingctl` or the GUI needs them.

### zbus with its own executor, no Tokio

The daemon waits for a few event sources and makes one blocking write of about 200 ms at a time. `zbus` includes an executor that is enough for this. The write runs on a separate thread, so the state stays readable. A command that arrives while the daemon restores a limit by itself waits for it; a command during another command fails as busy.

### Events instead of polling

| Event | Source | Reaction |
|---|---|---|
| AC or battery change | Kernel `power_supply` events over netlink | Read AC and the limit |
| Resume | logind `PrepareForSleep` | Read AC and the limit |
| Client command | D-Bus | Run the policy |

The netlink socket comes from `rustix`, which needs no `unsafe` code and no C library. UPower offers similar signals, but would make the daemon depend on a second possible owner of the limit.

AC means a supply of type `Mains` with `online` 1. The USB-C supplies have device scope and are ignored.

### Starting

1. Read the remembered state. Read the limit and AC.
2. With a remembered limit, write it once, whatever the firmware reports. The driver skips the write if a level below 100% is already in effect.
3. Without one, adopt the reported limit and write nothing. Until the first confirmed write in this run, a reported 100% counts as unconfirmed, so a request for 100% is still written.
4. If full charge mode was active and AC is gone, restore the limit. If it was still waiting for AC, keep waiting.

The daemon knows the levels of `twing-mifs` only, since the kernel interface cannot list them. If the attribute is missing, read-only or provided by another driver, the daemon keeps running, reports the limit as unavailable with a reason, and looks again at the next event or command.

A disconnect and reconnect while the laptop is off or asleep cannot be seen. Full charge mode then continues until the next disconnect.

### Remembered state

`/var/lib/twing/state.toml` holds a format version, the wanted limit and the full charge phase. It is replaced atomically, after the hardware confirmed a change. A crash in between loses at most the last request, and the older limit is restored.

A damaged or unknown file is renamed, logged, and treated as missing. The daemon does not guess a limit.

### D-Bus API

System bus name `io.github.alvytsk.Twing`, object `/io/github/alvytsk/Twing`, interface `io.github.alvytsk.Twing.Charge1`.

| Member | Meaning |
|---|---|
| `SetLimit(y)` | Set one of the supported levels |
| `StartFullCharge()`, `CancelFullCharge()` | Full charge mode |
| `RetryRestore()` | Try a failed restore again |
| `Limit`, `SupportedLevels` | Confirmed limit; empty levels when unavailable |
| `State` | `unavailable`, `limited`, `waiting-for-ac`, `full-charge`, `restoring`, `restore-failed` |
| `WantedLimit` | The limit that applies outside full charge mode |
| `Problem` | Reason for a failure or a conflict, or empty |

A method returns when the operation has finished, and fails with a named error for each `OpError`. All properties that changed together are sent in one signal, before the reply. This matches `Snapshot` and `OperationFinished` in ADR-0002.

An unsupported level is an error, not rounded: clients choose from `SupportedLevels`.

### Authorization

One Polkit action, `io.github.alvytsk.twing.manage-charging`: allowed for the active local session, denied for others, as in UPower. The caller is identified by its bus name, never by process ID. The check comes before anything else in every method. Reading properties needs no authorization.

### Other owners

- `xiaomi_mifs` bound: our attribute is missing, so the state is `unavailable` and `Problem` names it.
- UPower with its charge limit enabled: `Problem` reports the conflict. The daemon does not change UPower.
- Someone else writes a level below 100%: it is accepted as the new wanted limit (BAT-011).
- Someone else writes 100%: it is treated as a lost limit and restored once per observation (BAT-014). This is a known consequence of not being able to tell it from firmware behaviour.

### Service

Runs as root because the attribute is writable by root only, but without capabilities, with a read-only file system except its state directory, and with only Unix and netlink sockets. A private network is not possible with kernel events. Stopping the service leaves the limit in place.

## Feasibility (task 1.1, 2026-12-29)

A throwaway program with `zbus` 6.9 and `rustix` 1.1, without `unsafe`, Tokio or polling:

- A thread blocked on the netlink socket receives kernel power events. Checked in the VM with the driver and a requested battery event, which carried `POWER_SUPPLY_CHARGE_CONTROL_END_THRESHOLD`.
- `zbus` served a property and gave the caller's bus name.
- Idle for 40 s on the laptop: no measurable CPU time and 4 context switches, including the measurement itself.

Kernel events contain the battery's serial number, so the daemon must not log them (SEC-006).

## Testing

- `twing-core`: unit and property tests for starting from a remembered state.
- Daemon: a temporary directory in place of sysfs, a private bus, and a fake Polkit service. No test touches the system bus or real hardware.
- VM: the daemon with the driver and the fake firmware from `kernel/twing-mifs/test/vm`.
- Laptop: supervised session with the driver loaded by hand.

## Service files and VM (tasks 4.1 and 4.3, 2026-12-29)

`systemd-analyze security` gives the unit 1.4 (lower is better; UPower has 2.4). What remains: it runs as root, uses Unix and netlink sockets in the host's network namespace, and `/sys` is not read-only.

`crates/twing-daemon/vm/run.sh` runs the service with the real systemd, D-Bus, Polkit and logind, the real driver and the fake firmware. This is **not** hardware verification. It covers boot with a remembered limit while the firmware reports 100%, authorization, the travel flow, restarts, a failed restore, a limit lost during sleep, and a missing driver.

- Sleep only freezes processes there, because the shared `/usr` does not survive suspending devices.
- Polkit allows programs that run inside the active session. Another process of the same user outside the session was denied.

## Security review (task 4.2, 2026-12-29)

Reviewed: the daemon source, unit, D-Bus policy and Polkit action, by their author (Claude). An independent review is still advisable before packaging.

| Topic | Result |
|---|---|
| Authorization | First step of all four methods; denied if Polkit fails or the caller has no name. Tested for each method |
| Caller identity | Unique bus name, set by the bus and never reused |
| Input | One byte, checked against the known levels. No paths or text from clients |
| Bus name | Only root can own it |
| Kernel events | Only root can send them; the content only triggers a new reading and is never logged |
| Fake sleep or UPower messages | Can only trigger a new reading or a warning |
| State file | Private directory, replaced atomically, strict format, damaged files ignored |
| Privileges | No capabilities, no devices, system calls restricted |

Accepted risks:

- An authorized user can change the limit in a loop. Every change is a firmware write, and its effect on wear is unknown. The kernel driver and `xiaomi_mifs` have the same property.
- Any program in the active session can change the limit without a password, as decided.

## Hardware session (tasks 5.1 to 5.3, 2026-12-29)

Release `twingd` on the TM2424 with `twing-mifs` loaded by hand and a 65 W charger. "Limit" is what the driver read back from the firmware; charging up to the limit was not observed.

| Step | Result |
|---|---|
| First start | Adopted 60%, the limit already set |
| Set 70, then 60, as the ordinary user | Applied without a password |
| Set 90 | Refused, limit unchanged |
| Full charge, then unplug | 100%, then 60% restored by the daemon |
| Suspend for 1 min 48 s on battery | 60% after resume |
| Restart of the service | Remembered 60% applied |
| Idle for 10 minutes | 10 ms of CPU, see `docs/performance.md` |
| Rollback | `xiaomi_mifs` bound, its service enabled, limit 60%, mode Auto before the driver swap, no daemon files left |

No kernel warnings from the driver and no daemon errors. Not covered: a reboot with the service installed, a limit lost during sleep, and reaching 100% in full charge mode.

## Risks / Trade-offs

- [A bug in a root service] → No client-supplied paths or raw values, no capabilities, security review before the hardware session.
- [Two daemons fight over the limit] → One restore per observation, no retry loop, conflict shown in `Problem`.
- [The driver loads after the daemon] → Found at the next power event or command, not immediately. Boot order is settled in packaging.
- [The API must change for `twingctl` or the GUI] → The interface name carries a version, and nothing outside this repository uses it.

## Settled by the maintainer (2026-12-29)

1. **Password:** none for the active local user, as in UPower.
2. **First start:** adopt the limit already set.
3. **Reboot during full charge mode:** continue it if AC is connected.
