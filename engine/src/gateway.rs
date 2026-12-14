use k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta;
use serde_json::Value;

use crate::{Effect, Kind, Link, ResourceId, workload::resource_id};

pub const GROUP: &str = "gateway.networking.k8s.io";

pub struct ReferenceGrant<'a> {
    pub namespace: &'a str,
    pub spec: &'a Value,
}

pub fn route(
    kind: Kind,
    metadata: &ObjectMeta,
    spec: &Value,
    grants: &[ReferenceGrant<'_>],
) -> Vec<Link> {
    if !matches!(
        kind,
        Kind::HttpRoute | Kind::GrpcRoute | Kind::TcpRoute | Kind::TlsRoute | Kind::UdpRoute
    ) {
        return Vec::new();
    }
    let Some(from) = resource_id(kind, metadata) else {
        return Vec::new();
    };
    let mut links = Vec::new();
    for (index, parent) in entries(spec, "parentRefs").iter().enumerate() {
        let target_kind = match (
            parent["group"].as_str().unwrap_or(GROUP),
            parent["kind"].as_str().unwrap_or("Gateway"),
        ) {
            (GROUP, "Gateway") => Kind::Gateway,
            ("", "Service") => Kind::Service,
            _ => continue,
        };
        if let Some(to) = resource(&from, parent, target_kind) {
            links.push(Link {
                from: from.clone(),
                to,
                field: format!("spec.parentRefs[{index}].name"),
                effect: Effect::Now,
            });
        }
    }
    for (index, rule) in entries(spec, "rules").iter().enumerate() {
        for (backend_index, backend) in entries(rule, "backendRefs").iter().enumerate() {
            let path = format!("spec.rules[{index}].backendRefs[{backend_index}]");
            if let Some(to) = service_backend(&from, backend, grants) {
                links.push(Link {
                    from: from.clone(),
                    to,
                    field: format!("{path}.name"),
                    effect: Effect::Now,
                });
            }
            links.extend(mirrors(&from, backend, &path, grants));
        }
        links.extend(mirrors(
            &from,
            rule,
            &format!("spec.rules[{index}]"),
            grants,
        ));
    }
    links
}

fn mirrors<'a>(
    from: &'a ResourceId,
    object: &'a Value,
    path: &'a str,
    grants: &'a [ReferenceGrant<'_>],
) -> impl Iterator<Item = Link> + 'a {
    entries(object, "filters")
        .iter()
        .enumerate()
        .filter(|(_, filter)| filter["type"] == "RequestMirror")
        .filter_map(move |(index, filter)| {
            Some(Link {
                from: from.clone(),
                to: service_backend(from, &filter["requestMirror"]["backendRef"], grants)?,
                field: format!("{path}.filters[{index}].requestMirror.backendRef.name"),
                effect: Effect::Degraded,
            })
        })
}

fn entries<'a>(object: &'a Value, key: &str) -> &'a [Value] {
    object[key]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn resource(from: &ResourceId, reference: &Value, kind: Kind) -> Option<ResourceId> {
    let name = reference["name"].as_str().filter(|name| !name.is_empty())?;
    let namespace = reference["namespace"]
        .as_str()
        .filter(|value| !value.is_empty())
        .unwrap_or(&from.namespace);
    Some(ResourceId::new(kind, namespace, name))
}

fn service_backend(
    from: &ResourceId,
    backend: &Value,
    grants: &[ReferenceGrant<'_>],
) -> Option<ResourceId> {
    if !backend["group"].as_str().unwrap_or_default().is_empty()
        || backend["kind"].as_str().unwrap_or("Service") != "Service"
    {
        return None;
    }
    let to = resource(from, backend, Kind::Service)?;
    if from.namespace == to.namespace {
        return Some(to);
    }
    let route_kind = from.kind.to_string();
    let permitted = grants.iter().any(|grant| {
        grant.namespace == to.namespace
            && entries(grant.spec, "from").iter().any(|source| {
                source["group"] == GROUP
                    && source["kind"] == route_kind
                    && source["namespace"] == from.namespace
            })
            && entries(grant.spec, "to").iter().any(|target| {
                target["group"] == ""
                    && target["kind"] == "Service"
                    && target.get("name").is_none_or(|name| name == &to.name)
            })
    });
    permitted.then_some(to)
}
