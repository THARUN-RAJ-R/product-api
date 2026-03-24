# Product API

Rust/ Axum implementation of a product catalog and inventory service inspired by Spring Boot best practices but reimagined for Rust’s ownership model, async-first runtime, and lightweight middleware stack.

## Overview

- **Framework:** Axum + Tokio + Tower for composable middleware.
- **Data:** PostgreSQL with SQLx (compile-time checked, migrations run at startup) and Redis as a cache-aside layer.
- **Auth:** JWT-based authentication and admin authorization.
- **Observability:** Rate limiting (100 req/min/IP), structured tracing logs, `/health`, `/metrics`, and structured error handling.
- **API Docs:** OpenAPI JSON at `/api-docs/openapi.json` and Swagger UI at `/api/docs`.
- **Deployment tiles:** Docker + Docker Compose for local dev, Azure Container Apps via `azd` for cloud deployment.

## Getting Started

1. Copy `.env.example` → `.env` and fill in values (Postgres/Redis accessible, JWT secret, ports).
2. Run `cargo run` (migrations execute automatically via `sqlx::migrate!`).
3. The server listens on `SERVER_PORT` (default 8080) and exposes `/health` along with the documented API below.

> Spring Boot comparison: instead of component scanning and auto-configuring everything via annotations, this project wires each dependency explicitly but still provides strong runtime guarantees (no `unwrap`, compile-time SQL). The async Tokio runtime keeps latency low compared to a thread-per-request servlet model.

## Environment Variables

```
DATABASE_URL=postgresql://postgres:1996@localhost:5433/productdb
REDIS_URL=redis://localhost:6379
JWT_SECRET=your-super-secret-key-change-in-production
SERVER_PORT=8080
RUST_LOG=info
RATE_LIMIT_MAX_REQUESTS=100
RATE_LIMIT_WINDOW_SECONDS=60
```

## API Endpoints

| Path | Method | Auth | Description |
| --- | --- | --- | --- |
| `/api/products` | GET | public | List products (pagination + optional `category` filter). | 
| `/api/products/:id` | GET | public | Fetch details for a single product (with cache). |
| `/api/categories` | GET | public | List available product categories. |
| `/api/auth/register` | POST | public | Register a user (`role` defaults to `user`). |
| `/api/auth/login` | POST | public | Login → returns JWT token. |
| `/api/auth/me` | GET | JWT | Return the current user’s profile. |
| `/api/products` | POST | JWT (admin) | Create a new product (requires admin role). |
| `/api/products/:id` | PUT | JWT (admin) | Update metadata for a product. |
| `/api/products/:id` | DELETE | JWT (admin) | Soft-delete a product and drop caches. |
| `/api/products/:id/stock` | PATCH | JWT (admin) | Adjust stock quantity without touching other fields. |
| `/health` | GET | public | Always-OK health probe. |
| `/metrics` | GET | public | Exposes in-memory request/success counters. |
| `/api-docs/openapi.json` | GET | public | OpenAPI schema document. |
| `/api/docs` | GET | public | Swagger UI for interactive API exploration. |

### Request/Response Examples

```http
POST /api/auth/register
Content-Type: application/json

{"username":"alice","email":"alice@example.com","password":"rusty_pass"}
```

Response includes JWT token and user payload.

```http
GET /api/products?page=1&per_page=20
```

Returns `ProductListResponse` with `items` + pagination metadata. Results are cached under `products:page:<page>:per_page:<per_page>:category:<filter>` for two minutes.

## Caching Strategy

- **Product detail cache:** Each product is cached under `product:{id}` with a 5‑minute TTL. Reads hit Redis first, falling back to PostgreSQL on miss.
- **Product list cache:** Keys follow the pattern `products:page:{page}:per_page:{per_page}:category:{category}` with a 2‑minute TTL and are invalidated when a product is created/updated/deleted.
- **Cache invalidation:** All product lists are cleared via `KEYS products:page:*` whenever an admin changes product data, and the individual product key is deleted as well.

## Middleware Stack

- **CORS:** Permissive by default via `tower-http::cors::CorsLayer`.
- **Logging:** `TraceLayer` logs requests/responses and ties into the `RUST_LOG` filter (similar to Spring Boot’s `CommonsRequestLoggingFilter`).
- **Rate limiting:** Custom `RateLimitLayer` enforces 100 requests per minute per IP using an in-memory map protected by `tokio::sync::Mutex`.
- **JWT Auth:** Custom middleware extracts `Authorization: Bearer` tokens, validates them with `jsonwebtoken`, and stores a lightweight `AuthUser` extension for downstream handlers. Admin routes (`POST/PUT/PATCH/DELETE /api/products`) require `role == admin`.
- **Validation:** Input structs annotate `validator` rules (lengths, ranges) and call `.validate()` to mimic Spring Boot’s `@Valid` semantics.
- **Errors:** Centralized `AppError` converts validation, database, auth, hashing, caching, and internal errors into proper HTTP statuses.

## Health & Monitoring

- `/health`: simple JSON `{"status":"ok"}` for readiness/liveness checks.
- `/metrics`: returns `request_count` and `success_count` collected via `TraceLayer` hooks.

## Docker

Build and run with Docker:

```bash
docker compose build
docker compose up
```

The Compose stack launches Postgres, Redis, and the Rust service with the environment variables from `.env.example`.

## Azure Deployment (step by step)

1. Install and login:

```bash
az login
azd auth login
```

2. Initialize environment:

```bash
azd init
azd env new product-api-dev
```

3. Set required secrets in the `azd` environment:

```bash
azd env set DATABASE_URL "postgresql://<user>:<password>@<host>:5432/<db>"
azd env set REDIS_URL "redis://<host>:6379"
azd env set JWT_SECRET "replace-with-strong-secret"
```

4. Provision Azure resources (Container Apps environment + app + logging):

```bash
azd provision
```

5. Build and deploy the API container:

```bash
azd deploy
```

6. Open the deployed app URL from `azd` output and validate:

```bash
curl <app-url>/health
curl <app-url>/api/docs
```

## Testing

Integration tests require live Postgres + Redis (similar to Spring Boot integration tests hitting an embedded DB/Redis). Start the stack, then run:

```bash
cargo test -- --ignored
```

Each ignored integration test exercises registration, admin creation, caching, invalidation, and unauthorized access.

## Architecture Diagram (text-based)

```
[AXUM ROUTER]
        ↓                  ↘
  [Routes: auth, products, categories, metrics]
        ↓
 [Handlers] → [State: PgPool + RedisCache + AppMetrics + JWT secret]
        ↓
[SQLx ↔ Postgres]    [Redis Cache-aside]
        ↓
[Middleware] ↔ [TraceLayer | RateLimitLayer | JWT Layer | CORS]
```

## Performance Notes vs Spring Boot

- Spring Boot often relies on a thread-per-request model and heavier dependency injection wiring; this Axum service remains async-all-the-way (`tokio`) and avoids reflection/meta-driven bootstrapping, resulting in lower memory usage and faster cold starts.
- SQLx compile-time query checking reduces runtime surprises compared to Spring’s runtime `JdbcTemplate`/JPA errors. Redis caching and explicit rate limiting keep the request path predictable and easy to tune.
- While Spring Boot can offload metrics/logging to Actuator, this Rust version keeps metrics lightweight (custom counters + `TraceLayer`) while still exposing the same `/metrics` hook for Prometheus scraping via a sidecar if needed.
