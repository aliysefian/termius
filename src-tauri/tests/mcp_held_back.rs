//! A build without the `mcp-preview` feature, which is every released one, must not act as an MCP adapter.
#![cfg(not(feature = "mcp-preview"))]

use std::process::{Command, Stdio};

#[test]
fn the_program_refuses_to_start_as_an_mcp_adapter() {
    let out = Command::new(env!("CARGO_BIN_EXE_sshvault")).arg("mcp").stdin(Stdio::null()).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty(), "nothing is said to the client");
    assert!(String::from_utf8_lossy(&out.stderr).contains("not part of this version"));
}
