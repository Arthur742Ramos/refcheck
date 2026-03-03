use std::path::Path;

use futures::stream::{self, StreamExt};
use serde::Deserialize;
use serde_json::json;

use crate::apis;
use crate::models::{BatchBibtexItemResult, CommandOutcome, Paper, Source};
use crate::utils::bibtex::to_bibtex_entry;
use crate::utils::normalize::{normalize_arxiv_id, normalize_doi, sanitize_text};
use crate::{AppContext, RefcheckError, Result};

#[derive(Debug, Clone)]
struct LookupRequest {
    doi: Option<String>,
    arxiv_id: Option<String>,
    title: Option<String>,
}

#[derive(Debug, Deserialize)]
struct JsonLookupRequest {
    doi: Option<String>,
    arxiv_id: Option<String>,
    title: Option<String>,
    query: Option<String>,
}

pub async fn run_bibtex(
    context: &AppContext,
    doi: Option<String>,
    arxiv_id: Option<String>,
    title: Option<String>,
    sources: &[Source],
    max_results: usize,
) -> Result<CommandOutcome> {
    let request = LookupRequest {
        doi,
        arxiv_id,
        title,
    };
    let paper = resolve_paper(context, &request, sources, max_results).await?;
    let bibtex = to_bibtex_entry(&paper);
    let text = bibtex.clone();
    Ok(CommandOutcome::new(
        json!({
            "paper": paper,
            "bibtex": bibtex,
        }),
        text,
    )
    .with_bibtex(bibtex))
}

pub async fn run_bibtex_batch(
    context: &AppContext,
    input: &Path,
    sources: &[Source],
    max_results: usize,
) -> Result<CommandOutcome> {
    let content = std::fs::read_to_string(input)?;
    let requests = parse_batch_requests(&content)?;
    if requests.is_empty() {
        return Err(RefcheckError::InvalidInput(
            "no inputs found in batch file".to_string(),
        ));
    }

    let source_vec = sources.to_vec();
    let jobs = requests.into_iter().enumerate().map(|(index, request)| {
        let context = context.clone();
        let sources = source_vec.clone();
        async move {
            let summary = describe_request(&request);
            let result = resolve_paper(&context, &request, &sources, max_results).await;
            match result {
                Ok(paper) => {
                    let bibtex = to_bibtex_entry(&paper);
                    BatchBibtexItemResult {
                        index,
                        input: summary,
                        success: true,
                        bibtex: Some(bibtex),
                        paper: Some(paper),
                        error: None,
                    }
                }
                Err(error) => BatchBibtexItemResult {
                    index,
                    input: summary,
                    success: false,
                    bibtex: None,
                    paper: None,
                    error: Some(error.to_string()),
                },
            }
        }
    });

    let mut items = stream::iter(jobs)
        .buffer_unordered(8)
        .collect::<Vec<_>>()
        .await;
    items.sort_by_key(|item| item.index);
    let successes = items.iter().filter(|item| item.success).count();
    let failures = items.len() - successes;
    let bibtex_output = items
        .iter()
        .filter_map(|item| item.bibtex.as_deref())
        .collect::<Vec<_>>()
        .join("\n\n");

    let mut lines = vec![
        format!("Processed: {}", items.len()),
        format!("Succeeded: {successes}"),
        format!("Failed: {failures}"),
    ];
    for item in &items {
        if item.success {
            lines.push(format!("{}: ok", item.input));
        } else {
            lines.push(format!(
                "{}: {}",
                item.input,
                item.error.as_deref().unwrap_or("unknown error")
            ));
        }
    }

    Ok(CommandOutcome::new(
        json!({
            "summary": {
                "processed": items.len(),
                "succeeded": successes,
                "failed": failures
            },
            "results": items
        }),
        lines.join("\n"),
    )
    .with_bibtex(bibtex_output))
}

