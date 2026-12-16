# FUTAPP

FUTAPP is a premium Windows desktop workspace built with **Rust** and **Slint** —
designed as a modern alternative to Windows Explorer. It pairs a fast,
glass-styled file manager with a live system dashboard, an advanced drive
management center, and essential system utilities in a single application.

## Status

Early development — see [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md).

## Requirements

- Windows 10 / Windows 11 (x86_64; ARM64 planned)
- Rust stable (see `rust-toolchain.toml`)
- A C toolchain for native dependencies (MinGW-w64 gcc works; MSVC also supported)

## Quick start

```powershell
cargo run -p futapp-desktop
```

## Documentation

- [ARCHITECTURE.md](ARCHITECTURE.md) — system design and crate layout
- [PROJECT_PLAN.md](PROJECT_PLAN.md) — phased delivery plan
- [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md) — what works today
- [BUILDING.md](BUILDING.md) — build, test and packaging instructions
- [SECURITY.md](SECURITY.md) — threat model and security model
- [DATABASE.md](DATABASE.md) — schema and migrations
- [PLUGIN_API.md](PLUGIN_API.md) — plugin development guide
