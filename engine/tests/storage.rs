use deletesense_engine::{Effect, Kind, ResourceId, storage, workload};
use k8s_openapi::api::{
    apps::v1::StatefulSet,
    core::v1::{PersistentVolume, PersistentVolumeClaim, Pod},
};

#[derive(serde::Deserialize)]
struct Fixture {
    pod: Pod,
    stateful_set: StatefulSet,
    claim: PersistentVolumeClaim,
    volume: PersistentVolume,
}

#[test]
fn finds_workload_storage_and_priority_references() {
    let fixture: Fixture = serde_saphyr::from_str(include_str!("fixtures/storage.yaml")).unwrap();
    let links = workload::pod(&fixture.pod);
    for (kind, namespace, name, field, effect) in [
        (
            Kind::PersistentVolumeClaim,
            "shop",
            "catalog",
            "spec.volumes[0].persistentVolumeClaim.claimName",
            Effect::OnRestart,
        ),
        (
            Kind::StorageClass,
            "",
            "fast",
            "spec.volumes[1].ephemeral.volumeClaimTemplate.spec.storageClassName",
            Effect::Degraded,
        ),
        (
            Kind::Secret,
            "shop",
            "mount-token",
            "spec.volumes[2].csi.nodePublishSecretRef.name",
            Effect::OnRestart,
        ),
        (
            Kind::PriorityClass,
            "",
            "storefront",
            "spec.priorityClassName",
            Effect::OnRestart,
        ),
    ] {
        let to = ResourceId::new(kind, namespace, name);
        assert!(
            links
                .iter()
                .any(|link| link.to == to && link.field == field && link.effect == effect)
        );
    }
    let links = workload::stateful_set(&fixture.stateful_set);
    assert!(links.iter().any(
        |link| link.to == ResourceId::new(Kind::StorageClass, "", "fast")
            && link.field == "spec.volumeClaimTemplates[0].spec.storageClassName"
            && link.from == ResourceId::new(Kind::StatefulSet, "shop", "store")
    ));
}

#[test]
fn preserves_volume_binding_scope_and_the_explicit_no_class_value() {
    let mut fixture: Fixture =
        serde_saphyr::from_str(include_str!("fixtures/storage.yaml")).unwrap();
    let claim = storage::persistent_volume_claim(&fixture.claim);
    let volume = storage::persistent_volume(&fixture.volume);
    assert_eq!(
        claim[0].to,
        ResourceId::new(Kind::PersistentVolume, "", "volume-01")
    );
    assert_eq!(claim[0].field, "spec.volumeName");
    assert_eq!(volume[0].to, claim[0].from);
    assert_eq!(volume[0].field, "spec.claimRef.name");
    assert_eq!(claim[1].to, ResourceId::new(Kind::StorageClass, "", "fast"));
    assert_eq!(volume[1].to, claim[1].to);

    fixture.claim.spec.as_mut().unwrap().storage_class_name = Some(String::new());
    assert_eq!(
        storage::persistent_volume_claim(&fixture.claim).as_slice(),
        &claim[..1]
    );
}
