//! OS keyring storage for credentials (Secret Service on Linux, Credential
//! Manager on Windows, Keychain on macOS). Secrets never touch SQLite or disk.

use keyring::Entry;
use tokio::sync::Mutex;

pub const KEYRING_SERVICE: &str = "kotozumi";
const JITEN_API_KEY_ACCOUNT: &str = "jiten_api_key";
const GITHUB_SYNC_TOKEN_ACCOUNT: &str = "github_sync_token";

#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    #[error("Could not access the system keyring: {0}")]
    Keyring(#[from] keyring::Error),
    #[error("Keyring operation was interrupted")]
    Interrupted,
}

/// Keyring-backed store with an in-memory cache so the OS keyring (D-Bus on
/// Linux) is only hit once per session.
#[derive(Debug, Default)]
pub struct SecretStore {
    /// `None` = not loaded yet; `Some(None)` = loaded, no key stored.
    jiten_key: Mutex<Option<Option<String>>>,
    /// `None` = not loaded yet; `Some(None)` = loaded, no token stored.
    github_token: Mutex<Option<Option<String>>>,
}

impl SecretStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn jiten_api_key(&self) -> Result<Option<String>, SecretError> {
        get_cached(&self.jiten_key, JITEN_API_KEY_ACCOUNT).await
    }

    pub async fn set_jiten_api_key(&self, key: String) -> Result<(), SecretError> {
        set_cached(&self.jiten_key, JITEN_API_KEY_ACCOUNT, key).await
    }

    pub async fn delete_jiten_api_key(&self) -> Result<(), SecretError> {
        delete_cached(&self.jiten_key, JITEN_API_KEY_ACCOUNT).await
    }

    pub async fn github_sync_token(&self) -> Result<Option<String>, SecretError> {
        get_cached(&self.github_token, GITHUB_SYNC_TOKEN_ACCOUNT).await
    }

    pub async fn set_github_sync_token(&self, token: String) -> Result<(), SecretError> {
        set_cached(&self.github_token, GITHUB_SYNC_TOKEN_ACCOUNT, token).await
    }

    pub async fn delete_github_sync_token(&self) -> Result<(), SecretError> {
        delete_cached(&self.github_token, GITHUB_SYNC_TOKEN_ACCOUNT).await
    }
}

async fn get_cached(
    cache: &Mutex<Option<Option<String>>>,
    account: &'static str,
) -> Result<Option<String>, SecretError> {
    let mut guard = cache.lock().await;
    if let Some(cached) = guard.as_ref() {
        return Ok(cached.clone());
    }
    let loaded = blocking(move || match entry(account)?.get_password() {
        Ok(val) => Ok(Some(val)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    })
    .await?;
    *guard = Some(loaded.clone());
    Ok(loaded)
}

async fn set_cached(
    cache: &Mutex<Option<Option<String>>>,
    account: &'static str,
    value: String,
) -> Result<(), SecretError> {
    let mut guard = cache.lock().await;
    let stored = value.clone();
    blocking(move || entry(account)?.set_password(&stored).map_err(Into::into)).await?;
    *guard = Some(Some(value));
    Ok(())
}

async fn delete_cached(
    cache: &Mutex<Option<Option<String>>>,
    account: &'static str,
) -> Result<(), SecretError> {
    let mut guard = cache.lock().await;
    blocking(move || match entry(account)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    })
    .await?;
    *guard = Some(None);
    Ok(())
}

fn entry(account: &str) -> Result<Entry, keyring::Error> {
    Entry::new(KEYRING_SERVICE, account)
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
