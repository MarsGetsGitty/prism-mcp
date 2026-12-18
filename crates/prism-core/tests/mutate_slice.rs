use std::error::Error;
use std::process::Command;

use prism_core::backup::BACKUP_ROOT_DIR;
use prism_core::formats::instgroups::read_instgroups;
use prism_core::formats::qt_ini::parse_instance_cfg_str;
use prism_core::formats::qt_ini_patch::InstanceConfigPatch;
use prism_core::mutate::{
    CloneInstanceQuery, ModToggleAction, PatchInstanceConfigQuery, ToggleModQuery,
    clone_instance, patch_instance_config, toggle_mod,
};
use prism_core::policy::{LockScope, WriteGuard, WritePolicyContext};
use prism_core::{ErrorClass, InstanceId, ModFilename, PrismDataDir};
use tempfile::TempDir;

fn setup_source_prism() -> Result<(TempDir, PrismDataDir), Box<dyn Error>> {
    let temp = TempDir::new()?;
    let root = temp.path();
    let inst = root.join("instances").join("CozySrc");
    let m = inst.join("minecraft");
    std::fs::create_dir_all(m.join("mods/.index"))?;
    std::fs::create_dir_all(m.join("saves/world"))?;
    std::fs::create_dir_all(m.join("logs"))?;
    std::fs::create_dir_all(m.join("crash-reports"))?;
    std::fs::create_dir_all(m.join("config"))?;

    std::fs::write(
        inst.join("instance.cfg"),
        "[General]\r\nConfigVersion=1.3\r\nname=\"Original Cozy\"\r\nOverrideMemory=false\r\nMaxMemAlloc=4096\r\n\r\n[UI]\r\nmods_Page\\Columns=@ByteArray(\\x00\\xff)\r\n",
    )?;
    std::fs::write(m.join("mods/jei.jar"), b"jei-bytes")?;
    std::fs::write(m.join("mods/neat.zip.disabled"), b"neat-bytes")?;
    std::fs::write(
        m.join("mods/.index/jei.pw.toml"),
        "filename = 'jei.jar'\nname = 'JEI'\n",
    )?;
    std::fs::write(m.join("saves/world/level.dat"), b"big-save")?;
    std::fs::write(m.join("logs/latest.log"), "log")?;
    std::fs::write(m.join("crash-reports/crash.txt"), "crash")?;
    std::fs::write(m.join("config/cfg.toml"), "a = 1\n")?;

    let data_dir = PrismDataDir::new_existing(root)?;
    Ok((temp, data_dir))
}

#[test]
fn two_key_live_write_protection_enforces_both_keys() -> Result<(), Box<dyn Error>> {
    let temp = TempDir::new()?;
    let appdata = temp.path().join("appdata");
    let live_dir = appdata.join("PrismLauncher");
    std::fs::create_dir_all(live_dir.join("instances"))?;
    let live_prism = PrismDataDir::new_existing(&live_dir)?;

    let missing_cli = WriteGuard::acquire(
        &live_prism,
        LockScope::LauncherMetadata,
        &WritePolicyContext {
            allow_live_writes: false,
            confirm_live: true,
            custom_appdata_dir: Some(appdata.clone()),
        },
    )
    .expect_err("must block live write without allow_live_writes");
    assert_eq!(missing_cli.class(), ErrorClass::LiveWriteBlocked);

    let missing_confirm = WriteGuard::acquire(
        &live_prism,
        LockScope::LauncherMetadata,
        &WritePolicyContext {
            allow_live_writes: true,
            confirm_live: false,
            custom_appdata_dir: Some(appdata.clone()),
        },
    )
    .expect_err("must block live write without confirm_live");
    assert_eq!(missing_confirm.class(), ErrorClass::LiveWriteBlocked);

    let allowed = WriteGuard::acquire(
        &live_prism,
        LockScope::LauncherMetadata,
        &WritePolicyContext {
            allow_live_writes: true,
            confirm_live: true,
            custom_appdata_dir: Some(appdata),
        },
    )?;
    assert!(allowed.is_live_target());
    Ok(())
}

