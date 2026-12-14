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
    cluster_scoped, dns_label, known_kind,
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
    name_path: String,
    namespace_path: Option<String>,
    effect: String,
}

#[derive(Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Source {
    api_version: String,
    kind: String,
}

#[derive(Default)]
pub(super) struct RuleSet(BTreeMap<(Source, bool), Vec<ReferenceRule>>);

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
                known_kind(&spec.target).ok_or("rule target must be a supported preview kind")?;
            let namespace = match (cluster_scoped(&target), spec.namespace_path) {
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
            let local = matches!(namespace, TargetNamespace::Source);
            let rule = ReferenceRule::new(target, namespace, spec.name_path, effect)?;
            result.0.entry((spec.source, local)).or_default().push(rule);
        }
        Ok(result)
    }

    pub(super) async fn references(&self, client: &Client, target: &ResourceId) -> Vec<Scan> {
        let mut scans = Vec::new();
        for ((source, local), rules) in &self.0 {
            let rules: Vec<_> = rules
                .iter()
                .filter(|rule| rule.target_kind() == &target.kind)
                .collect();
            if rules.is_empty() {
                continue;
            }
            let Some((group, version)) = source.api_version.split_once('/') else {
                continue;
            };
            let kind = Kind::Custom {
                group: group.into(),
                kind: source.kind.clone(),
            };
            let (resource, namespaced) = match discover(client, source, group, version).await {
                Ok(result) => result,
                Err(issue) => {
                    scans.push((Vec::new(), Some(issue)));
                    continue;
                }
            };
            if *local && !namespaced {
                scans.push((
                    Vec::new(),
                    Some(format!(
                        "scan {kind} (namespacePath required for a cluster-scoped source)"
                    )),
                ));
                continue;
            }
            let api = if *local {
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

fn valid_source_kind(kind: &str) -> bool {
    kind != "Secret"
        && kind.len() <= 63
        && kind.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && kind
            .bytes()
            .all(|character| character.is_ascii_alphanumeric())
}

async fn discover(
    client: &Client,
    source: &Source,
    group: &str,
    version: &str,
) -> Result<(ApiResource, bool), String> {
    let base = format!("discover {}/{}", source.api_version, source.kind);
    let response = client
        .list_api_group_resources(&source.api_version)
        .await
        .map_err(|error| match error {
            kube::Error::Api(error) => format!("{base} (HTTP {})", error.code),
            _ => format!("{base} (request failed)"),
        })?;
    let entry = response
        .resources
        .into_iter()
        .find(|entry| {
            entry.kind == source.kind && entry.name != "secrets" && dns_label(&entry.name)
        })
        .ok_or_else(|| format!("{base} (resource not served)"))?;
    Ok((
        ApiResource {
            group: group.into(),
            version: version.into(),
            api_version: source.api_version.clone(),
            kind: entry.kind,
            plural: entry.name,
        },
        entry.namespaced,
    ))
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
}
