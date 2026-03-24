FROM rust:1.87 as builder
WORKDIR /app

# Cache dependencies
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations

RUN cargo install --path . --locked --root /usr/local

FROM gcr.io/distroless/cc-debian11
COPY --from=builder /usr/local/bin/product-api /usr/local/bin/product-api
COPY --from=builder /app/migrations /app/migrations
WORKDIR /app
ENV RUST_LOG=info
ENTRYPOINT ["/usr/local/bin/product-api"]
