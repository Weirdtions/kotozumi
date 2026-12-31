//! Haruhi 1.0 (`haruhi-intelligence-1.0`). Local, deterministic reading assistance.
mod context;
mod study;

pub(crate) use context::{noun_hint, rank};
pub(crate) use study::{report, Report};
