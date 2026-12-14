use std::fmt::Debug;

use deletesense_engine::{DependencyGraph, Kind, Link, ResourceId, network, workload};
use k8s_openapi::api::core::v1::{ConfigMap, Secret, Service};
use kube::{Api, Client, Resource, api::ListParams, core::NamespaceResourceScope};
use serde::de::DeserializeOwned;

pub async fn collect(
    client: &Client,
    target: &ResourceId,
) -> Result<(DependencyGraph, Vec<String>), Box<dyn std::error::Error>> {
    let mut graph = DependencyGraph::default();
    let mut unknown = Vec::new();
    match exists(client, target).await {
        Ok(true) => {}
        Ok(false) => return Err(format!("{target} was not found").into()),
        Err(kube::Error::Api(error)) if matches!(error.code, 401 | 403 | 406) => {
            unknown.push(format!("read target metadata (HTTP {})", error.code));
        }
        Err(error) => return Err(error.into()),
    }

    let namespace = &target.namespace;
    if target.kind == Kind::Service {
        let (links, issue) = read(client, namespace, Kind::Ingress, network::ingress).await;
        links.into_iter().for_each(|link| graph.add_link(link));
        unknown.extend(issue);
        return Ok((graph, unknown));
    }

    let (pods, deployments, stateful_sets, daemon_sets, jobs, cron_jobs) = tokio::join!(
        read(client, namespace, Kind::Pod, workload::pod),
        read(client, namespace, Kind::Deployment, workload::deployment),
        read(client, namespace, Kind::StatefulSet, workload::stateful_set),
        read(client, namespace, Kind::DaemonSet, workload::daemon_set),
        read(client, namespace, Kind::Job, workload::job),
        read(client, namespace, Kind::CronJob, workload::cron_job),
    );
    for (links, issue) in [
        pods,
        deployments,
        stateful_sets,
        daemon_sets,
        jobs,
        cron_jobs,
    ] {
        links.into_iter().for_each(|link| graph.add_link(link));
        unknown.extend(issue);
    }
    Ok((graph, unknown))
}

async fn exists(client: &Client, target: &ResourceId) -> Result<bool, kube::Error> {
    let namespace = &target.namespace;
    let name = &target.name;
    match target.kind {
        Kind::Secret => Api::<Secret>::namespaced(client.clone(), namespace)
            .get_metadata_opt(name)
            .await
            .map(|item| item.is_some()),
        Kind::ConfigMap => Api::<ConfigMap>::namespaced(client.clone(), namespace)
            .get_metadata_opt(name)
            .await
            .map(|item| item.is_some()),
        Kind::Service => Api::<Service>::namespaced(client.clone(), namespace)
            .get_metadata_opt(name)
            .await
            .map(|item| item.is_some()),
        _ => unreachable!("the CLI only accepts Secrets, ConfigMaps and Services"),
    }
}

async fn read<K>(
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
    let api = Api::<K>::namespaced(client.clone(), namespace);
    let mut params = ListParams::default().limit(500);
    let mut links = Vec::new();
    loop {
        match api.list(&params).await {
            Ok(page) => {
                links.extend(page.items.iter().flat_map(extract));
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
