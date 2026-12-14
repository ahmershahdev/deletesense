use k8s_openapi::{
    api::{
        apps::v1::{DaemonSet, Deployment, StatefulSet},
        batch::v1::{CronJob, Job},
        core::v1::{EnvFromSource, EnvVar, Pod, PodSpec, Volume},
    },
    apimachinery::pkg::apis::meta::v1::ObjectMeta,
};

use crate::{Effect, Kind, Link, ResourceId, storage};

pub fn pod(object: &Pod) -> Vec<Link> {
    pod_spec(Kind::Pod, &object.metadata, object.spec.as_ref(), "spec")
}

macro_rules! pod_template {
    ($name:ident, $kind:ident) => {
        pub fn $name(object: &$kind) -> Vec<Link> {
            let spec = object.spec.template.spec.as_ref();
            pod_spec(Kind::$kind, &object.metadata, spec, "spec.template.spec")
        }
    };
}

pod_template!(deployment, Deployment);
pod_template!(daemon_set, DaemonSet);

pub fn stateful_set(object: &StatefulSet) -> Vec<Link> {
    let spec = object.spec.template.spec.as_ref();
    let mut links = pod_spec(
        Kind::StatefulSet,
        &object.metadata,
        spec,
        "spec.template.spec",
    );
    if let Some(from) = resource_id(Kind::StatefulSet, &object.metadata) {
        for (index, template) in object
            .spec
            .volume_claim_templates
            .iter()
            .flatten()
            .enumerate()
        {
            if let Some(spec) = &template.spec {
                links.extend(storage::class_link(
                    &from,
                    spec.storage_class_name.as_deref(),
                    format!("spec.volumeClaimTemplates[{index}].spec.storageClassName"),
                ));
            }
        }
    }
    links
}

pub fn job(object: &Job) -> Vec<Link> {
    let spec = object
        .spec
        .as_ref()
        .and_then(|spec| spec.template.spec.as_ref());
    pod_spec(Kind::Job, &object.metadata, spec, "spec.template.spec")
}

pub fn cron_job(object: &CronJob) -> Vec<Link> {
    let spec = object
        .spec
        .job_template
        .spec
        .as_ref()
        .and_then(|spec| spec.template.spec.as_ref());
    pod_spec(
        Kind::CronJob,
        &object.metadata,
        spec,
        "spec.jobTemplate.spec.template.spec",
    )
}

pub(crate) fn resource_id(kind: Kind, metadata: &ObjectMeta) -> Option<ResourceId> {
    let namespace = metadata.namespace.as_deref()?;
    let name = metadata.name.as_deref()?;
    (!namespace.is_empty() && !name.is_empty()).then(|| ResourceId::new(kind, namespace, name))
}

fn pod_spec(kind: Kind, metadata: &ObjectMeta, spec: Option<&PodSpec>, path: &str) -> Vec<Link> {
    let (Some(from), Some(spec)) = (resource_id(kind, metadata), spec) else {
        return Vec::new();
    };
    let mut refs = References {
        from,
        links: Vec::new(),
    };
    for (index, item) in spec.containers.iter().enumerate() {
        refs.environment(
            item.env.as_deref(),
            item.env_from.as_deref(),
            &format!("{path}.containers[{index}]"),
        );
    }
    for (index, item) in spec.init_containers.iter().flatten().enumerate() {
        refs.environment(
            item.env.as_deref(),
            item.env_from.as_deref(),
            &format!("{path}.initContainers[{index}]"),
        );
    }
    for (index, item) in spec.ephemeral_containers.iter().flatten().enumerate() {
        refs.environment(
            item.env.as_deref(),
            item.env_from.as_deref(),
            &format!("{path}.ephemeralContainers[{index}]"),
        );
    }
    for (index, item) in spec.volumes.iter().flatten().enumerate() {
        let field = format!("{path}.volumes[{index}]");
        refs.volume(item, &field);
        refs.links
            .extend(storage::pod_volume(&refs.from, item, &field));
    }
    if let Some(name) = spec
        .priority_class_name
        .as_deref()
        .filter(|name| !name.is_empty())
    {
        refs.links.push(Link {
            from: refs.from.clone(),
            to: ResourceId::new(Kind::PriorityClass, "", name),
            field: format!("{path}.priorityClassName"),
            effect: Effect::OnRestart,
        });
    }
    for (index, item) in spec.image_pull_secrets.iter().flatten().enumerate() {
        refs.add(
            Kind::Secret,
            &item.name,
            None,
            format!("{path}.imagePullSecrets[{index}].name"),
        );
    }
    let (name, field) = match (&spec.service_account_name, &spec.service_account) {
        (Some(name), _) if !name.is_empty() => (name.as_str(), "serviceAccountName"),
        (_, Some(name)) if !name.is_empty() => (name.as_str(), "serviceAccount"),
        _ => ("default", "serviceAccountName"),
    };
    refs.add(Kind::ServiceAccount, name, None, format!("{path}.{field}"));
    refs.links
}

