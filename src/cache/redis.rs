use anyhow::Context;
use redis::{aio::ConnectionManager, AsyncCommands};
use serde::{de::DeserializeOwned, Serialize};
use std::time::Duration;

#[derive(Clone)]
pub struct RedisCache {
    manager: ConnectionManager,
}

impl RedisCache {
    pub async fn new(redis_url: &str) -> anyhow::Result<Self> {
        let client = redis::Client::open(redis_url).context("failed to parse redis url")?;
        let manager = client
            .get_connection_manager()
            .await
            .context("failed to connect to redis")?;
        Ok(Self { manager })
    }

    async fn connection(&self) -> ConnectionManager {
        self.manager.clone()
    }

    pub async fn get<T>(&self, key: &str) -> anyhow::Result<Option<T>>
    where
        T: DeserializeOwned,
    {
        let mut conn = self.connection().await;
        let raw: Option<String> = conn.get(key).await?;
        match raw {
            Some(payload) => {
                let value = serde_json::from_str(&payload)?;
                Ok(Some(value))
            }
            None => Ok(None),
        }
    }

    pub async fn set<T>(&self, key: &str, value: &T, ttl: Duration) -> anyhow::Result<()>
    where
        T: Serialize,
    {
        let mut conn = self.connection().await;
        let payload = serde_json::to_string(value)?;
        let ttl_ms = ttl.as_millis() as usize;
        redis::cmd("SET")
            .arg(key)
            .arg(payload)
            .arg("PX")
            .arg(ttl_ms)
            .query_async::<_, ()>(&mut conn)
            .await
            .context("failed to write cache entry")
    }

    pub async fn delete(&self, key: &str) -> anyhow::Result<()> {
        let mut conn = self.connection().await;
        redis::cmd("DEL")
            .arg(key)
            .query_async::<_, ()>(&mut conn)
            .await
            .context("failed to delete cache key")
    }

    pub async fn delete_pattern(&self, pattern: &str) -> anyhow::Result<()> {
        let mut conn = self.connection().await;
        let keys: Vec<String> = redis::cmd("KEYS")
            .arg(pattern)
            .query_async(&mut conn)
            .await
            .context("failed to scan cache keys")?;
        if !keys.is_empty() {
            redis::cmd("DEL")
                .arg(keys)
                .query_async::<_, ()>(&mut conn)
                .await
                .context("failed to delete pattern keys")?;
        }
        Ok(())
    }
}
