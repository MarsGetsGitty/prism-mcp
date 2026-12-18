use serde::Serialize;

use crate::error::PrismError;
use crate::formats::qt_ini::parse_instance_cfg_str;

/// Exact 13 PRD-allowlisted `[General]` configuration fields for `instance.cfg`.
#[derive(Debug, Clone, Default)]
pub struct InstanceConfigPatch {
    pub name: Option<String>,
    pub override_memory: Option<bool>,
    pub min_mem_alloc: Option<u64>,
    pub max_mem_alloc: Option<u64>,
    pub override_java_args: Option<bool>,
    pub jvm_args: Option<String>,
    pub override_commands: Option<bool>,
    pub pre_launch_command: Option<String>,
    pub post_exit_command: Option<String>,
    pub override_java_location: Option<bool>,
    pub automatic_java: Option<bool>,
    pub java_path: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConfigFieldDiff {
    pub key: String,
    pub old_value: Option<String>,
    pub new_value: String,
    pub high_sensitivity: bool,
}

#[derive(Debug, Clone)]
pub struct PatchedConfigOutput {
    pub content: String,
    pub changes: Vec<ConfigFieldDiff>,
    pub high_sensitivity_keys: Vec<String>,
    pub masking_warnings: Vec<String>,
    pub changed: bool,
}

struct PatchItem {
    key: &'static str,
    raw_value: String,
    formatted_value: String,
    high_sensitivity: bool,
}

pub fn apply_instance_cfg_patch(
    raw: &str,
    patch: &InstanceConfigPatch,
) -> Result<PatchedConfigOutput, PrismError> {
    let items = collect_patch_items(patch)?;
    if items.is_empty() {
        return Err(PrismError::InvalidInput(
            "patch_instance_config requires at least one allowlisted field".to_string(),
        ));
    }

    let line_ending = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let trailing_newline = raw.ends_with('\n');
    let mut lines: Vec<String> = if raw.is_empty() {
        Vec::new()
    } else {
        raw.split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
            .collect()
    };
    if trailing_newline && lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }

    let (gen_start, gen_end, has_general_header) = locate_general_span(&lines);
    let mut handled = vec![false; items.len()];
    let mut diffs = Vec::new();
    let mut high_sensitivity_keys = Vec::new();

    for line in &mut lines[gen_start..gen_end] {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key_trim = k.trim();
        if let Some((idx, item)) = items.iter().enumerate().find(|(_, it)| it.key == key_trim)
            && !handled[idx]
        {
            handled[idx] = true;
            let old_unquoted = unquote_qt(v.trim());
            let new_line = format!("{}={}", item.key, item.formatted_value);
            if *line != new_line {
                *line = new_line;
            }
            if old_unquoted != item.raw_value {
                if item.high_sensitivity {
                    high_sensitivity_keys.push(item.key.to_string());
                }
                diffs.push(ConfigFieldDiff {
                    key: item.key.to_string(),
                    old_value: Some(old_unquoted),
                    new_value: item.raw_value.clone(),
                    high_sensitivity: item.high_sensitivity,
                });
            }
        }
    }

    let mut to_insert = Vec::new();
    for (idx, item) in items.into_iter().enumerate() {
        if !handled[idx] {
            if item.high_sensitivity {
                high_sensitivity_keys.push(item.key.to_string());
            }
            diffs.push(ConfigFieldDiff {
                key: item.key.to_string(),
                old_value: None,
                new_value: item.raw_value,
                high_sensitivity: item.high_sensitivity,
            });
            to_insert.push(format!("{}={}", item.key, item.formatted_value));
        }
    }

    if !to_insert.is_empty() {
        let mut insert_pos = gen_end;
        while insert_pos > gen_start && lines[insert_pos - 1].trim().is_empty() {
            insert_pos -= 1;
        }
        let mut block = Vec::new();
        if !has_general_header && gen_end == 0 {
            block.push("[General]".to_string());
        }
        block.extend(to_insert);
        lines.splice(insert_pos..insert_pos, block);
    }

    let mut content = lines.join(line_ending);
    if trailing_newline || !content.is_empty() {
        content.push_str(line_ending);
    }
    let changed = content != raw;
    let masking_warnings = parse_instance_cfg_str(&content).masking_warnings;

