use std::error::Error;

use prism_core::PrismError;
use prism_mcp::error_map::{domain_error_result, format_tool_error_text};
use prism_mcp::tools::inspect_dto::{
    InspectInstanceArgs, ListInstancesArgs, ListModsArgs, ReadInstanceFileArgs, ReadLogsArgs,
};
use prism_mcp::tools::mutate_dto::{CloneInstanceArgs, PatchInstanceConfigArgs, ToggleModArgs};
use prism_mcp::tools::runner_dto::{CheckLaunchStatusArgs, LaunchInstanceArgs, StopInstanceArgs};
use schemars::schema_for;
use serde_json::Value;

fn assert_flat_schema(name: &str, val: &Value) -> Result<(), Box<dyn Error>> {
    let serialized = serde_json::to_string(val)?;
    let obj = val
        .as_object()
        .ok_or("root schema must be a JSON object")?;
    assert!(
        !obj.contains_key("oneOf") && !obj.contains_key("anyOf"),
        "{name} must not have top-level oneOf/anyOf unions: {serialized}"
    );
    assert!(
        !serialized.contains("\"$recursiveRef\""),
        "{name} contains $recursiveRef: {serialized}"
    );
    if let Some(defs) = obj.get("$defs").and_then(Value::as_object) {
        for (def_name, def_val) in defs {
            let is_flat_enum = def_val.get("type").and_then(Value::as_str) == Some("string")
                && def_val.get("enum").and_then(Value::as_array).is_some();
            assert!(
                is_flat_enum,
                "{name} $defs.{def_name} must be a flat string enum: {def_val}"
            );
        }
    }
    Ok(())
}

#[test]
fn dto_schemas_are_flat_and_non_recursive() -> Result<(), Box<dyn Error>> {
    let s1 = serde_json::to_value(schema_for!(ListInstancesArgs))?;
    let s2 = serde_json::to_value(schema_for!(InspectInstanceArgs))?;
    let s3 = serde_json::to_value(schema_for!(ListModsArgs))?;
    let s4 = serde_json::to_value(schema_for!(ReadLogsArgs))?;
    let s5 = serde_json::to_value(schema_for!(ReadInstanceFileArgs))?;
    let s6 = serde_json::to_value(schema_for!(CloneInstanceArgs))?;
    let s7 = serde_json::to_value(schema_for!(ToggleModArgs))?;
    let s8 = serde_json::to_value(schema_for!(PatchInstanceConfigArgs))?;
    let s9 = serde_json::to_value(schema_for!(LaunchInstanceArgs))?;
    let s10 = serde_json::to_value(schema_for!(CheckLaunchStatusArgs))?;
    let s11 = serde_json::to_value(schema_for!(StopInstanceArgs))?;

    assert_flat_schema("ListInstancesArgs", &s1)?;
    assert_flat_schema("InspectInstanceArgs", &s2)?;
    assert_flat_schema("ListModsArgs", &s3)?;
    assert_flat_schema("ReadLogsArgs", &s4)?;
    assert_flat_schema("ReadInstanceFileArgs", &s5)?;
    assert_flat_schema("CloneInstanceArgs", &s6)?;
    assert_flat_schema("ToggleModArgs", &s7)?;
    assert_flat_schema("PatchInstanceConfigArgs", &s8)?;
    assert_flat_schema("LaunchInstanceArgs", &s9)?;
    assert_flat_schema("CheckLaunchStatusArgs", &s10)?;
    assert_flat_schema("StopInstanceArgs", &s11)?;
    Ok(())
}

#[test]
fn error_map_formats_canonical_text_envelope() -> Result<(), Box<dyn Error>> {
    let err = PrismError::AccountFirewallBlocked("accounts.json".to_string());
    let text = format_tool_error_text("read_instance_file", &err);
    assert!(text.starts_with("ERROR: tool=read_instance_file class=account_firewall_blocked\n"));
    assert!(text.contains("\nReason: "));
    assert!(text.contains("\nHint: "));

    let res = domain_error_result("read_instance_file", &err);
    assert_eq!(res.is_error, Some(true));
    assert!(!res.content.is_empty());
    Ok(())
}
