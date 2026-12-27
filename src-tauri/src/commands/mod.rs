//! Tauri command handlers, grouped by domain. Handlers stay thin: validation +
//! orchestration of `db`, `integrations`, `texthook`, `telemetry` and `platform`.

pub mod jiten;
pub mod launcher;
pub mod library;
pub mod reader;
pub mod settings;
pub mod stats;
pub mod dictionary;
pub mod mining;
