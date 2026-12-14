use deletesense_engine::{DependencyGraph, Effect, Kind, Link, ResourceId};

fn link(from: Kind, to: Kind, field: &str, effect: Effect) -> Link {
    Link {
        from: ResourceId::new(from, "checkout", "shared"),
        to: ResourceId::new(to, "checkout", "shared"),
        field: field.into(),
        effect,
    }
}

#[test]
fn traces_incoming_references_with_their_individual_effects() {
    let upstream = link(
        Kind::Ingress,
        Kind::Service,
        "spec.defaultBackend.service.name",
        Effect::Now,
    );
    let direct = link(Kind::Service, Kind::Pod, "spec.selector", Effect::Degraded);
    let other = link(
        Kind::Pod,
        Kind::Secret,
        "spec.volumes[0].secret.secretName",
        Effect::OnRestart,
    );
    let mut graph = DependencyGraph::default();
    for reference in [&upstream, &direct, &other] {
        graph.add_link(reference.clone());
    }

    assert_eq!(graph.impact(&direct.to), vec![&upstream, &direct]);
    let impact = graph.impact_summary(&direct.to);
    assert_eq!(impact.count, 2);
    assert!(!impact.disruptive_direct_reference);
    assert!(
        graph
            .impact(&ResourceId::new(Kind::Pod, "other", "shared"))
            .is_empty()
    );
}

#[test]
fn preserves_each_field_once_when_references_form_a_cycle() {
    let root = link(
        Kind::Pod,
        Kind::Secret,
        "spec.volumes[0].secret.secretName",
        Effect::OnRestart,
    );
    let second = Link {
        field: "spec.volumes[1].secret.secretName".into(),
        ..root.clone()
    };
    let cycle = link(Kind::Secret, Kind::Pod, "syntheticCycle", Effect::Degraded);
    let mut graph = DependencyGraph::default();
    for reference in [&second, &cycle, &root, &root] {
        graph.add_link(reference.clone());
    }

    assert_eq!(graph.impact(&root.to), vec![&root, &second]);
    let impact = graph.impact_summary(&root.to);
    assert_eq!(impact.count, 2);
    assert!(impact.disruptive_direct_reference);
}
