use roxmltree::Document;

use crate::apis::fetch_text;
use crate::cache::sqlite::SqliteCache;
use crate::models::{Paper, Source};
use crate::utils::normalize::collapse_whitespace;
use crate::{AppContext, RefcheckError, Result};

const SEARCH_TTL: i64 = 3600;
const LOOKUP_TTL: i64 = 86400;

pub async fn search(context: &AppContext, query: &str, limit: usize) -> Result<Vec<Paper>> {
    let base = base_url();
    let search_query = format!("all:{query}");
    let url = format!(
        "{base}/api/query?search_query={}&start=0&max_results={limit}",
        urlencoding::encode(&search_query)
    );
    let cache_key = SqliteCache::make_key(&["search", query, &limit.to_string()]);
    let payload = fetch_text(
        context,
        Source::Arxiv,
        cache_key,
        url,
        SEARCH_TTL,
        Vec::new(),
    )
    .await?;
    parse_feed(&payload)
}

pub async fn search_author(context: &AppContext, author: &str, limit: usize) -> Result<Vec<Paper>> {
    let base = base_url();
    let search_query = format!("au:{author}");
    let url = format!(
        "{base}/api/query?search_query={}&start=0&max_results={limit}",
        urlencoding::encode(&search_query)
    );
    let cache_key = SqliteCache::make_key(&["search-author", author, &limit.to_string()]);
    let payload = fetch_text(
        context,
        Source::Arxiv,
        cache_key,
        url,
        SEARCH_TTL,
        Vec::new(),
    )
    .await?;
    parse_feed(&payload)
}

pub async fn lookup_arxiv(context: &AppContext, arxiv_id: &str) -> Result<Option<Paper>> {
    let base = base_url();
    let url = format!("{base}/api/query?id_list={}", urlencoding::encode(arxiv_id));
    let cache_key = SqliteCache::make_key(&["lookup-arxiv", arxiv_id]);
    let payload = fetch_text(
        context,
        Source::Arxiv,
        cache_key,
        url,
        LOOKUP_TTL,
        Vec::new(),
    )
    .await?;
    Ok(parse_feed(&payload)?.into_iter().next())
}

fn parse_feed(xml: &str) -> Result<Vec<Paper>> {
    let document = Document::parse(xml)
        .map_err(|error| RefcheckError::Xml(format!("invalid feed: {error}")))?;
    let mut papers = Vec::new();
    for entry in document
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "entry")
    {
        let title = entry
            .children()
            .find(|node| node.is_element() && node.tag_name().name() == "title")
            .and_then(|node| node.text())
            .map(collapse_whitespace)
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }

        let authors = entry
            .children()
            .filter(|node| node.is_element() && node.tag_name().name() == "author")
            .filter_map(|author_node| {
                author_node
                    .children()
                    .find(|node| node.is_element() && node.tag_name().name() == "name")
                    .and_then(|node| node.text())
                    .map(ToString::to_string)
            })
            .collect::<Vec<_>>();
        let id_url = entry
            .children()
            .find(|node| node.is_element() && node.tag_name().name() == "id")
            .and_then(|node| node.text())
            .map(ToString::to_string);
        let arxiv_id = id_url
            .as_deref()
            .and_then(|url| url.rsplit('/').next())
            .map(ToString::to_string);
        let year = entry
            .children()
            .find(|node| node.is_element() && node.tag_name().name() == "published")
            .and_then(|node| node.text())
            .and_then(|published| published.get(0..4))
            .and_then(|year| year.parse::<i32>().ok());

        papers.push(Paper {
            title,
            authors,
            year,
            venue: Some("arXiv".to_string()),
            doi: entry
                .children()
                .find(|node| {
                    node.is_element()
                        && node.tag_name().name() == "doi"
                        && node.tag_name().namespace() == Some("http://arxiv.org/schemas/atom")
                })
                .and_then(|node| node.text())
                .map(ToString::to_string),
            arxiv_id,
            url: id_url,
            source: Source::Arxiv,
            score: None,
        });
    }
    Ok(papers)
}

fn base_url() -> String {
    std::env::var("REFCHECK_ARXIV_BASE_URL")
        .unwrap_or_else(|_| "http://export.arxiv.org".to_string())
}
