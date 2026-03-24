pub mod auth;
pub mod categories;
pub mod health;
pub mod metrics;
pub mod products;
pub mod swagger;

use crate::state::AppState;
use axum::Router;

pub fn create_router(state: AppState) -> Router {
    Router::<AppState>::new()
        .merge(health::router())
        .merge(metrics::router())
        .merge(swagger::router())
        .merge(auth::router(state.clone()))
        .merge(categories::router())
        .merge(products::router(state.clone()))
        .with_state(state)
}
