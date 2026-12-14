//! Local Codex profile (`local-codex`): one `codex exec` child per call, using the operator's
//! ChatGPT sign-in: fresh temp dir, prompt on stdin,
//! schema-constrained last message, API-key variables removed, Homebrew on PATH, and a
//! once-per-process model probe (configured model, then `CODEX_MODEL_FALLBACKS`).
//!
//! Credentials are never read here; the CLI uses its own sign-in.
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::OnceCell;

use crate::tasks::{TaskSpec, task_spec};
use crate::{ModelError, ModelPort, ModelRequest, ModelResponse, PROFILE_LOCAL_CODEX};

/// The CLI build this adapter was verified against (recorded; a different version only warns).
pub const TESTED_CODEX_VERSION: &str = "codex-cli 0.160.0";
/// API-key variables removed from the child so calls always use the ChatGPT subscription.
pub const KEY_VARS: [&str; 2] = ["OPENAI_API_KEY", "CODEX_API_KEY"];
const APP_BINARY: &str = "/Applications/Codex.app/Contents/Resources/codex";
const PROBE_PROMPT: &str = "Reply with the single word: ok";
const STREAM_CAP: usize = 256 * 1024;

#[derive(Debug, Clone)]
pub struct LocalCodexConfig {
    /// `codex` executable (env `TP_CODEX_BIN`, else `codex` on PATH, else the Codex.app binary).
    pub bin: PathBuf,
    /// `-p <profile>` layered on the user config (env `TP_CODEX_PROFILE`; default `notebook`
    /// when `$CODEX_HOME/notebook.config.toml` exists; `none` disables).
    pub profile: Option<String>,
    /// Explicit first model (env `CODEX_MODEL`); `None` = the user's configured default.
    pub model: Option<String>,
    /// Models tried, in order, when the provider refuses the previous one for this sign-in
    /// (env `CODEX_MODEL_FALLBACKS`, comma separated, default `gpt-6-sol`).
    pub fallbacks: Vec<String>,
    /// Rendered prompt cap in bytes (env `TP_CODEX_MAX_PROMPT_BYTES`, default 64 KiB).
    pub max_prompt_bytes: usize,
    /// Last-message cap in bytes (env `TP_CODEX_MAX_OUTPUT_BYTES`, default 64 KiB).
    pub max_output_bytes: u64,
    /// PATH for the child (Homebrew and ~/.local/bin appended).
    pub child_path: String,
}

fn child_path() -> String {
    let current = std::env::var("PATH").unwrap_or_default();
    let mut parts: Vec<String> = current
        .split(':')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    let home = std::env::var("HOME").unwrap_or_default();
    for folder in [
        "/opt/homebrew/bin".to_string(),
        "/usr/local/bin".into(),
        format!("{home}/.local/bin"),
    ] {
        if Path::new(&folder).is_dir() && !parts.contains(&folder) {
            parts.push(folder);
        }
    }
    parts.join(":")
}

fn which(name: &str, path: &str) -> Option<PathBuf> {
    path.split(':')
        .map(|dir| Path::new(dir).join(name))
        .find(|p| p.is_file())
}

fn env_nonempty(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

impl LocalCodexConfig {
    pub fn from_env() -> Self {
        let child_path = child_path();
        let bin = env_nonempty("TP_CODEX_BIN")
            .map(PathBuf::from)
            .or_else(|| which("codex", &child_path))
            .unwrap_or_else(|| PathBuf::from(APP_BINARY));
        let profile = match std::env::var("TP_CODEX_PROFILE") {
            Ok(p) if p.trim().is_empty() || p.trim() == "none" => None,
            Ok(p) => Some(p.trim().to_string()),
            Err(_) => {
                let home = env_nonempty("CODEX_HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| {
                        PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".codex")
                    });
                // Existence check only; the profile file is never read here.
                home.join("notebook.config.toml")
                    .exists()
                    .then(|| "notebook".to_string())
            }
        };
        let fallbacks = std::env::var("CODEX_MODEL_FALLBACKS")
            .unwrap_or_else(|_| "gpt-6-sol".into())
            .split(',')
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(str::to_owned)
            .collect();
        let num = |key: &str, default: u64| {
            env_nonempty(key)
                .and_then(|v| v.parse().ok())
                .unwrap_or(default)
        };
        Self {
            bin,
            profile,
            model: env_nonempty("CODEX_MODEL"),
            fallbacks,
            max_prompt_bytes: num("TP_CODEX_MAX_PROMPT_BYTES", 64 * 1024) as usize,
            max_output_bytes: num("TP_CODEX_MAX_OUTPUT_BYTES", 64 * 1024),
            child_path,
        }
    }

    /// Config for a specific binary with defaults otherwise (tests, fake CLIs).
    pub fn with_bin(bin: impl Into<PathBuf>) -> Self {
        Self {
            bin: bin.into(),
            profile: None,
            model: None,
            fallbacks: vec!["gpt-6-sol".into()],
            max_prompt_bytes: 64 * 1024,
            max_output_bytes: 64 * 1024,
            child_path: child_path(),
        }
    }

    /// Model arguments to try while unresolved: configured/explicit first, then fallbacks.
    fn model_candidates(&self) -> Vec<Option<String>> {
        let mut out = vec![self.model.clone()];
        for m in &self.fallbacks {
            if !out.contains(&Some(m.clone())) {
                out.push(Some(m.clone()));
            }
        }
        out
    }
}

