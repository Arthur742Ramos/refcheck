use serde_json::Value;

use crate::apis::fetch_json;
use crate::cache::sqlite::SqliteCache;
use crate::models::{Paper, Source};
use crate::{AppContext, Result};

const SEARCH_TTL: i64 = 3600;
const LOOKUP_TTL: i64 = 86400;

pub async fn search(context: &AppContext, query: &str, limit: usize) -> Result<Vec<Paper>> {
    let base = base_url();
    let url = format!(
        "{base}/works?query.bibliographic={}&rows={limit}",
        urlencoding::encode(query)
    );
    let cache_key = SqliteCache::make_key(&["search", query, &limit.to_string()]);
    let payload = fetch_json(
        context,
        Source::Crossref,
        cache_key,
        url,
        SEARCH_TTL,
        Vec::new(),
    )
    .await?;
    Ok(payload
        .get("message")
        .and_then(|message| message.get("items"))
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse_item).collect::<Vec<_>>())
        .unwrap_or_default())
}

pub async fn search_author(context: &AppContext, author: &str, limit: usize) -> Result<Vec<Paper>> {
    let base = base_url();
    let url = format!(
        "{base}/works?query.author={}&rows={limit}",
        urlencoding::encode(author)
    );
    let cache_key = SqliteCache::make_key(&["search-author", author, &limit.to_string()]);
    let payload = fetch_json(
        context,
        Source::Crossref,
        cache_key,
        url,
        SEARCH_TTL,
        Vec::new(),
    )
    .await?;
    Ok(payload
        .get("message")
        .and_then(|message| message.get("items"))
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse_item).collect::<Vec<_>>())
        .unwrap_or_default())
}

pub async fn lookup_doi(context: &AppContext, doi: &str) -> Result<Option<Paper>> {
    let base = base_url();
    let url = format!("{base}/works/{}", urlencoding::encode(doi));
    let cache_key = SqliteCache::make_key(&["lookup-doi", doi]);
    let payload = fetch_json(
        context,
        Source::Crossref,
        cache_key,
        url,
        LOOKUP_TTL,
        Vec::new(),
    )
    .await?;
    Ok(payload.get("message").and_then(parse_item))
}

fn parse_item(item: &Value) -> Option<Paper> {
    let title = item
        .get("title")
        .and_then(Value::as_array)
        .and_then(|titles| titles.first())
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    if title.is_empty() {
        return None;
    }

    let authors = item
        .get("author")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(|author| {
                    let given = author
                        .get("given")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let family = author
                        .get("family")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let full = format!("{given} {family}").trim().to_string();
                    if full.is_empty() {
                        author
                            .get("name")
                            .and_then(Value::as_str)
                            .map(ToString::to_string)
                    } else {
                        Some(full)
                    }
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let year = item
        .get("issued")
        .and_then(|issued| issued.get("date-parts"))
        .and_then(Value::as_array)
        .and_then(|parts| parts.first())
        .and_then(Value::as_array)
        .and_then(|part| part.first())
        .and_then(Value::as_i64)
        .map(|year| year as i32);
    let venue = item
        .get("container-title")
        .and_then(Value::as_array)
        .and_then(|values| values.first())
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .filter(|value| !value.is_empty());
    let doi = item
        .get("DOI")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let url = item
        .get("URL")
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
        source: Source::Crossref,
        score: item.get("score").and_then(Value::as_f64),
    })
}

fn base_url() -> String {
    std::env::var("REFCHECK_CROSSREF_BASE_URL")
        .unwrap_or_else(|_| "https://api.crossref.org".to_string())
}
