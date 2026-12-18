use std::error::Error;

use prism_core::inspect::{
    ListInstancesQuery, ListModsQuery, LogSource, ModSourceFilter, ModStatusFilter,
    ReadInstanceFileQuery, ReadLogsQuery, inspect_instance, list_instances, list_mods,
    read_instance_file, read_logs,
};
use prism_core::{ErrorClass, InstanceId, ModLoader, PrismDataDir, SafeRelPath};
use tempfile::TempDir;

fn build_fixture_prism() -> Result<(TempDir, PrismDataDir), Box<dyn Error>> {
    let temp = TempDir::new()?;
    let root = temp.path();

    std::fs::create_dir_all(root.join("logs"))?;
    std::fs::write(
        root.join("logs/PrismLauncher-0.log"),
        "0.001 I Main window shown\n0.002 E Failed to refresh auth\n",
    )?;
    std::fs::write(
        root.join("instgroups.json"),
        r#"{
          "formatVersion": "1",
          "groups": {
            "Holiday": { "hidden": false, "instances": ["CozyPack"] },
            "Archive": { "hidden": true, "instances": ["LegacyPack"] }
          }
        }"#,
    )?;

    let cozy = root.join("instances/CozyPack");
    std::fs::create_dir_all(cozy.join("minecraft/mods/.index"))?;
    std::fs::create_dir_all(cozy.join("minecraft/logs"))?;
    std::fs::create_dir_all(cozy.join("minecraft/crash-reports"))?;
    std::fs::create_dir_all(cozy.join("minecraft/config"))?;
    std::fs::create_dir_all(cozy.join("minecraft/kubejs"))?;
    std::fs::create_dir_all(cozy.join("minecraft/saves/world"))?;

    std::fs::write(
        cozy.join("instance.cfg"),
        "[General]\nConfigVersion=1.3\nname=Cozy Winter\nOverrideMemory=true\nMaxMemAlloc=6144\ntotalTimePlayed=120\n",
    )?;
    std::fs::write(
        cozy.join("mmc-pack.json"),
        r#"{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.21.1"},{"uid":"net.neoforged","version":"21.1.77"}]}"#,
    )?;
    std::fs::write(cozy.join("minecraft/mods/sodium.jar"), b"jar1")?;
    std::fs::write(cozy.join("minecraft/mods/neat-1.21.jar.disabled"), b"jar2")?;
    std::fs::write(cozy.join("minecraft/mods/custom.zip"), b"zip1")?;
    std::fs::write(cozy.join("minecraft/mods/nillib.nilmod.disabled"), b"nil1")?;
    std::fs::write(
        cozy.join("minecraft/mods/.index/neat.pw.toml"),
        "filename = 'neat-1.21.jar'\nname = 'Neat'\nx-prismlauncher-version-number = '1.0.0'\n[update.curseforge]\nproject-id = 238372\nfile-id = 555\n",
    )?;
    std::fs::write(
        cozy.join("minecraft/mods/.index/sodium.pw.toml"),
        "filename = 'sodium.jar'\nname = 'Sodium'\nx-prismlauncher-version-number = '0.6.0'\n[update.modrinth]\nmod-id = 'AANobbMI'\nversion = 'ver1'\n",
    )?;
    std::fs::write(
        cozy.join("minecraft/logs/latest.log"),
        "[12:00:00] [main/INFO]: Starting game\n[12:00:01] [main/ERROR]: Missing asset xyz\n[12:00:02] [main/INFO]: Done loading\n",
    )?;
    std::fs::write(
        cozy.join("minecraft/crash-reports/crash-2026-12-17.txt"),
        "---- Minecraft Crash Report ----\nDescription: Test Crash\njava.lang.IllegalStateException: boom\n",
    )?;
    std::fs::write(cozy.join("minecraft/config/demo.toml"), "line1 = 1\nline2 = 2\nline3 = 3\n")?;
    std::fs::write(cozy.join("minecraft/config/bin.dat"), b"abc\0def")?;
    std::fs::write(cozy.join("minecraft/saves/world/level.dat"), b"nbt")?;

    let legacy = root.join("instances/LegacyPack");
    std::fs::create_dir_all(legacy.join(".minecraft/mods"))?;
    std::fs::write(legacy.join("instance.cfg"), "[General]\nname=Legacy\n")?;
    std::fs::write(
        legacy.join("mmc-pack.json"),
        r#"{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.20.1"},{"uid":"net.minecraftforge","version":"47.3.0"}]}"#,
    )?;

    let data_dir = PrismDataDir::new_existing(root)?;
    Ok((temp, data_dir))
}

