use crate::cache::RedisCache;
use crate::metrics::AppMetrics;
use sqlx::PgPool;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub db_pool: PgPool,
    pub redis_cache: Arc<RedisCache>,
    pub jwt_secret: String,
    pub metrics: Arc<AppMetrics>,
}

impl AppState {
    pub fn new(
        db_pool: PgPool,
        redis_cache: Arc<RedisCache>,
        jwt_secret: String,
        metrics: Arc<AppMetrics>,
    ) -> Self {
        Self {
            db_pool,
            redis_cache,
            jwt_secret,
            metrics,
        }
    }
}
