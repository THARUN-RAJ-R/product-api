use crate::handlers::auth;
use crate::middleware::auth as auth_middleware;
use crate::state::AppState;
use axum::{
    middleware,
    routing::{get, post},
    Router,
};

pub fn router(state: AppState) -> Router<AppState> {
    let public = Router::<AppState>::new()
        .route("/api/auth/register", post(auth::register))
        .route("/api/auth/login", post(auth::login));

    let protected = Router::<AppState>::new()
        .route("/api/auth/me", get(auth::me))
        .route_layer(middleware::from_fn_with_state(
            state,
            auth_middleware::require_auth,
        ));

    public.merge(protected)
}
