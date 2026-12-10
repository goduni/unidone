FROM rust:1.100.1-slim-trixie@sha256:391b75c3f92c9be38199a8c5b93a4e05394f1b33e288aac99f327706f918a578 AS rust-build
WORKDIR /src
RUN apt-get update && apt-get install -y --no-install-recommends build-essential cmake pkg-config perl ca-certificates && rm -rf /var/lib/apt/lists/*
RUN --mount=type=cache,target=/usr/local/cargo/registry cargo install --locked sqlx-cli@0.9.1 --no-default-features --features postgres,rustls
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin unidone && install target/release/unidone /usr/local/bin/unidone

FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0 AS api
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=rust-build /usr/local/bin/unidone /usr/local/bin/unidone
COPY --from=rust-build /usr/local/cargo/bin/sqlx /usr/local/bin/sqlx
COPY migrations/*.sql migrations/
USER 10001:10001
CMD ["sh", "-ec", "sqlx migrate run --source /app/migrations && exec unidone"]

FROM oven/bun:1.4.5-slim@sha256:b780593f3e10918cbdaec3d5a08d52224b9198069a65eb47812085c2ec007643 AS bun
FROM node:26.14.0-bookworm-slim@sha256:c54438ba7af5c051f986abcbd084d07111a0c442343f3c27941806a4dddcb57c AS web-build
COPY --from=bun /usr/local/bin/bun /usr/local/bin/bun
WORKDIR /src/web
COPY web/package.json web/bun.lock web/bunfig.toml ./
COPY web/scripts/*.ts scripts/
RUN bun --no-install scripts/dependencies.ts install
COPY web/index.html web/vite.config.ts web/tsconfig*.json ./
COPY web/src/ src/
COPY web/public/ public/
RUN bun run build

FROM caddy:2.11.9-alpine@sha256:003a97808e781aa9f7e75cc2f43d34d461099031faf5e20faefb9f61126836f0 AS web
COPY deploy/Caddyfile /etc/caddy/Caddyfile
COPY --chmod=0755 deploy/entrypoint-web.sh /usr/local/bin/entrypoint-web.sh
COPY --from=web-build /src/web/dist/ /srv/
RUN cp /srv/index.html /srv/index.html.template
CMD ["/usr/local/bin/entrypoint-web.sh"]
