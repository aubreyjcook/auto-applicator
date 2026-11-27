use crate::models::{ApplicationRecord, ApplicationStatus, Job, JobSource, job_key};
use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{Connection, params};
use std::path::Path;

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create db dir {}", parent.display()))?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("open sqlite {}", path.display()))?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<()> {
        self.conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS applications (
                job_key TEXT PRIMARY KEY,
                source TEXT NOT NULL,
                title TEXT NOT NULL,
                company TEXT NOT NULL,
                url TEXT NOT NULL,
                status TEXT NOT NULL,
                match_score INTEGER NOT NULL DEFAULT 0,
                message TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_applications_status ON applications(status);
            CREATE INDEX IF NOT EXISTS idx_applications_source ON applications(source);
            "#,
        )?;
        Ok(())
    }

    pub fn already_handled(&self, job: &Job) -> Result<bool> {
        let key = job_key(job.source, &job.external_id);
        let mut stmt = self
            .conn
            .prepare("SELECT status FROM applications WHERE job_key = ?1")?;
        let status: Option<String> = stmt
            .query_row(params![key], |row| row.get(0))
            .optional()?;
        Ok(matches!(
            status.as_deref(),
            Some("submitted") | Some("dry_run") | Some("queued")
        ))
    }

    pub fn upsert(
        &self,
        job: &Job,
        status: ApplicationStatus,
        match_score: i32,
        message: Option<&str>,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let key = job_key(job.source, &job.external_id);
        self.conn.execute(
            r#"
            INSERT INTO applications
                (job_key, source, title, company, url, status, match_score, message, created_at, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)
            ON CONFLICT(job_key) DO UPDATE SET
                status = excluded.status,
                match_score = excluded.match_score,
                message = excluded.message,
                updated_at = excluded.updated_at
            "#,
            params![
                key,
                job.source.as_str(),
                job.title,
                job.company,
                job.url,
                status.as_str(),
                match_score,
                message,
                now,
            ],
        )?;
        Ok(())
    }

    pub fn list_recent(&self, limit: usize) -> Result<Vec<ApplicationRecord>> {
        let mut stmt = self.conn.prepare(
            r#"
            SELECT job_key, source, title, company, url, status, match_score, message, created_at, updated_at
            FROM applications
            ORDER BY updated_at DESC
            LIMIT ?1
            "#,
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            let source_s: String = row.get(1)?;
            let status_s: String = row.get(5)?;
            let created: String = row.get(8)?;
            let updated: String = row.get(9)?;
            Ok(ApplicationRecord {
                job_key: row.get(0)?,
                source: JobSource::parse(&source_s).unwrap_or(JobSource::Greenhouse),
                title: row.get(2)?,
                company: row.get(3)?,
                url: row.get(4)?,
                status: ApplicationStatus::parse(&status_s).unwrap_or(ApplicationStatus::Failed),
                match_score: row.get(6)?,
                message: row.get(7)?,
                created_at: created.parse().unwrap_or_else(|_| Utc::now()),
                updated_at: updated.parse().unwrap_or_else(|_| Utc::now()),
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn counts_by_status(&self) -> Result<Vec<(String, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT status, COUNT(*) FROM applications GROUP BY status ORDER BY status",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }
}

trait OptionalExt<T> {
    fn optional(self) -> Result<Option<T>>;
}

impl<T> OptionalExt<T> for std::result::Result<T, rusqlite::Error> {
    fn optional(self) -> Result<Option<T>> {
        match self {
            Ok(v) => Ok(Some(v)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
}
