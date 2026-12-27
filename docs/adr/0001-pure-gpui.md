# ADR-0001: Pure GPUI with our own components

Status: Accepted 2026-12-27

**Context.** Options are pure GPUI, GPUI Kit, or a mix. v0.1 needs about ten simple components, and learning GPUI is a project goal.

**Decision.** Use `gpui` and `gpui_platform` pinned to `=0.3.0` with the `wayland` feature on Linux. Write our own components. Commit `Cargo.lock`.

**Consequences.** Full visual control and one upstream to track. We own focus, keyboard and accessibility behaviour. Reconsider GPUI Kit when text input, tables or virtual lists are needed. GPUI upgrades are separate changes.
