use anyhow::Context;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Config {
    pub server_port: u16,
    pub database_url: String,
    pub redis_url: String,
    pub jwt_secret: String,
    pub rate_limit_max_requests: u64,
    pub rate_limit_window_seconds: u64,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let server_port = std::env::var("SERVER_PORT")
            .unwrap_or_else(|_| "8080".into())
            .parse()
            .context("SERVER_PORT must be a valid u16")?;

        let database_url = std::env::var("DATABASE_URL").context("DATABASE_URL must be set")?;
        let redis_url = std::env::var("REDIS_URL").context("REDIS_URL must be set")?;
        let jwt_secret = std::env::var("JWT_SECRET").context("JWT_SECRET must be set")?;
        let rate_limit_max_requests = std::env::var("RATE_LIMIT_MAX_REQUESTS")
            .unwrap_or_else(|_| "100".into())
            .parse()
            .context("RATE_LIMIT_MAX_REQUESTS must be a positive integer")?;
        let rate_limit_window_seconds = std::env::var("RATE_LIMIT_WINDOW_SECONDS")
            .unwrap_or_else(|_| "60".into())
            .parse()
            .context("RATE_LIMIT_WINDOW_SECONDS must be a positive integer")?;

        Ok(Self {
            server_port,
            database_url,
            redis_url,
            jwt_secret,
            rate_limit_max_requests,
            rate_limit_window_seconds,
        })
    }
}
