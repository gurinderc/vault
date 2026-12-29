//! Vault node runtime library.
//!
//! Binds the gRPC listener and serves the standard `grpc.health.v1.Health`
//! service alongside `vault.v1.NodeHealthService`.

use std::future::Future;
use std::net::SocketAddr;

use tokio::net::TcpListener;
use tonic::transport::Server;
use tonic_health::ServingStatus;
use tracing::info;
use vault_api::{health_reporter, VaultHealthService};
use vault_core::{NodeConfig, Result, VaultError};

/// Runs a Vault node using a pre-bound [`TcpListener`] until `shutdown` resolves.
///
/// Accepting a bound listener allows both production startups and integration
/// tests using ephemeral ports (`127.0.0.1:0`) to share the exact same server path.
pub async fn serve_with_listener<F>(
    config: NodeConfig,
    listener: TcpListener,
    shutdown: F,
) -> Result<()>
where
    F: Future<Output = ()> + Send + 'static,
{
    let local_addr: SocketAddr = listener.local_addr()?;
    let (health_tx, health_service) = health_reporter().await?;
    let vault_health = VaultHealthService::from_config(&config);
    let vault_health_flag = vault_health.clone();

    info!(
        node_id = %config.node_id,
        listen_addr = %local_addr,
        "starting Vault node gRPC server"
    );

    let incoming = tokio_stream::wrappers::TcpListenerStream::new(listener);

    let result = Server::builder()
        .add_service(health_service)
        .add_service(vault_health.into_server())
        .serve_with_incoming_shutdown(incoming, async move {
            shutdown.await;
            vault_health_flag.set_serving(false);
            health_tx
                .set_service_status("", ServingStatus::NotServing)
                .await;
            info!(node_id = %config.node_id, "shutting down Vault node gRPC server");
        })
        .await;

    result.map_err(|err| VaultError::Transport(format!("gRPC server error: {err}")))
}

/// Binds to `config.grpc_addr` and runs the Vault node until `shutdown` resolves.
pub async fn run_node<F>(config: NodeConfig, shutdown: F) -> Result<()>
where
    F: Future<Output = ()> + Send + 'static,
{
    let listener = TcpListener::bind(config.grpc_addr).await?;
    serve_with_listener(config, listener, shutdown).await
}
