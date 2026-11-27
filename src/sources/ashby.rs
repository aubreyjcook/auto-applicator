use crate::config::Config;
use crate::models::{Job, JobSource};
use crate::sources::JobSourceClient;
use anyhow::{Context, Result};
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;

pub struct AshbyClient {
    http: Client,
}

impl AshbyClient {
    pub fn new() -> Result<Self> {
        Ok(Self {
            http: Client::builder()
                .user_agent("auto-applicator/0.1")
                .build()?,
        })
    }
}

#[derive(Debug, Deserialize)]
struct AshbyResponse {
    jobs: Vec<AshbyJob>,
}

#[derive(Debug, Deserialize)]
struct AshbyJob {
    id: String,
    title: String,
    #[serde(default)]
    location: Option<String>,
    #[serde(rename = "jobUrl")]
    job_url: String,
    #[serde(default, rename = "descriptionHtml")]
    description_html: Option<String>,
    #[serde(default, rename = "descriptionPlain")]
    description_plain: Option<String>,
    #[serde(default, rename = "isRemote")]
    is_remote: Option<bool>,
}

#[async_trait]
impl JobSourceClient for AshbyClient {
    fn name(&self) -> &'static str {
        "ashby"
    }

    async fn discover(&self, cfg: &Config) -> Result<Vec<Job>> {
        let mut out = Vec::new();
        for board in &cfg.sources.ats.ashby_boards {
            let url = format!(
                "https://api.ashbyhq.com/posting-api/job-board/{board}?includeCompensation=true"
            );
            let resp = self
                .http
                .get(&url)
                .send()
                .await
                .with_context(|| format!("ashby fetch {board}"))?;
            if !resp.status().is_success() {
                tracing::warn!(board = %board, status = %resp.status(), "ashby fetch failed");
                continue;
            }
            let payload: AshbyResponse = resp
                .json()
                .await
                .with_context(|| format!("ashby decode {board}"))?;
            for j in payload.jobs {
                let mut location = j.location.unwrap_or_default();
                if j.is_remote.unwrap_or(false) && !location.to_lowercase().contains("remote") {
                    if location.is_empty() {
                        location = "Remote".into();
                    } else {
                        location = format!("{location} (Remote)");
                    }
                }
                out.push(Job {
                    id: format!("ashby:{board}:{}", j.id),
                    source: JobSource::Ashby,
                    title: j.title,
                    company: board.clone(),
                    location: if location.is_empty() {
                        None
                    } else {
                        Some(location)
                    },
                    url: j.job_url,
                    description: j
                        .description_plain
                        .or(j.description_html)
                        .unwrap_or_default(),
                    board: Some(board.clone()),
                    external_id: j.id,
                    easy_apply: true,
                });
            }
            tracing::info!(board = %board, "ashby jobs loaded");
        }
        Ok(out)
    }
}