async fn resolve_paper(
    context: &AppContext,
    request: &LookupRequest,
    sources: &[Source],
    max_results: usize,
) -> Result<Paper> {
    if let Some(doi) = &request.doi {
        let doi = normalize_doi(doi)?;
        for source in sources {
            match apis::lookup_doi_by_source(context, *source, &doi).await {
                Ok(Some(paper)) => return Ok(paper),
                Ok(None) | Err(RefcheckError::NotFound(_)) => continue,
                Err(error) => return Err(error),
            }
        }
        return Err(RefcheckError::NotFound(format!("DOI not found: {doi}")));
    }
    if let Some(arxiv_id) = &request.arxiv_id {
        let arxiv_id = normalize_arxiv_id(arxiv_id)?;
        for source in sources {
            match apis::lookup_arxiv_by_source(context, *source, &arxiv_id).await {
                Ok(Some(paper)) => return Ok(paper),
                Ok(None) | Err(RefcheckError::NotFound(_)) => continue,
                Err(error) => return Err(error),
            }
        }
        return Err(RefcheckError::NotFound(format!(
            "arXiv ID not found: {arxiv_id}"
        )));
    }
    if let Some(title) = &request.title {
        let title = sanitize_text(title);
        if title.is_empty() {
            return Err(RefcheckError::InvalidInput(
                "title cannot be empty".to_string(),
            ));
        }
        let mut candidates = Vec::new();
        for source in sources {
            if let Ok(mut papers) =
                apis::search_by_source(context, *source, &title, max_results).await
            {
                candidates.append(&mut papers);
            }
        }
        let mut deduped = apis::dedupe_papers(candidates);
        if let Some(best) = deduped.pop() {
            return Ok(best);
        }
        return Err(RefcheckError::NotFound(format!(
            "title search returned no results: {title}"
        )));
    }
    Err(RefcheckError::InvalidInput(
        "provide one of --doi, --arxiv-id, or --title".to_string(),
    ))
}

fn parse_batch_requests(content: &str) -> Result<Vec<LookupRequest>> {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(content) {
        return parse_json_batch(value);
    }
    let requests = content
        .lines()
        .map(sanitize_text)
        .filter(|line| !line.is_empty())
        .map(|line| {
            if let Some(value) = line.strip_prefix("doi:") {
                LookupRequest {
                    doi: Some(value.trim().to_string()),
                    arxiv_id: None,
                    title: None,
                }
            } else if let Some(value) = line.strip_prefix("arxiv:") {
                LookupRequest {
                    doi: None,
                    arxiv_id: Some(value.trim().to_string()),
                    title: None,
                }
            } else {
                LookupRequest {
                    doi: None,
                    arxiv_id: None,
                    title: Some(line),
                }
            }
        })
        .collect::<Vec<_>>();
    Ok(requests)
}

fn parse_json_batch(value: serde_json::Value) -> Result<Vec<LookupRequest>> {
    let values = if value.is_array() {
        value.as_array().cloned().unwrap_or_default()
    } else if let Some(items) = value.get("items").and_then(|items| items.as_array()) {
        items.clone()
    } else {
        vec![value]
    };
    let mut requests = Vec::new();
    for item in values {
        if let Some(query) = item.as_str() {
            let query = sanitize_text(query);
            if !query.is_empty() {
                requests.push(LookupRequest {
                    doi: None,
                    arxiv_id: None,
                    title: Some(query),
                });
            }
            continue;
        }
        let request: JsonLookupRequest = serde_json::from_value(item)?;
        let title = request
            .title
            .or(request.query)
            .map(|value| sanitize_text(&value));
        requests.push(LookupRequest {
            doi: request.doi,
            arxiv_id: request.arxiv_id,
            title,
        });
    }
    Ok(requests)
}

fn describe_request(request: &LookupRequest) -> String {
    if let Some(doi) = &request.doi {
        return format!("doi:{doi}");
    }
    if let Some(arxiv_id) = &request.arxiv_id {
        return format!("arxiv:{arxiv_id}");
    }
    format!("title:{}", request.title.as_deref().unwrap_or("unknown"))
}

#[cfg(test)]
mod tests {
    use super::parse_batch_requests;

    #[test]
    fn parses_line_batch() {
        let requests = parse_batch_requests("doi:10.1000/test\nA sample title\n").expect("batch");
        assert_eq!(requests.len(), 2);
        assert!(requests[0].doi.is_some());
        assert!(requests[1].title.is_some());
    }
}
