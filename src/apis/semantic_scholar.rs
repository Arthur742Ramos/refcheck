use serde_json::Value;

use crate::apis::fetch_json;
use crate::cache::sqlite::SqliteCache;
use crate::models::{Paper, Source};
use crate::{AppContext, Result};

const SEARCH_TTL: i64 = 3600;
const LOOKUP_TTL: i64 = 86400;

pub async fn search(context: &AppContext, query: &str, limit: usize) -> Result<Vec<Paper>> {
    let base = base_url();
    let encoded_query = urlencoding::encode(query);
    let url = format!(
        "{base}/graph/v1/paper/search?query={encoded_query}&limit={limit}&fields=title,authors,year,venue,externalIds,url"
    );
    let cache_key = SqliteCache::make_key(&["search", query, &limit.to_string()]);
    let payload = fetch_json(
        context,
        Source::SemanticScholar,
        cache_key,
        url,
        SEARCH_TTL,
        semantic_headers(),
    )
    .await?;
    Ok(parse_search_results(&payload))
}

pub async fn search_author(context: &AppContext, author: &str, limit: usize) -> Result<Vec<Paper>> {
    search(context, author, limit).await
}

pub async fn lookup_doi(context: &AppContext, doi: &str) -> Result<Option<Paper>> {
    let base = base_url();
    let url = format!(
        "{base}/graph/v1/paper/DOI:{}?fields=title,authors,year,venue,externalIds,url",
        urlencoding::encode(doi)
    );
    let cache_key = SqliteCache::make_key(&["lookup-doi", doi]);
    let payload = fetch_json(
        context,
        Source::SemanticScholar,
        cache_key,
        url,
        LOOKUP_TTL,
        semantic_headers(),
    )
    .await?;
    Ok(parse_paper(&payload))
}

fn parse_search_results(payload: &Value) -> Vec<Paper> {
    payload
        .get("data")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse_paper).collect::<Vec<_>>())
        .unwrap_or_default()
}

fn parse_paper(payload: &Value) -> Option<Paper> {
    let title = payload.get("title")?.as_str()?.trim().to_string();
    let authors = payload
        .get("authors")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(|author| author.get("name").and_then(Value::as_str))
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let year = payload
        .get("year")
        .and_then(Value::as_i64)
        .map(|year| year as i32);
    let venue = payload
        .get("venue")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .filter(|value| !value.is_empty());
    let external_ids = payload.get("externalIds");
    let doi = external_ids
        .and_then(|ids| ids.get("DOI"))
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let arxiv_id = external_ids
        .and_then(|ids| ids.get("ArXiv"))
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let url = payload
        .get("url")
        .and_then(Value::as_str)
        .map(ToString::to_string);

    Some(Paper {
        title,
        authors,
        year,
        venue,
        doi,
        arxiv_id,
        url,
        source: Source::SemanticScholar,
        score: None,
    })
}

fn base_url() -> String {
    std::env::var("REFCHECK_SEMANTIC_SCHOLAR_BASE_URL")
        .unwrap_or_else(|_| "https://api.semanticscholar.org".to_string())
}

fn semantic_headers() -> Vec<(String, String)> {
    if let Ok(api_key) = std::env::var("REFCHECK_SEMANTIC_SCHOLAR_API_KEY") {
        vec![("x-api-key".to_string(), api_key)]
    } else {
        Vec::new()
    }
}
