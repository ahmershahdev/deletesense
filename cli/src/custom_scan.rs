use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io,
    path::Path,
};

use deletesense_engine::{
    Effect, Kind, ResourceId,
    custom::{ReferenceRule, TargetNamespace},
};
use kube::{Api, Client, api::DynamicObject, core::ApiResource};
use serde::Deserialize;

use crate::{
    cluster_scoped, dns_label, preview_kind,
    scan::{Scan, read},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RulesFile {
    rules: Vec<RuleSpec>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RuleSpec {
    source: Source,
    target: String,
    target_scope: Option<TargetScope>,
    name_path: String,
    namespace_path: Option<String>,
    effect: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum TargetScope {
    Cluster,
    Namespaced,
}

#[derive(Eq, Ord, PartialEq, PartialOrd)]
enum ReadScope {
    ClusterTarget,
    SameNamespace,
    CrossNamespace,
}

#[derive(Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Source {
    api_version: String,
    kind: String,
}

#[derive(Default)]
pub(super) struct RuleSet(BTreeMap<(Source, ReadScope), Vec<ReferenceRule>>);

impl RuleSet {
    pub(super) fn load(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        Self::parse(io::BufReader::new(File::open(path)?))
    }

    fn parse(reader: impl io::Read) -> Result<Self, Box<dyn std::error::Error>> {
        let rules: RulesFile = serde_json::from_reader(reader)?;
        let mut result = Self::default();
        for spec in rules.rules {
            let (group, version) = spec
                .source
                .api_version
                .split_once('/')
                .ok_or("rule source needs a non-core API group and version")?;
            if group.len() > 253
                || !group.split('.').all(dns_label)
                || !dns_label(version)
                || !valid_source_kind(&spec.source.kind)
            {
                return Err("invalid rule source API version or kind".into());
            }
            let target =
                preview_kind(&spec.target).ok_or("rule target must be a supported preview kind")?;
            let cluster = match (&target, spec.target_scope) {
                (Kind::Custom { .. }, Some(scope)) => matches!(scope, TargetScope::Cluster),
                (Kind::Custom { .. }, None) => {
                    return Err("custom rule targets require targetScope".into());
                }
                (_, Some(_)) => {
                    return Err("built-in rule targets determine their own scope".into());
                }
                (_, None) => cluster_scoped(&target),
            };
            let namespace = match (cluster, spec.namespace_path) {
                (true, Some(_)) => {
                    return Err("cluster-scoped rule targets cannot use namespacePath".into());
                }
                (true, None) => TargetNamespace::Cluster,
                (false, Some(path)) => TargetNamespace::Field(path),
                (false, None) => TargetNamespace::Source,
            };
            let effect = match spec.effect.as_str() {
                "now" => Effect::Now,
                "on-restart" => Effect::OnRestart,
                "degraded" => Effect::Degraded,
                _ => return Err("rule effect must be now, on-restart, or degraded".into()),
            };
            let scope = match &namespace {
                TargetNamespace::Cluster => ReadScope::ClusterTarget,
                TargetNamespace::Source => ReadScope::SameNamespace,
                TargetNamespace::Field(_) => ReadScope::CrossNamespace,
            };
            let rule = ReferenceRule::new(target, namespace, spec.name_path, effect)?;
            result.0.entry((spec.source, scope)).or_default().push(rule);
        }
        Ok(result)
    }

    pub(super) fn covers(&self, kind: &Kind) -> bool {
        self.0
            .values()
            .flatten()
            .any(|rule| rule.target_kind() == kind)
    }

    pub(super) async fn references(&self, client: &Client, target: &ResourceId) -> Vec<Scan> {
        let mut scans = Vec::new();
        for ((source, scope), rules) in &self.0 {
            let rules: Vec<_> = rules
                .iter()
                .filter(|rule| {
                    if target.kind == Kind::Namespace {
                        *scope == ReadScope::CrossNamespace
                            || rule.target_kind() == &Kind::Namespace
                    } else {
                        rule.target_kind() == &target.kind
                    }
                })
                .collect();
            if rules.is_empty() {
                continue;
            }
            if target.kind != Kind::Namespace
                && (*scope == ReadScope::ClusterTarget) != target.namespace.is_empty()
            {
                scans.push((
                    Vec::new(),
                    Some(format!(
                        "scan {} (configured targetScope differs from discovery)",
                        target.kind
                    )),
                ));
                continue;
            }
            let Some((group, version)) = source.api_version.split_once('/') else {
                continue;
            };
            let kind = Kind::Custom {
                group: group.into(),
                kind: source.kind.clone(),
            };
            let (resource, namespaced) = match discover(client, group, version, &source.kind).await
            {
                Ok(Some(result)) => result,
                Ok(None) => {
                    scans.push((
                        Vec::new(),
                        Some(format!("discover {kind} (resource not served)")),
                    ));
                    continue;
                }
                Err(issue) => {
                    scans.push((Vec::new(), Some(issue)));
                    continue;
                }
            };
            if *scope == ReadScope::SameNamespace && !namespaced {
                scans.push((
                    Vec::new(),
                    Some(format!(
                        "scan {kind} (namespacePath required for a cluster-scoped source)"
                    )),
                ));
                continue;
            }
            let api = if *scope == ReadScope::SameNamespace {
                Api::namespaced_with(client.clone(), &target.namespace, &resource)
            } else {
                Api::all_with(client.clone(), &resource)
            };
            let (results, issue) = read(api, &kind, |object: &DynamicObject| {
                let Some(name) = object.metadata.name.as_deref() else {
                    return vec![Err("source name is missing")];
                };
                let namespace = object.metadata.namespace.as_deref().unwrap_or_default();
                let id = ResourceId::new(kind.clone(), namespace, name);
                rules
                    .iter()
                    .filter_map(|rule| rule.link(&id, &object.data).transpose())
                    .collect()
            })
            .await;
            let mut links = Vec::new();
            let mut incomplete = BTreeSet::new();
            for result in results {
                match result {
                    Ok(link) => links.push(link),
                    Err(error) => {
                        incomplete.insert(error);
                    }
                }
            }
            scans.push((links, issue));
            scans.extend(
                incomplete
                    .into_iter()
                    .map(|error| (Vec::new(), Some(format!("scan {kind} ({error})")))),
            );
        }
        scans
    }
}

pub(super) fn valid_source_kind(kind: &str) -> bool {
    kind != "Secret"
        && kind.len() <= 63
        && kind.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && kind
            .bytes()
            .all(|character| character.is_ascii_alphanumeric())
}

pub(super) async fn resolve_target(
    client: &Client,
    group: &str,
    kind: &str,
) -> Result<Option<(ApiResource, bool)>, String> {
    let group_list = client
        .list_api_groups()
        .await
        .map_err(|error| discovery_issue(group, error))?;
    let Some(group_entry) = group_list
        .groups
        .into_iter()
        .find(|entry| entry.name == group)
    else {
        return Ok(None);
    };
    let mut checked = BTreeSet::new();
    for version in group_entry
        .preferred_version
        .iter()
        .chain(&group_entry.versions)
    {
        if dns_label(&version.version)
            && checked.insert(&version.version)
            && let Some(resource) = discover(client, group, &version.version, kind).await?
        {
            return Ok(Some(resource));
        }
    }
    Ok(None)
}

async fn discover(
    client: &Client,
    group: &str,
    version: &str,
    kind: &str,
) -> Result<Option<(ApiResource, bool)>, String> {
    let api_version = format!("{group}/{version}");
    let response = match client.list_api_group_resources(&api_version).await {
        Ok(response) => response,
        Err(kube::Error::Api(error)) if error.code == 404 => return Ok(None),
        Err(error) => return Err(discovery_issue(&format!("{api_version}/{kind}"), error)),
    };
    Ok(response
        .resources
        .into_iter()
        .find(|entry| entry.kind == kind && entry.name != "secrets" && dns_label(&entry.name))
        .map(|entry| {
            (
                ApiResource {
                    group: group.into(),
                    version: version.into(),
                    api_version,
                    kind: entry.kind,
                    plural: entry.name,
                },
                entry.namespaced,
            )
        }))
}

fn discovery_issue(resource: &str, error: kube::Error) -> String {
    match error {
        kube::Error::Api(error) => format!("discover {resource} (HTTP {})", error.code),
        _ => format!("discover {resource} (request failed)"),
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use http::{Request, Response};
    use kube::client::Body;
    use serde_json::json;

    use super::*;

    #[tokio::test]
    async fn rules_list_the_custom_kind_in_the_target_namespace() {
        let rules = RuleSet::parse(
            br#"{"rules":[{"source":{"apiVersion":"reporting.example.dev/v1",
            "kind":"Report"},"target":"secret","namePath":"/spec/token","effect":"on-restart"}]}"#
                .as_slice(),
        )
        .unwrap();
        let service = tower::service_fn(|request: Request<Body>| async move {
            let body = match request.uri().path() {
                "/apis/reporting.example.dev/v1" => {
                    json!({ "groupVersion": "reporting.example.dev/v1",
                    "resources": [{ "kind": "Report", "name": "reports", "singularName": "report",
                        "namespaced": true, "verbs": ["list"] }] })
                }
                "/apis/reporting.example.dev/v1/namespaces/tools/reports" => {
                    json!({ "metadata": {}, "items": [
                    { "metadata": { "namespace": "tools", "name": "reader" }, "spec": { "token": "reader-token" } },
                    { "metadata": { "namespace": "tools", "name": "broken" }, "spec": { "token": false } }
                ] })
                }
                path => panic!("unexpected URL {path}"),
            };
            Ok::<_, Infallible>(Response::new(Body::from(body.to_string().into_bytes())))
        });
        let client = Client::new(service, "tools");
        let target = ResourceId::new(Kind::Secret, "tools", "reader-token");
        let scans = rules.references(&client, &target).await;
        assert_eq!(
            scans[0].0[0].from.to_string(),
            "tools/Report.reporting.example.dev/reader"
        );
        assert_eq!(scans[0].0[0].to, target);
        assert!(scans[1].1.is_some());
    }

    #[test]
    fn configuration_rejects_the_core_secret_api_as_a_source() {
        let rules = br#"{"rules":[{"source":{"apiVersion":"v1","kind":"Secret"},
            "target":"configmap","namePath":"/data/name","effect":"now"}]}"#;
        assert!(RuleSet::parse(rules.as_slice()).is_err());
    }

    #[tokio::test]
    async fn custom_targets_use_discovered_scope_and_read_metadata_only() {
        let service = tower::service_fn(|request: Request<Body>| async move {
            let body = match request.uri().path() {
                "/apis" => json!({"groups":[{"name": "reports.example.dev", "versions": [
                    { "groupVersion": "reports.example.dev/v1", "version": "v1" }
                ]}]}),
                "/apis/reports.example.dev/v1" => json!({"groupVersion": "reports.example.dev/v1",
                    "resources": [{ "kind": "Report", "name": "reports", "singularName": "report",
                        "namespaced": false, "verbs": ["get"] }]}),
                "/apis/reports.example.dev/v1/reports/team" => {
                    assert_eq!(
                        request.headers()["accept"],
                        "application/json;as=PartialObjectMetadata;g=meta.k8s.io;v=v1"
                    );
                    json!({"metadata": {"name": "team"}})
                }
                path => panic!("unexpected URL {path}"),
            };
            Ok::<_, Infallible>(Response::new(Body::from(body.to_string().into_bytes())))
        });
        let client = Client::new(service, "tools");
        let (resource, namespaced) = resolve_target(&client, "reports.example.dev", "Report")
            .await
            .unwrap()
            .unwrap();
        assert!(!namespaced);
        let target = ResourceId::new(
            preview_kind("Report.reports.example.dev").unwrap(),
            "",
            "team",
        );
        let (graph, unknown) =
            crate::scan::collect(&client, &target, &RuleSet::default(), Some(&resource))
                .await
                .unwrap();
        assert!(graph.impact(&target).is_empty());
        assert_eq!(
            unknown,
            ["no reference rules cover Report.reports.example.dev"]
        );
    }
}
