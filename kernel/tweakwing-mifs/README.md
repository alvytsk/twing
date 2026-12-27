# tweakwing-mifs

Read-only kernel driver for the MIFS firmware interface of the Xiaomi Book Pro 14 (TM2424). It sends three known firmware reads and contains no write command.

License: GPL-2.0-only ([ADR-0004](../../docs/adr/0004-licensing.md)). Do not copy code from XiControl, xicontrol-linux or `xiaomi_mifs`.

| File | Access | Content |
|---|---|---|
| `/sys/class/power_supply/BAT0/charge_control_end_threshold` | all users, read-only | Limit in percent; "no data available" if unknown or unreadable |
| `/sys/kernel/debug/tweakwing-mifs/performance_mode` | root, read-only | Raw mode code |
| `/sys/kernel/debug/tweakwing-mifs/charge_limit_code` | root, read-only | Raw limit code |
| `/sys/kernel/debug/tweakwing-mifs/adapter_watts` | root, read-only | Watts; 0 means none or not USB PD |

The debugfs files are temporary diagnostics, not a stable interface.

## Build and check

```sh
make              # needs kernel-devel for the running kernel
make test         # protocol tests, no hardware needed
make sparse       # needs sparse
make checkpatch
```

checkpatch reports one known finding: the `uint8_t` typedef in `protocol.h`, which exists only for the host tests.

## Test session

The module is never installed or loaded automatically. It takes the control device from `xiaomi_mifs`, so `xicontrol` and its DMS widget do not work during a session.

**Save your work first**: a driver bug can crash the kernel. Read the rollback below before loading. While the service is disabled nothing restores the charge limit, so keep the session short.

Run in one root shell, from this directory:

```sh
control=$(echo /sys/bus/wmi/devices/B60BFB48-3E5B-49E4-A0E9-8CFFE1B3434B*)
```

1. As your own user, record `xicontrol status`. Then record the driver state:

   ```sh
   readlink "$control/driver"
   systemctl is-enabled xiaomi-charge-limit.service
   cat /sys/class/platform-profile/*/name
   ```

   Quit any running `xicontrol` GUI or daemon.

2. Swap the drivers:

   ```sh
   systemctl disable xiaomi-charge-limit.service
   echo tweakwing-mifs > "$control/driver_override"
   modprobe -r xiaomi_mifs
   insmod ./tweakwing-mifs.ko
   ```

3. Check that the driver is bound and the log is clean:

   ```sh
   readlink "$control/driver"
   dmesg | tail -n 20
   ```

## Rollback

```sh
rmmod tweakwing_mifs
echo > "$control/driver_override"
modprobe xiaomi_mifs
systemctl enable xiaomi-charge-limit.service
systemctl start xiaomi-charge-limit.service
readlink "$control/driver"        # must end in xiaomi_mifs
```

Then compare `xicontrol status` with the recorded state.

`rmmod` is refused while a debugfs file is open; close the reader and retry. If the laptop hangs or `rmmod` still fails, reboot. A reboot restores the modules and `driver_override`, but **not** the disabled service. Afterwards run:

```sh
systemctl enable --now xiaomi-charge-limit.service
```