/// CLI facts for the run manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodexInfo {
    /// e.g. `codex-cli 0.160.0`
    pub version: String,
    /// Sign-in method line only, e.g. `Logged in using ChatGPT`.
    pub login: String,
    /// Whether `version` equals [`TESTED_CODEX_VERSION`].
    pub tested: bool,
}

#[derive(Debug, Clone)]
struct ResolvedModel {
    /// The `-m` value to pass (`None` = configured default).
    arg: Option<String>,
    /// Name the CLI reported (`model: …` header), else the `-m` value, else `unknown`.
    name: String,
}

pub struct LocalCodex {
    config: LocalCodexConfig,
    resolved: Mutex<Option<ResolvedModel>>,
    probe_lock: tokio::sync::Mutex<()>,
    info: OnceCell<CodexInfo>,
}

/// Outcome of one child run, before mapping to [`ModelError`].
#[derive(Debug)]
enum RunError {
    ModelRefused(String),
    Model(ModelError),
}

impl From<ModelError> for RunError {
    fn from(e: ModelError) -> Self {
        RunError::Model(e)
    }
}

struct RunOutput {
    text: String,
    reported_model: Option<String>,
}

impl LocalCodex {
    pub fn new(config: LocalCodexConfig) -> Self {
        Self {
            config,
            resolved: Mutex::new(None),
            probe_lock: tokio::sync::Mutex::new(()),
            info: OnceCell::new(),
        }
    }

    pub fn from_env() -> Self {
        Self::new(LocalCodexConfig::from_env())
    }

    pub fn config(&self) -> &LocalCodexConfig {
        &self.config
    }

    /// Model actually used by successful calls in this process, or `unknown` before the first.
    pub fn resolved_model(&self) -> String {
        self.resolved
            .lock()
            .expect("resolved lock")
            .as_ref()
            .map(|r| r.name.clone())
            .unwrap_or_else(|| "unknown".into())
    }

    /// `codex --version` and `codex login status` (once per process). Errors unless the CLI
    /// exists and reports a ChatGPT sign-in. Prints nothing; only the method line is kept.
    pub async fn check(&self) -> Result<CodexInfo, ModelError> {
        self.info
            .get_or_try_init(|| async {
                let version = self.short_command(&["--version"]).await?;
                let version = version.lines().next().unwrap_or("").trim().to_string();
                if version.is_empty() {
                    return Err(ModelError::Unavailable("codex --version printed nothing".into()));
                }
                let status = self.short_command(&["login", "status"]).await?;
                let login = status
                    .lines()
                    .find(|l| l.contains("Logged in"))
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if !login.contains("ChatGPT") {
                    return Err(ModelError::Unavailable(
                        "Codex is not signed in with ChatGPT (run `codex login`)".into(),
                    ));
                }
                let tested = version == TESTED_CODEX_VERSION;
                if !tested {
                    tracing::warn!(%version, tested = TESTED_CODEX_VERSION, "untested codex CLI version");
                }
                Ok(CodexInfo { version, login, tested })
            })
            .await
            .cloned()
    }

