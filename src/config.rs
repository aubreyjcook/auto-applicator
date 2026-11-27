use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub profile: Profile,
    pub search: Search,
    pub sources: Sources,
    #[serde(default)]
    pub browser: Browser,
    #[serde(default)]
    pub storage: Storage,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Profile {
    pub full_name: String,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub linkedin_url: String,
    #[serde(default)]
    pub portfolio_url: String,
    pub resume_path: PathBuf,
    #[serde(default)]
    pub cover_letter_template: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Search {
    pub keywords: Vec<String>,
    #[serde(default)]
    pub locations: Vec<String>,
    #[serde(default = "default_min_match")]
    pub min_match_score: i32,
    #[serde(default)]
    pub exclude_keywords: Vec<String>,
    #[serde(default = "default_max_apps")]
    pub max_applications_per_run: usize,
    #[serde(default = "default_delay_min")]
    pub delay_seconds_min: u64,
    #[serde(default = "default_delay_max")]
    pub delay_seconds_max: u64,
}

fn default_min_match() -> i32 {
    1
}
fn default_max_apps() -> usize {
    25
}
fn default_delay_min() -> u64 {
    8
}
fn default_delay_max() -> u64 {
    20
}

#[derive(Debug, Clone, Deserialize)]
pub struct Sources {
    #[serde(default)]
    pub ats: AtsSources,
    #[serde(default)]
    pub linkedin: LinkedInSource,
    #[serde(default)]
    pub indeed: IndeedSource,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct AtsSources {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub greenhouse_boards: Vec<String>,
    #[serde(default)]
    pub lever_companies: Vec<String>,
    #[serde(default)]
    pub ashby_boards: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct LinkedInSource {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub password: String,
    #[serde(default = "default_true")]
    pub easy_apply_only: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct IndeedSource {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub password: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Browser {
    #[serde(default = "default_webdriver")]
    pub webdriver_url: String,
    #[serde(default = "default_true")]
    pub headless: bool,
    #[serde(default)]
    pub chromedriver_path: Option<PathBuf>,
}

impl Default for Browser {
    fn default() -> Self {
        Self {
            webdriver_url: default_webdriver(),
            headless: true,
            chromedriver_path: None,
        }
    }
}

fn default_webdriver() -> String {
    "http://localhost:9515".into()
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Storage {
    #[serde(default)]
    pub database_path: Option<PathBuf>,
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let raw = fs::read_to_string(path)
            .with_context(|| format!("failed to read config at {}", path.display()))?;
        let mut cfg: Config = toml::from_str(&raw).context("invalid config.toml")?;
        cfg.apply_env_overrides();
        cfg.validate()?;
        Ok(cfg)
    }

    fn apply_env_overrides(&mut self) {
        if let Ok(v) = std::env::var("AUTO_APPLICATOR_EMAIL") {
            self.profile.email = v;
        }
        if let Ok(v) = std::env::var("AUTO_APPLICATOR_LINKEDIN_EMAIL") {
            self.sources.linkedin.email = v;
        }
        if let Ok(v) = std::env::var("AUTO_APPLICATOR_LINKEDIN_PASSWORD") {
            self.sources.linkedin.password = v;
        }
        if let Ok(v) = std::env::var("AUTO_APPLICATOR_INDEED_EMAIL") {
            self.sources.indeed.email = v;
        }
        if let Ok(v) = std::env::var("AUTO_APPLICATOR_INDEED_PASSWORD") {
            self.sources.indeed.password = v;
        }
        if let Ok(v) = std::env::var("AUTO_APPLICATOR_RESUME") {
            self.profile.resume_path = PathBuf::from(v);
        }
    }

    fn validate(&self) -> Result<()> {
        if !self.profile.resume_path.exists() {
            bail!(
                "resume not found at {} — set profile.resume_path",
                self.profile.resume_path.display()
            );
        }
        if self.search.keywords.is_empty() {
            bail!("search.keywords must not be empty");
        }
        if self.search.delay_seconds_max < self.search.delay_seconds_min {
            bail!("delay_seconds_max must be >= delay_seconds_min");
        }
        if self.sources.linkedin.enabled
            && (self.sources.linkedin.email.is_empty() || self.sources.linkedin.password.is_empty())
        {
            bail!("LinkedIn enabled but email/password missing");
        }
        if self.sources.indeed.enabled
            && (self.sources.indeed.email.is_empty() || self.sources.indeed.password.is_empty())
        {
            bail!("Indeed enabled but email/password missing");
        }
        Ok(())
    }

    pub fn database_path(&self) -> PathBuf {
        if let Some(p) = &self.storage.database_path {
            return p.clone();
        }
        let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("auto-applicator").join("applications.db")
    }

    pub fn render_cover_letter(&self, title: &str, company: &str) -> String {
        self.profile
            .cover_letter_template
            .replace("{{title}}", title)
            .replace("{{company}}", company)
            .replace("{{full_name}}", &self.profile.full_name)
            .replace("{{email}}", &self.profile.email)
            .replace("{{phone}}", &self.profile.phone)
    }
}
