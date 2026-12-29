# Tasks

Do not start until `proposal.md` is marked **Approved**. Tasks marked **[approval]** change modules, services or firmware settings on the laptop and need the maintainer's approval in that session. Behaviour starts with failing tests.

## 1. Feasibility

- [x] 1.1 Receive kernel power events through `rustix` without `unsafe`, and serve a property with `zbus` without Tokio; verify an idle test program has no wakeups. Stop for a decision if either fails (DMN-011)

## 2. Policy

- [x] 2.1 Let the policy start from a remembered limit and mode; verify unit tests for each starting case (DMN-001 to DMN-004)
- [x] 2.2 Treat the reported limit as unconfirmed until the first write; verify that 100 is written when 100 is reported (DMN-001)
- [x] 2.3 Extend the property test with restarts at any point; verify the policy always settles at the limit it promises (DMN-003)

## 3. Daemon

- [ ] 3.1 Create the crate; verify the Windows job still builds the workspace
- [x] 3.2 Read and write the limit and AC under a configurable root; verify with a temporary directory, including missing and unreadable files (DMN-008, DMN-009)
- [x] 3.3 Store the state atomically; verify first start, damaged file, unknown version and an interrupted write (DMN-001 to DMN-003)
- [x] 3.4 Connect power and sleep events to the policy; verify unplugging, resume, a lost limit and an external change (DMN-004, DMN-005)
- [x] 3.5 Add the D-Bus interface; verify results, errors, signal order and the busy case on a private bus (DMN-007, DMN-008)
- [x] 3.6 Add Polkit; verify allowed, denied and unreachable with a fake service (DMN-006)
- [x] 3.7 Report missing drivers and conflicts (DMN-009, DMN-010)

## 4. Service

- [ ] 4.1 Write the systemd unit, D-Bus policy and Polkit action; verify with their own checkers and record the `systemd-analyze security` result (DMN-012)
- [ ] 4.2 Security review of the daemon and its files; verify every finding is fixed or recorded
- [ ] 4.3 Run daemon, driver and fake firmware together in the VM; verify travel, restart, reboot and a failed restore

## 5. Hardware session

- [ ] 5.1 **[approval]** Run the daemon with the driver loaded by hand; verify a limit change, the travel flow, resume, and a restart of the daemon
- [ ] 5.2 Measure idle CPU time and wakeups over 10 minutes; verify the result is recorded in `docs/performance.md` (DMN-011)
- [ ] 5.3 **[approval]** Roll back; verify the original driver, service, limit and mode
