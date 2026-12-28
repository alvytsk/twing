# Tasks

Do not start until `proposal.md` is marked **Approved**. Tasks marked **[approval]** change modules, services or firmware settings on the laptop and need the maintainer's approval in that session.

## 1. Before code

- [x] 1.1 Archive `add-mifs-driver-readonly`; verify `openspec/specs/mifs-driver` exists
- [x] 1.2 **[approval]** With the read-only driver, sleep for more than an hour, and connect and disconnect the charger during sleep; verify the limit code and battery percentage are recorded in `docs/research.md` and the choice of who restores the limit is settled in `design.md`
- [x] 1.3 Check in the 7.3 kernel source which locks are held around an extension's setter; verify the finding is recorded in `design.md`
- [ ] 1.4 **[approval]** (does not block the code) With the restore service disabled and the battery at its limit, shut down for at least an hour on AC; verify the limit code and battery percentage before and after are recorded in `docs/research.md`

## 2. Protocol

- [x] 2.1 Write failing tests for rounding of every value from 0 to 100 and for out-of-range values, then implement it (DRV-003)
- [x] 2.2 Write failing tests for the write request at all six levels, then implement it; verify all 32 bytes, and that unsupported levels build no request (DRV-002)

## 3. Driver

- [x] 3.1 Implement the write sequence under one lock; verify the build has no warnings (DRV-004, DRV-005, DRV-008)
- [x] 3.2 Make the attribute writable by root; verify it has mode 0644 and the debugfs files remain 0400 (DRV-010)
- [x] 3.3 Run `sparse` and `checkpatch`, review the full module and update its README; verify there are no unexplained findings

## 4. VM

- [x] 4.1 Extend the fake firmware to accept writes and inject failures; verify skipped, repeated 100%, successful, retried and failed changes, and concurrent readers and writers, on the debug kernel without warnings (DRV-004, DRV-005, DRV-008)

## 5. Hardware session

- [x] 5.1 **[approval]** Swap drivers and write the level already in effect, below 100%; verify the limit is unchanged (DRV-004)
- [x] 5.2 **[approval]** Change the limit by one level and back; verify the readback, the raw code and a clean kernel log (DRV-005)
- [x] 5.3 **[approval]** Set each remaining level and the values 90 and 101; verify the effective level or error (DRV-003)
- [x] 5.4 Attempt a write as an ordinary user; verify it fails (DRV-010)
- [x] 5.5 **[approval]** Roll back; verify the original driver, service, limit and mode, and record the results in `docs/research.md` (DRV-009)
