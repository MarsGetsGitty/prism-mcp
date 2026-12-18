use std::error::Error;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};
use tempfile::TempDir;

fn setup_runner_prism() -> Result<(TempDir, std::path::PathBuf), Box<dyn Error>> {
    let temp = TempDir::new()?;
    let fake_exe = temp.path().join("prismlauncher.exe");
    std::fs::write(&fake_exe, b"fake-exe")?;

    let inst = temp.path().join("instances").join("PlayPack");
    std::fs::create_dir_all(inst.join("minecraft").join("logs"))?;
    std::fs::create_dir_all(inst.join("minecraft").join("crash-reports"))?;
    std::fs::write(inst.join("instance.cfg"), "[General]\nname=Play Pack\n")?;
    std::fs::write(
        inst.join("minecraft")
            .join("crash-reports")
            .join("crash-latest.txt"),
        "---- Minecraft Crash Report ----\nDescription: Stdio Test Crash\n",
    )?;
    Ok((temp, fake_exe))
}

fn recv_json_line(rx: &mpsc::Receiver<String>) -> Result<Value, Box<dyn Error>> {
    let line = rx.recv_timeout(Duration::from_secs(10))?;
    Ok(serde_json::from_str(&line)?)
}

#[test]
fn stdio_child_process_runs_slice3_runner_tools_cleanly() -> Result<(), Box<dyn Error>> {
    let (sandbox, fake_exe) = setup_runner_prism()?;
    let mut child = Command::new(env!("CARGO_BIN_EXE_prism-mcp"))
        .args([
            "--prism-dir",
            &sandbox.path().to_string_lossy(),
            "--prism-exe",
            &fake_exe.to_string_lossy(),
        ])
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
                "clientInfo": { "name": "mcp-runner-test", "version": "0.1.0" }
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
                "name": "launch_instance",
                "arguments": {
                    "instance_id": "PlayPack",
                    "offline_player": "TestPlayer",
                    "dry_run": true
                }
            }
        }),
    )?;
    let dry_launch = recv_json_line(&rx)?;
    assert_ne!(dry_launch["result"]["isError"], true);
    assert_eq!(dry_launch["result"]["structuredContent"]["dry_run"], true);

    send(
        &mut stdin,
        json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": {
                "name": "check_launch_status",
                "arguments": { "instance_id": "PlayPack" }
            }
        }),
    )?;
    let crashed = recv_json_line(&rx)?;
    assert_eq!(crashed["result"]["structuredContent"]["state"], "crashed");

    send(
        &mut stdin,
        json!({
            "jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": {
                "name": "check_launch_status",
                "arguments": {
                    "instance_id": "PlayPack",
                    "since_utc": "2099-01-01T00:00:00Z"
                }
            }
        }),
    )?;
    let filtered = recv_json_line(&rx)?;
    assert_eq!(
        filtered["result"]["structuredContent"]["state"],
        "not_running"
    );

    send(
        &mut stdin,
        json!({
            "jsonrpc": "2.0", "id": 5, "method": "tools/call",
            "params": {
                "name": "stop_instance",
                "arguments": { "instance_id": "PlayPack", "dry_run": true }
            }
        }),
    )?;
    let stopped = recv_json_line(&rx)?;
    assert_ne!(stopped["result"]["isError"], true);
    assert_eq!(
        stopped["result"]["structuredContent"]["running_before"],
        false
    );

    drop(stdin);
    assert!(child.wait()?.success());
    reader.join().map_err(|_| "reader panicked")?;
    Ok(())
}
