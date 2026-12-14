use deletesense_engine::{Effect, Kind, ResourceId, workload};
use k8s_openapi::api::{
    apps::v1::{DaemonSet, Deployment, StatefulSet},
    batch::v1::{CronJob, Job},
    core::v1::Pod,
};

#[test]
fn extracts_each_form_of_secret_and_config_map_reference() {
    let pod: Pod = serde_saphyr::from_str(include_str!("fixtures/pod.yaml")).unwrap();
    let actual: Vec<_> = workload::pod(&pod)
        .into_iter()
        .map(|link| {
            assert_eq!(link.from, ResourceId::new(Kind::Pod, "shop", "checkout"));
            assert_eq!(link.to.namespace, "shop");
            (link.to.kind, link.to.name, link.field, link.effect)
        })
        .collect();
    let expected = [
        (
            Kind::ConfigMap,
            "settings",
            "spec.containers[0].env[0].valueFrom.configMapKeyRef.name",
            Effect::OnRestart,
        ),
        (
            Kind::Secret,
            "credentials",
            "spec.containers[0].env[1].valueFrom.secretKeyRef.name",
            Effect::OnRestart,
        ),
        (
            Kind::Secret,
            "bootstrap",
            "spec.initContainers[0].envFrom[0].secretRef.name",
            Effect::OnRestart,
        ),
        (
            Kind::ConfigMap,
            "debug-options",
            "spec.ephemeralContainers[0].envFrom[0].configMapRef.name",
            Effect::Degraded,
        ),
        (
            Kind::Secret,
            "mounted-token",
            "spec.volumes[0].secret.secretName",
            Effect::OnRestart,
        ),
        (
            Kind::ConfigMap,
            "mounted-settings",
            "spec.volumes[1].configMap.name",
            Effect::OnRestart,
        ),
        (
            Kind::Secret,
            "projected-token",
            "spec.volumes[2].projected.sources[0].secret.name",
            Effect::Degraded,
        ),
        (
            Kind::ConfigMap,
            "projected-settings",
            "spec.volumes[2].projected.sources[1].configMap.name",
            Effect::OnRestart,
        ),
        (
            Kind::Secret,
            "registry-credentials",
            "spec.imagePullSecrets[0].name",
            Effect::OnRestart,
        ),
        (
            Kind::ServiceAccount,
            "default",
            "spec.serviceAccountName",
            Effect::OnRestart,
        ),
    ];
    assert_eq!(
        actual,
        expected.map(|(kind, name, path, effect)| (kind, name.to_owned(), path.to_owned(), effect))
    );
}

#[derive(serde::Deserialize)]
struct Templates {
    deployment: Deployment,
    daemon_set: DaemonSet,
    stateful_set: StatefulSet,
    job: Job,
    cron_job: CronJob,
}

#[test]
fn uses_the_controller_identity_and_real_template_field_path() {
    let objects: Templates =
        serde_saphyr::from_str(include_str!("fixtures/templates.yaml")).unwrap();
    for (kind, prefix, links) in [
        (
            Kind::Deployment,
            "spec.template",
            workload::deployment(&objects.deployment),
        ),
        (
            Kind::DaemonSet,
            "spec.template",
            workload::daemon_set(&objects.daemon_set),
        ),
        (
            Kind::StatefulSet,
            "spec.template",
            workload::stateful_set(&objects.stateful_set),
        ),
        (Kind::Job, "spec.template", workload::job(&objects.job)),
        (
            Kind::CronJob,
            "spec.jobTemplate.spec.template",
            workload::cron_job(&objects.cron_job),
        ),
    ] {
        assert_eq!(links.len(), 2);
        let link = &links[0];
        assert_eq!(link.from, ResourceId::new(kind, "shop", "checkout"));
        assert_eq!(
            link.to,
            ResourceId::new(Kind::Secret, "shop", "credentials")
        );
        assert_eq!(
            link.field,
            format!("{prefix}.spec.containers[0].envFrom[0].secretRef.name")
        );
    }
}
