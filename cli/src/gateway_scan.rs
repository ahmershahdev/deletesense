use std::collections::BTreeMap;

use deletesense_engine::{Kind, ResourceId, gateway};
use kube::{Api, Client, api::DynamicObject, core::ApiResource};

use crate::scan::{Scan, read};

#[derive(Default)]
pub(super) struct GatewayApis {
    gateway: Option<ApiResource>,
    routes: BTreeMap<Kind, ApiResource>,
    reference_grant: Option<ApiResource>,
}

impl GatewayApis {
    pub(super) async fn discover(client: &Client, unknown: &mut Vec<String>) -> Self {
        let mut apis = Self::default();
        for version in ["v1", "v1beta1", "v1alpha2"] {
            let api_version = format!("{}/{version}", gateway::GROUP);
            let resources = match client.list_api_group_resources(&api_version).await {
                Ok(resources) => resources.resources,
                Err(kube::Error::Api(error)) if error.code == 404 => continue,
                Err(kube::Error::Api(error)) => {
                    unknown.push(format!("discover {api_version} (HTTP {})", error.code));
                    continue;
                }
                Err(_) => {
                    unknown.push(format!("discover {api_version} (request failed)"));
                    continue;
                }
            };
            for resource in resources {
                if !resource.namespaced || resource.name.contains('/') {
                    continue;
                }
                let api = ApiResource {
                    group: gateway::GROUP.into(),
                    version: version.into(),
                    api_version: api_version.clone(),
                    kind: resource.kind.clone(),
                    plural: resource.name,
                };
                match resource.kind.as_str() {
                    "Gateway" => {
                        apis.gateway.get_or_insert(api);
                    }
                    "ReferenceGrant" => {
                        apis.reference_grant.get_or_insert(api);
                    }
                    name => {
                        if let Some(kind) = route_kind(name) {
                            apis.routes.entry(kind).or_insert(api);
                        }
                    }
                }
            }
        }
        apis
    }

    pub(super) fn gateway(&self, client: &Client, namespace: &str) -> Option<Api<DynamicObject>> {
        self.gateway
            .as_ref()
            .map(|resource| Api::namespaced_with(client.clone(), namespace, resource))
    }

    pub(super) async fn references(&self, client: &Client, target: &ResourceId) -> Vec<Scan> {
        if self.routes.is_empty() {
            return Vec::new();
        }
        let mut scans = Vec::new();
        let mut grant_objects = Vec::new();
        if matches!(target.kind, Kind::Service | Kind::Namespace)
            && let Some(resource) = &self.reference_grant
        {
            let namespace = if target.kind == Kind::Namespace {
                &target.name
            } else {
                &target.namespace
            };
            let api = Api::namespaced_with(client.clone(), namespace, resource);
            let (objects, unknown) = read(api, "ReferenceGrant", |object: &DynamicObject| {
                vec![object.clone()]
            })
            .await;
            grant_objects = objects;
            scans.push((Vec::new(), unknown));
        }
        let grants: Vec<_> = grant_objects
            .iter()
            .filter_map(|object| {
                Some(gateway::ReferenceGrant {
                    namespace: object.metadata.namespace.as_deref()?,
                    spec: object.data.get("spec")?,
                })
            })
            .collect();
        for (kind, resource) in &self.routes {
            let api = Api::all_with(client.clone(), resource);
            scans.push(
                read(api, kind, |object: &DynamicObject| {
                    object.data.get("spec").map_or_else(Vec::new, |spec| {
                        gateway::route(kind.clone(), &object.metadata, spec, &grants)
                    })
                })
                .await,
            );
        }
        scans
    }
}

fn route_kind(name: &str) -> Option<Kind> {
    match name {
        "HTTPRoute" => Some(Kind::HttpRoute),
        "GRPCRoute" => Some(Kind::GrpcRoute),
        "TCPRoute" => Some(Kind::TcpRoute),
        "TLSRoute" => Some(Kind::TlsRoute),
        "UDPRoute" => Some(Kind::UdpRoute),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
