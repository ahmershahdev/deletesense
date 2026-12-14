use k8s_openapi::api::{
    core::v1::ServiceAccount,
    rbac::v1::{ClusterRoleBinding, RoleBinding, RoleRef, Subject},
};

use crate::{Effect, Kind, Link, ResourceId, workload::resource_id};

pub fn service_account(account: &ServiceAccount) -> Vec<Link> {
    let Some(from) = resource_id(Kind::ServiceAccount, &account.metadata) else {
        return Vec::new();
    };
    account
        .image_pull_secrets
        .iter()
        .flatten()
        .enumerate()
        .filter(|(_, secret)| !secret.name.is_empty())
        .map(|(index, secret)| Link {
            from: from.clone(),
            to: ResourceId::new(Kind::Secret, &from.namespace, &secret.name),
            field: format!("imagePullSecrets[{index}].name"),
            effect: Effect::OnRestart,
        })
        .collect()
}

pub fn role_binding(binding: &RoleBinding) -> Vec<Link> {
    let Some(from) = resource_id(Kind::RoleBinding, &binding.metadata) else {
        return Vec::new();
    };
    binding_links(from, &binding.role_ref, binding.subjects.as_deref())
}

pub fn cluster_role_binding(binding: &ClusterRoleBinding) -> Vec<Link> {
    let Some(name) = binding
        .metadata
        .name
        .as_deref()
        .filter(|name| !name.is_empty())
    else {
        return Vec::new();
    };
    let from = ResourceId::new(Kind::ClusterRoleBinding, "", name);
    binding_links(from, &binding.role_ref, binding.subjects.as_deref())
}

fn binding_links(from: ResourceId, role: &RoleRef, subjects: Option<&[Subject]>) -> Vec<Link> {
    let mut links = Vec::new();
    if let Some(to) = role_id(&from, role) {
        links.push(Link {
            from: from.clone(),
            to,
            field: "roleRef.name".into(),
            effect: Effect::Now,
        });
    }
    for (index, subject) in subjects.unwrap_or_default().iter().enumerate() {
        let namespace = subject
            .namespace
            .as_deref()
            .filter(|value| !value.is_empty())
            .unwrap_or(&from.namespace);
        if subject.kind == "ServiceAccount" && !namespace.is_empty() && !subject.name.is_empty() {
            links.push(Link {
                from: from.clone(),
                to: ResourceId::new(Kind::ServiceAccount, namespace, &subject.name),
                field: format!("subjects[{index}].name"),
                effect: Effect::Now,
            });
        }
    }
    links
}

fn role_id(binding: &ResourceId, role: &RoleRef) -> Option<ResourceId> {
    if role.name.is_empty()
        || role
            .api_group
            .as_deref()
            .is_some_and(|group| group != "rbac.authorization.k8s.io")
    {
        return None;
    }
    match role.kind.as_str() {
        "Role" if binding.kind == Kind::RoleBinding => {
            Some(ResourceId::new(Kind::Role, &binding.namespace, &role.name))
        }
        "ClusterRole" => Some(ResourceId::new(Kind::ClusterRole, "", &role.name)),
        _ => None,
    }
}
