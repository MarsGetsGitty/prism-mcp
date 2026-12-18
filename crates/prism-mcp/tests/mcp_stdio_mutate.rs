use std::error::Error;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};
use tempfile::TempDir;

fn setup_two_sandboxes() -> Result<(TempDir, TempDir), Box<dyn Error>> {
    let src = TempDir::new()?;
    let dst = TempDir::new()?;
    let inst = src.path().join("instances").join("BasePack");
    std::fs::create_dir_all(inst.join("minecraft").join("mods").join(".index"))?;
    std::fs::create_dir_all(inst.join("minecraft").join("saves").join("world"))?;
    std::fs::write(
        inst.join("instance.cfg"),
        "[General]\nConfigVersion=1.3\nname=Base Pack\n\n[UI]\nmods_Page\\Columns=\"abc\"\n",
    )?;
    std::fs::write(
        inst.join("mmc-pack.json"),
        r#"{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.21.1"}]}"#,
    )?;
    std::fs::write(inst.join("minecraft").join("mods").join("jei.jar"), b"jar")?;
    std::fs::write(
        inst.join("minecraft").join("saves").join("world").join("level.dat"),
        b"save",
    )?;
    Ok((src, dst))
}

fn recv_json_line(rx: &mpsc::Receiver<String>) -> Result<Value, Box<dyn Error>> {
    let line = rx.recv_timeout(Duration::from_secs(10))?;
    Ok(serde_json::from_str(&line)?)
}

#[test]
fn stdio_child_process_runs_slice2_guarded_writes_end_to_end() -> Result<(), Box<dyn Error>> {
    let (src_dir, dst_dir) = setup_two_sandboxes()?;
    let mut child = Command::new(env!("CARGO_BIN_EXE_prism-mcp"))
        .args(["--prism-dir", &src_dir.path().to_string_lossy()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let mut stdin = child.stdin.take().ok_or("missing child stdin")?;
    let stdout = child.stdout.take().ok_or("missing child stdout")?;
    let (tx, rx) = mpsc::channel::<String>();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if !line.trim().is_empty() && tx.send(line).is_err() {
                break;
            }
        }
    });

    let send = |stdin: &mut std::process::ChildStdin, msg: Value| -> Result<(), Box<dyn Error>> {
        writeln!(stdin, "{}", serde_json::to_string(&msg)?)?;
        stdin.flush()?;
        Ok(())
    };

    send(
        &mut stdin,
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "mcp-mutate-test", "version": "0.1.0" }
            }
        }),
    )?;
    assert_eq!(recv_json_line(&rx)?["id"], 1);
    send(
        &mut stdin,
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    )?;

    send(
        &mut stdin,
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {
                "name": "clone_instance",
                "arguments": {
                    "source_instance_id": "BasePack",
                    "target_instance_id": "SandboxPack",
                    "target_data_dir": dst_dir.path().to_string_lossy(),
                    "dry_run": true
                }
            }
        }),
    )?;
    let dry_clone = recv_json_line(&rx)?;
    assert_ne!(dry_clone["result"]["isError"], true);
    assert!(!dst_dir.path().join("instances/SandboxPack").exists());

    send(
        &mut stdin,
        json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": {
                "name": "clone_instance",
                "arguments": {
                    "source_instance_id": "BasePack",
                    "target_instance_id": "SandboxPack",
                    "target_data_dir": dst_dir.path().to_string_lossy(),
                    "new_name": "Sandbox Copy",
                    "dry_run": false
                }
            }
        }),
    )?;
    let applied_clone = recv_json_line(&rx)?;
    assert_ne!(applied_clone["result"]["isError"], true);
    assert!(dst_dir.path().join("instances/SandboxPack/minecraft/mods/jei.jar").is_file());
    assert!(!dst_dir.path().join("instances/SandboxPack/minecraft/saves").exists());

    send(
        &mut stdin,
        json!({
            "jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": {
                "name": "clone_instance",
                "arguments": {
                    "source_instance_id": "BasePack",
                    "target_instance_id": "SandboxPack",
                    "target_data_dir": dst_dir.path().to_string_lossy()
                }
            }
        }),
    )?;
    let dup_clone = recv_json_line(&rx)?;
    assert_eq!(dup_clone["result"]["isError"], true);

    send(
        &mut stdin,
        json!({
            "jsonrpc": "2.0", "id": 5, "method": "tools/call",
            "params": {
                "name": "toggle_mod",
                "arguments": {
                    "data_dir": dst_dir.path().to_string_lossy(),
                    "instance_id": "SandboxPack",
                    "mod_filename": "jei.jar",
                    "action": "disable"
                }
            }
        }),
    )?;
    let toggled = recv_json_line(&rx)?;
    assert_ne!(toggled["result"]["isError"], true);
    assert!(dst_dir.path().join("instances/SandboxPack/minecraft/mods/jei.jar.disabled").is_file());

    send(
        &mut stdin,
        json!({
            "jsonrpc": "2.0", "id": 6, "method": "tools/call",
            "params": {
                "name": "patch_instance_config",
                "arguments": {
                    "data_dir": dst_dir.path().to_string_lossy(),
                    "instance_id": "SandboxPack",
                    "override_memory": true,
                    "max_mem_alloc": 6144
                }
            }
        }),
    )?;
    let patched = recv_json_line(&rx)?;
    assert_ne!(patched["result"]["isError"], true);

    drop(stdin);
    assert!(child.wait()?.success());
    reader.join().map_err(|_| "reader panicked")?;
    Ok(())
}
