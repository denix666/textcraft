use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

struct McpClient {
    child: Child,
    input: ChildStdin,
    replies: Receiver<Value>,
    id: u64,
}

impl McpClient {
    fn start() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_textcraft-cli"))
            .arg("mcp")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        let (sender, replies) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let line = line.unwrap();
                let value = serde_json::from_str(&line).unwrap();
                if sender.send(value).is_err() {
                    break;
                }
            }
        });
        let mut client = Self {
            child,
            input,
            replies,
            id: 0,
        };
        let reply=client.request("initialize",json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"textcraft-tests","version":"1"}}));
        assert_eq!(reply["result"]["serverInfo"]["name"], "textcraft");
        client.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        client
    }

    fn send(&mut self, value: Value) {
        writeln!(self.input, "{value}").unwrap();
        self.input.flush().unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        self.send(json!({"jsonrpc":"2.0","id":self.id,"method":method,"params":params}));
        loop {
            let value = self
                .replies
                .recv_timeout(Duration::from_secs(10))
                .expect("MCP response timed out");
            if value.get("id") == Some(&json!(self.id)) {
                return value;
            }
        }
    }

    fn tool(&mut self, name: &str, arguments: Value) -> Value {
        self.request("tools/call", json!({"name":name,"arguments":arguments}))
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn mcp_negotiates_and_exposes_the_registry() {
    let mut client = McpClient::start();
    let list = client.request("tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(
        tools.len(),
        textcraft_core::engine::commands()
            .iter()
            .filter(|spec| !spec.requires_gui)
            .count()
    );
    assert!(tools.iter().any(|tool| tool["name"] == "edit.insertText"));
    let inspect = client.tool("document.inspect", json!({}));
    assert_eq!(inspect["result"]["structuredContent"]["content"], "");
}

#[test]
fn mcp_edits_persist_between_calls_and_save_is_explicit() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("document.txt");
    let mut client = McpClient::start();
    let edit = client.tool("edit.setText", json!({"text":"Привет 🌍"}));
    assert_ne!(edit["result"]["isError"], true);
    let insert = client.tool("edit.insertText", json!({"position":6,"text":", мир"}));
    assert_eq!(
        insert["result"]["structuredContent"]["document"]["content"],
        "Привет, мир 🌍"
    );
    assert!(!path.exists());
    client.tool("edit.undo", json!({}));
    let inspect = client.tool("document.inspect", json!({}));
    assert_eq!(
        inspect["result"]["structuredContent"]["content"],
        "Привет 🌍"
    );
    client.tool("edit.redo", json!({}));
    let saved = client.tool("file.save", json!({"path":path}));
    assert_eq!(
        saved["result"]["structuredContent"]["document"]["is_dirty"],
        false
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "Привет, мир 🌍");
}

#[test]
fn mcp_reports_command_failures_without_losing_session() {
    let mut client = McpClient::start();
    client.tool("edit.setText", json!({"text":"keep"}));
    let reply = client.tool("file.new", json!({}));
    assert_eq!(reply["result"]["isError"], true);
    let reply = client.tool("edit.insertText", json!({"position":99,"text":"x"}));
    assert_eq!(reply["result"]["isError"], true);
    let inspect = client.tool("document.inspect", json!({}));
    assert_eq!(inspect["result"]["structuredContent"]["content"], "keep");
    let reset = client.tool("file.new", json!({"discard":true}));
    assert_ne!(reset["result"]["isError"], true);
}

#[test]
fn standalone_cli_commands_and_run_work() {
    let output = Command::new(env!("CARGO_BIN_EXE_textcraft-cli"))
        .arg("commands")
        .output()
        .unwrap();
    assert!(output.status.success());
    let commands: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(commands.as_array().unwrap().len() >= 10);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("file.txt");
    fs::write(&path, "old").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_textcraft-cli"))
        .args([
            "run",
            "--command",
            "edit.setText",
            "--params",
            r#"{"text":"новый"}"#,
            "--save",
            "--file",
        ])
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "новый");
}

#[test]
fn bridge_refuses_non_loopback_hosts() {
    let output = Command::new(env!("CARGO_BIN_EXE_textcraft-cli"))
        .args(["mcp", "--connect", "192.0.2.1:7992"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("loopback"));
}
