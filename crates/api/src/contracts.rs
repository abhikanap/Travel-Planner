//! The W01 JSON Schemas (`contracts/schemas/*.schema.json`), embedded at compile time.
//!
//! The API validates request bodies against them; the integration tests validate every
//! response body against them. One registry holds every schema under its `$id`, so the
//! relative `$ref`s between schema files resolve without any file or network access.

use std::collections::HashMap;
use std::sync::OnceLock;

use jsonschema::{Registry, Validator};
use serde_json::Value;

/// `(name, source)` for every schema file; `name` is the file stem without `.schema.json`.
pub const SCHEMA_FILES: &[(&str, &str)] = &[
    (
        "common",
        include_str!("../../../contracts/schemas/common.schema.json"),
    ),
    (
        "error",
        include_str!("../../../contracts/schemas/error.schema.json"),
    ),
    (
        "events-page",
        include_str!("../../../contracts/schemas/events-page.schema.json"),
    ),
    (
        "policy-answer",
        include_str!("../../../contracts/schemas/policy-answer.schema.json"),
    ),
    (
        "policy-question",
        include_str!("../../../contracts/schemas/policy-question.schema.json"),
    ),
    (
        "run-event",
        include_str!("../../../contracts/schemas/run-event.schema.json"),
    ),
    (
        "run-request",
        include_str!("../../../contracts/schemas/run-request.schema.json"),
    ),
    (
        "run-status",
        include_str!("../../../contracts/schemas/run-status.schema.json"),
    ),
    (
        "selection-request",
        include_str!("../../../contracts/schemas/selection-request.schema.json"),
    ),
    (
        "selection-response",
        include_str!("../../../contracts/schemas/selection-response.schema.json"),
    ),
    (
        "trip-brief",
        include_str!("../../../contracts/schemas/trip-brief.schema.json"),
    ),
    (
        "trip-patch",
        include_str!("../../../contracts/schemas/trip-patch.schema.json"),
    ),
    (
        "trip",
        include_str!("../../../contracts/schemas/trip.schema.json"),
    ),
    (
        "variants-result",
        include_str!("../../../contracts/schemas/variants-result.schema.json"),
    ),
];

/// One schema violation: dotted field path (`dates.end`, `party`) or `None` at the root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub field: Option<String>,
    pub message: String,
}

pub struct Contracts {
    validators: HashMap<&'static str, Validator>,
}

fn build() -> Contracts {
    let docs: Vec<(&'static str, Value)> = SCHEMA_FILES
        .iter()
        .map(|(name, src)| {
            let v: Value = serde_json::from_str(src).expect("contract schema is valid JSON");
            (*name, v)
        })
        .collect();
    let mut builder = Registry::new();
    for (_, doc) in &docs {
        let id = doc["$id"]
            .as_str()
            .expect("contract schema has $id")
            .to_string();
        builder = builder
            .add(id, doc.clone())
            .expect("schema $id is a valid URI");
    }
    let registry = builder.prepare().expect("contract schema registry builds");
    let mut validators = HashMap::new();
    for (name, doc) in &docs {
        if *name == "common" {
            continue;
        }
        let v = jsonschema::draft202012::options()
            .with_registry(&registry)
            .should_validate_formats(true)
            .build(doc)
            .unwrap_or_else(|e| panic!("schema {name} compiles: {e}"));
        validators.insert(*name, v);
    }
    Contracts { validators }
}

/// Process-wide compiled schemas (built on first use).
pub fn contracts() -> &'static Contracts {
    static C: OnceLock<Contracts> = OnceLock::new();
    C.get_or_init(build)
}

/// JSON pointer `/dates/end` → dotted `dates.end`; array indexes become `[i]`.
fn dotted(pointer: &str) -> Option<String> {
    if pointer.is_empty() {
        return None;
    }
    let mut out = String::new();
    for seg in pointer.trim_start_matches('/').split('/') {
        let seg = seg.replace("~1", "/").replace("~0", "~");
        if seg.chars().all(|c| c.is_ascii_digit()) && !seg.is_empty() {
            out.push_str(&format!("[{seg}]"));
        } else {
            if !out.is_empty() {
                out.push('.');
            }
            out.push_str(&seg);
        }
    }
    Some(out)
}

impl Contracts {
    /// Every violation of `instance` against schema `name` (empty = valid).
    /// Panics on an unknown schema name (a programming error).
    pub fn violations(&self, name: &str, instance: &Value) -> Vec<Violation> {
        let v = self
            .validators
            .get(name)
            .unwrap_or_else(|| panic!("unknown contract schema {name}"));
        v.iter_errors(instance)
            .map(|e| Violation {
                field: dotted(e.instance_path().as_str()),
                message: e.to_string(),
            })
            .collect()
    }

    pub fn is_valid(&self, name: &str, instance: &Value) -> bool {
        self.validators
            .get(name)
            .is_some_and(|v| v.is_valid(instance))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_schemas_compile_and_examples_check() {
        let c = contracts();
        let ex = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contracts/examples");
        for (dir, want_valid) in [("valid", true), ("invalid", false)] {
            for entry in std::fs::read_dir(ex.join(dir)).unwrap() {
                let p = entry.unwrap().path();
                let stem = p.file_stem().unwrap().to_str().unwrap().to_string();
                let schema = stem.split("__").next().unwrap();
                let doc: Value =
                    serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
                if want_valid {
                    assert!(
                        c.is_valid(schema, &doc),
                        "{stem}: {:?}",
                        c.violations(schema, &doc)
                    );
                }
            }
        }
        // a few invalid examples that JSON Schema alone must reject
        for stem in [
            "run-event__private_field",
            "error__unknown_code",
            "run-status__completed_without_result",
        ] {
            let p = ex.join("invalid").join(format!("{stem}.json"));
            let doc: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            assert!(
                !c.is_valid(stem.split("__").next().unwrap(), &doc),
                "{stem}"
            );
        }
    }

    #[test]
    fn pointer_to_dotted() {
        assert_eq!(dotted(""), None);
        assert_eq!(dotted("/dates/end").as_deref(), Some("dates.end"));
        assert_eq!(
            dotted("/variants/2/cost_lines").as_deref(),
            Some("variants[2].cost_lines")
        );
    }
}
