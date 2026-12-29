# ADR-0005: Firmware modes separate from platform_profile

Status: Accepted 2026-12-29. Changes [ADR-0003](0003-own-kernel-driver.md).

**Context.** ADR-0003 planned to expose firmware modes through `platform_profile`. The kernel passes a write to the shared profile file to every handler, and `tuned` writes that file. On the reference laptop, connecting the charger would then select Turbo and overwrite the user's mode.

**Decision.** `twing-mifs` exposes the five modes in its own sysfs files and registers no `platform_profile` handler. The charge limit keeps the standard attribute.

**Consequences.**

- `tuned` and DMS keep controlling the processor's profile; Twing controls the firmware mode. Neither overwrites the other (SEC-005).
- Other tools do not see the firmware mode. Following the system profile can be added in the daemon as an option.
- Upstream offers three profiles for this laptop, not five modes. Replacing our module with it would lose modes.

**Alternative.** A `platform_profile` handler: a standard interface and one switch for everything, but `tuned` becomes the owner of the mode.
