use std::sync::Arc;

use prism_core::InstanceId;
use prism_core::paths::resolve_instance_dir;
use prism_core::policy::{LockScope, WriteGuard, WritePolicyContext};
use prism_core::runner::{
    CheckLaunchStatusQuery, LaunchInstanceQuery, StopInstanceQuery, check_launch_status,
    launch_instance, stop_instance,
};
use rmcp::ErrorData;
use rmcp::model::CallToolResult;

use crate::server::ServerRuntimeConfig;
use crate::tools::runner_dto::{CheckLaunchStatusArgs, LaunchInstanceArgs, StopInstanceArgs};
use crate::tools::{resolve_data_dir, run_blocking_tool};

pub async fn handle_launch_instance(
    cfg: Arc<ServerRuntimeConfig>,
    args: LaunchInstanceArgs,
) -> Result<CallToolResult, ErrorData> {
    run_blocking_tool("launch_instance", move || {
        let data_dir = resolve_data_dir(&cfg, args.data_dir.as_deref())?;
        let instance_id = InstanceId::parse(&args.instance_id)?;
        let instance_dir = resolve_instance_dir(&data_dir, &instance_id)?;

        let policy = WritePolicyContext {
            allow_live_writes: cfg.allow_live_writes,
            confirm_live: args.confirm_live,
            custom_appdata_dir: None,
        };
        let guard =
            WriteGuard::acquire(&data_dir, LockScope::InstanceGame(&instance_dir), &policy)?;

        launch_instance(
            LaunchInstanceQuery {
                data_dir: &data_dir,
                instance_id: &instance_id,
                prism_exe_override: cfg.prism_exe.as_deref(),
                offline_player: args.offline_player.as_deref(),
                profile: args.profile.as_deref(),
                server: args.server.as_deref(),
                world: args.world.as_deref(),
                show_window: args.show_window,
                dry_run: args.dry_run,
            },
            &guard,
        )
    })
    .await
}

pub async fn handle_check_launch_status(
    cfg: Arc<ServerRuntimeConfig>,
    args: CheckLaunchStatusArgs,
) -> Result<CallToolResult, ErrorData> {
    run_blocking_tool("check_launch_status", move || {
        let data_dir = resolve_data_dir(&cfg, args.data_dir.as_deref())?;
        let instance_id = InstanceId::parse(&args.instance_id)?;
        check_launch_status(CheckLaunchStatusQuery {
            data_dir: &data_dir,
            instance_id: &instance_id,
            since_utc: args.since_utc.as_deref(),
            tail_lines: args.tail_lines,
        })
    })
    .await
}

pub async fn handle_stop_instance(
    cfg: Arc<ServerRuntimeConfig>,
    args: StopInstanceArgs,
) -> Result<CallToolResult, ErrorData> {
    run_blocking_tool("stop_instance", move || {
        let data_dir = resolve_data_dir(&cfg, args.data_dir.as_deref())?;
        let instance_id = InstanceId::parse(&args.instance_id)?;
        let policy = WritePolicyContext {
            allow_live_writes: cfg.allow_live_writes,
            confirm_live: args.confirm_live,
            custom_appdata_dir: None,
        };
        let guard = WriteGuard::acquire(&data_dir, LockScope::LiveGateOnly, &policy)?;

        stop_instance(
            StopInstanceQuery {
                data_dir: &data_dir,
                instance_id: &instance_id,
                force: args.force,
                dry_run: args.dry_run,
            },
            &guard,
        )
    })
    .await
}
