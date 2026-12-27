# Tasks: 001 GPUI Foundation

Behaviour tasks start with failing tests. Each task ends with the checks in `CLAUDE.md` passing.

| ID | Task | Requirements | Done when |
|---|---|---|---|
| T01 | Workspace, pinned GPUI, lockfile, empty window | UI-001 | Window opens and closes on niri |
| T02 | CI for Linux and Windows | UI-001 | Both jobs pass (needs a push) |
| T03 | Domain types, capabilities, messages | BAT-001, BAT-013, UI-009 | Unit tests pass |
| T04 | Idle measurement of the empty window | PERF-012 | Method and numbers recorded |
| T05 | Charge policy state machine | BAT-004, BAT-006 to BAT-012, BAT-014 | Transition and property tests pass |
| T06 | Simulator with failures and scenarios | SIM-001 to SIM-003, SIM-005, SIM-006 | Determinism test passes |
| T07 | Backend task and `HardwareStore` | BAT-002, BAT-003, BAT-005, PERF-010, PERF-011 | GPUI tests pass with virtual clock |
| T08 | Theme tokens and base components | UI-004, UI-005 | Component tests cover keyboard and state |
| T09 | Shell: sidebar, navigation, badge | UI-002 to UI-004, UI-006 | Navigation tests pass |
| T10 | Battery screen | UI-008, UI-009, BAT-001 to BAT-014 | Acceptance 1 to 5 tested |
| T11 | Overview screen | UI-007, UI-009, SIM-005 | Acceptance 7 tested |
| T12 | Simulator panel | SIM-003, SIM-004 | All controls work by keyboard |
| T13 | Keyboard, scaling and Orca pass | UI-004 to UI-006 | Acceptance 6 checked manually |
| T14 | Final measurements, code review, docs | PERF-010 to PERF-012, SEC-010 | Results recorded; spec status updated |

Dependencies: T03 → T05 → T06 → T07 → T10. T01 → T04, T08 → T09 → T10, T11, T12. T02 can run any time after T01.

## Status, 2026-12-27

| Tasks | State |
|---|---|
| T01, T03 to T12 | Done |
| T02 | Workflow written, never run; needs a push. Windows is untested |
| T13 | Keyboard paths and minimum size covered by tests; scale 1.7 checked in off-screen renders. Open: manual use on niri, Orca |
| T14 | Measurements, review and docs done. Open: spec status, after T02 and T13 |
