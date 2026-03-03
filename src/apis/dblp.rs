use serde_json::Value;

use crate::apis::fetch_json;
use crate::cache::sqlite::SqliteCache;
use crate::models::{Paper, Source};
use crate::{AppContext, Result};

const SEARCH_TTL: i64 = 3600;

pub async fn search(context: &AppContext, query: &str, limit: usize) -> Result<Vec<Paper>> {
    query_dblp(context, "search", query, limit).await
}

pub async fn search_author(context: &AppContext, author: &str, limit: usize) -> Result<Vec<Paper>> {
    query_dblp(context, "search-author", author, limit).await
}

async fn query_dblp(
    context: &AppContext,
    mode: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<Paper>> {
    let base = base_url();
    let url = format!(
        "{base}/search/publ/api?q={}&h={limit}&format=json",
        urlencoding::encode(query)
    );
    let cache_key = SqliteCache::make_key(&[mode, query, &limit.to_string()]);
    let payload = fetch_json(
        context,
        Source::Dblp,
        cache_key,
        url,
        SEARCH_TTL,
        Vec::new(),
    )
    .await?;
    Ok(payload
        .get("result")
        .and_then(|result| result.get("hits"))
        .and_then(|hits| hits.get("hit"))
        .map(parse_hits)
        .unwrap_or_default())
}

fn parse_hits(hit_value: &Value) -> Vec<Paper> {
    let hit_entries = if let Some(array) = hit_value.as_array() {
        array.clone()
    } else {
        vec![hit_value.clone()]
    };
    hit_entries
        .iter()
        .filter_map(|hit| hit.get("info"))
        .filter_map(parse_info)
        .collect::<Vec<_>>()
}

fn parse_info(info: &Value) -> Option<Paper> {
    let title = info.get("title")?.as_str()?.trim().to_string();
    if title.is_empty() {
        return None;
    }

    let authors = info
        .get("authors")
        .and_then(|authors| authors.get("author"))
        .map(parse_authors)
        .unwrap_or_default();
    let year = info
        .get("year")
        .and_then(Value::as_str)
        .and_then(|value| value.parse::<i32>().ok());
    let venue = info
        .get("venue")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .filter(|value| !value.is_empty());
    let doi = info
        .get("doi")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let url = info
        .get("url")
        .and_then(Value::as_str)
        .map(ToString::to_string);

    Some(Paper {
        title,
        authors,
        year,
        venue,
        doi,
        arxiv_id: None,
        url,
        source: Source::Dblp,
        score: None,
    })
}

fn parse_authors(authors_value: &Value) -> Vec<String> {
    if let Some(array) = authors_value.as_array() {
        return array
            .iter()
            .filter_map(|entry| {
                if let Some(name) = entry.as_str() {
                    return Some(name.to_string());
                }
                entry
                    .get("text")
                    .and_then(Value::as_str)
                    .map(ToString::to_string)
            })
            .collect();
    }
    if let Some(name) = authors_value.as_str() {
        return vec![name.to_string()];
    }
    Vec::new()
}

fn base_url() -> String {
    std::env::var("REFCHECK_DBLP_BASE_URL").unwrap_or_else(|_| "https://dblp.org".to_string())
}
