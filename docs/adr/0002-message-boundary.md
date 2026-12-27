# ADR-0002: Two crates and a message boundary

Status: Accepted 2026-12-27

**Context.** The original proposal had seven crates and a hardware abstraction. v0.1 has one backend.

**Decision.** Start with `tweakwing-core` and `tweakwing`. Connect UI and backend with typed messages over channels, not a backend trait.

**Consequences.** Messages are asynchronous from the start and map onto D-Bus later. The policy and simulator can be tested without a UI. Real hardware may show that the message types need changes in v0.2.
