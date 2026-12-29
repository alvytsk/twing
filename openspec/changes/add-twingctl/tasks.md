# Tasks

Do not start until `proposal.md` is marked **Approved**. Tasks marked **[approval]** change modules, services or firmware settings on the laptop and need the maintainer's approval in that session.

## 1. Client

- [ ] 1.1 Create the crate; verify the Windows job still builds the workspace
- [x] 1.2 Write failing tests for the arguments, then implement them (CTL-003)
- [x] 1.3 Write failing tests for the text of every state, including unknown ones, then implement it (CTL-001)
- [x] 1.4 Run the program against a fake service on a private bus; verify output and exit code of all five commands (CTL-001, CTL-002)
- [x] 1.5 Verify the message and exit code for each failure: unsupported level, denied, no daemon, no answer (CTL-004)

## 2. With the real daemon

- [x] 2.1 Use `twingctl` in the daemon's VM test; verify set, full charge, cancel, retry and a denied caller (CTL-002, CTL-004, CTL-005)
- [x] 2.2 Update `docs/architecture.md`; verify it matches the crates that exist
- [ ] 2.3 **[approval]** Use `twingctl` on the laptop in a supervised session; verify set, full charge, cancel and status, then roll back
