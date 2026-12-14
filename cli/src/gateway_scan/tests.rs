use std::convert::Infallible;

use http::{Request, Response};
use kube::client::Body;
use serde_json::{Value, json};

use super::*;
use crate::{custom_scan::RuleSet, scan::collect};

fn error(code: u16) -> Value {
    json!({ "kind": "Status", "apiVersion": "v1", "status": "Failure",
            "message": "request failed", "reason": "TestError", "code": code })
}

fn resources(kinds: &[(&str, &str)]) -> Value {
    let entries: Vec<_> = kinds
        .iter()
        .map(|(kind, name)| {
            json!({ "name": name, "singularName": "", "kind": kind, "namespaced": true,
                "verbs": ["get", "list"] })
        })
        .collect();
    json!({ "groupVersion": "gateway.networking.k8s.io/v1", "resources": entries })
}

fn response(code: u16, value: Value) -> Result<Response<Body>, Infallible> {
    Ok(Response::builder()
        .status(code)
        .body(Body::from(value.to_string().into_bytes()))
        .unwrap())
}

#[tokio::test]
async fn service_preview_keeps_local_routes_when_grants_are_forbidden() {
    let service = tower::service_fn(|request: Request<Body>| async move {
        let path = request.uri().path();
        let (code, value) = match path {
            "/api/v1/namespaces/shop/services/checkout" => (
                200,
                json!({
                    "kind": "PartialObjectMetadata", "apiVersion": "meta.k8s.io/v1",
                    "metadata": { "name": "checkout", "namespace": "shop" }
                }),
            ),
            "/apis/networking.k8s.io/v1/namespaces/shop/ingresses" => {
                (200, json!({ "metadata": {}, "items": [] }))
            }
            "/apis/gateway.networking.k8s.io/v1" => {
                (200, resources(&[("HTTPRoute", "httproutes")]))
            }
            "/apis/gateway.networking.k8s.io/v1beta1" => (
                200,
                resources(&[
                    ("HTTPRoute", "httproutes"),
                    ("ReferenceGrant", "referencegrants"),
                ]),
            ),
            "/apis/gateway.networking.k8s.io/v1alpha2" => (404, error(404)),
            "/apis/gateway.networking.k8s.io/v1beta1/namespaces/shop/referencegrants" => {
                (403, error(403))
            }
            "/apis/gateway.networking.k8s.io/v1/httproutes" => (
                200,
                json!({
                    "metadata": {}, "items": [
                        { "metadata": { "name": "local", "namespace": "shop" }, "spec": {
                            "rules": [{ "backendRefs": [{ "name": "checkout", "port": 80 }] }]
                        } },
                        { "metadata": { "name": "cross", "namespace": "other" }, "spec": {
                            "rules": [{ "backendRefs": [{ "name": "checkout", "namespace": "shop", "port": 80 }] }]
                        } }
                    ]
                }),
            ),
            _ => panic!("unexpected URL {path}"),
        };
        response(code, value)
    });
    let client = Client::new(service, "shop");
    let target = ResourceId::new(Kind::Service, "shop", "checkout");
    let (graph, unknown) = collect(&client, &target, &RuleSet::default(), None)
        .await
        .unwrap();
    let links = graph.impact(&target);
    assert_eq!(links.len(), 1);
    assert_eq!(
        links[0].from,
        ResourceId::new(Kind::HttpRoute, "shop", "local")
    );
    assert_eq!(unknown, ["list ReferenceGrant (HTTP 403)"]);
}

#[tokio::test]
async fn service_preview_treats_absent_gateway_versions_as_optional() {
    let service = tower::service_fn(|request: Request<Body>| async move {
        match request.uri().path() {
            "/api/v1/namespaces/shop/services/checkout" => response(
                200,
                json!({
                    "metadata": { "name": "checkout", "namespace": "shop" }
                }),
            ),
            "/apis/networking.k8s.io/v1/namespaces/shop/ingresses" => {
                response(200, json!({ "metadata": {}, "items": [] }))
            }
            path if path.starts_with("/apis/gateway.networking.k8s.io/") => {
                response(404, error(404))
            }
            path => panic!("unexpected URL {path}"),
        }
    });
    let client = Client::new(service, "shop");
    let target = ResourceId::new(Kind::Service, "shop", "checkout");
    let (graph, unknown) = collect(&client, &target, &RuleSet::default(), None)
        .await
        .unwrap();
    assert!(graph.impact(&target).is_empty());
    assert!(unknown.is_empty());
}
