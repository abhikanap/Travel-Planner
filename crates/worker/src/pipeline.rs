//! One planning attempt for a claimed run: brief → research → eligibility → scheduling →
//! model_proposal → validation → publication, with public events per stage and a fenced commit.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use serde_json::{Value, json};
use tokio::sync::watch;
use tp_adapters::{ModelError, ModelPort, validate_against_candidates};
use tp_store::jobs::{self, EvidenceRef, FenceReason, JobError, Lease, NewVariant};
use tp_store::{EventKind, NewEvent, PgPool, Stage};
use tracing::{info, warn};
use uuid::Uuid;

use crate::config::WorkerConfig;
use crate::model::{build_input, party_from_brief};
use crate::planner::{PlanResult, Planner};

pub const LABELS: [&str; 4] = tp_adapters::LABELS;

/// Shared worker state.
pub struct Ctx<P: Planner> {
    pub pool: PgPool,
    pub planner: Arc<P>,
    pub model: Arc<dyn ModelPort>,
    pub cfg: WorkerConfig,
}

/// How an attempt ended.
#[derive(Debug, Clone, PartialEq)]
pub enum RunEnd {
    Completed {
        variants: usize,
    },
    Failed {
        code: String,
    },
    Requeued {
        code: String,
    },
    /// The lease was lost (reclaimed, canceled, deleted); nothing more was written.
    Lost(FenceReason),
}

/// Why a step stopped.
#[derive(Debug)]
enum Stop {
    Fenced(FenceReason),
    /// Infrastructure error: retried while attempts remain.
    Infra(String),
    /// Non-retryable failure with a public reason code.
    Terminal(String),
}

impl From<JobError> for Stop {
    fn from(e: JobError) -> Self {
        match e {
            JobError::Fenced(r) => Stop::Fenced(r),
            JobError::Store(s) => Stop::Infra(format!("store: {s}")),
        }
    }
}

type Step<T> = Result<T, Stop>;

struct Run<'a, P: Planner> {
    ctx: &'a Ctx<P>,
    lease: &'a Lease,
    lost: watch::Receiver<bool>,
}

impl<P: Planner> Run<'_, P> {
    fn span(&self, stage: Stage) -> String {
        format!("{}-a{}", stage.as_str(), self.lease.attempt)
    }

    fn check_lost(&self) -> Step<()> {
        if *self.lost.borrow() {
            Err(Stop::Fenced(FenceReason::TokenMismatch))
        } else {
            Ok(())
        }
    }

    async fn emit(&self, ev: NewEvent) -> Step<()> {
        self.check_lost()?;
        jobs::append_event_fenced(&self.ctx.pool, self.lease, ev).await?;
        Ok(())
    }

    /// `stage_started`, then the optional artificial delay. Returns the start instant.
    async fn start(&self, stage: Stage) -> Step<Instant> {
        let mut ev = NewEvent::new(EventKind::StageStarted).stage(stage);
        ev.parent_span = None;
        self.emit(ev).await?;
        info!(run_id = %self.lease.run_id, stage = stage.as_str(), "stage started");
        if !self.ctx.cfg.stage_delay.is_zero() {
            let mut lost = self.lost.clone();
            tokio::select! {
                _ = tokio::time::sleep(self.ctx.cfg.stage_delay) => {}
                _ = crate::until_true(&mut lost) => {}
            }
        }
        Ok(Instant::now())
    }

    async fn finish(
        &self,
        stage: Stage,
        t0: Instant,
        outcome: &str,
        counts: Value,
        reason_code: Option<&str>,
    ) -> Step<()> {
        let mut ev = NewEvent::new(EventKind::StageFinished).stage(stage);
        ev.duration_ms = Some(t0.elapsed().as_millis() as i64);
        ev.outcome = Some(outcome.into());
        ev.counts = Some(counts);
        ev.reason_code = reason_code.map(String::from);
        self.emit(ev).await
    }

    async fn tool(&self, stage: Stage, tool: &str, t0: Instant, counts: Value) -> Step<()> {
        let mut ev = NewEvent::new(EventKind::ToolFinished).stage(stage);
        ev.parent_span = Some(jobs::tool_span(&self.span(stage), tool));
        ev.duration_ms = Some(t0.elapsed().as_millis() as i64);
        ev.outcome = Some("passed".into());
        ev.counts = Some(counts);
        self.emit(ev).await
    }
}

