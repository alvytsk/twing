# Design: charge limit writes

## Context

See `proposal.md` for motivation and `docs/research.md` for the observations of 2026-12-27 and 2026-12-28. The write request and the reset to 100% before each change come from third-party notes and a proposed kernel patch. Neither is confirmed on this laptop by our driver.

## Goals / Non-Goals

**Goals:** a limit change that is verified or reported as failed; an allowlist that remains a property of the code.

**Non-Goals:** modes, persistence, code 4, other boards.

## Decisions

### The write takes a level, not a code

`protocol.h` gets a second request builder that accepts a percentage, returns an error for anything but the six levels, and fills in the code itself. The write operation `0xFB` appears only there. Request: byte 1 `0xFB`, byte 3 `0x10`, byte 4 `0x02`, byte 6 the code.

### Rounding

0 to 100 is accepted and rounds to the nearest level. A tie takes the lower level, which is safer for the battery: 90 becomes 80, 45 becomes 40. Values above 100 or below 0 return `EINVAL`. Reading back shows the effective level, as the sysfs ABI allows.

### Write sequence

One mutex is held for the whole sequence, so readers never see the intermediate 100%.

1. Read the current code. If this fails, return the error and write nothing.
2. If it already is the target, return success.
3. Write code 0, wait 80 ms, write the target, read back. For a target of 100%, write code 0 once and read back.
4. On any failure repeat step 3 once, then log a warning and return the error.

After a final failure the limit may be left at 100%. The caller gets an error and the attribute shows the real value. The driver does not hide this.

### Code 4 stays unknown

It is never written and still reads as "no data available". A user can leave that state by setting any supported level.

### Read errors keep returning `ENODATA`

Only the setter returns precise errors, because battery events depend on the getter.

## Open decision: who restores a lost limit

DRV-006 asks the driver to reapply the limit before suspend, after resume and after AC changes. We could not reproduce the loss.

- **Recommended: leave it to the daemon.** BAT-014 already requires it there. The driver keeps no state, and suspend stays free of firmware writes. A limit lost during sleep would be restored only after resume.
- **Alternative: the driver remembers the last level written since loading and restores it after resume.** It works without the daemon, but adds state, a notifier and firmware writes that nothing observed so far requires.

Task 1.2 tests longer sleep and AC changes during sleep first. If the limit is lost there, this decision is reopened.

## Risks / Trade-offs

- [The target write fails after the reset, leaving 100%] → One retry, an error, and a visible real value.
- [The write reply differs from the read reply] → Treated as a failure; the first hardware write is a single supervised step.
- [UPower writes its own limit when the attribute appears] → Record its threshold setting before loading and compare afterwards.
- [A wrong write byte reaches the firmware] → Host tests compare all 32 bytes for every level; a fake firmware checks them in the VM.
