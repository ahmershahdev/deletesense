use std::{collections::BTreeMap, time::Duration};

use deletesense_engine::{Kind, gateway};
use kube::{Client, api::DynamicObject, core::ApiResource};

use super::selectors::Projection;

pub(super) async fn discover(client: &Client) -> (BTreeMap<Kind, ApiResource>, bool) {
    let mut selected = BTreeMap::new();
    let mut complete = true;
    for version in ["v1", "v1beta1", "v1alpha2"] {
        let api_version = format!("{}/{version}", gateway::GROUP);
        let request = client.list_api_group_resources(&api_version);
        let response = match tokio::time::timeout(Duration::from_secs(1), request).await {
            Ok(Ok(resources)) => resources,
            Ok(Err(kube::Error::Api(error))) if error.code == 404 => continue,
            _ => {
                complete = false;
                continue;
            }
        };
        for entry in response.resources {
            if !entry.namespaced || entry.name.contains('/') {
                continue;
            }
            let kind = match entry.kind.as_str() {
                "HTTPRoute" => Kind::HttpRoute,
                "GRPCRoute" => Kind::GrpcRoute,
                "TCPRoute" => Kind::TcpRoute,
                "TLSRoute" => Kind::TlsRoute,
                "UDPRoute" => Kind::UdpRoute,
                "ReferenceGrant" => Kind::Custom {
                    group: gateway::GROUP.into(),
                    kind: entry.kind.clone(),
                },
                _ => continue,
            };
            selected.entry(kind).or_insert_with(|| ApiResource {
                group: gateway::GROUP.into(),
                version: version.into(),
                api_version: api_version.clone(),
                kind: entry.kind,
                plural: entry.name,
            });
        }
    }
    (selected, complete)
}

pub(super) fn projection(kind: &Kind, object: &DynamicObject) -> Projection {
    let spec = object.data["spec"].clone();
    if matches!(kind, Kind::Custom { .. }) {
        Projection::Grant(object.metadata.namespace.clone().unwrap_or_default(), spec)
    } else {
        Projection::Route(kind.clone(), Box::new(object.metadata.clone()), spec)
    }
}