    Ok(PatchedConfigOutput {
        content,
        changes: diffs,
        high_sensitivity_keys,
        masking_warnings,
        changed,
    })
}

fn locate_general_span(lines: &[String]) -> (usize, usize, bool) {
    let mut first_section = None;
    let mut general_header = None;
    let mut general_end = lines.len();

    for (i, line) in lines.iter().enumerate() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') && t.len() >= 2 {
            let name = &t[1..t.len() - 1];
            if first_section.is_none() {
                first_section = Some(i);
            }
            if general_header.is_some() {
                general_end = i;
                break;
            }
            if name.eq_ignore_ascii_case("General") {
                general_header = Some(i);
            }
        }
    }

    if let Some(hdr) = general_header {
        (hdr + 1, general_end, true)
    } else if let Some(first_sec) = first_section {
        (0, first_sec, false)
    } else {
        (0, lines.len(), false)
    }
}

fn collect_patch_items(patch: &InstanceConfigPatch) -> Result<Vec<PatchItem>, PrismError> {
    let mut items = Vec::new();
    push_str(&mut items, "name", patch.name.as_deref(), false)?;
    push_bool(&mut items, "OverrideMemory", patch.override_memory);
    push_u64(&mut items, "MinMemAlloc", patch.min_mem_alloc);
    push_u64(&mut items, "MaxMemAlloc", patch.max_mem_alloc);
    push_bool(&mut items, "OverrideJavaArgs", patch.override_java_args);
    push_str(&mut items, "JvmArgs", patch.jvm_args.as_deref(), true)?;
    push_bool(&mut items, "OverrideCommands", patch.override_commands);
    push_str(
        &mut items,
        "PreLaunchCommand",
        patch.pre_launch_command.as_deref(),
        true,
    )?;
    push_str(
        &mut items,
        "PostExitCommand",
        patch.post_exit_command.as_deref(),
        true,
    )?;
    push_bool(
        &mut items,
        "OverrideJavaLocation",
        patch.override_java_location,
    );
    push_bool(&mut items, "AutomaticJava", patch.automatic_java);
    push_str(&mut items, "JavaPath", patch.java_path.as_deref(), false)?;
    push_str(&mut items, "notes", patch.notes.as_deref(), false)?;
    Ok(items)
}

fn push_str(
    out: &mut Vec<PatchItem>,
    key: &'static str,
    val: Option<&str>,
    high_sensitivity: bool,
) -> Result<(), PrismError> {
    let Some(s) = val else { return Ok(()) };
    if s.contains(['\r', '\n', '\0']) {
        return Err(PrismError::InvalidInput(format!(
            "config field '{key}' cannot contain newlines or NUL bytes"
        )));
    }
    out.push(PatchItem {
        key,
        raw_value: s.to_string(),
        formatted_value: format_qt_string(s),
        high_sensitivity,
    });
    Ok(())
}

fn push_bool(out: &mut Vec<PatchItem>, key: &'static str, val: Option<bool>) {
    if let Some(b) = val {
        let s = if b { "true" } else { "false" }.to_string();
        out.push(PatchItem {
            key,
            raw_value: s.clone(),
            formatted_value: s,
            high_sensitivity: false,
        });
    }
}

fn push_u64(out: &mut Vec<PatchItem>, key: &'static str, val: Option<u64>) {
    if let Some(n) = val {
        let s = n.to_string();
        out.push(PatchItem {
            key,
            raw_value: s.clone(),
            formatted_value: s,
            high_sensitivity: false,
        });
    }
}

fn format_qt_string(s: &str) -> String {
    if s.is_empty() || s.contains([' ', '\t', '"', '\\', '=', ';', '#', ',']) {
        let escaped = s.replace('\\', r"\\").replace('"', r#"\""#);
        format!("\"{escaped}\"")
    } else {
        s.to_string()
    }
}

fn unquote_qt(raw: &str) -> String {
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        raw[1..raw.len() - 1]
            .replace(r#"\""#, "\"")
            .replace(r"\\", r"\")
    } else {
        raw.to_string()
    }
}
