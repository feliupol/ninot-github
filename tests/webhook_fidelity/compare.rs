//! Structural comparison of a delivered payload with an octokit example.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

pub(crate) fn read_json(path: &Path) -> Value {
    let bytes = std::fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_slice(&bytes).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

pub(crate) struct Index {
    pub(crate) files: BTreeMap<String, Value>,
}

pub(crate) struct At<'a> {
    pub(crate) base: String,
    pub(crate) schema: &'a Value,
}

impl Index {
    pub(crate) fn load(dir: &Path) -> Self {
        let mut files = BTreeMap::new();
        let mut pending = vec![dir.to_owned()];
        while let Some(path) = pending.pop() {
            if path.is_dir() {
                for entry in std::fs::read_dir(&path).unwrap() {
                    pending.push(entry.unwrap().path());
                }
            } else if path.extension().is_some_and(|ext| ext == "json") {
                let rel = path
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                files.insert(rel, read_json(&path));
            }
        }
        Self { files }
    }

    fn allows_null(&self, base: &str, schema: &Value, depth: u8) -> bool {
        if depth > 16 {
            return false;
        }
        if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
            let path = join_ref(base, reference);
            let Some(next) = self.files.get(&path) else {
                return false;
            };
            return self.allows_null(&id_base(next), next, depth + 1);
        }
        if type_names(schema).contains(&"null") {
            return true;
        }
        if schema
            .get("enum")
            .and_then(Value::as_array)
            .is_some_and(|choices| choices.iter().any(Value::is_null))
        {
            return true;
        }
        if let Some(parts) = schema
            .get("oneOf")
            .or_else(|| schema.get("anyOf"))
            .and_then(Value::as_array)
        {
            return parts
                .iter()
                .any(|part| self.allows_null(base, part, depth + 1));
        }
        if let Some(parts) = schema.get("allOf").and_then(Value::as_array) {
            return parts
                .iter()
                .all(|part| self.allows_null(base, part, depth + 1));
        }
        false
    }

    fn properties<'a>(&'a self, base: &str, schema: &'a Value, key: &str, out: &mut Vec<At<'a>>) {
        if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
            let path = join_ref(base, reference);
            let Some(next) = self.files.get(&path) else {
                return;
            };
            self.properties(&id_base(next), next, key, out);
            return;
        }
        if let Some(child) = schema
            .get("properties")
            .and_then(Value::as_object)
            .and_then(|properties| properties.get(key))
        {
            out.push(At {
                base: base.to_owned(),
                schema: child,
            });
        }
        for keyword in ["allOf", "oneOf", "anyOf"] {
            if let Some(parts) = schema.get(keyword).and_then(Value::as_array) {
                for part in parts {
                    self.properties(base, part, key, out);
                }
            }
        }
    }

    /// Whether an object property is required by every schema that can describe it.
    fn requires(&self, ats: &[At<'_>], key: &str) -> bool {
        ats.is_empty()
            || ats
                .iter()
                .all(|at| self.property_is_required(&at.base, at.schema, key, 0))
    }

    /// Resolves references and composition while checking a property's required status.
    fn property_is_required(&self, base: &str, schema: &Value, key: &str, depth: u8) -> bool {
        if depth > 16 {
            return false;
        }
        if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
            let path = join_ref(base, reference);
            let Some(next) = self.files.get(&path) else {
                return false;
            };
            return self.property_is_required(&id_base(next), next, key, depth + 1);
        }
        if schema
            .get("required")
            .and_then(Value::as_array)
            .is_some_and(|required| required.iter().any(|name| name.as_str() == Some(key)))
        {
            return true;
        }
        if let Some(parts) = schema.get("allOf").and_then(Value::as_array) {
            return parts
                .iter()
                .any(|part| self.property_is_required(base, part, key, depth + 1));
        }
        if let Some(parts) = schema
            .get("oneOf")
            .or_else(|| schema.get("anyOf"))
            .and_then(Value::as_array)
        {
            return !parts.is_empty()
                && parts
                    .iter()
                    .all(|part| self.property_is_required(base, part, key, depth + 1));
        }
        false
    }
}

pub(crate) fn id_base(schema: &Value) -> String {
    schema
        .get("$id")
        .and_then(Value::as_str)
        .and_then(|id| id.rsplit_once('/').map(|(dir, _)| dir.to_owned()))
        .unwrap_or_default()
}

fn join_ref(base: &str, reference: &str) -> String {
    let mut parts: Vec<&str> = base.split('/').filter(|part| !part.is_empty()).collect();
    for segment in reference.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn type_names(schema: &Value) -> Vec<&str> {
    match schema.get("type") {
        Some(Value::String(kind)) => vec![kind.as_str()],
        Some(Value::Array(kinds)) => kinds.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn json_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn nullable(index: &Index, ats: &[At<'_>]) -> bool {
    ats.iter()
        .any(|at| index.allows_null(&at.base, at.schema, 0))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn compare(
    event: &str,
    action: &str,
    path: &str,
    example: &Value,
    payload: &Value,
    ats: &[At<'_>],
    index: &Index,
    failures: &mut Vec<String>,
    extras: &mut BTreeSet<String>,
) {
    if crate::tolerated(event, action, path) {
        return;
    }
    if example.is_null() || payload.is_null() {
        if example.is_null() && payload.is_null() {
            return;
        }
        if nullable(index, ats) {
            return;
        }
        failures.push(format!(
            "{event} {action} {path}: example {} is not compatible with payload {}",
            json_kind(example),
            json_kind(payload)
        ));
        return;
    }
    match (example, payload) {
        (Value::Object(want), Value::Object(got)) => {
            for (key, child) in want {
                let child_path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                match got.get(key) {
                    None if crate::tolerated(event, action, &child_path) => {}
                    None if !index.requires(ats, key) => {}
                    None => failures.push(format!(
                        "{event} {action} {child_path}: missing (example is {})",
                        json_kind(child)
                    )),
                    Some(value) => {
                        let mut nested = Vec::new();
                        for at in ats {
                            index.properties(&at.base, at.schema, key, &mut nested);
                        }
                        compare(
                            event,
                            action,
                            &child_path,
                            child,
                            value,
                            &nested,
                            index,
                            failures,
                            extras,
                        );
                    }
                }
            }
            for key in got.keys() {
                if !want.contains_key(key) {
                    let child_path = if path.is_empty() {
                        key.clone()
                    } else {
                        format!("{path}.{key}")
                    };
                    extras.insert(format!("{event} {action} {child_path}"));
                }
            }
        }
        (Value::Array(_), Value::Array(_)) => {}
        _ if json_kind(example) == json_kind(payload) => {}
        _ => failures.push(format!(
            "{event} {action} {path}: example {} is not compatible with payload {}",
            json_kind(example),
            json_kind(payload)
        )),
    }
}
