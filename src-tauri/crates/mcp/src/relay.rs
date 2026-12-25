use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

use crate::{sandbox, MAX_REPLY, MAX_REQUEST, SOCKET_NAME};

/// The same folder the command-line socket uses.
pub fn socket_path() -> PathBuf {
    let dir = match std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        Some(run) => PathBuf::from(run).join("sshvault"),
        // SAFETY: getuid has no preconditions and cannot fail.
        None => std::env::temp_dir().join(format!("sshvault-{}", unsafe { libc::getuid() })),
    };
    dir.join(SOCKET_NAME)
}

/// The exit code for the process. Nothing but protocol goes to standard output.
pub fn run() -> i32 {
    match start() {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("sshvault mcp: {message}");
            1
        }
    }
}

fn start() -> Result<(), String> {
    let app = UnixStream::connect(socket_path()).map_err(|_| "SSHVault is not running, is locked, or MCP access is switched off".to_string())?;
    check_owner(&app)?;
    close_other_files(app.as_raw_fd())?;
    sandbox::enter().map_err(|e| format!("refusing to run without isolation: {e}"))?;
    relay(app)
}

/// Another user must not be able to stand in for the app.
fn check_owner(app: &UnixStream) -> Result<(), String> {
    let mut cred = libc::ucred { pid: 0, uid: u32::MAX, gid: u32::MAX };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the pointers are to a ucred and its length, as SO_PEERCRED requires.
    let done = unsafe { libc::getsockopt(app.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&mut cred as *mut libc::ucred).cast(), &mut len) };
    // SAFETY: getuid cannot fail.
    if done != 0 || cred.uid != unsafe { libc::getuid() } {
        return Err("the socket is not owned by you".into());
    }
    Ok(())
}

/// Whatever the client left open is not ours to hold: keep the three standard streams and the app.
fn close_other_files(keep: i32) -> Result<(), String> {
    let keep = keep as libc::c_uint;
    let close = |first: libc::c_uint, last: libc::c_uint| {
        // SAFETY: closes descriptors nothing in this process uses: it has opened only `keep`.
        first > last || unsafe { libc::syscall(libc::SYS_close_range, first, last, 0) } == 0
    };
    if close(3, keep.saturating_sub(1)) && close(keep.max(2) + 1, libc::c_uint::MAX) {
        Ok(())
    } else {
        Err("could not close inherited files".into())
    }
}

/// One line up to `max` bytes; `None` at the end of the stream.
fn line(from: &mut impl BufRead, max: usize) -> Result<Option<Vec<u8>>, String> {
    let mut out = Vec::new();
    from.take(max as u64 + 1).read_until(b'\n', &mut out).map_err(|e| e.to_string())?;
    match out.last() {
        None => Ok(None),
        Some(b'\n') => Ok(Some(out)),
        Some(_) if out.len() > max => Err("a message was too long".into()),
        Some(_) => Ok(None),
    }
}

/// The app answers every line with exactly one line, empty when there is nothing to say.
fn relay(app: UnixStream) -> Result<(), String> {
    let gone = || "SSHVault closed the connection".to_string();
    let mut client = std::io::stdin().lock();
    let mut out = std::io::stdout().lock();
    let mut replies = BufReader::new(&app);
    while let Some(request) = line(&mut client, MAX_REQUEST)? {
        (&app).write_all(&request).map_err(|_| gone())?;
        let reply = line(&mut replies, MAX_REPLY)?.ok_or_else(gone)?;
        if reply.len() > 1 {
            out.write_all(&reply).and_then(|_| out.flush()).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
