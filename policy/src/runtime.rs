use k8s_openapi::ListableResource;
use serde::de::DeserializeOwned;

use crate::references::Reader;

pub(super) struct RuntimeReader;

#[cfg(target_arch = "wasm32")]
impl Reader for RuntimeReader {
    fn list<K: ListableResource + DeserializeOwned + Clone>(
        &self,
        namespace: &str,
    ) -> Result<Vec<K>, ()> {
        let response: k8s_openapi::List<K> = context(
            "list_resources_by_namespace",
            serde_json::json!({
                "api_version": K::API_VERSION,
                "kind": K::KIND,
                "namespace": namespace,
                "label_selector": null,
                "field_selector": null,
                "field_masks": ["imagePullSecrets", "metadata.name", "metadata.namespace", "spec"],
            }),
        )?;
        if response
            .metadata
            .continue_
            .is_some_and(|cursor| !cursor.is_empty())
        {
            return Err(());
        }
        Ok(response.items)
    }

    fn namespace_active(&self, name: &str) -> Result<bool, ()> {
        let namespace: k8s_openapi::api::core::v1::Namespace = context(
            "get_resource",
            serde_json::json!({
                "api_version": "v1",
                "kind": "Namespace",
                "name": name,
                "namespace": null,
                "disable_cache": true,
                "field_masks": ["metadata.deletionTimestamp", "status.phase"],
            }),
        )?;
        Ok(namespace.metadata.deletion_timestamp.is_none()
            && namespace.status.and_then(|status| status.phase).as_deref() == Some("Active"))
    }
}

#[cfg(target_arch = "wasm32")]
fn context<T: DeserializeOwned>(operation: &str, request: serde_json::Value) -> Result<T, ()> {
    let payload = serde_json::to_vec(&request).map_err(|_| ())?;
    let response =
        wapc_guest::host_call("kubewarden", "kubernetes", operation, &payload).map_err(|_| ())?;
    serde_json::from_slice(&response).map_err(|_| ())
}

#[cfg(not(target_arch = "wasm32"))]
impl Reader for RuntimeReader {
    fn list<K: ListableResource + DeserializeOwned + Clone>(
        &self,
        _namespace: &str,
    ) -> Result<Vec<K>, ()> {
        Err(())
    }

    fn namespace_active(&self, _namespace: &str) -> Result<bool, ()> {
        Err(())
    }
}
