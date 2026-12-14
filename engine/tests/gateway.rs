use deletesense_engine::{Effect, Kind, ResourceId, gateway};
use k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta;
use serde_json::Value;

#[derive(serde::Deserialize)]
struct Fixture {
    metadata: ObjectMeta,
    spec: Value,
    grant: Value,
}

#[test]
fn traces_parents_local_backends_and_only_granted_cross_namespace_services() {
    let fixture: Fixture = serde_saphyr::from_str(include_str!("fixtures/gateway.yaml")).unwrap();
    let grant = gateway::ReferenceGrant {
        namespace: "stock",
        spec: &fixture.grant,
    };
    let links = gateway::route(Kind::HttpRoute, &fixture.metadata, &fixture.spec, &[grant]);
    assert_eq!(links.len(), 5);
    for (link, (kind, namespace, name, path, effect)) in links.iter().zip([
        (
            Kind::Gateway,
            "infra",
            "public",
            "spec.parentRefs[0].name",
            Effect::Now,
        ),
        (
            Kind::Service,
            "shop",
            "checkout",
            "spec.rules[0].backendRefs[0].name",
            Effect::Now,
        ),
        (
            Kind::Service,
            "shop",
            "canary",
            "spec.rules[0].backendRefs[0].filters[0].requestMirror.backendRef.name",
            Effect::Degraded,
        ),
        (
            Kind::Service,
            "stock",
            "inventory",
            "spec.rules[0].backendRefs[1].name",
            Effect::Now,
        ),
        (
            Kind::Service,
            "shop",
            "shadow",
            "spec.rules[0].filters[0].requestMirror.backendRef.name",
            Effect::Degraded,
        ),
    ]) {
        assert_eq!(link.from.to_string(), "shop/HTTPRoute/checkout");
        assert_eq!(link.to, ResourceId::new(kind, namespace, name));
        assert_eq!(link.field, path);
        assert_eq!(link.effect, effect);
    }
}
