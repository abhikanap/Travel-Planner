//! A deliberately small JSON Schema validator for the strict structured-output subset used by
//! the task schemas: `type` (string or array of types), `enum`, `properties`, `required`,
//! `additionalProperties: false`, `items`. Unknown keywords (`title`, ...) are ignored.
//! On top of the schema, string and array sizes are capped so a model cannot return
//! unbounded text (strict structured outputs do not reliably enforce `maxLength`).
use serde_json::Value;

/// Maximum characters allowed in any string inside a model output.
pub const MAX_STRING_CHARS: usize = 1200;
/// Maximum items allowed in any array inside a model output.
pub const MAX_ARRAY_ITEMS: usize = 16;

/// Validate `value` against `schema`. Returns the first violation as `path: message`.
pub fn validate(value: &Value, schema: &Value) -> Result<(), String> {
    check(value, schema, "$")
}

fn type_matches(value: &Value, ty: &str) -> bool {
    match ty {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "integer" => value.as_i64().is_some() || value.as_u64().is_some(),
        "number" => value.is_number(),
        _ => false,
    }
}

fn check(value: &Value, schema: &Value, path: &str) -> Result<(), String> {
    if let Some(ty) = schema.get("type") {
        let ok = match ty {
            Value::String(t) => type_matches(value, t),
            Value::Array(ts) => ts
                .iter()
                .filter_map(Value::as_str)
                .any(|t| type_matches(value, t)),
            _ => return Err(format!("{path}: schema has malformed type")),
        };
        if !ok {
            return Err(format!("{path}: expected type {ty}, got {}", kind(value)));
        }
    }
    if let Some(Value::Array(allowed)) = schema.get("enum")
        && !allowed.contains(value)
    {
        return Err(format!("{path}: value {value} not in enum"));
    }
    match value {
        Value::String(s) if s.chars().count() > MAX_STRING_CHARS => {
            return Err(format!(
                "{path}: string longer than {MAX_STRING_CHARS} chars"
            ));
        }
        Value::Array(items) => {
            if items.len() > MAX_ARRAY_ITEMS {
                return Err(format!("{path}: more than {MAX_ARRAY_ITEMS} items"));
            }
            if let Some(item_schema) = schema.get("items") {
                for (i, item) in items.iter().enumerate() {
                    check(item, item_schema, &format!("{path}[{i}]"))?;
                }
            }
        }
        Value::Object(map) => {
            let props = schema.get("properties").and_then(Value::as_object);
            if let Some(Value::Array(required)) = schema.get("required") {
                for key in required.iter().filter_map(Value::as_str) {
                    if !map.contains_key(key) {
                        return Err(format!("{path}: missing required property {key:?}"));
                    }
                }
            }
            let closed = matches!(schema.get("additionalProperties"), Some(Value::Bool(false)));
            for (key, child) in map {
                match props.and_then(|p| p.get(key)) {
                    Some(child_schema) => check(child, child_schema, &format!("{path}.{key}"))?,
                    None if closed => {
                        return Err(format!("{path}: unexpected property {key:?}"));
                    }
                    None => {}
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// Check that a schema meets the OpenAI strict structured-output rules we rely on:
/// every object closes `additionalProperties` and lists all of its properties as required.
pub fn check_strict(schema: &Value) -> Result<(), String> {
    strict_walk(schema, "$")
}

fn strict_walk(schema: &Value, path: &str) -> Result<(), String> {
    let is_object = match schema.get("type") {
        Some(Value::String(t)) => t == "object",
        Some(Value::Array(ts)) => ts.iter().any(|t| t == "object"),
        _ => false,
    };
    if is_object {
        if schema.get("additionalProperties") != Some(&Value::Bool(false)) {
            return Err(format!("{path}: additionalProperties must be false"));
        }
        let props = schema
            .get("properties")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("{path}: object without properties"))?;
        let required: Vec<&str> = schema
            .get("required")
            .and_then(Value::as_array)
            .map(|r| r.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        for (key, child) in props {
            if !required.contains(&key.as_str()) {
                return Err(format!("{path}: property {key:?} not required"));
            }
            strict_walk(child, &format!("{path}.{key}"))?;
        }
    }
    if let Some(items) = schema.get("items") {
        strict_walk(items, &format!("{path}[]"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn schema() -> Value {
        json!({
            "type": "object", "additionalProperties": false, "required": ["a", "b", "c"],
            "properties": {
                "a": {"type": ["string", "null"]},
                "b": {"type": "string", "enum": ["x", "y"]},
                "c": {"type": "array", "items": {"type": "string"}}
            }
        })
    }

    #[test]
    fn accepts_valid() {
        assert!(validate(&json!({"a": null, "b": "x", "c": ["q"]}), &schema()).is_ok());
        assert!(validate(&json!({"a": "s", "b": "y", "c": []}), &schema()).is_ok());
    }

    #[test]
    fn rejects_violations() {
        let s = schema();
        let cases = [
            (json!({"b": "x", "c": []}), "missing required"),
            (json!({"a": 1, "b": "x", "c": []}), "expected type"),
            (json!({"a": null, "b": "z", "c": []}), "not in enum"),
            (json!({"a": null, "b": "x", "c": [1]}), "$.c[0]"),
            (
                json!({"a": null, "b": "x", "c": [], "d": 1}),
                "unexpected property",
            ),
            (json!([1]), "expected type"),
        ];
        for (value, needle) in cases {
            let err = validate(&value, &s).unwrap_err();
            assert!(err.contains(needle), "{err} should contain {needle}");
        }
    }

    #[test]
    fn caps_sizes() {
        let long = "x".repeat(MAX_STRING_CHARS + 1);
        assert!(validate(&json!({"a": long, "b": "x", "c": []}), &schema()).is_err());
        let many: Vec<&str> = vec!["q"; MAX_ARRAY_ITEMS + 1];
        assert!(validate(&json!({"a": null, "b": "x", "c": many}), &schema()).is_err());
    }

    #[test]
    fn strict_check() {
        assert!(check_strict(&schema()).is_ok());
        let open =
            json!({"type": "object", "properties": {"a": {"type": "string"}}, "required": ["a"]});
        assert!(check_strict(&open).is_err());
        let optional = json!({"type": "object", "additionalProperties": false,
            "properties": {"a": {"type": "string"}}, "required": []});
        assert!(check_strict(&optional).is_err());
    }
}
