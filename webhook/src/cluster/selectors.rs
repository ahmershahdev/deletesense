use std::collections::BTreeSet;

use deletesense_engine::{DependencyGraph, Kind, Link, gateway, network, network_policy, workload};
use k8s_openapi::{
    api::{
        core::v1::{Namespace, NamespaceStatus, Pod, Service},
        networking::v1::NetworkPolicy,
    },
    apimachinery::pkg::apis::meta::v1::ObjectMeta,
};
use serde_json::Value;

pub(super) enum Projection {
    Links(Vec<Link>),
    Pod(Box<(Pod, Vec<Link>)>),
    Service(Box<Service>),
    Policy(Box<NetworkPolicy>),
    Namespace(Box<Namespace>),
    Route(Kind, Box<ObjectMeta>, Value),
    Grant(String, Value),
}

impl From<Vec<Link>> for Projection {
    fn from(links: Vec<Link>) -> Self {
        Self::Links(links)
    }
}

pub(super) fn pod(object: &Pod) -> Projection {
    let metadata = label_metadata(&object.metadata);
    let pod = Pod {
        metadata,
        ..Pod::default()
    };
    Projection::Pod(Box::new((pod, workload::pod(object))))
}

pub(super) fn service(object: &Service) -> Projection {
    Projection::Service(Box::new(Service {
        metadata: label_metadata(&object.metadata),
        spec: object.spec.clone(),
        ..Service::default()
    }))
}

pub(super) fn policy(object: &NetworkPolicy) -> Projection {
    Projection::Policy(Box::new(NetworkPolicy {
        metadata: label_metadata(&object.metadata),
        spec: object.spec.clone(),
    }))
}

pub(super) fn namespace(object: &Namespace) -> Projection {
    let mut metadata = label_metadata(&object.metadata);
    metadata
        .deletion_timestamp
        .clone_from(&object.metadata.deletion_timestamp);
    Projection::Namespace(Box::new(Namespace {
        metadata,
        status: object.status.as_ref().map(|status| NamespaceStatus {
            phase: status.phase.clone(),
            ..NamespaceStatus::default()
        }),
        ..Namespace::default()
    }))
}

pub(super) fn block_namespaces<'a>(
    records: impl Iterator<Item = &'a Projection>,
) -> BTreeSet<String> {
    records
        .filter_map(|record| match record {
            Projection::Namespace(namespace) if crate::block_mode(namespace) => {
                namespace.metadata.name.clone()
            }
            _ => None,
        })
        .collect()
}

fn label_metadata(metadata: &ObjectMeta) -> ObjectMeta {
    ObjectMeta {
        name: metadata.name.clone(),
        namespace: metadata.namespace.clone(),
        labels: metadata.labels.clone(),
        ..ObjectMeta::default()
    }
}

pub(super) fn build_graph<'a>(records: impl Iterator<Item = &'a Projection>) -> DependencyGraph {
    let mut graph = DependencyGraph::default();
    let mut pods = Vec::new();
    let mut namespaces = Vec::new();
    let mut services = Vec::new();
    let mut policies = Vec::new();
    let mut routes = Vec::new();
    let mut grants = Vec::new();
    for record in records {
        let links = match record {
            Projection::Links(links) => links,
            Projection::Pod(object) => {
                pods.push(object.0.clone());
                &object.1
            }
            Projection::Service(object) => {
                services.push(object);
                continue;
            }
            Projection::Policy(object) => {
                policies.push(object);
                continue;
            }
            Projection::Namespace(object) => {
                namespaces.push(object.as_ref().clone());
                continue;
            }
            Projection::Route(kind, metadata, spec) => {
                routes.push((kind, metadata, spec));
                continue;
            }
            Projection::Grant(namespace, spec) => {
                grants.push(gateway::ReferenceGrant { namespace, spec });
                continue;
            }
        };
        for link in links {
            graph.add_link(link.clone());
        }
    }
    for link in services
        .into_iter()
        .flat_map(|service| network::service(service, &pods))
    {
        graph.add_link(link);
    }
    for link in policies
        .into_iter()
        .flat_map(|policy| network_policy::network_policy(policy, &pods, &namespaces))
    {
        graph.add_link(link);
    }
    for (kind, metadata, spec) in routes {
        for link in gateway::route(kind.clone(), metadata, spec, &grants) {
            graph.add_link(link);
        }
    }
    graph
}

#[cfg(test)]
mod tests {
    use deletesense_engine::{Kind, ResourceId};
    use serde_json::{from_value, json};

    use super::*;

    #[test]
    fn joins_selectors_to_the_current_workload_snapshot() {
        let workload: Pod = from_value(json!({
            "metadata": {"name": "checkout", "namespace": "shop", "labels": {"app": "checkout"}},
            "spec": {"containers": [{"name": "app", "envFrom": [{"secretRef": {"name": "token"}}]}]}
        }))
        .unwrap();
        let frontend: Service = from_value(json!({
            "metadata": {"name": "frontend", "namespace": "shop"}, "spec": {"selector": {"app": "checkout"}}
        })).unwrap();
        let target = ResourceId::new(Kind::Secret, "shop", "token");
        let first = [pod(&workload), service(&frontend)];
        let graph = build_graph(first.iter());
        assert!(
            graph
                .impact(&target)
                .iter()
                .any(|link| link.from.kind == Kind::Service)
        );

        let mut renamed = workload;
        renamed.metadata.labels = None;
        let next = [pod(&renamed), service(&frontend)];
        let graph = build_graph(next.iter());
        let links = graph.impact(&target);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].from.kind, Kind::Pod);
    }

    #[test]
    fn dropping_a_grant_removes_the_cross_namespace_service_link() {
        let route = Projection::Route(
            Kind::HttpRoute,
            Box::new(ObjectMeta {
                name: Some("checkout".into()),
                namespace: Some("shop".into()),
                ..ObjectMeta::default()
            }),
            json!({"rules": [{"backendRefs": [{"name": "orders", "namespace": "infra", "port": 80}]}]}),
        );
        let grant = Projection::Grant(
            "infra".into(),
            json!({
                "from": [{"group": gateway::GROUP, "kind": "HTTPRoute", "namespace": "shop"}],
                "to": [{"group": "", "kind": "Service"}]
            }),
        );
        let service = ResourceId::new(Kind::Service, "infra", "orders");
        assert!(
            build_graph([&route].into_iter())
                .impact(&service)
                .is_empty()
        );
        assert_eq!(
            build_graph([&route, &grant].into_iter())
                .impact(&service)
                .len(),
            1
        );
    }
}
