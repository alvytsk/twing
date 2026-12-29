# Proposal: GUI on the real backend

Status: Approved 2026-12-29

## Why

The app shows only a simulated laptop. The daemon and its API have been verified on hardware, so the app can now show the real battery and control the real charge limit.

## What Changes

- On Linux, `twing` shows the real laptop by default. `twing --simulate` starts the simulator. Elsewhere only the simulator exists.
- The charge limit and full charge mode come from `twingd`; battery readings and the power source come from UPower. Both report changes by signal, so the app does not poll.
- Without `twingd` the app still shows the battery and says why the limit cannot be changed. It never falls back to simulated data.
- The D-Bus client code moves from `twing-cli` to a new crate, `twing-client`, now that it has a second user.

Not included:

- Charger wattage, performance modes and other values the daemon does not provide yet.
- Installation, a desktop entry and autostart. Until packaging exists, `twingd` runs only in supervised sessions.
- New screens or a new design.

## Capabilities

### New Capabilities

- `desktop-app`: how the app shows and controls the real laptop

### Modified Capabilities

None. The daemon, its API and `twingctl` behave as before.

## Impact

- New crate `crates/twing-client`, Linux only.
- `twing-core`: values that real hardware can lack become optional, and new errors are added. This changes the simulator and the daemon where they use these types.
- In v0.1, SEC-010 forbade D-Bus access in the build and UI-003 required the simulator badge on every screen. From this change on, both apply to simulated mode only.
- No new third-party dependencies. UPower is optional at runtime.
