use std::fmt::Debug;

use deletesense_engine::{
    DependencyGraph, Kind, Link, ResourceId, access, network, storage, workload,
};
use k8s_openapi::api::{
    core::v1::{
        ConfigMap, PersistentVolume, PersistentVolumeClaim, Secret, Service, ServiceAccount,
    },
    rbac::v1::{ClusterRole, Role},
    scheduling::v1::PriorityClass,
    storage::v1::StorageClass,
};
use kube::{Api, Client, Resource, api::ListParams, core::NamespaceResourceScope};
use serde::de::DeserializeOwned;

use crate::gateway_scan::GatewayApis;

pub(super) type Scan<T = Link> = (Vec<T>, Option<String>);

pub async fn collect(
    client: &Client,
    target: &ResourceId,
) -> Result<(DependencyGraph, Vec<String>), Box<dyn std::error::Error>> {
    let mut graph = DependencyGraph::default();
    let mut unknown = Vec::new();
    let gateway = if matches!(target.kind, Kind::Gateway | Kind::Service) {
        GatewayApis::discover(client, &mut unknown).await
    } else {
        GatewayApis::default()
    };
    let target_exists = if target.kind == Kind::Gateway {
        match gateway.gateway(client, &target.namespace) {
            Some(api) => exists_metadata(api, &target.name).await,
            None if !unknown.is_empty() => return Ok((graph, unknown)),
            None => return Err("Gateway API is not served by this cluster".into()),
        }
    } else {
        exists(client, target).await
    };
    match target_exists {
        Ok(true) => {}
        Ok(false) => return Err(format!("{target} was not found").into()),
        Err(kube::Error::Api(error)) if matches!(error.code, 401 | 403 | 406) => {
            unknown.push(format!("read target metadata (HTTP {})", error.code));
        }
        Err(error) => return Err(error.into()),
    }

    let mut scans = scan(client, target).await;
    if matches!(target.kind, Kind::Gateway | Kind::Service) {
        scans.extend(gateway.references(client, target).await);
    }
    for (links, issue) in scans {
        for link in links.into_iter().filter(|link| &link.to == target) {
            graph.add_link(link);
        }
        unknown.extend(issue);
    }
    Ok((graph, unknown))
}

async fn scan(client: &Client, target: &ResourceId) -> Vec<Scan> {
    let namespace = &target.namespace;
    match target.kind {
        Kind::Secret => {
            let (workloads, accounts) = tokio::join!(
                workloads(client, Some(namespace)),
                read_local(
                    client,
                    namespace,
                    Kind::ServiceAccount,
                    access::service_account
                ),
            );
            workloads.into_iter().chain([accounts]).collect()
        }
        Kind::ConfigMap => workloads(client, Some(namespace)).await.into(),
        Kind::Service => vec![read_local(client, namespace, Kind::Ingress, network::ingress).await],
        Kind::Role => {
            vec![read_local(client, namespace, Kind::RoleBinding, access::role_binding).await]
        }
        Kind::ClusterRole => bindings(client).await.into(),
        Kind::ServiceAccount => {
            let (workloads, bindings) =
                tokio::join!(workloads(client, Some(namespace)), bindings(client));
            workloads.into_iter().chain(bindings).collect()
        }
        Kind::PersistentVolumeClaim => {
            let (workloads, volumes) = tokio::join!(
                workloads(client, Some(namespace)),
                read(
                    Api::all(client.clone()),
                    Kind::PersistentVolume,
                    storage::persistent_volume
                ),
            );
            workloads.into_iter().chain([volumes]).collect()
        }
        Kind::PersistentVolume => vec![
            read(
                Api::all(client.clone()),
                Kind::PersistentVolumeClaim,
                storage::persistent_volume_claim,
            )
            .await,
        ],
        Kind::StorageClass => {
            let (workloads, volumes, claims) = tokio::join!(
                workloads(client, None),
                read(
                    Api::all(client.clone()),
                    Kind::PersistentVolume,
                    storage::persistent_volume
                ),
                read(
                    Api::all(client.clone()),
                    Kind::PersistentVolumeClaim,
                    storage::persistent_volume_claim
                ),
            );
            workloads.into_iter().chain([volumes, claims]).collect()
        }
        Kind::PriorityClass => workloads(client, None).await.into(),
        Kind::Gateway => Vec::new(),
        _ => unreachable!("the CLI only accepts supported target kinds"),
    }
}

