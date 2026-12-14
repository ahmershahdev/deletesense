use deletesense_engine::{DependencyGraph, Link, network, network_policy, workload};
use k8s_openapi::{
    api::{
        core::v1::{Namespace, Pod, Service},
        networking::v1::NetworkPolicy,
    },
    apimachinery::pkg::apis::meta::v1::ObjectMeta,
};

pub(super) enum Projection {
    Links(Vec<Link>),
    Pod(Box<(Pod, Vec<Link>)>),
    Service(Box<Service>),
    Policy(Box<NetworkPolicy>),
    Namespace(Box<Namespace>),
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
    Projection::Namespace(Box::new(Namespace {
        metadata: label_metadata(&object.metadata),
        ..Namespace::default()
    }))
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
}
