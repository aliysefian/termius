//! The crate that talks to AI providers must not be able to reach credentials. This fails if it gains a dependency that
//! could, so the decision is made deliberately and not by accident.

#[test]
fn depends_on_nothing_that_holds_or_reaches_secrets() {
    // A Windows checkout has CRLF line endings.
    let manifest = include_str!("../Cargo.toml").replace("\r\n", "\n");
    let section = manifest.split("\n[dependencies]\n").nth(1).unwrap().split("\n[").next().unwrap();
    let mut names: Vec<&str> = section.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('=').map(|(n, _)| n.trim())).collect();
    names.sort_unstable();
    assert_eq!(names, ["rand", "regex", "reqwest", "serde", "serde_json", "sha2", "thiserror", "tokio", "uuid", "zeroize"]);
    // No process, file-system or network features for tokio: nothing here can run a command.
    assert!(section.contains(r#"features = ["rt", "time", "sync", "macros"]"#));
}

#[test]
fn source_starts_no_process_and_reads_no_environment() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in std::fs::read_dir(dir).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        for banned in ["process::Command", "std::env::var", "tauri", "sshvault_lib", "keyring::"] {
            assert!(!text.contains(banned), "{banned}");
        }
    }
}
