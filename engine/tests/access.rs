use deletesense_engine::{Effect, Kind, ResourceId, access};
use k8s_openapi::api::{
    core::v1::ServiceAccount,
    rbac::v1::{ClusterRoleBinding, RoleBinding},
};

#[derive(serde::Deserialize)]
struct Fixture {
    account: ServiceAccount,
    local: RoleBinding,
    global: ClusterRoleBinding,
}

#[test]
fn follows_service_account_image_pull_secrets() {
    let fixture: Fixture = serde_saphyr::from_str(include_str!("fixtures/access.yaml")).unwrap();
    let links = access::service_account(&fixture.account);
    let [link] = links.as_slice() else {
        panic!("expected one image pull reference")
    };
    assert_eq!(
        link.from,
        ResourceId::new(Kind::ServiceAccount, "shop", "builder")
    );
    assert_eq!(link.to, ResourceId::new(Kind::Secret, "shop", "registry"));
    assert_eq!(link.field, "imagePullSecrets[0].name");
    assert_eq!(link.effect, Effect::OnRestart);
}

#[test]
fn respects_role_scope_and_service_account_subject_namespaces() {
    let fixture: Fixture = serde_saphyr::from_str(include_str!("fixtures/access.yaml")).unwrap();
    let local = access::role_binding(&fixture.local);
    assert_eq!(local.len(), 3);
    assert_eq!(local[0].to, ResourceId::new(Kind::Role, "shop", "reader"));
    assert_eq!(local[0].field, "roleRef.name");
    assert_eq!(
        local[1].to,
        ResourceId::new(Kind::ServiceAccount, "shop", "builder")
    );
    assert_eq!(
        local[2].to,
        ResourceId::new(Kind::ServiceAccount, "tools", "auditor")
    );
    assert_eq!(local[2].field, "subjects[1].name");

    let global = access::cluster_role_binding(&fixture.global);
    assert_eq!(global.len(), 2);
    assert_eq!(global[0].from.to_string(), "ClusterRoleBinding/observers");
    assert_eq!(
        global[0].to,
        ResourceId::new(Kind::ClusterRole, "", "observer")
    );
    assert_eq!(global[1].to, local[2].to);
    assert!(
        local
            .iter()
            .chain(&global)
            .all(|link| link.effect == Effect::Now)
    );
}
