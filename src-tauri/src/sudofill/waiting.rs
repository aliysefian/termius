//! Asking the host whether sudo itself is waiting for a password in a session's terminal.
//!
//! What a terminal shows proves nothing: a log line, a script or a machine further along (`ssh` inside the session) can
//! print sudo's prompt. So before a password is sent, `waiting.sh` runs on a channel of its own over the same connection
//! and looks at the terminal this connection opened. It answers `yes` only when
//!
//! - that terminal hides what is typed, and
//! - a root-owned `sudo` is in its foreground, started by the account that logged in (not by one it changed to), and
//! - that sudo has no child process: it has not started its command, so it is still asking. A sudo that is running
//!   something (`sudo -i`, `sudo tail -f`) stays in the foreground too, and whatever it runs can print a prompt.
//!
//! The answer comes from the host, so an account or a server that is already taken over can lie. Typing the password by
//! hand is no safer there.

use std::time::Duration;

/// Runs under the login shell, whichever it is (`exec /bin/sh -c '…'` means the same in sh, bash, zsh, fish and csh). It
/// takes no values, so there is nothing to quote. One line, without single quotes, `!` or backslashes inside.
const SCRIPT: &str = include_str!("waiting.sh");
const MARK: &str = "sshvault-sudo:";

pub const TIMEOUT: Duration = Duration::from_secs(5);
pub const MAX_OUTPUT: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waiting {
    /// sudo is waiting, and what is typed is hidden.
    Yes,
    /// The terminal shows what is typed.
    Visible,
    /// Whatever printed the prompt is not a sudo of this login on this host.
    No,
    /// The host could not tell: no usable `ps` or `stty`, or commands are refused.
    Unknown,
}

pub fn command() -> &'static str {
    SCRIPT.trim_end()
}

/// Read the answer. A login script may print something before it, so only the last line counts.
pub fn parse(output: &[u8]) -> Waiting {
    let text = String::from_utf8_lossy(output);
    match text.trim_end().lines().last().and_then(|line| line.strip_prefix(MARK)) {
        Some("yes") => Waiting::Yes,
        Some("echo") => Waiting::Visible,
        Some("no") => Waiting::No,
        _ => Waiting::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_exact_last_line_counts() {
        for (output, expected) in [
            ("sshvault-sudo:yes\n", Waiting::Yes),
            ("Welcome!\r\nsshvault-sudo:yes\r\n", Waiting::Yes),
            ("sshvault-sudo:echo\n", Waiting::Visible),
            ("sshvault-sudo:no\n", Waiting::No),
            ("sshvault-sudo:unknown\n", Waiting::Unknown),
            ("", Waiting::Unknown),
            ("yes\n", Waiting::Unknown),
            ("sshvault-sudo:yes please\n", Waiting::Unknown),
            ("sshvault-sudo:yes\nsshvault-sudo:no\n", Waiting::No),
            ("sshvault-sudo:yes\nThis account is not available.\n", Waiting::Unknown),
        ] {
            assert_eq!(parse(output.as_bytes()), expected, "{output:?}");
        }
    }

    #[test]
    fn the_script_means_the_same_to_every_login_shell() {
        let body = command().strip_prefix("exec /bin/sh -c '").and_then(|s| s.strip_suffix('\'')).unwrap();
        assert!(!body.contains(['\'', '\\', '!', '\n', '\r']));
    }
}