    async fn short_command(&self, args: &[&str]) -> Result<String, ModelError> {
        let mut cmd = Command::new(&self.config.bin);
        cmd.args(args)
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .env("PATH", &self.config.child_path);
        for key in KEY_VARS {
            cmd.env_remove(key);
        }
        let out = tokio::time::timeout(Duration::from_secs(30), cmd.output())
            .await
            .map_err(|_| ModelError::Timeout)?
            .map_err(|e| spawn_error(&self.config.bin, e))?;
        // `codex login status` writes to stderr.
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        if !out.status.success() {
            return Err(ModelError::Unavailable(format!(
                "codex {} exited with {}",
                args.join(" "),
                out.status
            )));
        }
        Ok(text)
    }

    /// Resolve the model once per process with a tiny prompt (like `codex_llm.py`), so the run
    /// manifest can record the model before the first task call. Returns the resolved name.
    pub async fn probe(&self, timeout: Duration) -> Result<String, ModelError> {
        if self.resolved.lock().expect("resolved lock").is_some() {
            return Ok(self.resolved_model());
        }
        self.run_resolving(PROBE_PROMPT, None, timeout)
            .await
            .map(|_| self.resolved_model())
    }

    /// Run with the resolved model, or resolve it by trying candidates in order.
    async fn run_resolving(
        &self,
        prompt: &str,
        spec: Option<&TaskSpec>,
        timeout: Duration,
    ) -> Result<RunOutput, ModelError> {
        let _guard = loop {
            let resolved = self.resolved.lock().expect("resolved lock").clone();
            if let Some(resolved) = resolved {
                return match self
                    .run_once(prompt, spec, resolved.arg.as_deref(), timeout)
                    .await
                {
                    Ok(out) => Ok(out),
                    Err(RunError::ModelRefused(msg)) => Err(ModelError::Unavailable(msg)),
                    Err(RunError::Model(e)) => Err(e),
                };
            }
            let guard = self.probe_lock.lock().await;
            let still_unresolved = self.resolved.lock().expect("resolved lock").is_none();
            if still_unresolved {
                break guard;
            }
            // Another task resolved the model while we waited; use it.
        };
        let mut refusals = Vec::new();
        for candidate in self.config.model_candidates() {
            match self
                .run_once(prompt, spec, candidate.as_deref(), timeout)
                .await
            {
                Ok(out) => {
                    let name = out
                        .reported_model
                        .clone()
                        .or_else(|| candidate.clone())
                        .unwrap_or_else(|| "unknown".into());
                    tracing::info!(model = %name, "codex model resolved");
                    *self.resolved.lock().expect("resolved lock") = Some(ResolvedModel {
                        arg: candidate,
                        name,
                    });
                    return Ok(out);
                }
                Err(RunError::ModelRefused(msg)) => {
                    let label = candidate.as_deref().unwrap_or("<configured>").to_string();
                    tracing::warn!(model = %label, "codex refused model for this sign-in; trying next");
                    refusals.push(format!("{label}: {msg}"));
                }
                Err(RunError::Model(e)) => return Err(e),
            }
        }
        Err(ModelError::Unavailable(format!(
            "no supported model ({})",
            refusals.join("; ")
        )))
    }

