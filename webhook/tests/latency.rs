use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use deletesense_engine::{DependencyGraph, Effect, Kind, Link, ResourceId};
use deletesense_webhook::Snapshot;
use serde_json::Value;
use tokio::{sync::watch, task::JoinSet};
use tower::ServiceExt;

const REVIEW: &str = r#"{"apiVersion":"admission.k8s.io/v1","kind":"AdmissionReview","request":{"uid":"load-test","operation":"DELETE","name":"token","namespace":"shop","kind":{"kind":"Secret"}}}"#;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn warns_within_the_latency_budget_for_ten_thousand_objects() {
    let mut graph = DependencyGraph::default();
    let target = ResourceId::new(Kind::Secret, "shop", "token");
    for index in 0..10_000 {
        graph.add_link(Link {
            from: ResourceId::new(Kind::Pod, "shop", format!("reader-{index}")),
            to: target.clone(),
            field: "spec.volumes[0].secret.secretName".into(),
            effect: Effect::OnRestart,
        });
    }
    let (_publisher, reader) = watch::channel(Some(Arc::new(Snapshot {
        graph,
        synchronized: true,
        block_namespaces: Default::default(),
        published_at: Instant::now(),
    })));
    let app = deletesense_webhook::router(reader, None);
    let mut samples = Vec::with_capacity(80);
    for _ in 0..20 {
        let mut batch = JoinSet::new();
        for _ in 0..4 {
            let app = app.clone();
            let start = Instant::now();
            batch.spawn(async move {
                let request = Request::post("/validate")
                    .header("content-type", "application/json")
                    .body(Body::from(REVIEW))
                    .unwrap();
                let response = app.oneshot(request).await.unwrap();
                assert!(response.status().is_success());
                let body = to_bytes(response.into_body(), 4096).await.unwrap();
                let review: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(review["response"]["allowed"], true);
                assert!(
                    review["response"]["warnings"][0]
                        .as_str()
                        .unwrap()
                        .contains("(10000 total)")
                );
                start.elapsed()
            });
        }
        while let Some(result) = batch.join_next().await {
            samples.push(result.unwrap());
        }
    }
    samples.sort_unstable();
    let p95 = samples[samples.len() * 95 / 100 - 1];
    println!("p95 admission latency: {p95:?}");
    assert!(p95 < Duration::from_millis(250), "p95 latency was {p95:?}");
}
