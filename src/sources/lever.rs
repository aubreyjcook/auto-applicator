use crate::config::Config;
use crate::models::{Job, JobSource};
use crate::sources::JobSourceClient;
use anyhow::{Context, Result};
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;

pub struct LeverClient {
    http: Client,
}

impl LeverClient {
    pub fn new() -> Result<Self> {
        Ok(Self {
            http: Client::builder()
                .user_agent("auto-applicator/0.1")
                .build()?,
        })
    }
}

#[derive(Debug, Deserialize)]
struct LeverJob {
    id: String,
    text: String,
    #[serde(default, rename = "descriptionPlain")]
    description_plain: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(rename = "hostedUrl")]
    hosted_url: String,
    #[serde(default)]
    categories: LeverCategories,
    #[serde(default, rename = "applyUrl")]
    apply_url: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct LeverCategories {
    location: Option<String>,
}

#[async_trait]
impl JobSourceClient for LeverClient {
    fn name(&self) -> &'static str {
        "lever"
    }

    async fn discover(&self, cfg: &Config) -> Result<Vec<Job>> {
        let mut out = Vec::new();
        for company in &cfg.sources.ats.lever_companies {
            let url = format!("https://api.lever.co/v0/postings/{company}?mode=json");
            let resp = self
                .http
                .get(&url)
                .send()
                .await
                .with_context(|| format!("lever fetch {company}"))?;
            if !resp.status().is_success() {
                tracing::warn!(company = %company, status = %resp.status(), "lever fetch failed");
                continue;
            }
            let jobs: Vec<LeverJob> = resp
                .json()
                .await
                .with_context(|| format!("lever decode {company}"))?;
            for j in jobs {
                let description = j
                    .description_plain
                    .or(j.description)
                    .unwrap_or_default();
                out.push(Job {
                    id: format!("lever:{company}:{}", j.id),
                    source: JobSource::Lever,
                    title: j.text,
                    company: company.clone(),
                    location: j.categories.location,
                    url: j.apply_url.unwrap_or(j.hosted_url),
                    description,
                    board: Some(company.clone()),
                    external_id: j.id,
                    easy_apply: true,
                });
            }
            tracing::info!(company = %company, "lever jobs loaded");
        }
        Ok(out)
    }
}
