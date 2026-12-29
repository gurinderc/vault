//! Structured error types shared across Vault crates.

use std::fmt;

use thiserror::Error;

/// Convenience result alias using [`VaultError`].
pub type Result<T> = std::result::Result<T, VaultError>;

/// Machine-readable error categories suitable for API and gRPC error mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    /// Request or configuration validation failed.
    InvalidArgument,
    /// Required resource could not be found.
    NotFound,
    /// Underlying I/O operation failed.
    IoError,
    /// Network or RPC transport failed.
    Unavailable,
    /// Cryptographic integrity verification failed.
    IntegrityMismatch,
    /// Invalid state machine transition requested.
    InvalidTransition,
    /// Configured resource or decompression size limit was exceeded.
    LimitExceeded,
    /// Unexpected internal error.
    Internal,
}

impl ErrorCode {
    /// Returns the stable uppercase string identifier for this error code.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidArgument => "INVALID_ARGUMENT",
            Self::NotFound => "NOT_FOUND",
            Self::IoError => "IO_ERROR",
            Self::Unavailable => "UNAVAILABLE",
            Self::IntegrityMismatch => "INTEGRITY_MISMATCH",
            Self::InvalidTransition => "INVALID_TRANSITION",
            Self::LimitExceeded => "LIMIT_EXCEEDED",
            Self::Internal => "INTERNAL",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Top-level error type for Vault foundation operations.
#[derive(Debug, Error)]
pub enum VaultError {
    /// Invalid configuration parameter or environment value.
    #[error("invalid configuration: {0}")]
    InvalidConfig(String),

    /// Referenced resource does not exist.
    #[error("not found: {0}")]
    NotFound(String),

    /// Operating system I/O failure.
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),

    /// Transport or RPC communication error.
    #[error("transport error: {0}")]
    Transport(String),

    /// Content hash did not match expected cryptographic identity.
    #[error("integrity mismatch: expected {expected}, actual {actual}")]
    IntegrityMismatch {
        /// Expected hex-encoded digest.
        expected: String,
        /// Actual computed hex-encoded digest.
        actual: String,
    },

    /// Illegal lifecycle or operation state transition.
    #[error("invalid state transition from {from} to {to}")]
    InvalidTransition {
        /// Previous state label.
        from: String,
        /// Rejected target state label.
        to: String,
    },

    /// Payload exceeded a configured safety limit.
    #[error("limit exceeded: {0}")]
    LimitExceeded(String),

    /// Compression or decompression failure.
    #[error("compression error: {0}")]
    Compression(String),

    /// Internal invariant or runtime failure.
    #[error("internal error: {0}")]
    Internal(String),
}

impl VaultError {
    /// Maps this error to its stable [`ErrorCode`].
    pub const fn code(&self) -> ErrorCode {
        match self {
            Self::InvalidConfig(_) => ErrorCode::InvalidArgument,
            Self::NotFound(_) => ErrorCode::NotFound,
            Self::Io(_) => ErrorCode::IoError,
            Self::Transport(_) => ErrorCode::Unavailable,
            Self::IntegrityMismatch { .. } => ErrorCode::IntegrityMismatch,
            Self::InvalidTransition { .. } => ErrorCode::InvalidTransition,
            Self::LimitExceeded(_) => ErrorCode::LimitExceeded,
            Self::Compression(_) => ErrorCode::Internal,
            Self::Internal(_) => ErrorCode::Internal,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_codes_match_variants() {
        assert_eq!(
            VaultError::InvalidConfig("bad port".into()).code(),
            ErrorCode::InvalidArgument
        );
        assert_eq!(
            VaultError::NotFound("node".into()).code(),
            ErrorCode::NotFound
        );
        assert_eq!(
            VaultError::Io(std::io::Error::other("disk")).code(),
            ErrorCode::IoError
        );
        assert_eq!(
            VaultError::Transport("timeout".into()).code(),
            ErrorCode::Unavailable
        );
        assert_eq!(
            VaultError::Internal("bug".into()).code(),
            ErrorCode::Internal
        );
    }

    #[test]
    fn error_code_display_is_stable() {
        assert_eq!(ErrorCode::InvalidArgument.to_string(), "INVALID_ARGUMENT");
        assert_eq!(ErrorCode::Unavailable.to_string(), "UNAVAILABLE");
    }
}
