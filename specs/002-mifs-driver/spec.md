# 002: MIFS driver

Status: Draft. The read-only half is done (`openspec/specs/mifs-driver`). Charge limit writes are done as well; performance modes in `openspec/changes/add-mifs-driver-modes`.

## Problem

TM2424 charge limits and performance modes have no safe Linux interface in released kernels.

## Goals

A minimal driver with standard ABI, safe defaults, and no raw firmware access.

## Non-goals

Other models, hotkeys, touchpad, GPU mode, IoT module commands, EC access.

## Protocol facts

WMI method GUID `B60BFB48-3E5B-49E4-A0E9-8CFFE1B3434B`, instance 0, method 1, 32-byte buffer. Byte 1 is the operation (`0xFA` read, `0xFB` write), byte 3 the function, byte 4 the argument, byte 6 the value. Reply byte 1 is `0x80` on success and `0xE0` when unsupported.

| Function | Argument | Meaning |
|---|---|---|
| `0x08` | mode | Performance mode; the current mode is in reply byte 4 |
| `0x10` | `0x02` | Charge level code; read from reply byte 6 |
| `0x10` | `0x06` | Adapter power in watts, read-only |

Charge codes: 0 = 100%, 1 = 80%, 5 = 70%, 6 = 60%, 7 = 50%, 8 = 40%.

| Mode | Code | Name in `performance_mode` |
|---|---|---|
| Eco | `0x0A` | `eco` |
| Quiet | `0x02` | `quiet` |
| Auto | `0x09` | `auto` |
| Turbo | `0x03` | `turbo` |
| Full speed | `0x04` | `full-speed` |

Sources: [XiControl protocol notes](https://github.com/Oksion/XiControl/blob/main/docs/01-wmi-protocol.md), [charge levels](https://github.com/Oksion/XiControl/blob/main/docs/12-charge-levels.md), and the [proposed kernel patch](https://lore-kernel.gnuweeb.org/platform-driver-x86/aydCB2pmfbo0BUYg@qby-laptop/T/).

## Requirements

- **DRV-001** Probe succeeds only for vendor `XIAOMI`, board `TM2424`, after a successful read of function `0x08`.
- **DRV-002** Only the functions and arguments listed above can be sent. No interface accepts raw buffers.
- **DRV-003** `charge_control_end_threshold` accepts 0 to 100, rounds to a supported level, and reads back the effective level.
- **DRV-004** Setting a level below 100% that is already reported sends no write. 100% is always written.
- **DRV-005** A change writes code 0, waits 80 ms, writes the target and verifies it. On failure it retries once, then returns an error.
- **DRV-006** The requested limit is reapplied if it is lost. This belongs to the daemon (BAT-014), not the driver; see `add-mifs-driver-writes`.
- **DRV-007** Mode changes are verified by readback after the firmware settles. A refused mode returns an error.
- **DRV-008** Firmware calls are serialized. Suspend never fails because of this driver.
- **DRV-009** Module load changes no setting. Unload leaves the current limit in place.
- **DRV-010** Attributes are writable by root only.
- **DRV-011** Adapter watts are readable; 0 means none or non-PD.

## Failure scenarios

| Scenario | Result |
|---|---|
| Another driver holds the GUID | No probe; `doctor` names the owner |
| Unknown BIOS reply | Probe fails with a log message |
| Target write fails after the reset to 100% | Retry, then error; the daemon alerts the user |

## Hardware checks required

1. **Code 4 is disputed.** XiControl measured 80%; the kernel patch and mibookpro14-powerlimit say 90%. Until charging is observed, 90% is not offered.
2. Which modes persist on battery. Observed 2026-12-28: Quiet and Turbo set on AC fall back to Auto after unplugging. Observed 2026-12-29: Turbo was kept after unplugging, and all five modes were accepted and reported on battery. With the 100 W charger Turbo and Quiet fall back to Auto on unplugging and do not return. On battery the modes change the processor's power limit. Open: Eco when unplugged.
3. Whether the limit is lost on AC changes and suspend on Linux. Observed 2026-12-28: not lost on unplug, reconnect, AC changes during sleep or 1 h 44 min of sleep on AC. Open: shutdown and hibernation.
4. Answered by ADR-0005: the driver registers no platform profile, so tuned does not see the mode.

## Verification

Build without warnings, `checkpatch`, `sparse`; load and unload cycles with kernel debug options in a VM where possible; then read-only checks on the laptop, then writes one function at a time with the maintainer's approval.

## Migration

Installing the driver means removing the `xiaomi_mifs` DKMS module, its charge limit service and its world-writable udev rules. That also stops the existing `xicontrol` tool and its DMS widget. It is a separate step that needs explicit approval, with a documented rollback.
