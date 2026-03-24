use crate::middleware::auth::AuthUser;
use crate::{errors::AppError, state::AppState, utils::jwt};
use axum::extract::{Extension, State};
use axum::Json;
use bcrypt::{hash, verify, DEFAULT_COST};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;
use validator::Validate;
use tracing::{debug, warn, info};
use utoipa::ToSchema;

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct RegisterRequest {
    #[validate(length(min = 3, max = 32))]
    pub username: String,

    #[validate(email)]
    pub email: String,

    #[validate(length(min = 8))]
    pub password: String,
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct LoginRequest {
    #[validate(length(min = 3))]
    pub username_or_email: String,

    #[validate(length(min = 8))]
    pub password: String,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct UserResponse {
    pub id: Uuid,
    pub username: String,
    pub email: String,
    pub role: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
pub struct AuthResponse {
    pub token: String,
    pub user: UserResponse,
}

#[derive(Debug, FromRow)]
struct UserRow {
    pub id: Uuid,
    pub username: String,
    pub email: String,
    pub role: String,
    pub created_at: DateTime<Utc>,
    pub password_hash: String,
}

impl From<&UserRow> for UserResponse {
    fn from(row: &UserRow) -> Self {
        Self {
            id: row.id,
            username: row.username.clone(),
            email: row.email.clone(),
            role: row.role.clone(),
            created_at: row.created_at,
        }
    }
}

pub async fn register(
    State(state): State<AppState>,
    Json(payload): Json<RegisterRequest>,
) -> Result<Json<AuthResponse>, AppError> {
    debug!(username = %payload.username, email = %payload.email, "user registration attempt");
    payload.validate()?;
    let password_hash = hash(&payload.password, DEFAULT_COST)?;

    let user = sqlx::query_as::<_, UserRow>(
        "INSERT INTO users (username, email, password_hash, role) VALUES ($1, $2, $3, 'user') RETURNING id, username, email, role, created_at, password_hash",
    )
    .bind(&payload.username)
    .bind(&payload.email)
    .bind(password_hash)
    .fetch_one(&state.db_pool)
    .await
    .map_err(|e| {
        warn!(error = ?e, username = %payload.username, "user registration failed");
        AppError::Database(e)
    })?;

    info!(user_id = %user.id, username = %user.username, "user registered successfully");
    let token = jwt::create_jwt(user.id, &user.role, &state.jwt_secret)?;
    Ok(Json(AuthResponse {
        token,
        user: UserResponse::from(&user),
    }))
}

pub async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<AuthResponse>, AppError> {
    debug!(identifier = %payload.username_or_email, "login attempt");
    payload.validate()?;

    let identifier = payload.username_or_email.trim();
    let user = sqlx::query_as::<_, UserRow>(
        "SELECT id, username, email, role, created_at, password_hash FROM users WHERE username = $1 OR email = $1",
    )
    .bind(identifier)
    .fetch_one(&state.db_pool)
    .await
    .map_err(|err| {
        match err {
            sqlx::Error::RowNotFound => {
                debug!(identifier = %payload.username_or_email, "login failed: user not found");
                AppError::Unauthorized
            },
            other => {
                warn!(error = ?other, identifier = %payload.username_or_email, "login database error");
                AppError::Database(other)
            }
        }
    })?;

    if !verify(&payload.password, &user.password_hash)? {
        warn!(user_id = %user.id, "login failed: invalid password");
        return Err(AppError::Unauthorized);
    }

    info!(user_id = %user.id, username = %user.username, "user logged in successfully");
    let token = jwt::create_jwt(user.id, &user.role, &state.jwt_secret)?;
    Ok(Json(AuthResponse {
        token,
        user: UserResponse::from(&user),
    }))
}

pub async fn me(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Result<Json<UserResponse>, AppError> {
    debug!(user_id = %user.id, "fetching user profile");
    let user_profile = sqlx::query_as::<_, UserResponse>(
        "SELECT id, username, email, role, created_at FROM users WHERE id = $1",
    )
    .bind(user.id)
    .fetch_one(&state.db_pool)
    .await
    .map_err(|err| match err {
        sqlx::Error::RowNotFound => {
            warn!(user_id = %user.id, "user profile fetch failed: user not found");
            AppError::Unauthorized
        },
        other => {
            warn!(error = ?other, user_id = %user.id, "user profile fetch database error");
            AppError::Database(other)
        }
    })?;

    debug!(user_id = %user.id, "user profile fetched successfully");
    Ok(Json(user_profile))
}
