//! Only native commands may invoke the updater. Verify the detached manifest
//! before handing it to Tauri, which verifies the version-bound package.
use crate::{
    error::{AppError, AppResult},
    platform::Installation,
    state::AppState,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use serde_json::{json, Value};
use std::time::Duration;
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Update, UpdaterExt};

pub struct Updates {
    channel: Installation,
    lock: tokio::sync::Mutex<()>,
}
impl Updates {
    pub fn new(channel: Installation) -> Self {
        Self {
            channel,
            lock: Default::default(),
        }
    }
    fn enabled(&self, app: &AppHandle) -> bool {
        matches!(self.channel, Installation::AppImage | Installation::Windows)
            && !key(app).is_empty()
    }
}
fn key(app: &AppHandle) -> &str {
    app.config().plugins.0["updater"]["pubkey"]
        .as_str()
        .unwrap_or_default()
        .trim()
}
fn error(e: impl std::fmt::Display) -> AppError {
    AppError::Validation(e.to_string())
}

#[tauri::command]
pub fn update_info(app: AppHandle, updates: State<'_, Updates>) -> Value {
    json!({"channel":updates.channel,"enabled":updates.enabled(&app),"version":app.package_info().version.to_string()})
}

fn verified_json(bytes: &[u8], signature: &str, key: &str) -> AppResult<Value> {
    let decode =
        |v: &str| String::from_utf8(STANDARD.decode(v.trim()).map_err(error)?).map_err(error);
    let public = PublicKey::decode(&decode(key)?).map_err(error)?;
    let sig = Signature::decode(&decode(signature)?).map_err(error)?;
    public.verify(bytes, &sig, true).map_err(error)?;
    serde_json::from_slice(bytes).map_err(error)
}

async fn available(app: &AppHandle, updates: &Updates) -> AppResult<Option<Update>> {
    if !updates.enabled(app) {
        return Err(error("Updates are managed outside Kotozumi"));
    }
    let url = app.config().plugins.0["updater"]["endpoints"][0]
        .as_str()
        .ok_or_else(|| error("Missing update URL"))?;
    let client = reqwest::Client::builder()
        .https_only(true)
        .user_agent("Kotozumi updater")
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(error)?;
    let get = |url: String| async {
        client
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await
    };
    let (manifest, sig) =
        tokio::try_join!(get(url.into()), get(format!("{url}.sig"))).map_err(error)?;
    let data = verified_json(
        &manifest,
        std::str::from_utf8(&sig).map_err(error)?,
        key(app),
    )?;
    app.updater()
        .map_err(error)?
        .restore_update(data)
        .map_err(error)
}

#[tauri::command]
pub async fn check_update(
    app: AppHandle,
    updates: State<'_, Updates>,
) -> AppResult<Option<String>> {
    Ok(available(&app, &updates).await?.map(|u| u.version))
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    state: State<'_, AppState>,
    updates: State<'_, Updates>,
    version: String,
) -> AppResult<()> {
    let _guard = updates
        .lock
        .try_lock()
        .map_err(|_| error("Update in progress"))?;
    let idle = || {
        if state.sessions.first().is_some() || state.telemetry.snapshot().session_id.is_some() {
            Err(error("Close your reading session before updating"))
        } else {
            Ok(())
        }
    };
    idle()?;
    let update = available(&app, &updates)
        .await?
        .filter(|u| u.version == version)
        .ok_or_else(|| error("Release changed. Check for updates again."))?;
    let bytes = update.download(|_, _| {}, || {}).await.map_err(error)?;
    idle()?;
    update.install(bytes).map_err(error)
}

#[test]
fn manifest_authentication_binds_the_exact_payload() {
    // Public fixture from a disposable Tauri signer key.
    let public = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDgxQTQ1MzM1NzQ5QkU1MkQKUldRdDVadDBOVk9rZ2ZFL0lvMGFLUXRkZU1nUVcvY01ISldRRkl5L2hlL3pyOUlyQWtLQWV6VE8K";
    let signature = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRdDVadDBOVk9rZ2ZLZkhPM1lkbEp5K1E1UWpFcDcxcm1Ea1VJL1JLZTFuNHNPUHpoZUNZbTl0WVhVcnk2aXRub2dsR1hIT1lUNUs3QzBId0UybXdLa1BQTFhwZTlOM2dNPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NzIyMzM5CWZpbGU6ZGF0YQl2ZXJzaW9uOjEuMi4wCjRYbGFNaUoyR1dVSk5GM1NnYmdiWGxvM1RXMHlVN0gzSGhQVy9GNksxS3hqQU1Jc2hPRXV2dVY4RW1PZTBlWkczeUlZWHBBYmQzOFJWSml6djc3V0JnPT0K";
    assert_eq!(
        verified_json(b"{}\n", signature, public).unwrap(),
        json!({})
    );
    assert!(verified_json(b"{}", signature, public).is_err());
    assert!(verified_json(b"{}\n", "invalid", public).is_err());
    assert!(verified_json(b"{}\n", signature, "").is_err());
}
