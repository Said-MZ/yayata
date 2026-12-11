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

#[cfg(debug_assertions)]
#[test]
fn debug_help_shows_active_data_path() {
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
