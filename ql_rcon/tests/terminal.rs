//! Runs the binary the way a user does.
#![cfg(unix)]

use std::process::{Command, Stdio};

#[test]
fn without_a_terminal_the_session_ends_with_an_error_and_keeps_its_history_file() {
    let home = tempfile::tempdir().expect("could not create temporary directory");

    let result = Command::new(env!("CARGO_BIN_EXE_ql_rcon"))
        .args(["--host", "tcp://127.0.0.1:9", "--color", "never"])
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path().join("config"))
        .env("XDG_DATA_HOME", home.path().join("data"))
        .stdin(Stdio::null())
        .output()
        .expect("could not start ql_rcon");

    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).starts_with("Error:"));
    assert!(
        home.path()
            .join(".ql_zmq_rcon-127_0_0_1_9.history")
            .exists()
    );
}
