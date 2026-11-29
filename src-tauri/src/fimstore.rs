//! The File Integrity page's saved state: its policies, approved baselines and the changes it has seen, kept on this
//! computer. It is one document, encrypted with the vault key like the Config Time-Machine's copies (a baseline says
//! which files a host has and how they are protected, so nothing here is plain text). Local only: never synced or
//! backed up, and no file content is ever in it, only digests and metadata the scan reported.
//!
//! A save keeps the document it replaces as `state.bak`, so a write that was cut short, or a bad one, can be read
//! back from the one before it.

use std::io;
use std::path::PathBuf;

use crate::crypto::{self, MasterKey};

/// More than this is not a state document, so it is refused before it is written or read.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;
const AAD: &[u8] = b"sshvault.fim/state";

#[derive(Clone)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn main(&self) -> PathBuf {
        self.dir.join("state.enc")
    }
    fn bak(&self) -> PathBuf {
        self.dir.join("state.bak")
    }

    fn read(&self, path: &PathBuf, key: &MasterKey) -> Option<String> {
        let bytes = std::fs::read(path).ok()?;
        let plain = crypto::decrypt(key, &bytes, AAD).ok()?;
        let text = String::from_utf8(plain).ok()?;
        // Only a document that still parses counts; a damaged one is passed over for the one before it.
        serde_json::from_str::<serde_json::Value>(&text).ok()?;
        Some(text)
    }

    /// The saved document, or `None` when there is none yet (or neither copy can be read).
    pub fn load(&self, key: &MasterKey) -> Option<String> {
        self.read(&self.main(), key).or_else(|| self.read(&self.bak(), key))
    }

    /// Replace the saved document. `json` must be JSON; the previous document is kept as the backup.
    pub fn save(&self, key: &MasterKey, json: &str) -> io::Result<()> {
        if json.len() > MAX_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "the saved state is too large"));
        }
        serde_json::from_str::<serde_json::Value>(json).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        std::fs::create_dir_all(&self.dir)?;
        let sealed = crypto::encrypt(key, json.as_bytes(), AAD).map_err(|e| io::Error::other(e.to_string()))?;
        let tmp = self.dir.join("state.tmp");
        std::fs::write(&tmp, sealed)?;
        // Only a copy that can still be read replaces the backup, so a damaged main file never overwrites a good one.
        if self.read(&self.main(), key).is_some() {
            let _ = std::fs::copy(self.main(), self.bak());
        }
        std::fs::rename(&tmp, self.main())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, Store) {
        let d = tempfile::tempdir().unwrap();
        let s = Store::new(d.path().join("fim"));
        (d, s)
    }

    #[test]
    fn nothing_saved_yet_is_none_and_a_saved_document_comes_back() {
        let (_d, s) = store();
        let k = MasterKey::generate();
        assert!(s.load(&k).is_none());
        s.save(&k, r#"{"v":1,"policies":[]}"#).unwrap();
        assert_eq!(s.load(&k).unwrap(), r#"{"v":1,"policies":[]}"#);
    }

    #[test]
    fn what_is_on_disk_is_encrypted_and_only_the_vault_key_reads_it() {
        let (d, s) = store();
        let k = MasterKey::generate();
        s.save(&k, r#"{"path":"/etc/shadow","sha256":"abc"}"#).unwrap();
        let raw = std::fs::read(d.path().join("fim/state.enc")).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("/etc/shadow"));
        assert!(s.load(&MasterKey::generate()).is_none());
    }

    #[test]
    fn a_damaged_document_falls_back_to_the_one_before_and_does_not_replace_it() {
        let (d, s) = store();
        let k = MasterKey::generate();
        s.save(&k, r#"{"n":1}"#).unwrap();
        s.save(&k, r#"{"n":2}"#).unwrap();
        assert_eq!(s.load(&k).unwrap(), r#"{"n":2}"#);
        // The main file is cut short.
        std::fs::write(d.path().join("fim/state.enc"), b"garbage").unwrap();
        assert_eq!(s.load(&k).unwrap(), r#"{"n":1}"#);
        // Saving over a damaged main file keeps the good backup rather than copying the damage over it.
        s.save(&k, r#"{"n":3}"#).unwrap();
        assert_eq!(s.load(&k).unwrap(), r#"{"n":3}"#);
        std::fs::write(d.path().join("fim/state.enc"), b"garbage").unwrap();
        assert_eq!(s.load(&k).unwrap(), r#"{"n":1}"#);
    }

    #[test]
    fn what_is_not_json_or_is_too_big_is_refused_and_leaves_the_saved_one_alone() {
        let (_d, s) = store();
        let k = MasterKey::generate();
        s.save(&k, r#"{"ok":true}"#).unwrap();
        assert!(s.save(&k, "not json").is_err());
        assert!(s.save(&k, &format!("\"{}\"", "x".repeat(MAX_BYTES))).is_err());
        assert_eq!(s.load(&k).unwrap(), r#"{"ok":true}"#);
    }
}
