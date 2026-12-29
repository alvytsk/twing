# Design: twingctl

## Context

`openspec/specs/charge-daemon` defines the API. Three of its properties shape this client:

- A method returns only after the operation has finished, and the property change is sent before the reply (DMN-008). Reading the state after the reply therefore shows the result.
- Errors have names and a readable text (DMN-007).
- The D-Bus activation file starts the daemon on demand once it is installed.

## Goals / Non-Goals

**Goals:** short commands, messages that say what to do next, exit codes that scripts can use.

**Non-Goals:** direct hardware access, a second copy of the charge policy, a stable output format. Scripts should use exit codes or D-Bus.

## Decisions

### One crate, no shared client library yet

The D-Bus calls are a module of `twing-cli`. `docs/architecture.md` plans a `twing-client` crate. It is split out when the GUI becomes the second user, as the constitution asks.

### The daemon decides

`twingctl` checks only that the argument is a whole number from 0 to 255, which is what the API can carry. The daemon decides which levels are valid. For an unsupported level the client adds the list from `SupportedLevels`.

### Output

```
$ twingctl status
Limit: 60%
Mode:  normal

$ twingctl full
Limit: 100%
Mode:  full charge, returns to 60% when AC is disconnected
```

| Daemon state | Mode |
|---|---|
| `limited` | normal |
| `waiting-for-ac` | full charge starts when AC is connected |
| `full-charge` | full charge, returns to N% when AC is disconnected |
| `restoring` | returning to N% |
| `restore-failed` | could not return to N%; run `twingctl retry` |
| `unavailable` | charge limit unavailable |
| Unknown name | the name itself |

`Problem` is added on its own line when it is not empty. A limit of 0 means unavailable and is never printed as 0%. Results go to standard output, errors to standard error. There are no colours. `twingctl --help` prints the commands.

### Exit codes

| Code | Meaning |
|---|---|
| 0 | Done. For `status`: the daemon answered, whatever its state |
| 1 | The daemon refused, failed or could not be reached |
| 2 | Wrong usage; nothing was sent |

### Errors

| Cause | Message says |
|---|---|
| Daemon not installed or not running | `twingd` is not running, and how to check it |
| Not authorized | Only the active local session and root may change the limit. This is what users see over SSH |
| No answer within 10 s | The result is unknown; run `twingctl status` |
| Any other named error | The daemon's text |

A write normally takes about 200 ms, so 10 s means that something is wrong. `twingctl` never repeats a command by itself. A connection that breaks during a change is reported the same way.

## Testing

- Unit tests: arguments, and the text for every state.
- End-to-end tests run the real program against a private bus, set through `DBUS_SYSTEM_BUS_ADDRESS`, with a fake service. No test touches the system bus.
- VM: the existing daemon test uses `twingctl` for part of its steps. This catches differences between the fake service and the real daemon.

### Hardware session, 2026-12-29

TM2424, 65 W charger, battery at 44–45%, release build, ordinary user in the active session, with `twingd` and `twing-mifs` installed temporarily:

| Command | Result |
|---|---|
| `status` | 60%, normal |
| `set 70`, `set 60` | Confirmed, no password asked |
| `set 90` | Refused, with the supported levels |
| `full` | 100%, returns to 60% when AC is disconnected |
| `cancel` | 60%, normal |

After the rollback `xiaomi_mifs` was bound, its service enabled and the limit 60. `retry` and failures other than an unsupported level were tested only in the VM and against the fake service.

## Risks / Trade-offs

- [The fake service differs from the daemon] → The VM test uses both real programs.
- [Scripts parse the text] → Documented as unstable; JSON is added when something needs it.
