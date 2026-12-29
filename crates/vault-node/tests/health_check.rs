//! Integration tests verifying real gRPC health checks against `vault-node`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tonic::transport::Channel;
use tonic_health::pb::health_client::HealthClient;
use tonic_health::pb::HealthCheckRequest as GrpcHealthCheckRequest;
use vault_api::v1::node_health_service_client::NodeHealthServiceClient;
use vault_api::v1::{HealthCheckRequest, ServingStatus};
use vault_core::{LogFormat, NodeConfig};

#[tokio::test]
async fn serves_standard_and_vault_health_checks_and_shuts_down_cleanly() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let config = NodeConfig {
        node_id: "node-integration-1".to_owned(),
        grpc_addr: addr,
        log_format: LogFormat::Compact,
        postgres_url: None,
        etcd_endpoints: Vec::new(),
    };

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let server = tokio::spawn(async move {
        vault_node::serve_with_listener(config, listener, async move {
            let _ = shutdown_rx.await;
        })
        .await
    });

    let endpoint = format!("http://{addr}");
    let channel = Channel::from_shared(endpoint)
        .unwrap()
        .connect()
        .await
        .unwrap();

    // Standard grpc.health.v1.Health check.
    let mut std_client = HealthClient::new(channel.clone());
    let std_resp = std_client
        .check(GrpcHealthCheckRequest {
            service: String::new(),
        })
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        std_resp.status,
        tonic_health::pb::health_check_response::ServingStatus::Serving as i32
    );

    // Vault-specific NodeHealthService check.
    let mut vault_client = NodeHealthServiceClient::new(channel);
    let vault_resp = vault_client
        .check(HealthCheckRequest {})
        .await
        .unwrap()
        .into_inner();
    assert_eq!(vault_resp.status, ServingStatus::Serving as i32);
    assert_eq!(vault_resp.node_id.unwrap().value, "node-integration-1");
    assert_eq!(vault_resp.api_version, vault_api::API_VERSION);

    // Trigger graceful shutdown and confirm server exits cleanly.
    shutdown_tx.send(()).unwrap();
    let server_result = server.await.unwrap();
    assert!(server_result.is_ok());
}

#[tokio::test]
async fn health_check_fails_for_unreachable_endpoint() {
    // Bind and immediately drop a listener to reserve an unused local port.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);

    let endpoint = format!("http://{addr}");
    let connect_result = Channel::from_shared(endpoint).unwrap().connect().await;
    assert!(connect_result.is_err());
}
