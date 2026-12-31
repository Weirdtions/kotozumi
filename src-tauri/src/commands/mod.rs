//! Tauri command handlers, grouped by domain. Handlers stay thin: validation +
//! orchestration of `db`, `integrations`, `texthook`, `telemetry` and `platform`.

pub mod dictionary;
pub mod games;
pub mod jiten;
pub mod launcher;
pub mod library;
pub mod mining;
pub mod ocr;
pub mod reader;
pub mod settings;
pub mod stats;
pub mod sync;
pub mod updates;
