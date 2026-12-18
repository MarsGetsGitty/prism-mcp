pub mod inspect;
pub mod inspect_dto;
pub mod mutate;
pub mod mutate_dto;
pub mod runner;
pub mod runner_dto;

use std::path::Path;

use prism_core::paths::resolve_default_data_dir;
use prism_core::{PrismDataDir, PrismError};
use rmcp::ErrorData;
use rmcp::model::{CallToolResult, ContentBlock};
use serde::Serialize;

use crate::error_map::{blocking_join_error_result, domain_error_result};
use crate::server::ServerRuntimeConfig;

pub(crate) fn resolve_data_dir(
    cfg: &ServerRuntimeConfig,
    override_str: Option<&str>,
) -> Result<PrismDataDir, PrismError> {
    if let Some(raw) = override_str {
        PrismDataDir::new_existing(Path::new(raw))
    } else {
        resolve_default_data_dir(cfg.default_data_dir.as_deref())
    }
}

pub(crate) fn to_success_result<T: Serialize>(
    tool: &str,
    value: &T,
) -> Result<CallToolResult, ErrorData> {
    let json_val = serde_json::to_value(value).map_err(|err| {
        ErrorData::internal_error(format!("failed to serialize output for {tool}: {err}"), None)
    })?;
    let text = serde_json::to_string_pretty(&json_val).map_err(|err| {
        ErrorData::internal_error(format!("failed to format JSON output for {tool}: {err}"), None)
    })?;
    let mut res = CallToolResult::success(vec![ContentBlock::text(text)]);
    res.structured_content = Some(json_val);
    Ok(res)
}

pub(crate) async fn run_blocking_tool<F, T>(
    tool: &'static str,
    work: F,
) -> Result<CallToolResult, ErrorData>
where
    F: FnOnce() -> Result<T, PrismError> + Send + 'static,
    T: Serialize + Send + 'static,
{
    match tokio::task::spawn_blocking(work).await {
        Ok(Ok(val)) => to_success_result(tool, &val),
        Ok(Err(err)) => Ok(domain_error_result(tool, &err)),
        Err(join_err) => Ok(blocking_join_error_result(tool, &join_err.to_string())),
    }
}
