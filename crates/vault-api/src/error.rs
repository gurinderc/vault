//! Conversion between [`vault_core::VaultError`] and [`tonic::Status`].

use tonic::{Code, Status};
use vault_core::{ErrorCode, VaultError};

/// Converts a domain [`VaultError`] into a structured [`tonic::Status`].
///
/// The error code prefix is included in the message so clients receive a
/// machine-readable identifier alongside the human-readable description.
pub fn to_status(err: &VaultError) -> Status {
    let code = match err.code() {
        ErrorCode::InvalidArgument => Code::InvalidArgument,
        ErrorCode::NotFound => Code::NotFound,
        ErrorCode::IoError => Code::Internal,
        ErrorCode::Unavailable => Code::Unavailable,
        ErrorCode::IntegrityMismatch => Code::DataLoss,
        ErrorCode::InvalidTransition => Code::FailedPrecondition,
        ErrorCode::LimitExceeded => Code::ResourceExhausted,
        ErrorCode::Internal => Code::Internal,
    };

    Status::new(code, format!("{}: {err}", err.code()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_error_codes_to_expected_grpc_codes() {
        let status = to_status(&VaultError::InvalidConfig("bad port".into()));
        assert_eq!(status.code(), Code::InvalidArgument);
        assert!(status.message().contains("INVALID_ARGUMENT"));

        let status = to_status(&VaultError::NotFound("obj".into()));
        assert_eq!(status.code(), Code::NotFound);

        let status = to_status(&VaultError::Transport("down".into()));
        assert_eq!(status.code(), Code::Unavailable);

        let status = to_status(&VaultError::Internal("oops".into()));
        assert_eq!(status.code(), Code::Internal);
    }
}
