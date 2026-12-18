# `prism-mcp`

A standalone, reusable Rust **Model Context Protocol (MCP)** server exposing **11 purpose-built Agent-Computer Interface (ACI) tools** over `stdio` for inspecting, safely cloning/modifying, launching, and triaging **Prism Launcher** Minecraft instances on Windows (`11.0.2+`).

- **Current Milestone:** `v0.1.0` (100% Local MVP — `SPEC-01`, `SPEC-02`, and `SPEC-03` `[IMPLEMENTED]` on `dev`)
- **Strict Factory Separation:** `prism-mcp` is a generic Prism Launcher MCP toolset—never a specific modpack. Modpack configs, scripts (`kubejs/`), and mod lists live in their own repository (e.g., `your-modpack-repo`), while `prism-mcp` handles Prism instance management safely.

---

## 1. Prerequisites

- **OS:** Windows (`x86_64`)
- **Toolchain:** Rust `1.88+` (verified on `rustc 1.98.1` / `cargo 1.98.1`, Edition `2024`)
- **Launcher:** Prism Launcher `11.0.2+` (auto-discovered via `PRISM_LAUNCHER_EXE`, `PATH`, `%LOCALAPPDATA%\Programs\PrismLauncher\prismlauncher.exe`, or `%PROGRAMFILES%\PrismLauncher\prismlauncher.exe`)

---

## 2. Build the Release Binary

From the repository root (`<repo-root>`):

```powershell
cargo build --release -p prism-mcp
```

This compiles the production `stdio` MCP binary at:

```text
<repo-root>\target\release\prism-mcp.exe
```

---

## 3. Connect `prism-mcp` to Antigravity (Recommended Safe Mode)

Antigravity reads global MCP server definitions from `%USERPROFILE%\.gemini\config\mcp_config.json`.

Add `"prism-mcp"` inside `"mcpServers"`:

```json
{
  "mcpServers": {
    "prism-mcp": {
      "command": "C:\\path\\to\\prism-mcp\\target\\release\\prism-mcp.exe",
      "args": []
    }
  }
}
```

### Reload in Antigravity UI
1. Open Antigravity's top-right menu: **Additional Options (`...`) -> MCP Servers**.
2. Click **Refresh / Reload** on `prism-mcp` (or restart MCP servers).
3. Verify all **11 `prism-mcp` tools** show as loaded.

### Why `"args": []` Is Recommended (Two-Key Live Write Protection)
Leaving `"args"` empty runs `prism-mcp` in **Safe Mode**:
- **Read-only tools (`6`):** Can inspect your live `%APPDATA%\PrismLauncher` instances freely (`list_instances`, `inspect_instance`, `list_mods`, `read_logs`, `read_instance_file`, `check_launch_status`).
- **Mutating & Launch/Stop tools (`5`):** Work freely on isolated **sandbox** directories (`-d C:\...\sandbox`), while **refusing** writes, launches, or kills targeting your live `%APPDATA%\PrismLauncher` directory.
- To intentionally allow live writes/launches later, **both** keys must be present:
  1. Server flag `--allow-live-writes` (or `PRISM_MCP_ALLOW_LIVE=1`) configured by you in `mcp_config.json`.
  2. Explicit per-call `confirm_live: true` passed by the agent.

### Optional CLI Flags & Environment Variables

| Flag | Env Variable | Purpose |
| :--- | :--- | :--- |
| `--prism-dir <PATH>` | `PRISM_DATA_DIR` | Override default Prism data directory (otherwise `%APPDATA%\PrismLauncher`) |
| `--prism-exe <PATH>` | `PRISM_LAUNCHER_EXE` | Explicit path to `prismlauncher.exe` |
| `--allow-live-writes` | `PRISM_MCP_ALLOW_LIVE=1` | Enable Key 1 for live `%APPDATA%\PrismLauncher` mutations (still requires `confirm_live: true`) |
| — | `RUST_LOG` | Set `stderr` log verbosity (e.g., `info`, `debug`) without affecting JSON-RPC on `stdout` |

---

## 4. Architecture & Safety Guardrails

