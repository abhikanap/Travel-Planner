//! LocalCodex error mapping against fake `codex` shell scripts (no network, no real CLI).
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::json;
use tp_adapters::worked_case::{explain_request, propose_request};
use tp_adapters::{LocalCodex, LocalCodexConfig, ModelError, ModelPort};

const GOOD_EXPLAIN: &str = r#"{"status":"supported","clause_ids":["cl-hotel-flex-cancel"],"explanation":"17:59 is before 18:00."}"#;

/// Write a fake CLI. It parses `-m` / `--output-last-message`, records its argv, cwd and the
/// API-key variable, consumes stdin into `stdin.txt`, prints a `model:` header, then runs `body`.
fn fake(dir: &Path, body: &str) -> PathBuf {
    let path = dir.join("codex");
    let script = format!(
        r#"#!/bin/sh
log="{log}"
if [ "$1" = "--version" ]; then echo "codex-cli 0.160.0"; exit 0; fi
if [ "$1" = "login" ]; then echo "Logged in using ChatGPT" >&2; exit 0; fi
out=""; model=""
printf '%s\n' "$@" > "$log/argv.txt"
pwd > "$log/cwd.txt"
echo "key=${{OPENAI_API_KEY:-}}" > "$log/env.txt"
while [ $# -gt 0 ]; do
  case "$1" in
    --output-last-message) out="$2"; shift;;
    -m) model="$2"; shift;;
  esac
  shift
done
echo "$model" >> "$log/models.txt"
cat > "$log/stdin.txt"
echo "model: ${{model:-gpt-configured}}" >&2
{body}
"#,
        log = dir.display(),
        body = body
    );
    std::fs::write(&path, script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    path
}

fn codex(dir: &Path, body: &str) -> LocalCodex {
    let mut cfg = LocalCodexConfig::with_bin(fake(dir, body));
    cfg.fallbacks = vec!["gpt-fallback".into()];
    LocalCodex::new(cfg)
}

fn write_out(json: &str) -> String {
    format!("printf '%s' '{json}' > \"$out\"")
}

#[tokio::test]
async fn success_validates_and_records_model() {
    let dir = tempfile::tempdir().unwrap();
    let c = codex(dir.path(), &write_out(GOOD_EXPLAIN));
    assert_eq!(c.resolved_model(), "unknown");
    let resp = c
        .call(explain_request(Duration::from_secs(10)))
        .await
        .unwrap();
    assert_eq!(resp.output["status"], "supported");
    assert_eq!(resp.model_id.as_deref(), Some("gpt-configured"));
    assert_eq!(c.resolved_model(), "gpt-configured");

    // Argument array, schema file, stdin prompt, temp cwd, read-only sandbox.
    let argv = std::fs::read_to_string(dir.path().join("argv.txt")).unwrap();
    let args: Vec<&str> = argv.lines().collect();
    for flag in [
        "exec",
        "--ephemeral",
        "--skip-git-repo-check",
        "--output-schema",
        "--output-last-message",
    ] {
        assert!(args.contains(&flag), "missing {flag} in {args:?}");
    }
    assert_eq!(
        args[args.iter().position(|a| *a == "--sandbox").unwrap() + 1],
        "read-only"
    );
    assert_eq!(*args.last().unwrap(), "-");
    let stdin = std::fs::read_to_string(dir.path().join("stdin.txt")).unwrap();
    assert!(stdin.contains("<evidence>") && stdin.contains("cl-hotel-flex-cancel"));
    assert!(
        !argv.contains("refundable room"),
        "prompt must not be on the command line"
    );
    let cwd = std::fs::read_to_string(dir.path().join("cwd.txt")).unwrap();
    assert!(cwd.contains("tp-codex-"), "{cwd}");
    assert!(
        !Path::new(cwd.trim()).exists(),
        "temp dir must be removed after the call"
    );

    // Info check uses --version / login status.
    let info = c.check().await.unwrap();
    assert_eq!(info.version, "codex-cli 0.160.0");
    assert!(info.tested);
    assert_eq!(info.login, "Logged in using ChatGPT");
}

