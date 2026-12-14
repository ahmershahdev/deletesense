use deletesense_engine::{
    DependencyGraph, Effect, Kind, ResourceId,
    custom::{ReferenceRule, TargetNamespace},
};

fn source(group: &str) -> ResourceId {
    ResourceId::new(
        Kind::Custom {
            group: group.into(),
            kind: "Job".into(),
        },
        "tools",
        "report",
    )
}

#[test]
fn rules_preserve_custom_group_target_namespace_and_reference_path() {
    let data = serde_saphyr::from_str(include_str!("fixtures/custom-reference.yaml")).unwrap();
    let rule = ReferenceRule::new(
        Kind::Secret,
        TargetNamespace::Field("/spec/credentials/team~1namespace".into()),
        "/spec/credentials/name".into(),
        Effect::OnRestart,
    )
    .unwrap();
    let mut graph = DependencyGraph::default();
    for group in ["reporting.example.dev", "analytics.example.dev"] {
        graph.add_link(rule.link(&source(group), &data).unwrap().unwrap());
    }
    let target = ResourceId::new(Kind::Secret, "ops", "reader-token");
    let links = graph.impact(&target);
    assert_eq!(links.len(), 2);
    assert_eq!(
        links[0].from.to_string(),
        "tools/Job.analytics.example.dev/report"
    );
    assert_eq!(links[0].field, "/spec/credentials/name");
    assert_eq!(links[0].effect, Effect::OnRestart);
}

#[test]
fn rules_distinguish_optional_references_from_malformed_fields() {
    let rule = ReferenceRule::new(
        Kind::ConfigMap,
        TargetNamespace::Source,
        "/spec/configName".into(),
        Effect::Now,
    )
    .unwrap();
    let source = source("reporting.example.dev");
    assert!(
        rule.link(&source, &serde_json::json!({ "spec": {} }))
            .unwrap()
            .is_none()
    );
    assert!(
        rule.link(
            &source,
            &serde_json::json!({ "spec": { "configName": true } })
        )
        .is_err()
    );
    assert!(
        ReferenceRule::new(
            Kind::ConfigMap,
            TargetNamespace::Source,
            "/spec/~2name".into(),
            Effect::Now,
        )
        .is_err()
    );
}
