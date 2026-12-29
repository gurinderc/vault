//! Core shared conventions for Vault.
//!
//! This crate provides strongly typed configuration, structured error types,
//! and tracing initialization shared across Vault services and tools.

pub mod config;
pub mod error;
pub mod object;
pub mod telemetry;

pub use config::{LogFormat, NodeConfig};
pub use error::{ErrorCode, Result, VaultError};
pub use object::{
    CompressionType, FencingToken, ObjectId, ObjectLifecycle, ObjectMetadata, ReplicaState,
    CURRENT_COMPRESSION_FORMAT_VERSION, CURRENT_OBJECT_FORMAT_VERSION, OBJECT_ID_LEN,
};
pub use telemetry::init_tracing;
