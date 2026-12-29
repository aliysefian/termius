//! Runs without the test harness so the process has one thread, as the adapter does.

#[cfg(not(target_os = "linux"))]
fn main() {
    assert_eq!(sshvault_mcp::run(), 2);
}

#[cfg(target_os = "linux")]
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("probe") => probe(),
        Some("adapter") => std::process::exit(sshvault_mcp::run()),
        _ => {
            dependencies();
            run_probe();
            relays_through_the_sandbox();
            println!("sandbox tests passed");
        }
    }
}

#[cfg(target_os = "linux")]
fn dependencies() {
    let manifest = include_str!("../Cargo.toml");
    let deps: Vec<&str> = manifest.split("dependencies]").nth(1).unwrap().split("\n[").next().unwrap().lines().filter_map(|l| l.split_once('=').map(|(k, _)| k.trim())).collect();
    assert_eq!(deps, ["libc", "landlock", "seccompiler"]);
}

/// Inside the sandbox: everything the adapter has no business doing must fail.
#[cfg(target_os = "linux")]
fn probe() {
    use std::net::{TcpListener, TcpStream, UdpSocket};
    use std::os::unix::net::{UnixDatagram, UnixStream};

    let existing = std::env::args().nth(2).unwrap();
    let parent = std::os::unix::process::parent_id();
    assert!(std::fs::read("/etc/passwd").is_ok() && UnixStream::connect(&existing).is_ok(), "both work before");
    if let Err(e) = sshvault_mcp::sandbox::enter() {
        println!("SKIPPED: this kernel cannot enforce the sandbox: {e}");
        return;
    }
    assert!(std::fs::read("/etc/passwd").is_err(), "read a file");
    assert!(std::fs::read(format!("/proc/{parent}/environ")).is_err(), "read another process");
    assert!(std::fs::File::create(format!("{existing}.new")).is_err(), "create a file");
    assert!(std::fs::remove_file(&existing).is_err(), "delete a file");
    assert!(TcpStream::connect("127.0.0.1:1").is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied), "TCP out");
    assert!(TcpListener::bind("127.0.0.1:0").is_err(), "TCP listen");
    assert!(UdpSocket::bind("127.0.0.1:0").is_err(), "UDP");
    assert!(UnixStream::connect(&existing).is_err(), "local socket");
    assert!(UnixDatagram::unbound().is_err(), "datagram socket");
    assert!(std::process::Command::new("/bin/true").status().is_err(), "run a program");
    assert!(std::thread::Builder::new().spawn(|| ()).is_err(), "start a thread");
    // SAFETY: signal 0 only asks whether signalling would be allowed.
    assert_eq!(unsafe { libc::kill(parent as i32, 0) }, -1, "signal another process");
    println!("sandbox enforced");
}

#[cfg(target_os = "linux")]
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("sshv-mcp-{}-{name}", std::process::id()));
    std::fs::create_dir_all(dir.join("sshvault")).unwrap();
    dir
}

#[cfg(target_os = "linux")]
fn run_probe() {
    let dir = scratch("probe");
    let socket = dir.join("s.sock");
    let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap()).arg("probe").arg(&socket).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "probe failed: {text}{}", String::from_utf8_lossy(&out.stderr));
    print!("{text}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// The real adapter against a stand-in for the app.
#[cfg(target_os = "linux")]
fn relays_through_the_sandbox() {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};

    let dir = scratch("relay");
    let listener = std::os::unix::net::UnixListener::bind(dir.join("sshvault").join(sshvault_mcp::SOCKET_NAME)).unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .arg("adapter")
        .env("XDG_RUNTIME_DIR", &dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let app = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        for request in BufReader::new(&stream).lines() {
            let request = request.unwrap();
            let reply = if request.contains("notify") { "\n".to_string() } else { format!("reply to {request}\n") };
            (&stream).write_all(reply.as_bytes()).unwrap();
        }
    });
    child.stdin.take().unwrap().write_all(b"one\nnotify\ntwo\n").unwrap();
    let out = child.wait_with_output().unwrap();
    let errors = String::from_utf8_lossy(&out.stderr);
    if errors.contains("without isolation") {
        println!("SKIPPED relay: {errors}");
    } else {
        assert!(out.status.success(), "{errors}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), "reply to one\nreply to two\n");
        app.join().unwrap();
    }
    std::fs::remove_dir_all(dir).unwrap();
}