fn stage_counts(p: &PlanResult, name: &str) -> Value {
    let s = p.stage(name);
    json!({"candidates": s.candidates, "accepted": s.accepted, "excluded": s.excluded})
}

/// Model outcome recorded in `run.result.model`.
#[derive(Debug, Clone)]
struct ModelOutcome {
    outcome: String,
    model_id: Option<String>,
}

/// Run all stages for `lease` and end the attempt (commit, fail or requeue).
pub async fn process<P: Planner>(
    ctx: &Ctx<P>,
    lease: &Lease,
    lost: watch::Receiver<bool>,
) -> RunEnd {
    let run = Run { ctx, lease, lost };
    match stages(&run).await {
        Ok(n) => RunEnd::Completed { variants: n },
        Err(Stop::Fenced(r)) => {
            warn!(run_id = %lease.run_id, reason = %r, "lease lost; abandoning attempt");
            RunEnd::Lost(r)
        }
        Err(Stop::Infra(msg)) => {
            warn!(run_id = %lease.run_id, error = %msg, "infrastructure error");
            end_with_error(ctx, lease, "worker_error", true).await
        }
        Err(Stop::Terminal(code)) => end_with_error(ctx, lease, &code, false).await,
    }
}

async fn end_with_error<P: Planner>(
    ctx: &Ctx<P>,
    lease: &Lease,
    code: &str,
    retryable: bool,
) -> RunEnd {
    match jobs::fail_or_requeue(&ctx.pool, lease, code, retryable, None).await {
        Ok(jobs::FailOutcome::Failed) => RunEnd::Failed { code: code.into() },
        Ok(jobs::FailOutcome::Requeued { .. }) => RunEnd::Requeued { code: code.into() },
        Err(JobError::Fenced(r)) => RunEnd::Lost(r),
        Err(e) => {
            // Leave the lease to expire; the sweeper requeues or fails the run.
            warn!(run_id = %lease.run_id, error = %e, "could not record failure");
            RunEnd::Requeued { code: code.into() }
        }
    }
}

