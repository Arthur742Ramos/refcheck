pub mod apis;
pub mod cache;
pub mod commands;
pub mod models;
pub mod utils;

use std::time::Duration;

use thiserror::Error;

use crate::cache::sqlite::SqliteCache;

pub type Result<T> = std::result::Result<T, RefcheckError>;

#[derive(Debug, Error)]
pub enum RefcheckError {
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("network error: {0}")]
    Network(#[from] reqwest::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("api error ({provider}): {message}")]
    Api { provider: String, message: String },
    #[error("xml parse error: {0}")]
    Xml(String),
    #[error("unsupported output format for this command")]
    UnsupportedOutputFormat,
}

#[derive(Clone)]
pub struct AppContext {
    pub http: reqwest::Client,
    pub cache: Option<SqliteCache>,
    pub verbose: bool,
}

impl AppContext {
    pub fn new(cache: Option<SqliteCache>, verbose: bool) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(25))
            .user_agent("refcheck/0.1.0")
            .build()?;
        Ok(Self {
            http,
            cache,
            verbose,
        })
    }
}
