use std::path::Path;
use std::sync::Arc;

use prism_core::formats::qt_ini_patch::InstanceConfigPatch;
use prism_core::mutate::{
    CloneInstanceQuery, PatchInstanceConfigQuery, ToggleModQuery, clone_instance,
    patch_instance_config, toggle_mod,
};
use prism_core::paths::resolve_instance_dir;
use prism_core::policy::{LockScope, WriteGuard, WritePolicyContext};
use prism_core::{InstanceId, ModFilename, PrismDataDir};
use rmcp::ErrorData;
use rmcp::model::CallToolResult;

use crate::server::ServerRuntimeConfig;
use crate::tools::mutate_dto::{CloneInstanceArgs, PatchInstanceConfigArgs, ToggleModArgs};
use crate::tools::{resolve_data_dir, run_blocking_tool};

pub async fn handle_clone_instance(
    cfg: Arc<ServerRuntimeConfig>,
    args: CloneInstanceArgs,
) -> Result<CallToolResult, ErrorData> {
    run_blocking_tool("clone_instance", move || {
        let source_data_dir = resolve_data_dir(&cfg, args.source_data_dir.as_deref())?;
        let target_data_dir = PrismDataDir::new_existing(Path::new(&args.target_data_dir))?;
        let source_id = InstanceId::parse(&args.source_instance_id)?;
        let target_id = InstanceId::parse(&args.target_instance_id)?;

        let policy = WritePolicyContext {
            allow_live_writes: cfg.allow_live_writes,
            confirm_live: args.confirm_live,
            custom_appdata_dir: None,
        };
        let guard = WriteGuard::acquire(&target_data_dir, LockScope::LauncherMetadata, &policy)?;

        clone_instance(
            CloneInstanceQuery {
                source_data_dir: &source_data_dir,
                source_instance_id: &source_id,
                target_data_dir: &target_data_dir,
                target_instance_id: &target_id,
                new_name: args.new_name.as_deref(),
                group: args.group.as_deref(),
                include_saves: args.include_saves,
                include_logs: args.include_logs,
                dry_run: args.dry_run,
            },
            &guard,
        )
    })
    .await
}

pub async fn handle_toggle_mod(
    cfg: Arc<ServerRuntimeConfig>,
    args: ToggleModArgs,
) -> Result<CallToolResult, ErrorData> {
    run_blocking_tool("toggle_mod", move || {
        let data_dir = resolve_data_dir(&cfg, args.data_dir.as_deref())?;
        let instance_id = InstanceId::parse(&args.instance_id)?;
        let mod_filename = ModFilename::parse(&args.mod_filename)?;
        let instance_dir = resolve_instance_dir(&data_dir, &instance_id)?;

        let policy = WritePolicyContext {
            allow_live_writes: cfg.allow_live_writes,
            confirm_live: args.confirm_live,
            custom_appdata_dir: None,
        };
        let guard =
            WriteGuard::acquire(&data_dir, LockScope::InstanceGame(&instance_dir), &policy)?;

        toggle_mod(
            ToggleModQuery {
                data_dir: &data_dir,
                instance_id: &instance_id,
                mod_filename: &mod_filename,
                action: args.action.into(),
                dry_run: args.dry_run,
            },
            &guard,
        )
    })
    .await
}

pub async fn handle_patch_instance_config(
    cfg: Arc<ServerRuntimeConfig>,
    args: PatchInstanceConfigArgs,
) -> Result<CallToolResult, ErrorData> {
    run_blocking_tool("patch_instance_config", move || {
        let data_dir = resolve_data_dir(&cfg, args.data_dir.as_deref())?;
        let instance_id = InstanceId::parse(&args.instance_id)?;
        let policy = WritePolicyContext {
            allow_live_writes: cfg.allow_live_writes,
            confirm_live: args.confirm_live,
            custom_appdata_dir: None,
        };
        let guard = WriteGuard::acquire(&data_dir, LockScope::LauncherMetadata, &policy)?;

        let patch = InstanceConfigPatch {
            name: args.name,
            override_memory: args.override_memory,
            min_mem_alloc: args.min_mem_alloc,
            max_mem_alloc: args.max_mem_alloc,
            override_java_args: args.override_java_args,
            jvm_args: args.jvm_args,
            override_commands: args.override_commands,
            pre_launch_command: args.pre_launch_command,
            post_exit_command: args.post_exit_command,
            override_java_location: args.override_java_location,
            automatic_java: args.automatic_java,
            java_path: args.java_path,
            notes: args.notes,
        };

        patch_instance_config(
            PatchInstanceConfigQuery {
                data_dir: &data_dir,
                instance_id: &instance_id,
                patch,
                dry_run: args.dry_run,
            },
            &guard,
        )
    })
    .await
}
