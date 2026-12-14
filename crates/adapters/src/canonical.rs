//! Canonical JSON (sorted object keys, no insignificant whitespace) and the replay input hash.
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Serialize `value` with object keys sorted bytewise at every level and no whitespace.
/// Independent of serde_json's `preserve_order` feature, so the hash is stable across builds.
pub fn canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write_canonical(value, &mut out);
    out
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, key) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                // Serializing a &str through serde_json gives correct JSON string escaping.
                out.push_str(&serde_json::to_string(key).expect("string serializes"));
                out.push(':');
                write_canonical(&map[*key], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        scalar => out.push_str(&serde_json::to_string(scalar).expect("scalar serializes")),
    }
}

/// Hex SHA-256 of a string.
pub fn sha256_hex(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

/// Replay key: `sha256(canonical_json({task, schema_version, input}))`, lowercase hex.
pub fn input_hash(task: &str, schema_version: &str, input: &Value) -> String {
    let envelope = serde_json::json!({
        "task": task,
        "schema_version": schema_version,
        "input": input,
    });
    sha256_hex(&canonical_json(&envelope))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keys_sorted_recursively_and_compact() {
        let v = json!({"b": 1, "a": {"z": [3, {"y": true, "x": null}], "c": "é\"q"}});
        assert_eq!(
            canonical_json(&v),
            r#"{"a":{"c":"é\"q","z":[3,{"x":null,"y":true}]},"b":1}"#
        );
    }

    #[test]
    fn hash_ignores_key_order_but_not_array_order() {
        let a: Value = serde_json::from_str(r#"{"p":1,"q":[1,2]}"#).unwrap();
        let b: Value = serde_json::from_str(r#"{"q":[1,2],"p":1}"#).unwrap();
        let c: Value = serde_json::from_str(r#"{"q":[2,1],"p":1}"#).unwrap();
        assert_eq!(input_hash("t", "v1", &a), input_hash("t", "v1", &b));
        assert_ne!(input_hash("t", "v1", &a), input_hash("t", "v1", &c));
        assert_ne!(input_hash("t", "v1", &a), input_hash("t", "v2", &a));
        assert_ne!(input_hash("t", "v1", &a), input_hash("u", "v1", &a));
    }

    #[test]
    fn hash_is_sha256_of_canonical_envelope() {
        let input = json!({"k": "v"});
        let expected = sha256_hex(r#"{"input":{"k":"v"},"schema_version":"v1","task":"t"}"#);
        assert_eq!(input_hash("t", "v1", &input), expected);
        assert_eq!(expected.len(), 64);
    }
}
