# FUTAPP Security Model

## Threat model

FUTAPP is a local desktop application. Primary threats considered:

1. **Malicious archives** — ZIP Slip, path traversal, symlink attacks,
   decompression bombs, malformed headers.
2. **Untrusted plugins** — arbitrary code execution, capability abuse.
3. **Credential theft** — cloud tokens, OAuth secrets.
4. **Destructive file operations** — accidental or malicious deletion.
5. **Downloaded content** — auto-execution of fetched files.
6. **Update tampering** — unsigned or corrupted packages.

## Trust boundaries

- **UI ↔ backend**: single-process channel boundary; the UI never executes
  filesystem or shell operations directly.
- **Plugins**: third-party plugins run as **separate processes** and
  communicate over a length-prefixed JSON IPC protocol. Arbitrary DLLs are
  never loaded into the main process.
- **Cloud providers**: tokens live only in Windows Credential Manager
  (`CredWriteW`/`CredReadW`), never in SQLite or TOML config.

## Controls implemented

### Filesystem

- All deletes route through the **Recycle Bin** (`trash` crate) or explicit,
  user-confirmed removal — never silent permanent deletion.
- Recursive walks never follow symlinks (`follow_links(false)`).
- The disk cleaner refuses paths outside an allow-list of safe roots
  (`is_safe_to_clean` in `futapp-system::cleaner`).
- Long paths handled via `\?\` verbatim prefixes where needed.

### Archives (`futapp-archive`)

- Extraction rejects entries whose normalized path escapes the destination
  (`..`, absolute paths, drive prefixes).
- Symlink/hardlink entries are skipped, not recreated.
- Per-entry and total-size caps prevent archive bombs.
- RAR is unsupported (no compatible open backend bundled).

### Plugins (`futapp-plugins`)

- Manifest declares API version; incompatible plugins are rejected.
- Capability-based permission set; install requires user approval.
- Out-of-process execution with JSON IPC; resource limits planned.

### Network & downloads

- HTTPS-only downloads enforced (`http://` allowed only for explicit user
  entry — validated before queueing).
- Downloads never auto-execute; destination is user-configured.
- OAuth tokens in Credential Manager; no client secrets hardcoded.

### Updates (planned)

- Signed release metadata + package signature verification before install;
  rollback on failure. Not yet implemented — documented as pending.

## Data handling

- Clipboard monitoring is **opt-in** (default off) and stores recent text
  entries in the local DB only when enabled.
- The search indexer excludes protected directories and honors
  `privacy.index_user_files`.
- No telemetry (`telemetry = false` default, no code path sends data).

## Logging

- `tracing` with env-filter; no secrets, tokens or file contents are logged.
