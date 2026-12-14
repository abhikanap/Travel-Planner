//! Fixture seeding (000 §3): verify manifest file hashes, upsert catalog rows by stable IDs in
//! one transaction and record the manifest digest in `registry_release`. Idempotent.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::PgPool;

use crate::error::{StoreError, StoreResult};

/// Tables whose row counts describe the seeded catalog.
pub const SEEDED_TABLES: [&str; 6] =
    ["source_version", "place", "route_leg", "offer", "clause", "registry_release"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SeedReport {
    pub manifest_id: String,
    /// Digest recorded in `registry_release` (the manifest's `digest`, else computed).
    pub digest: String,
    /// Records read per fixture file.
    pub records: BTreeMap<String, usize>,
    /// Row counts of [`SEEDED_TABLES`] after the seed committed.
    pub counts: BTreeMap<String, i64>,
}

fn fixture(msg: impl Into<String>) -> StoreError {
    StoreError::Fixture(msg.into())
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn read_array(dir: &Path, name: &str) -> StoreResult<(Value, usize)> {
    let path = dir.join(name);
    let bytes = std::fs::read(&path).map_err(|e| fixture(format!("{}: {e}", path.display())))?;
    let v: Value = serde_json::from_slice(&bytes)
        .map_err(|e| fixture(format!("{}: invalid JSON: {e}", path.display())))?;
    let n = v
        .as_array()
        .ok_or_else(|| fixture(format!("{name}: expected a JSON array")))?
        .len();
    for (i, rec) in v.as_array().into_iter().flatten().enumerate() {
        if rec.get("id").and_then(Value::as_str).is_none() {
            return Err(fixture(format!("{name}[{i}]: missing string `id`")));
        }
    }
    Ok((v, n))
}

/// Verify every `manifest.files` entry against the file bytes (sha256, hex; optional
/// `sha256:` prefix) and return the digest to record.
fn verify_manifest(dir: &Path, manifest: &Value) -> StoreResult<String> {
    let files = manifest
        .get("files")
        .and_then(Value::as_object)
        .ok_or_else(|| fixture("manifest.json: missing `files` object"))?;
    let mut lines = Vec::new();
    for (name, expected) in files {
        if name.contains("..") || name.starts_with('/') {
            return Err(fixture(format!("manifest.json: unsafe file name {name:?}")));
        }
        let expected = expected
            .as_str()
            .ok_or_else(|| fixture(format!("manifest.json: hash for {name} is not a string")))?;
        let expected = expected.strip_prefix("sha256:").unwrap_or(expected).to_ascii_lowercase();
        let bytes = std::fs::read(dir.join(name))
            .map_err(|e| fixture(format!("{name} (listed in manifest): {e}")))?;
        let actual = sha256_hex(&bytes);
        if actual != expected {
            return Err(fixture(format!(
                "{name}: sha256 {actual} does not match manifest {expected}"
            )));
        }
        lines.push(format!("{name}:{actual}\n"));
    }
    match manifest.get("digest").and_then(Value::as_str) {
        Some(d) if !d.is_empty() => Ok(d.to_string()),
        _ => {
            lines.sort();
            Ok(format!("sha256:{}", sha256_hex(lines.concat().as_bytes())))
        }
    }
}

const UPSERT_SOURCES: &str = r#"
INSERT INTO source_version (id, uri, publisher, captured_at, effective_from, effective_to, rights,
                            content_sha256, locator, raw)
SELECT r->>'id', r->>'uri', r->>'publisher', (r->>'captured_at')::timestamptz,
       (r->>'effective_from')::timestamptz, (r->>'effective_to')::timestamptz,
       COALESCE(r->>'rights', 'project-authored'), r->>'content_sha256', r->>'locator', r
FROM jsonb_array_elements($1::jsonb) AS r
ON CONFLICT (id) DO UPDATE SET
  uri = EXCLUDED.uri, publisher = EXCLUDED.publisher, captured_at = EXCLUDED.captured_at,
  effective_from = EXCLUDED.effective_from, effective_to = EXCLUDED.effective_to,
  rights = EXCLUDED.rights, content_sha256 = EXCLUDED.content_sha256,
  locator = EXCLUDED.locator, raw = EXCLUDED.raw
"#;

const UPSERT_PLACES: &str = r#"
INSERT INTO place (id, name, borough, kind, category, setting, timezone, duration_min, reservation,
                   step_free, lat, lon, source_id, raw)
SELECT r->>'id', r->>'name', r->>'borough', COALESCE(r->>'kind', 'poi'), r->>'category', r->>'setting',
       COALESCE(r->>'timezone', r->>'local_zone', 'America/New_York'),
       (r->>'duration_min')::int, r->>'reservation', (r->>'step_free')::boolean,
       (r->>'lat')::double precision, (r->>'lon')::double precision, r->>'source_id', r
FROM jsonb_array_elements($1::jsonb) AS r
ON CONFLICT (id) DO UPDATE SET
  name = EXCLUDED.name, borough = EXCLUDED.borough, kind = EXCLUDED.kind, category = EXCLUDED.category,
  setting = EXCLUDED.setting, timezone = EXCLUDED.timezone, duration_min = EXCLUDED.duration_min,
  reservation = EXCLUDED.reservation, step_free = EXCLUDED.step_free, lat = EXCLUDED.lat,
  lon = EXCLUDED.lon, source_id = EXCLUDED.source_id, raw = EXCLUDED.raw
"#;

const UPSERT_ROUTES: &str = r#"
INSERT INTO route_leg (id, from_place, to_place, mode, minutes, step_free, available, source_id, raw)
SELECT r->>'id', r->>'from_place', r->>'to_place', r->>'mode', (r->>'minutes')::int,
       (r->>'step_free')::boolean, COALESCE((r->>'available')::boolean, true), r->>'source_id', r
FROM jsonb_array_elements($1::jsonb) AS r
ON CONFLICT (id) DO UPDATE SET
  from_place = EXCLUDED.from_place, to_place = EXCLUDED.to_place, mode = EXCLUDED.mode,
  minutes = EXCLUDED.minutes, step_free = EXCLUDED.step_free, available = EXCLUDED.available,
  source_id = EXCLUDED.source_id, raw = EXCLUDED.raw
"#;

const UPSERT_OFFERS: &str = r#"
INSERT INTO offer (id, version, provider, kind, title, party_total_minor, currency, price_label,
                   checked_at, expires_at, local_zone, supplier_url, included_in_cash,
                   parent_offer_id, terms_version_id, source_id, raw)
SELECT r->>'id', COALESCE((r->>'version')::int, 1), r->>'provider', r->>'kind', r->>'title',
       (r->>'party_total_minor')::bigint, r->>'currency', r->>'price_label',
       (r->>'checked_at')::timestamptz, (r->>'expires_at')::timestamptz,
       COALESCE(r->>'local_zone', 'America/New_York'), r->>'supplier_url',
       COALESCE((r->>'included_in_cash')::boolean, true), r->>'parent_offer_id',
       r->>'terms_version_id', r->>'source_id', r
FROM jsonb_array_elements($1::jsonb) AS r
ON CONFLICT (id, version) DO UPDATE SET
  provider = EXCLUDED.provider, kind = EXCLUDED.kind, title = EXCLUDED.title,
  party_total_minor = EXCLUDED.party_total_minor, currency = EXCLUDED.currency,
  price_label = EXCLUDED.price_label, checked_at = EXCLUDED.checked_at,
  expires_at = EXCLUDED.expires_at, local_zone = EXCLUDED.local_zone,
  supplier_url = EXCLUDED.supplier_url, included_in_cash = EXCLUDED.included_in_cash,
  parent_offer_id = EXCLUDED.parent_offer_id, terms_version_id = EXCLUDED.terms_version_id,
  source_id = EXCLUDED.source_id, raw = EXCLUDED.raw
"#;

const UPSERT_CLAUSES: &str = r#"
INSERT INTO clause (id, offer_id, offer_version, source_version_id, section, text, kind,
                    cutoff_local, cutoff_zone, penalty_before_minor, penalty_after_minor,
                    currency, conflict_group, raw)
SELECT r->>'id', r->>'offer_id', COALESCE((r->>'offer_version')::int, 1),
       COALESCE(r->>'source_version_id', r->>'source_id'), r->>'section', r->>'text',
       COALESCE(r->>'kind', 'cancellation'), r->>'cutoff_local', r->>'cutoff_zone',
       (r->>'penalty_before_minor')::bigint, (r->>'penalty_after_minor')::bigint,
       r->>'currency', r->>'conflict_group', r
FROM jsonb_array_elements($1::jsonb) AS r
ON CONFLICT (id) DO UPDATE SET
  offer_id = EXCLUDED.offer_id, offer_version = EXCLUDED.offer_version,
  source_version_id = EXCLUDED.source_version_id, section = EXCLUDED.section,
  text = EXCLUDED.text, kind = EXCLUDED.kind, cutoff_local = EXCLUDED.cutoff_local,
  cutoff_zone = EXCLUDED.cutoff_zone, penalty_before_minor = EXCLUDED.penalty_before_minor,
  penalty_after_minor = EXCLUDED.penalty_after_minor, currency = EXCLUDED.currency,
  conflict_group = EXCLUDED.conflict_group, raw = EXCLUDED.raw
"#;

/// Seed a fixture directory (e.g. `fixtures/nyc/v1`). Reads `manifest.json`, verifies the
/// sha256 of every listed file, then upserts sources, places, routes, offers and clauses (in
/// FK order) and the registry release in one transaction. Running it twice leaves identical
/// row counts.
pub async fn seed_fixtures(pool: &PgPool, dir: &Path) -> StoreResult<SeedReport> {
    let manifest_bytes = std::fs::read(dir.join("manifest.json"))
        .map_err(|e| fixture(format!("{}/manifest.json: {e}", dir.display())))?;
    let manifest: Value = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| fixture(format!("manifest.json: invalid JSON: {e}")))?;
    let manifest_id = manifest
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| fixture("manifest.json: missing `id`"))?
        .to_string();
    let digest = verify_manifest(dir, &manifest)?;

    let steps: [(&str, &str); 5] = [
        ("sources.json", UPSERT_SOURCES),
        ("places.json", UPSERT_PLACES),
        ("routes.json", UPSERT_ROUTES),
        ("offers.json", UPSERT_OFFERS),
        ("clauses.json", UPSERT_CLAUSES),
    ];
    let mut loaded = Vec::with_capacity(steps.len());
    let mut records = BTreeMap::new();
    for (name, sql) in steps {
        let (v, n) = read_array(dir, name)?;
        records.insert(name.to_string(), n);
        loaded.push((name, sql, v));
    }

    let mut tx = pool.begin().await?;
    for (name, sql, v) in &loaded {
        sqlx::query(sql)
            .bind(v)
            .execute(&mut *tx)
            .await
            .map_err(|e| match e {
                sqlx::Error::Database(d) => fixture(format!("{name}: {}", d.message())),
                other => StoreError::Db(other),
            })?;
    }
    sqlx::query(
        "INSERT INTO registry_release (digest, manifest_id, kind, manifest)
         VALUES ($1, $2, 'fixture', $3) ON CONFLICT (digest) DO NOTHING",
    )
    .bind(&digest)
    .bind(&manifest_id)
    .bind(&manifest)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    let counts = table_counts(pool).await?;
    tracing::info!(%manifest_id, %digest, "fixtures seeded");
    Ok(SeedReport { manifest_id, digest, records, counts })
}

