use crate::apply::{self, ApplyContext};
use crate::config::Config;
use crate::db::Store;
use crate::matching::{match_score, passes_filter};
use crate::models::{ApplicationStatus, JobSource};
use crate::sources;
use anyhow::Result;
use rand::Rng;
use std::time::Duration;
use tokio::time::sleep;

pub struct RunStats {
    pub discovered: usize,
    pub matched: usize,
    pub submitted: usize,
    pub dry_run: usize,
    pub failed: usize,
    pub skipped: usize,
}

pub async fn run(cfg: &Config, store: &Store, dry_run: bool) -> Result<RunStats> {
    tracing::info!(dry_run, "starting discovery across enabled sources");
    let jobs = sources::discover_all(cfg).await?;
    let discovered = jobs.len();
    tracing::info!(discovered, "discovery complete");

    let mut candidates: Vec<_> = jobs
        .into_iter()
        .filter(|j| passes_filter(j, &cfg.search))
        .collect();

    candidates.sort_by(|a, b| {
        match_score(b, &cfg.search).cmp(&match_score(a, &cfg.search))
    });

    let matched = candidates.len();
    tracing::info!(matched, "jobs matched filters");

    let mut stats = RunStats {
        discovered,
        matched,
        submitted: 0,
        dry_run: 0,
        failed: 0,
        skipped: 0,
    };

    let mut ctx = ApplyContext::default();
    let mut applied = 0usize;

    for job in candidates {
        if applied >= cfg.search.max_applications_per_run {
            tracing::info!(
                limit = cfg.search.max_applications_per_run,
                "hit max_applications_per_run"
            );
            break;
        }

        if store.already_handled(&job)? {
            stats.skipped += 1;
            tracing::debug!(id = %job.id, "already handled — skip");
            continue;
        }

        let score = match_score(&job, &cfg.search);
        tracing::info!(
            source = job.source.as_str(),
            title = %job.title,
            company = %job.company,
            score,
            "applying"
        );

        let result = match apply::apply_to_job(cfg, &job, dry_run, &mut ctx).await {
            Ok(r) => r,
            Err(e) => {
                tracing::error!(error = %e, id = %job.id, "apply error");
                store.upsert(
                    &job,
                    ApplicationStatus::Failed,
                    score,
                    Some(&e.to_string()),
                )?;
                stats.failed += 1;
                applied += 1;
                jitter_delay(cfg).await;
                continue;
            }
        };

        store.upsert(&job, result.status, score, Some(&result.message))?;
        match result.status {
            ApplicationStatus::Submitted => stats.submitted += 1,
            ApplicationStatus::DryRun => stats.dry_run += 1,
            ApplicationStatus::Failed => stats.failed += 1,
            ApplicationStatus::Skipped => stats.skipped += 1,
            ApplicationStatus::Queued => {}
        }
        applied += 1;

        if applied < cfg.search.max_applications_per_run {
            let needs_browser = matches!(job.source, JobSource::LinkedIn | JobSource::Indeed);
            if needs_browser || !dry_run {
                jitter_delay(cfg).await;
            }
        }
    }

    ctx.shutdown().await;
    Ok(stats)
}

async fn jitter_delay(cfg: &Config) {
    let min = cfg.search.delay_seconds_min;
    let max = cfg.search.delay_seconds_max.max(min);
    let secs = rand::rng().random_range(min..=max);
    tracing::debug!(secs, "delay before next application");
    sleep(Duration::from_secs(secs)).await;
}
