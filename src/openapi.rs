use utoipa::openapi::security::{Http, HttpAuthScheme, SecurityScheme};
use utoipa::{Modify, OpenApi};

use crate::handlers::auth::{AuthResponse, LoginRequest, RegisterRequest, UserResponse};
use crate::models::product::{CreateProduct, Pagination, Product, ProductListResponse, UpdateProduct};

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Product API",
        description = "A RESTful API for managing products with authentication, caching, and rate limiting",
        version = "0.1.0"
    ),
    components(
        schemas(
            RegisterRequest,
            LoginRequest,
            AuthResponse,
            UserResponse,
            Product,
            ProductListResponse,
            Pagination,
            CreateProduct,
            UpdateProduct,
        ),
    ),
    modifiers(&SecurityAddon),
)]
pub struct ApiDoc;

struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = &mut openapi.components {
            components.add_security_scheme(
                "bearer_auth",
                SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
            );
        }
    }
}

