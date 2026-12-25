//! The app's end of MCP access: a local socket only this user can open, one session per connection. It exists only
//! while MCP is switched on and the vault is unlocked (Linux only). Dropping [`Server`] ends every connection.

use std::sync::Arc;

use uuid::Uuid;

/// What the app does with a connection. Kept apart from Tauri so the socket is tested on its own.
pub trait Backend: Send + Sync + 'static {
    /// A connection from `program`. `None` refuses it.
    fn open(&self, program: &str) -> Option<Uuid>;
    /// The answer to one line: one line, or empty.
    fn line(&self, session: Uuid, line: &str) -> String;
    fn closed(&self, session: Uuid);
}

pub struct Server {
    #[cfg(target_os = "linux")]
    task: tokio::task::JoinHandle<()>,
    #[cfg(target_os = "linux")]
    socket: std::path::PathBuf,
}

#[cfg(target_os = "linux")]
impl Drop for Server {
    fn drop(&mut self) {
        // The connections live in the listener task's set, so they end with it.
        self.task.abort();
        let _ = std::fs::remove_file(&self.socket);
    }
}

/// Listen where the adapter looks: the per-user folder the command-line socket uses.
#[cfg(target_os = "linux")]
pub fn start_default(backend: Arc<dyn Backend>) -> std::io::Result<Server> {
    start(&crate::control::socket_dir(), backend)
}

#[cfg(not(target_os = "linux"))]
pub fn start_default(_backend: Arc<dyn Backend>) -> std::io::Result<Server> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "MCP access is only available on Linux"))
}

/// Must run inside a tokio runtime.
#[cfg(target_os = "linux")]
pub fn start(dir: &std::path::Path, backend: Arc<dyn Backend>) -> std::io::Result<Server> {
    use std::os::unix::fs::PermissionsExt;
    crate::control::check_private_dir(dir)?;
    let socket = dir.join(sshvault_mcp::SOCKET_NAME);
    if std::fs::symlink_metadata(&socket).is_ok() {
        std::fs::remove_file(&socket)?;
    }
    let listener = tokio::net::UnixListener::bind(&socket)?;
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))?;
    // spawn-ok: started from async commands and the async background loop
    let task = tokio::spawn(async move {
        let mut connections = tokio::task::JoinSet::new();
        loop {
            tokio::select! {
                accepted = listener.accept() => {
                    let Ok((stream, _)) = accepted else { break };
                    connections.spawn(serve(stream, Arc::clone(&backend)));
                }
                Some(_) = connections.join_next() => {}
            }
        }
    });
    Ok(Server { task, socket })
}

#[cfg(target_os = "linux")]
async fn serve(stream: tokio::net::UnixStream, backend: Arc<dyn Backend>) {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

    // SAFETY: getuid cannot fail.
    let me = unsafe { libc::getuid() };
    let Ok(peer) = stream.peer_cred() else { return };
    if peer.uid() != me {
        return;
    }
    let Some(session) = backend.open(&program_of(peer.pid())) else { return };
    let (read, mut write) = stream.into_split();
    let mut read = tokio::io::BufReader::new(read);
    let max = sshvault_mcp::MAX_REQUEST as u64;
    loop {
        let mut line = String::new();
        // Anything too long or not text ends the connection.
        match (&mut read).take(max + 1).read_line(&mut line).await {
            Ok(n) if n > 0 && line.ends_with('\n') => {}
            _ => break,
        }
        let mut reply = backend.line(session, line.trim_end());
        reply.push('\n');
        if write.write_all(reply.as_bytes()).await.is_err() {
            break;
        }
    }
    backend.closed(session);
}

/// The program that started the adapter (or connected itself), by the operating system's name for it. For the person
/// approving to compare with the name the client gives; it is a hint, not proof.
#[cfg(target_os = "linux")]
fn program_of(pid: Option<i32>) -> String {
    let parent = pid.and_then(|pid| {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse::<i32>().ok()
    });
    parent.and_then(|p| std::fs::read_to_string(format!("/proc/{p}/comm")).ok()).map_or_else(|| "unknown program".into(), |c| c.trim().to_string())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

    #[derive(Default)]
    struct Echo(Mutex<Vec<String>>);

    impl Backend for Echo {
        fn open(&self, program: &str) -> Option<Uuid> {
            self.0.lock().unwrap().push(format!("open {program}"));
            Some(Uuid::nil())
        }
        fn line(&self, _: Uuid, line: &str) -> String {
            format!("got {line}")
        }
        fn closed(&self, _: Uuid) {
            self.0.lock().unwrap().push("closed".into());
        }
    }

    #[tokio::test]
    async fn the_socket_is_private_answers_lines_and_ends_everything_when_dropped() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().join("sshvault");
        let echo = Arc::new(Echo::default());
        let server = start(&dir, echo.clone()).unwrap();
        let socket = dir.join(sshvault_mcp::SOCKET_NAME);
        assert_eq!(std::fs::metadata(&socket).unwrap().permissions().mode() & 0o777, 0o600);

        let stream = tokio::net::UnixStream::connect(&socket).await.unwrap();
        let mut stream = tokio::io::BufReader::new(stream);
        stream.write_all(b"hello\n").await.unwrap();
        let mut line = String::new();
        stream.read_line(&mut line).await.unwrap();
        assert_eq!(line, "got hello\n");
        assert!(echo.0.lock().unwrap()[0].starts_with("open "));

        // Too long a line ends that connection.
        let mut long = tokio::net::UnixStream::connect(&socket).await.unwrap();
        let _ = long.write_all(&vec![b'x'; sshvault_mcp::MAX_REQUEST + 2]).await;
        assert_eq!(long.read(&mut [0; 8]).await.unwrap_or(0), 0);

        drop(server);
        assert!(!socket.exists());
        line.clear();
        assert_eq!(stream.read_line(&mut line).await.unwrap_or(0), 0, "an open connection ends too");
        assert!(tokio::net::UnixStream::connect(&socket).await.is_err());
    }
}
