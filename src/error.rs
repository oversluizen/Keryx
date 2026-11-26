//! Typed domain errors for the Keryx pipeline.

use thiserror::Error;

/// Central error enumeration for all Keryx operations.
#[derive(Debug, Error)]
pub enum KeryxError {
    /// Configuration or profile deserialization and validation error.
    #[error("Configuration error: {0}")]
    Config(String),

    /// File system or I/O operation failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON serialization or deserialization failure.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// SQLite database query, transaction, or migration failure.
    #[cfg(not(target_arch = "wasm32"))]
    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),

    /// SQLite database query, transaction, or migration failure (WebAssembly target).
    #[cfg(target_arch = "wasm32")]
    #[error("Database error: {0}")]
    Database(String),

    /// Invariant or schema validation violation.
    #[error("Validation error: {0}")]
    Validation(String),

    /// State machine transition violation.
    #[error("Invalid state transition from '{from}' to '{to}': {reason}")]
    StateTransition {
        /// Source state name.
        from: String,
        /// Target state name.
        to: String,
        /// Human-readable explanation.
        reason: String,
    },

    /// Human review gate rejection or prerequisite missing.
    #[error("Human approval gate '{gate}' rejected or prerequisite missing: {details}")]
    GateNotApproved {
        /// Name of the gate (Gate 1, Gate 2, Gate 3).
        gate: String,
        /// Detailed reason.
        details: String,
    },

    /// Audio restoration DSP or filter graph failure.
    #[error("Audio restoration error: {0}")]
    AudioProcessing(String),

    /// Metadata generation or tag budget error.
    #[error("Metadata error: {0}")]
    Metadata(String),

    /// YouTube OAuth or API communication failure.
    #[error("YouTube service error: {0}")]
    YouTube(String),

    /// No usable OAuth credential: a (browser) login is required before continuing.
    #[error("YouTube login vereist: {0}")]
    AuthRequired(String),
}