#[test]
fn clone_instance_skips_saves_logs_updates_groups_and_blocks_escapes() -> Result<(), Box<dyn Error>>
{
    let (src_temp, src_dir) = setup_source_prism()?;
    let target_temp = TempDir::new()?;
    let target_dir = PrismDataDir::new_existing(target_temp.path())?;
    std::fs::write(
        target_dir.path().join("instgroups.json"),
        r#"{"formatVersion":"1","groups":{"Holiday":{"hidden":false,"instances":["Existing"]}}}"#,
    )?;

    let src_id = InstanceId::parse("CozySrc")?;
    let tgt_id = InstanceId::parse("CozySandbox")?;
    let guard = WriteGuard::acquire(
        &target_dir,
        LockScope::LauncherMetadata,
        &WritePolicyContext::default(),
    )?;

    let preview = clone_instance(
        CloneInstanceQuery {
            source_data_dir: &src_dir,
            source_instance_id: &src_id,
            target_data_dir: &target_dir,
            target_instance_id: &tgt_id,
            new_name: Some("Sandbox Copy"),
            group: Some("Holiday"),
            include_saves: false,
            include_logs: false,
            dry_run: true,
        },
        &guard,
    )?;
    assert!(preview.dry_run && !preview.applied);
    assert!(!target_dir.path().join("instances").exists());

    let applied = clone_instance(
        CloneInstanceQuery {
            source_data_dir: &src_dir,
            source_instance_id: &src_id,
            target_data_dir: &target_dir,
            target_instance_id: &tgt_id,
            new_name: Some("Sandbox Copy"),
            group: Some("Holiday"),
            include_saves: false,
            include_logs: false,
            dry_run: false,
        },
        &guard,
    )?;
    let dst = target_dir.path().join("instances/CozySandbox");
    assert!(applied.applied && applied.backup_path.is_some());
    assert!(!dst.join("minecraft/saves").exists() && !dst.join("minecraft/logs").exists());
    assert!(dst.join("minecraft/config/cfg.toml").is_file());

    let cfg_raw = std::fs::read_to_string(dst.join("instance.cfg"))?;
    assert_eq!(parse_instance_cfg_str(&cfg_raw).name.as_deref(), Some("Sandbox Copy"));
    let groups = read_instgroups(&target_dir.path().join("instgroups.json"))?;
    assert!(groups.groups["Holiday"].instances.contains(&"CozySandbox".to_string()));

    let dup_err = clone_instance(
        CloneInstanceQuery {
            source_data_dir: &src_dir,
            source_instance_id: &src_id,
            target_data_dir: &target_dir,
            target_instance_id: &tgt_id,
            new_name: None,
            group: None,
            include_saves: false,
            include_logs: false,
            dry_run: false,
        },
        &guard,
    )
    .expect_err("duplicate clone target must fail");
    assert_eq!(dup_err.class(), ErrorClass::InvalidInput);

    if cfg!(windows) {
        let outside = src_temp.path().join("outside_secret");
        std::fs::create_dir_all(&outside)?;
        std::fs::write(outside.join("secret.txt"), "nope")?;
        let junction = src_dir
            .path()
            .join("instances")
            .join("CozySrc")
            .join("minecraft")
            .join("config")
            .join("bad_link");
        let st = Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                &junction.to_string_lossy(),
                &outside.to_string_lossy(),
            ])
            .status()?;
        assert!(st.success());

        let tgt_junc = InstanceId::parse("CozyShouldFail")?;
        let esc_err = clone_instance(
            CloneInstanceQuery {
                source_data_dir: &src_dir,
                source_instance_id: &src_id,
                target_data_dir: &target_dir,
                target_instance_id: &tgt_junc,
                new_name: None,
                group: None,
                include_saves: false,
                include_logs: false,
                dry_run: true,
            },
            &guard,
        )
        .expect_err("junction escaping source instance must abort clone");
        assert_eq!(esc_err.class(), ErrorClass::PathViolation);
    }
    Ok(())
}

#[test]
fn toggle_mod_and_patch_config_preserve_metadata_and_backups() -> Result<(), Box<dyn Error>> {
    let (_temp, data_dir) = setup_source_prism()?;
    let id = InstanceId::parse("CozySrc")?;
    let inst_dir = data_dir.path().join("instances/CozySrc");

    let game_guard = WriteGuard::acquire(
        &data_dir,
        LockScope::InstanceGame(&inst_dir),
        &WritePolicyContext::default(),
    )?;
    let mod_file = ModFilename::parse("jei.jar")?;
    let toggled = toggle_mod(
        ToggleModQuery {
            data_dir: &data_dir,
            instance_id: &id,
            mod_filename: &mod_file,
            action: ModToggleAction::Disable,
            dry_run: false,
        },
        &game_guard,
    )?;
    assert!(toggled.applied && toggled.changed);
    assert_eq!(toggled.after_filename, "jei.jar.disabled");
    assert!(toggled.index_preserved);
    assert!(inst_dir.join("minecraft/mods/.index/jei.pw.toml").is_file());
    assert!(data_dir.path().join(BACKUP_ROOT_DIR).is_dir());

    std::fs::write(inst_dir.join("minecraft/mods/jei.jar"), b"duplicate")?;
    let coll_err = toggle_mod(
        ToggleModQuery {
            data_dir: &data_dir,
            instance_id: &id,
            mod_filename: &mod_file,
            action: ModToggleAction::Enable,
            dry_run: false,
        },
        &game_guard,
    )
    .expect_err("collision must be blocked");
    assert_eq!(coll_err.class(), ErrorClass::InvalidInput);

    let meta_guard = WriteGuard::acquire(
        &data_dir,
        LockScope::LauncherMetadata,
        &WritePolicyContext::default(),
    )?;
    let patched = patch_instance_config(
        PatchInstanceConfigQuery {
            data_dir: &data_dir,
            instance_id: &id,
            patch: InstanceConfigPatch {
                max_mem_alloc: Some(8192),
                pre_launch_command: Some("echo boot".to_string()),
                ..InstanceConfigPatch::default()
            },
            dry_run: false,
        },
        &meta_guard,
    )?;
    assert!(patched.applied && patched.changed);
    assert!(patched.high_sensitivity_keys.contains(&"PreLaunchCommand".to_string()));
    assert!(
        patched
            .masking_warnings
            .iter()
            .any(|w| w.contains("OverrideMemory=false"))
    );
    let updated_raw = std::fs::read_to_string(inst_dir.join("instance.cfg"))?;
    assert!(updated_raw.contains("\r\n") && updated_raw.contains("[UI]"));
    assert!(updated_raw.contains(r"mods_Page\Columns=@ByteArray(\x00\xff)"));
    assert!(patched.backup_path.is_some());

    let inj_err = patch_instance_config(
        PatchInstanceConfigQuery {
            data_dir: &data_dir,
            instance_id: &id,
            patch: InstanceConfigPatch {
                jvm_args: Some("-Xmx4G\nbad=1".to_string()),
                ..InstanceConfigPatch::default()
            },
            dry_run: true,
        },
        &meta_guard,
    )
    .expect_err("newline injection must fail");
    assert_eq!(inj_err.class(), ErrorClass::InvalidInput);
    Ok(())
}
