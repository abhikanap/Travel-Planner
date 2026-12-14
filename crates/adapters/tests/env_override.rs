//! `model_port_from_env` with `TP_CODEX_BIN` pointing at a fake CLI. Its own test binary (one
//! test) because it mutates the process environment.
use std::time::Duration;

use tp_adapters::worked_case::explain_request;
use tp_adapters::{ModelError, model_port_from_env};

#[tokio::test]
async fn env_selects_provider_and_strips_api_keys() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("codex");
    let script = format!(
        "#!/bin/sh\nout=\"\"\nwhile [ $# -gt 0 ]; do [ \"$1\" = --output-last-message ] && out=\"$2\"; shift; done\n\
         cat >/dev/null\necho \"key=${{OPENAI_API_KEY:-}}${{CODEX_API_KEY:-}}\" > \"{log}/env.txt\"\n\
         echo 'model: gpt-env' >&2\n\
         printf '%s' '{{\"status\":\"unknown\",\"clause_ids\":[],\"explanation\":\"Not covered.\"}}' > \"$out\"\n",
        log = dir.path().display()
    );
    std::fs::write(&bin, script).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    // SAFETY: this test binary has a single test, so no other thread reads the environment.
    unsafe {
        std::env::set_var("MODEL_PROVIDER", "local-codex");
        std::env::set_var("TP_CODEX_BIN", &bin);
        std::env::set_var("TP_CODEX_PROFILE", "none");
        std::env::set_var("OPENAI_API_KEY", "fake-test-value");
        std::env::set_var("CODEX_API_KEY", "fake-test-value");
    }
    let port = model_port_from_env().unwrap();
    assert_eq!(port.profile(), "local-codex");
    let resp = port
        .call(explain_request(Duration::from_secs(10)))
        .await
        .unwrap();
    assert_eq!(resp.output["status"], "unknown");
    assert_eq!(resp.model_id.as_deref(), Some("gpt-env"));
    let env = std::fs::read_to_string(dir.path().join("env.txt")).unwrap();
    assert_eq!(
        env.trim(),
        "key=",
        "API key variables must not reach the child"
    );

    // Fixture provider with an empty replay dir: every call misses.
    let empty = tempfile::tempdir().unwrap();
    unsafe {
        std::env::set_var("MODEL_PROVIDER", "fixture");
        std::env::set_var("TP_MODEL_REPLAY_DIR", empty.path());
    }
    let port = model_port_from_env().unwrap();
    assert_eq!(port.profile(), "fixture");
    let err = port
        .call(explain_request(Duration::from_secs(1)))
        .await
        .unwrap_err();
    assert!(matches!(err, ModelError::Unavailable(ref m) if m == "no replay"));

    unsafe { std::env::set_var("MODEL_PROVIDER", "hosted-someday") };
    assert!(model_port_from_env().is_err());
}
