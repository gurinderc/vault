//! Entry point for the `vault-cli` command-line client.

use std::time::Duration;

use clap::{Parser, Subcommand};
use tonic::transport::Endpoint;
use tonic_health::pb::health_client::HealthClient;
use tonic_health::pb::HealthCheckRequest as GrpcHealthCheckRequest;
use vault_api::v1::node_health_service_client::NodeHealthServiceClient;
use vault_api::v1::{HealthCheckRequest, ServingStatus};
use vault_core::{init_tracing, LogFormat, Result, VaultError};

/// Command-line interface for Vault.
#[derive(Debug, Parser)]
#[command(name = "vault-cli", version, about = "Vault cluster CLI")]
struct Cli {
    /// Structured log format (`compact` or `json`).
    #[arg(long, env = "VAULT_LOG_FORMAT", default_value = "compact")]
    log_format: LogFormat,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Query both standard gRPC and Vault health services on a node.
    Health {
        /// Node gRPC endpoint URL (e.g. http://127.0.0.1:50051).
        #[arg(long, env = "VAULT_ENDPOINT", default_value = "http://127.0.0.1:50051")]
        endpoint: String,

        /// Request timeout in seconds.
        #[arg(long, default_value_t = 5)]
        timeout_secs: u64,
    },
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    init_tracing(cli.log_format);

    let result = match cli.command {
        Command::Health {
            endpoint,
            timeout_secs,
        } => check_health(&endpoint, Duration::from_secs(timeout_secs)).await,
    };

    if let Err(err) = result {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

async fn check_health(endpoint: &str, timeout: Duration) -> Result<()> {
    let channel = Endpoint::from_shared(endpoint.to_owned())
        .map_err(|err| VaultError::InvalidConfig(format!("invalid endpoint '{endpoint}': {err}")))?
        .connect_timeout(timeout)
        .timeout(timeout)
        .connect()
        .await
        .map_err(|err| VaultError::Transport(format!("failed to connect to {endpoint}: {err}")))?;

    let mut std_client = HealthClient::new(channel.clone());
    let std_resp = std_client
        .check(GrpcHealthCheckRequest {
            service: String::new(),
        })
        .await
        .map_err(|err| VaultError::Transport(format!("grpc.health.v1.Health/Check failed: {err}")))?
        .into_inner();

    let mut vault_client = NodeHealthServiceClient::new(channel);
    let vault_resp = vault_client
        .check(HealthCheckRequest {})
        .await
        .map_err(|err| {
            VaultError::Transport(format!("vault.v1.NodeHealthService/Check failed: {err}"))
        })?
        .into_inner();

    let std_serving =
        std_resp.status == tonic_health::pb::health_check_response::ServingStatus::Serving as i32;
    let vault_status =
        ServingStatus::try_from(vault_resp.status).unwrap_or(ServingStatus::Unspecified);
    let node_id = vault_resp
        .node_id
        .map(|id| id.value)
        .unwrap_or_else(|| "unknown".to_owned());

    println!(
        "endpoint={endpoint} grpc_health={} node_id={node_id} api_version={} vault_status={:?}",
        if std_serving {
            "SERVING"
        } else {
            "NOT_SERVING"
        },
        vault_resp.api_version,
        vault_status
    );

    if !(std_serving && vault_status == ServingStatus::Serving) {
        return Err(VaultError::Transport(
            "target Vault node is not serving".into(),
        ));
    }

    Ok(())
}
