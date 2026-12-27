//! GitHub OAuth Device Flow + Private Gist cloud sync provider.
//!
//! No external backend or database is required: users sign in via GitHub's RFC 8628 Device
//! Authorization Grant (`scope=gist`), the OAuth token is stored exclusively in the OS keyring
//! via [`crate::integrations::secrets::SecretStore`], and the merged [`PortableProfileSnapshot`]
//! is persisted inside a single private Gist (`kotozumi-sync.json`) with optimistic concurrency.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use reqwest::header::{ACCEPT, AUTHORIZATION, ETAG, IF_NONE_MATCH, USER_AGENT};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::snapshot::PortableProfileSnapshot;
use super::{RemoteSnapshot, SyncError, SyncProvider};
use crate::error::{AppError, AppResult};

pub const DEFAULT_GITHUB_OAUTH_BASE: &str = "https://github.com";
pub const DEFAULT_GITHUB_API_BASE: &str = "https://api.github.com";
pub const SYNC_GIST_FILENAME: &str = "kotozumi-sync.json";
pub const SYNC_GIST_DESCRIPTION: &str = "Kotozumi Sync Profile (managed automatically)";

/// Compile-time GitHub OAuth App Client ID (`KOTOZUMI_GITHUB_CLIENT_ID`).
/// When absent at compile time, cloud sync degrades gracefully unless the user supplies
/// their own OAuth App Client ID in Settings.
pub fn compile_time_client_id() -> Option<&'static str> {
    option_env!("KOTOZUMI_GITHUB_CLIENT_ID")
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn user_agent() -> String {
    format!("Kotozumi/{}", env!("CARGO_PKG_VERSION"))
}

fn build_http_client() -> Result<reqwest::Client, SyncError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|err| SyncError::Network(err.to_string()))
}