#[tokio::test]
async fn timeout_kills_process_group() {
    let dir = tempfile::tempdir().unwrap();
    let pidfile = dir.path().join("sleep.pid");
    let body = format!("sleep 30 &\necho $! > \"{}\"\nwait", pidfile.display());
    let c = codex(dir.path(), &body);
    // Warm-up: the first exec of a freshly written script can be slow on macOS while the
    // system scans it, so make sure the script has run once before timing anything.
    let _ = c.check().await;
    let started = Instant::now();
    let err = c
        .call(explain_request(Duration::from_millis(1500)))
        .await
        .unwrap_err();
    assert!(matches!(err, ModelError::Timeout), "{err}");
    assert!(started.elapsed() < Duration::from_secs(6));
    tokio::time::sleep(Duration::from_millis(300)).await;
    let pid: i32 = std::fs::read_to_string(&pidfile)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    // SAFETY: signal 0 only checks for existence.
    let alive = unsafe { libc_kill(pid, 0) } == 0;
    assert!(!alive, "grandchild {pid} survived the timeout");
}

unsafe extern "C" {
    #[link_name = "kill"]
    fn libc_kill(pid: i32, sig: i32) -> i32;
}

#[tokio::test]
async fn nonzero_exit_is_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let c = codex(dir.path(), "echo 'ERROR: boom' >&2\nexit 1");
    let err = c
        .call(explain_request(Duration::from_secs(10)))
        .await
        .unwrap_err();
    assert!(
        matches!(err, ModelError::Unavailable(ref m) if m.contains("boom")),
        "{err}"
    );
}

#[tokio::test]
async fn rate_limit_is_throttled() {
    let dir = tempfile::tempdir().unwrap();
    let c = codex(
        dir.path(),
        "echo 'ERROR: {\"status\":429,\"message\":\"Rate limit reached\"}' >&2\nexit 1",
    );
    let err = c
        .call(explain_request(Duration::from_secs(10)))
        .await
        .unwrap_err();
    assert!(matches!(err, ModelError::Throttled), "{err}");
}

#[tokio::test]
async fn refused_default_model_falls_back_once() {
    let dir = tempfile::tempdir().unwrap();
    let body = format!(
        "if [ -z \"$model\" ]; then echo \"ERROR: The 'gpt-astra' model is not supported when using Codex with a ChatGPT account.\" >&2; exit 1; fi\n{}",
        write_out(GOOD_EXPLAIN)
    );
    let c = codex(dir.path(), &body);
    let resp = c
        .call(explain_request(Duration::from_secs(10)))
        .await
        .unwrap();
    assert_eq!(resp.model_id.as_deref(), Some("gpt-fallback"));
    assert_eq!(c.resolved_model(), "gpt-fallback");
    // Second call goes straight to the resolved fallback (probe happens once per process).
    c.call(explain_request(Duration::from_secs(10)))
        .await
        .unwrap();
    let models = std::fs::read_to_string(dir.path().join("models.txt")).unwrap();
    assert_eq!(
        models.lines().collect::<Vec<_>>(),
        ["", "gpt-fallback", "gpt-fallback"]
    );
}

#[tokio::test]
async fn every_model_refused_is_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let c = codex(
        dir.path(),
        "echo \"ERROR: model_not_found: not supported\" >&2\nexit 1",
    );
    let err = c
        .call(explain_request(Duration::from_secs(10)))
        .await
        .unwrap_err();
    assert!(
        matches!(err, ModelError::Unavailable(ref m) if m.contains("no supported model")),
        "{err}"
    );
    assert_eq!(c.resolved_model(), "unknown");
}

