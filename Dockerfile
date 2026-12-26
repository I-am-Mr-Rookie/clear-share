# syntax=docker/dockerfile:1
FROM rust:bookworm AS rust-build
WORKDIR /build
RUN apt-get update && apt-get install -y --no-install-recommends cmake && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
# Compile locked dependencies before copying any application source.
RUN mkdir src && printf 'fn main() {}\n' > src/main.rs && touch src/lib.rs \
    && cargo build --release --locked --bin clear-share \
    && rm -rf src target/release/.fingerprint/clear-share-*
COPY . .
ARG RAILWAY_GIT_COMMIT_SHA
ARG GIT_COMMIT
RUN GIT_COMMIT="${GIT_COMMIT:-${RAILWAY_GIT_COMMIT_SHA:-unknown}}" \
    cargo build --release --locked --bin clear-share

FROM node:24-bookworm-slim AS web-build
WORKDIR /build
COPY . .
RUN mkdir -p web/dist && if [ -f web/package.json ]; then \
    cd web; \
    if [ -f package-lock.json ]; then npm ci; else npm install; fi \
    && test "$(node -p 'require("./node_modules/tsc-rs/package.json").version')" = 0.9.1 \
    && npm run build; \
    fi

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates gosu \
    && rm -rf /var/lib/apt/lists/* \
    && install -d -o 10001 -g 10001 /data
WORKDIR /app
COPY --from=rust-build /build/target/release/clear-share /usr/local/bin/clear-share
COPY --from=web-build /build/web/dist ./web/dist
COPY --chmod=755 <<'EOF' /usr/local/bin/clear-share-entrypoint
#!/bin/sh
set -eu
# Railway mounts /data as root. Initialize it, then drop privileges before serving.
if [ "$(id -u)" = 0 ]; then
    install -d -o 10001 -g 10001 -- "$DATA_DIR" "$CACHE_DIR"
    exec gosu 10001:10001 "$@"
fi
mkdir -p -- "$DATA_DIR" "$CACHE_DIR"
exec "$@"
EOF
RUN sed -i 's/\r$//' /usr/local/bin/clear-share-entrypoint \
    && /bin/sh -n /usr/local/bin/clear-share-entrypoint
ENV PORT=8080 DATA_DIR=/data/desks CACHE_DIR=/data/cache
EXPOSE 8080
USER 10001:10001
ENTRYPOINT ["/usr/local/bin/clear-share-entrypoint"]
CMD ["clear-share"]
