//! Structured tracing initialization shared across Vault binaries.

use tracing_subscriber::EnvFilter;

use crate::config::LogFormat;

/// Initializes the global `tracing` subscriber using `RUST_LOG`.
///
/// Defaults to `info` when `RUST_LOG` is unset. Calling this function more than
/// once is safe and becomes a no-op so integration tests can invoke it freely.
pub fn init_tracing(format: LogFormat) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    match format {
        LogFormat::Compact => {
            let _ = tracing_subscriber::fmt()
                .with_env_filter(filter)
                .compact()
                .with_target(true)
                .try_init();
        }
        LogFormat::Json => {
            let _ = tracing_subscriber::fmt()
                .with_env_filter(filter)
                .json()
                .with_target(true)
                .with_current_span(true)
                .try_init();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_tracing_is_idempotent() {
        init_tracing(LogFormat::Compact);
        init_tracing(LogFormat::Json);
    }
}
