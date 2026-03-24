use anyhow::Context;
use bcrypt::{hash, DEFAULT_COST};
use redis::AsyncCommands;
use reqwest::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use std::future::IntoFuture;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tower::ServiceBuilder;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use uuid::Uuid;

use product_api::cache::RedisCache;
use product_api::config::Config;
use product_api::db::pool;
use product_api::metrics::AppMetrics;
use product_api::middleware::rate_limit::{RateLimitLayer, RateLimiter};
use product_api::routes;
use product_api::state::AppState;

struct TestApp {
    pub address: String,
    pub client: reqwest::Client,
    pub pool: PgPool,
    pub redis: redis::Client,
}

async fn spawn_app() -> anyhow::Result<TestApp> {
    let config = Config::from_env()?;
    let pool = pool::connect(&config.database_url).await?;
    let redis_cache = Arc::new(RedisCache::new(&config.redis_url).await?);
    let metrics = Arc::new(AppMetrics::new());
    let rate_limiter = Arc::new(RateLimiter::new(
        config.rate_limit_max_requests,
        Duration::from_secs(config.rate_limit_window_seconds),
    ));

    let state = AppState::new(
        pool.clone(),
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
            .layer(RateLimitLayer::new(rate_limiter)),
    );

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let server = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    );
    tokio::spawn(server.into_future());

    let client = reqwest::Client::builder().build()?;
    let redis_client = redis::Client::open(config.redis_url.clone())?;

    Ok(TestApp {
        address: format!("http://127.0.0.1:{}", port),
        client,
        pool,
        redis: redis_client,
    })
}

#[tokio::test]
#[ignore = "requires Postgres and Redis"]
async fn user_register_and_login() -> anyhow::Result<()> {
    let app = spawn_app().await?;
    let suffix = Uuid::new_v4().simple().to_string();
    let username = format!("test_user_{}", &suffix[..8]);
    let email = format!("{}@example.com", username);

    let register = app
        .client
        .post(format!("{}/api/auth/register", app.address))
        .json(&json!({
            "username": &username,
            "email": &email,
            "password": "rust-secret",
        }))
        .send()
        .await?;

    assert_eq!(register.status(), StatusCode::OK);
    let token: serde_json::Value = register.json().await?;
    let user_token = token
        .get("token")
        .and_then(|value| value.as_str())
        .map(str::to_owned)
        .context("missing token")?;

    let login = app
        .client
        .post(format!("{}/api/auth/login", app.address))
        .json(&json!({
            "username_or_email": &username,
            "password": "rust-secret",
        }))
        .send()
        .await?;

    assert_eq!(login.status(), StatusCode::OK);
    let login_body: serde_json::Value = login.json().await?;
    let login_token = login_body
        .get("token")
        .and_then(|value| value.as_str())
        .map(str::to_owned)
        .context("missing login token")?;

    assert!(!user_token.is_empty());
    assert!(!login_token.is_empty());
    Ok(())
}

#[tokio::test]
#[ignore = "requires Postgres and Redis"]
async fn admin_can_create_product() -> anyhow::Result<()> {
    let app = spawn_app().await?;
    let admin_token = create_admin_and_login(&app).await?;
    let category_id = ensure_category(&app.pool).await?;

    let response = app
        .client
        .post(format!("{}/api/products", app.address))
        .bearer_auth(admin_token)
        .json(&json!({
            "name": "integration coffee",
            "description": "coffee for tests",
            "price": 9.99,
            "stock_quantity": 10,
            "category_id": category_id.to_string(),
        }))
        .send()
        .await?;

    assert!(response.status().is_success());
    let body: serde_json::Value = response.json().await?;
    assert_eq!(body["name"].as_str().unwrap(), "integration coffee");
    Ok(())
}

#[tokio::test]
#[ignore = "requires Postgres and Redis"]
async fn product_retrieval_populates_cache() -> anyhow::Result<()> {
    let app = spawn_app().await?;
    let admin_token = create_admin_and_login(&app).await?;
    let category_id = ensure_category(&app.pool).await?;
    let product_id = create_product(&app, &admin_token, category_id).await?;

    let response = app
        .client
        .get(format!("{}/api/products/{}", app.address, product_id))
        .send()
        .await?;

    assert_eq!(response.status(), StatusCode::OK);

    let mut conn = app.redis.get_connection_manager().await?;
    let cached: Option<String> = conn.get(format!("product:{}", product_id)).await?;
    assert!(cached.is_some());
    Ok(())
}