#[tokio::test]
async fn bad_json_is_invalid_output() {
    let dir = tempfile::tempdir().unwrap();
    let c = codex(dir.path(), "printf 'this is not json' > \"$out\"");
    let err = c
        .call(explain_request(Duration::from_secs(10)))
        .await
        .unwrap_err();
    assert!(matches!(err, ModelError::InvalidOutput(_)), "{err}");
}

#[tokio::test]
async fn schema_mismatch_is_invalid_output() {
    let dir = tempfile::tempdir().unwrap();
    let c = codex(
        dir.path(),
        &write_out(r#"{"status":"maybe","clause_ids":[],"explanation":"x"}"#),
    );
    let err = c
        .call(explain_request(Duration::from_secs(10)))
        .await
        .unwrap_err();
    assert!(matches!(err, ModelError::InvalidOutput(_)), "{err}");
}

#[tokio::test]
async fn missing_final_message_is_invalid_output() {
    let dir = tempfile::tempdir().unwrap();
    let c = codex(dir.path(), "exit 0");
    let err = c
        .call(explain_request(Duration::from_secs(10)))
        .await
        .unwrap_err();
    assert!(matches!(err, ModelError::InvalidOutput(_)), "{err}");
}

#[tokio::test]
async fn refusal_text_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let c = codex(
        dir.path(),
        "printf 'I am sorry, but I cannot help with that request.' > \"$out\"",
    );
    let err = c
        .call(explain_request(Duration::from_secs(10)))
        .await
        .unwrap_err();
    assert!(matches!(err, ModelError::Refused(_)), "{err}");
}

#[tokio::test]
async fn oversized_output_and_prompt_are_capped() {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = LocalCodexConfig::with_bin(fake(
        dir.path(),
        "head -c 5000 /dev/zero | tr '\\0' 'a' > \"$out\"",
    ));
    cfg.max_output_bytes = 1000;
    let c = LocalCodex::new(cfg.clone());
    let err = c
        .call(explain_request(Duration::from_secs(10)))
        .await
        .unwrap_err();
    assert!(
        matches!(err, ModelError::InvalidOutput(ref m) if m.contains("cap")),
        "{err}"
    );

    cfg.max_prompt_bytes = 100;
    let c = LocalCodex::new(cfg);
    let err = c
        .call(propose_request(Duration::from_secs(10)))
        .await
        .unwrap_err();
    assert!(
        matches!(err, ModelError::Unavailable(ref m) if m.contains("prompt")),
        "{err}"
    );
}

#[tokio::test]
async fn unknown_candidate_from_model_is_rejected_by_helper() {
    let dir = tempfile::tempdir().unwrap();
    let invented = json!({
        "ranking": {"value": "cand-std-subway-museum", "balanced": "cand-invented",
                    "flexible_comfort": null, "interest_led": null},
        "abstain": false,
        "rationale": {"value": "a", "balanced": "b", "flexible_comfort": null, "interest_led": null}
    });
    let c = codex(dir.path(), &write_out(&invented.to_string()));
    let req = propose_request(Duration::from_secs(10));
    let allowed = req.evidence_ids.clone();
    // Schema-valid, so the port returns it ...
    let resp = c.call(req).await.unwrap();
    // ... and the evidence check rejects it so the worker falls back.
    let err = tp_adapters::validate_against_candidates(&resp.output, &allowed).unwrap_err();
    assert!(
        matches!(err, ModelError::InvalidOutput(ref m) if m.contains("cand-invented")),
        "{err}"
    );
}

#[tokio::test]
async fn missing_binary_is_unavailable() {
    let c = LocalCodex::new(LocalCodexConfig::with_bin("/nonexistent/codex"));
    let err = c
        .call(explain_request(Duration::from_secs(5)))
        .await
        .unwrap_err();
    assert!(
        matches!(err, ModelError::Unavailable(ref m) if m.contains("not found")),
        "{err}"
    );
    assert!(c.check().await.is_err());
}
