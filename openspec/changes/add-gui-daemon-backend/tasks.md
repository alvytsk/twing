# Tasks

Do not start until `proposal.md` is marked **Approved**. Tasks marked **[approval]** change modules, services or firmware settings on the laptop and need the maintainer's approval in that session.

## 1. Shared client

- [ ] 1.1 Move the client from `twing-cli` to `twing-client`; verify the `twingctl` tests pass unchanged
- [ ] 1.2 Move the private bus helper to a `test-support` feature; verify it is not part of normal builds
- [ ] 1.3 Write failing tests for following the daemon: changes, leaving and returning, then implement it (APP-005)

## 2. Domain types

- [ ] 2.1 Make the limit and battery values optional and add the new errors; verify that simulator and daemon tests pass and the VM test still passes
- [ ] 2.2 Write failing view tests for every missing value and reason, then implement them (APP-003)

## 3. Real backend

- [ ] 3.1 Read the battery and power source from a fake UPower; verify device selection, missing values and signals (APP-002)
- [ ] 3.2 Send commands to a fake daemon; verify order of snapshot and result, refusal, denial and no answer (APP-004)
- [ ] 3.3 Verify that a hidden window ignores battery updates and catches up (APP-006)
- [ ] 3.4 Add `--simulate`; verify that badge and panel exist only there, and that the Windows job passes (APP-001)

## 4. Verification

- [ ] 4.1 Run the app on the laptop without `twingd`; verify battery values against UPower and the reason for the missing limit (APP-002, APP-003)
- [ ] 4.2 **[approval]** Supervised session with `twingd`: change the limit, full charge, unplug, change with `twingctl`, stop the daemon; then roll back (APP-004, APP-005)
- [ ] 4.3 Measure idle CPU and wakeups on battery; record them in `docs/performance.md` (APP-006)
- [ ] 4.4 Update `docs/architecture.md` and `README.md`; verify they match the code
