use deletesense_engine::{Effect, Kind, Link, ResourceId, access, network, workload};
use k8s_openapi::ListableResource;
use kubewarden_policy_sdk::{self as kubewarden, response::ValidationResponse};
use serde::{Deserialize, de::DeserializeOwned};
use wapc_guest::CallResult;

use crate::{Invocation, TargetKind};

pub(super) trait Reader {
    fn list<K: ListableResource + DeserializeOwned + Clone>(
        &self,
        namespace: &str,
    ) -> Result<Vec<K>, ()>;
    fn namespace_active(&self, namespace: &str) -> Result<bool, ()>;
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DeleteRequest {
    operation: Option<String>,
    namespace: Option<String>,
    name: Option<String>,
    kind: Option<GroupKind>,
    sub_resource: Option<String>,
    dry_run: Option<bool>,
    user_info: Option<UserInfo>,
}

#[derive(Deserialize)]
struct GroupKind {
    #[serde(default)]
    group: String,
    kind: String,
}

#[derive(Deserialize)]
struct UserInfo {
    username: String,
}

impl DeleteRequest {
    fn target(&self, configured: &[TargetKind]) -> Option<ResourceId> {
        if self.operation.as_deref() != Some("DELETE")
            || self
                .sub_resource
                .as_ref()
                .is_some_and(|name| !name.is_empty())
            || self.dry_run.unwrap_or_default()
        {
            return None;
        }
        let user = self.user_info.as_ref()?.username.as_str();
        if matches!(
            user,
            "" | "system:kube-controller-manager"
                | "system:serviceaccount:kube-system:namespace-controller"
                | "system:serviceaccount:kube-system:generic-garbage-collector"
        ) {
            return None;
        }
        let gvk = self.kind.as_ref()?;
        let (selected, kind) = match (gvk.group.as_str(), gvk.kind.as_str()) {
            ("", "Secret") => (TargetKind::Secret, Kind::Secret),
            ("", "ConfigMap") => (TargetKind::ConfigMap, Kind::ConfigMap),
            ("", "Service") => (TargetKind::Service, Kind::Service),
            _ => return None,
        };
        let namespace = self
            .namespace
            .as_deref()
            .filter(|namespace| !namespace.is_empty())?;
        let name = self.name.as_deref().filter(|name| !name.is_empty())?;
        configured
            .contains(&selected)
            .then(|| ResourceId::new(kind, namespace, name))
    }
}

pub(super) fn check(invocation: Invocation, reader: &impl Reader) -> CallResult {
    let Some(target) = invocation.request.target(&invocation.settings.targets) else {
        return kubewarden::accept_request();
    };
    let Ok(links) = direct_links(reader, &target) else {
        return unknown();
    };
    let mut count = 0;
    let mut disruptive = false;
    for link in links.into_iter().filter(|link| link.to == target) {
        count += 1;
        disruptive |= matches!(link.effect, Effect::Now | Effect::OnRestart);
    }
    if disruptive {
        match reader.namespace_active(&target.namespace) {
            Ok(true) => kubewarden::reject_request(
                Some(format!(
                    "DeleteSense found {count} direct references to this resource."
                )),
                Some(403),
                None,
                None,
            ),
            Ok(false) => kubewarden::accept_request(),
            Err(()) => unknown(),
        }
    } else if count > 0 {
        warn("DeleteSense found direct references with degraded effects.")
    } else {
        kubewarden::accept_request()
    }
}

fn direct_links(reader: &impl Reader, target: &ResourceId) -> Result<Vec<Link>, ()> {
    let namespace = &target.namespace;
    if target.kind == Kind::Service {
        return read(reader, namespace, network::ingress);
    }
    let mut links = read(reader, namespace, workload::pod)?;
    links.extend(read(reader, namespace, workload::deployment)?);
    links.extend(read(reader, namespace, workload::stateful_set)?);
    links.extend(read(reader, namespace, workload::daemon_set)?);
    links.extend(read(reader, namespace, workload::job)?);
    links.extend(read(reader, namespace, workload::cron_job)?);
    if target.kind == Kind::Secret {
        links.extend(read(reader, namespace, access::service_account)?);
    }
    Ok(links)
}

fn read<K: ListableResource + DeserializeOwned + Clone>(
    reader: &impl Reader,
    namespace: &str,
    extract: fn(&K) -> Vec<Link>,
) -> Result<Vec<Link>, ()> {
    Ok(reader.list(namespace)?.iter().flat_map(extract).collect())
}

fn unknown() -> CallResult {
    warn("DeleteSense could not read all required resources. Deletion impact is unknown.")
}

fn warn(message: &str) -> CallResult {
    Ok(serde_json::to_vec(&ValidationResponse {
        accepted: true,
        message: None,
        code: None,
        mutated_object: None,
        audit_annotations: None,
        warnings: Some(vec![message.into()]),
    })?)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    struct FixtureReader {
        denied: Option<&'static str>,
        active: bool,
    }

    impl Reader for FixtureReader {
        fn list<K: ListableResource + DeserializeOwned + Clone>(
            &self,
            namespace: &str,
        ) -> Result<Vec<K>, ()> {
            assert_eq!(namespace, "shop");
            assert_ne!(K::KIND, "Secret");
            if self.denied == Some(K::KIND) {
                return Err(());
            }
            let objects = match K::KIND {
                "Pod" => json!([{ "metadata": {"namespace":"shop", "name":"reader"}, "spec": {
                    "containers": [{"name":"app", "envFrom":[{"secretRef":{"name":"token"}}]}]
                }}]),
                "Ingress" => json!([{ "metadata": {"namespace":"shop", "name":"front"}, "spec": {
                    "defaultBackend": {"service": {"name":"checkout", "port":{"number":80}}}
                }}]),
                _ => json!([]),
            };
            serde_json::from_value(objects).map_err(|_| ())
        }

        fn namespace_active(&self, namespace: &str) -> Result<bool, ()> {
            assert_eq!(namespace, "shop");
            Ok(self.active)
        }
    }

    fn evaluate(kind: &str, name: &str, reader: FixtureReader) -> Value {
        let payload = json!({"request": {
            "operation": "DELETE", "namespace": "shop", "name": name, "kind": {"kind":kind},
            "userInfo": {"username":"operator"}
        }});
        let response =
            crate::validate_with(&serde_json::to_vec(&payload).unwrap(), &reader).unwrap();
        serde_json::from_slice(&response).unwrap()
    }

    #[test]
    fn blocks_direct_workload_and_ingress_dependencies() {
        for (kind, name) in [("Secret", "token"), ("Service", "checkout")] {
            let response = evaluate(
                kind,
                name,
                FixtureReader {
                    denied: None,
                    active: true,
                },
            );
            assert_eq!(response["accepted"], false);
            assert_eq!(response["code"], 403);
        }
    }

    #[test]
    fn denied_reads_are_unknown_and_terminating_namespaces_are_allowed() {
        let response = evaluate(
            "Secret",
            "token",
            FixtureReader {
                denied: Some("Deployment"),
                active: true,
            },
        );
        assert_eq!(response["accepted"], true);
        assert!(
            response["warnings"][0]
                .as_str()
                .unwrap()
                .contains("unknown")
        );
        let response = evaluate(
            "Secret",
            "token",
            FixtureReader {
                denied: None,
                active: false,
            },
        );
        assert_eq!(response["accepted"], true);
        let response = evaluate(
            "ConfigMap",
            "other",
            FixtureReader {
                denied: None,
                active: true,
            },
        );
        assert_eq!(response["accepted"], true);
        assert!(response["warnings"].is_null());
    }
}