/// Row counts of the seeded catalog tables.
pub async fn table_counts(pool: &PgPool) -> StoreResult<BTreeMap<String, i64>> {
    let mut out = BTreeMap::new();
    for t in SEEDED_TABLES {
        // Table names come from a fixed allowlist, never from input.
        let n: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM {t}"))
            .fetch_one(pool)
            .await?;
        out.insert(t.to_string(), n);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/nyc-mini")
    }

    #[test]
    fn manifest_hashes_verify_and_digest_is_taken_from_manifest() {
        let m: Value =
            serde_json::from_slice(&std::fs::read(dir().join("manifest.json")).unwrap()).unwrap();
        let d = verify_manifest(&dir(), &m).unwrap();
        assert_eq!(Some(d.as_str()), m["digest"].as_str());
    }

    #[test]
    fn computed_digest_matches_documented_rule_when_absent() {
        let mut m: Value =
            serde_json::from_slice(&std::fs::read(dir().join("manifest.json")).unwrap()).unwrap();
        let expected = m["digest"].as_str().unwrap().to_string();
        m.as_object_mut().unwrap().remove("digest");
        assert_eq!(verify_manifest(&dir(), &m).unwrap(), expected);
    }

    #[test]
    fn wrong_hash_and_unsafe_names_are_rejected() {
        let bad = serde_json::json!({"files": {"offers.json": "00"}});
        assert!(matches!(verify_manifest(&dir(), &bad), Err(StoreError::Fixture(_))));
        let unsafe_name = serde_json::json!({"files": {"../Cargo.toml": "00"}});
        assert!(matches!(verify_manifest(&dir(), &unsafe_name), Err(StoreError::Fixture(_))));
    }
}
