use crate::errors::AppError;
use crate::middleware::auth::AuthUser;
use crate::models::product::{
    CreateProduct, Pagination, Product, ProductListResponse, ProductQuery, StockUpdate,
    UpdateProduct,
};
use crate::state::AppState;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use axum::response::Json;
use sqlx::QueryBuilder;
use sqlx::PgPool;
use std::cmp;
use std::time::Duration;
use uuid::Uuid;
use validator::Validate;
use tracing::{debug, info};

const PRODUCT_CACHE_TTL: Duration = Duration::from_secs(300);
const PRODUCTS_LIST_TTL: Duration = Duration::from_secs(120);

pub async fn list_products(
    State(state): State<AppState>,
    Query(params): Query<ProductQuery>,
) -> Result<Json<ProductListResponse>, AppError> {
    let page = cmp::max(params.page.unwrap_or(1), 1);
    let per_page = cmp::max(cmp::min(params.per_page.unwrap_or(25), 100), 5);
    let category_filter = params.category.clone();
    let cache_key = list_cache_key(page, per_page, category_filter.as_deref());

    debug!(page, per_page, category = ?category_filter, "fetching product list");

    if let Some(cached) = state
        .redis_cache
        .get::<ProductListResponse>(&cache_key)
        .await
        .map_err(|err| AppError::Internal(err.to_string()))?
    {
        debug!(page, per_page, "product list cache hit");
        return Ok(Json(cached));
    }

    debug!(page, per_page, "product list cache miss, querying database");
    let total = count_products(&state.db_pool, category_filter.as_deref()).await?;
    let offset = (page - 1) as i64 * per_page as i64;

    let products = load_products(
        &state.db_pool,
        category_filter.as_deref(),
        per_page as i64,
        offset,
    )
    .await
    .map_err(map_db_error)?;

    let response = ProductListResponse {
        items: products,
        meta: Pagination {
            page,
            per_page,
            total,
        },
    };

    state
        .redis_cache
        .set(&cache_key, &response, PRODUCTS_LIST_TTL)
        .await
        .map_err(|err| AppError::Internal(err.to_string()))?;

    debug!(page, per_page, total, "product list cached successfully");
    Ok(Json(response))
}

