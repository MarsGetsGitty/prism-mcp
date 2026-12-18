use std::sync::Arc;

use prism_core::inspect::{
    ListInstancesQuery, ListModsQuery, ReadInstanceFileQuery, ReadLogsQuery, inspect_instance,
    list_instances, list_mods, read_instance_file, read_logs,
};
use prism_core::{InstanceId, SafeRelPath};
use rmcp::ErrorData;
use rmcp::model::CallToolResult;

use crate::server::ServerRuntimeConfig;
use crate::tools::inspect_dto::{
    InspectInstanceArgs, ListInstancesArgs, ListModsArgs, ReadInstanceFileArgs, ReadLogsArgs,
};
use crate::tools::{resolve_data_dir, run_blocking_tool};

pub async fn handle_list_instances(
    cfg: Arc<ServerRuntimeConfig>,
    args: ListInstancesArgs,
) -> Result<CallToolResult, ErrorData> {
    run_blocking_tool("list_instances", move || {
        let data_dir = resolve_data_dir(&cfg, args.data_dir.as_deref())?;
        list_instances(ListInstancesQuery {
            data_dir: &data_dir,
            group: args.group.as_deref(),
            name_filter: args.name_filter.as_deref(),
            limit: args.limit,
            offset: args.offset,
        })
    })
    .await
}

pub async fn handle_inspect_instance(
    cfg: Arc<ServerRuntimeConfig>,
    args: InspectInstanceArgs,
) -> Result<CallToolResult, ErrorData> {
    run_blocking_tool("inspect_instance", move || {
        let data_dir = resolve_data_dir(&cfg, args.data_dir.as_deref())?;
        let id = InstanceId::parse(&args.instance_id)?;
        inspect_instance(&data_dir, &id)
    })
    .await
}

pub async fn handle_list_mods(
    cfg: Arc<ServerRuntimeConfig>,
    args: ListModsArgs,
) -> Result<CallToolResult, ErrorData> {
    run_blocking_tool("list_mods", move || {
        let data_dir = resolve_data_dir(&cfg, args.data_dir.as_deref())?;
        let id = InstanceId::parse(&args.instance_id)?;
        list_mods(ListModsQuery {
            data_dir: &data_dir,
            instance_id: &id,
            status: args.status.into(),
            source: args.source.into(),
            patterns: args.patterns,
            limit: args.limit,
            offset: args.offset,
        })
    })
    .await
}

pub async fn handle_read_logs(
    cfg: Arc<ServerRuntimeConfig>,
    args: ReadLogsArgs,
) -> Result<CallToolResult, ErrorData> {
    run_blocking_tool("read_logs", move || {
        let data_dir = resolve_data_dir(&cfg, args.data_dir.as_deref())?;
        let id = InstanceId::parse(&args.instance_id)?;
        read_logs(ReadLogsQuery {
            data_dir: &data_dir,
            instance_id: &id,
            source: args.source.into(),
            log_file: args.log_file.as_deref(),
            list_available: args.list_available,
            errors_only: args.errors_only,
            pattern: args.pattern.as_deref(),
            start_line: args.start_line,
            tail_lines: args.tail_lines,
            max_lines: args.max_lines,
        })
    })
    .await
}

pub async fn handle_read_instance_file(
    cfg: Arc<ServerRuntimeConfig>,
    args: ReadInstanceFileArgs,
) -> Result<CallToolResult, ErrorData> {
    run_blocking_tool("read_instance_file", move || {
        let data_dir = resolve_data_dir(&cfg, args.data_dir.as_deref())?;
        let id = InstanceId::parse(&args.instance_id)?;
        let rel = SafeRelPath::parse(&args.relative_path)?;
        read_instance_file(ReadInstanceFileQuery {
            data_dir: &data_dir,
            instance_id: &id,
            relative_path: &rel,
            start_line: args.start_line,
            max_lines: args.max_lines,
        })
    })
    .await
}
