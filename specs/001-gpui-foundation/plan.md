# Plan: 001 GPUI Foundation

Status: Approved 2026-12-27

## Approach

Prove the toolchain first, then build core behaviour test-first, then the UI on top of it.

1. **Toolchain.** Workspace, pinned GPUI, an empty window on niri. This is the largest unknown, so it comes first.
2. **Core.** Types, policy and simulator, with no GPUI dependency.
3. **State bridge.** Simulator task, channels, `HardwareStore`.
4. **UI.** Tokens, components, then screens.
5. **Quality.** Keyboard and accessibility pass, CI, measurements, review.

## Layout

```
crates/tweakwing-core/src/  battery.rs capability.rs message.rs policy.rs sim.rs
crates/tweakwing/src/       main.rs app.rs store.rs theme.rs components/ views/
```

## Dependencies

`gpui`, `gpui_platform` (`=0.3.0`), `thiserror`, `tracing`, `tracing-subscriber`. Development: `proptest`. Versions are checked when added.

## Risks

| Risk | Response |
|---|---|
| GPUI fails to build or run on Fedora or Windows | Found in T01 and T02; stop and report before building on it |
| Wayland backend defects | Reproduce in a minimal example, report upstream, avoid forking |
| Idle redraws | Measure at T04 and again at the end |
| Scope growth in components | Only those listed in `docs/design-system.md` |

## Stop conditions

Return for a decision if GPUI must be forked, a requirement must change, or a new dependency class is needed.
