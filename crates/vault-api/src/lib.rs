//! Shared gRPC API definitions and service implementations for Vault.

/// Generated protobuf and Tonic gRPC types for `vault.v1`.
#[allow(missing_docs, clippy::all)]
pub mod v1 {
    tonic::include_proto!("vault.v1");
}

pub mod error;
pub mod health;

pub use error::to_status;
pub use health::{health_reporter, VaultHealthService, API_VERSION};
