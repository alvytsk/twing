# Design: read-only MIFS driver

## Context

See `proposal.md` for motivation. State of the reference laptop, read on 2026-12-27:

- Kernel 7.3.11, Secure Boot off, lockdown off: unsigned modules and debugfs are usable.
- Control GUID `B60BFB48-3E5B-49E4-A0E9-8CFFE1B3434B` has one instance and is bound to `xiaomi_mifs`.
- `bitland_mifs_wmi` is loaded, bound to nothing, and claims both the control and hotkey GUIDs. `redmi_wmi` holds the hotkey GUID.
- `xiaomi-charge-limit.service` restores the limit at boot and after resume through `xiaomi_mifs`.
- `tuned` and `tuned-ppd` are active. The only platform profile handler is `SoC Power Slider`.

Protocol facts come from the [XiControl protocol notes](https://github.com/Oksion/XiControl/blob/main/docs/01-wmi-protocol.md). No code from it, xicontrol-linux or `xiaomi_mifs` may be used (ADR-0004).

## Goals / Non-Goals

**Goals:** a module small enough to review completely; decoding that is testable without hardware; a test session that is easy to undo.

**Non-Goals:** stable debugfs names, other boards or reply layouts, coexistence at boot.

## Decisions

### Two parts: pure protocol code and kernel glue

```
kernel/tweakwing-mifs/
  protocol.h          build requests, check replies, map limit codes
  tweakwing-mifs.c    WMI, battery and debugfs glue
  test/               host test program for protocol.h
  Makefile
```

`protocol.h` uses no kernel services, so tests build and run as a normal program. KUnit was considered, but needs a suitable kernel for a few pure functions.

### Requests come from an enum

Callers pass one of three enum values. A constant table turns it into a request, and the read operation `0xFA` is the only operation in the source. A generic `call(function, argument)` helper would make the allowlist a convention rather than a property of the code.

Requests are 32 bytes: byte 1 operation, byte 3 function, byte 4 argument, the rest zero.

### Strict reply checks

A reply is valid only if it is long enough for the byte being read, byte 1 is `0x80`, and byte 3 echoes the function. Status `0xE0` means unsupported. The mode is in byte 4; the limit code and watts are in byte 6. Another known model puts values elsewhere without a status byte, so anything unexpected is an error.

### Limit through a battery extension

An ACPI battery hook adds a power supply extension to the battery, with `charge_control_end_threshold` as its only property and no setter. This is the final ABI, so later work only adds writing.

Failures return `ENODATA` here, whatever the cause. The power supply core reads properties while building battery events, and other errors may abort the whole event. The precise error is available from debugfs.

Confirmed in the 7.3.11 source (task 3.1):

- `add_prop_uevent()` skips a property that returns `ENODEV`, `ENODATA` or `EINVAL`. Any other error, such as `EIO`, aborts the event.
- `power_supply_format_property()` logs `ENODATA` at debug level only, so repeated failures do not fill the log.
- Without `property_is_writeable` the attribute has no write permission bit. Without `set_property` a write returns `ENODEV`.
- The WMI bus supports `driver_override`, matched against the driver name.

### Mode and watts through debugfs

Files with mode 0400 in `/sys/kernel/debug/tweakwing-mifs/`: `performance_mode`, `charge_limit_code`, `adapter_watts`.

Alternatives:

- `platform_profile` with a failing setter: `tuned` could receive errors from the shared profile switch, disturbing working power management.
- Leaving the mode out: we could not observe mode behaviour on battery.

### No cache, no power management callbacks

Each read calls the firmware under one mutex. Nothing runs in the background, and there is no suspend handler that could fail.

### Never loaded automatically

The module has no device table alias and is not installed. It is loaded from the build directory for a test session, so it cannot compete at boot. Boot ownership is decided in `add-mifs-driver-writes`.

## Test session

Each step that changes modules or services needs the maintainer's approval in that session.

1. Record the limit, the mode, and the state of the service and modules.
2. Disable `xiaomi-charge-limit.service`, so that it cannot restore the limit during observation.
3. Set the control device's `driver_override` to `tweakwing-mifs`, so that `bitland_mifs_wmi` cannot take it.
4. Unload `xiaomi_mifs`, then load our module.
5. Test and observe.

**Rollback:** unload our module, clear `driver_override`, load `xiaomi_mifs`, enable the service, and compare with the recorded state. A reboot also restores the modules and `driver_override`, but not the disabled service.

## VM results (task 4.4, 2026-12-27)

QEMU with the Fedora 7.3.11 debug kernel (KASAN, lockdep, kmemleak). This is **not** hardware verification: the firmware was a fake ACPI device written from the same protocol notes, so it cannot confirm the protocol.

| Scenario | Result |
|---|---|
| Other board | Module refuses to load, no attach |
| TM2424 DMI, no control device | Loads, no attach |
| Mode read unsupported | Probe fails and logs the reason |
| Limit code 5 | Threshold reads 70, also in battery events |
| Limit code 4, or limit unsupported | Threshold gives "no data available"; other event properties remain |
| Root writes, unprivileged diagnostic read | Rejected |
| Six concurrent readers | No mismatched values |
| Suspend to idle, `pm_test` device level | Succeeds, values stay readable |
| Ten reloads while the threshold and events are read | No failures, no files left |

No KASAN, lockdep or kmemleak reports. `rmmod` is refused while a debugfs file is open, which is normal kernel protection.

## Risks / Trade-offs

- [A driver bug crashes the kernel] → Small module, review and sparse before loading; save work before each session.
- [A read has an unknown side effect] → Only reads already used on this model; compare limit and mode before and after.
- [The limit is lost during observation and the battery charges to 100%] → Keep sessions short and restore the limit with the existing tool afterwards.
- [Battery events cause extra firmware reads] → Count calls during a session; add caching only if measurements justify it.
- [UPower or DMS offers a limit control that cannot work] → Writes fail without effect; acceptable during test sessions.
- [The mode cannot be changed from this driver] → Set it with the existing tool before the swap; one session per observed mode.
