# Design: performance modes in the driver

## Context

See `proposal.md` for motivation. What is known about the modes on TM2424:

| Fact | Source |
|---|---|
| Codes: Quiet `0x02`, Turbo `0x03`, Full speed `0x04`, Auto `0x09`, Eco `0x0A` | XiControl protocol notes, upstream `bitland-mifs-wmi` |
| Reading works; Auto, Quiet and Turbo were read by our driver | Observed, `docs/research.md` |
| Quiet and Turbo set on AC become Auto within 5 s of unplugging | Observed, once each |
| On battery only Eco and Auto are accepted | The maintainer's DMS plugin; not observed by us |
| Turbo is selected on battery | Upstream driver; contradicts the row above |
| A write reply echoes the code even if it was refused | XiControl |

Our driver has never written a mode.

## Goals / Non-Goals

**Goals:** all five modes; success only when the firmware reports the new mode; no effect on existing power management.

**Non-Goals:** remembering or restoring a mode, automatic switching, notification of changes made by the firmware, other boards.

## Decisions

### Own attribute instead of `platform_profile`

ADR-0003 planned a `platform_profile` handler. The sources of the kernel (7.3) and `tuned` (2.29) and the settings of the reference laptop speak against it:

- `tuned` writes `/sys/firmware/acpi/platform_profile`. The kernel passes that write to **every** registered handler. Today the only one is `SoC Power Slider`; ours would be the second.
- DMS on the reference laptop selects the `performance` profile on AC and `power-saver` on battery. With our handler, connecting the charger would switch the firmware to Turbo and overwrite the mode the user chose.
- If the firmware refuses a mode, the shared write fails after some handlers have already changed. An unreadable mode breaks the shared file for `tuned`.
- The kernel offers no way to opt out: a handler without common profiles makes the shared list of choices fail.
- The upstream driver exposes three profiles for TM2424, not five modes. Moving to it would not keep our feature, which was the main reason for the shared ABI.

The driver therefore adds two files to its device in `/sys/bus/wmi/devices/<GUID>/`:

| File | Access | Content |
|---|---|---|
| `performance_mode` | root writes, all read | `eco`, `quiet`, `auto`, `turbo` or `full-speed` |
| `performance_mode_choices` | all read | The five names, separated by spaces |

Alternatives:

- `platform_profile`: standard, and one switch in DMS would control everything. Rejected for the reasons above. Following the system profile can be added later in the daemon, as the user's choice.
- A module parameter that selects either interface: two behaviours to test, with no present need.

The charge limit keeps its standard attribute.

### The firmware decides, the readback proves

1. Read the current mode. If it cannot be read, do not write. If it is the requested one, finish.
2. Write the code once.
3. Read the mode until it matches, for at most 500 ms, waiting 50 ms between reads.
4. No match: return an error. A rejected status gives `EOPNOTSUPP`, anything else `EIO`.

There is no retry, because a refusal is a normal answer on battery. There is also no check of the power source: its rules are not confirmed, and the caller knows the power source itself. The time limit is an assumption, to be checked in the first hardware session.

Success means that the firmware reported the mode at that moment. It can still change the mode later, as it does after unplugging.

### Lock

The whole change holds the existing lock, so charge limit calls and mode calls never mix. A reader may wait up to about 0.6 s for a refused change.

### Unknown codes

A code outside the table reads as "no data available". The raw code stays in debugfs (DRV-014).

## Testing

- Host tests compare all 32 request bytes for each mode and check that no other code can be built.
- VM with the debug kernel: the fake firmware gains mode writes, delayed changes, and refusals with an echoed code. It fails on any unknown command. This is **not** hardware verification.
- Laptop: supervised session. Each mode is set on AC and on battery, then read after 5 s and 60 s. Full speed comes last. CPU package power under the same short load is recorded, because a readback does not prove that a mode has an effect.

## VM results (tasks 3.1 to 3.4, 2026-12-29)

`test/vm/run.sh` with the Fedora 7.3.11 debug kernel: 99 checks passed, without KASAN, lockdep or kmemleak reports. The daemon's VM test also passed with this driver. This is **not** hardware verification.

- Two deliberately broken copies failed the test: one with a stray byte in the mode request, one that reports success without reading the mode back.
- The build has no warnings and `sparse` reports nothing. `checkpatch` has two known findings, explained in the driver's README.
- The fake firmware now compares unused request bytes at once instead of in a loop. A call took about 0.5 s before, mostly in the ACPI interpreter of the debug kernel.

## Hardware results (2026-12-29)

Details are in `docs/research.md`. Answers to the open questions above:

- All five modes are accepted on AC and on battery, and read back within 12 ms, once 88 ms. The 500 ms limit stays as a margin.
- Selecting a mode on battery works, contrary to the third-party claim, and changes the processor's power limit.
- On AC the modes change the power under load, from 15 W to 50 W.
- After unplugging the 100 W charger the firmware selects Auto and keeps it after reconnecting. The next change must therefore decide whether the daemon sets the wanted mode again.
- On battery the `tuned` profile can hide the effect of a mode. The clients must not promise more power than that.

## Risks / Trade-offs

- [A mode raises heat or fan noise] → These are the vendor's modes, and the firmware keeps its thermal control. The session returns to Auto after each step and at the end.
- [A write has an unknown side effect] → Compare the charge limit before and after every step.
- [Two switches: DMS profiles and firmware modes] → They control different things. The daemon change must name them clearly.
- [Kernel 7.5 may bind `bitland-mifs-wmi` to this laptop and register a profile] → Packaging decides which driver owns the device; `doctor` reports it.
- [A nonstandard interface] → Only the daemon uses it, so it can change without affecting users.
