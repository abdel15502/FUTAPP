# FUTAPP Plugin API

FUTAPP plugins are **separate executables** — never DLLs loaded into the main
process. Communication is JSON over stdin/stdout IPC with a capability-based
permission model.

## Manifest (`plugin.toml` / embedded manifest)

```toml
[plugin]
id = "com.example.myplugin"
name = "My Plugin"
version = "1.0.0"
api_version = 1            # must be <= CURRENT_API_VERSION (1)
kind = "tool"              # tool | format-handler | theme | search-provider | ...
entry = "myplugin.exe"     # executable inside the plugin dir

[permissions]
filesystem.read = ["C:/Users/*/Documents"]   # scoped grants
network.http = true
```

## Lifecycle

1. **Install**: user picks a plugin directory → `PluginRegistry::install`
   validates the manifest (schema, API version, entry point exists).
2. **Enable/disable**: recorded in `plugins` table; disabled plugins are not
   spawned.
3. **Run**: the host spawns `entry` with JSON-RPC-ish frames on stdio.
   Requests are capability-checked against `plugin_permissions`.
4. **Removal**: deletes registration; plugin files are left for the user
   to remove (no silent deletion).

## IPC protocol (v1)

Length-prefixed JSON frames:

```
→ {"jsonrpc":"2.0","id":1,"method":"initialize","params":{"api":1}}
← {"jsonrpc":"2.0","id":1,"result":{"name":"My Plugin","api":1}}
→ {"jsonrpc":"2.0","method":"tool/invoke","params":{"tool":"scan","args":{}}}
```

Methods a plugin may implement: `initialize`, `shutdown`,
`tool/list`, `tool/invoke`, `format/identify`, `format/convert`,
`search/query`, `theme/list`. The host enforces timeouts and kills the
process on protocol violation.

## Permissions

Declared in the manifest, approved by the user at install, stored in
`plugin_permissions`. Enforcement is at the IPC layer: methods that touch
filesystem/network check the granted set before dispatch.

## Example plugin

See `plugins/examples/` (planned): a minimal Rust binary implementing
`initialize` + `tool/list` returning a "Hello" tool.

## Rules for plugin authors

- Target `x86_64-pc-windows-gnu` or msvc; static linking preferred.
- Never request permissions you don't use — users see the full list.
- Handle `shutdown` promptly; the host kills after a grace period.
