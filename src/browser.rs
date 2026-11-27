use crate::config::Browser as BrowserConfig;
use anyhow::{Context, Result, bail};
use fantoccini::Client;
use fantoccini::ClientBuilder;
use serde_json::json;
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use tokio::time::sleep;

pub struct BrowserSession {
    pub client: Client,
    chromedriver: Option<Child>,
}

impl BrowserSession {
    pub async fn connect(cfg: &BrowserConfig) -> Result<Self> {
        let mut chromedriver = None;
        if let Some(path) = &cfg.chromedriver_path {
            let child = Command::new(path)
                .arg("--port=9515")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .with_context(|| format!("spawn chromedriver at {}", path.display()))?;
            chromedriver = Some(child);
            sleep(Duration::from_secs(1)).await;
        }

        let mut caps = serde_json::Map::new();
        let mut chrome_opts = serde_json::Map::new();
        let mut args = vec![
            "--disable-blink-features=AutomationControlled".to_string(),
            "--no-sandbox".to_string(),
            "--disable-dev-shm-usage".to_string(),
            "--window-size=1400,900".to_string(),
        ];
        if cfg.headless {
            args.push("--headless=new".to_string());
        }
        chrome_opts.insert("args".to_string(), json!(args));
        caps.insert("goog:chromeOptions".to_string(), json!(chrome_opts));

        let client = ClientBuilder::native()
            .capabilities(caps)
            .connect(&cfg.webdriver_url)
            .await
            .with_context(|| {
                format!(
                    "connect to WebDriver at {} — start chromedriver or set browser.chromedriver_path",
                    cfg.webdriver_url
                )
            })?;

        Ok(Self {
            client,
            chromedriver,
        })
    }

    pub async fn close(mut self) -> Result<()> {
        if let Err(e) = self.client.close().await {
            tracing::warn!(error = %e, "browser close error");
        }
        if let Some(mut child) = self.chromedriver.take() {
            let _ = child.kill();
        }
        Ok(())
    }
}

pub async fn wait_click(client: &Client, selector: &str, timeout_ms: u64) -> Result<()> {
    let deadline = tokio::time::Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        match client.find(fantoccini::Locator::Css(selector)).await {
            Ok(el) => {
                el.click().await.context("click element")?;
                return Ok(());
            }
            Err(_) if tokio::time::Instant::now() < deadline => {
                sleep(Duration::from_millis(250)).await;
            }
            Err(e) => bail!("element not found ({selector}): {e}"),
        }
    }
}

pub async fn wait_type(client: &Client, selector: &str, text: &str, timeout_ms: u64) -> Result<()> {
    let deadline = tokio::time::Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        match client.find(fantoccini::Locator::Css(selector)).await {
            Ok(el) => {
                let _ = el.clear().await;
                el.send_keys(text).await.context("type into element")?;
                return Ok(());
            }
            Err(_) if tokio::time::Instant::now() < deadline => {
                sleep(Duration::from_millis(250)).await;
            }
            Err(e) => bail!("input not found ({selector}): {e}"),
        }
    }
}

pub async fn exists(client: &Client, selector: &str) -> bool {
    client
        .find(fantoccini::Locator::Css(selector))
        .await
        .is_ok()
}
