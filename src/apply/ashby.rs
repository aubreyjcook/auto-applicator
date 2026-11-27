use crate::config::Config;
use crate::models::{ApplicationStatus, ApplyResult, Job};
use anyhow::{Context, Result};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use reqwest::Client;
use serde_json::json;
use std::fs;
use std::path::Path;

/// Ashby public boards typically require their application form API.
/// We submit candidate details + resume when possible; boards with heavy
/// custom questionnaires may reject automated payloads (recorded as failed).
pub async fn apply(cfg: &Config, job: &Job) -> Result<ApplyResult> {
    let board = job
        .board
        .as_deref()
        .context("ashby job missing board")?;

    let client = Client::builder()
        .user_agent("auto-applicator/0.1")
        .build()?;

    let form_url = format!(
        "https://api.ashbyhq.com/posting-api/job-board/{board}/application-form?jobPostingId={}",
        job.external_id
    );

    let form_resp = client.get(&form_url).send().await;
    let form_ok = match form_resp {
        Ok(r) if r.status().is_success() => Some(r.text().await.unwrap_or_default()),
        Ok(r) => {
            tracing::debug!(status = %r.status(), "ashby form fetch non-success");
            None
        }
        Err(e) => {
            tracing::debug!(error = %e, "ashby form fetch error");
            None
        }
    };

    let resume_b64 = B64.encode(fs::read(&cfg.profile.resume_path)?);
    let filename = file_name(&cfg.profile.resume_path);
    let cover = cfg.render_cover_letter(&job.title, &job.company);

    let submit_url =
        format!("https://api.ashbyhq.com/posting-api/job-board/{board}/application");

    let payload = json!({
        "jobPostingId": job.external_id,
        "candidate": {
            "name": cfg.profile.full_name,
            "email": cfg.profile.email,
            "phoneNumber": cfg.profile.phone,
            "linkedInUrl": cfg.profile.linkedin_url,
            "website": cfg.profile.portfolio_url,
        },
        "resume": {
            "filename": filename,
            "content": resume_b64,
        },
        "coverLetter": cover,
        "applicationForm": form_ok,
    });

    let resp = client
        .post(&submit_url)
        .json(&payload)
        .send()
        .await
        .context("ashby apply request")?;

    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if status.is_success() {
        Ok(ApplyResult {
            status: ApplicationStatus::Submitted,
            message: format!("ashby accepted application ({status})"),
        })
    } else {
        Ok(ApplyResult {
            status: ApplicationStatus::Failed,
            message: format!("ashby apply failed ({status}): {body}"),
        })
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("resume.pdf")
        .to_string()
}