async fn stages<P: Planner>(run: &Run<'_, P>) -> Step<usize> {
    let ctx = run.ctx;
    let lease = run.lease;
    let planner = &ctx.planner;
    let now = ctx.cfg.clock.with_timezone(&Utc);
    let today = ctx.cfg.clock.date_naive();
    let seed = lease.run_id.to_string();

    // ---- brief
    let t0 = run.start(Stage::Brief).await?;
    let brief = &lease.request_snapshot;
    let trip = match planner.check_brief(brief, today) {
        Ok(t) => t,
        Err(errs) => {
            let code = errs
                .first()
                .map_or("invalid_request".to_string(), |e| e.code.clone());
            run.finish(
                Stage::Brief,
                t0,
                "failed",
                json!({"errors": errs.len()}),
                Some(&code),
            )
            .await?;
            return Err(Stop::Terminal(code));
        }
    };
    let constraints = ["required", "preferred", "interests"]
        .iter()
        .map(|k| brief[k].as_array().map_or(0, Vec::len))
        .sum::<usize>();
    run.finish(
        Stage::Brief,
        t0,
        "passed",
        json!({"constraints": constraints}),
        None,
    )
    .await?;

    // ---- research (deterministic plan computed once; the catalog is already in memory)
    let t0 = run.start(Stage::Research).await?;
    let base = planner.plan(&trip, None, &seed, now);
    let counts = planner.counts();
    let research = base.stage("research");
    run.tool(
        Stage::Research,
        "offers.search",
        t0,
        json!({"candidates": research.candidates, "accepted": research.accepted, "excluded": research.excluded}),
    )
    .await?;
    run.tool(
        Stage::Research,
        "places.lookup",
        t0,
        json!({"records": counts.places}),
    )
    .await?;
    run.tool(
        Stage::Research,
        "routes.lookup",
        t0,
        json!({"records": counts.routes}),
    )
    .await?;
    run.tool(
        Stage::Research,
        "policies.lookup",
        t0,
        json!({"records": counts.clauses}),
    )
    .await?;
    run.finish(
        Stage::Research,
        t0,
        "passed",
        stage_counts(&base, "research"),
        None,
    )
    .await?;

    // ---- eligibility
    let t0 = run.start(Stage::Eligibility).await?;
    let mut c = stage_counts(&base, "eligibility");
    c["exclusions"] = json!(base.exclusions);
    run.finish(Stage::Eligibility, t0, "passed", c, None)
        .await?;

    // ---- scheduling
    let t0 = run.start(Stage::Scheduling).await?;
    let sched = base.stage("scheduling");
    let outcome = if base.candidates.is_empty() {
        "partial"
    } else {
        "passed"
    };
    let mut c = stage_counts(&base, "scheduling");
    c["feasible_candidates"] = json!(base.candidates.len());
    let reason = base.candidates.is_empty().then_some("infeasible");
    run.finish(Stage::Scheduling, t0, outcome, c, reason)
        .await?;
    let _ = sched;

    // ---- model_proposal
    let t0 = run.start(Stage::ModelProposal).await?;
    let (final_plan, model) = model_stage(run, &trip, &base, &seed, now).await?;
    let ok = model.outcome == "ok";
    let (outcome, reason) = match model.outcome.as_str() {
        "ok" => ("passed", None),
        "not_called" => ("skipped", Some("not_called")),
        other => ("fallback", Some(other)),
    };
    run.finish(
        Stage::ModelProposal,
        t0,
        outcome,
        json!({"candidates": base.candidates.len()}),
        reason,
    )
    .await?;

    // ---- validation
    let t0 = run.start(Stage::Validation).await?;
    if let Err(why) = validate_result(&final_plan) {
        warn!(run_id = %lease.run_id, %why, "result failed validation");
        run.finish(
            Stage::Validation,
            t0,
            "failed",
            json!({"feasible_variants": final_plan.variants.len()}),
            Some("validation_failed"),
        )
        .await?;
        return Err(Stop::Terminal("validation_failed".into()));
    }
    let holds: i64 = final_plan
        .variants
        .iter()
        .map(|v| v["holds_total_minor"].as_i64().unwrap_or(0))
        .sum();
    run.finish(
        Stage::Validation,
        t0,
        "passed",
        json!({"feasible_variants": final_plan.variants.len(), "missing_labels": final_plan.missing_labels.len(),
               "holds_excluded_minor": holds.max(0)}),
        None,
    )
    .await?;

    // ---- publication
    let t0 = run.start(Stage::Publication).await?;
    let mut variants = Vec::new();
    for v in &final_plan.variants {
        let mut payload = v.clone();
        let id = payload["variant_id"]
            .as_str()
            .and_then(|s| Uuid::parse_str(s).ok())
            .unwrap_or_else(Uuid::new_v4);
        payload["variant_id"] = json!(id);
        payload["fallback"] = json!(!ok);
        variants.push(NewVariant {
            id,
            label: payload["label"].as_str().unwrap_or_default().to_string(),
            rank: payload["rank"].as_i64().unwrap_or(0) as i32,
            cash_total_minor: payload["cash_total_minor"].as_i64().unwrap_or(0),
            holds_total_minor: payload["holds_total_minor"].as_i64().unwrap_or(0),
            currency: payload["currency"].as_str().unwrap_or("USD").to_string(),
            payload,
        });
    }
    let result = json!({
        "missing_labels": final_plan.missing_labels,
        "warnings": final_plan.warnings,
        "model": {"profile": ctx.model.profile(), "outcome": model.outcome, "model_id": model.model_id},
    });
    let evidence = evidence_for(planner.as_ref(), &final_plan, lease);
    run.finish(
        Stage::Publication,
        t0,
        "passed",
        json!({"variants": variants.len(), "missing_labels": final_plan.missing_labels.len()}),
        None,
    )
    .await?;
    run.check_lost()?;
    jobs::commit_result_fenced(&ctx.pool, lease, &variants, &result, &evidence).await?;
    info!(run_id = %lease.run_id, variants = variants.len(), model_outcome = %model.outcome, "published");
    Ok(variants.len())
}

