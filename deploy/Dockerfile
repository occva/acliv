# syntax=docker/dockerfile:1.7

ARG NODE_IMAGE=node:20-alpine
ARG RUST_IMAGE=rust:1.94.0-alpine3.22
ARG RUNTIME_IMAGE=alpine:3.19
ARG CARGO_BUILD_JOBS
ARG ACLIV_IMAGE_TAG=latest
ARG ACLIV_BUILD_REF=unknown

FROM ${NODE_IMAGE} AS frontend-builder
WORKDIR /app
ENV npm_config_cache=/root/.npm

COPY package.json package-lock.json ./
RUN --mount=type=cache,target=/root/.npm \
    npm ci --prefer-offline --no-audit

COPY index.html svelte.config.js tsconfig.json vite.config.ts ./
COPY public ./public
COPY src ./src

RUN --mount=type=cache,target=/root/.npm \
    npm run build

FROM ${RUST_IMAGE} AS manifest-normalizer
WORKDIR /manifests
COPY src-tauri/web/Cargo.toml src-tauri/web/Cargo.lock ./
RUN set -eu; \
    awk 'BEGIN { done=0 } !done && /^version = "/ { print "version = \"0.0.0\""; done=1; next } { print }' \
      Cargo.toml > Cargo.toml.tmp && mv Cargo.toml.tmp Cargo.toml; \
    awk 'prev == "name = \"acliv-web\"" && /^version = "/ { print "version = \"0.0.0\""; prev=$0; next } { print } { prev=$0 }' \
      Cargo.lock > Cargo.lock.tmp && mv Cargo.lock.tmp Cargo.lock; \
    touch -t 200001010000 Cargo.toml Cargo.lock

FROM ${RUST_IMAGE} AS backend-builder
ARG CARGO_BUILD_JOBS
WORKDIR /app

RUN apk add --no-cache build-base musl-dev
ENV CARGO_NET_RETRY=8 \
    CARGO_HTTP_TIMEOUT=600 \
    CARGO_REGISTRIES_CRATES_IO_PROTOCOL=sparse

COPY --from=manifest-normalizer /manifests/Cargo.toml /manifests/Cargo.lock ./src-tauri/web/
RUN --mount=type=cache,id=acliv-cargo-registry,target=/root/.cargo/registry,sharing=locked \
    --mount=type=cache,id=acliv-cargo-git,target=/root/.cargo/git,sharing=locked <<'EOF'
set -eu
mkdir -p src-tauri/web/src
printf "fn main() {}\n" > src-tauri/web/src/main.rs
cargo build --locked --release --manifest-path src-tauri/web/Cargo.toml
rm -f src-tauri/web/src/main.rs
EOF

COPY src-tauri/web ./src-tauri/web
COPY src-tauri/src/paths.rs ./src-tauri/src/paths.rs
COPY src-tauri/src/session_manager ./src-tauri/src/session_manager
COPY src-tauri/src/search_index ./src-tauri/src/search_index
RUN --mount=type=cache,id=acliv-cargo-registry,target=/root/.cargo/registry,sharing=locked \
    --mount=type=cache,id=acliv-cargo-git,target=/root/.cargo/git,sharing=locked <<'EOF'
set -eu
touch src-tauri/web/src/main.rs
cargo build --locked --release ${CARGO_BUILD_JOBS:+--jobs="$CARGO_BUILD_JOBS"} --manifest-path src-tauri/web/Cargo.toml
binary=src-tauri/web/target/release/acliv-web
size="$(wc -c < "$binary")"
echo "Built Web binary: $binary ($size bytes)"
test "$size" -gt 1000000

smoke_dist=/tmp/acliv-web-dist
mkdir -p "$smoke_dist"
printf '<!doctype html><html><body>ACLIV</body></html>\n' > "$smoke_dist/index.html"
startup_log=/tmp/acliv-web-startup.log
ACLIV_FRONTEND_DIST="$smoke_dist" ACLIV_HOST=127.0.0.1 ACLIV_PORT=17860 ACLIV_WEB_AUTH_ENABLED=0 "$binary" >"$startup_log" 2>&1 &
pid=$!
cleanup() {
    kill "$pid" 2>/dev/null || true
}
trap cleanup EXIT
sleep 1
if ! kill -0 "$pid" 2>/dev/null; then
    cat "$startup_log" >&2
    exit 1
fi
if ! grep -F -q "ACLIV (Web)" "$startup_log"; then
    cat "$startup_log" >&2
    exit 1
fi
cleanup
wait "$pid" || true
trap - EXIT

install -m 0755 "$binary" /app/acliv-web
EOF

FROM ${RUNTIME_IMAGE}
ARG ACLIV_IMAGE_TAG
ARG ACLIV_BUILD_REF
WORKDIR /app

RUN apk add --no-cache ca-certificates curl su-exec \
    && addgroup -g 1000 -S app \
    && adduser -u 1000 -S -G app app

COPY --from=frontend-builder --chown=app:app /app/dist /app/dist
COPY --from=backend-builder --chown=app:app /app/acliv-web /app/acliv-web
COPY --chown=app:app deploy/docker-entrypoint.sh /app/docker-entrypoint.sh

RUN test "$(wc -c < /app/acliv-web)" -gt 1000000 \
    && test -x /app/acliv-web \
    && chmod +x /app/docker-entrypoint.sh \
    && mkdir -p /app/data

ENV ACLIV_HOST=0.0.0.0
ENV ACLIV_PORT=17860
ENV ACLIV_IMAGE=ghcr.io/occva/acliv
ENV ACLIV_IMAGE_TAG=${ACLIV_IMAGE_TAG}
ENV ACLIV_BUILD_REF=${ACLIV_BUILD_REF}
ENV ACLIV_HOME=/app/data
ENV ACLIV_CLAUDE_DIR=/host-data/claude/projects
ENV ACLIV_CODEX_DIR=/host-data/codex/sessions
ENV ACLIV_GEMINI_DIR=/host-data/gemini/tmp
ENV ACLIV_OPENCLAW_DIR=/host-data/openclaw/agents
ENV ACLIV_OPENCODE_DIR=/host-data/opencode/storage
ENV ACLIV_PI_DIR=/host-data/pi/agent/sessions
ENV ACLIV_OMP_DIR=/host-data/omp/agent/sessions
ENV ACLIV_DSH_DIR=/host-data/dsh/sessions
ENV ACLIV_HERMES_DIR=/host-data/hermes
ENV ACLIV_RUN_AS_ROOT=0

EXPOSE 17860

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${ACLIV_PORT:-17860}/api/health" >/dev/null || exit 1

ENTRYPOINT ["/app/docker-entrypoint.sh"]
CMD ["/app/acliv-web"]
