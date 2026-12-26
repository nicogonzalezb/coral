FROM node:22-alpine AS frontend-builder

WORKDIR /app/frontend

COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci

COPY frontend/ ./

ARG VITE_NEON_AUTH_URL
ARG VITE_API_URL=""
ENV VITE_NEON_AUTH_URL=${VITE_NEON_AUTH_URL}
ENV VITE_API_URL=${VITE_API_URL}

RUN test -n "$VITE_NEON_AUTH_URL"
RUN npm run build

FROM rust:1.85-bookworm AS backend-builder

WORKDIR /app/backend

COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/crates ./crates
COPY backend/migrations ./migrations

RUN cargo build --release --locked -p coral-api

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --home-dir /app --shell /usr/sbin/nologin coral

WORKDIR /app

COPY --from=backend-builder /app/backend/target/release/coral-api /usr/local/bin/coral-api
COPY --from=frontend-builder /app/frontend/dist /app/static

ENV CORAL_STATIC_DIR=/app/static
ENV PORT=8080
ENV RUST_LOG=info

EXPOSE 8080

USER coral

ENTRYPOINT ["/usr/local/bin/coral-api"]
