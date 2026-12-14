use std::sync::Arc;

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use deletesense_engine::{DependencyGraph, Effect, Kind, Link, ResourceId};
use deletesense_webhook::Snapshot;
use serde_json::{Value, json};
use tokio::sync::watch;
use tower::ServiceExt;

async fn submit(graph: Option<DependencyGraph>, operation: &str, sub_resource: &str) -> Value {
    let (_publisher, reader) = watch::channel(graph.map(|graph| {
        Arc::new(Snapshot {
            graph,
            synchronized: true,
            block_namespaces: Default::default(),
            published_at: std::time::Instant::now(),
        })
    }));
    let body = json!({
        "apiVersion": "admission.k8s.io/v1", "kind": "AdmissionReview",
        "request": {
            "uid": "review-id", "operation": operation, "subResource": sub_resource,
            "namespace": "shop", "name": "token", "kind": { "group": "", "kind": "Secret", "version": "v1" },
            "oldObject": { "metadata": { "name": "token" }, "data": { "token": "fixture-value" } }
        }
    });
    let response = deletesense_webhook::router(reader, None)
        .oneshot(
            Request::post("/validate")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
    let result: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(result["apiVersion"], "admission.k8s.io/v1");
    assert_eq!(result["kind"], "AdmissionReview");
    assert_eq!(result["response"]["uid"], "review-id");
    assert_eq!(result["response"]["allowed"], true);
    assert!(!result.to_string().contains("fixture-value"));
    result
}

#[tokio::test]
async fn warns_about_known_dependencies_without_blocking() {
    let mut graph = DependencyGraph::default();
    graph.add_link(Link {
        from: ResourceId::new(Kind::Deployment, "shop", "checkout"),
        to: ResourceId::new(Kind::Secret, "shop", "token"),
        field: "spec.template.spec.volumes[0].secret.secretName".into(),
        effect: Effect::OnRestart,
    });
    let decision = submit(Some(graph), "DELETE", "").await;
    let warning = decision["response"]["warnings"][0].as_str().unwrap();
    assert!(warning.contains("(1 total)"));
}

#[tokio::test]
async fn a_missing_snapshot_is_unknown_and_other_operations_are_unaffected() {
    let decision = submit(None, "DELETE", "").await;
    assert!(
        decision["response"]["warnings"][0]
            .as_str()
            .unwrap()
            .contains("unknown")
    );
    assert!(submit(None, "UPDATE", "").await["response"]["warnings"].is_null());
    assert!(submit(None, "DELETE", "status").await["response"]["warnings"].is_null());
}

#[tokio::test]
async fn a_warning_is_counted_and_an_uninitialized_graph_has_unknown_age() {
    let (_publisher, reader) = watch::channel(None);
    let app = deletesense_webhook::router(reader, None);
    let review = json!({"apiVersion":"admission.k8s.io/v1", "kind":"AdmissionReview", "request":{
        "uid":"metric-fixture", "operation":"DELETE", "kind":{"kind":"Secret"},
        "namespace":"shop", "name":"token"
    }});
    let response = app
        .clone()
        .oneshot(
            Request::post("/validate")
                .header("content-type", "application/json")
                .body(Body::from(review.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let response = app
        .oneshot(Request::get("/metrics").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(
        response.headers()["content-type"],
        "text/plain; version=0.0.4; charset=utf-8"
    );
    let data = to_bytes(response.into_body(), 4096).await.unwrap();
    let metrics = std::str::from_utf8(&data).unwrap();
    assert!(metrics.contains("deletesense_admission_warnings_total 1\n"));
    assert!(metrics.contains("deletesense_graph_age_seconds NaN\n"));
}
