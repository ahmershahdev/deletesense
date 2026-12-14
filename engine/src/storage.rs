use k8s_openapi::api::core::v1::{PersistentVolume, PersistentVolumeClaim, Volume};

use crate::{Effect, Kind, Link, ResourceId, workload::resource_id};

pub fn persistent_volume_claim(claim: &PersistentVolumeClaim) -> Vec<Link> {
    let (Some(from), Some(spec)) = (
        resource_id(Kind::PersistentVolumeClaim, &claim.metadata),
        &claim.spec,
    ) else {
        return Vec::new();
    };
    let mut links = Vec::new();
    if let Some(name) = spec.volume_name.as_deref().filter(|name| !name.is_empty()) {
        links.push(Link {
            from: from.clone(),
            to: ResourceId::new(Kind::PersistentVolume, "", name),
            field: "spec.volumeName".into(),
            effect: Effect::Degraded,
        });
    }
    links.extend(class_link(
        &from,
        spec.storage_class_name.as_deref(),
        "spec.storageClassName".into(),
    ));
    links
}

pub fn persistent_volume(volume: &PersistentVolume) -> Vec<Link> {
    let (Some(name), Some(spec)) = (
        volume
            .metadata
            .name
            .as_deref()
            .filter(|name| !name.is_empty()),
        &volume.spec,
    ) else {
        return Vec::new();
    };
    let from = ResourceId::new(Kind::PersistentVolume, "", name);
    let mut links = Vec::new();
    if let Some(claim) = &spec.claim_ref
        && let Some(name) = claim.name.as_deref().filter(|name| !name.is_empty())
        && let Some(namespace) = claim.namespace.as_deref().filter(|name| !name.is_empty())
    {
        links.push(Link {
            from: from.clone(),
            to: ResourceId::new(Kind::PersistentVolumeClaim, namespace, name),
            field: "spec.claimRef.name".into(),
            effect: Effect::Degraded,
        });
    }
    links.extend(class_link(
        &from,
        spec.storage_class_name.as_deref(),
        "spec.storageClassName".into(),
    ));
    links
}

pub(crate) fn pod_volume(from: &ResourceId, volume: &Volume, path: &str) -> Vec<Link> {
    let mut links = Vec::new();
    if let Some(claim) = volume
        .persistent_volume_claim
        .as_ref()
        .filter(|claim| !claim.claim_name.is_empty())
    {
        links.push(Link {
            from: from.clone(),
            to: ResourceId::new(
                Kind::PersistentVolumeClaim,
                &from.namespace,
                &claim.claim_name,
            ),
            field: format!("{path}.persistentVolumeClaim.claimName"),
            effect: Effect::OnRestart,
        });
    }
    if let Some(template) = volume
        .ephemeral
        .as_ref()
        .and_then(|volume| volume.volume_claim_template.as_ref())
    {
        links.extend(class_link(
            from,
            template.spec.storage_class_name.as_deref(),
            format!("{path}.ephemeral.volumeClaimTemplate.spec.storageClassName"),
        ));
    }
    if let Some(secret) = volume
        .csi
        .as_ref()
        .and_then(|volume| volume.node_publish_secret_ref.as_ref())
        .filter(|secret| !secret.name.is_empty())
    {
        links.push(Link {
            from: from.clone(),
            to: ResourceId::new(Kind::Secret, &from.namespace, &secret.name),
            field: format!("{path}.csi.nodePublishSecretRef.name"),
            effect: Effect::OnRestart,
        });
    }
    links
}

pub(crate) fn class_link(from: &ResourceId, name: Option<&str>, field: String) -> Option<Link> {
    let name = name.filter(|name| !name.is_empty())?;
    Some(Link {
        from: from.clone(),
        to: ResourceId::new(Kind::StorageClass, "", name),
        field,
        effect: Effect::Degraded,
    })
}
