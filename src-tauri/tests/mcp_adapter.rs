//! The built program as an MCP client would start it, against the app's real socket and session code. Released builds
//! have no MCP access: for those, `tests/mcp_held_back.rs` checks that the program refuses.
#![cfg(all(target_os = "linux", feature = "mcp-preview"))]

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use sshvault_intel::mcp::{Permission, Sessions, View};
use sshvault_intel::rules::{HostFacts, Reading};
use sshvault_intel::settings::Shared;
use sshvault_lib::intel_mcp::{start, Backend};
use uuid::Uuid;

struct App {
    sessions: Mutex<Sessions>,
    host: Uuid,
}

impl Backend for App {
    fn open(&self, program: &str) -> Option<Uuid> {
        self.sessions.lock().unwrap().open(program, 0)
    }
    fn line(&self, session: Uuid, line: &str) -> String {
        let hosts = [(self.host, HostFacts { reading: Reading::Ok, ..Default::default() })];
        let shared = Shared { cpu: true, memory: true, disk: true, load: true, containers: true, services: true, findings: true };
        let view = View { hosts: &hosts, history: None, jumps: &[], shared, figures: true };
        self.sessions.lock().unwrap().handle(session, line, &view, 1).line
    }
    fn closed(&self, session: Uuid) {
        self.sessions.lock().unwrap().revoke(session);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_shipped_adapter_sandboxes_itself_and_relays_an_approved_session() {
    let runtime = tempfile::tempdir().unwrap();
    let app = Arc::new(App { sessions: Mutex::default(), host: Uuid::new_v4() });
    let server = start(&runtime.path().join("sshvault"), app.clone()).unwrap();

    let dir = runtime.path().to_owned();
    let driver = app.clone();
    let skipped = tokio::task::spawn_blocking(move || {
        let mut child = Command::new(env!("CARGO_BIN_EXE_sshvault")).arg("mcp").env("XDG_RUNTIME_DIR", dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let mut input = child.stdin.take().unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let mut ask = |line: &str| {
            let _ = writeln!(input, "{line}");
            let mut reply = String::new();
            output.read_line(&mut reply).unwrap();
            reply
        };
        let hello = ask(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","clientInfo":{"name":"test"}}}"#);
        if hello.is_empty() {
            let out = child.wait_with_output().unwrap();
            let why = String::from_utf8_lossy(&out.stderr).into_owned();
            assert!(why.contains("Landlock"), "{why}");
            return true;
        }
        assert!(hello.contains(r#""protocolVersion":"2025-11-25""#), "{hello}");
        let call = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_visible_hosts"}}"#;
        assert!(ask(call).contains("Waiting for approval"));
        let session = driver.sessions.lock().unwrap().views()[0].id;
        driver.sessions.lock().unwrap().approve(session, &[Permission::Hosts], &[driver.host], 5, 0);
        let listed = ask(call);
        assert!(listed.contains("host_") && !listed.contains(&driver.host.to_string()), "{listed}");
        drop(input);
        assert!(child.wait().unwrap().success());
        false
    })
    .await
    .unwrap();
    if skipped {
        println!("SKIPPED: this kernel cannot sandbox the adapter");
    } else {
        for _ in 0..100 {
            if app.sessions.lock().unwrap().views().is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(app.sessions.lock().unwrap().views().is_empty(), "disconnecting ends the session");
    }
    drop(server);
}
