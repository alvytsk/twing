# Research

Snapshot: 2026-12-27. Recheck kernel status before v0.2.

Labels: **Upstream**, **Proposed**, **Third-party**, **Observed** (read on the reference laptop), **Unverified**.

## Reference laptop (Observed)

Fedora 45, kernel 7.3.11, niri 26.04, DMS 2.2.1, output scale 1.7, 60 and 120 Hz modes.

| Area | Finding | Consequence |
|---|---|---|
| Charge limit | No `charge_control_end_threshold`; UPower reports `ChargeThresholdSupported=false` | No standard control path today |
| Current limit | Set through the third-party `xiaomi_mifs` module and a boot/resume service | Existing owner to detect in v0.2 |
| Battery | `cycle_count=-1`; full capacity is 105% of design | Model missing data and health above 100% |
| Power supplies | Two USB-C supplies have `scope=Device` | Filter by scope, not only by type |
| Profiles | One handler, `SoC Power Slider`: low-power, balanced, performance | Another handler may appear with a newer kernel |
| Sensors | CPU temperature present; no fan sensor or keyboard backlight LED | Report as unsupported |
| CPU power | RAPL `energy_uj` is readable by root only | Needs the daemon |
| Services | `tuned`, `tuned-ppd` and UPower active; TLP and power-profiles-daemon absent | PPD API is served by tuned-ppd |

## Kernel support for TM2424

