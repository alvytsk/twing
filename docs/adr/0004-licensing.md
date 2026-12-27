# ADR-0004: Licensing

Status: Accepted 2026-12-27

**Context.** Tweakwing reimplements the feature set of XiControl (GPL-3.0). Some parts, such as the touchpad protocol, are easiest to port from it or from xicontrol-linux (GPL-3.0).

**Decision.** Userspace is GPL-3.0-or-later. The kernel module is GPL-2.0-only.

**Consequences.** Userspace may port GPL-3.0 code with attribution. The kernel module may reuse upstream kernel code but **not** GPL-3.0 code; it uses only documented protocol facts. GPUI's Apache-2.0 license is compatible with GPL-3.0.

**Alternative.** Apache-2.0 userspace, with strictly independent implementation of every feature.
