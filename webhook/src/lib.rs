#![forbid(unsafe_code)]

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{
    Json, Router,
    extract::State,
    http::{StatusCode, header::CONTENT_TYPE},
    response::IntoResponse,
    routing::{get, post},
};
use deletesense_engine::{DependencyGraph, Effect, Kind, ResourceId};
use k8s_openapi::api::core::v1::Namespace;
use kube::{Api, Client};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

pub mod cluster;
mod metrics;

const ADMISSION_API: &str = "admission.k8s.io/v1";
const MODE_LABEL: &str = "deletesense.ahmershah.dev/mode";

pub struct Snapshot {
    pub graph: DependencyGraph,
    pub synchronized: bool,
    pub block_namespaces: BTreeSet<String>,
    pub published_at: Instant,
}

pub type GraphReader = watch::Receiver<Option<Arc<Snapshot>>>;

#[derive(Clone)]
struct AdmissionState {
    graph: GraphReader,
    client: Option<Client>,
    metrics: Arc<metrics::Metrics>,
}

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
    dry_run: Option<bool>,
    user_info: Option<UserInfo>,
    old_object: Option<OldObject>,
}

#[derive(Deserialize)]
struct OldObject {
    metadata: Option<OverrideMetadata>,
}

#[derive(Deserialize)]
struct OverrideMetadata {
    annotations: Option<OverrideAnnotation>,
}

#[derive(Deserialize)]
struct OverrideAnnotation {
    #[serde(rename = "deletesense.ahmershah.dev/override-reason")]
    reason: Option<String>,
}

#[derive(Deserialize)]
struct UserInfo {
    username: String,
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
#[serde(rename_all = "camelCase")]
struct AdmissionResponse {
    uid: String,
    allowed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<Rejection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    warnings: Option<Vec<String>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    audit_annotations: BTreeMap<&'static str, String>,
}

#[derive(Serialize)]
struct Rejection {
    code: u16,
    message: &'static str,
}

pub fn router(graph: GraphReader, client: Option<Client>) -> Router {
    Router::new()
        .route("/livez", get(|| async { StatusCode::NO_CONTENT }))
        .route("/readyz", get(readiness))
        .route("/metrics", get(collect_metrics))
        .route("/validate", post(validate))
        .with_state(AdmissionState {
            graph,
            client,
            metrics: Arc::new(metrics::Metrics::default()),
        })
}

async fn collect_metrics(State(state): State<AdmissionState>) -> impl IntoResponse {
    let age = state
        .graph
        .borrow()
        .as_ref()
        .map(|snapshot| snapshot.published_at.elapsed().as_secs_f64());
    (
        [(CONTENT_TYPE, "text/plain; version=0.0.4; charset=utf-8")],
        state.metrics.render(age),
    )
}

async fn readiness(State(state): State<AdmissionState>) -> StatusCode {
    if state
        .graph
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
    State(state): State<AdmissionState>,
    Json(review): Json<Review>,
) -> Result<Json<Decision>, StatusCode> {
    if review.api_version != ADMISSION_API
        || review.kind != "AdmissionReview"
        || review.request.uid.is_empty()
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let request = review.request;
    let mut allowed = true;
    let mut audit_annotations = BTreeMap::new();
    let warnings = if let Some(target) = request.target() {
        let snapshot = state.graph.borrow().clone();
        let mut warnings = Vec::new();
        if let Some(snapshot) = &snapshot {
            let links = if target.kind == Kind::Namespace {
                snapshot.graph.namespace_impact(&target.name)
            } else {
                snapshot.graph.impact(&target)
            };
            let count = links.len();
            if count > 0 {
                warnings.push(format!("DeleteSense found references to this resource ({count} total). Run kubectl deletesense to inspect the impact."));
            }
            if snapshot.synchronized
                && request.may_block()
                && target.kind != Kind::Namespace
                && !target.namespace.is_empty()
                && snapshot.block_namespaces.contains(&target.namespace)
                && links.iter().any(|link| {
                    link.to == target && matches!(link.effect, Effect::Now | Effect::OnRestart)
                })
            {
                match current_namespace_mode(state.client.as_ref(), &target.namespace).await {
                    Some(true) => {
                        if let Some((user, reason)) = request.override_details() {
                            audit_annotations.insert("override-user", user.into());
                            audit_annotations.insert("override-reason", reason.into());
                            warnings.push("DeleteSense accepted the deletion override for this request.".into());
                        } else {
                            allowed = false;
                        }
                    }
                    Some(false) => {}
                    None => warnings.push("DeleteSense could not verify the namespace deletion mode. Deletion enforcement was skipped.".into()),
                }
            }
        }
        if snapshot.is_none_or(|snapshot| !snapshot.synchronized) {
            warnings.push("DeleteSense has an incomplete dependency snapshot. Some deletion impacts are unknown.".into());
        }
        (!warnings.is_empty()).then_some(warnings)
    } else {
        None
    };
    state
        .metrics
        .record(warnings.is_some(), !allowed, !audit_annotations.is_empty());
    Ok(Json(Decision {
        api_version: ADMISSION_API,
        kind: "AdmissionReview",
        response: AdmissionResponse {
            uid: request.uid,
            allowed,
            status: (!allowed).then_some(Rejection {
                code: 403,
                message: "DeleteSense blocked this deletion because dependent resources can fail.",
            }),
            warnings,
            audit_annotations,
        },
    }))
}

impl DeleteRequest {
    fn override_details(&self) -> Option<(&str, &str)> {
        let user = self.user_info.as_ref()?.username.as_str();
        let annotation = self
            .old_object
            .as_ref()?
            .metadata
            .as_ref()?
            .annotations
            .as_ref()?;
        let reason = annotation.reason.as_deref()?.trim();
        (!reason.is_empty() && reason.len() <= 1024 && !reason.chars().any(char::is_control))
            .then_some((user, reason))
    }

    fn may_block(&self) -> bool {
        !self.dry_run.unwrap_or_default()
            && self.user_info.as_ref().is_some_and(|user| {
                !user.username.is_empty()
                    && !matches!(
                        user.username.as_str(),
                        "system:kube-controller-manager"
                            | "system:serviceaccount:kube-system:generic-garbage-collector"
                            | "system:serviceaccount:kube-system:namespace-controller"
                    )
            })
    }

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

fn block_mode(namespace: &Namespace) -> bool {
    namespace.metadata.deletion_timestamp.is_none()
        && namespace
            .status
            .as_ref()
            .and_then(|status| status.phase.as_deref())
            == Some("Active")
        && namespace
            .metadata
            .labels
            .as_ref()
            .and_then(|labels| labels.get(MODE_LABEL))
            .is_some_and(|mode| mode == "block")
}

async fn current_namespace_mode(client: Option<&Client>, namespace: &str) -> Option<bool> {
    let api = Api::<Namespace>::all(client?.clone());
    let result = tokio::time::timeout(Duration::from_millis(200), api.get_opt(namespace))
        .await
        .ok()?
        .ok()?;
    Some(result.as_ref().is_some_and(block_mode))
}
