use serde_json::Value;

use crate::{Effect, Kind, Link, ResourceId};

pub enum TargetNamespace {
    Cluster,
    Source,
    Field(String),
}

pub struct ReferenceRule {
    target: Kind,
    namespace: TargetNamespace,
    name_path: String,
    effect: Effect,
}

impl ReferenceRule {
    pub fn new(
        target: Kind,
        namespace: TargetNamespace,
        name_path: String,
        effect: Effect,
    ) -> Result<Self, &'static str> {
        if !valid_pointer(&name_path) {
            return Err("namePath must be a non-empty JSON Pointer");
        }
        if let TargetNamespace::Field(path) = &namespace
            && !valid_pointer(path)
        {
            return Err("namespacePath must be a non-empty JSON Pointer");
        }
        Ok(Self {
            target,
            namespace,
            name_path,
            effect,
        })
    }

    pub fn target_kind(&self) -> &Kind {
        &self.target
    }

    pub fn link(&self, source: &ResourceId, data: &Value) -> Result<Option<Link>, &'static str> {
        let Some(name) = text_field(data, &self.name_path)? else {
            return Ok(None);
        };
        let namespace = match &self.namespace {
            TargetNamespace::Cluster => "",
            TargetNamespace::Source if source.namespace.is_empty() => {
                return Err("cluster-scoped source needs namespacePath for a namespaced target");
            }
            TargetNamespace::Source => &source.namespace,
            TargetNamespace::Field(path) => {
                text_field(data, path)?.ok_or("namespacePath is missing for a present reference")?
            }
        };
        Ok(Some(Link {
            from: source.clone(),
            to: ResourceId::new(self.target.clone(), namespace, name),
            field: self.name_path.clone(),
            effect: self.effect,
        }))
    }
}

fn text_field<'a>(data: &'a Value, path: &str) -> Result<Option<&'a str>, &'static str> {
    match data.pointer(path) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) if !value.is_empty() && !value.chars().any(char::is_control) => {
            Ok(Some(value))
        }
        Some(_) => Err("reference field must be a non-empty string without control characters"),
    }
}

fn valid_pointer(path: &str) -> bool {
    path.starts_with('/')
        && !path.chars().any(char::is_control)
        && path
            .split('~')
            .skip(1)
            .all(|token| token.starts_with(['0', '1']))
}
