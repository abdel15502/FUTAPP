# Building FUTAPP

## Toolchain

- Rust stable, target `x86_64-pc-windows-gnu` (MinGW) or `x86_64-pc-windows-msvc`.
- A C compiler is required for native deps (MinGW gcc or MSVC Build Tools).
- `rust-toolchain.toml` pins the channel.

Verified environment: Rust 1.100.1, `x86_64-pc-windows-gnu`, MinGW gcc.

## Common commands

```powershell
cargo check --workspace                          # fast type check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build -p futapp-desktop                    # debug build
cargo build --release -p futapp-desktop          # release build
cargo run -p futapp-desktop                      # run the app
```

The desktop executable is produced at `target/<profile>/futapp-desktop.exe`
(the packaging scripts rename it to `FUTAPP.exe`).

## Packaging

```powershell
scripts\check-dependencies.ps1     # verify rust/gcc/NSIS/ffmpeg
scripts\bootstrap-nsis.ps1         # download portable NSIS into tools\nsis
scripts\build.ps1                  # release build -> dist\staging\FUTAPP.exe
scripts\build-portable.ps1         # staging -> dist\FUTAPP_Portable_<ver>_x64.zip
scripts\build-installer.ps1        # staging -> dist\FUTAPP_Setup_<ver>_x64.exe
```

Release artifacts land in `dist/` together with `FUTAPP_Checksums.txt`
(SHA-256) and `FUTAPP_Release_Notes.md`.

### Installer (NSIS)

`installer/futapp.nsi` builds a per-user installer (`RequestExecutionLevel user`,
installs to `%LOCALAPPDATA%\Programs\FUTAPP` — no admin required). It creates
Start Menu shortcuts, an optional desktop shortcut, and a proper
Add/Remove Programs entry with a working uninstaller. User data in
`%APPDATA%\FUTAPP` is preserved on uninstall.

### Portable ZIP

`scripts/build.ps1` stages an empty `data/` directory next to `FUTAPP.exe`.
`futapp_core::paths::data_dir()` detects this directory (or the
`FUTAPP_PORTABLE` environment variable) and keeps all config, database,
cache and downloads inside `./data/` — the portable package is fully
self-contained and preserves data across updates.

## Optional native tools

- **FFmpeg** (`ffmpeg`/`ffprobe` on PATH): enables audio/video conversion in
  the Converter module. Without it, image conversion still works and A/V/V
  jobs report a clear error.
- **libmpv**: planned embedded playback engine (not yet bundled).
- **NSIS**: `makensis` — either bundled under `tools\nsis` (via
  `scripts\bootstrap-nsis.ps1`) or on PATH. Inno Setup is not used; NSIS was
  chosen because it runs portably without installation or admin rights.

## Data locations

- Installed: `%APPDATA%/FUTAPP/` — `config.toml`, `futapp.db` (SQLite, WAL),
  `cache/`, `thumbnails/`, `downloads/`, `screenshots/`.
- Portable: `./data/` next to `FUTAPP.exe` (auto-detected).

## Troubleshooting

- **Slint fails to compile .slint**: run `cargo clean -p futapp-desktop` —
  `slint-build` caches generated code in `target/debug/build`.
- **Link errors on windows-gnu**: ensure MinGW `gcc`/`ld` are on PATH
  (`rustup target add x86_64-pc-windows-gnu` already done).
- **screenshots crate**: needs no extra runtime; uses GDI.
- **Installer script fails**: run `scripts\check-dependencies.ps1`; if
  `makensis` is missing run `scripts\bootstrap-nsis.ps1`.
