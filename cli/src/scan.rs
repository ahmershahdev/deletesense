use std::{fmt::Debug, slice};

use deletesense_engine::{
    DependencyGraph, Kind, Link, ResourceId, access, network, network_policy, storage, workload,
};
use k8s_openapi::{
    api::{
        core::v1::{
            ConfigMap, Namespace, PersistentVolume, PersistentVolumeClaim, Pod, Secret, Service,
            ServiceAccount,
        },
        rbac::v1::{ClusterRole, Role},
        scheduling::v1::PriorityClass,
        storage::v1::StorageClass,
    },
    apimachinery::pkg::apis::meta::v1::ObjectMeta,
};
use kube::{
    Api, Client, Resource,
    api::{DynamicObject, ListParams},
    core::{ApiResource, NamespaceResourceScope},
};
use serde::de::DeserializeOwned;

use crate::{custom_scan::RuleSet, gateway_scan::GatewayApis};

pub(super) type Scan<T = Link> = (Vec<T>, Option<String>);

pub async fn collect(
    client: &Client,
    target: &ResourceId,
    rules: &RuleSet,
    custom: Option<&ApiResource>,
) -> Result<(DependencyGraph, Vec<String>), Box<dyn std::error::Error>> {
    let mut graph = DependencyGraph::default();
    let mut unknown = Vec::new();
    let has_gateway_references =
        matches!(target.kind, Kind::Gateway | Kind::Service | Kind::Namespace);
    let gateway = if has_gateway_references {
        GatewayApis::discover(client, &mut unknown).await
    } else {
        GatewayApis::default()
    };
    let target_metadata = if let Some(resource) = custom {
        let api = if target.namespace.is_empty() {
            Api::<DynamicObject>::all_with(client.clone(), resource)
        } else {
            Api::namespaced_with(client.clone(), &target.namespace, resource)
        };
        metadata(api, &target.name).await
    } else if target.kind == Kind::Gateway {
        match gateway.gateway(client, &target.namespace) {
            Some(api) => metadata(api, &target.name).await,
            None if !unknown.is_empty() => return Ok((graph, unknown)),
            None => return Err("Gateway API is not served by this cluster".into()),
        }
    } else {
        builtin_metadata(client, target).await
    };
    let target_metadata = match target_metadata {
        Ok(Some(metadata)) => Some(metadata),
        Ok(None) => return Err(format!("{target} was not found").into()),
        Err(kube::Error::Api(error)) if matches!(error.code, 401 | 403 | 406) => {
            unknown.push(format!("read target metadata (HTTP {})", error.code));
            None
        }
        Err(error) => return Err(error.into()),
    };

    let mut scans = match target.kind {
        Kind::Namespace => namespace_references(client, target_metadata).await,
        Kind::Pod => match target_metadata {
            Some(metadata) => pod_references(client, metadata, &target.namespace).await,
            None => Vec::new(),
        },
        _ => scan(client, target).await,
    };
    if has_gateway_references {
        scans.extend(gateway.references(client, target).await);
    }
    if custom.is_some() && !rules.covers(&target.kind) {
        unknown.push(format!("no reference rules cover {}", target.kind));
    }
    scans.extend(rules.references(client, target).await);
    for (links, issue) in scans {
        for link in links
            .into_iter()
            .filter(|link| target.kind == Kind::Namespace || &link.to == target)
        {
            graph.add_link(link);
        }
        unknown.extend(issue);
    }
    Ok((graph, unknown))
}

async fn namespace_references(client: &Client, metadata: Option<ObjectMeta>) -> Vec<Scan> {
    let policies = async {
        let Some(metadata) = metadata else {
            return (Vec::new(), None);
        };
        let namespace = Namespace {
            metadata,
            ..Namespace::default()
        };
        read(Api::all(client.clone()), Kind::NetworkPolicy, |policy| {
            network_policy::network_policy(policy, &[], slice::from_ref(&namespace))
        })
        .await
    };
    let (bindings, volumes, policies) = tokio::join!(
        bindings(client),
        read(
            Api::all(client.clone()),
            Kind::PersistentVolume,
            storage::persistent_volume
        ),
        policies,
    );
    bindings.into_iter().chain([volumes, policies]).collect()
}

