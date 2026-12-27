# Tasks

Do not start until `proposal.md` is marked **Approved**. Tasks marked **[approval]** change modules or services on the laptop and need the maintainer's approval in that session.

## 1. Protocol

- [x] 1.1 Create `kernel/tweakwing-mifs/` with a Makefile, license headers and a host test target; verify `make test` runs an empty test program
- [x] 1.2 Write failing tests for the three requests, then implement them; verify tests check all 32 bytes and that no request contains `0xFB` (DRV-002)
- [x] 1.3 Write failing tests for reply checks, then implement them; verify valid, `0xE0`, wrong echo, short and all-zero replies (DRV-001, DRV-016)
- [x] 1.4 Write failing tests for limit codes, then implement the mapping; verify all 256 codes, with only the six known codes giving a percentage (DRV-012, DRV-013)

## 2. Driver core

- [x] 2.1 Implement the WMI driver with DMI and mode-read gating and one serialized read function; verify it builds without warnings against the running kernel and `modinfo` shows no `wmi:` alias (DRV-001, DRV-008)
- [x] 2.2 Add the root-only debugfs files; verify by review that they have mode 0400, no write handler, and are removed on every exit path (DRV-010, DRV-011, DRV-014)

## 3. Charge limit attribute

- [x] 3.1 Check in the 7.3 kernel source how property errors affect battery events and how extensions without a setter handle writes; verify the findings are recorded in `design.md`, and stop for a decision if they contradict it
- [x] 3.2 Add the battery extension; verify the build is clean and review confirms no setter and `ENODATA` on every failure (DRV-010, DRV-012, DRV-013, DRV-016)

## 4. Review before loading

- [x] 4.1 Run `sparse` and `checkpatch`; verify there are no unexplained findings
- [x] 4.2 Review the full module for locking, lifetimes, error paths and licensing; verify `0xFB` and `platform_profile` do not appear in the module source (DRV-002, DRV-015)
- [x] 4.3 Write `kernel/tweakwing-mifs/README.md` with build, session and rollback steps; verify the maintainer has read the rollback before the first load
- [ ] 4.4 Load the module in a VM with kernel debug options, where possible; verify it does not attach and logs no warnings, or record why this was skipped (DRV-001)

## 5. Hardware session

- [ ] 5.1 **[approval]** Swap drivers as described in `design.md`; verify our driver is bound and the kernel log has no warnings
- [ ] 5.2 Read all values; verify the limit and mode match the state recorded before the swap, and watts match the connected adapter and read 0 without one (DRV-009, DRV-011, DRV-012, DRV-014)
- [ ] 5.3 Attempt writes as root and diagnostic reads as a user; verify all fail and the limit is unchanged (DRV-010)
- [ ] 5.4 Read values from several processes at once and count firmware calls while idle; verify results are consistent and the count is recorded (DRV-008)
- [ ] 5.5 **[approval]** Load and unload the module ten times; verify clean logs, no leftover files, the same platform profile handlers, and unchanged limit and mode (DRV-009, DRV-015)

## 6. Observations

- [ ] 6.1 **[approval]** Suspend and resume with the service disabled; verify suspend works and the limit before and after is recorded in `docs/research.md` (DRV-008)
- [ ] 6.2 Unplug and reconnect the adapter; verify the limit after each step is recorded in `docs/research.md`
- [ ] 6.3 **[approval]** For Quiet and Turbo, set the mode with the existing tool, swap drivers and unplug; verify the mode on battery is recorded in `docs/research.md`
- [ ] 6.4 **[approval]** Roll back; verify `xiaomi_mifs` is bound, the service is enabled, and the limit and mode match the recorded state

## Workflow follow-up

- Archive the change after review.
- Start `add-mifs-driver-writes` from the recorded observations. It must settle: rounding of unsupported limits such as 90, what is restored after resume when no limit was requested, code 4, `tuned` interaction, and boot ownership against `bitland_mifs_wmi`.
