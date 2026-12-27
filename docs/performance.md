# Performance

Requirement PERF-012. Reference laptop: Xiaomi Book Pro 14 (TM2424), Intel Arc B390, Fedora 45, niri 26.04, scale 1.7.

## Results

| Date | Build | Startup | CPU while idle | Context switches | RSS | PSS | Private dirty |
|---|---|---|---|---|---|---|---|
| 2026-12-27 | Empty window, debug | not measured | 10 ms in 20 s | 84 in 20 s | 121.7 MB | 83.4 MB | 23.4 MB |
| 2026-12-27 | v0.1 UI, release | 82 to 107 ms | 10 ms in 30 s | 179 in 30 s | 82.2 MB | 43.9 MB | 17.7 MB |

The release binary is 40 MB. The release build took 112 s.

The two rows use different build profiles, so their difference is not the cost of the UI.

## Method

- **Startup:** time from starting the process until `niri msg --json windows` lists its PID, polled every 5 ms. Five runs with a warm disk cache.
- **CPU:** `utime + stime` from `/proc/PID/stat`, read 5 s after launch and again at the end. The clock tick is 10 ms, so small values are coarse.
- **Context switches:** voluntary and involuntary, summed over all threads from `/proc/PID/task/*/status`. This is an upper bound for wakeups, not a wakeup count.
- **Memory:** `/proc/PID/smaps_rollup`. PSS divides shared pages between processes. GPU memory is not included.

The window was visible on the Overview screen, with the simulator at 1× speed and no input.

## Not measured

Cold start, frame time, power draw, a hidden window on real hardware, and long runs.
