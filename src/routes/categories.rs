use crate::handlers::categories;
use crate::state::AppState;
use axum::routing::get;
use axum::Router;

pub fn router() -> Router<AppState> {
    Router::<AppState>::new().route("/api/categories", get(categories::list_categories))
}
