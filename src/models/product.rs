use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;
use validator::Validate;
use utoipa::ToSchema;

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct Product {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub price: Decimal,
    pub stock_quantity: i32,
    pub category_id: Uuid,
    pub category: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct CreateProduct {
    #[validate(length(min = 1, max = 128))]
    pub name: String,

    pub description: Option<String>,

    pub price: Decimal,

    #[validate(range(min = 0))]
    pub stock_quantity: i32,

    pub category_id: Uuid,
}

#[derive(Debug, Deserialize, Validate, Default, ToSchema)]
pub struct UpdateProduct {
    #[validate(length(min = 1, max = 128))]
    pub name: Option<String>,

    pub description: Option<String>,

    pub price: Option<Decimal>,

    #[validate(range(min = 0))]
    pub stock_quantity: Option<i32>,

    pub category_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct ProductQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub category: Option<String>,
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct StockUpdate {
    #[validate(range(min = 0))]
    pub stock_quantity: i32,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ProductListResponse {
    pub items: Vec<Product>,
    pub meta: Pagination,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Pagination {
    pub page: u32,
    pub per_page: u32,
    pub total: i64,
}
