use k8s_openapi::api::{
    core::v1::{Pod, Service},
    networking::v1::{Ingress, IngressBackend},
};

use crate::{Effect, Kind, Link, ResourceId, workload::resource_id};

pub fn service(object: &Service, pods: &[Pod]) -> Vec<Link> {
    let (Some(from), Some(spec)) = (resource_id(Kind::Service, &object.metadata), &object.spec)
    else {
        return Vec::new();
    };
    let Some(selector) = spec
        .selector
        .as_ref()
        .filter(|selector| !selector.is_empty())
    else {
        return Vec::new();
    };
    if spec.type_.as_deref() == Some("ExternalName") {
        return Vec::new();
    }

    pods.iter()
        .filter_map(|pod| {
            let to = resource_id(Kind::Pod, &pod.metadata)?;
            let labels = pod.metadata.labels.as_ref()?;
            (to.namespace == from.namespace
                && selector
                    .iter()
                    .all(|(key, value)| labels.get(key) == Some(value)))
            .then(|| Link {
                from: from.clone(),
                to,
                field: "spec.selector".into(),
                effect: Effect::Degraded,
            })
        })
        .collect()
}

pub fn ingress(object: &Ingress) -> Vec<Link> {
    let (Some(from), Some(spec)) = (resource_id(Kind::Ingress, &object.metadata), &object.spec)
    else {
        return Vec::new();
    };
    let mut links = Vec::new();
    if let Some(backend) = &spec.default_backend {
        links.extend(backend_link(
            &from,
            backend,
            "spec.defaultBackend.service.name".into(),
        ));
    }
    for (rule_index, rule) in spec.rules.iter().flatten().enumerate() {
        if let Some(http) = rule.http.as_ref() {
            for (path_index, path) in http.paths.iter().enumerate() {
                let field = format!(
                    "spec.rules[{rule_index}].http.paths[{path_index}].backend.service.name"
                );
                links.extend(backend_link(&from, &path.backend, field));
            }
        }
    }
    links
}

fn backend_link(from: &ResourceId, backend: &IngressBackend, field: String) -> Option<Link> {
    let service = backend
        .service
        .as_ref()
        .filter(|service| !service.name.is_empty())?;
    Some(Link {
        from: from.clone(),
        to: ResourceId::new(Kind::Service, &from.namespace, &service.name),
        field,
        effect: Effect::Now,
    })
}