#[test]
fn list_and_inspect_instances_work_end_to_end() -> Result<(), Box<dyn Error>> {
    let (_temp, data_dir) = build_fixture_prism()?;
    let all = list_instances(ListInstancesQuery {
        data_dir: &data_dir,
        group: None,
        name_filter: None,
        limit: Some(1),
        offset: Some(0),
    })?;
    assert_eq!(all.instances.total_count, 2);
    assert_eq!(all.instances.items.len(), 1);
    assert!(all.instances.truncated);
    assert_eq!(all.instances.items[0].id, "CozyPack");

    let filtered = list_instances(ListInstancesQuery {
        data_dir: &data_dir,
        group: Some("Holiday"),
        name_filter: Some("winter"),
        limit: None,
        offset: None,
    })?;
    assert_eq!(filtered.instances.items.len(), 1);
    assert_eq!(filtered.instances.items[0].loader, ModLoader::NeoForge);

    let legacy_id = InstanceId::parse("LegacyPack")?;
    let inspected_legacy = inspect_instance(&data_dir, &legacy_id)?;
    assert_eq!(inspected_legacy.game_root, ".minecraft");
    assert!(inspected_legacy.hidden);

    let cozy_id = InstanceId::parse("CozyPack")?;
    let inspected_cozy = inspect_instance(&data_dir, &cozy_id)?;
    assert_eq!(inspected_cozy.mod_counts.enabled, 2);
    assert_eq!(inspected_cozy.mod_counts.disabled, 2);
    assert_eq!(inspected_cozy.mod_counts.indexed, 2);
    assert!(inspected_cozy.has_config_dir);
    assert!(inspected_cozy.has_kubejs_dir);
    Ok(())
}

#[test]
fn list_mods_supports_multi_pattern_sweep_and_extensions() -> Result<(), Box<dyn Error>> {
    let (_temp, data_dir) = build_fixture_prism()?;
    let id = InstanceId::parse("CozyPack")?;

    let sweep = list_mods(ListModsQuery {
        data_dir: &data_dir,
        instance_id: &id,
        status: ModStatusFilter::All,
        source: ModSourceFilter::All,
        patterns: Some(vec!["neat".to_string(), "sodium".to_string()]),
        limit: None,
        offset: None,
    })?;
    assert!(sweep.untrusted_external_data);
    assert_eq!(sweep.summary.total_files, 4);
    assert_eq!(sweep.summary.matched_count, 2);
    assert_eq!(sweep.mods.items[0].base_filename, "neat-1.21.jar");
    assert!(!sweep.mods.items[0].enabled);
    assert_eq!(sweep.mods.items[0].source, ModSourceFilter::Curseforge);
    Ok(())
}

#[test]
fn read_logs_and_read_instance_file_enforce_bounds_and_allowlist() -> Result<(), Box<dyn Error>> {
    let (_temp, data_dir) = build_fixture_prism()?;
    let id = InstanceId::parse("CozyPack")?;

    let avail = read_logs(ReadLogsQuery {
        data_dir: &data_dir,
        instance_id: &id,
        source: LogSource::LatestLog,
        log_file: None,
        list_available: true,
        errors_only: false,
        pattern: None,
        start_line: None,
        tail_lines: None,
        max_lines: None,
    })?;
    let files = avail.available_files.ok_or("missing available_files")?;
    assert!(files.iter().any(|f| f.relative_path == "logs/latest.log"));
    assert!(files.iter().any(|f| f.relative_path == "logs/PrismLauncher-0.log"));

    let err_only = read_logs(ReadLogsQuery {
        data_dir: &data_dir,
        instance_id: &id,
        source: LogSource::LatestLog,
        log_file: None,
        list_available: false,
        errors_only: true,
        pattern: None,
        start_line: None,
        tail_lines: Some(50),
        max_lines: None,
    })?;
    let slice = err_only.slice.ok_or("missing slice")?;
    assert!(slice.content.contains("Missing asset xyz"));
    assert!(!slice.content.contains("Starting game"));

    let crash = read_logs(ReadLogsQuery {
        data_dir: &data_dir,
        instance_id: &id,
        source: LogSource::LatestCrash,
        log_file: None,
        list_available: false,
        errors_only: false,
        pattern: None,
        start_line: None,
        tail_lines: None,
        max_lines: None,
    })?;
    assert!(crash.slice.ok_or("missing crash")?.content.contains("Test Crash"));

    let prism_log = read_logs(ReadLogsQuery {
        data_dir: &data_dir,
        instance_id: &id,
        source: LogSource::PrismLauncherLog,
        log_file: None,
        list_available: false,
        errors_only: false,
        pattern: None,
        start_line: None,
        tail_lines: None,
        max_lines: None,
    })?;
    assert!(prism_log.slice.ok_or("missing prism log")?.content.contains("Main window shown"));

    let cfg_slice = read_instance_file(ReadInstanceFileQuery {
        data_dir: &data_dir,
        instance_id: &id,
        relative_path: &SafeRelPath::parse("config/demo.toml")?,
        start_line: Some(2),
        max_lines: Some(1),
    })?;
    assert_eq!(cfg_slice.content, "line2 = 2");
    assert!(cfg_slice.truncated);

    let bin_err = read_instance_file(ReadInstanceFileQuery {
        data_dir: &data_dir,
        instance_id: &id,
        relative_path: &SafeRelPath::parse("config/bin.dat")?,
        start_line: None,
        max_lines: None,
    })
    .expect_err("binary file must be rejected");
    assert_eq!(bin_err.class(), ErrorClass::ParseFailure);

    let saves_err = read_instance_file(ReadInstanceFileQuery {
        data_dir: &data_dir,
        instance_id: &id,
        relative_path: &SafeRelPath::parse("saves/world/level.dat")?,
        start_line: None,
        max_lines: None,
    })
    .expect_err("saves/ must be outside allowlist");
    assert_eq!(saves_err.class(), ErrorClass::PathViolation);
    Ok(())
}
