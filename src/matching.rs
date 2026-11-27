use crate::config::Search;
use crate::models::Job;

/// Case-insensitive keyword hit count in title + description + location.
pub fn match_score(job: &Job, search: &Search) -> i32 {
    let hay = format!(
        "{} {} {}",
        job.title,
        job.description,
        job.location.as_deref().unwrap_or("")
    )
    .to_lowercase();

    for excl in &search.exclude_keywords {
        if hay.contains(&excl.to_lowercase()) {
            return 0;
        }
    }

    let mut score = 0i32;
    for kw in &search.keywords {
        let k = kw.to_lowercase();
        if hay.contains(&k) {
            score += 1;
            // Title hits weigh more
            if job.title.to_lowercase().contains(&k) {
                score += 1;
            }
        }
    }
    score
}

pub fn passes_filter(job: &Job, search: &Search) -> bool {
    match_score(job, search) >= search.min_match_score
}
