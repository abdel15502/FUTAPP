# FUTAPP Architecture

## Overview

FUTAPP is a **modular monolith**: one desktop executable (`apps/futapp-desktop`)
composed of focused library crates (`crates/*`). The UI is written in Slint and
communicates with a backend service layer exclusively through channels — the UI
thread never blocks on I/O.

```
┌────────────────────────── Slint UI (apps/futapp-desktop/ui) ──────────────────────────┐
│  main.slint shell: sidebar, topbar, status bar, page router                            │
│  state.slint: exported `App` + `Theme` globals (single data/action bus)               │
│  pages/*.slint: one file per module                                                    │
└───────────────▲───────────────────────────────────────────────▲───────────────────────┘
                │ UiMsg (std::mpsc, polled by Slint timer)        │ Cmd (tokio mpsc)
┌───────────────┴───────────────────────────────────────────────┴───────────────────────┐
│  backend.rs — Services: owns subsystem state, executes commands off the UI thread      │
└───────────────┬───────────────────────────────────────────────────────────────────────┘
                │
   ┌────────────┼─────────────────────────────────────────────────────────┐
   │            │                                                         │
 futapp-     futapp-          futapp-          futapp-          futapp-
 core        config           database         jobs             file-engine
 (paths,     (TOML config,    (SQLite +        (background       (listdir, ops,
  types,      themes, i18n)    sqlx migrations) task engine)     hash, thumbs,
  errors)                                                          search)
   │            │                │               │                  │
   └────────────┴────────────────┴───────────────┴──────────────────┘
                │
   futapp-search  futapp-system  futapp-media  futapp-archive  futapp-network
   (FTS5 index) (monitor, apps,  (library,     (zip/tar/7z,    (interfaces,
                startup, cleaner) audio player)  safe extract)  ping, dns, speed)
   futapp-converter  futapp-plugins  futapp-cloud
   (ffmpeg/image)    (out-of-process (providers,
                      plugin runtime) Credential Manager)
```

## Key design decisions

### UI ↔ backend bridge

- `state.slint` exports a single `App` global holding every model
  (`[FutRow]` lists, stats, text fields, flags) plus a `command(string)`
  callback. Pages never talk to Rust directly.
- The backend thread sends `UiMsg` over `std::sync::mpsc`; a 120 ms Slint
  `Timer` drains the channel and applies updates to the globals
  (`ui.rs::UiBridge`). Commands travel UI → backend over a tokio unbounded
  channel as `"module:action:payload"` strings.

### Concurrency

- All blocking I/O runs inside `tokio::task::spawn_blocking` or the
  `futapp-jobs` engine (bounded concurrency, cancellation tokens, progress).
- `futapp-jobs` provides `JobEngine::spawn(kind, |ctx| async { ... })` with
  `ctx.progress()`, `ctx.check_cancel()` and a broadcast progress channel.

### Data

- SQLite via `sqlx` (WAL, foreign keys, versioned migrations in
  `futapp-database/src/migrations.rs`). Tokens never stored in plaintext —
  cloud credentials go to Windows Credential Manager (`futapp-cloud::oauth`).
- Config is TOML with atomic writes (`futapp-config`).

### Platform

- `windows` crate (0.58) for Win32 integrations: wallpaper, fonts,
  Credential Manager, startup registration, ping (ICMP), registry.
- `windows-registry` for uninstall/startup/font enumeration.
- `screenshots` for capture, `rfd` for native dialogs, `arboard` for clipboard.

## Dependency rules

- `apps/futapp-desktop` may depend on every crate (it is the composition root).
- Domain crates must not depend on the app or on Slint.
- `futapp-core` has no internal dependencies — everything can build on it.
