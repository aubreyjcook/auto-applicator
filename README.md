# auto-applicator

Fully automatic Rust job applicator for:

- **ATS boards** — Greenhouse, Lever, Ashby (HTTP job-board APIs)
- **LinkedIn Easy Apply** — Chrome WebDriver automation
- **Indeed Apply** — Chrome WebDriver automation

It discovers jobs from enabled sources, scores them against your keywords, skips anything already in the local SQLite DB, submits applications (or dry-runs), and rate-limits between sends.

> Automating LinkedIn/Indeed may violate their terms of service and can trigger account checkpoints/CAPTCHAs. Prefer ATS boards where possible, use delays, and expect occasional manual verification (`browser.headless = false`).

## Quick start

```bash
# 1. Build
cargo build --release

# 2. Configure
cp config.example.toml config.toml
# edit profile, search keywords, ATS board slugs, resume_path

# 3. Drop your resume next to the config (path must match profile.resume_path)
#    e.g. ./resume.pdf

# 4. Dry-run (no submissions)
cargo run -- dry-run

# 5. Fully automatic apply
cargo run -- run
```

### CLI

| Command | Purpose |
|---------|---------|
| `auto-applicator init` | Copy `config.example.toml` → `config.toml` |
| `auto-applicator dry-run` | Discover + match + record without submitting |
| `auto-applicator run` | Fully automatic apply |
| `auto-applicator run --dry-run` | Same as `dry-run` |
| `auto-applicator status` | Show DB counts and recent applications |

Logs respect `RUST_LOG` (default `auto_applicator=info`).

## Configuration

See [`config.example.toml`](config.example.toml).

**ATS boards** — set company board tokens/slugs:

- Greenhouse: `https://boards.greenhouse.io/{token}` → `greenhouse_boards = ["token"]`
- Lever: `https://jobs.lever.co/{company}` → `lever_companies = ["company"]`
- Ashby: `https://jobs.ashbyhq.com/{board}` → `ashby_boards = ["board"]`

**LinkedIn / Indeed** — set `enabled = true`, credentials (or env overrides), and run ChromeDriver:

```bash
# download chromedriver matching your Chrome version, then:
chromedriver --port=9515
```

Optional env overrides:

- `AUTO_APPLICATOR_EMAIL`
- `AUTO_APPLICATOR_RESUME`
- `AUTO_APPLICATOR_LINKEDIN_EMAIL` / `AUTO_APPLICATOR_LINKEDIN_PASSWORD`
- `AUTO_APPLICATOR_INDEED_EMAIL` / `AUTO_APPLICATOR_INDEED_PASSWORD`

## How it works

```
discover (ATS APIs + browser scrapers)
    → keyword / exclude filter
    → skip already-handled (SQLite)
    → apply (multipart ATS POST or Easy Apply / Indeed Apply UI)
    → record status + jitter delay
```

Application history defaults to `%APPDATA%/auto-applicator/applications.db` on Windows (or `storage.database_path` in config).

## Limits you should expect

- Greenhouse/Lever/Ashby postings with **required custom questions** often return validation errors; those are stored as `failed`.
- LinkedIn/Indeed DOM selectors change; when apply flows break, update selectors in `src/sources/linkedin.rs` / `indeed.rs`.
- Checkpoints, CAPTCHAs, and 2FA require a headed browser and manual completion.

## License

GPL-3.0 — see [LICENSE](LICENSE).
