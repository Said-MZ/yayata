//! Runs the real binary for the paths that do not need a terminal.
use std::{path::PathBuf, process::Command};

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("yayata-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn yayata(data: &std::path::Path, config: &std::path::Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_yayata"));
    cmd.env("YAYATA_DATA", data).env("YAYATA_CONFIG", config);
    cmd
}

#[test]
fn help_prints_usage_and_exits_zero() {
    let d = dir("help");
    let out = yayata(&d.join("t.json"), &d.join("c.toml"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("mouse-first todo app") && text.contains("YAYATA_CONFIG"),
        "{text}"
    );
}

#[test]
fn help_shows_active_data_path() {
    let d = dir("helppath");
    let data = d.join("t.json");
    let out = yayata(&data, &d.join("c.toml")).arg("-h").output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains(&format!("active data file: {}", data.display())),
        "{text}"
    );
}

#[test]
fn corrupt_data_file_fails_without_touching_it() {
    let d = dir("corrupt");
    let data = d.join("t.json");
    std::fs::write(&data, "{ not json").unwrap();
    let out = yayata(&data, &d.join("c.toml")).output().unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("not valid todo data"), "{err}");
    assert_eq!(std::fs::read_to_string(&data).unwrap(), "{ not json");
}

#[test]
fn config_syntax_error_fails_with_message() {
    let d = dir("badcfg");
    let cfg = d.join("c.toml");
    std::fs::write(&cfg, "theme = ").unwrap();
    let out = yayata(&d.join("t.json"), &cfg).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("config syntax error"));
}

#[test]
fn parallel_adds_lose_nothing_and_get_distinct_ids() {
    let d = dir("parallel");
    let data = d.join("t.json");
    let children: Vec<_> = (0..12)
        .map(|n| {
            yayata(&data, &d.join("c.toml"))
                .args(["todo", "add", &format!("t{n}")])
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    let out = yayata(&data, &d.join("c.toml"))
        .args(["--json", "todo", "ls"])
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut ids: Vec<u64> = json["todos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_u64().unwrap())
        .collect();
    ids.sort_unstable();
    assert_eq!(ids, (1..=12).collect::<Vec<_>>());
}

#[test]
fn json_errors_go_to_stderr_with_a_failing_exit_code() {
    let d = dir("jsonerr");
    let out = yayata(&d.join("t.json"), &d.join("c.toml"))
        .args(["--json", "todo", "done", "7"])
        .output()
        .unwrap();
    assert!(!out.status.success() && out.stdout.is_empty());
    let err: serde_json::Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(err["error"], "no todo with id 7");
    let plain = yayata(&d.join("t.json"), &d.join("c.toml"))
        .args(["todo", "done", "7"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&plain.stderr).starts_with("yayata: no todo with id 7"));
}

#[test]
fn json_mode_turns_usage_errors_into_json_too() {
    let d = dir("usage-json");
    let out = yayata(&d.join("t.json"), &d.join("c.toml"))
        .args(["--json", "todo", "bogus"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&out.stderr).trim()).unwrap();
    assert!(err["error"].as_str().unwrap().contains("bogus"), "{err}");
    let plain = yayata(&d.join("t.json"), &d.join("c.toml"))
        .args(["todo", "bogus"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&plain.stderr).contains("Usage"));
}

#[test]
fn json_usage_errors_keep_the_whole_message() {
    let d = dir("usage-json2");
    let out = yayata(&d.join("t.json"), &d.join("c.toml"))
        .args(["--json", "todo", "done"])
        .output()
        .unwrap();
    let err: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&out.stderr).trim()).unwrap();
    let text = err["error"].as_str().unwrap();
    assert!(
        text.contains("required arguments") && text.contains("IDS"),
        "{text}"
    );
}