async fn workloads(client: &Client, namespace: Option<&str>) -> [Scan; 6] {
    let (pods, deployments, stateful_sets, daemon_sets, jobs, cron_jobs) = tokio::join!(
        read(scoped_api(client, namespace), Kind::Pod, workload::pod),
        read(
            scoped_api(client, namespace),
            Kind::Deployment,
            workload::deployment
        ),
        read(
            scoped_api(client, namespace),
            Kind::StatefulSet,
            workload::stateful_set
        ),
        read(
            scoped_api(client, namespace),
            Kind::DaemonSet,
            workload::daemon_set
        ),
        read(scoped_api(client, namespace), Kind::Job, workload::job),
        read(
            scoped_api(client, namespace),
            Kind::CronJob,
            workload::cron_job
        ),
    );
    [
        pods,
        deployments,
        stateful_sets,
        daemon_sets,
        jobs,
        cron_jobs,
    ]
}

async fn bindings(client: &Client) -> [Scan; 2] {
    let (local, global) = tokio::join!(
        read(
            Api::all(client.clone()),
            Kind::RoleBinding,
            access::role_binding
        ),
        read(
            Api::all(client.clone()),
            Kind::ClusterRoleBinding,
            access::cluster_role_binding
        ),
    );
    [local, global]
}

async fn exists(client: &Client, target: &ResourceId) -> Result<bool, kube::Error> {
    let namespace = &target.namespace;
    let name = target.name.as_str();
    let client = client.clone();
    match target.kind {
        Kind::Secret => exists_metadata(Api::<Secret>::namespaced(client, namespace), name).await,
        Kind::ConfigMap => {
            exists_metadata(Api::<ConfigMap>::namespaced(client, namespace), name).await
        }
        Kind::Service => exists_metadata(Api::<Service>::namespaced(client, namespace), name).await,
        Kind::ServiceAccount => {
            exists_metadata(Api::<ServiceAccount>::namespaced(client, namespace), name).await
        }
        Kind::Role => exists_metadata(Api::<Role>::namespaced(client, namespace), name).await,
        Kind::ClusterRole => exists_metadata(Api::<ClusterRole>::all(client), name).await,
        Kind::PersistentVolumeClaim => {
            exists_metadata(
                Api::<PersistentVolumeClaim>::namespaced(client, namespace),
                name,
            )
            .await
        }
        Kind::PersistentVolume => exists_metadata(Api::<PersistentVolume>::all(client), name).await,
        Kind::StorageClass => exists_metadata(Api::<StorageClass>::all(client), name).await,
        Kind::PriorityClass => exists_metadata(Api::<PriorityClass>::all(client), name).await,
        _ => unreachable!("the CLI only accepts supported target kinds"),
    }
}

async fn exists_metadata<K>(api: Api<K>, name: &str) -> Result<bool, kube::Error>
where
    K: Clone + Debug + DeserializeOwned,
{
    Ok(api.get_metadata_opt(name).await?.is_some())
}

async fn read_local<K>(
    client: &Client,
    namespace: &str,
    kind: Kind,
    extract: fn(&K) -> Vec<Link>,
) -> (Vec<Link>, Option<String>)
where
    K: Clone
        + Debug
        + DeserializeOwned
        + Resource<DynamicType = (), Scope = NamespaceResourceScope>,
{
    read(scoped_api(client, Some(namespace)), kind, extract).await
}

fn scoped_api<K>(client: &Client, namespace: Option<&str>) -> Api<K>
where
    K: Resource<DynamicType = (), Scope = NamespaceResourceScope>,
{
    match namespace {
        Some(namespace) => Api::namespaced(client.clone(), namespace),
        None => Api::all(client.clone()),
    }
}

