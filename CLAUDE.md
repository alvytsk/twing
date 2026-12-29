# Twing

Native laptop control center for Linux, built with Rust and GPUI.
Goal: match XiControl's feature set on Linux, using our own kernel driver.
Reference environment: Fedora 45, niri, Dux Shell (DMS), Xiaomi Book Pro 14 (TM2424).

## Read first

- `specs/constitution.md`: rules that always apply
- `docs/architecture.md`: crates, state model, capability model
- `docs/feature-parity.md`: target features and their Linux paths
- `docs/roadmap.md`: what belongs to which milestone
- `specs/001-gpui-foundation/`: the current milestone

## Working rules

- Specification first. Do not write application code for a milestone until its spec and plan are marked **Approved**.
- Talk to the maintainer in Russian. Everything in the repository is in English.
- Reference requirement IDs (`BAT-001`) in tests and task lists.
- v0.1 must not read or write real hardware interfaces.
- Only `kernel/twing-mifs` talks to firmware, and only with allowlisted commands. Userspace never uses `/dev/xiaomi_mifs`, raw WMI/ACPI calls or EC registers.
- Never load, unload or replace kernel modules, or write hardware settings, without the maintainer's approval in that session.
- XiControl and xicontrol-linux are GPL-3.0: never copy their code into the kernel module. Userspace ports need attribution (ADR-0004).
- Check GPUI APIs against the pinned version (0.3.0), not `main`. Its examples ship in the crate source.
- State what was verified and how: compiled, unit tested, manually verified, or verified on hardware.

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Build dependencies (Fedora)

```sh
sudo dnf install gcc pkgconf-pkg-config fontconfig-devel wayland-devel \
  libxkbcommon-devel libxcb-devel vulkan-loader dbus-daemon
```
