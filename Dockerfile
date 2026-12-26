# syntax=docker/dockerfile:1
FROM rust:bookworm AS rust-build
WORKDIR /build
RUN apt-get update && apt-get install -y --no-install-recommends cmake && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
# Use a different crate name so Cargo can reuse dependencies, never a stub application.
RUN sed -i 's/\r$//; s/^name = "clear-share"$/name = "clear-share-deps"/' Cargo.toml Cargo.lock \
    && sed -i '/^default-run = /d' Cargo.toml \
    && mkdir src && touch src/lib.rs \
    && cargo build --release --locked --lib
COPY . .
# Uploaded files can be older than the empty library above, which Cargo would then keep.
RUN touch src/lib.rs src/main.rs && cargo build --release --locked --bin clear-share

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
COPY bench/results ./bench/results
COPY --chmod=755 <<'EOF' /usr/local/bin/clear-share-entrypoint
#!/bin/sh
set -eu
if [ -n "${RAILWAY_ENVIRONMENT_ID:-}" ] && [ "${RAILWAY_VOLUME_MOUNT_PATH:-}" != /data ]; then
    echo 'Clear Share needs its Railway volume mounted at /data.' >&2
    exit 1
fi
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
ARG COMMIT=unknown
ENV PORT=8080 DATA_DIR=/data/desks CACHE_DIR=/data/cache COMMIT=$COMMIT
EXPOSE 8080
USER 10001:10001
ENTRYPOINT ["/usr/local/bin/clear-share-entrypoint"]
CMD ["clear-share"]
