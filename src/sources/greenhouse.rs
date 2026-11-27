use crate::config::Config;
use crate::models::{Job, JobSource};
use crate::sources::JobSourceClient;
use anyhow::{Context, Result};
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;

pub struct GreenhouseClient {
    http: Client,
}

impl GreenhouseClient {
    pub fn new() -> Result<Self> {
        Ok(Self {
            http: Client::builder()
                .user_agent("auto-applicator/0.1")
                .build()?,
        })
    }
}

#[derive(Debug, Deserialize)]
struct JobsResponse {
    jobs: Vec<GhJob>,
}

#[derive(Debug, Deserialize)]
struct GhJob {
    id: i64,
    title: String,
    absolute_url: String,
    location: Option<GhLocation>,
    content: Option<String>,
    #[serde(default)]
    company_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhLocation {
    name: Option<String>,
}

#[async_trait]
impl JobSourceClient for GreenhouseClient {
    fn name(&self) -> &'static str {
        "greenhouse"
    }

    async fn discover(&self, cfg: &Config) -> Result<Vec<Job>> {
        let mut out = Vec::new();
        for board in &cfg.sources.ats.greenhouse_boards {
            let url = format!(
                "https://boards-api.greenhouse.io/v1/boards/{board}/jobs?content=true"
            );
            let resp = self
                .http
                .get(&url)
                .send()
                .await
                .with_context(|| format!("greenhouse fetch {board}"))?;
            if !resp.status().is_success() {
                tracing::warn!(board = %board, status = %resp.status(), "greenhouse board fetch failed");
                continue;
            }
            let payload: JobsResponse = resp.json().await.with_context(|| {
                format!("greenhouse decode {board}")
            })?;
            for j in payload.jobs {
                out.push(Job {
                    id: format!("greenhouse:{board}:{}", j.id),
                    source: JobSource::Greenhouse,
                    title: j.title,
                    company: j
                        .company_name
                        .unwrap_or_else(|| board.to_string()),
                    location: j.location.and_then(|l| l.name),
                    url: j.absolute_url,
                    description: j.content.unwrap_or_default(),
                    board: Some(board.clone()),
                    external_id: j.id.to_string(),
                    easy_apply: true,
                });
            }
            tracing::info!(board = %board, count = out.len(), "greenhouse jobs loaded");
        }
        Ok(out)
    }
}
