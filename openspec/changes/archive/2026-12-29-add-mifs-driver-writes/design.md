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
2. If the target is below 100% and already reported, return success.
3. Write code 0, wait 80 ms, write the target, read back. For a target of 100%, write code 0 once and read back.
4. On any failure repeat step 3 once, then log a warning and return the error.

After a final failure the limit may be left at 100%. The caller gets an error and the attribute shows the real value. The driver does not hide this.

### 100% is always written

[XiControl measured](https://github.com/Oksion/XiControl/blob/main/docs/12-charge-levels.md) on TM2424 that after a shutdown with a 60% limit the firmware reported code 0, while the battery on AC stayed at 72% for about 50 minutes. The reported code can therefore be 0 while a limit is still enforced. Skipping a request for 100% in that state would leave the battery limited.

Writing code 0 is a single write without the reset step, so repeating it is cheap. SEC-002 still holds: the write is not known to be redundant. This is third-party evidence; task 1.4 checks it here.

### Code 4 stays unknown

It is never written and still reads as "no data available". A user can leave that state by setting any supported level.

### Read errors keep returning `ENODATA`

Only the setter returns precise errors, because battery events depend on the getter.

## Who restores a lost limit

The daemon, not the driver. BAT-014 already requires it there. The driver keeps no state, and suspend stays free of firmware writes.

Task 1.2 settled this on 2026-12-28: the limit survived unplugging, reconnecting, AC changes during sleep, and 1 h 44 min of sleep on AC (`docs/research.md`). The rejected alternative was a driver that remembers the last level and restores it after resume. It adds state, a notifier and firmware writes that no observation requires.

A shutdown is not tested yet (moved to `add-mifs-driver-modes`, task 4.6). It does not affect the driver, since the daemon applies the limit at boot. A limit counts as lost only if the battery charges above it; a reported code 0 alone is not enough.

## Kernel source findings (task 1.3, 7.3.11)

- The setter runs in process context with the supply's `extensions_sem` held for reading, so it may sleep. The getter takes the same locks in the same order. The setter must not call power supply property functions, which would take the semaphore again.
- The wait between writes is uninterruptible, and suspend first waits for running system calls. A write sequence therefore cannot be split by sleep.
- `property_is_writeable` alone gives the attribute mode 0644.
- The core parses a `long` and stores it in an `int`, so a value beyond 32 bits is truncated before the driver sees it.

## VM results (task 4.1, 2026-12-29)

`test/vm/run.sh` with the Fedora 7.3.11 debug kernel (KASAN, lockdep, kmemleak). This is **not** hardware verification: the fake firmware is written from the same protocol notes.

- All six levels, rounding, skipped writes, the repeated 100%, rejected values, retries and final failures behave as specified. The fake firmware checks all 32 request bytes and received no unknown command.
- After two rejected or ignored target writes the limit is left at 100% and the caller gets an error, as described above.
- With four readers and two writers, no reader saw the intermediate 100%. A copy of the driver without the lock around the sequence failed this check, so the test can detect the fault.
- Ten reloads and a device-level suspend test passed. No KASAN, lockdep or kmemleak reports.

## Risks / Trade-offs

- [The target write fails after the reset, leaving 100%] → One retry, an error, and a visible real value.
- [The write reply differs from the read reply] → This happened in the first hardware session: the driver also expected the function echo and stopped after the reset. Now only the status byte is checked, the readback decides, and a rejected reply is logged with its first bytes.
- [UPower writes its own limit when the attribute appears] → Record its threshold setting before loading and compare afterwards.
- [A wrong write byte reaches the firmware] → Host tests compare all 32 bytes for every level; a fake firmware checks them in the VM.
