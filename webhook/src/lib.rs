#![forbid(unsafe_code)]

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{get, post},
};
use deletesense_engine::{DependencyGraph, Kind, ResourceId};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

pub mod cluster;

const ADMISSION_API: &str = "admission.k8s.io/v1";

pub struct Snapshot {
    pub graph: DependencyGraph,
    pub synchronized: bool,
}

pub type GraphReader = watch::Receiver<Option<Arc<Snapshot>>>;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Review {
    api_version: String,
    kind: String,
    request: DeleteRequest,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeleteRequest {
    uid: String,
    operation: String,
    kind: GroupKind,
    name: Option<String>,
    namespace: Option<String>,
    sub_resource: Option<String>,
}

#[derive(Deserialize)]
struct GroupKind {
    #[serde(default)]
    group: String,
    kind: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Decision {
    api_version: &'static str,
    kind: &'static str,
    response: AdmissionResponse,
}

#[derive(Serialize)]
struct AdmissionResponse {
    uid: String,
    allowed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    warnings: Option<Vec<String>>,
}

pub fn router(graph: GraphReader) -> Router {
    Router::new()
        .route("/livez", get(|| async { StatusCode::NO_CONTENT }))
        .route("/readyz", get(readiness))
        .route("/validate", post(validate))
        .with_state(graph)
}

async fn readiness(State(graph): State<GraphReader>) -> StatusCode {
    if graph
        .borrow()
        .as_ref()
        .is_some_and(|snapshot| snapshot.synchronized)
    {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

async fn validate(
    State(graph): State<GraphReader>,
    Json(review): Json<Review>,
) -> Result<Json<Decision>, StatusCode> {
    if review.api_version != ADMISSION_API
        || review.kind != "AdmissionReview"
        || review.request.uid.is_empty()
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let request = review.request;
    let warnings = if let Some(target) = request.target() {
        let snapshot = graph.borrow().clone();
        let mut warnings = Vec::new();
        if let Some(snapshot) = &snapshot {
            let count = if target.kind == Kind::Namespace {
                snapshot.graph.namespace_impact(&target.name).len()
            } else {
                snapshot.graph.impact(&target).len()
            };
            if count > 0 {
                warnings.push(format!("DeleteSense found references to this resource ({count} total). Run kubectl deletesense to inspect the impact."));
            }
        }
        if snapshot.is_none_or(|snapshot| !snapshot.synchronized) {
            warnings.push("DeleteSense has an incomplete dependency snapshot. Some deletion impacts are unknown.".into());
        }
        (!warnings.is_empty()).then_some(warnings)
    } else {
        None
    };
    Ok(Json(Decision {
        api_version: ADMISSION_API,
        kind: "AdmissionReview",
        response: AdmissionResponse {
            uid: request.uid,
            allowed: true,
            warnings,
        },
    }))
}

impl DeleteRequest {
    fn target(&self) -> Option<ResourceId> {
        if self.operation != "DELETE"
            || self
                .sub_resource
                .as_ref()
                .is_some_and(|name| !name.is_empty())
        {
            return None;
        }
        let kind = match (self.kind.group.as_str(), self.kind.kind.as_str()) {
            ("", "Secret") => Kind::Secret,
            ("", "ConfigMap") => Kind::ConfigMap,
            ("", "Service") => Kind::Service,
            ("", "Pod") => Kind::Pod,
            ("", "Namespace") => Kind::Namespace,
            ("", "ServiceAccount") => Kind::ServiceAccount,
            ("", "PersistentVolume") => Kind::PersistentVolume,
            ("", "PersistentVolumeClaim") => Kind::PersistentVolumeClaim,
            ("rbac.authorization.k8s.io", "Role") => Kind::Role,
            ("rbac.authorization.k8s.io", "ClusterRole") => Kind::ClusterRole,
            ("gateway.networking.k8s.io", "Gateway") => Kind::Gateway,
            ("scheduling.k8s.io", "PriorityClass") => Kind::PriorityClass,
            ("storage.k8s.io", "StorageClass") => Kind::StorageClass,
            (group, kind) if !group.is_empty() => Kind::Custom {
                group: group.into(),
                kind: kind.into(),
            },
            _ => return None,
        };
        let name = self.name.as_deref().filter(|value| !value.is_empty())?;
        Some(ResourceId::new(
            kind,
            self.namespace.as_deref().unwrap_or_default(),
            name,
        ))
    }
}