async fn model_stage<P: Planner>(
    run: &Run<'_, P>,
    trip: &P::Trip,
    base: &PlanResult,
    seed: &str,
    now: chrono::DateTime<Utc>,
) -> Step<(PlanResult, ModelOutcome)> {
    let ctx = run.ctx;
    let not_called = || ModelOutcome {
        outcome: "not_called".into(),
        model_id: None,
    };
    if base.candidates.is_empty() {
        return Ok((base.clone(), not_called()));
    }
    let Some(party) = party_from_brief(&run.lease.request_snapshot) else {
        return Ok((base.clone(), not_called()));
    };
    let proposal = build_input(party, &base.candidates, |id| ctx.planner.offer(id));
    let req = proposal.request(ctx.cfg.model_timeout);
    let started = Instant::now();
    let call = ctx.model.call(req.clone());
    let guard = ctx.cfg.model_timeout + Duration::from_secs(5);
    let mut lost = run.lost.clone();
    let res = tokio::select! {
        r = tokio::time::timeout(guard, call) => r.unwrap_or(Err(ModelError::Timeout)),
        _ = crate::until_true(&mut lost) => return Err(Stop::Fenced(FenceReason::TokenMismatch)),
    };
    let res = res.and_then(|resp| {
        validate_against_candidates(&resp.output, proposal.input.candidate_ids())?;
        Ok(resp)
    });
    match res {
        Ok(resp) => {
            info!(run_id = %run.lease.run_id, profile = ctx.model.profile(), model_id = ?resp.model_id,
                  elapsed_ms = started.elapsed().as_millis() as u64, "model proposal accepted");
            if let Some(dir) = &ctx.cfg.record_replay_dir
                && ctx.model.profile() != tp_adapters::PROFILE_FIXTURE
            {
                let meta = tp_adapters::replay::RecordMeta {
                    provider: Some(ctx.model.profile().to_string()),
                    ..Default::default()
                };
                match tp_adapters::record_entry(dir, &req, &resp, meta) {
                    Ok(p) => info!(path = %p.display(), "recorded replay entry"),
                    Err(e) => warn!(error = %e, "could not record replay entry"),
                }
            }
            let ranking = proposal.ranking_for_planner(&resp.output);
            let abstain = resp.output["abstain"].as_bool().unwrap_or(false);
            let plan = if abstain || ranking.is_empty() {
                base.clone()
            } else {
                ctx.planner.plan(trip, Some(&ranking), seed, now)
            };
            let outcome = if abstain { "abstained" } else { "ok" };
            Ok((
                plan,
                ModelOutcome {
                    outcome: outcome.into(),
                    model_id: resp.model_id,
                },
            ))
        }
        Err(e) => {
            warn!(run_id = %run.lease.run_id, profile = ctx.model.profile(), error = %e,
                  outcome = e.outcome_code(), "model proposal unavailable; deterministic fallback");
            Ok((
                base.clone(),
                ModelOutcome {
                    outcome: e.outcome_code().into(),
                    model_id: None,
                },
            ))
        }
    }
}

