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
        "{base}/works?search={}&per-page={limit}",
        urlencoding::encode(query)
    );
    let cache_key = SqliteCache::make_key(&["search", query, &limit.to_string()]);
    let payload = fetch_json(
        context,
        Source::OpenAlex,
        cache_key,
        url,
        SEARCH_TTL,
        Vec::new(),
    )
    .await?;
    Ok(parse_results(&payload))
}

pub async fn search_author(context: &AppContext, author: &str, limit: usize) -> Result<Vec<Paper>> {
    let base = base_url();
    let filter = format!("authorships.author.display_name.search:{author}");
    let url = format!(
        "{base}/works?filter={}&per-page={limit}",
        urlencoding::encode(&filter)
    );
    let cache_key = SqliteCache::make_key(&["search-author", author, &limit.to_string()]);
    let payload = fetch_json(
        context,
        Source::OpenAlex,
        cache_key,
        url,
        SEARCH_TTL,
        Vec::new(),
    )
    .await?;
    Ok(parse_results(&payload))
}

pub async fn lookup_doi(context: &AppContext, doi: &str) -> Result<Option<Paper>> {
    let base = base_url();
    let key = format!("https://doi.org/{doi}");
    let url = format!("{base}/works/{}", urlencoding::encode(&key));
    let cache_key = SqliteCache::make_key(&["lookup-doi", doi]);
    let payload = fetch_json(
        context,
        Source::OpenAlex,
        cache_key,
        url,
        LOOKUP_TTL,
        Vec::new(),
    )
    .await?;
    Ok(parse_work(&payload))
}

pub async fn lookup_arxiv(context: &AppContext, arxiv_id: &str) -> Result<Option<Paper>> {
    let base = base_url();
    let filter = format!("ids.arxiv:{arxiv_id}");
    let url = format!(
        "{base}/works?filter={}&per-page=1",
        urlencoding::encode(&filter)
    );
    let cache_key = SqliteCache::make_key(&["lookup-arxiv", arxiv_id]);
    let payload = fetch_json(
        context,
        Source::OpenAlex,
        cache_key,
        url,
        LOOKUP_TTL,
        Vec::new(),
    )
    .await?;
    Ok(parse_results(&payload).into_iter().next())
}

fn parse_results(payload: &Value) -> Vec<Paper> {
    payload
        .get("results")
        .and_then(Value::as_array)
        .map(|results| results.iter().filter_map(parse_work).collect::<Vec<_>>())
        .unwrap_or_default()
}

fn parse_work(work: &Value) -> Option<Paper> {
    let title = work.get("display_name")?.as_str()?.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let authors = work
        .get("authorships")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|entry| {
                    entry
                        .get("author")
                        .and_then(|author| author.get("display_name"))
                        .and_then(Value::as_str)
                        .map(ToString::to_string)
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let year = work
        .get("publication_year")
        .and_then(Value::as_i64)
        .map(|year| year as i32);
    let venue = work
        .get("primary_location")
        .and_then(|location| location.get("source"))
        .and_then(|source| source.get("display_name"))
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .filter(|value| !value.is_empty());
    let doi = work
        .get("doi")
        .and_then(Value::as_str)
        .map(|raw| raw.trim_start_matches("https://doi.org/").to_string())
        .filter(|value| !value.is_empty());
    let arxiv_id = work
        .get("ids")
        .and_then(|ids| ids.get("arxiv"))
        .and_then(Value::as_str)
        .map(|raw| raw.trim_start_matches("https://arxiv.org/abs/").to_string())
        .filter(|value| !value.is_empty());
    let url = work
        .get("primary_location")
        .and_then(|location| location.get("landing_page_url"))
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
        source: Source::OpenAlex,
        score: work.get("relevance_score").and_then(Value::as_f64),
    })
}

fn base_url() -> String {
    std::env::var("REFCHECK_OPENALEX_BASE_URL")
        .unwrap_or_else(|_| "https://api.openalex.org".to_string())
}
