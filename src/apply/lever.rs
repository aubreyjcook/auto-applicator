use crate::config::Config;
use crate::models::{ApplicationStatus, ApplyResult, Job};
use anyhow::{Context, Result, bail};
use reqwest::Client;
use reqwest::multipart::{Form, Part};
use std::fs;

pub async fn apply(cfg: &Config, job: &Job) -> Result<ApplyResult> {
    let company = job
        .board
        .as_deref()
        .context("lever job missing company slug")?;
    let url = format!(
        "https://api.lever.co/v0/postings/{company}/{}/apply",
        job.external_id
    );

    let resume_bytes = fs::read(&cfg.profile.resume_path).context("read resume")?;
    let filename = cfg
        .profile
        .resume_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("resume.pdf")
        .to_string();
    let cover = cfg.render_cover_letter(&job.title, &job.company);

    let resume_part = Part::bytes(resume_bytes)
        .file_name(filename)
        .mime_str("application/pdf")?;

    let mut form = Form::new()
        .text("name", cfg.profile.full_name.clone())
        .text("email", cfg.profile.email.clone())
        .text("phone", cfg.profile.phone.clone())
        .text("org", cfg.profile.location.clone())
        .text("comments", cover)
        .text("silent", "true")
        .part("resume", resume_part);

    if !cfg.profile.linkedin_url.is_empty() {
        form = form.text("urls[LinkedIn]", cfg.profile.linkedin_url.clone());
    }
    if !cfg.profile.portfolio_url.is_empty() {
        form = form.text("urls[Portfolio]", cfg.profile.portfolio_url.clone());
    }

    let client = Client::builder()
        .user_agent("auto-applicator/0.1")
        .build()?;

    let resp = client
        .post(&url)
        .multipart(form)
        .send()
        .await
        .context("lever apply request")?;

    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if status.is_success() {
        Ok(ApplyResult {
            status: ApplicationStatus::Submitted,
            message: format!("lever accepted application ({status})"),
        })
    } else {
        bail!("lever apply failed ({status}): {body}");
    }
}