    async fn run_once(
        &self,
        prompt: &str,
        spec: Option<&TaskSpec>,
        model: Option<&str>,
        timeout: Duration,
    ) -> Result<RunOutput, RunError> {
        let dir = tempfile::Builder::new()
            .prefix("tp-codex-")
            .tempdir()
            .map_err(|e| ModelError::Unavailable(format!("temp dir: {e}")))?;
        let out_path = dir.path().join("last-message.txt");
        let mut args: Vec<String> = vec![
            "exec".into(),
            "--ephemeral".into(),
            "--skip-git-repo-check".into(),
            "--sandbox".into(),
            "read-only".into(),
            "--color".into(),
            "never".into(),
            "--ignore-rules".into(),
            "-C".into(),
            dir.path().display().to_string(),
        ];
        if let Some(profile) = &self.config.profile {
            args.extend(["-p".into(), profile.clone()]);
        }
        if let Some(model) = model {
            args.extend(["-m".into(), model.to_string()]);
        }
        if let Some(spec) = spec {
            let schema_path = dir.path().join("output-schema.json");
            std::fs::write(&schema_path, spec.schema_json)
                .map_err(|e| ModelError::Unavailable(format!("writing schema: {e}")))?;
            args.extend(["--output-schema".into(), schema_path.display().to_string()]);
        }
        args.extend([
            "--output-last-message".into(),
            out_path.display().to_string(),
            "-".into(),
        ]);

        let mut cmd = Command::new(&self.config.bin);
        cmd.args(&args)
            .current_dir(dir.path())
            .env("PATH", &self.config.child_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .process_group(0);
        for key in KEY_VARS {
            cmd.env_remove(key);
        }
        let mut child = cmd.spawn().map_err(|e| spawn_error(&self.config.bin, e))?;
        let group = GroupKill(child.id());
        let mut stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let prompt_bytes = prompt.as_bytes().to_vec();

        let work = async {
            let write = async move {
                let _ = stdin.write_all(&prompt_bytes).await;
                let _ = stdin.shutdown().await;
                drop(stdin);
            };
            let (_, out, err, status) = tokio::join!(
                write,
                read_capped(stdout),
                read_capped(stderr),
                child.wait()
            );
            (out, err, status)
        };
        let (_stdout, stderr, status) = match tokio::time::timeout(timeout, work).await {
            Ok(done) => done,
            Err(_) => {
                drop(group); // kill the whole process group now
                return Err(ModelError::Timeout.into());
            }
        };
        group.disarm();
        let status =
            status.map_err(|e| ModelError::Unavailable(format!("waiting for codex: {e}")))?;
        let stderr = String::from_utf8_lossy(&stderr).into_owned();
        let reported_model = stderr
            .lines()
            .find_map(|l| l.strip_prefix("model: "))
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty());

        if !status.success() {
            return Err(classify_failure(&stderr, status.code()));
        }
        let meta = std::fs::metadata(&out_path)
            .map_err(|_| ModelError::InvalidOutput("codex wrote no final message".into()))?;
        if meta.len() > self.config.max_output_bytes {
            return Err(ModelError::InvalidOutput(format!(
                "final message is {} bytes (cap {})",
                meta.len(),
                self.config.max_output_bytes
            ))
            .into());
        }
        let text = std::fs::read_to_string(&out_path)
            .map_err(|e| ModelError::InvalidOutput(format!("reading final message: {e}")))?;
        drop(dir);
        Ok(RunOutput {
            text,
            reported_model,
        })
    }
}

#[async_trait::async_trait]
impl ModelPort for LocalCodex {
    fn profile(&self) -> &str {
        PROFILE_LOCAL_CODEX
    }

    async fn call(&self, req: ModelRequest) -> Result<ModelResponse, ModelError> {
        let spec = task_spec(&req.task, &req.schema_version)?;
        let prompt = spec.render_prompt(&req.input, &req.evidence_ids);
        if prompt.len() > self.config.max_prompt_bytes {
            return Err(ModelError::Unavailable(format!(
                "prompt is {} bytes (cap {})",
                prompt.len(),
                self.config.max_prompt_bytes
            )));
        }
        let started = Instant::now();
        let out = self
            .run_resolving(&prompt, Some(&spec), req.timeout)
            .await?;
        let latency_ms = started.elapsed().as_millis() as u64;
        let output = parse_output(&out.text)?;
        crate::schema::validate(&output, &spec.schema()).map_err(ModelError::InvalidOutput)?;
        Ok(ModelResponse {
            output,
            model_id: Some(self.resolved_model()),
            latency_ms,
        })
    }
}

/// Kills the child's process group on drop unless disarmed (timeout, cancellation, panic).
struct GroupKill(Option<u32>);

impl GroupKill {
    fn disarm(mut self) {
        self.0 = None;
    }
}

impl Drop for GroupKill {
    fn drop(&mut self) {
        if let Some(pid) = self.0.take()
            && let Ok(pid) = i32::try_from(pid)
            && pid > 0
        {
            // SAFETY: kill(2) with a negative pid signals the process group we created with
            // `process_group(0)`; it has no memory-safety preconditions.
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
    }
}

async fn read_capped<R: AsyncRead + Unpin>(mut reader: R) -> Vec<u8> {
    let mut buf = Vec::new();
    let _ = (&mut reader)
        .take(STREAM_CAP as u64)
        .read_to_end(&mut buf)
        .await;
    // Keep draining so the child never blocks on a full pipe.
    let _ = tokio::io::copy(&mut reader, &mut tokio::io::sink()).await;
    buf
}

fn spawn_error(bin: &Path, e: std::io::Error) -> ModelError {
    if e.kind() == std::io::ErrorKind::NotFound {
        ModelError::Unavailable(format!("codex CLI not found at {}", bin.display()))
    } else {
        ModelError::Unavailable(format!("spawning codex: {e}"))
    }
}

/// Short, prompt-free detail: the CLI's `ERROR` lines, else its last line.
fn failure_detail(stderr: &str) -> String {
    let errors: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("ERROR") || l.starts_with("Error"))
        .collect();
    let detail = if errors.is_empty() {
        stderr
            .lines()
            .map(str::trim)
            .rfind(|l| !l.is_empty())
            .unwrap_or("no CLI details")
            .to_string()
    } else {
        errors.last().copied().unwrap_or_default().to_string()
    };
    detail.chars().take(400).collect()
}

