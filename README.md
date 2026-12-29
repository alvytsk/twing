# Twing

A native laptop control center for Linux, built with Rust and [GPUI](https://www.gpui.rs/).

**Status: early development.** The app shows the real battery on Linux. Changing the charge limit needs the `twing-mifs` driver and the `twingd` service, which have no packages yet. `twing --simulate` shows a simulated laptop.

The goal is to match the features of [XiControl](https://github.com/Oksion/XiControl) on Linux. The reference device is the Xiaomi Book Pro 14 (TM2424) with Fedora, niri and Dux Shell. See the [roadmap](docs/roadmap.md) and [feature list](docs/feature-parity.md).

## Build

Tested with Rust 1.101. On Fedora:

```sh
sudo dnf install gcc pkgconf-pkg-config fontconfig-devel wayland-devel \
  libxkbcommon-devel libxcb-devel vulkan-loader
cargo run --release -p twing                # this laptop
cargo run --release -p twing -- --simulate  # a simulated one
```

## Keys

| Key | Action |
|---|---|
| `Ctrl+1`, `Ctrl+2` | Overview, Battery |
| `Ctrl+J` | Simulator controls, with `--simulate` |
| `Tab`, `Shift+Tab` | Move focus |
| `Enter`, `Space` | Activate |
| `Ctrl+Q` | Quit |

## Documentation

- [Architecture](docs/architecture.md) and [decisions](docs/adr/)
- [Current specification](specs/001-gpui-foundation/spec.md)
- [GPUI for React developers](docs/learning/gpui.md)
- [Performance](docs/performance.md)

## License

GPL-3.0-or-later, see [LICENSE](LICENSE). The planned kernel module is licensed separately, see [ADR-0004](docs/adr/0004-licensing.md).
