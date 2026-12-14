//! Fixture replay (profile `fixture`): checked-in model responses keyed by task + input hash.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::canonical::input_hash;
use crate::tasks::{SCHEMA_VERSION, task_spec, validate_output};
use crate::{ModelError, ModelPort, ModelRequest, ModelResponse, PROFILE_FIXTURE};

fn default_schema_version() -> String {
    SCHEMA_VERSION.to_string()
}

/// One replay file (`fixtures/model-replay/<release>/*.json`). Only `task`, `input_hash`,
/// `output` and `model_id` are needed for replay; the rest is provenance for reviewers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayEntry {
    pub task: String,
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
    pub input_hash: String,
    pub output: Value,
    pub model_id: Option<String>,
    /// The request input; when present the loader re-checks `input_hash` against it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recorded_at: Option<String>,
}

#[derive(Debug, Default)]
pub struct FixtureReplay {
    dir: Option<PathBuf>,
    entries: HashMap<(String, String), ReplayEntry>,
}

impl FixtureReplay {
    /// Load every `*.json` in `dir` (each file holds one entry or an array of entries).
    /// Fails on unreadable files, hash mismatches, schema-invalid outputs or conflicting keys.
    pub fn load(dir: impl AsRef<Path>) -> anyhow::Result<Self> {
        let dir = dir.as_ref();
        let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
            .with_context(|| format!("reading replay dir {}", dir.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        paths.sort();
        let mut entries = Vec::new();
        for path in paths {
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            let value: Value = serde_json::from_str(&text)
                .with_context(|| format!("parsing {}", path.display()))?;
            let items = match value {
                Value::Array(items) => items,
                single => vec![single],
            };
            for item in items {
                let entry: ReplayEntry = serde_json::from_value(item)
                    .with_context(|| format!("replay entry in {}", path.display()))?;
                entries.push((path.clone(), entry));
            }
        }
        let mut replay = Self {
            dir: Some(dir.to_path_buf()),
            entries: HashMap::new(),
        };
        for (path, entry) in entries {
            replay
                .insert(entry)
                .with_context(|| format!("replay entry in {}", path.display()))?;
        }
        tracing::info!(dir = %dir.display(), entries = replay.len(), "model replay loaded");
        Ok(replay)
    }

    /// Build from in-memory entries (tests).
    pub fn from_entries(entries: impl IntoIterator<Item = ReplayEntry>) -> anyhow::Result<Self> {
        let mut replay = Self::default();
        for entry in entries {
            replay.insert(entry)?;
        }
        Ok(replay)
    }

    fn insert(&mut self, entry: ReplayEntry) -> anyhow::Result<()> {
        task_spec(&entry.task, &entry.schema_version)?;
        if let Some(input) = &entry.input {
            let actual = input_hash(&entry.task, &entry.schema_version, input);
            if actual != entry.input_hash {
                bail!(
                    "input_hash {} does not match input (expected {actual})",
                    entry.input_hash
                );
            }
        }
        validate_output(&entry.task, &entry.schema_version, &entry.output)?;
        let key = (entry.task.clone(), entry.input_hash.clone());
        if let Some(existing) = self.entries.get(&key)
            && existing.output != entry.output
        {
            bail!("conflicting replay outputs for {} {}", key.0, key.1);
        }
        self.entries.insert(key, entry);
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// Entry that `req` would replay, if any.
    pub fn lookup(&self, req: &ModelRequest) -> Option<&ReplayEntry> {
        let hash = input_hash(&req.task, &req.schema_version, &req.input);
        self.entries.get(&(req.task.clone(), hash))
    }
}

#[async_trait::async_trait]
impl ModelPort for FixtureReplay {
    fn profile(&self) -> &str {
        PROFILE_FIXTURE
    }

    async fn call(&self, req: ModelRequest) -> Result<ModelResponse, ModelError> {
        task_spec(&req.task, &req.schema_version)?;
        let entry = self
            .lookup(&req)
            .ok_or_else(|| ModelError::Unavailable("no replay".into()))?;
        validate_output(&entry.task, &entry.schema_version, &entry.output)?;
        Ok(ModelResponse {
            output: entry.output.clone(),
            model_id: entry.model_id.clone(),
            latency_ms: 0,
        })
    }
}

/// Provenance recorded alongside a live response.
#[derive(Debug, Clone, Default)]
pub struct RecordMeta {
    pub provider: Option<String>,
    pub codex_version: Option<String>,
    pub prompt_digest: Option<String>,
}

/// Record mode: write `resp` for `req` as a replay entry in `dir`, named
/// `<task>-<first 16 hex of input_hash>.json`. Validates the output first. Returns the path.
pub fn record_entry(
    dir: impl AsRef<Path>,
    req: &ModelRequest,
    resp: &ModelResponse,
    meta: RecordMeta,
) -> anyhow::Result<PathBuf> {
    validate_output(&req.task, &req.schema_version, &resp.output)?;
    let hash = input_hash(&req.task, &req.schema_version, &req.input);
    let entry = ReplayEntry {
        task: req.task.clone(),
        schema_version: req.schema_version.clone(),
        input_hash: hash.clone(),
        output: resp.output.clone(),
        model_id: resp.model_id.clone(),
        input: Some(req.input.clone()),
        provider: meta.provider,
        codex_version: meta.codex_version,
        prompt_digest: meta.prompt_digest,
        latency_ms: Some(resp.latency_ms),
        recorded_at: Some(rfc3339_now()),
    };
    let dir = dir.as_ref();
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{}-{}.json", req.task, &hash[..16]));
    let mut text = serde_json::to_string_pretty(&entry)?;
    text.push('\n');
    std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}

/// Current UTC time as `YYYY-MM-DDTHH:MM:SSZ` (no chrono dependency in this crate).
pub fn rfc3339_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    rfc3339_from_unix(secs as i64)
}

fn rfc3339_from_unix(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Duration;

    fn req(input: Value) -> ModelRequest {
        ModelRequest {
            task: "explain_clause".into(),
            schema_version: "v1".into(),
            input,
            evidence_ids: vec!["cl-1".into()],
            timeout: Duration::from_secs(1),
        }
    }

    fn resp() -> ModelResponse {
        ModelResponse {
            output: json!({"status": "supported", "clause_ids": ["cl-1"], "explanation": "Before 18:00."}),
            model_id: Some("gpt-test".into()),
            latency_ms: 1234,
        }
    }

    #[test]
    fn unix_to_rfc3339() {
        assert_eq!(rfc3339_from_unix(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339_from_unix(1_797_174_000), "2026-12-13T15:00:00Z");
        assert_eq!(rfc3339_from_unix(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[tokio::test]
    async fn record_then_replay_hit_and_miss() {
        let dir = tempfile::tempdir().unwrap();
        let r = req(json!({"question": "q", "n": 1}));
        let path = record_entry(dir.path(), &r, &resp(), RecordMeta::default()).unwrap();
        assert!(
            path.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("explain_clause-")
        );

        let replay = FixtureReplay::load(dir.path()).unwrap();
        assert_eq!(replay.len(), 1);
        assert_eq!(replay.profile(), "fixture");
        // Same input with different key order and evidence ids still hits.
        let mut same = req(serde_json::from_str(r#"{"n":1,"question":"q"}"#).unwrap());
        same.evidence_ids.clear();
        let got = replay.call(same).await.unwrap();
        assert_eq!(got.output, resp().output);
        assert_eq!(got.model_id.as_deref(), Some("gpt-test"));

        let miss = replay
            .call(req(json!({"question": "other"})))
            .await
            .unwrap_err();
        assert!(
            matches!(miss, ModelError::Unavailable(ref m) if m == "no replay"),
            "{miss}"
        );
        let mut wrong_version = r.clone();
        wrong_version.schema_version = "v9".into();
        assert!(matches!(
            replay.call(wrong_version).await,
            Err(ModelError::Unavailable(_))
        ));
    }

    #[test]
    fn load_rejects_tampered_entries() {
        let dir = tempfile::tempdir().unwrap();
        let r = req(json!({"question": "q"}));
        let path = record_entry(dir.path(), &r, &resp(), RecordMeta::default()).unwrap();
        let mut entry: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();

        entry["input"]["question"] = json!("changed");
        std::fs::write(&path, entry.to_string()).unwrap();
        let err = FixtureReplay::load(dir.path()).unwrap_err();
        assert!(format!("{err:#}").contains("does not match"), "{err:#}");

        entry["input"]["question"] = json!("q");
        entry["output"]["status"] = json!("maybe");
        std::fs::write(&path, entry.to_string()).unwrap();
        assert!(FixtureReplay::load(dir.path()).is_err());
    }

    #[test]
    fn record_refuses_invalid_output() {
        let dir = tempfile::tempdir().unwrap();
        let mut bad = resp();
        bad.output = json!({"status": "supported"});
        assert!(record_entry(dir.path(), &req(json!({})), &bad, RecordMeta::default()).is_err());
    }

    #[test]
    fn missing_dir_is_an_error() {
        assert!(FixtureReplay::load("/nonexistent/replay/dir").is_err());
    }
}
