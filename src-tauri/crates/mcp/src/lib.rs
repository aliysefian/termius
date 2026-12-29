//! The process an MCP client starts (`sshvault mcp`). It connects to the running app's local socket, shuts itself in an
//! operating-system sandbox, and then only copies lines: client to app, and the app's answer back. Protocol handling,
//! permissions and data all live in the app.
//!
//! The sandbox restricts **this process only**. It cannot restrict what the client that started it is allowed to do.
//!
//! Linux only. Elsewhere there is no equivalent sandbox here yet, so the adapter refuses to run.

/// Longest line accepted from the client. The app enforces the same limit.
pub const MAX_REQUEST: usize = 64 * 1024;
/// Longest answer accepted from the app.
pub const MAX_REPLY: usize = 512 * 1024;
pub const SOCKET_NAME: &str = "mcp.sock";

#[cfg(target_os = "linux")]
pub mod sandbox;

#[cfg(target_os = "linux")]
mod relay;
#[cfg(target_os = "linux")]
pub use relay::run;

#[cfg(not(target_os = "linux"))]
pub fn run() -> i32 {
    eprintln!("SSHVault's MCP adapter is only available on Linux: it cannot be isolated from the rest of this computer here.");
    2
}