/// Independent checks before publication: per-variant cash total equals the sum of included
/// cost lines (holds excluded), holds total equals the sum of hold lines, ranks 1..n, labels
/// distinct, offer/stop sets distinct, and every label either published or given one reason.
pub fn validate_result(p: &PlanResult) -> Result<(), String> {
    let mut seen_labels = BTreeSet::new();
    let mut seen_sets = HashSet::new();
    for (i, v) in p.variants.iter().enumerate() {
        let label = v["label"].as_str().ok_or("variant without label")?;
        if !LABELS.contains(&label) {
            return Err(format!("unknown label {label}"));
        }
        if !seen_labels.insert(label.to_string()) {
            return Err(format!("duplicate label {label}"));
        }
        if v["rank"].as_i64() != Some(i as i64 + 1) {
            return Err(format!("{label}: rank {} at position {}", v["rank"], i + 1));
        }
        let lines = v["cost_lines"]
            .as_array()
            .ok_or("variant without cost_lines")?;
        let mut cash = 0i64;
        let mut holds = 0i64;
        for l in lines {
            let amt = l["party_total_minor"]
                .as_i64()
                .ok_or("cost line without amount")?;
            let included = l["included_in_cash"].as_bool().unwrap_or(true);
            let hold = l["price_label"] == "refundable_hold" || l["type"] == "hold";
            if hold && included {
                return Err(format!("{label}: refundable hold counted in cash"));
            }
            if included {
                cash += amt;
            } else if hold {
                holds += amt;
            }
        }
        if v["cash_total_minor"].as_i64() != Some(cash) {
            return Err(format!(
                "{label}: cash_total {} != included lines {cash}",
                v["cash_total_minor"]
            ));
        }
        if v["holds_total_minor"].as_i64().unwrap_or(0) != holds {
            return Err(format!(
                "{label}: holds_total {} != hold lines {holds}",
                v["holds_total_minor"]
            ));
        }
        let mut offers: Vec<String> = v["offer_ids"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        offers.sort();
        let mut stops: Vec<String> = v["stop_ids"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        stops.sort();
        stops.dedup();
        if !seen_sets.insert((offers, stops)) {
            return Err(format!("{label}: duplicates an earlier variant"));
        }
    }
    for m in &p.missing_labels {
        let label = m["label"].as_str().ok_or("missing label without label")?;
        if m["reason_code"].as_str().is_none() {
            return Err(format!("missing label {label} without reason_code"));
        }
        if !seen_labels.insert(label.to_string()) {
            return Err(format!(
                "label {label} both published and missing (or missing twice)"
            ));
        }
    }
    if seen_labels.len() != LABELS.len() {
        return Err(format!("labels not covered: {seen_labels:?}"));
    }
    Ok(())
}

fn evidence_for<P: Planner>(planner: &P, p: &PlanResult, lease: &Lease) -> Vec<EvidenceRef> {
    let mut out: BTreeMap<(String, String, i32), ()> = BTreeMap::new();
    for v in &p.variants {
        for id in v["offer_ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if let Some(o) = planner.offer(id) {
                out.insert(("offer".into(), o.id.clone(), o.version), ());
                for c in o.clause_ids {
                    out.insert(("clause".into(), c, 0), ());
                }
            }
        }
        for line in v["cost_lines"].as_array().into_iter().flatten() {
            if let Some(o) = line["offer_id"].as_str().and_then(|id| planner.offer(id)) {
                out.insert(("offer".into(), o.id, o.version), ());
            }
        }
        for id in v["stop_ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            out.insert(("place".into(), id.to_string(), 0), ());
        }
    }
    if let Some(d) = lease
        .manifest_digest
        .clone()
        .or_else(|| planner.manifest_digest())
    {
        out.insert(("registry_release".into(), d, 0), ());
    }
    out.into_keys()
        .map(|(k, id, ver)| EvidenceRef::new(&k, id, ver))
        .collect()
}
