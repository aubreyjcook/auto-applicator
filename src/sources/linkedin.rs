use crate::browser::{BrowserSession, exists, wait_click, wait_type};
use crate::config::Config;
use crate::models::{Job, JobSource};
use crate::sources::JobSourceClient;
use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use fantoccini::Locator;
use std::time::Duration;
use tokio::time::sleep;
use urlencoding::encode;

pub struct LinkedInClient {
    // Credentials live in config; session created per discover/apply cycle.
}

impl LinkedInClient {
    pub fn new(_cfg: &Config) -> Result<Self> {
        Ok(Self {})
    }

    pub async fn login(session: &BrowserSession, cfg: &Config) -> Result<()> {
        let c = &session.client;
        c.goto("https://www.linkedin.com/login").await?;
        sleep(Duration::from_secs(2)).await;
        wait_type(c, "#username", &cfg.sources.linkedin.email, 15_000).await?;
        wait_type(c, "#password", &cfg.sources.linkedin.password, 15_000).await?;
        wait_click(c, "button[type=submit]", 10_000).await?;
        sleep(Duration::from_secs(4)).await;

        let url = c.current_url().await?;
        if url.as_str().contains("checkpoint") || url.as_str().contains("challenge") {
            bail!(
                "LinkedIn requires interactive verification (checkpoint). \
                 Re-run with browser.headless = false, complete the challenge, then retry."
            );
        }
        Ok(())
    }

    async fn scrape_search(session: &BrowserSession, cfg: &Config) -> Result<Vec<Job>> {
        let c = &session.client;
        let keywords = cfg.search.keywords.join(" ");
        let location = cfg
            .search
            .locations
            .first()
            .cloned()
            .unwrap_or_else(|| "Remote".into());
        let mut f_al = String::new();
        if cfg.sources.linkedin.easy_apply_only {
            // Easy Apply filter
            f_al.push_str("&f_AL=true");
        }
        let search_url = format!(
            "https://www.linkedin.com/jobs/search/?keywords={}&location={}{}",
            encode(&keywords),
            encode(&location),
            f_al
        );
        c.goto(&search_url).await?;
        sleep(Duration::from_secs(3)).await;

        // Scroll to load cards
        for _ in 0..4 {
            let _ = c
                .execute("window.scrollBy(0, document.body.scrollHeight);", vec![])
                .await;
            sleep(Duration::from_millis(800)).await;
        }

        let cards = c
            .find_all(Locator::Css("a.job-card-list__title--link, a.job-card-container__link"))
            .await
            .unwrap_or_default();

        let mut jobs = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for card in cards.into_iter().take(40) {
            let href = card.attr("href").await?.unwrap_or_default();
            if href.is_empty() {
                continue;
            }
            let url = if href.starts_with("http") {
                href
            } else {
                format!("https://www.linkedin.com{href}")
            };
            let id = url
                .split("currentJobId=")
                .nth(1)
                .and_then(|s| s.split('&').next())
                .or_else(|| {
                    url.split("/view/")
                        .nth(1)
                        .and_then(|s| s.split('/').next())
                        .map(|s| s.trim_end_matches('/'))
                })
                .unwrap_or("")
                .to_string();
            if id.is_empty() || !seen.insert(id.clone()) {
                continue;
            }
            let title = card.text().await.unwrap_or_else(|_| "LinkedIn Job".into());
            jobs.push(Job {
                id: format!("linkedin:{id}"),
                source: JobSource::LinkedIn,
                title: title.trim().to_string(),
                company: "LinkedIn".into(),
                location: Some(location.clone()),
                url: url.split('?').next().unwrap_or(&url).to_string(),
                description: String::new(),
                board: None,
                external_id: id,
                easy_apply: true,
            });
        }
        Ok(jobs)
    }
}

#[async_trait]
impl JobSourceClient for LinkedInClient {
    fn name(&self) -> &'static str {
        "linkedin"
    }

    async fn discover(&self, cfg: &Config) -> Result<Vec<Job>> {
        let session = BrowserSession::connect(&cfg.browser)
            .await
            .context("linkedin browser")?;
        let result = async {
            Self::login(&session, cfg).await?;
            Self::scrape_search(&session, cfg).await
        }
        .await;
        let _ = session.close().await;
        let jobs = result?;
        tracing::info!(count = jobs.len(), "linkedin jobs discovered");
        Ok(jobs)
    }
}

/// Apply to a single Easy Apply listing. Opens its own short-lived session if needed.
pub async fn apply_easy(
    session: &BrowserSession,
    cfg: &Config,
    job: &Job,
) -> Result<String> {
    let c = &session.client;
    c.goto(&job.url).await?;
    sleep(Duration::from_secs(2)).await;

    // Prefer Easy Apply button
    let easy_selectors = [
        "button.jobs-apply-button",
        "button[aria-label*='Easy Apply']",
        ".jobs-apply-button--top-card button",
    ];
    let mut clicked = false;
    for sel in easy_selectors {
        if exists(c, sel).await {
            wait_click(c, sel, 5_000).await?;
            clicked = true;
            break;
        }
    }
    if !clicked {
        bail!("Easy Apply button not found — job may require external apply");
    }

    // Multi-step modal: fill known fields, advance, submit
    for step in 0..8 {
        sleep(Duration::from_millis(900)).await;

        // Phone
        if exists(c, "input[id*='phoneNumber'], input[name*='phone']").await {
            let _ = wait_type(
                c,
                "input[id*='phoneNumber'], input[name*='phone']",
                &cfg.profile.phone,
                3_000,
            )
            .await;
        }

        // Email if present
        if exists(c, "input[type='email']").await {
            let _ = wait_type(c, "input[type='email']", &cfg.profile.email, 3_000).await;
        }

        // Resume upload if file input shown and empty
        if let Ok(file_input) = c.find(Locator::Css("input[type='file']")).await {
            let path = cfg
                .profile
                .resume_path
                .canonicalize()
                .unwrap_or_else(|_| cfg.profile.resume_path.clone());
            let _ = file_input.send_keys(path.to_string_lossy().as_ref()).await;
        }

        // Follow company unchecked if present (best-effort)
        if let Ok(follow) = c
            .find(Locator::Css("label[for*='follow'], input[id*='follow-company']"))
            .await
        {
            let _ = follow.click().await;
        }

        if exists(c, "button[aria-label='Submit application']").await
            || exists(c, "button[aria-label*='Submit application']").await
        {
            let _ = wait_click(c, "button[aria-label*='Submit application']", 5_000).await;
            sleep(Duration::from_secs(2)).await;
            return Ok(format!("linkedin easy apply submitted (step {step})"));
        }

        if exists(c, "button[aria-label='Continue to next step']").await
            || exists(c, "button[aria-label*='Continue']").await
            || exists(c, "button[aria-label*='Review']").await
            || exists(c, "button[aria-label*='Next']").await
        {
            let next_selectors = [
                "button[aria-label='Continue to next step']",
                "button[aria-label*='Review']",
                "button[aria-label*='Next']",
                "button[aria-label*='Continue']",
            ];
            let mut advanced = false;
            for sel in next_selectors {
                if exists(c, sel).await {
                    wait_click(c, sel, 4_000).await?;
                    advanced = true;
                    break;
                }
            }
            if !advanced {
                bail!("could not advance Easy Apply modal");
            }
            continue;
        }

        bail!("stuck in Easy Apply flow without submit/next controls");
    }
    bail!("Easy Apply exceeded max steps without submit");
}
