use crate::config::Config;
use crate::models::{ApplicationStatus, ApplyResult, Job};
use anyhow::{Context, Result, bail};
use reqwest::Client;
use reqwest::multipart::{Form, Part};
use std::fs;

pub async fn apply(cfg: &Config, job: &Job) -> Result<ApplyResult> {
    let board = job
        .board
        .as_deref()
        .context("greenhouse job missing board token")?;
    let url = format!(
        "https://boards-api.greenhouse.io/v1/boards/{board}/jobs/{}",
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

    let form = Form::new()
        .text("first_name", cfg.profile.first_name.clone())
        .text("last_name", cfg.profile.last_name.clone())
        .text("email", cfg.profile.email.clone())
        .text("phone", cfg.profile.phone.clone())
        .text("cover_letter", cover)
        .part("resume", resume_part);

    let client = Client::builder()
        .user_agent("auto-applicator/0.1")
        .build()?;

    let resp = client
        .post(&url)
        .multipart(form)
        .send()
        .await
        .context("greenhouse apply request")?;

    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if status.is_success() {
        Ok(ApplyResult {
            status: ApplicationStatus::Submitted,
            message: format!("greenhouse accepted application ({status})"),
        })
    } else if status.as_u16() == 422 {
        // Validation / required custom questions
        Ok(ApplyResult {
            status: ApplicationStatus::Failed,
            message: format!("greenhouse rejected (validation): {body}"),
        })
    } else {
        bail!("greenhouse apply failed ({status}): {body}");
    }
}
