use crate::state::AppState;
use axum::{http::StatusCode, response::IntoResponse, routing::get, Json, Router};
use serde_json::json;

/// Health check returns status ok so orchestrators can verify the service is alive.
pub fn router() -> Router<AppState> {
    Router::<AppState>::new().route("/health", get(health_check))
}

async fn health_check() -> impl IntoResponse {
    (StatusCode::OK, Json(json!({"status": "ok"})))
}