- **Hard Credential Firewall:** Canonical containment (`std::fs::canonicalize`) + path checks permanently block any path or NTFS junction touching `accounts/`, `accounts.json`, or `accounts.json.*`.
- **Scoped Process Locks (`sysinfo`):** Checks `prismlauncher.exe` command-line `-d`/`--dir` arguments and `javaw.exe`/`java.exe` working directories so an open live Prism GUI never falsely locks an isolated sandbox directory, and metadata/mods writes fail cleanly when their target process is open.
- **Line-Preserving Qt INI Patching:** Updates allowlisted `[General]` keys in `instance.cfg` while preserving `[UI]` backslash subkeys (`mods_Page\Columns="..."`), `@ByteArray(...)`, and comments verbatim, warning when `Override*=false` masks a patched setting.
- **Isolated Backups & Atomic Writes:** All pre-mutation backups and `toggle_mod.json` rollback manifests live under `<data_dir>/.prism-mcp-backups/<YYYYMMDDTHHMMSSZ>/<instance_id>/` (invisible to Prism's `instances/` and `mods/` scanners) and persist via same-volume `NamedTempFile`.
- **Untrusted-Data Framing:** Mod metadata, logs, and config slices return `untrusted_external_data: true` + `safety_notice` and enforce strict pagination/byte caps (`2 MiB`).

---

## 5. Complete `v0.1.0` Tool Reference (`11` Tools)

| Slice | Tool | Mode | Purpose |
| :---: | :--- | :--- | :--- |
| **1** | `list_instances` | Read | Lists instances, groups, MC/loader versions, and scoped launcher running status |
| **1** | `inspect_instance` | Read | Inspects `mmc-pack.json`, `instance.cfg`, masking warnings, `game_root`, mod/log counts, and PIDs |
| **1** | `list_mods` | Read | Scans `.jar`/`.zip`/`.nilmod` (+ `.disabled`), joins `.index/*.pw.toml`, supports multi-pattern `patterns` sweeps |
| **1** | `read_logs` | Read | Tails/searches `latest_log`, `debug_log`, `latest_crash`, `prism_launcher_log`, or `custom` (`errors_only`, `list_available`) |
| **1** | `read_instance_file` | Read | Reads bounded UTF-8 slices strictly under `config/`, `defaultconfigs/`, `kubejs/`, `logs/`, or `crash-reports/` |
| **2** | `clone_instance` | Write | Clones an instance cleanly (`include_saves=false`, `include_logs=false`, `dry_run`, no overwrite, updates `instgroups.json`) |
| **2** | `toggle_mod` | Write | Enables/disables/toggles a single mod archive (`<-> .disabled`), preserves `.index/*.pw.toml`, writes rollback manifest |
| **2** | `patch_instance_config` | Write | Patches 13 allowlisted `[General]` keys in `instance.cfg` with `dry_run`, backup, and `Override*` masking warnings |
| **3** | `launch_instance` | Process | Spawns `prismlauncher.exe -d <dir> --launch <id>` detached (`Stdio::null()`) and returns `launched_at_utc` |
| **3** | `check_launch_status` | Read | Statelessly checks JVM PIDs + fresh logs/crashes (`mtime >= since_utc`) returning state, clues, and excerpts |
| **3** | `stop_instance` | Process | Safely signals only `javaw.exe`/`java.exe` processes matching target `<instance_dir>` (`graceful` or `force`, `dry_run`) |

---

## 6. Verification & First Smoke-Test Workflow

### Local Test Suite
```powershell
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Opt-in host Prism executable check:
```powershell
cargo test -p prism-core --test runner_slice -- --ignored
```

### Live Antigravity Smoke Test (Once Connected)
1. **Read-Only Live Check:** Ask the agent to call `list_instances` and inspect one of your Prism instances (`inspect_instance`, `list_mods`).
2. **Isolated Sandbox Workflow:** Create an empty sandbox folder (e.g., `C:\prism-sandbox`), then ask the agent to:
   - `clone_instance` with `dry_run: true`, then `dry_run: false` (`saves/` skipped automatically)
   - `patch_instance_config` (e.g., rename or adjust `MaxMemAlloc`)
   - `launch_instance` -> `check_launch_status(since_utc = launched_at_utc)` -> `stop_instance`

---

## 7. Troubleshooting

- **`LiveWriteBlocked`:** Expected protection when a write/launch targets `%APPDATA%\PrismLauncher`. Target a sandbox folder, or enable `--allow-live-writes` in `mcp_config.json` and pass `confirm_live: true`.
- **`ProcessLocked`:** Close the Prism Launcher GUI or Minecraft JVM using that exact `data_dir` / instance, or clone into a separate sandbox `data_dir`.
- **`prismlauncher.exe not found` (`Unavailable`):** Add `"args": ["--prism-exe", "C:\\Path\\To\\prismlauncher.exe"]` in `mcp_config.json` or set `PRISM_LAUNCHER_EXE`.
- **Inspecting Server Logs:** Set `"env": { "RUST_LOG": "debug" }` on the `prism-mcp` entry in `mcp_config.json`. All logs go strictly to `stderr` so `stdout` JSON-RPC framing stays clean.

---

## 8. Roadmap (`v0.2.0`)

Deferred to `v0.2.0` (`docs/PRD.md` Section 3.5): Modrinth v2 search & SHA-512 install (`search_modrinth`, `install_modrinth_mod`), local `.jar` intake + CurseForge `allowModDistribution=false` reporting (`install_local_mod`), repo override sync (`sync_overrides`), and `.mrpack` / Packwiz export (`inspect_or_export_pack`).
