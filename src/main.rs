mod cache;
mod config;
mod db;
mod errors;
mod handlers;
mod metrics;
mod middleware;
mod models;
mod openapi;
mod routes;
mod state;
mod utils;

use crate::cache::RedisCache;
use crate::config::Config;
use crate::metrics::AppMetrics;
use crate::middleware::rate_limit::{RateLimitLayer, RateLimiter};
use crate::state::AppState;
use anyhow::Context;
use axum::middleware::from_fn_with_state;
use std::future::IntoFuture;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tower::ServiceBuilder;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing::info;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenv::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    info!("Initializing Product API v0.1.0");

    let config = Config::from_env()?;
    info!("Configuration loaded");
    
    info!("Connecting to database at {}", &config.database_url.split('@').last().unwrap_or("unknown"));
    let pool = db::pool::connect(&config.database_url).await?;
    info!("Database connection established");
    
    info!("Running database migrations");
    sqlx::migrate!()
        .run(&pool)
        .await
        .context("failed to run database migrations")?;
    info!("Database migrations completed");
    
    info!("Connecting to Redis at {}", &config.redis_url);
    let redis_cache = Arc::new(RedisCache::new(&config.redis_url).await?);
    info!("Redis connection established");
    
    let metrics = Arc::new(AppMetrics::new());
    info!("Metrics initialized");
    
    let rate_limiter = Arc::new(RateLimiter::new(
        config.rate_limit_max_requests,
        Duration::from_secs(config.rate_limit_window_seconds),
    ));
    info!(
        max_requests = config.rate_limit_max_requests,
        window_secs = config.rate_limit_window_seconds,
        "Rate limiter configured"
    );

    let state = AppState::new(
        pool,
        redis_cache.clone(),
        config.jwt_secret.clone(),
        metrics.clone(),
    );

    let base_router = routes::create_router(state.clone());

    let trace_layer = TraceLayer::new_for_http();

    let app = base_router.layer(
        ServiceBuilder::new()
            .layer(trace_layer)
            .layer(CorsLayer::permissive())
            .layer(from_fn_with_state(
                state.clone(),
                crate::middleware::metrics::track_metrics,
            ))
            .layer(RateLimitLayer::new(rate_limiter)),
    );

    let addr = SocketAddr::from(([0, 0, 0, 0], config.server_port));
    info!(%addr, "starting Axum server");

    let listener = TcpListener::bind(addr).await?;
    info!("TCP listener bound successfully");
    info!("Server ready to accept connections. Press Ctrl+C to shut down.");
    
    let server = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    ).into_future();
    
    tokio::select! {
        result = server => {
            result.map_err(anyhow::Error::from)
        },
        _ = tokio::signal::ctrl_c() => {
            info!("Received shutdown signal (Ctrl+C)");
            graceful_shutdown(&state).await;
            Ok(())
        },
        _ = handle_sigterm() => {
            info!("Received SIGTERM signal");
            graceful_shutdown(&state).await;
            Ok(())
        }
    }
}

async fn handle_sigterm() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        if let Ok(mut sigterm) = signal(SignalKind::terminate()) {
            sigterm.recv().await;
        }
    }
    #[cfg(not(unix))]
    {
        // On Windows, we only support Ctrl+C via ctrl_c()
        std::future::pending().await
    }
}

async fn graceful_shutdown(state: &AppState) {
    info!("Starting graceful shutdown sequence");
    
    info!("Draining connection pool");
    state.db_pool.close().await;
    info!("Connection pool closed");
    
    info!("Graceful shutdown completed");
}
