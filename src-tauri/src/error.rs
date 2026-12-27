//! Typed application errors, serialisable to the frontend as
//! `{ "kind": "...", "message": "..." }`.

use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};

use crate::integrations::jiten::JitenError;
use crate::integrations::secrets::SecretError;
use crate::platform::PlatformError;

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("migration error: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),

    #[error(transparent)]
    Jiten(#[from] JitenError),

    #[error(transparent)]
    Secret(#[from] SecretError),

    #[error(transparent)]
    Platform(#[from] PlatformError),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("{0}")]
    NotFound(String),

    #[error("{0}")]
    Validation(String),

    #[error("{0}")]
    Conflict(String),

    #[error("tauri error: {0}")]
    Tauri(#[from] tauri::Error),
}

impl AppError {
    /// Stable machine-readable discriminator for the frontend.
    pub fn kind(&self) -> &'static str {
        match self {
            AppError::Database(_) | AppError::Migration(_) => "database",
            AppError::Jiten(e) => e.kind(),
            AppError::Secret(_) => "secret",
            AppError::Platform(_) => "platform",
            AppError::Io(_) => "io",
            AppError::NotFound(_) => "notFound",
            AppError::Validation(_) => "validation",
            AppError::Conflict(_) => "conflict",
            AppError::Tauri(_) => "tauri",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut s = serializer.serialize_struct("AppError", 2)?;
        s.serialize_field("kind", self.kind())?;
        s.serialize_field("message", &self.to_string())?;
        s.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialises_with_kind_and_message() {
        let err = AppError::Jiten(JitenError::Unauthorized);
        let json = serde_json::to_value(&err).unwrap();
        assert_eq!(json["kind"], "jitenUnauthorized");
        assert!(json["message"].as_str().unwrap().contains("API key"));
    }
}
