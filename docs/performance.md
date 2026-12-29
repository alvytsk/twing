# Performance

Requirement PERF-012. Reference laptop: Xiaomi Book Pro 14 (TM2424), Intel Arc B390, Fedora 45, niri 26.04, scale 1.7.

## Results

| Date | Build | Startup | CPU while idle | Context switches | RSS | PSS | Private dirty |
|---|---|---|---|---|---|---|---|
| 2026-12-27 | Empty window, debug | not measured | 10 ms in 20 s | 84 in 20 s | 121.7 MB | 83.4 MB | 23.4 MB |
| 2026-12-27 | v0.1 UI, release | 82 to 107 ms | 10 ms in 30 s | 179 in 30 s | 82.2 MB | 43.9 MB | 17.7 MB |
| 2026-12-29 | Real backend, release | not measured | 20 ms in 60 s | 269 in 60 s | 81.1 MB | 50.8 MB | 17.2 MB |

The release binary is 40 MB. The release build took 112 s.

The two rows use different build profiles, so their difference is not the cost of the UI.

## Method

- **Startup:** time from starting the process until `niri msg --json windows` lists its PID, polled every 5 ms. Five runs with a warm disk cache.
- **CPU:** `utime + stime` from `/proc/PID/stat`, read 5 s after launch and again at the end. The clock tick is 10 ms, so small values are coarse.
- **Context switches:** voluntary and involuntary, summed over all threads from `/proc/PID/task/*/status`. This is an upper bound for wakeups, not a wakeup count.
- **Memory:** `/proc/PID/smaps_rollup`. PSS divides shared pages between processes. GPU memory is not included.

The window was visible on the Overview screen without input. The v0.1 rows used the simulator at 1× speed. The real backend ran on battery, without `twingd`; UPower reported battery changes every 30 s.

## Charge daemon (DMN-011)

Release `twingd` as a systemd service with the real driver, on battery, screen on, 2026-12-29:

| Duration | CPU | Context switches | RSS | Private anonymous |
|---|---|---|---|---|
| 600 s | 10 ms (one clock tick) | 50, all threads | 5.6 MB | 0.5 MB |

The kernel sent battery events during this time, so this is not the "no events" scenario of DMN-011. In a separate 100 s check, the event thread woke once, together with the only `power_supply` event from the kernel. On a private bus without events, the daemon made 2 context switches and used no CPU ticks in 30 s.

## Not measured

Cold start, frame time, power draw, a hidden window on real hardware, and long runs.
