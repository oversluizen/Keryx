//! `keryx` — Transcript-First Sermon Restoration, Alignment, Shorts Studio & Publishing Pipeline.
//!
//! Grounded in `SPEC-001-KERYX-ARCHITECTURE-AND-WORKFLOW.md` and `GL-1015`.

#![deny(missing_docs)]

pub mod config;
pub mod domain;
pub mod error;
pub mod services;
pub mod storage;
pub mod ui;

pub use error::KeryxError;

/// Returns the crate version extracted from `Cargo.toml`.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
