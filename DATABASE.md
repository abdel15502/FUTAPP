# FUTAPP Database

SQLite via `sqlx` (runtime-tokio, WAL journal, foreign keys ON).
Migrations are embedded in `crates/futapp-database/src/migrations.rs`
(`sqlx::migrate!`-style embedded migrator, applied on `Db::open`).

## Location

`%APPDATA%/FUTAPP/futapp.db` (resolved by `futapp_core::paths::database_file`).

## Tables

| Table | Purpose | Key columns |
|-------|---------|-------------|
| `app_settings` | key/value app settings | `key` PK, `value` |
| `drives` | detected drives snapshot | `mount_point` PK, `total_bytes`, `free_bytes`, `fs`, `seen_at` |
| `file_index` | search index records | `path` PK, `name`, `ext`, `size`, `modified`, `kind`, `indexed_at` |
| `file_tags` | user tags on files | `(path, tag)` PK |
| `favorites` | favorite files/folders | `path` PK, `kind`, `added_at` |
| `recent_items` | recently opened items | `path`, `kind`, `opened_at` (indexed, LIMITed) |
| `playlists` | music playlists | `id` PK, `name`, `created_at` |
| `playlist_items` | playlist tracks | `playlist_id` FK, `path`, `position` |
| `media_history` | playback history | `path`, `kind`, `position_ms`, `duration_ms`, `played_at` |
| `scan_jobs` | storage/duplicate scan records | `id` PK, `kind`, `root`, `status`, `stats_json`, `created_at` |
| `duplicate_groups` | duplicate sets | `id` PK, `hash`, `size`, `paths_json`, `created_at` |
| `search_history` | past queries | `query`, `used_at` |
| `plugins` | installed plugins | `id` PK, `name`, `version`, `path`, `enabled`, `manifest_json` |
| `plugin_permissions` | granted capabilities | `plugin_id` FK, `permission` |
| `cloud_accounts` | cloud account metadata (no tokens) | `id` PK, `provider`, `account_name`, `created_at` |
| `transfers` | cloud/download transfers | `id` PK, `kind`, `src`, `dst`, `bytes`, `status`, `created_at` |
| `custom_themes` | user theme definitions | `name` PK, `definition_json`, `created_at` |
| `keyboard_shortcuts` | shortcut overrides | `action` PK, `keys` |
| `operation_history` | file-op audit log | `id` PK, `op`, `paths_json`, `ts`, `ok` |

## Concurrency & safety

- WAL mode + `busy_timeout` for multi-connection safety.
- All access through prepared statements (`sqlx::query`/`query_as`).
- Foreign keys enforced (`PRAGMA foreign_keys = ON`).
- The app degrades gracefully: if the DB fails to open, the UI still runs
  with an on-disk status warning (no in-memory fake persistence).

## Backup & recovery

- `VACUUM INTO` snapshot helper planned for the maintenance UI.
- Migration failures surface as `DbError::Migrate` and are logged; the app
  never silently drops user data.
