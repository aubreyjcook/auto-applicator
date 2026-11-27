mod ashby;
mod greenhouse;
mod lever;

use crate::browser::BrowserSession;
use crate::config::Config;
use crate::models::{ApplicationStatus, ApplyResult, Job, JobSource};
use crate::sources::{indeed, linkedin};
use anyhow::Result;

#[derive(Default)]
pub struct ApplyContext {
    pub browser: Option<BrowserSession>,
    linkedin_logged_in: bool,
    indeed_logged_in: bool,
}

impl ApplyContext {
    pub async fn shutdown(mut self) {
        if let Some(session) = self.browser.take() {
            let _ = session.close().await;
        }
    }
}

pub async fn apply_to_job(
    cfg: &Config,
    job: &Job,
    dry_run: bool,
    ctx: &mut ApplyContext,
) -> Result<ApplyResult> {
    if dry_run {
        return Ok(ApplyResult {
            status: ApplicationStatus::DryRun,
            message: format!(
                "would apply via {} to {} at {}",
                job.source.as_str(),
                job.title,
                job.company
            ),
        });
    }

    match job.source {
        JobSource::Greenhouse => greenhouse::apply(cfg, job).await,
        JobSource::Lever => lever::apply(cfg, job).await,
        JobSource::Ashby => ashby::apply(cfg, job).await,
        JobSource::LinkedIn => {
            ensure_browser(cfg, ctx).await?;
            if !ctx.linkedin_logged_in {
                linkedin::LinkedInClient::login(ctx.browser.as_ref().unwrap(), cfg).await?;
                ctx.linkedin_logged_in = true;
            }
            match linkedin::apply_easy(ctx.browser.as_ref().unwrap(), cfg, job).await {
                Ok(msg) => Ok(ApplyResult {
                    status: ApplicationStatus::Submitted,
                    message: msg,
                }),
                Err(e) => Ok(ApplyResult {
                    status: ApplicationStatus::Failed,
                    message: e.to_string(),
                }),
            }
        }
        JobSource::Indeed => {
            ensure_browser(cfg, ctx).await?;
            if !ctx.indeed_logged_in {
                if indeed::IndeedClient::login(ctx.browser.as_ref().unwrap(), cfg)
                    .await
                    .is_ok()
                {
                    ctx.indeed_logged_in = true;
                }
            }
            match indeed::apply_indeed(ctx.browser.as_ref().unwrap(), cfg, job).await {
                Ok(msg) => Ok(ApplyResult {
                    status: ApplicationStatus::Submitted,
                    message: msg,
                }),
                Err(e) => Ok(ApplyResult {
                    status: ApplicationStatus::Failed,
                    message: e.to_string(),
                }),
            }
        }
    }
}

async fn ensure_browser(cfg: &Config, ctx: &mut ApplyContext) -> Result<()> {
    if ctx.browser.is_none() {
        ctx.browser = Some(BrowserSession::connect(&cfg.browser).await?);
    }
    Ok(())
}
