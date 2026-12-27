//! OS keyring storage for credentials (Secret Service on Linux, Credential
//! Manager on Windows, Keychain on macOS). Secrets never touch SQLite or disk.

use keyring::Entry;
use tokio::sync::Mutex;

pub const KEYRING_SERVICE: &str = "kotozumi";
const JITEN_API_KEY_ACCOUNT: &str = "jiten_api_key";

#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    #[error("No se pudo acceder al llavero del sistema: {0}")]
    Keyring(#[from] keyring::Error),
    #[error("La operación del llavero se interrumpió")]
    Interrupted,
}

/// Keyring-backed store with an in-memory cache so the OS keyring (D-Bus on
/// Linux) is only hit once per session.
#[derive(Debug, Default)]
pub struct SecretStore {
    /// `None` = not loaded yet; `Some(None)` = loaded, no key stored.
    jiten_key: Mutex<Option<Option<String>>>,
}

impl SecretStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn jiten_api_key(&self) -> Result<Option<String>, SecretError> {
        let mut cache = self.jiten_key.lock().await;
        if let Some(cached) = cache.as_ref() {
            return Ok(cached.clone());
        }
        let loaded = blocking(|| match entry()?.get_password() {
            Ok(key) => Ok(Some(key)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.into()),
        })
        .await?;
        *cache = Some(loaded.clone());
        Ok(loaded)
    }

    pub async fn set_jiten_api_key(&self, key: String) -> Result<(), SecretError> {
        let mut cache = self.jiten_key.lock().await;
        let stored = key.clone();
        blocking(move || entry()?.set_password(&stored).map_err(Into::into)).await?;
        *cache = Some(Some(key));
        Ok(())
    }

    pub async fn delete_jiten_api_key(&self) -> Result<(), SecretError> {
        let mut cache = self.jiten_key.lock().await;
        blocking(|| match entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.into()),
        })
        .await?;
        *cache = Some(None);
        Ok(())
    }
}

fn entry() -> Result<Entry, keyring::Error> {
    Entry::new(KEYRING_SERVICE, JITEN_API_KEY_ACCOUNT)
}

async fn blocking<T, F>(f: F) -> Result<T, SecretError>
where
    F: FnOnce() -> Result<T, SecretError> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(f).await.map_err(|_| SecretError::Interrupted)?
}

/// Non-reversible hint for the UI, e.g. `ak_••••••9f3c`.
pub fn mask_secret(secret: &str) -> String {
    let chars: Vec<char> = secret.chars().collect();
    if chars.len() <= 8 {
        return "••••••".into();
    }
    let prefix: String = if secret.starts_with("ak_") { "ak_".into() } else { String::new() };
    let suffix: String = chars[chars.len() - 4..].iter().collect();
    format!("{prefix}••••••{suffix}")
}

#[cfg(test)]
mod tests {
    use super::mask_secret;

    #[test]
    fn masks_secrets() {
        assert_eq!(mask_secret("ak_1234567890abcdef"), "ak_••••••cdef");
        assert_eq!(mask_secret("short"), "••••••");
        assert!(!mask_secret("ak_supersecretvalue").contains("supersecret"));
    }
}
