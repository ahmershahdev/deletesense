use std::collections::{BTreeMap, BTreeSet};

use k8s_openapi::{
    api::{
        core::v1::{Namespace, Pod},
        networking::v1::{NetworkPolicy, NetworkPolicyPeer},
    },
    apimachinery::pkg::apis::meta::v1::LabelSelector,
};

use crate::{Effect, Kind, Link, ResourceId, workload::resource_id};

pub fn network_policy(policy: &NetworkPolicy, pods: &[Pod], namespaces: &[Namespace]) -> Vec<Link> {
    let (Some(from), Some(spec)) = (
        resource_id(Kind::NetworkPolicy, &policy.metadata),
        &policy.spec,
    ) else {
        return Vec::new();
    };
    let local = BTreeSet::from([from.namespace.as_str()]);
    let mut links = select_pods(
        &from,
        pods,
        Some(&local),
        spec.pod_selector.as_ref(),
        "spec.podSelector",
    );
    for (rule_index, rule) in spec.ingress.iter().flatten().enumerate() {
        for (index, peer) in rule.from.iter().flatten().enumerate() {
            links.extend(peer_links(
                &from,
                peer,
                pods,
                namespaces,
                &format!("spec.ingress[{rule_index}].from[{index}]"),
            ));
        }
    }
    for (rule_index, rule) in spec.egress.iter().flatten().enumerate() {
        for (index, peer) in rule.to.iter().flatten().enumerate() {
            links.extend(peer_links(
                &from,
                peer,
                pods,
                namespaces,
                &format!("spec.egress[{rule_index}].to[{index}]"),
            ));
        }
    }
    links
}

fn peer_links(
    from: &ResourceId,
    peer: &NetworkPolicyPeer,
    pods: &[Pod],
    namespaces: &[Namespace],
    path: &str,
) -> Vec<Link> {
    let labels = peer.pod_selector.as_ref();
    let namespace_selector = peer.namespace_selector.as_ref();
    if labels.is_none() && namespace_selector.is_none() {
        return Vec::new();
    }
    let mut links = Vec::new();
    let allowed = if let Some(selector) = namespace_selector {
        let names: BTreeSet<_> = namespaces
            .iter()
            .filter(|namespace| matches_labels(selector, namespace.metadata.labels.as_ref()))
            .filter_map(|namespace| {
                namespace
                    .metadata
                    .name
                    .as_deref()
                    .filter(|name| !name.is_empty())
            })
            .collect();
        let field = format!("{path}.namespaceSelector");
        links.extend(
            names
                .iter()
                .map(|name| selection(from, ResourceId::new(Kind::Namespace, "", *name), &field)),
        );
        let has_filter = selector
            .match_labels
            .as_ref()
            .is_some_and(|labels| !labels.is_empty())
            || selector
                .match_expressions
                .as_ref()
                .is_some_and(|terms| !terms.is_empty());
        has_filter.then_some(names)
    } else {
        Some(BTreeSet::from([from.namespace.as_str()]))
    };
    let selector_field = if labels.is_some() {
        "podSelector"
    } else {
        "namespaceSelector"
    };
    links.extend(select_pods(
        from,
        pods,
        allowed.as_ref(),
        labels,
        &format!("{path}.{selector_field}"),
    ));
    links
}

fn select_pods(
    from: &ResourceId,
    pods: &[Pod],
    namespaces: Option<&BTreeSet<&str>>,
    selector: Option<&LabelSelector>,
    field: &str,
) -> Vec<Link> {
    pods.iter()
        .filter_map(|pod| {
            let to = resource_id(Kind::Pod, &pod.metadata)?;
            let in_scope = namespaces.is_none_or(|names| names.contains(to.namespace.as_str()));
            let matches = selector
                .is_none_or(|selector| matches_labels(selector, pod.metadata.labels.as_ref()));
            (in_scope && matches).then(|| selection(from, to, field))
        })
        .collect()
}

fn matches_labels(selector: &LabelSelector, labels: Option<&BTreeMap<String, String>>) -> bool {
    let value = |key: &str| labels.and_then(|labels| labels.get(key));
    selector
        .match_labels
        .iter()
        .flatten()
        .all(|(key, expected)| value(key) == Some(expected))
        && selector.match_expressions.iter().flatten().all(|term| {
            let label = value(&term.key);
            let in_set = label.is_some_and(|label| {
                term.values
                    .as_ref()
                    .is_some_and(|values| values.contains(label))
            });
            match term.operator.as_str() {
                "In" => in_set,
                "NotIn" => !in_set,
                "Exists" => label.is_some(),
                "DoesNotExist" => label.is_none(),
                _ => false,
            }
        })
}

fn selection(from: &ResourceId, to: ResourceId, field: &str) -> Link {
    Link {
        from: from.clone(),
        to,
        field: field.into(),
        effect: Effect::Degraded,
    }
}