pub async fn get_product(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Product>, AppError> {
    debug!(product_id = %product_id, "fetching product");
    let cache_key = product_cache_key(product_id);
    if let Some(cached) = state
        .redis_cache
        .get::<Product>(&cache_key)
        .await
        .map_err(|err| AppError::Internal(err.to_string()))?
    {
        debug!(product_id = %product_id, "product cache hit");
        return Ok(Json(cached));
    }

    debug!(product_id = %product_id, "product cache miss, querying database");
    let product = load_product(&state.db_pool, product_id)
        .await
        .map_err(map_db_error)?;

    cache_product(&state, &product).await?;
    debug!(product_id = %product_id, "product cached successfully");
    Ok(Json(product))
}

pub async fn create_product(
    State(state): State<AppState>,
    Extension(_user): Extension<AuthUser>,
    Json(payload): Json<CreateProduct>,
) -> Result<Json<Product>, AppError> {
    debug!(name = %payload.name, category_id = %payload.category_id, "creating product");
    payload.validate()?;

    let query = "WITH inserted AS (INSERT INTO products (name, description, price, stock_quantity, category_id) VALUES ($1, $2, $3, $4, $5) RETURNING *) SELECT inserted.id, inserted.name, inserted.description, inserted.price, inserted.stock_quantity, inserted.category_id, c.name as category, inserted.created_at, inserted.updated_at FROM inserted JOIN categories c ON c.id = inserted.category_id";
    let product = sqlx::query_as::<_, Product>(query)
        .bind(&payload.name)
        .bind(&payload.description)
        .bind(payload.price)
        .bind(payload.stock_quantity)
        .bind(payload.category_id)
        .fetch_one(&state.db_pool)
        .await
        .map_err(map_db_error)?;

    info!(product_id = %product.id, name = %product.name, "product created successfully");
    invalidate_product_cache(&state).await?;
    cache_product(&state, &product).await?;

    Ok(Json(product))
}

pub async fn update_product(
    State(state): State<AppState>,
    Extension(_user): Extension<AuthUser>,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpdateProduct>,
) -> Result<Json<Product>, AppError> {
    payload.validate()?;

    let mut builder = QueryBuilder::new("UPDATE products SET ");
    let mut changed = false;

    if let Some(name) = payload.name.as_ref() {
        if changed {
            builder.push(", ");
        }
        builder.push("name = ").push_bind(name);
        changed = true;
    }
    if let Some(description) = payload.description.as_ref() {
        if changed {
            builder.push(", ");
        }
        builder.push("description = ").push_bind(description);
        changed = true;
    }
    if let Some(price) = payload.price {
        if changed {
            builder.push(", ");
        }
        builder.push("price = ").push_bind(price);
        changed = true;
    }
    if let Some(stock_quantity) = payload.stock_quantity {
        if changed {
            builder.push(", ");
        }
        builder.push("stock_quantity = ").push_bind(stock_quantity);
        changed = true;
    }
    if let Some(category_id) = payload.category_id {
        if changed {
            builder.push(", ");
        }
        builder.push("category_id = ").push_bind(category_id);
        changed = true;
    }

    if !changed {
        return Err(AppError::Internal("no fields provided for update".into()));
    }

    builder.push(" WHERE id = ").push_bind(product_id);
    builder.push(";");

    builder
        .build()
        .execute(&state.db_pool)
        .await
        .map_err(map_db_error)?;

    let product = load_product(&state.db_pool, product_id)
        .await
        .map_err(map_db_error)?;

    invalidate_product_cache(&state).await?;
    cache_product(&state, &product).await?;

    Ok(Json(product))
}

pub async fn delete_product(
    State(state): State<AppState>,
    Extension(_user): Extension<AuthUser>,
    Path(product_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let rows = sqlx::query("DELETE FROM products WHERE id = $1")
        .bind(product_id)
        .execute(&state.db_pool)
        .await
        .map_err(map_db_error)?;

    if rows.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }

    invalidate_product_cache(&state).await?;
    state
        .redis_cache
        .delete(&product_cache_key(product_id))
        .await
        .map_err(|err| AppError::Internal(err.to_string()))?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn update_stock(
    State(state): State<AppState>,
    Extension(_user): Extension<AuthUser>,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<StockUpdate>,
) -> Result<Json<Product>, AppError> {
    payload.validate()?;

    sqlx::query("UPDATE products SET stock_quantity = $1, updated_at = now() WHERE id = $2")
        .bind(payload.stock_quantity)
        .bind(product_id)
        .execute(&state.db_pool)
        .await
        .map_err(map_db_error)?;

    let product = load_product(&state.db_pool, product_id)
        .await
        .map_err(map_db_error)?;

    invalidate_product_cache(&state).await?;
    cache_product(&state, &product).await?;

    Ok(Json(product))
}

async fn load_products(
    pool: &PgPool,
    category: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<Product>, sqlx::Error> {
    let mut builder = QueryBuilder::new("SELECT p.id, p.name, p.description, p.price, p.stock_quantity, p.category_id, c.name AS category, p.created_at, p.updated_at FROM products p JOIN categories c ON c.id = p.category_id");

    if let Some(category) = category {
        builder.push(" WHERE c.name = ").push_bind(category);
    }

    builder
        .push(" ORDER BY p.created_at DESC LIMIT ")
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);

    builder.build_query_as::<Product>().fetch_all(pool).await
}

async fn count_products(pool: &PgPool, category: Option<&str>) -> Result<i64, AppError> {
    let mut builder = QueryBuilder::new("SELECT COUNT(*) FROM products p");
    if let Some(category) = category {
        builder
            .push(" JOIN categories c ON c.id = p.category_id WHERE c.name = ")
            .push_bind(category);
    }

    let count: i64 = builder
        .build_query_scalar::<i64>()
        .fetch_one(pool)
        .await
        .map_err(|err| AppError::Internal(err.to_string()))?;

    Ok(count)
}

async fn load_product(pool: &PgPool, product_id: Uuid) -> Result<Product, sqlx::Error> {
    sqlx::query_as::<_, Product>("SELECT p.id, p.name, p.description, p.price, p.stock_quantity, p.category_id, c.name AS category, p.created_at, p.updated_at FROM products p JOIN categories c ON c.id = p.category_id WHERE p.id = $1")
        .bind(product_id)
        .fetch_one(pool)
        .await
}

fn map_db_error(err: sqlx::Error) -> AppError {
    match err {
        sqlx::Error::RowNotFound => AppError::NotFound,
        other => AppError::Internal(other.to_string()),
    }
}

fn list_cache_key(page: u32, per_page: u32, category: Option<&str>) -> String {
    let category = category.unwrap_or("all");
    format!(
        "products:page:{}:per_page:{}:category:{}",
        page, per_page, category
    )
}

fn product_cache_key(id: Uuid) -> String {
    format!("product:{}", id)
}

async fn cache_product(state: &AppState, product: &Product) -> Result<(), AppError> {
    state
        .redis_cache
        .set(&product_cache_key(product.id), product, PRODUCT_CACHE_TTL)
        .await
        .map_err(|err| AppError::Internal(err.to_string()))
}

async fn invalidate_product_cache(state: &AppState) -> Result<(), AppError> {
    state
        .redis_cache
        .delete_pattern("products:page:*")
        .await
        .map_err(|err| AppError::Internal(err.to_string()))
}
