# Proposal: charge daemon

Status: Approved 2026-12-29

## Why

The driver can set the charge limit, but only root can write it, and nothing remembers the user's choice. The primary use case needs more: keep a limit, charge fully before travel, and return to the limit after unplugging, even with no application open.

## What Changes

- Add `twingd`, a system service that owns the charge limit and runs the charge policy from `twing-core`.
- Offer a small D-Bus API: set the limit, start or cancel a full charge, retry a failed restore, and read the state.
- Authorize every change through Polkit. An active local user needs no password.
- Remember the wanted limit and full charge mode across restarts and reboots.
- React to kernel and logind events. No polling.

Not included:

- `twingctl`, the GUI on the real backend, and a DMS widget. Each is a later change. `busctl` is enough to test this one.
- Performance modes, adapter watts and battery details.
- Installation, DKMS, automatic loading, and removal of `xiaomi_mifs` and its service.
- Settings per user. The limit belongs to the laptop.

## Capabilities

### New Capabilities

- `charge-daemon`: persistent ownership of the charge limit, full charge mode, and an authorized D-Bus API

### Modified Capabilities

None.

## Impact

- New crate `crates/twing-daemon`, Linux only. It must not break the Windows CI job.
- `twing-core`: the charge policy must start from a remembered state and treat the first reported limit as unconfirmed.
- New dependencies: `zbus`, `serde`, `toml` and `rustix`. These are a new class (D-Bus, persistence, sockets), so approving this proposal approves them.
- Needs the writable driver from `add-mifs-driver-writes`.
- A root service with an API for ordinary users: a security review is part of the tasks.