fn classify_failure(stderr: &str, code: Option<i32>) -> RunError {
    let lower = stderr.to_lowercase();
    let detail = failure_detail(stderr);
    if lower.contains("not supported when using codex")
        || lower.contains("model_not_found")
        || (lower.contains("model") && lower.contains("not supported"))
    {
        return RunError::ModelRefused(detail);
    }
    if lower.contains("429")
        || lower.contains("rate limit")
        || lower.contains("rate_limit")
        || lower.contains("too many requests")
        || lower.contains("usage limit")
    {
        return RunError::Model(ModelError::Throttled);
    }
    let code = code
        .map(|c| c.to_string())
        .unwrap_or_else(|| "signal".into());
    RunError::Model(ModelError::Unavailable(format!(
        "codex exited {code}: {detail}"
    )))
}

fn looks_like_refusal(text: &str) -> bool {
    let lower = text.to_lowercase().replace('\u{2019}', "'");
    [
        "i can't",
        "i cannot",
        "i won't",
        "unable to help",
        "unable to comply",
        "i'm sorry",
        "refuse",
    ]
    .iter()
    .any(|p| lower.contains(p))
}

/// Parse the last message as JSON (tolerating a Markdown fence); map prose refusals.
fn parse_output(text: &str) -> Result<Value, ModelError> {
    let trimmed = text.trim();
    let unfenced = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .and_then(|s| s.strip_suffix("```"))
        .map(str::trim)
        .unwrap_or(trimmed);
    match serde_json::from_str::<Value>(unfenced) {
        Ok(v) => Ok(v),
        Err(_) if trimmed.is_empty() => {
            Err(ModelError::InvalidOutput("empty final message".into()))
        }
        Err(_) if looks_like_refusal(trimmed) => {
            Err(ModelError::Refused(trimmed.chars().take(300).collect()))
        }
        Err(e) => Err(ModelError::InvalidOutput(format!(
            "not JSON ({e}): {}",
            trimmed.chars().take(120).collect::<String>()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_maps_errors() {
        let refused = "ERROR: {\"error\":{\"message\":\"The 'gpt-x' model is not supported when using Codex with a ChatGPT account.\",\"code\":\"model_not_found\"}}";
        assert!(matches!(
            classify_failure(refused, Some(1)),
            RunError::ModelRefused(_)
        ));
        assert!(matches!(
            classify_failure("ERROR: status 429 Too Many Requests", Some(1)),
            RunError::Model(ModelError::Throttled)
        ));
        assert!(matches!(
            classify_failure("ERROR: rate limit reached", Some(1)),
            RunError::Model(ModelError::Throttled)
        ));
        match classify_failure("user\nsecret prompt text\nERROR: boom", Some(2)) {
            RunError::Model(ModelError::Unavailable(m)) => {
                assert_eq!(m, "codex exited 2: ERROR: boom");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn parse_output_cases() {
        assert!(parse_output("{\"a\":1}").is_ok());
        assert!(parse_output("```json\n{\"a\":1}\n```").is_ok());
        assert!(matches!(
            parse_output(""),
            Err(ModelError::InvalidOutput(_))
        ));
        assert!(matches!(
            parse_output("not json"),
            Err(ModelError::InvalidOutput(_))
        ));
        assert!(matches!(
            parse_output("I\u{2019}m sorry, but I can\u{2019}t help with that."),
            Err(ModelError::Refused(_))
        ));
    }

    #[test]
    fn model_candidates_dedupe() {
        let mut c = LocalCodexConfig::with_bin("codex");
        c.model = Some("a".into());
        c.fallbacks = vec!["a".into(), "b".into()];
        assert_eq!(
            c.model_candidates(),
            vec![Some("a".into()), Some("b".into())]
        );
        c.model = None;
        assert_eq!(
            c.model_candidates(),
            vec![None, Some("a".into()), Some("b".into())]
        );
    }
}
