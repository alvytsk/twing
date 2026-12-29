# twing-mifs

Kernel driver for the MIFS firmware interface of the Xiaomi Book Pro 14 (TM2424). It sends three known firmware reads and two writes, the charge limit and the performance mode.

License: GPL-2.0-only ([ADR-0004](../../docs/adr/0004-licensing.md)). Do not copy code from XiControl, xicontrol-linux or `xiaomi_mifs`.

| File | Access | Content |
|---|---|---|
| `/sys/class/power_supply/BAT0/charge_control_end_threshold` | all users read, root writes | Limit in percent; "no data available" if unknown or unreadable |
| `performance_mode` in `/sys/bus/wmi/devices/B60BFB48-3E5B-49E4-A0E9-8CFFE1B3434B-*/` | all users read, root writes | Mode name; "no data available" if unknown |
| `performance_mode_choices` in the same directory | all users, read-only | Names the driver accepts |
| `/sys/kernel/debug/twing-mifs/performance_mode` | root, read-only | Raw mode code |
| `/sys/kernel/debug/twing-mifs/charge_limit_code` | root, read-only | Raw limit code |
| `/sys/kernel/debug/twing-mifs/adapter_watts` | root, read-only | Watts; 0 means none or not USB PD |

The debugfs files are temporary diagnostics, not a stable interface.

## Charge limit

The levels are 40, 50, 60, 70, 80 and 100%. Other values from 0 to 100 select the nearest level, and the lower one on a tie: 90 gives 80.

Each change first resets the limit to 100% and is then read back. If it fails twice, the write returns an error and the limit **may stay at 100%**. Read the attribute to see the actual value.

After a shutdown the firmware may report 100% while it still enforces a lower limit, according to XiControl. Writing 100 is therefore always sent.

## Performance mode

The modes are `eco`, `quiet`, `auto`, `turbo` and `full-speed`. The driver sends one write and waits up to about half a second until the firmware reports the new mode. Otherwise the write fails and the file shows the mode in effect. The firmware can change the mode by itself later: after unplugging a 100 W charger it returns to Auto.

The driver registers no `platform_profile`, so `tuned` and desktop power profiles neither see nor change this mode ([ADR-0005](../../docs/adr/0005-separate-performance-modes.md)).

On the laptop every mode was accepted and reported for 60 s, on AC and on battery. On AC they change the power under load from about 15 W (Eco, Quiet) to 50 W (Full speed); see `docs/research.md`.

## Build and check

```sh
make              # needs kernel-devel for the running kernel
make test         # protocol tests, no hardware needed
make sparse       # needs sparse
make checkpatch
```

checkpatch reports two known findings in `protocol.h`: the `uint8_t` typedef and the missing `ARRAY_SIZE`. Both exist only for the host tests, which have no kernel headers.

`test/vm/run.sh ROOT` tests the driver in three VMs against fake firmware and takes under a minute. `ROOT` holds unpacked Fedora packages, listed in the script; nothing is installed or loaded on the host.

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
   echo twing-mifs > "$control/driver_override"
   modprobe -r xiaomi_mifs
   insmod ./twing-mifs.ko
   ```

3. Check that the driver is bound and the log is clean:

   ```sh
   readlink "$control/driver"
   dmesg | tail -n 20
   ```

## Rollback

```sh
rmmod twing_mifs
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