| Item | Status |
|---|---|
| [`bitland-mifs-wmi`](https://github.com/torvalds/linux/commits/master/drivers/platform/x86/bitland-mifs-wmi.c) base driver | Upstream, present in 7.3.11 |
| TM2424 profiles, `redmi-wmi` merge, suspend error fix | Upstream in master; not in v7.4. Expected in 7.5 (inference) |
| [Charge threshold, mic-mute LED, v2](https://lore-kernel.gnuweeb.org/platform-driver-x86/aydCB2pmfbo0BUYg@qby-laptop/T/), 2026-12-20 | Proposed. One review asking for changes; absent from master |
| `xiaomi_mifs` DKMS ([xicontrol-linux](https://github.com/gogaport/xicontrol-linux)) | Third-party |
| [mibookpro14-powerlimit](https://github.com/Xecuss/mibookpro14-powerlimit) | Third-party |

Threshold behaviour in the proposed patch:

- Levels are 40, 50, 60, 70, 80, 90 and 100%. Other values round to the nearest level, as the [sysfs ABI](https://www.kernel.org/doc/Documentation/ABI/testing/sysfs-class-power) allows.
- A change first sets 100%, waits 80 ms, then sets the target. Redundant writes should be avoided.
- The third-party projects report that the limit may need reapplying after resume or power loss.

`xiaomi_mifs` binds the same WMI GUID as `bitland-mifs-wmi`. Moving to upstream support requires removing it. On the reference laptop its `/dev/xiaomi_mifs` node is world-writable and forwards packets to firmware unfiltered; Twing must not use it.

## Own driver feasibility (Observed)

- Kernel 7.3.11 headers provide `wmidev_invoke_method`, `devm_battery_hook_register`, `power_supply_register_extension` and `devm_platform_profile_register`.
- `kernel-devel`, DKMS and GCC are installed. Secure Boot and lockdown are off.
- The `max-power` and `quiet` profile names already exist, so all five firmware modes map to standard names.
- Powercap long-term and short-term limits exist and root can write them. Their effect is unverified.
- No IIO light sensor is visible.

## Read-only driver sessions (Observed)

First session, 2026-12-27, `twing-mifs` (then named `tweakwing-mifs`) on kernel 7.3.11, `xiaomi-charge-limit.service` disabled:

- The protocol in `specs/002-mifs-driver` is confirmed for reads: Auto is mode `0x09`, a 70% limit is code 5. Both match what `xiaomi_mifs` reported before and after.
- Adapter watts are 0 on battery and 30 with the connected USB PD charger. `xiaomi_mifs` also reports 30.
- Connecting the charger while awake kept the limit (code 5) and the mode, read about 5 s after the kernel reported AC. Longer delays, unplugging and suspend are not yet observed.
- No firmware call from this driver was counted in 30 s idle on battery, so no caching is needed on this evidence. The count did not cover a battery event.
- Eleven loads and unloads left the limit, the mode and the profile handlers unchanged, with no kernel warnings.

Second session, 2026-12-28, same kernel, service disabled, limit 60% (code 6), Auto mode (`0x09`), original 100 W charger unless noted. Each step was done once:

| Step | Limit code and mode | Watts |
|---|---|---|
| Unplug, about 5 s and 60 s later | Unchanged | 0 |
| Reconnect, about 5 s and 60 s later | Unchanged | 100 |
| Suspend to idle on AC for 2 min; on resume and 60 s later | Unchanged | 100 |
| Suspend to idle on battery for 2 min; on resume and 60 s later | Unchanged | 0 |

- The loss of the limit reported by XiControl was not reproduced. Not covered: longer sleep, connecting or disconnecting the charger during sleep, and other limits.
- Charging stopped at 60% on AC with the status `Not charging`, so code 6 takes effect.
- Adapter watts match the rating of the 100 W charger. A charger rated 65 W reads 30, so the value is not always the rating. It may be the power negotiated for that port or cable (inference).
- Both suspends succeeded, with no kernel warnings from the driver. After rollback the driver, service, limit and mode matched the initial state.

Sleep session, 2026-12-28, same setup, limit 60%, original 100 W charger, suspend to idle. Each was done once:

| Step | On resume and 60 s later | Battery |
|---|---|---|
| Charger connected during 3 min of sleep | Code 6, Auto | 58% to 60%, then `Not charging` |
| Charger disconnected during 2 min of sleep | Code 6, Auto | 60% to 59% |
| 1 h 44 min of sleep on AC | Code 6, Auto | 60% throughout |

- Neither the reported code nor the enforced limit was lost. Not covered: longer sleep, a shutdown, hibernation.

First write session, 2026-12-29, limit 60%, on AC:

- Writing 60 was skipped and changed nothing.
- Writing 70 failed with a protocol error and left the limit at 100% (code 0). The battery started charging, so the reset took effect. Rollback restored 60%.
- The driver required the function echo in byte 3 of the write reply, which is confirmed for reads only. The write reply most likely lacks it (inference); the raw reply was not recorded.

Second write session, 2026-12-29, after the driver stopped requiring the echo, on AC at 60 to 61%:

| Written | Limit read back | Code |
|---|---|---|
| 70 | 70 | 5 |
| 60 | 60 | 6 |
| 100 | 100 | 0 |
| 80 | 80 | 1 |
| 50 | 50 | 7 |
| 40 | 40 | 8 |
| 90 | 80 | 1 |
| 101 | rejected, 80 kept | 1 |

- Charging started within 10 s of raising the limit to 70% and had stopped within 30 s of returning to 60%. The other levels were confirmed by readback only, not by observing where charging stops.
- A write without root was denied. Rollback restored the original driver, service, limit and mode.

Mode sessions, 2026-12-28, same setup. The mode was set with `xicontrol` on AC before the driver swap. Each was done once:

| Mode on AC | About 5 s after unplugging | 60 s after unplugging |
|---|---|---|
| Quiet, `0x02` | Auto, `0x09` | Auto, `0x09` |
| Turbo, `0x03` | Auto, `0x09` | Auto, `0x09` |

- Only the read-only driver was bound, so the firmware most likely made this change itself (inference). The limit was unchanged.
- Not covered: whether the mode returns on reconnect, selecting Quiet or Turbo while on battery, and Eco and Full speed.

Mode write session, 2026-12-29, `twing-mifs` writing the mode itself, limit 60%, battery 52 to 54%, charger reported as 30 W. Each step was done once:

| Mode | Set on AC, read for 60 s | Package power on AC under load | Set on battery, read for 60 s |
|---|---|---|---|
| Quiet | kept | 53.0 W | kept |
| Eco | kept | 15.7 W | kept |
| Auto | kept | 53.0 W | kept |
| Turbo | kept | 53.0 W | kept |
| Full speed | kept | 53.0 W | kept |

- Every write was confirmed within 3 to 12 ms. The charge limit never changed.
- "Kept" means that the firmware reported the mode. Only Eco had a visible effect. Power was averaged from 10 to 20 s under load, inside the processor's 32 s window for the long-term limit, so this does not show whether the other modes differ. The next session does.
- On battery the effect was not measured. The reports contradict the third-party claims that some modes are refused there, but do not prove that the modes are in force.
- Turbo was still reported 21 s after unplugging. On 2026-12-28 Quiet and Turbo had become Auto within 5 s. The next session shows that the driver is not the cause.
- Eco was kept after reconnecting the charger and after 98 s of sleep on AC.
- `tuned` changed `platform_profile` on every charger and DMS change; the firmware mode did not follow. The driver registered no handler.
- No kernel warnings. Rollback restored the original driver, service, limit and mode.

Second mode session, 2026-12-29, original 100 W charger, limit 60%, battery 56 to 60%. Each mode ran 60 s of load on all cores once; power is the average of the last 15 s. "Limit" is the processor's long-term limit in `intel-rapl-mmio` at the end of the load:

| Mode | AC: power | AC: limit | AC: hottest sensor | Battery: power | Battery: limit |
|---|---|---|---|---|---|
| Eco | 14.9 W | 15 W | 58 °C | 9.5 W | 25 W |
| Quiet | 15.0 W | 15 W | 56 °C | 9.5 W | 25 W |
| Auto | 35.0 W | 35 W | 80 °C | 9.8 W | 40 W |
| Turbo | 36.0 W | 36 W | 78 °C | 9.7 W | 58 W |
| Full speed | 50.0 W | 50 W | 94 °C | 9.5 W | 58 W |

- On AC the modes work: power settled at the limit that belongs to the mode. Under this load Eco equals Quiet and Turbo is close to Auto. Other differences, such as fan speed, were not measured.
- On battery the limit also changed with the mode, but power stayed below 10 W in all of them. `tuned` was in `powersave`, which turns off processor boost, so this profile and not the firmware mode most likely held the power down (inference).
- The limit changes under load, not when the mode is set. Two seconds after a change it still had the previous value.
- After unplugging the 100 W charger, Turbo and Quiet were Auto at the first reading, 5 s later, and stayed Auto after reconnecting. This matches 2026-12-28. With the charger that reported 30 W, Turbo was kept. The charger is the only known difference (one observation).
- No kernel warnings. Rollback restored the original driver, service, limit and mode.
- Not covered: Eco when unplugged, Turbo during sleep, other `tuned` profiles on battery.

## XiControl findings for TM2424 (Third-party)

- Charge levels are 40, 50, 60, 70, 80 and 100%. It reports no 90% level, which contradicts the kernel patch.
- Firmware loses the limit after sleep and AC changes, so it must be reapplied, including before suspend.
- After a shutdown the reported limit code was 0 while the battery stayed at 72% on AC with a 60% limit. The reported code may not show what is enforced.
- The reply to a mode write echoes the requested code even if it was rejected, so only a readback counts.
- Full speed needs AC. After a restart the mode reads Auto.
- Fan speed, keyboard backlight level, GPU mode and CPU temperature are not available through MIFS.
- Adapter power and battery health are readable.
- Touchpad vibration and click force use a separate HID vendor channel, not MIFS.

## Linux power stack

- [Platform profile](https://docs.kernel.org/userspace-api/sysfs-platform_profile.html): with several handlers, the legacy file offers only common profiles and reads `custom` when they differ.
- Fedora uses [tuned-ppd](https://fedoraproject.org/wiki/Changes/TunedAsTheDefaultPowerProfileManagementDaemon) to serve the power-profiles-daemon D-Bus API.
- [UPower](https://upower.freedesktop.org/docs/Device.html) can enable a preset threshold through `EnableChargeThreshold`. It becomes a second possible owner once the kernel exposes the attribute.
- Observed on 2026-12-29: `platform_profile` was `low-power` on battery and `performance` with the charger connected, set by `tuned` (`throughput-performance`) from the DMS settings. The kernel passes such writes to every registered handler (ADR-0005).

## Dux Shell (Observed in the 2.2.1 source)

[Repository](https://github.com/duxlabs-dev/dux-shell), MIT.

| Function | Behaviour | Impact |
|---|---|---|
| Power profile | Applies configured AC and battery profiles through the PPD API | Conflicts with v0.3 automatic switching |
| Refresh rate | Can lower it on battery | Conflicts with automatic refresh switching |
| Charge limit | Display and notification only; no hardware write | May disagree with the real limit |
| Plugins | QML widgets with a JSON manifest | Integration point for v0.4 |

## GPUI

- [GPUI](https://github.com/zed-industries/gpui) 0.3.0 was published on 2026-12-09, Apache-2.0, pre-1.0.
- Present in the published 0.3.0 source: AccessKit roles, tab stops, `focus_visible`, `observe_window_visibility`, reduced motion, layer-shell windows, and a [test harness](https://gpui.rs/docs/concepts/testing/) with a virtual clock.
- The Wayland backend has many open issues, including [panics](https://github.com/zed-industries/gpui/issues/1065).
- [GPUI Kit](https://gpui-kit.com/docs/) 1.1.0 pins GPUI `=0.3.0`, offers 75+ components and has released almost weekly.

## Not verified

- Building or running GPUI on the reference laptop (stopped at missing `fontconfig-devel`) or on Windows
- GPUI idle CPU use and wakeups
- Internal design of asusctl (MPL-2.0; only its repository layout was seen)
- Behaviour of the proposed threshold patch on this laptop