// ---------------------------------------------------------------------------
// GitHub OAuth Device Flow
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceFlowStart {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceFlowPoll {
    Pending,
    SlowDown { interval: u64 },
    Authorized { access_token: String },
    Expired,
    Denied,
}

#[derive(Debug, Deserialize)]
struct RawDeviceCodeResponse {
    device_code: Option<String>,
    user_code: Option<String>,
    verification_uri: Option<String>,
    expires_in: Option<u64>,
    interval: Option<u64>,
    error: Option<String>,
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawTokenResponse {
    access_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
    interval: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct GitHubUser {
    login: String,
}

#[derive(Debug, Clone)]
pub struct GitHubAuthClient {
    http: reqwest::Client,
    oauth_base: String,
    api_base: String,
}

impl GitHubAuthClient {
    pub fn new() -> AppResult<Self> {
        Self::with_bases(DEFAULT_GITHUB_OAUTH_BASE, DEFAULT_GITHUB_API_BASE)
    }

    pub fn with_bases(oauth_base: &str, api_base: &str) -> AppResult<Self> {
        let http = build_http_client().map_err(|e| AppError::Validation(e.to_string()))?;
        Ok(Self {
            http,
            oauth_base: oauth_base.trim_end_matches('/').to_owned(),
            api_base: api_base.trim_end_matches('/').to_owned(),
        })
    }

    pub async fn start_device_flow(&self, client_id: &str) -> AppResult<DeviceFlowStart> {
        let client_id = client_id.trim();
        if client_id.is_empty() {
            return Err(AppError::Validation(
                "GitHub OAuth Client ID is not configured.".into(),
            ));
        }

        let url = format!("{}/login/device/code", self.oauth_base);
        let resp = self
            .http
            .post(&url)
            .header(ACCEPT, "application/json")
            .header(USER_AGENT, user_agent())
            .form(&[("client_id", client_id), ("scope", "gist")])
            .send()
            .await
            .map_err(|err| AppError::Validation(format!("GitHub request failed: {err}")))?;

        let status = resp.status();
        let body: RawDeviceCodeResponse = resp
            .json()
            .await
            .map_err(|err| AppError::Validation(format!("Invalid GitHub OAuth response: {err}")))?;

        if let Some(err) = body.error {
            let desc = body.error_description.unwrap_or(err);
            return Err(AppError::Validation(format!("GitHub OAuth error: {desc}")));
        }
        if !status.is_success() {
            return Err(AppError::Validation(format!(
                "GitHub OAuth returned HTTP {}",
                status.as_u16()
            )));
        }

        Ok(DeviceFlowStart {
            device_code: body
                .device_code
                .ok_or_else(|| AppError::Validation("Missing device_code from GitHub".into()))?,
            user_code: body
                .user_code
                .ok_or_else(|| AppError::Validation("Missing user_code from GitHub".into()))?,
            verification_uri: body
                .verification_uri
                .unwrap_or_else(|| "https://github.com/login/device".into()),
            expires_in: body.expires_in.unwrap_or(900),
            interval: body.interval.unwrap_or(5).max(5),
        })
    }

    pub async fn poll_device_flow(
        &self,
        client_id: &str,
        device_code: &str,
    ) -> AppResult<DeviceFlowPoll> {
        let url = format!("{}/login/oauth/access_token", self.oauth_base);
        let resp = self
            .http
            .post(&url)
            .header(ACCEPT, "application/json")
            .header(USER_AGENT, user_agent())
            .form(&[
                ("client_id", client_id.trim()),
                ("device_code", device_code.trim()),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ])
            .send()
            .await
            .map_err(|err| AppError::Validation(format!("GitHub token poll failed: {err}")))?;

        let body: RawTokenResponse = resp
            .json()
            .await
            .map_err(|err| AppError::Validation(format!("Invalid GitHub token response: {err}")))?;

        if let Some(token) = body.access_token.filter(|t| !t.trim().is_empty()) {
            return Ok(DeviceFlowPoll::Authorized {
                access_token: token,
            });
        }

        match body.error.as_deref() {
            Some("authorization_pending") => Ok(DeviceFlowPoll::Pending),
            Some("slow_down") => Ok(DeviceFlowPoll::SlowDown {
                interval: body.interval.unwrap_or(10).max(10),
            }),
            Some("expired_token") => Ok(DeviceFlowPoll::Expired),
            Some("access_denied") => Ok(DeviceFlowPoll::Denied),
            Some(other) => Err(AppError::Validation(format!(
                "GitHub OAuth error: {}",
                body.error_description.unwrap_or_else(|| other.to_owned())
            ))),
            None => Err(AppError::Validation(
                "Unexpected empty response from GitHub OAuth".into(),
            )),
        }
    }

    pub async fn fetch_username(&self, token: &str) -> AppResult<String> {
        let url = format!("{}/user", self.api_base);
        let resp = self
            .http
            .get(&url)
            .header(ACCEPT, "application/vnd.github+json")
            .header(USER_AGENT, user_agent())
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .send()
            .await
            .map_err(|err| AppError::Validation(format!("Failed to query GitHub user: {err}")))?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            return Err(AppError::Validation(
                "GitHub token is invalid or revoked.".into(),
            ));
        }
        if !resp.status().is_success() {
            return Err(AppError::Validation(format!(
                "GitHub /user returned HTTP {}",
                resp.status().as_u16()
            )));
        }

        let user: GitHubUser = resp
            .json()
            .await
            .map_err(|err| AppError::Validation(format!("Invalid GitHub user payload: {err}")))?;
        Ok(user.login)
    }
}

// ---------------------------------------------------------------------------
// Private Gist SyncProvider
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct GistFileDto {
    content: Option<String>,
    truncated: Option<bool>,
    raw_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GistDto {
    id: String,
    #[serde(default)]
    public: bool,
    updated_at: Option<String>,
    #[serde(default)]
    files: HashMap<String, GistFileDto>,
}

pub struct GitHubGistSyncProvider {
    http: reqwest::Client,
    api_base: String,
    token: String,
    gist_id: Mutex<Option<String>>,
}

impl GitHubGistSyncProvider {
    pub fn new(token: String, gist_id: Option<String>) -> Result<Self, SyncError> {
        Self::with_api_base(DEFAULT_GITHUB_API_BASE, token, gist_id)
    }

    pub fn with_api_base(
        api_base: &str,
        token: String,
        gist_id: Option<String>,
    ) -> Result<Self, SyncError> {
        if token.trim().is_empty() {
            return Err(SyncError::Unauthorized);
        }
        Ok(Self {
            http: build_http_client()?,
            api_base: api_base.trim_end_matches('/').to_owned(),
            token,
            gist_id: Mutex::new(gist_id.filter(|s| !s.trim().is_empty())),
        })
    }

    pub fn current_gist_id(&self) -> Option<String> {
        self.gist_id
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn set_gist_id(&self, id: Option<String>) {
        *self.gist_id.lock().unwrap_or_else(|e| e.into_inner()) = id;
    }

    /// Searches the authenticated user's gists for an existing private Kotozumi sync gist.
    async fn discover_gist_id(&self) -> Result<Option<String>, SyncError> {
        let url = format!("{}/gists?per_page=100", self.api_base);
        let resp = self
            .http
            .get(&url)
            .header(ACCEPT, "application/vnd.github+json")
            .header(USER_AGENT, user_agent())
            .header(AUTHORIZATION, format!("Bearer {}", self.token))
            .send()
            .await
            .map_err(|err| SyncError::Network(err.to_string()))?;

        check_github_status(resp.status())?;

        let gists: Vec<GistDto> = resp
            .json()
            .await
            .map_err(|err| SyncError::InvalidData(format!("Invalid GitHub gists list: {err}")))?;

        let found = gists
            .into_iter()
            .find(|g| !g.public && g.files.contains_key(SYNC_GIST_FILENAME))
            .map(|g| g.id);

        if let Some(ref id) = found {
            self.set_gist_id(Some(id.clone()));
        }
        Ok(found)
    }

    async fn fetch_gist(&self, id: &str) -> Result<Option<(GistDto, Option<String>)>, SyncError> {
        let url = format!("{}/gists/{id}", self.api_base);
        let resp = self
            .http
            .get(&url)
            .header(ACCEPT, "application/vnd.github+json")
            .header(USER_AGENT, user_agent())
            .header(AUTHORIZATION, format!("Bearer {}", self.token))
            .send()
            .await
            .map_err(|err| SyncError::Network(err.to_string()))?;

        if resp.status() == StatusCode::NOT_FOUND {
            self.set_gist_id(None);
            return Ok(None);
        }
        check_github_status(resp.status())?;

        let etag = resp
            .headers()
            .get(ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let gist: GistDto = resp
            .json()
            .await
            .map_err(|err| SyncError::InvalidData(format!("Invalid GitHub gist payload: {err}")))?;
        let version = etag.or_else(|| gist.updated_at.clone());
        Ok(Some((gist, version)))
    }

    async fn check_optimistic_version(
        &self,
        id: &str,
        expected_version: &str,
    ) -> Result<(), SyncError> {
        let url = format!("{}/gists/{id}", self.api_base);
        let mut req = self
            .http
            .get(&url)
            .header(ACCEPT, "application/vnd.github+json")
            .header(USER_AGENT, user_agent())
            .header(AUTHORIZATION, format!("Bearer {}", self.token));

        if expected_version.starts_with('"') || expected_version.starts_with("W/\"") {
            req = req.header(IF_NONE_MATCH, expected_version);
        }

        let resp = req
            .send()
            .await
            .map_err(|err| SyncError::Network(err.to_string()))?;

        if resp.status() == StatusCode::NOT_MODIFIED {
            return Ok(());
        }
        if resp.status() == StatusCode::NOT_FOUND {
            self.set_gist_id(None);
            return Err(SyncError::Conflict);
        }
        check_github_status(resp.status())?;

        let current_etag = resp
            .headers()
            .get(ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let gist: GistDto = resp
            .json()
            .await
            .map_err(|err| SyncError::InvalidData(format!("Invalid GitHub gist payload: {err}")))?;
        let current_version = current_etag.or(gist.updated_at);

        if current_version.as_deref() != Some(expected_version) {
            return Err(SyncError::Conflict);
        }
        Ok(())
    }
}

fn check_github_status(status: StatusCode) -> Result<(), SyncError> {
    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        return Err(SyncError::Unauthorized);
    }
    if status == StatusCode::PRECONDITION_FAILED || status == StatusCode::CONFLICT {
        return Err(SyncError::Conflict);
    }
    if !status.is_success() {
        return Err(SyncError::Remote(format!(
            "GitHub API returned HTTP {}",
            status.as_u16()
        )));
    }
    Ok(())
}

#[async_trait]
impl SyncProvider for GitHubGistSyncProvider {
    fn kind(&self) -> &'static str {
        "github"
    }

    async fn pull(&self) -> Result<Option<RemoteSnapshot>, SyncError> {
        let id = match self.current_gist_id() {
            Some(id) => id,
            None => match self.discover_gist_id().await? {
                Some(id) => id,
                None => return Ok(None),
            },
        };

        let Some((gist, version)) = self.fetch_gist(&id).await? else {
            return Ok(None);
        };

        let Some(file) = gist.files.get(SYNC_GIST_FILENAME) else {
            return Ok(None);
        };

        let raw_content = if file.truncated.unwrap_or(false) {
            let raw_url = file
                .raw_url
                .as_deref()
                .ok_or_else(|| SyncError::InvalidData("Truncated gist missing raw_url".into()))?;
            let resp = self
                .http
                .get(raw_url)
                .header(USER_AGENT, user_agent())
                .header(AUTHORIZATION, format!("Bearer {}", self.token))
                .send()
                .await
                .map_err(|err| SyncError::Network(err.to_string()))?;
            check_github_status(resp.status())?;
            resp.text()
                .await
                .map_err(|err| SyncError::Network(err.to_string()))?
        } else {
            file.content.clone().unwrap_or_default()
        };

        if raw_content.trim().is_empty() {
            return Ok(None);
        }

        let snapshot = PortableProfileSnapshot::from_json_str(&raw_content)
            .map_err(|err| SyncError::InvalidData(err.to_string()))?;

        Ok(Some(RemoteSnapshot { snapshot, version }))
    }

    async fn push(
        &self,
        snapshot: &PortableProfileSnapshot,
        expected_version: Option<&str>,
    ) -> Result<Option<String>, SyncError> {
        let json_content = snapshot
            .to_json_pretty()
            .map_err(|err| SyncError::InvalidData(err.to_string()))?;

        let existing_id = self.current_gist_id();

        if let Some(id) = existing_id {
            if let Some(expected) = expected_version {
                self.check_optimistic_version(&id, expected).await?;
            }
            let url = format!("{}/gists/{id}", self.api_base);
            let resp = self
                .http
                .patch(&url)
                .header(ACCEPT, "application/vnd.github+json")
                .header(USER_AGENT, user_agent())
                .header(AUTHORIZATION, format!("Bearer {}", self.token))
                .json(&json!({
                    "description": SYNC_GIST_DESCRIPTION,
                    "files": {
                        SYNC_GIST_FILENAME: {
                            "content": json_content
                        }
                    }
                }))
                .send()
                .await
                .map_err(|err| SyncError::Network(err.to_string()))?;

            check_github_status(resp.status())?;
            let etag = resp
                .headers()
                .get(ETAG)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            let gist: GistDto = resp
                .json()
                .await
                .map_err(|err| SyncError::InvalidData(format!("Invalid PATCH gist response: {err}")))?;
            Ok(etag.or(gist.updated_at))
        } else {
            let url = format!("{}/gists", self.api_base);
            let resp = self
                .http
                .post(&url)
                .header(ACCEPT, "application/vnd.github+json")
                .header(USER_AGENT, user_agent())
                .header(AUTHORIZATION, format!("Bearer {}", self.token))
                .json(&json!({
                    "description": SYNC_GIST_DESCRIPTION,
                    "public": false,
                    "files": {
                        SYNC_GIST_FILENAME: {
                            "content": json_content
                        }
                    }
                }))
                .send()
                .await
                .map_err(|err| SyncError::Network(err.to_string()))?;

            check_github_status(resp.status())?;
            let etag = resp
                .headers()
                .get(ETAG)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            let gist: GistDto = resp
                .json()
                .await
                .map_err(|err| SyncError::InvalidData(format!("Invalid POST gist response: {err}")))?;
            self.set_gist_id(Some(gist.id));
            Ok(etag.or(gist.updated_at))
        }
    }
}
