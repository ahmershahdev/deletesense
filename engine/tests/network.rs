use deletesense_engine::{DependencyGraph, Effect, Kind, ResourceId, network};
use k8s_openapi::api::{
    core::v1::{Pod, Service},
    networking::v1::Ingress,
};

#[test]
fn services_select_only_pods_in_the_same_namespace_with_every_label() {
    let mut service: Service =
        serde_saphyr::from_str(include_str!("fixtures/service.yaml")).unwrap();
    let pods: Vec<Pod> = serde_saphyr::from_str(
        "- metadata: { name: selected, namespace: shop, labels: { app: checkout, tier: web } }\n\
         - metadata: { name: other-ns, namespace: other, labels: { app: checkout, tier: web } }\n\
         - metadata: { name: other-tier, namespace: shop, labels: { app: checkout, tier: api } }\n",
    )
    .unwrap();
    let links = network::service(&service, &pods);
    let [link] = links.as_slice() else {
        panic!("expected one selected pod")
    };
    assert_eq!(link.to, ResourceId::new(Kind::Pod, "shop", "selected"));
    assert_eq!(link.effect, Effect::Degraded);
    assert_eq!(link.field, "spec.selector");

    service.spec.as_mut().unwrap().type_ = Some("ExternalName".into());
    assert!(network::service(&service, &pods).is_empty());
    let spec = service.spec.as_mut().unwrap();
    spec.type_ = None;
    spec.selector.as_mut().unwrap().clear();
    assert!(network::service(&service, &pods).is_empty());
}

#[test]
fn an_ingress_depends_on_default_and_path_services() {
    let ingress: Ingress = serde_saphyr::from_str(include_str!("fixtures/ingress.yaml")).unwrap();
    let links = network::ingress(&ingress);
    assert_eq!(links.len(), 2);
    assert_eq!(links[0].to.name, "home");
    assert_eq!(links[0].field, "spec.defaultBackend.service.name");
    let mut graph = DependencyGraph::default();
    for link in links {
        graph.add_link(link);
    }
    let impact = graph.impact(&ResourceId::new(Kind::Service, "shop", "checkout"));
    assert_eq!(impact[0].from.kind, Kind::Ingress);
    assert_eq!(
        impact[0].field,
        "spec.rules[0].http.paths[0].backend.service.name"
    );
    assert_eq!(impact[0].effect, Effect::Now);
    assert_eq!(impact.len(), 1);
}
