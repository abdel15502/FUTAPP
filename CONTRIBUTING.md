# Contributing to FUTAPP

Thanks for helping build FUTAPP. This is a large Rust + Slint workspace;
please follow the conventions below.

## Setup

```powershell
rustup target add x86_64-pc-windows-gnu   # or msvc
cargo check --workspace
```

## Workflow

1. Branch from `main`.
2. Keep commits focused; write a clear message focusing on *why*.
3. Before opening a PR, run:

```powershell
cargo fmt --all
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

4. Update `IMPLEMENTATION_STATUS.md` if your change alters module status.
5. Update docs (`USER_GUIDE.md`, `DATABASE.md`, etc.) when behavior changes.

## Conventions

- **No `unsafe`** outside `crates/*/src` FFI shims and `platform.rs`.
- Errors use `thiserror` enums per crate; the app layer uses `anyhow`/`AppError`.
- UI strings go through the localization layer — no hardcoded user-facing
  text in new Slint pages (existing pages are being migrated).
- Long-running work MUST go through `futapp-jobs` or `spawn_blocking` —
  never block the Slint/UI thread.
- Destructive operations require explicit user confirmation and prefer the
  Recycle Bin.
- Dependencies: prefer versions published >7 days ago; no `latest`/`*`
  ranges; check license compatibility (see THIRD_PARTY_LICENSES.md).

## Crate boundaries

See ARCHITECTURE.md. In short: `futapp-core` depends on nothing internal;
domain crates don't depend on the app or Slint; only
`apps/futapp-desktop` composes everything.
