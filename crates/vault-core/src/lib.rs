//! Core shared conventions for Vault.
//!
//! This crate provides strongly typed configuration, structured error types,
//! and tracing initialization shared across Vault services and tools.

pub mod config;
pub mod error;
pub mod telemetry;

pub use config::{LogFormat, NodeConfig};
pub use error::{ErrorCode, Result, VaultError};
pub use telemetry::init_tracing;
