use crate::errors::AppError;
use crate::models::category::Category;
use crate::state::AppState;
use axum::{extract::State, response::Json};

pub async fn list_categories(
    State(state): State<AppState>,
) -> Result<Json<Vec<Category>>, AppError> {
    let categories =
        sqlx::query_as::<_, Category>("SELECT id, name, description FROM categories ORDER BY name")
            .fetch_all(&state.db_pool)
            .await
            .map_err(|err| AppError::Internal(err.to_string()))?;

    Ok(Json(categories))
}
