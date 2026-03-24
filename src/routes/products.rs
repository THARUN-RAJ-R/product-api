use crate::handlers::products;
use crate::middleware::auth;
use crate::state::AppState;
use axum::middleware;
use axum::routing::{delete, get, patch, post, put};
use axum::Router;

pub fn router(state: AppState) -> Router<AppState> {
    let public = Router::<AppState>::new()
        .route("/api/products", get(products::list_products))
        .route("/api/products/:id", get(products::get_product));

    let admin = Router::<AppState>::new()
        .route("/api/products", post(products::create_product))
        .route("/api/products/:id", put(products::update_product))
        .route("/api/products/:id", delete(products::delete_product))
        .route("/api/products/:id/stock", patch(products::update_stock))
        .route_layer(middleware::from_fn_with_state(state, auth::require_admin));

    public.merge(admin)
}
