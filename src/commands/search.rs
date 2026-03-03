use futures::future::join_all;
use serde_json::json;

use crate::apis;
use crate::models::{CommandOutcome, Paper, Source};
use crate::utils::normalize::sanitize_text;
use crate::utils::similarity::string_similarity;
use crate::{AppContext, RefcheckError, Result};

pub async fn run_search(
    context: &AppContext,
    query: &str,
    sources: &[Source],
    limit: usize,
) -> Result<CommandOutcome> {
    let query = sanitize_text(query);
    if query.is_empty() {
        return Err(RefcheckError::InvalidInput(
            "query cannot be empty".to_string(),
        ));
    }
    let (results, warnings) = collect_sources(context, sources, limit, &query, false).await;
    let text = format_search_text("Search", &query, &results, &warnings);
    Ok(CommandOutcome::new(
        json!({
            "query": query,
            "count": results.len(),
            "results": results,
            "warnings": warnings,
        }),
        text,
    ))
}

pub async fn run_search_author(
    context: &AppContext,
    author: &str,
    sources: &[Source],
    limit: usize,
) -> Result<CommandOutcome> {
    let author = sanitize_text(author);
    if author.is_empty() {
        return Err(RefcheckError::InvalidInput(
            "author cannot be empty".to_string(),
        ));
    }
    let (results, warnings) = collect_sources(context, sources, limit, &author, true).await;
    let text = format_search_text("Author search", &author, &results, &warnings);
    Ok(CommandOutcome::new(
        json!({
            "author": author,
            "count": results.len(),
            "results": results,
            "warnings": warnings,
        }),
        text,
    ))
}

async fn collect_sources(
    context: &AppContext,
    sources: &[Source],
    limit: usize,
    query: &str,
    author_mode: bool,
) -> (Vec<Paper>, Vec<String>) {
    let tasks = sources.iter().copied().map(|source| {
        let context = context.clone();
        let query = query.to_string();
        async move {
            if author_mode {
                apis::search_author_by_source(&context, source, &query, limit)
                    .await
                    .map(|result| (source, result))
            } else {
                apis::search_by_source(&context, source, &query, limit)
                    .await
                    .map(|result| (source, result))
            }
        }
    });
    let mut papers = Vec::new();
    let mut warnings = Vec::new();

    for result in join_all(tasks).await {
        match result {
            Ok((_source, mut source_results)) => {
                for paper in &mut source_results {
                    let score = string_similarity(query, &paper.title);
                    paper.score = Some(paper.score.unwrap_or(0.0).max(score));
                }
                papers.extend(source_results);
            }
            Err(error) => {
                warnings.push(error.to_string());
            }
        }
    }
    let mut deduped = apis::dedupe_papers(papers);
    deduped.truncate(limit);
    (deduped, warnings)
}

fn format_search_text(label: &str, query: &str, papers: &[Paper], warnings: &[String]) -> String {
    let mut lines = vec![
        format!("{label}: {query}"),
        format!("Results: {}", papers.len()),
    ];
    for (idx, paper) in papers.iter().enumerate() {
        lines.push(format!(
            "{}. {} ({}) [{}]",
            idx + 1,
            paper.title,
            paper
                .year
                .map(|year| year.to_string())
                .unwrap_or_else(|| "n/a".to_string()),
            paper.source
        ));
    }
    if !warnings.is_empty() {
        lines.push("Warnings:".to_string());
        lines.extend(warnings.iter().map(|warning| format!("- {warning}")));
    }
    lines.join("\n")
}
