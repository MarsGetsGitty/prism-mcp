use std::error::Error;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};
use tempfile::TempDir;

fn setup_sandbox_prism() -> Result<TempDir, Box<dyn Error>> {
    let temp = TempDir::new()?;
    let inst = temp.path().join("instances/DemoPack");
    std::fs::create_dir_all(inst.join("minecraft/mods/.index"))?;
    std::fs::create_dir_all(inst.join("minecraft/logs"))?;
    std::fs::create_dir_all(inst.join("minecraft/config"))?;
    std::fs::write(inst.join("instance.cfg"), "[General]\nname=Demo Pack\n")?;
    std::fs::write(
        inst.join("mmc-pack.json"),
        r#"{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.21.1"},{"uid":"net.fabricmc.fabric-loader","version":"0.16.9"}]}"#,
    )?;
    std::fs::write(inst.join("minecraft/mods/fabric-api.jar"), b"jar")?;
    std::fs::write(
        inst.join("minecraft/logs/latest.log"),
        "[10:00:00] [main/INFO]: Booted\n[10:00:01] [main/ERROR]: Sample error line\n",
    )?;
    std::fs::write(
        inst.join("minecraft/config/demo.toml"),
        "enabled = true\ncount = 42\n",
    )?;
    Ok(temp)
}

fn recv_json_line(rx: &mpsc::Receiver<String>) -> Result<Value, Box<dyn Error>> {
    let line = rx.recv_timeout(Duration::from_secs(10))?;
    let val: Value = serde_json::from_str(&line)?;
    Ok(val)
}

#[test]
fn stdio_child_process_serves_all_five_inspect_tools_cleanly() -> Result<(), Box<dyn Error>> {
    let sandbox = setup_sandbox_prism()?;
    let bin = env!("CARGO_BIN_EXE_prism-mcp");

    let mut child = Command::new(bin)
        .args(["--prism-dir", &sandbox.path().to_string_lossy()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let mut stdin = child.stdin.take().ok_or("missing child stdin")?;
    let stdout = child.stdout.take().ok_or("missing child stdout")?;
    let stderr = child.stderr.take().ok_or("missing child stderr")?;

    let (tx, rx) = mpsc::channel::<String>();
    let reader_handle = std::thread::spawn(move || {
        let br = BufReader::new(stdout);
        for line in br.lines().map_while(Result::ok) {
            if !line.trim().is_empty() && tx.send(line).is_err() {
                break;
            }
        }
    });

    let send = |stdin: &mut std::process::ChildStdin, msg: Value| -> Result<(), Box<dyn Error>> {
        let s = serde_json::to_string(&msg)?;
        writeln!(stdin, "{s}")?;
        stdin.flush()?;
        Ok(())
    };

    send(
        &mut stdin,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "mcp-test", "version": "0.1.0" }
            }
        }),
    )?;
    let init_resp = recv_json_line(&rx)?;
    assert_eq!(init_resp["id"], 1);
    assert_eq!(init_resp["result"]["serverInfo"]["name"], "prism-mcp");

    send(
        &mut stdin,
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    )?;

    send(
        &mut stdin,
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }),
    )?;
    let list_resp = recv_json_line(&rx)?;
    let tools = list_resp["result"]["tools"]
        .as_array()
        .ok_or("tools array missing")?;
    assert_eq!(tools.len(), 11);
    for t in tools {
        let name = t["name"].as_str().ok_or("tool name missing")?;
        let expected_ro = !matches!(
            name,
            "clone_instance"
                | "toggle_mod"
                | "patch_instance_config"
                | "launch_instance"
                | "stop_instance"
        );
        assert_eq!(t["annotations"]["readOnlyHint"], expected_ro);
        assert_eq!(
            t["annotations"]["destructiveHint"],
            name == "stop_instance"
        );
    }

    let calls = vec![
        (3, "list_instances", json!({})),
        (4, "inspect_instance", json!({ "instance_id": "DemoPack" })),
        (5, "list_mods", json!({ "instance_id": "DemoPack", "patterns": ["fabric"] })),
        (6, "read_logs", json!({ "instance_id": "DemoPack", "errors_only": true })),
        (7, "read_instance_file", json!({ "instance_id": "DemoPack", "relative_path": "config/demo.toml" })),
    ];
    for (id, name, args) in calls {
        send(
            &mut stdin,
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "tools/call",
                "params": { "name": name, "arguments": args }
            }),
        )?;
        let resp = recv_json_line(&rx)?;
        assert_eq!(resp["id"], id);
        assert_ne!(resp["result"]["isError"], true, "{name} failed: {resp}");
    }

    send(
        &mut stdin,
        json!({
            "jsonrpc": "2.0",
            "id": 8,
            "method": "tools/call",
            "params": {
                "name": "read_instance_file",
                "arguments": { "instance_id": "accounts", "relative_path": "config/demo.toml" }
            }
        }),
    )?;
    let err_resp = recv_json_line(&rx)?;
    assert_eq!(err_resp["result"]["isError"], true);
    let err_text = err_resp["result"]["content"][0]["text"]
        .as_str()
        .ok_or("missing error text")?;
    assert!(err_text.starts_with("ERROR: tool=read_instance_file class="));

    drop(stdin);
    let status = child.wait()?;
    assert!(status.success(), "child exited with {status}");
    reader_handle
        .join()
        .map_err(|_| "stdout reader thread panicked")?;

    let mut stderr_str = String::new();
    std::io::Read::read_to_string(&mut BufReader::new(stderr), &mut stderr_str)?;
    assert!(stderr_str.contains("starting prism-mcp stdio server"));
    Ok(())
}
