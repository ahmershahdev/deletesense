use deletesense_engine::{Effect, Kind, ResourceId, network_policy};
use k8s_openapi::api::{
    core::v1::{Namespace, Pod},
    networking::v1::NetworkPolicy,
};

#[derive(serde::Deserialize)]
struct Fixture {
    policy: NetworkPolicy,
    pods: Vec<Pod>,
    namespaces: Vec<Namespace>,
}

#[test]
fn resolves_policy_pod_and_namespace_selectors_with_their_field_paths() {
    let fixture: Fixture =
        serde_saphyr::from_str(include_str!("fixtures/network-policy.yaml")).unwrap();
    let links = network_policy::network_policy(&fixture.policy, &fixture.pods, &fixture.namespaces);
    assert_eq!(links.len(), 4);
    for (kind, namespace, name, field) in [
        (Kind::Pod, "shop", "api", "spec.podSelector"),
        (
            Kind::Namespace,
            "",
            "shared",
            "spec.ingress[0].from[0].namespaceSelector",
        ),
        (
            Kind::Pod,
            "shared",
            "client",
            "spec.ingress[0].from[0].podSelector",
        ),
        (
            Kind::Pod,
            "shop",
            "cache",
            "spec.egress[0].to[0].podSelector",
        ),
    ] {
        let target = ResourceId::new(kind, namespace, name);
        assert!(links.iter().any(|link| link.from
            == ResourceId::new(Kind::NetworkPolicy, "shop", "isolation")
            && link.to == target
            && link.field == field
            && link.effect == Effect::Degraded));
    }
}
