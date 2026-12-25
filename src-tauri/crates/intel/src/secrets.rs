//! Where provider API keys are kept. The application implements this with the system keychain, under its own service
//! name, apart from the vault. A key is remembered together with the origin it was entered for, and is only ever sent
//! to that origin.

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroizing;

#[derive(Serialize, Deserialize)]
pub struct StoredKey {
    /// `scheme://host:port` of the destination the person typed this key in for.
    pub origin: String,
    pub key: Zeroizing<String>,
}

impl std::fmt::Debug for StoredKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StoredKey(..)")
    }
}

#[derive(Debug, thiserror::Error)]
#[error("the system keychain is unavailable, so the API key cannot be stored or read")]
pub struct SecretError;

pub trait SecretStore: Send + Sync {
    fn set(&self, profile: Uuid, key: &StoredKey) -> Result<(), SecretError>;
    fn get(&self, profile: Uuid) -> Result<Option<StoredKey>, SecretError>;
    fn delete(&self, profile: Uuid) -> Result<(), SecretError>;
}
