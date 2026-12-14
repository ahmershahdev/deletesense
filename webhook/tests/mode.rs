use std::{
    collections::BTreeSet,
    convert::Infallible,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use axum::{
    body::{Body, to_bytes},
    http::{Request, Response},
};
use deletesense_engine::{DependencyGraph, Effect, Kind, Link, ResourceId};
use deletesense_webhook::Snapshot;
use kube::{Client, client::Body as KubeBody};
use serde_json::{Value, json};
use tokio::sync::watch;
use tower::ServiceExt;

async fn decide(
    cached_block: bool,
    synchronized: bool,
    effect: Effect,
    live: Option<(u16, Value)>,
    request: Value,
) -> Value {
    let reads = Arc::new(AtomicUsize::new(0));
    let counted = reads.clone();
    let expected_reads = usize::from(live.is_some());
    let service = tower::service_fn(move |request: Request<KubeBody>| {
        assert_eq!(request.uri().path(), "/api/v1/namespaces/shop");
        counted.fetch_add(1, Ordering::Relaxed);
        let (status, body) = live
            .clone()
            .expect("this delete must not read live namespace metadata");
        async move {
            Ok::<_, Infallible>(
                Response::builder()
                    .status(status)
                    .body(KubeBody::from(body.to_string().into_bytes()))
                    .unwrap(),
            )
        }
    });
    let client = Client::new(service, "shop");
    let mut graph = DependencyGraph::default();
    graph.add_link(Link {
        from: ResourceId::new(Kind::Pod, "shop", "checkout"),
        to: ResourceId::new(Kind::Secret, "shop", "token"),
        effect,
        field: "spec.volumes[0].secret.secretName".into(),
    });
    if effect == Effect::Degraded {
        graph.add_link(Link {
            from: ResourceId::new(Kind::Service, "shop", "frontend"),
            to: ResourceId::new(Kind::Pod, "shop", "checkout"),
            field: "spec.selector".into(),
            effect: Effect::Now,
        });
    }
    let block_namespaces = if cached_block {
        BTreeSet::from(["shop".into()])
    } else {
        BTreeSet::new()
    };
    let (_publisher, reader) = watch::channel(Some(Arc::new(Snapshot {
        graph,
        synchronized,
        block_namespaces,
        published_at: std::time::Instant::now(),
    })));
    let body = json!({ "apiVersion": "admission.k8s.io/v1", "kind": "AdmissionReview", "request": request });
    let response = deletesense_webhook::router(reader, Some(client))
        .oneshot(
            Request::post("/validate")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let result: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(result["response"]["uid"], "fixture");
    assert_eq!(reads.load(Ordering::Relaxed), expected_reads);
    result["response"].clone()
}

fn deletion(username: &str, dry_run: bool) -> Value {
    json!({ "uid": "fixture", "operation": "DELETE", "name": "token", "namespace": "shop",
        "kind": {"kind": "Secret"}, "userInfo": {"username": username}, "dryRun": dry_run })
}

fn namespace(mode: &str) -> Option<(u16, Value)> {
    Some((
        200,
        json!({"metadata": {"name": "shop", "labels": {"deletesense.ahmershah.dev/mode": mode}}, "status": {"phase": "Active"}}),
    ))
}

#[tokio::test]
async fn only_a_live_opt_in_can_block_a_disruptive_deletion() {
    let request = deletion("reader", false);
    let default = decide(false, true, Effect::Now, None, request.clone()).await;
    assert_eq!(default["allowed"], true);
    let denied = decide(
        true,
        true,
        Effect::OnRestart,
        namespace("block"),
        request.clone(),
    )
    .await;
    assert_eq!(denied["allowed"], false);
    assert_eq!(denied["status"]["code"], 403);
    let stale = decide(true, true, Effect::Now, namespace("warn"), request.clone()).await;
    assert_eq!(stale["allowed"], true);
    let degraded = decide(true, true, Effect::Degraded, None, request).await;
    assert_eq!(degraded["allowed"], true);
}

#[tokio::test]
async fn incomplete_reads_and_controller_deletions_fail_open() {
    let request = deletion("reader", false);
    assert_eq!(
        decide(true, false, Effect::Now, None, request.clone()).await["allowed"],
        true
    );
    let forbidden =
        json!({"status":"Failure", "message":"denied", "reason":"Forbidden", "code":403});
    let unknown = decide(true, true, Effect::Now, Some((403, forbidden)), request).await;
    assert_eq!(unknown["allowed"], true);
    assert!(unknown["warnings"].to_string().contains("could not verify"));
    let collector = deletion(
        "system:serviceaccount:kube-system:generic-garbage-collector",
        false,
    );
    assert_eq!(
        decide(true, true, Effect::Now, None, collector).await["allowed"],
        true
    );
    let dry_run = deletion("reader", true);
    assert_eq!(
        decide(true, true, Effect::Now, None, dry_run).await["allowed"],
        true
    );
}

#[tokio::test]
async fn valid_override_is_audited_without_copying_other_object_fields() {
    let mut request = deletion("operator", false);
    request["oldObject"] = json!({
        "metadata": {"annotations": {
            "deletesense.ahmershah.dev/override-reason": "Replace the fixture token",
            "kubectl.kubernetes.io/last-applied-configuration": "unrelated-fixture-value"
        }},
        "data": {"token":"fixture-secret-contents"}
    });
    let decision = decide(
        true,
        true,
        Effect::OnRestart,
        namespace("block"),
        request.clone(),
    )
    .await;
    assert_eq!(decision["allowed"], true);
    assert_eq!(
        decision["auditAnnotations"],
        json!({
            "override-user": "operator", "override-reason": "Replace the fixture token"
        })
    );
    let output = decision.to_string();
    assert!(!output.contains("fixture-secret-contents"));
    assert!(!output.contains("unrelated-fixture-value"));

    request["oldObject"]["metadata"]["annotations"]["deletesense.ahmershah.dev/override-reason"] =
        json!("  ");
    let decision = decide(true, true, Effect::OnRestart, namespace("block"), request).await;
    assert_eq!(decision["allowed"], false);
    assert!(decision["auditAnnotations"].is_null());
}

#[tokio::test]
async fn removal_in_terminating_namespaces_and_cleanup_identity_requests_stay_open() {
    let mut terminating = namespace("block").unwrap();
    terminating.1["status"] = json!({"phase": "Terminating"});
    let current = decide(
        true,
        true,
        Effect::Now,
        Some(terminating),
        deletion("operator", false),
    )
    .await;
    assert_eq!(current["allowed"], true);

    let mut deleting = namespace("block").unwrap();
    deleting.1["metadata"]["deletionTimestamp"] = json!("2026-01-01T00:00:00Z");
    let current = decide(
        true,
        true,
        Effect::Now,
        Some(deleting),
        deletion("operator", false),
    )
    .await;
    assert_eq!(current["allowed"], true);

    for user in [
        "system:kube-controller-manager",
        "system:serviceaccount:kube-system:namespace-controller",
    ] {
        let current = decide(true, true, Effect::Now, None, deletion(user, false)).await;
        assert_eq!(current["allowed"], true);
        assert!(current["auditAnnotations"].is_null());
    }
}
