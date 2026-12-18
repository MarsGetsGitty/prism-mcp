use std::error::Error;

use prism_core::paths::resolve_prism_exe_with;
use prism_core::policy::{LockScope, WriteGuard, WritePolicyContext};
use prism_core::runner::{
    CheckLaunchStatusQuery, FreshLogDigest, LaunchInstanceQuery, LaunchState, StopInstanceQuery,
    build_launch_args, check_launch_status, classify_launch_state, launch_instance, stop_instance,
};
use prism_core::{ErrorClass, InstanceId, PrismDataDir};
use tempfile::TempDir;

fn setup_runner_sandbox() -> Result<(TempDir, PrismDataDir), Box<dyn Error>> {
    let temp = TempDir::new()?;
    let root = temp.path();
    let inst = root.join("instances").join("RunPack");
    std::fs::create_dir_all(inst.join("minecraft").join("logs"))?;
    std::fs::create_dir_all(inst.join("minecraft").join("crash-reports"))?;
    std::fs::create_dir_all(root.join("logs"))?;
    std::fs::write(inst.join("instance.cfg"), "[General]\nname=Runner Pack\n")?;
    std::fs::write(
        inst.join("minecraft").join("logs").join("latest.log"),
        "[12:00:00] [main/INFO]: Starting\n[12:00:01] [main/ERROR]: ModLoadingException: Missing mod foo\n[12:00:02] [main/INFO]: Missing or unsupported mandatory dependencies: bar\n",
    )?;
    std::fs::write(
        inst.join("minecraft")
            .join("crash-reports")
            .join("crash-2026.txt"),
        "---- Minecraft Crash Report ----\nDescription: Mod loading error\n",
    )?;
    std::fs::write(
        root.join("logs").join("PrismLauncher-0.log"),
        "1.234 W Process exited with exit code 1.\n",
    )?;
    let data_dir = PrismDataDir::new_existing(root)?;
    Ok((temp, data_dir))
}

#[test]
fn build_launch_args_and_dry_run_validate_flags_and_live_gate() -> Result<(), Box<dyn Error>> {
    let (temp, data_dir) = setup_runner_sandbox()?;
    let id = InstanceId::parse("RunPack")?;
    let fake_exe = temp.path().join("prismlauncher.exe");
    std::fs::write(&fake_exe, b"exe")?;

    let query = LaunchInstanceQuery {
        data_dir: &data_dir,
        instance_id: &id,
        prism_exe_override: Some(&fake_exe),
        offline_player: Some("CozyPlayer"),
        profile: Some("Main"),
        server: Some("play.example.com"),
        world: Some("WinterWorld"),
        show_window: true,
        dry_run: true,
    };
    let args = build_launch_args(&query)?;
    assert_eq!(args[0], "-d");
    assert_eq!(args[2], "--launch");
    assert_eq!(args[3], "RunPack");
    assert!(args.windows(2).any(|w| w == ["--offline", "CozyPlayer"]));
    assert!(args.windows(2).any(|w| w == ["--profile", "Main"]));
    assert!(args.windows(2).any(|w| w == ["--server", "play.example.com"]));
    assert!(args.windows(2).any(|w| w == ["--world", "WinterWorld"]));
    assert!(args.iter().any(|a| a == "--show-window"));

    let inst_dir = data_dir.path().join("instances/RunPack");
    let guard = WriteGuard::acquire(
        &data_dir,
        LockScope::InstanceGame(&inst_dir),
        &WritePolicyContext::default(),
    )?;
    let res = launch_instance(query, &guard)?;
    assert!(res.dry_run && !res.applied && res.spawned_pid.is_none());
    assert!(res.launched_at_utc.ends_with('Z'));

    let bad_query = LaunchInstanceQuery {
        data_dir: &data_dir,
        instance_id: &id,
        prism_exe_override: Some(&fake_exe),
        offline_player: Some("bad\nplayer"),
        profile: None,
        server: None,
        world: None,
        show_window: false,
        dry_run: true,
    };
    let inj_err = build_launch_args(&bad_query).expect_err("newline in arg must fail");
    assert_eq!(inj_err.class(), ErrorClass::InvalidInput);
    assert!(resolve_prism_exe_with(None, None, None, None, None).is_none());

    let app_temp = TempDir::new()?;
    let live_dir = app_temp.path().join("PrismLauncher");
    std::fs::create_dir_all(live_dir.join("instances/LivePack"))?;
    let live_prism = PrismDataDir::new_existing(&live_dir)?;
    let live_err = WriteGuard::acquire(
        &live_prism,
        LockScope::LauncherMetadata,
        &WritePolicyContext {
            allow_live_writes: true,
            confirm_live: false,
            custom_appdata_dir: Some(app_temp.path().to_path_buf()),
        },
    )
    .expect_err("live launch without confirm_live must fail");
    assert_eq!(live_err.class(), ErrorClass::LiveWriteBlocked);
    Ok(())
}

