use std::process::{Command, Stdio};

use tempfile::tempdir;

fn run_local(home: &std::path::Path, arguments: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_roamer"))
        .args(arguments)
        .env("ROAMER_HOME", home)
        .env_remove("OPENAI_API_KEY")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn local_inspection_commands_never_prompt_for_an_api_key() {
    let home = tempdir().unwrap();
    for arguments in [
        &["config", "show"][..],
        &["memory", "list"][..],
        &["skills", "list"][..],
        &["mcp", "list"][..],
        &["traces", "recent"][..],
    ] {
        let output = run_local(home.path(), arguments);
        assert!(
            output.status.success(),
            "{arguments:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!String::from_utf8_lossy(&output.stderr).contains("API key"));
    }
}

#[test]
fn argv_zero_aliases_route_to_their_command_groups() {
    let home = tempdir().unwrap();
    let alias_dir = tempdir().unwrap();
    for alias in ["roamer-ask", "roamer-agent", "roamerctl"] {
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_roamer"), alias_dir.path().join(alias))
            .unwrap();
        let output = Command::new(alias_dir.path().join(alias))
            .arg("--help")
            .env("ROAMER_HOME", home.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{alias}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn root_help_is_successful_control_flow() {
    let output = Command::new(env!("CARGO_BIN_EXE_roamer"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Roamer desktop companion"));
}
