pub mod ashby;
pub mod greenhouse;
pub mod indeed;
pub mod lever;
pub mod linkedin;

use crate::config::Config;
use crate::models::Job;
use anyhow::Result;
use async_trait::async_trait;

#[async_trait]
pub trait JobSourceClient: Send + Sync {
    fn name(&self) -> &'static str;
    async fn discover(&self, cfg: &Config) -> Result<Vec<Job>>;
}

pub async fn discover_all(cfg: &Config) -> Result<Vec<Job>> {
    let mut jobs = Vec::new();

    if cfg.sources.ats.enabled {
        let gh = greenhouse::GreenhouseClient::new()?;
        jobs.extend(gh.discover(cfg).await?);
        let lever = lever::LeverClient::new()?;
        jobs.extend(lever.discover(cfg).await?);
        let ashby = ashby::AshbyClient::new()?;
        jobs.extend(ashby.discover(cfg).await?);
    }

    if cfg.sources.linkedin.enabled {
        let li = linkedin::LinkedInClient::new(cfg)?;
        jobs.extend(li.discover(cfg).await?);
    }

    if cfg.sources.indeed.enabled {
        let indeed = indeed::IndeedClient::new(cfg)?;
        jobs.extend(indeed.discover(cfg).await?);
    }

    Ok(jobs)
}