#[test]
fn check_launch_status_classifies_all_states_and_filters_stale_mtime() -> Result<(), Box<dyn Error>>
{
    let (_temp, data_dir) = setup_runner_sandbox()?;
    let id = InstanceId::parse("RunPack")?;

    let crashed = check_launch_status(CheckLaunchStatusQuery {
        data_dir: &data_dir,
        instance_id: &id,
        since_utc: None,
        tail_lines: Some(50),
    })?;
    assert_eq!(crashed.state, LaunchState::Crashed);
    assert!(crashed.untrusted_external_data);
    assert!(crashed.crash_report.is_some());
    let latest = crashed.latest_log.ok_or("missing latest_log")?;
    assert!(latest.error_clues.iter().any(|c| c.contains("ModLoadingException")));

    let future = check_launch_status(CheckLaunchStatusQuery {
        data_dir: &data_dir,
        instance_id: &id,
        since_utc: Some("2099-01-01T00:00:00Z"),
        tail_lines: None,
    })?;
    assert_eq!(future.state, LaunchState::NotRunning);
    assert!(future.crash_report.is_none() && future.latest_log.is_none());

    let bad_ts = check_launch_status(CheckLaunchStatusQuery {
        data_dir: &data_dir,
        instance_id: &id,
        since_utc: Some("not-a-timestamp"),
        tail_lines: None,
    })
    .expect_err("invalid since_utc must fail");
    assert_eq!(bad_ts.class(), ErrorClass::InvalidInput);

    let clean_digest = FreshLogDigest {
        source: "latest_log".to_string(),
        path: "latest.log".to_string(),
        modified_utc: None,
        error_clues: Vec::new(),
        tail_excerpt: "[12:00:05] [Server thread/INFO]: Stopping!".to_string(),
    };
    assert_eq!(
        classify_launch_state(true, false, false, None, None),
        LaunchState::Running
    );
    assert_eq!(
        classify_launch_state(false, true, false, None, None),
        LaunchState::Starting
    );
    assert_eq!(
        classify_launch_state(false, true, false, Some(&clean_digest), None),
        LaunchState::ExitedCleanly
    );
    assert_eq!(
        classify_launch_state(false, false, true, None, None),
        LaunchState::Crashed
    );
    assert_eq!(
        classify_launch_state(false, false, false, None, None),
        LaunchState::NotRunning
    );
    Ok(())
}

#[test]
fn stop_instance_handles_clean_noop_and_live_gate() -> Result<(), Box<dyn Error>> {
    let (_temp, data_dir) = setup_runner_sandbox()?;
    let id = InstanceId::parse("RunPack")?;
    let guard = WriteGuard::acquire(
        &data_dir,
        LockScope::LiveGateOnly,
        &WritePolicyContext::default(),
    )?;

    let res = stop_instance(
        StopInstanceQuery {
            data_dir: &data_dir,
            instance_id: &id,
            force: false,
            dry_run: true,
        },
        &guard,
    )?;
    assert!(!res.running_before && !res.applied && res.matched_pids.is_empty());

    let app_temp = TempDir::new()?;
    let live_dir = app_temp.path().join("PrismLauncher");
    std::fs::create_dir_all(live_dir.join("instances/RunPack"))?;
    let live_prism = PrismDataDir::new_existing(&live_dir)?;
    let blocked = WriteGuard::acquire(
        &live_prism,
        LockScope::LiveGateOnly,
        &WritePolicyContext {
            allow_live_writes: false,
            confirm_live: false,
            custom_appdata_dir: Some(app_temp.path().to_path_buf()),
        },
    )
    .expect_err("stop_instance must enforce Two-Key Live Check");
    assert_eq!(blocked.class(), ErrorClass::LiveWriteBlocked);
    Ok(())
}

#[test]
#[ignore = "opt-in real prismlauncher.exe host discovery check"]
fn opt_in_host_prism_launcher_exe_detection() -> Result<(), Box<dyn Error>> {
    let found = prism_core::paths::resolve_prism_exe(None)
        .ok_or("prismlauncher.exe not found on host")?;
    assert!(found.is_file());
    Ok(())
}
