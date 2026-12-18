use prism_core::PrismError;
use rmcp::model::{CallToolResult, ContentBlock};

/// Formats an operational/policy error in canonical `(tool, class, reason, hint)` text form.
pub fn format_tool_error_text(tool_name: &str, err: &PrismError) -> String {
    format!(
        "ERROR: tool={} class={}\nReason: {}\nHint: {}",
        tool_name,
        err.class(),
        err,
        err.remediation_hint()
    )
}

pub fn domain_error_result(tool_name: &str, err: &PrismError) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(format_tool_error_text(tool_name, err))])
}

pub fn blocking_join_error_result(tool_name: &str, detail: &str) -> CallToolResult {
    let text = format!(
        "ERROR: tool={tool_name} class=unavailable\nReason: background task failed: {detail}\nHint: Retry the tool call or inspect server stderr logs."
    );
    CallToolResult::error(vec![ContentBlock::text(text)])
}