struct References {
    from: ResourceId,
    links: Vec<Link>,
}

impl References {
    fn add(&mut self, kind: Kind, name: &str, optional: Option<bool>, field: String) {
        if name.is_empty() {
            return;
        }
        self.links.push(Link {
            from: self.from.clone(),
            to: ResourceId::new(kind, &self.from.namespace, name),
            field,
            effect: if optional == Some(true) {
                Effect::Degraded
            } else {
                Effect::OnRestart
            },
        });
    }

    fn environment(
        &mut self,
        env: Option<&[EnvVar]>,
        env_from: Option<&[EnvFromSource]>,
        path: &str,
    ) {
        for (index, item) in env.unwrap_or_default().iter().enumerate() {
            let Some(source) = item.value_from.as_ref() else {
                continue;
            };
            if let Some(reference) = source.secret_key_ref.as_ref() {
                self.add(
                    Kind::Secret,
                    &reference.name,
                    reference.optional,
                    format!("{path}.env[{index}].valueFrom.secretKeyRef.name"),
                );
            }
            if let Some(reference) = source.config_map_key_ref.as_ref() {
                self.add(
                    Kind::ConfigMap,
                    &reference.name,
                    reference.optional,
                    format!("{path}.env[{index}].valueFrom.configMapKeyRef.name"),
                );
            }
        }
        for (index, source) in env_from.unwrap_or_default().iter().enumerate() {
            if let Some(reference) = source.secret_ref.as_ref() {
                self.add(
                    Kind::Secret,
                    &reference.name,
                    reference.optional,
                    format!("{path}.envFrom[{index}].secretRef.name"),
                );
            }
            if let Some(reference) = source.config_map_ref.as_ref() {
                self.add(
                    Kind::ConfigMap,
                    &reference.name,
                    reference.optional,
                    format!("{path}.envFrom[{index}].configMapRef.name"),
                );
            }
        }
    }

    fn volume(&mut self, volume: &Volume, path: &str) {
        if let Some(reference) = volume.secret.as_ref()
            && let Some(name) = reference.secret_name.as_deref()
        {
            self.add(
                Kind::Secret,
                name,
                reference.optional,
                format!("{path}.secret.secretName"),
            );
        }
        if let Some(reference) = volume.config_map.as_ref() {
            self.add(
                Kind::ConfigMap,
                &reference.name,
                reference.optional,
                format!("{path}.configMap.name"),
            );
        }
        if let Some(projected) = volume.projected.as_ref() {
            for (index, source) in projected.sources.iter().flatten().enumerate() {
                if let Some(reference) = source.secret.as_ref() {
                    self.add(
                        Kind::Secret,
                        &reference.name,
                        reference.optional,
                        format!("{path}.projected.sources[{index}].secret.name"),
                    );
                }
                if let Some(reference) = source.config_map.as_ref() {
                    self.add(
                        Kind::ConfigMap,
                        &reference.name,
                        reference.optional,
                        format!("{path}.projected.sources[{index}].configMap.name"),
                    );
                }
            }
        }
    }
}
