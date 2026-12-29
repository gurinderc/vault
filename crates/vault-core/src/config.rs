//! Strongly typed configuration types and environment loading.

use std::net::SocketAddr;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{Result, VaultError};

/// Default gRPC listen address for a local Vault node.
pub const DEFAULT_GRPC_ADDR: &str = "127.0.0.1:50051";

/// Supported structured logging output formats.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogFormat {
    /// Compact human-readable terminal logs.
    #[default]
    Compact,
    /// Structured JSON log lines.
    Json,
}

impl FromStr for LogFormat {
    type Err = VaultError;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "compact" | "text" => Ok(Self::Compact),
            "json" => Ok(Self::Json),
            other => Err(VaultError::InvalidConfig(format!(
                "unsupported VAULT_LOG_FORMAT '{other}' (expected 'compact' or 'json')"
            ))),
        }
    }
}

/// Runtime configuration for a single Vault node process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeConfig {
    /// Stable node identifier.
    pub node_id: String,
    /// TCP socket address the gRPC server binds to.
    pub grpc_addr: SocketAddr,
    /// Output format for structured logs.
    pub log_format: LogFormat,
    /// Optional PostgreSQL connection URL (required in metadata phases).
    pub postgres_url: Option<String>,
    /// Optional etcd client endpoints for cluster coordination.
    pub etcd_endpoints: Vec<String>,
}

impl NodeConfig {
    /// Loads node configuration from environment variables and validates it.
    ///
    /// Recognized variables:
    /// - `VAULT_NODE_ID` (defaults to a generated `node-<uuid>`)
    /// - `VAULT_GRPC_ADDR` (defaults to `127.0.0.1:50051`)
    /// - `VAULT_LOG_FORMAT` (`compact` or `json`, defaults to `compact`)
    /// - `VAULT_POSTGRES_URL` (optional)
    /// - `VAULT_ETCD_ENDPOINTS` (optional comma-separated list)
    pub fn from_env() -> Result<Self> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Loads and validates node configuration from an arbitrary lookup closure.
    pub fn from_lookup<F>(lookup: F) -> Result<Self>
    where
        F: Fn(&str) -> Option<String>,
    {
        let node_id = match lookup("VAULT_NODE_ID") {
            Some(id) if !id.trim().is_empty() => id.trim().to_owned(),
            Some(_) => {
                return Err(VaultError::InvalidConfig(
                    "VAULT_NODE_ID must not be empty".into(),
                ));
            }
            None => format!("node-{}", Uuid::new_v4()),
        };

        let raw_addr = lookup("VAULT_GRPC_ADDR").unwrap_or_else(|| DEFAULT_GRPC_ADDR.to_owned());
        let grpc_addr = raw_addr.trim().parse::<SocketAddr>().map_err(|err| {
            VaultError::InvalidConfig(format!("invalid VAULT_GRPC_ADDR '{raw_addr}': {err}"))
        })?;

        let log_format = match lookup("VAULT_LOG_FORMAT") {
            Some(raw) => raw.parse::<LogFormat>()?,
            None => LogFormat::default(),
        };

        let postgres_url = lookup("VAULT_POSTGRES_URL")
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());

        let etcd_endpoints = lookup("VAULT_ETCD_ENDPOINTS")
            .map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();

        let config = Self {
            node_id,
            grpc_addr,
            log_format,
            postgres_url,
            etcd_endpoints,
        };
        config.validate()?;
        Ok(config)
    }

    /// Validates invariants on this configuration.
    pub fn validate(&self) -> Result<()> {
        if self.node_id.trim().is_empty() {
            return Err(VaultError::InvalidConfig(
                "node_id must not be empty".into(),
            ));
        }
        if self.node_id.len() > 128 {
            return Err(VaultError::InvalidConfig(
                "node_id must be at most 128 characters".into(),
            ));
        }
        if let Some(url) = &self.postgres_url {
            if !(url.starts_with("postgres://") || url.starts_with("postgresql://")) {
                return Err(VaultError::InvalidConfig(
                    "postgres_url must start with 'postgres://' or 'postgresql://'".into(),
                ));
            }
        }
        for endpoint in &self.etcd_endpoints {
            if !(endpoint.starts_with("http://") || endpoint.starts_with("https://")) {
                return Err(VaultError::InvalidConfig(format!(
                    "etcd endpoint '{endpoint}' must start with 'http://' or 'https://'"
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn lookup_from(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |key| map.get(key).cloned()
    }

    #[test]
    fn defaults_are_valid() {
        let cfg = NodeConfig::from_lookup(lookup_from(&[])).unwrap();
        assert!(cfg.node_id.starts_with("node-"));
        assert_eq!(cfg.grpc_addr, DEFAULT_GRPC_ADDR.parse().unwrap());
        assert_eq!(cfg.log_format, LogFormat::Compact);
        assert!(cfg.postgres_url.is_none());
        assert!(cfg.etcd_endpoints.is_empty());
    }

    #[test]
    fn parses_explicit_values() {
        let cfg = NodeConfig::from_lookup(lookup_from(&[
            ("VAULT_NODE_ID", "vault-a"),
            ("VAULT_GRPC_ADDR", "127.0.0.1:6000"),
            ("VAULT_LOG_FORMAT", "json"),
            (
                "VAULT_POSTGRES_URL",
                "postgres://vault@127.0.0.1:5432/vault",
            ),
            (
                "VAULT_ETCD_ENDPOINTS",
                "http://127.0.0.1:2379, http://127.0.0.1:22379",
            ),
        ]))
        .unwrap();

        assert_eq!(cfg.node_id, "vault-a");
        assert_eq!(cfg.grpc_addr.port(), 6000);
        assert_eq!(cfg.log_format, LogFormat::Json);
        assert_eq!(
            cfg.postgres_url.as_deref(),
            Some("postgres://vault@127.0.0.1:5432/vault")
        );
        assert_eq!(cfg.etcd_endpoints.len(), 2);
    }

    #[test]
    fn rejects_empty_node_id() {
        let err = NodeConfig::from_lookup(lookup_from(&[("VAULT_NODE_ID", "   ")])).unwrap_err();
        assert_eq!(err.code(), crate::ErrorCode::InvalidArgument);
    }

    #[test]
    fn rejects_invalid_grpc_addr() {
        let err = NodeConfig::from_lookup(lookup_from(&[("VAULT_GRPC_ADDR", "not-an-addr")]))
            .unwrap_err();
        assert_eq!(err.code(), crate::ErrorCode::InvalidArgument);
    }

    #[test]
    fn rejects_invalid_log_format() {
        let err = NodeConfig::from_lookup(lookup_from(&[("VAULT_LOG_FORMAT", "xml")])).unwrap_err();
        assert_eq!(err.code(), crate::ErrorCode::InvalidArgument);
    }

    #[test]
    fn rejects_invalid_postgres_scheme() {
        let err = NodeConfig::from_lookup(lookup_from(&[(
            "VAULT_POSTGRES_URL",
            "mysql://127.0.0.1/vault",
        )]))
        .unwrap_err();
        assert_eq!(err.code(), crate::ErrorCode::InvalidArgument);
    }

    #[test]
    fn rejects_invalid_etcd_endpoint() {
        let err =
            NodeConfig::from_lookup(lookup_from(&[("VAULT_ETCD_ENDPOINTS", "127.0.0.1:2379")]))
                .unwrap_err();
        assert_eq!(err.code(), crate::ErrorCode::InvalidArgument);
    }
}
