# Proposal: twingctl

Status: Approved 2026-12-29

## Why

The daemon keeps the charge limit, but the only way to use it is `busctl` with long names and raw values. A small command-line client makes it usable before the GUI has a real backend, and is the first real client of the D-Bus API, so problems with the API show up while it is cheap to change.

## What Changes

- Add `twingctl`, a command-line client for `twingd`:

| Command | Action |
|---|---|
| `twingctl status` | Show the limit, the mode and any problem |
| `twingctl set 60` | Set the limit |
| `twingctl full` | Charge to 100% until AC is disconnected |
| `twingctl cancel` | End full charge mode and return to the limit |
| `twingctl retry` | Try a failed restore again |

- Every command that changes something prints the state the daemon confirmed.

Not included:

- `doctor`, also planned for v0.2. It checks drivers and services rather than using the API, and gets its own proposal.
- JSON output, a watch mode, shell completions and a manual page. Added when something needs them.
- Performance modes. The daemon does not have them yet.
- Installation. Packaging is a separate change.

## Capabilities

### New Capabilities

- `command-line`: control of the charge limit from a terminal through the daemon

### Modified Capabilities

None. The daemon and its API do not change.

## Impact

- New crate `crates/twing-cli`, Linux only. It must not break the Windows CI job.
- No new dependencies: `zbus` is already in the workspace, and five commands need no argument parser.
- No privileges: the daemon and Polkit decide what a user may do.
