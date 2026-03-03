pub mod arxiv;
pub mod crossref;
pub mod dblp;
pub mod openalex;
pub mod semantic_scholar;

use std::collections::HashMap;

use serde_json::Value;

use crate::models::{Paper, Source};
use crate::utils::normalize::normalize_for_match;
use crate::{AppContext, RefcheckError, Result};

pub async fn search_by_source(
    context: &AppContext,
    source: Source,
    query: &str,
    limit: usize,
) -> Result<Vec<Paper>> {
    match source {
        Source::SemanticScholar => semantic_scholar::search(context, query, limit).await,
        Source::Crossref => crossref::search(context, query, limit).await,
        Source::Dblp => dblp::search(context, query, limit).await,
        Source::OpenAlex => openalex::search(context, query, limit).await,
        Source::Arxiv => arxiv::search(context, query, limit).await,
    }
}

pub async fn search_author_by_source(
    context: &AppContext,
    source: Source,
    author: &str,
    limit: usize,
) -> Result<Vec<Paper>> {
    match source {
        Source::SemanticScholar => semantic_scholar::search_author(context, author, limit).await,
        Source::Crossref => crossref::search_author(context, author, limit).await,
        Source::Dblp => dblp::search_author(context, author, limit).await,
        Source::OpenAlex => openalex::search_author(context, author, limit).await,
        Source::Arxiv => arxiv::search_author(context, author, limit).await,
    }
}

pub async fn lookup_doi_by_source(
    context: &AppContext,
    source: Source,
    doi: &str,
) -> Result<Option<Paper>> {
    match source {
        Source::SemanticScholar => semantic_scholar::lookup_doi(context, doi).await,
        Source::Crossref => crossref::lookup_doi(context, doi).await,
        Source::Dblp => Ok(None),
        Source::OpenAlex => openalex::lookup_doi(context, doi).await,
        Source::Arxiv => Ok(None),
    }
}

pub async fn lookup_arxiv_by_source(
    context: &AppContext,
    source: Source,
    arxiv_id: &str,
) -> Result<Option<Paper>> {
    match source {
        Source::SemanticScholar => Ok(None),
        Source::Crossref => Ok(None),
        Source::Dblp => Ok(None),
        Source::OpenAlex => openalex::lookup_arxiv(context, arxiv_id).await,
        Source::Arxiv => arxiv::lookup_arxiv(context, arxiv_id).await,
    }
}

pub fn dedupe_papers(mut papers: Vec<Paper>) -> Vec<Paper> {
    let mut map: HashMap<String, Paper> = HashMap::new();
    for paper in papers.drain(..) {
        let key = paper_dedupe_key(&paper);
        if let Some(existing) = map.get_mut(&key) {
            merge_papers(existing, paper);
        } else {
            map.insert(key, paper);
        }
    }
    let mut values = map.into_values().collect::<Vec<_>>();
    values.sort_by(|left, right| {
        right
            .score
            .unwrap_or(0.0)
            .total_cmp(&left.score.unwrap_or(0.0))
    });
    values
}

pub(crate) async fn fetch_json(
    context: &AppContext,
    source: Source,
    cache_key: String,
    url: String,
    ttl_seconds: i64,
    headers: Vec<(String, String)>,
) -> Result<Value> {
    if let Some(cache) = &context.cache {
        if let Some(cached) = cache.get_json::<Value>(source.as_str(), &cache_key)? {
            return Ok(cached);
        }
    }
    let mut request = context.http.get(url);
    for (name, value) in headers {
        request = request.header(name, value);
    }
    let response = request.send().await?;
    let status = response.status();
    let body = response.text().await?;
    if !status.is_success() {
        if status.as_u16() == 404 {
            return Err(RefcheckError::NotFound(format!(
                "{} record not found",
                source
            )));
        }
        return Err(RefcheckError::Api {
            provider: source.to_string(),
            message: format!(
                "HTTP {status}: {}",
                body.chars().take(300).collect::<String>()
            ),
        });
    }
    let payload = serde_json::from_str::<Value>(&body)?;
    if let Some(cache) = &context.cache {
        cache.set_json(source.as_str(), &cache_key, &payload, ttl_seconds)?;
    }
    Ok(payload)
}

pub(crate) async fn fetch_text(
    context: &AppContext,
    source: Source,
    cache_key: String,
    url: String,
    ttl_seconds: i64,
    headers: Vec<(String, String)>,
) -> Result<String> {
    if let Some(cache) = &context.cache {
        if let Some(cached) = cache.get_raw(source.as_str(), &cache_key)? {
            return Ok(cached);
        }
    }
    let mut request = context.http.get(url);
    for (name, value) in headers {
        request = request.header(name, value);
    }
    let response = request.send().await?;
    let status = response.status();
    let body = response.text().await?;
    if !status.is_success() {
        if status.as_u16() == 404 {
            return Err(RefcheckError::NotFound(format!(
                "{} record not found",
                source
            )));
        }
        return Err(RefcheckError::Api {
            provider: source.to_string(),
            message: format!(
                "HTTP {status}: {}",
                body.chars().take(300).collect::<String>()
            ),
        });
    }
    if let Some(cache) = &context.cache {
        cache.set_raw(source.as_str(), &cache_key, &body, ttl_seconds)?;
    }
    Ok(body)
}

fn paper_dedupe_key(paper: &Paper) -> String {
    if let Some(doi) = &paper.doi {
        return format!("doi:{}", normalize_for_match(doi));
    }
    if let Some(arxiv_id) = &paper.arxiv_id {
        return format!("arxiv:{}", normalize_for_match(arxiv_id));
    }
    format!(
        "title:{}:{}",
        normalize_for_match(&paper.title),
        paper.year.unwrap_or(0)
    )
}

fn merge_papers(target: &mut Paper, incoming: Paper) {
    if incoming.score.unwrap_or(0.0) > target.score.unwrap_or(0.0) {
        target.score = incoming.score;
    }
    if target.authors.is_empty() && !incoming.authors.is_empty() {
        target.authors = incoming.authors;
    }
    if target.year.is_none() {
        target.year = incoming.year;
    }
    if target.venue.is_none() {
        target.venue = incoming.venue;
    }
    if target.doi.is_none() {
        target.doi = incoming.doi;
    }
    if target.arxiv_id.is_none() {
        target.arxiv_id = incoming.arxiv_id;
    }
    if target.url.is_none() {
        target.url = incoming.url;
    }
}