pub(super) async fn read<K, T>(
    api: Api<K>,
    kind: impl std::fmt::Display,
    extract: impl Fn(&K) -> Vec<T>,
) -> Scan<T>
where
    K: Clone + Debug + DeserializeOwned,
{
    let mut params = ListParams::default().limit(500);
    let mut links = Vec::new();
    loop {
        match api.list(&params).await {
            Ok(page) => {
                links.extend(page.items.iter().flat_map(&extract));
                let Some(token) = page.metadata.continue_.filter(|value| !value.is_empty()) else {
                    return (links, None);
                };
                params = params.continue_token(&token);
            }
            Err(kube::Error::Api(error)) => {
                return (links, Some(format!("list {kind} (HTTP {})", error.code)));
            }
            Err(_) => return (links, Some(format!("list {kind} (request failed)"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use http::{Request, Response};
    use kube::client::Body;

    use super::*;

    #[tokio::test]
    async fn priority_class_preview_finds_workloads_outside_the_current_namespace() {
        let service = tower::service_fn(|request: Request<Body>| async move {
            let path = request.uri().path();
            assert!(!path.contains("/namespaces/"));
            let response = match path {
                "/apis/scheduling.k8s.io/v1/priorityclasses/high" => serde_json::json!({
                    "kind": "PartialObjectMetadata", "apiVersion": "meta.k8s.io/v1",
                    "metadata": { "name": "high" }
                }),
                "/api/v1/pods" => serde_json::json!({ "metadata": {}, "items": [{
                    "metadata": { "name": "reader", "namespace": "other" },
                    "spec": { "priorityClassName": "high", "containers": [{ "name": "reader" }] }
                }] }),
                _ => serde_json::json!({ "metadata": {}, "items": [] }),
            };
            Ok::<_, Infallible>(Response::new(Body::from(response.to_string().into_bytes())))
        });
        let client = Client::new(service, "shop");
        let target = ResourceId::new(Kind::PriorityClass, "", "high");
        let (graph, unknown) = collect(&client, &target).await.unwrap();
        assert!(unknown.is_empty());
        let links = graph.impact(&target);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].from, ResourceId::new(Kind::Pod, "other", "reader"));
        assert_eq!(links[0].field, "spec.priorityClassName");
    }

    #[tokio::test]
    async fn cluster_role_previews_keep_known_bindings_when_a_list_is_forbidden() {
        let service = tower::service_fn(|request: Request<Body>| async move {
            let path = request.uri().path();
            let (code, response) = match path {
                "/apis/rbac.authorization.k8s.io/v1/clusterroles/system:monitoring" => (
                    200,
                    serde_json::json!({ "kind": "PartialObjectMetadata", "apiVersion": "meta.k8s.io/v1",
                        "metadata": { "name": "system:monitoring" } }),
                ),
                "/apis/rbac.authorization.k8s.io/v1/rolebindings" => (
                    403,
                    serde_json::json!({ "status": "Failure", "message": "forbidden", "reason": "Forbidden", "code": 403 }),
                ),
                "/apis/rbac.authorization.k8s.io/v1/clusterrolebindings" => (
                    200,
                    serde_json::json!({ "metadata": {}, "items": [{
                        "metadata": { "name": "observers" },
                        "roleRef": { "kind": "ClusterRole", "name": "system:monitoring" }
                    }] }),
                ),
                _ => panic!("unexpected URL {path}"),
            };
            Ok::<_, Infallible>(
                Response::builder()
                    .status(code)
                    .body(Body::from(response.to_string().into_bytes()))
                    .unwrap(),
            )
        });
        let client = Client::new(service, "shop");
        let target = ResourceId::new(Kind::ClusterRole, "", "system:monitoring");
        let (graph, unknown) = collect(&client, &target).await.unwrap();
        assert_eq!(
            graph.impact(&target)[0].from,
            ResourceId::new(Kind::ClusterRoleBinding, "", "observers")
        );
        assert_eq!(unknown, ["list RoleBinding (HTTP 403)"]);
    }

    #[tokio::test]
    async fn secrets_use_metadata_only_and_forbidden_lists_remain_unknown() {
        let service = tower::service_fn(|request: Request<Body>| async move {
            assert_eq!(request.method(), "GET");
            let path = request.uri().path();
            let (code, response) = if path.contains("/secrets") {
                assert_eq!(path, "/api/v1/namespaces/shop/secrets/token");
                assert_eq!(
                    request.headers()["accept"],
                    "application/json;as=PartialObjectMetadata;g=meta.k8s.io;v=v1"
                );
                (
                    200,
                    r#"{"kind":"PartialObjectMetadata","apiVersion":"meta.k8s.io/v1","metadata":{"name":"token","namespace":"shop"}}"#,
                )
            } else if path.ends_with("/deployments") {
                (
                    403,
                    r#"{"kind":"Status","apiVersion":"v1","status":"Failure","message":"forbidden","reason":"Forbidden","code":403}"#,
                )
            } else {
                (200, r#"{"metadata":{},"items":[]}"#)
            };
            Ok::<_, Infallible>(
                Response::builder()
                    .status(code)
                    .body(Body::from(response.as_bytes().to_vec()))
                    .unwrap(),
            )
        });
        let client = Client::new(service, "shop");
        let target = ResourceId::new(Kind::Secret, "shop", "token");
        let (graph, unknown) = collect(&client, &target).await.unwrap();
        assert!(graph.impact(&target).is_empty());
        assert_eq!(unknown, ["list Deployment (HTTP 403)"]);
    }
}
