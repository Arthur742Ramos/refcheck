use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::de::DeserializeOwned;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::Result;

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS cache_entries (
    source TEXT NOT NULL,
    cache_key TEXT NOT NULL,
    payload TEXT NOT NULL,
    fetched_at INTEGER NOT NULL,
    ttl_seconds INTEGER NOT NULL,
    PRIMARY KEY (source, cache_key)
);
"#;

#[derive(Debug, Clone)]
pub struct SqliteCache {
    path: PathBuf,
}

impl SqliteCache {
    pub fn new(path: PathBuf) -> Result<Self> {
        let cache = Self { path };
        cache.initialize()?;
        Ok(cache)
    }

    fn initialize(&self) -> Result<()> {
        let connection = self.connection()?;
        connection.execute_batch(SCHEMA_SQL)?;
        Ok(())
    }

    fn connection(&self) -> Result<Connection> {
        let connection = Connection::open(&self.path)?;
        Ok(connection)
    }

    pub fn get_raw(&self, source: &str, cache_key: &str) -> Result<Option<String>> {
        let connection = self.connection()?;
        let now = now_unix();
        let row = connection
            .query_row(
                "SELECT payload, fetched_at, ttl_seconds FROM cache_entries WHERE source = ?1 AND cache_key = ?2",
                params![source, cache_key],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                },
            )
            .optional()?;

        let Some((payload, fetched_at, ttl_seconds)) = row else {
            return Ok(None);
        };

        if fetched_at + ttl_seconds < now {
            connection.execute(
                "DELETE FROM cache_entries WHERE source = ?1 AND cache_key = ?2",
                params![source, cache_key],
            )?;
            return Ok(None);
        }

        Ok(Some(payload))
    }

    pub fn set_raw(
        &self,
        source: &str,
        cache_key: &str,
        payload: &str,
        ttl_seconds: i64,
    ) -> Result<()> {
        let connection = self.connection()?;
        connection.execute(
            "INSERT OR REPLACE INTO cache_entries (source, cache_key, payload, fetched_at, ttl_seconds)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![source, cache_key, payload, now_unix(), ttl_seconds],
        )?;
        Ok(())
    }

    pub fn get_json<T: DeserializeOwned>(
        &self,
        source: &str,
        cache_key: &str,
    ) -> Result<Option<T>> {
        let Some(raw) = self.get_raw(source, cache_key)? else {
            return Ok(None);
        };
        Ok(Some(serde_json::from_str::<T>(&raw)?))
    }

    pub fn set_json<T: Serialize>(
        &self,
        source: &str,
        cache_key: &str,
        payload: &T,
        ttl_seconds: i64,
    ) -> Result<()> {
        self.set_raw(
            source,
            cache_key,
            &serde_json::to_string(payload)?,
            ttl_seconds,
        )
    }

    pub fn invalidate(&self, source: &str, cache_key: &str) -> Result<()> {
        let connection = self.connection()?;
        connection.execute(
            "DELETE FROM cache_entries WHERE source = ?1 AND cache_key = ?2",
            params![source, cache_key],
        )?;
        Ok(())
    }

    pub fn cleanup_expired(&self) -> Result<usize> {
        let connection = self.connection()?;
        let rows = connection.execute(
            "DELETE FROM cache_entries WHERE fetched_at + ttl_seconds < ?1",
            params![now_unix()],
        )?;
        Ok(rows)
    }

    pub fn make_key(parts: &[&str]) -> String {
        let mut hasher = Sha256::new();
        for part in parts {
            hasher.update(part.trim().to_lowercase().as_bytes());
            hasher.update([0x1f]);
        }
        hex::encode(hasher.finalize())
    }
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::SqliteCache;

    #[test]
    fn caches_json_values() {
        let temp_dir = tempdir().expect("tempdir");
        let path = temp_dir.path().join("cache.sqlite");
        let cache = SqliteCache::new(path).expect("cache");
        cache
            .set_json("source", "key", &serde_json::json!({"ok": true}), 3600)
            .expect("set");

        let value: Option<serde_json::Value> = cache.get_json("source", "key").expect("get");
        assert_eq!(value, Some(serde_json::json!({"ok": true})));
    }
}
