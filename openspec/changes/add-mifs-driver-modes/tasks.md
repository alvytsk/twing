# Tasks

Do not start until `proposal.md` is marked **Approved**. Tasks marked **[approval]** change modules, services or firmware settings on the laptop and need the maintainer's approval in that session.

## 1. Preparation

- [ ] 1.1 Accept ADR-0005 and update ADR-0003, `docs/architecture.md`, `docs/feature-parity.md` and `specs/002-mifs-driver`; verify that no document still promises a platform profile for our driver
- [ ] 1.2 Move the shutdown test (task 1.4) here and archive `add-mifs-driver-writes`; verify `openspec validate --all --strict`

## 2. Protocol

- [ ] 2.1 Write failing host tests for the mode request, names and unknown codes, then implement them; verify all 32 bytes for each mode (DRV-002, DRV-017)

## 3. Driver

- [ ] 3.1 Extend the fake firmware and VM test: accepted, delayed and refused modes, failed reads, concurrent limit changes; verify that the test fails without the feature (DRV-007)
- [ ] 3.2 Implement both files and the verified change; verify the VM test passes without KASAN, lockdep or kmemleak reports (DRV-007, DRV-010, DRV-017)
- [ ] 3.3 Verify that platform profile handlers stay the same, and that only the listed writes exist in the source (DRV-002, DRV-015)
- [ ] 3.4 Build without warnings; run `checkpatch` and `sparse`; review locking and error paths

## 4. Laptop

- [ ] 4.1 **[approval]** On AC, set Quiet, Eco, Turbo, Auto and Full speed; record readback time, the mode after 5 s and 60 s, package power under load, and an unchanged charge limit (DRV-007, DRV-009)
- [ ] 4.2 **[approval]** On battery, try every mode; record which are accepted and kept
- [ ] 4.3 **[approval]** Unplug, reconnect and suspend in Turbo and Eco; record the mode after each step
- [ ] 4.4 **[approval]** Switch the DMS profile and the charger; verify the firmware mode does not follow `tuned` and `tuned` logs no errors (DRV-015)
- [ ] 4.5 **[approval]** Roll back; verify the original driver, service, limit and mode
- [ ] 4.6 **[approval]** With the restore service disabled and the battery at its limit, shut down for at least an hour on AC; record the limit code and battery percentage before and after
- [ ] 4.7 Record results in `docs/research.md` and update the driver's README; verify that every open question in `design.md` has an answer or is listed as not verified
