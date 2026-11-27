use anyhow::{Context, Result};
use auto_applicator::config::Config;
use auto_applicator::db::Store;
use auto_applicator::pipeline;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "auto-applicator",
    about = "Fully automatic multi-source job applicator (Greenhouse/Lever/Ashby + LinkedIn + Indeed)"
)]
struct Cli {
    /// Path to config.toml
    #[arg(short, long, default_value = "config.toml")]
    config: PathBuf,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Discover matching jobs and submit applications
    Run {
        /// Discover and record what would be submitted without applying
        #[arg(long)]
        dry_run: bool,
    },
    /// Alias for `run --dry-run`
    DryRun,
    /// Show recent application history / counts
    Status {
        #[arg(long, default_value_t = 30)]
        limit: usize,
    },
    /// Write config.example.toml → config.toml if missing
    Init,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "auto_applicator=info,warn".into()),
        )
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Init => {
            let dest = PathBuf::from("config.toml");
            if dest.exists() {
                println!("config.toml already exists — leaving untouched");
                return Ok(());
            }
            let example = PathBuf::from("config.example.toml");
            std::fs::copy(&example, &dest).with_context(|| {
                format!(
                    "copy {} → {} (run from repo root)",
                    example.display(),
                    dest.display()
                )
            })?;
            println!("Wrote config.toml — edit credentials, boards, and resume_path");
            Ok(())
        }
        Commands::Status { limit } => {
            let cfg = Config::load(&cli.config)?;
            let store = Store::open(&cfg.database_path())?;
            println!("Database: {}", cfg.database_path().display());
            println!("\nCounts by status:");
            for (status, count) in store.counts_by_status()? {
                println!("  {status:>10}  {count}");
            }
            println!("\nRecent applications:");
            for rec in store.list_recent(limit)? {
                println!(
                    "  [{:>9}] {:>10} | {} @ {} | score={} | {}",
                    rec.status.as_str(),
                    rec.source.as_str(),
                    rec.title,
                    rec.company,
                    rec.match_score,
                    rec.url
                );
                if let Some(msg) = rec.message {
                    println!("             note: {msg}");
                }
            }
            Ok(())
        }
        Commands::DryRun => run_pipeline(&cli.config, true).await,
        Commands::Run { dry_run } => run_pipeline(&cli.config, dry_run).await,
    }
}

async fn run_pipeline(config_path: &PathBuf, dry_run: bool) -> Result<()> {
    let cfg = Config::load(config_path)?;
    let store = Store::open(&cfg.database_path())?;
    let stats = pipeline::run(&cfg, &store, dry_run).await?;
    println!(
        "\nDone. discovered={} matched={} submitted={} dry_run={} failed={} skipped={}",
        stats.discovered,
        stats.matched,
        stats.submitted,
        stats.dry_run,
        stats.failed,
        stats.skipped
    );
    if dry_run {
        println!("Dry-run only — no applications were submitted.");
    }
    Ok(())
}
