# Changelog

All notable changes to `prism-mcp` are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-12-17

Initial 100% local MVP release exposing **11 MCP tools** over `stdio` (`rmcp 3.16.0`) for Windows Prism Launcher (`11.0.2+`).

### Added
- **Slice 1 — Foundation & Read-Only Inspect (`5` tools):**
  - `list_instances`, `inspect_instance`, `list_mods` (multi-pattern sweeps across `.jar`/`.zip`/`.nilmod` + `.disabled` joined with `.index/*.pw.toml`), `read_logs` (`latest_log`, `debug_log`, `latest_crash`, `prism_launcher_log`, `custom`, `errors_only`, `list_available`), and `read_instance_file` (strict 5-folder allowlist under `<game_root>`).
  - Canonical containment (`std::fs::canonicalize`) + hard `accounts.json` / `accounts/` firewall blocking traversal and Windows NTFS junctions.
  - Line-by-line Qt `ConfigVersion=1.3` INI reader (`[UI]` backslash subkeys + `Override*` masking warnings), `mmc-pack.json` (`formatVersion: 1`), `instgroups.json` (`formatVersion: "1"`), and `.pw.toml` parsers.
- **Slice 2 — Guarded Writes & Backups (`3` tools):**
  - `clone_instance` (`include_saves=false`, `include_logs=false`, no overwrite, self-nesting & junction escape rejection, `instgroups.json` update), `toggle_mod` (collision guard, `.index/*.pw.toml` preservation, `toggle_mod.json` rollback manifest), and `patch_instance_config` (line-preserving 13-key `[General]` patcher with high-sensitivity flagging).
  - `WriteGuard` enforcing Two-Key Live Write Protection (`--allow-live-writes` + `confirm_live: true`) and scoped `sysinfo` OS process locks (`prismlauncher.exe` per `data_dir`, `javaw.exe` per instance).
  - Isolated backups under `<data_dir>/.prism-mcp-backups/<YYYYMMDDTHHMMSSZ>/<instance_id>/` and same-volume atomic writes via `tempfile::NamedTempFile`.
- **Slice 3 — Runner Lifecycle & Stateless Triage (`3` tools):**
  - `launch_instance` (detached `prismlauncher.exe -d <dir> --launch <id>` spawn with `Stdio::null()` returning stateless `launched_at_utc`).
  - `check_launch_status` (stateless JVM + fresh `mtime >= since_utc` log/crash correlation classifying `starting`, `running`, `exited_cleanly`, `crashed`, and `not_running`).
  - `stop_instance` (scoped shutdown of Java processes matching target `<instance_dir>` only, supporting graceful vs. `force` and `dry_run`).
- **Verification:** 3-layer test suite (unit/TempDir including real Windows NTFS `mklink /J` junction tests, flat `schemars` DTO schema checks across all 11 tools, and live child-process `stdio` JSON-RPC integration tests), zero `unsafe` code, zero Clippy warnings, and `<= 300`-line source file ceiling.
