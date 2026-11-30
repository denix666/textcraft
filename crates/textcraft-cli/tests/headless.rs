use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use serde_json::{Value, json};

fn execute(path: &Path, json: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_textcraft"))
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .arg("--exec-json")
        .arg(json)
        .arg(path)
        .output()
        .unwrap()
}

#[test]
fn replace_all_runs_without_display_and_saves_utf8() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("документ.txt");
    fs::write(&path, "foo Привет foo\n").unwrap();
    let output = execute(&path, r#"{"ReplaceAll":{"find":"foo","replace":"мир"}}"#);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "мир Привет мир\n");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["status"], "ok");
    assert_eq!(report["changed"], true);
    assert_eq!(report["saved"], true);
    assert_eq!(
        report["stats"],
        json!({"characters":15,"words":3,"lines":2})
    );
}

#[test]
fn all_commands_are_available_through_json() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("file.txt");
    fs::write(&path, "").unwrap();
    for (command, expected) in [
        (r#"{"SetText":{"new_text":"Я🦀"}}"#, "Я🦀"),
        (
            r#"{"InsertText":{"position":1,"text":" люблю "}}"#,
            "Я люблю 🦀",
        ),
        (r#""Clear""#, ""),
    ] {
        let output = execute(&path, command);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    }
}

#[test]
fn invalid_commands_leave_file_unchanged_and_report_errors() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("file.txt");
    fs::write(&path, "исходный текст").unwrap();
    for command in [
        "not json",
        r#"{"InsertText":{"position":100,"text":"x"}}"#,
        r#"{"ReplaceAll":{"find":"","replace":"x"}}"#,
        r#"{"SetText":{"new_text":"x","unexpected":true}}"#,
    ] {
        let output = execute(&path, command);
        assert_eq!(output.status.code(), Some(1));
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["status"], "error");
        assert!(report["error"].as_str().unwrap().len() > 5);
        assert_eq!(fs::read_to_string(&path).unwrap(), "исходный текст");
    }
}

#[test]
fn unchanged_command_does_not_write_file() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("file.txt");
    fs::write(&path, "unchanged").unwrap();
    let before = fs::metadata(&path).unwrap().modified().unwrap();
    let output = execute(&path, r#"{"ReplaceAll":{"find":"absent","replace":"x"}}"#);
    assert!(output.status.success());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["changed"], false);
    assert_eq!(report["saved"], false);
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), before);
}

#[test]
fn missing_file_is_a_json_error() {
    let directory = tempfile::tempdir().unwrap();
    let output = execute(&directory.path().join("missing"), r#""Clear""#);
    assert_eq!(output.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["status"], "error");
}

#[test]
fn clap_requires_a_path_for_exec_json() {
    let output = Command::new(env!("CARGO_BIN_EXE_textcraft"))
        .args(["--exec-json", "\"Clear\""])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("<PATH>"));
}
