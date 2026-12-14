use kubewarden_policy_sdk as kubewarden;
use serde::Deserialize;
use wapc_guest::CallResult;

mod references;
mod runtime;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
enum TargetKind {
    Secret,
    ConfigMap,
    Service,
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    targets: Vec<TargetKind>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            targets: vec![
                TargetKind::Secret,
                TargetKind::ConfigMap,
                TargetKind::Service,
            ],
        }
    }
}

impl Settings {
    fn check(&self) -> Result<(), &'static str> {
        if self.targets.is_empty() {
            Err("targets must include at least one resource kind")
        } else {
            Ok(())
        }
    }
}

#[derive(Deserialize)]
struct Invocation {
    #[serde(default)]
    settings: Settings,
    #[serde(default)]
    request: references::DeleteRequest,
}

#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn wapc_init() {
    wapc_guest::register_function("validate", validate);
    wapc_guest::register_function("validate_settings", validate_settings);
    wapc_guest::register_function("protocol_version", kubewarden::protocol_version_guest);
}

pub fn validate_settings(payload: &[u8]) -> CallResult {
    let result = serde_json::from_slice::<Settings>(payload)
        .map_err(|error| error.to_string())
        .and_then(|settings| settings.check().map_err(str::to_owned));
    let response = kubewarden::settings::SettingsValidationResponse {
        valid: result.is_ok(),
        message: result.err(),
    };
    Ok(serde_json::to_vec(&response)?)
}

pub fn validate(payload: &[u8]) -> CallResult {
    validate_with(payload, &runtime::RuntimeReader)
}

fn validate_with(payload: &[u8], reader: &impl references::Reader) -> CallResult {
    let invocation: Invocation = serde_json::from_slice(payload)?;
    invocation.settings.check()?;
    references::check(invocation, reader)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid(bytes: &[u8]) -> bool {
        let value: serde_json::Value =
            serde_json::from_slice(&validate_settings(bytes).unwrap()).unwrap();
        value["valid"].as_bool().unwrap()
    }

    #[test]
    fn settings_accept_default_or_explicit_supported_targets() {
        assert!(valid(b"{}"));
        assert!(valid(br#"{"targets":["ConfigMap","Service"]}"#));
        assert!(!valid(br#"{"targets":[]}"#));
        assert!(!valid(br#"{"targets":["Pod"]}"#));
        assert!(!valid(br#"{"mode":"audit"}"#));
    }

    #[test]
    fn admission_rejects_invalid_settings_at_the_boundary() {
        assert!(validate(br#"{"settings":{"targets":[]},"request":{}}"#).is_err());
        let response: serde_json::Value =
            serde_json::from_slice(&validate(br#"{"request":{}}"#).unwrap()).unwrap();
        assert_eq!(response["accepted"], true);
    }
}
