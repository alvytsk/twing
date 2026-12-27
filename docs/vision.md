# Vision

Tweakwing gives full control of a Xiaomi laptop on Linux from one native application. It aims for the feature set of [XiControl](https://github.com/Oksion/XiControl), which is Windows-only. See `feature-parity.md`.

**Primary use case:** keep the battery at 80%, charge to 100% before travel, and return to 80% automatically after unplugging.

## Environment

| Tier | Environment |
|---|---|
| Reference | Fedora, niri, Dux Shell (DMS), tuned with tuned-ppd |
| Development only | Windows with the simulated backend |
| Later, on demand | Other distributions, compositors and vendors |

Reference hardware: Xiaomi Book Pro 14 (2026), board TM2424.

## Relationship to Dux Shell

DMS already provides the bar, notifications, brightness, power profile switching and a lower refresh rate on battery. Tweakwing does not rebuild these. It adds what the shell lacks: real charge limit control, firmware performance modes, hardware keys, touchpad settings, policies that survive logout, and diagnostics. It integrates through a DMS plugin.

## Priorities

Hardware safety, reliability, low idle power, keyboard access, clear design. In that order when they conflict.

## Non-goals

Replacing the desktop shell, tuned or UPower; direct EC access; support for laptops we cannot test.
