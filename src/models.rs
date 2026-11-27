use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobSource {
    Greenhouse,
    Lever,
    Ashby,
    LinkedIn,
    Indeed,
}

impl JobSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Greenhouse => "greenhouse",
            Self::Lever => "lever",
            Self::Ashby => "ashby",
            Self::LinkedIn => "linkedin",
            Self::Indeed => "indeed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "greenhouse" => Some(Self::Greenhouse),
            "lever" => Some(Self::Lever),
            "ashby" => Some(Self::Ashby),
            "linkedin" => Some(Self::LinkedIn),
            "indeed" => Some(Self::Indeed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub source: JobSource,
    pub title: String,
    pub company: String,
    pub location: Option<String>,
    pub url: String,
    pub description: String,
    /// Board/company slug needed for ATS apply endpoints
    pub board: Option<String>,
    /// Source-native job/posting id
    pub external_id: String,
    pub easy_apply: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApplicationStatus {
    Queued,
    DryRun,
    Submitted,
    Failed,
    Skipped,
}

impl ApplicationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::DryRun => "dry_run",
            Self::Submitted => "submitted",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "queued" => Some(Self::Queued),
            "dry_run" => Some(Self::DryRun),
            "submitted" => Some(Self::Submitted),
            "failed" => Some(Self::Failed),
            "skipped" => Some(Self::Skipped),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplicationRecord {
    pub job_key: String,
    pub source: JobSource,
    pub title: String,
    pub company: String,
    pub url: String,
    pub status: ApplicationStatus,
    pub match_score: i32,
    pub message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct ApplyResult {
    pub status: ApplicationStatus,
    pub message: String,
}

pub fn job_key(source: JobSource, external_id: &str) -> String {
    format!("{}:{}", source.as_str(), external_id)
}
