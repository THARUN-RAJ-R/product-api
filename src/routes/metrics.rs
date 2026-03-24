use crate::{metrics::MetricsSnapshot, state::AppState};
use axum::{extract::State, response::Json, routing::get, Router};

pub fn router() -> Router<AppState> {
    Router::<AppState>::new().route("/metrics", get(metrics_handler))
}

async fn metrics_handler(State(state): State<AppState>) -> Json<MetricsSnapshot> {
    Json(state.metrics.snapshot())
}