#[tokio::test]
#[ignore = "requires Postgres and Redis"]
async fn cache_invalidated_on_update() -> anyhow::Result<()> {
    let app = spawn_app().await?;
    let admin_token = create_admin_and_login(&app).await?;
    let category_id = ensure_category(&app.pool).await?;
    let product_id = create_product(&app, &admin_token, category_id).await?;

    let patch = app
        .client
        .patch(format!("{}/api/products/{}/stock", app.address, product_id))
        .bearer_auth(&admin_token)
        .json(&json!({
            "stock_quantity": 5,
        }))
        .send()
        .await?;

    assert_eq!(patch.status(), StatusCode::OK);

    let mut conn = app.redis.get_connection_manager().await?;
    let cached: Option<String> = conn.get(format!("product:{}", product_id)).await?;
    assert!(cached.is_some());
    let cached: serde_json::Value = serde_json::from_str(&cached.unwrap())?;
    assert_eq!(cached["stock_quantity"].as_i64().unwrap(), 5);

    let list_keys: Vec<String> = conn.keys("products:page:*").await?;
    assert!(list_keys.is_empty());
    Ok(())
}

#[tokio::test]
#[ignore = "requires Postgres and Redis"]
async fn unauthorized_product_creation_is_rejected() -> anyhow::Result<()> {
    let app = spawn_app().await?;
    let category_id = ensure_category(&app.pool).await?;

    let response = app
        .client
        .post(format!("{}/api/products", app.address))
        .json(&json!({
            "name": "unauthorized item",
            "description": "should not be created",
            "price": 1.0,
            "stock_quantity": 1,
            "category_id": category_id.to_string(),
        }))
        .send()
        .await?;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    Ok(())
}

async fn create_admin_and_login(app: &TestApp) -> anyhow::Result<String> {
    let password = "super-admin";
    let password_hash = hash(password, DEFAULT_COST)?;
    sqlx::query(
        "INSERT INTO users (id, username, email, password_hash, role) VALUES ($1, $2, $3, $4, 'admin') ON CONFLICT (username) DO UPDATE SET password_hash = EXCLUDED.password_hash",
    )
    .bind(Uuid::new_v4())
    .bind("integration-admin")
    .bind("integration-admin@example.com")
    .bind(password_hash)
    .execute(&app.pool)
    .await?;

    let resp = app
        .client
        .post(format!("{}/api/auth/login", app.address))
        .json(&json!({
            "username_or_email": "integration-admin",
            "password": password,
        }))
        .send()
        .await?;

    let body: serde_json::Value = resp.json().await?;
    let token = body
        .get("token")
        .and_then(|value| value.as_str())
        .map(str::to_owned)
        .context("missing admin token")?;
    Ok(token)
}

async fn ensure_category(pool: &PgPool) -> anyhow::Result<Uuid> {
    if let Some(existing) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM categories WHERE name = 'integration' LIMIT 1",
    )
    .fetch_optional(pool)
    .await?
    {
        return Ok(existing);
    }

    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO categories (id, name) VALUES ($1, 'integration') ON CONFLICT (name) DO NOTHING",
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(id)
}

async fn create_product(app: &TestApp, token: &str, category_id: Uuid) -> anyhow::Result<Uuid> {
    let response = app
        .client
        .post(format!("{}/api/products", app.address))
        .bearer_auth(token)
        .json(&json!({
            "name": "cached product",
            "description": "testing cache",
            "price": 20.0,
            "stock_quantity": 5,
            "category_id": category_id.to_string(),
        }))
        .send()
        .await?;

    let body: serde_json::Value = response.json().await?;
    let id = body
        .get("id")
        .and_then(|value| value.as_str())
        .context("missing product id")
        .and_then(|value| Uuid::parse_str(value).context("invalid product id"))?;
    Ok(id)
}
