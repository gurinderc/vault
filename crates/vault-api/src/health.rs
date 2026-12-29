//! Health check services for Vault nodes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tonic::{Request, Response, Status};
use tonic_health::server::HealthReporter;
use vault_core::{NodeConfig, Result};

use crate::v1::node_health_service_server::{NodeHealthService, NodeHealthServiceServer};
use crate::v1::{HealthCheckRequest, HealthCheckResponse, NodeId, ServingStatus};

/// Version string reported by the `vault.v1` gRPC API.
pub const API_VERSION: &str = "v1";

/// Vault-specific gRPC health and node-identity service.
#[derive(Debug, Clone)]
pub struct VaultHealthService {
    node_id: String,
    serving: Arc<AtomicBool>,
}

impl VaultHealthService {
    /// Creates a new health service initialized in the `SERVING` state.
    pub fn new(node_id: impl Into<String>) -> Self {
        Self {
            node_id: node_id.into(),
            serving: Arc::new(AtomicBool::new(true)),
        }
    }

    /// Creates a health service configured from a [`NodeConfig`].
    pub fn from_config(config: &NodeConfig) -> Self {
        Self::new(config.node_id.clone())
    }

    /// Updates whether the node reports itself as `SERVING` or `NOT_SERVING`.
    pub fn set_serving(&self, serving: bool) {
        self.serving.store(serving, Ordering::Release);
    }

    /// Returns whether the node currently reports itself as `SERVING`.
    pub fn is_serving(&self) -> bool {
        self.serving.load(Ordering::Acquire)
    }

    /// Wraps this service in a Tonic server handle.
    pub fn into_server(self) -> NodeHealthServiceServer<Self> {
        NodeHealthServiceServer::new(self)
    }
}

#[tonic::async_trait]
impl NodeHealthService for VaultHealthService {
    async fn check(
        &self,
        _request: Request<HealthCheckRequest>,
    ) -> std::result::Result<Response<HealthCheckResponse>, Status> {
        let status = if self.is_serving() {
            ServingStatus::Serving
        } else {
            ServingStatus::NotServing
        };

        Ok(Response::new(HealthCheckResponse {
            status: status as i32,
            node_id: Some(NodeId {
                value: self.node_id.clone(),
            }),
            api_version: API_VERSION.to_owned(),
        }))
    }
}

/// Builds the standard `grpc.health.v1.Health` reporter and server pair.
///
/// Marks both the overall server (`""`) and [`NodeHealthServiceServer`] as
/// `SERVING` once initialized.
pub async fn health_reporter() -> Result<(
    HealthReporter,
    tonic_health::pb::health_server::HealthServer<impl tonic_health::pb::health_server::Health>,
)> {
    let (reporter, service) = tonic_health::server::health_reporter();
    reporter
        .set_serving::<NodeHealthServiceServer<VaultHealthService>>()
        .await;
    reporter
        .set_service_status("", tonic_health::ServingStatus::Serving)
        .await;
    Ok((reporter, service))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reports_serving_and_not_serving_transitions() {
        let service = VaultHealthService::new("node-test");
        assert!(service.is_serving());

        let resp = service
            .check(Request::new(HealthCheckRequest {}))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(resp.status, ServingStatus::Serving as i32);
        assert_eq!(resp.node_id.unwrap().value, "node-test");
        assert_eq!(resp.api_version, API_VERSION);

        service.set_serving(false);
        let resp = service
            .check(Request::new(HealthCheckRequest {}))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(resp.status, ServingStatus::NotServing as i32);
    }
}
