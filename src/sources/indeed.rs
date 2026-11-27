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

pub struct IndeedClient;

impl IndeedClient {
    pub fn new(_cfg: &Config) -> Result<Self> {
        Ok(Self)
    }

    pub async fn login(session: &BrowserSession, cfg: &Config) -> Result<()> {
        let c = &session.client;
        c.goto("https://secure.indeed.com/auth").await?;
        sleep(Duration::from_secs(2)).await;

        // Email-first auth flow
        if exists(c, "input[type='email'], #ifl-InputFormField-3").await {
            let email_sel = if exists(c, "input[type='email']").await {
                "input[type='email']"
            } else {
                "input[name='__email']"
            };
            let _ = wait_type(c, email_sel, &cfg.sources.indeed.email, 10_000).await;
            if exists(c, "button[type='submit']").await {
                let _ = wait_click(c, "button[type='submit']", 5_000).await;
                sleep(Duration::from_secs(2)).await;
            }
        }

        if exists(c, "input[type='password']").await {
            wait_type(
                c,
                "input[type='password']",
                &cfg.sources.indeed.password,
                10_000,
            )
            .await?;
            wait_click(c, "button[type='submit']", 5_000).await?;
            sleep(Duration::from_secs(3)).await;
        }

        let url = c.current_url().await?;
        if url.as_str().contains("challenge") || url.as_str().contains("captcha") {
            bail!(
                "Indeed requires interactive verification. \
                 Set browser.headless = false, complete the challenge, then retry."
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
        let url = format!(
            "https://www.indeed.com/jobs?q={}&l={}",
            encode(&keywords),
            encode(&location)
        );
        c.goto(&url).await?;
        sleep(Duration::from_secs(3)).await;

        for _ in 0..3 {
            let _ = c
                .execute("window.scrollBy(0, document.body.scrollHeight);", vec![])
                .await;
            sleep(Duration::from_millis(700)).await;
        }

        let cards = c
            .find_all(Locator::Css("a.jcs-JobTitle, h2.jobTitle a"))
            .await
            .unwrap_or_default();

        let mut jobs = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for card in cards.into_iter().take(40) {
            let href = card.attr("href").await?.unwrap_or_default();
            if href.is_empty() {
                continue;
            }
            let full = if href.starts_with("http") {
                href
            } else {
                format!("https://www.indeed.com{href}")
            };
            let jk = full
                .split("jk=")
                .nth(1)
                .and_then(|s| s.split('&').next())
                .unwrap_or("")
                .to_string();
            if jk.is_empty() || !seen.insert(jk.clone()) {
                continue;
            }
            let title = card.text().await.unwrap_or_else(|_| "Indeed Job".into());
            jobs.push(Job {
                id: format!("indeed:{jk}"),
                source: JobSource::Indeed,
                title: title.trim().to_string(),
                company: "Indeed".into(),
                location: Some(location.clone()),
                url: format!("https://www.indeed.com/viewjob?jk={jk}"),
                description: String::new(),
                board: None,
                external_id: jk,
                easy_apply: true,
            });
        }
        Ok(jobs)
    }
}

#[async_trait]
impl JobSourceClient for IndeedClient {
    fn name(&self) -> &'static str {
        "indeed"
    }

    async fn discover(&self, cfg: &Config) -> Result<Vec<Job>> {
        let session = BrowserSession::connect(&cfg.browser)
            .await
            .context("indeed browser")?;
        let result = async {
            // Login is best-effort; search works logged-out but apply needs auth
            if let Err(e) = Self::login(&session, cfg).await {
                tracing::warn!(error = %e, "indeed login skipped/failed; continuing search");
            }
            Self::scrape_search(&session, cfg).await
        }
        .await;
        let _ = session.close().await;
        let jobs = result?;
        tracing::info!(count = jobs.len(), "indeed jobs discovered");
        Ok(jobs)
    }
}

pub async fn apply_indeed(
    session: &BrowserSession,
    cfg: &Config,
    job: &Job,
) -> Result<String> {
    let c = &session.client;
    c.goto(&job.url).await?;
    sleep(Duration::from_secs(2)).await;

    let apply_selectors = [
        "button#indeedApplyButton",
        "button[aria-label*='Apply now']",
        ".ia-IndeedApplyButton button",
        "button.jobsearch-IndeedApplyButton-newDesign",
    ];
    let mut clicked = false;
    for sel in apply_selectors {
        if exists(c, sel).await {
            wait_click(c, sel, 5_000).await?;
            clicked = true;
            break;
        }
    }
    if !clicked {
        bail!("Indeed Apply button not found — may be external employer apply");
    }

    sleep(Duration::from_secs(2)).await;

    for step in 0..10 {
        sleep(Duration::from_millis(900)).await;

        if exists(c, "input[type='file']").await {
            if let Ok(file_input) = c.find(Locator::Css("input[type='file']")).await {
                let path = cfg
                    .profile
                    .resume_path
                    .canonicalize()
                    .unwrap_or_else(|_| cfg.profile.resume_path.clone());
                let _ = file_input.send_keys(path.to_string_lossy().as_ref()).await;
            }
        }

        for (sel, val) in [
            ("input[name*='name'], input[id*='name']", cfg.profile.full_name.as_str()),
            ("input[type='email'], input[name*='email']", cfg.profile.email.as_str()),
            ("input[type='tel'], input[name*='phone']", cfg.profile.phone.as_str()),
        ] {
            if exists(c, sel).await {
                let _ = wait_type(c, sel, val, 2_000).await;
            }
        }

        let submit_sels = [
            "button[aria-label*='Submit']",
            "button[data-testid*='submit']",
        ];
        for sel in submit_sels {
            if exists(c, sel).await {
                wait_click(c, sel, 4_000).await?;
                sleep(Duration::from_secs(2)).await;
                return Ok(format!("indeed apply submitted (step {step})"));
            }
        }
        if let Ok(el) = c.find(Locator::Css("button.ia-continueButton")).await {
            let t = el.text().await.unwrap_or_default().to_lowercase();
            if t.contains("submit") {
                el.click().await?;
                sleep(Duration::from_secs(2)).await;
                return Ok(format!("indeed apply submitted (step {step})"));
            }
        }

        let cont_sels = [
            "button.ia-continueButton",
            "button[aria-label*='Continue']",
            "button[data-testid='continue-button']",
        ];
        let mut advanced = false;
        for sel in cont_sels {
            if exists(c, sel).await {
                wait_click(c, sel, 4_000).await?;
                advanced = true;
                break;
            }
        }
        if !advanced {
            bail!("could not advance Indeed apply flow");
        }
    }
    bail!("Indeed apply exceeded max steps without submit");
}