async fn pod_references(
    client: &Client,
    target_metadata: ObjectMeta,
    namespace: &str,
) -> Vec<Scan> {
    let pod = Pod {
        metadata: target_metadata,
        ..Pod::default()
    };
    let services = read_local(client, namespace, Kind::Service, |service| {
        network::service(service, slice::from_ref(&pod))
    });
    let policies = async {
        let (namespaces, issue) =
            match metadata(Api::<Namespace>::all(client.clone()), namespace).await {
                Ok(Some(metadata)) => (
                    vec![Namespace {
                        metadata,
                        ..Namespace::default()
                    }],
                    None,
                ),
                Ok(None) => (
                    Vec::new(),
                    Some("read Namespace metadata (HTTP 404)".into()),
                ),
                Err(kube::Error::Api(error)) => (
                    Vec::new(),
                    Some(format!("read Namespace metadata (HTTP {})", error.code)),
                ),
                Err(_) => (
                    Vec::new(),
                    Some("read Namespace metadata (request failed)".into()),
                ),
            };
        let policies = read(Api::all(client.clone()), Kind::NetworkPolicy, |policy| {
            network_policy::network_policy(policy, slice::from_ref(&pod), &namespaces)
        })
        .await;
        [policies, (Vec::new(), issue)]
    };
    let (services, [policies, namespace]) = tokio::join!(services, policies);
    vec![services, policies, namespace]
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
        Kind::Gateway | Kind::Custom { .. } => Vec::new(),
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

async fn builtin_metadata(
    client: &Client,
    target: &ResourceId,
) -> Result<Option<ObjectMeta>, kube::Error> {
    let namespace = &target.namespace;
    let name = target.name.as_str();
    let client = client.clone();
    match target.kind {
        Kind::Secret => metadata(Api::<Secret>::namespaced(client, namespace), name).await,
        Kind::ConfigMap => metadata(Api::<ConfigMap>::namespaced(client, namespace), name).await,
        Kind::Service => metadata(Api::<Service>::namespaced(client, namespace), name).await,
        Kind::Pod => metadata(Api::<Pod>::namespaced(client, namespace), name).await,
        Kind::Namespace => metadata(Api::<Namespace>::all(client), name).await,
        Kind::ServiceAccount => {
            metadata(Api::<ServiceAccount>::namespaced(client, namespace), name).await
        }
        Kind::Role => metadata(Api::<Role>::namespaced(client, namespace), name).await,
        Kind::ClusterRole => metadata(Api::<ClusterRole>::all(client), name).await,
        Kind::PersistentVolumeClaim => {
            metadata(
                Api::<PersistentVolumeClaim>::namespaced(client, namespace),
                name,
            )
            .await
        }
        Kind::PersistentVolume => metadata(Api::<PersistentVolume>::all(client), name).await,
        Kind::StorageClass => metadata(Api::<StorageClass>::all(client), name).await,
        Kind::PriorityClass => metadata(Api::<PriorityClass>::all(client), name).await,
        _ => unreachable!("the CLI only accepts supported target kinds"),
    }
}

async fn metadata<K>(api: Api<K>, name: &str) -> Result<Option<ObjectMeta>, kube::Error>
where
    K: Clone + Debug + DeserializeOwned,
{
    Ok(api
        .get_metadata_opt(name)
        .await?
        .map(|object| object.metadata))
}

async fn read_local<K>(
    client: &Client,
    namespace: &str,
    kind: Kind,
    extract: impl Fn(&K) -> Vec<Link>,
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
    let first_page = ListParams::default().limit(500);
    let mut cursor: Option<String> = None;
    let mut restarted = false;
    let mut links = Vec::new();
    loop {
        let params = match &cursor {
            Some(token) => first_page.clone().continue_token(token),
            None => first_page.clone(),
        };
        match api.list(&params).await {
            Ok(page) => {
                links.extend(page.items.iter().flat_map(&extract));
                let Some(token) = page.metadata.continue_.filter(|value| !value.is_empty()) else {
                    return (links, None);
                };
                if cursor.as_ref() == Some(&token) {
                    return (
                        links,
                        Some(format!("list {kind} (continuation did not advance)")),
                    );
                }
                cursor = Some(token);
            }
            Err(kube::Error::Api(error)) if error.code == 410 && cursor.is_some() && !restarted => {
                cursor = None;
                links.clear();
                restarted = true;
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
    use std::{
        convert::Infallible,
        sync::atomic::{AtomicUsize, Ordering},
    };

    use http::{Request, Response};
    use kube::client::Body;

    use super::*;

    #[tokio::test]
    async fn expired_continuation_restarts_without_retaining_stale_links() {
        let call = AtomicUsize::new(0);
        let service = tower::service_fn(move |request: Request<Body>| {
            let page = call.fetch_add(1, Ordering::Relaxed);
            async move {
                assert_eq!(request.uri().path(), "/api/v1/configmaps");
                let query = request.uri().query().unwrap_or_default();
                let (status, body) = match page {
                    0 => {
                        assert!(!query.contains("continue="));
                        (
                            200,
                            serde_json::json!({"metadata": {"continue": "old"},
                            "items": [{"metadata": {"name": "old"}}]}),
                        )
                    }
                    1 => {
                        assert!(query.contains("continue=old"));
                        (
                            410,
                            serde_json::json!({"status": "Failure", "code": 410,
                            "message": "expired", "reason": "Expired"}),
                        )
                    }
                    2 => {
                        assert!(!query.contains("continue="));
                        (
                            200,
                            serde_json::json!({"metadata": {},
                            "items": [{"metadata": {"name": "new"}}]}),
                        )
                    }
                    _ => panic!("unexpected list request {page}"),
                };
                Ok::<_, Infallible>(
                    Response::builder()
                        .status(status)
                        .body(Body::from(body.to_string().into_bytes()))
                        .unwrap(),
                )
            }
        });
        let api = Api::all(Client::new(service, "shop"));
        let (names, unknown) = read(api, Kind::ConfigMap, |object: &ConfigMap| {
            object.metadata.name.iter().cloned().collect()
        })
        .await;
        assert_eq!(names, ["new"]);
        assert!(unknown.is_none());
    }

    #[tokio::test]
    async fn namespace_preview_keeps_only_dependencies_from_outside_the_namespace() {
        let service = tower::service_fn(|request: Request<Body>| async move {
            let (status, body) = match request.uri().path() {
                "/api/v1/namespaces/shop" => (
                    200,
                    serde_json::json!({
                        "metadata": { "name": "shop", "labels": { "team": "storefront" } }
                    }),
                ),
                "/apis/rbac.authorization.k8s.io/v1/rolebindings" => (
                    200,
                    serde_json::json!({
                        "metadata": {}, "items": [
                            { "metadata": { "namespace": "tools", "name": "remote" },
                                "roleRef": { "apiGroup": "rbac.authorization.k8s.io", "kind": "Role", "name": "viewer" },
                                "subjects": [{ "kind": "ServiceAccount", "name": "reader", "namespace": "shop" }] },
                            { "metadata": { "namespace": "shop", "name": "local" },
                                "roleRef": { "apiGroup": "rbac.authorization.k8s.io", "kind": "Role", "name": "viewer" },
                                "subjects": [{ "kind": "ServiceAccount", "name": "reader" }] }
                        ]
                    }),
                ),
                "/apis/rbac.authorization.k8s.io/v1/clusterrolebindings" => {
                    (200, serde_json::json!({ "metadata": {}, "items": [] }))
                }
                "/api/v1/persistentvolumes" => (
                    200,
                    serde_json::json!({
                        "metadata": {}, "items": [{ "metadata": { "name": "disk" },
                            "spec": { "claimRef": { "namespace": "shop", "name": "data" } } }]
                    }),
                ),
                "/apis/networking.k8s.io/v1/networkpolicies" => (
                    200,
                    serde_json::json!({
                        "metadata": {}, "items": [{ "metadata": { "namespace": "tools", "name": "allow" },
                            "spec": { "podSelector": {}, "ingress": [{ "from": [{
                                "namespaceSelector": { "matchLabels": { "team": "storefront" } }
                            }] }] } }]
                    }),
                ),
                path if path.starts_with("/apis/gateway.networking.k8s.io/") => (
                    404,
                    serde_json::json!({
                        "status": "Failure", "message": "not found", "reason": "NotFound", "code": 404
                    }),
                ),
                path => panic!("unexpected URL {path}"),
            };
            Ok::<_, Infallible>(
                Response::builder()
                    .status(status)
                    .body(Body::from(body.to_string().into_bytes()))
                    .unwrap(),
            )
        });
        let client = Client::new(service, "shop");
        let target = ResourceId::new(Kind::Namespace, "", "shop");
        let (graph, unknown) = collect(&client, &target, &RuleSet::default(), None)
            .await
            .unwrap();
        let links = graph.namespace_impact("shop");
        assert_eq!(links.len(), 3);
        assert!(
            links
                .iter()
                .any(|link| link.to == target && link.from.name == "allow")
        );
        assert!(
            links
                .iter()
                .any(|link| link.to.namespace == "shop" && link.from.name == "remote")
        );
        assert!(
            links
                .iter()
                .any(|link| link.from.kind == Kind::PersistentVolume)
        );
        assert!(unknown.is_empty());
    }

    #[tokio::test]
    async fn pod_preview_keeps_same_namespace_links_when_namespace_labels_are_denied() {
        let service = tower::service_fn(|request: Request<Body>| async move {
            let (code, value) = match request.uri().path() {
                "/api/v1/namespaces/shop/pods/checkout" => {
                    assert_eq!(
                        request.headers()["accept"],
                        "application/json;as=PartialObjectMetadata;g=meta.k8s.io;v=v1"
                    );
                    (
                        200,
                        serde_json::json!({ "metadata": { "name": "checkout", "namespace": "shop",
                        "labels": { "app": "checkout" } } }),
                    )
                }
                "/api/v1/namespaces/shop" => (
                    403,
                    serde_json::json!({
                        "status": "Failure", "message": "forbidden", "reason": "Forbidden", "code": 403
                    }),
                ),
                "/api/v1/namespaces/shop/services" => (
                    200,
                    serde_json::json!({
                        "metadata": {}, "items": [{ "metadata": { "name": "public", "namespace": "shop" },
                            "spec": { "selector": { "app": "checkout" } } }]
                    }),
                ),
                "/apis/networking.k8s.io/v1/networkpolicies" => (
                    200,
                    serde_json::json!({
                        "metadata": {}, "items": [
                            { "metadata": { "name": "allow", "namespace": "shop" },
                                "spec": { "podSelector": { "matchLabels": { "app": "checkout" } } } },
                            { "metadata": { "name": "cross", "namespace": "payments" },
                                "spec": { "podSelector": {}, "ingress": [{ "from": [{
                                    "namespaceSelector": { "matchLabels": { "team": "storefront" } }
                                }] }] } }
                        ]
                    }),
                ),
                path => panic!("unexpected URL {path}"),
            };
            Ok::<_, Infallible>(
                Response::builder()
                    .status(code)
                    .body(Body::from(value.to_string().into_bytes()))
                    .unwrap(),
            )
        });
        let client = Client::new(service, "shop");
        let target = ResourceId::new(Kind::Pod, "shop", "checkout");
        let (graph, unknown) = collect(&client, &target, &RuleSet::default(), None)
            .await
            .unwrap();
        let links = graph.impact(&target);
        assert_eq!(links.len(), 2);
        assert!(links.iter().any(|link| link.from.kind == Kind::Service));
        assert!(links.iter().any(|link| link.from.name == "allow"));
        assert_eq!(unknown, ["read Namespace metadata (HTTP 403)"]);
    }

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
        let (graph, unknown) = collect(&client, &target, &RuleSet::default(), None)
            .await
            .unwrap();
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
        let (graph, unknown) = collect(&client, &target, &RuleSet::default(), None)
            .await
            .unwrap();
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
                    403,
                    r#"{"kind":"Status","apiVersion":"v1","status":"Failure","message":"forbidden","reason":"Forbidden","code":403}"#,
                )
            } else if path.ends_with("/deployments") {
                (
                    403,
                    r#"{"kind":"Status","apiVersion":"v1","status":"Failure","message":"forbidden","reason":"Forbidden","code":403}"#,
                )
            } else if path.ends_with("/pods") {
                (
                    200,
                    r#"{"metadata":{},"items":[{"metadata":{"name":"reader","namespace":"shop"},"spec":{"containers":[{"name":"reader","envFrom":[{"secretRef":{"name":"token"}}]}]}}]}"#,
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
        let (graph, unknown) = collect(&client, &target, &RuleSet::default(), None)
            .await
            .unwrap();
        let links = graph.impact(&target);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].from.name, "reader");
        assert_eq!(
            unknown,
            [
                "read target metadata (HTTP 403)",
                "list Deployment (HTTP 403)"
            ]
        );
    }
}
