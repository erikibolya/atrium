# Atrium headless worker image (Linux).
#
# The OpenCode binary and provider credentials are owner-provided and are NOT baked into this
# image. Mount the owner-managed binary at /opt/atrium/bin/opencode (or set
# ATRIUM_WORKER_OPENCODE_BIN), mount worker config/token/auth files as read-only secrets, and
# keep /var/lib/atrium-worker on a native Linux volume. Build context is the repository root:
#
#   docker build -f deploy/worker/Dockerfile -t atrium-worker:dev .
#
# Run example (do not put secrets in the command line):
#   docker run --rm \
#     --env-file /etc/atrium-worker/worker.env \
#     -v /etc/atrium-worker/worker.token:/etc/atrium-worker/worker.token:ro \
#     -v /etc/atrium-worker/opencode:/etc/atrium-worker/opencode:ro \
#     -v /opt/opencode/bin/opencode:/opt/atrium/bin/opencode:ro \
#     -v atrium-worker-data:/var/lib/atrium-worker \
#     atrium-worker:dev

FROM rust:1-bookworm AS builder
WORKDIR /workspace
COPY Cargo.toml Cargo.lock rust-toolchain.toml rustfmt.toml ./
COPY crates ./crates
ARG ATRIUM_BUILD_COMMIT=unknown
ENV ATRIUM_BUILD_COMMIT=${ATRIUM_BUILD_COMMIT}
ARG CARGO_BUILD_JOBS=2
RUN cargo build --jobs "$CARGO_BUILD_JOBS" --release --locked \
    -p atrium-worker --bin atrium-worker \
    -p atrium-renderer --bin atrium-renderer-static-html

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates git bubblewrap \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --home-dir /var/lib/atrium-worker --shell /usr/sbin/nologin atrium-worker \
    && mkdir -p /opt/atrium/bin /etc/atrium-worker /var/lib/atrium-worker/data /var/lib/atrium-worker/repos /var/lib/atrium-worker/worktrees /var/lib/atrium-worker/tmp \
    && chown -R atrium-worker:atrium-worker /var/lib/atrium-worker \
    && chmod 0700 /var/lib/atrium-worker/data /var/lib/atrium-worker/tmp

COPY --from=builder /workspace/target/release/atrium-worker /opt/atrium/bin/atrium-worker
COPY --from=builder /workspace/target/release/atrium-renderer-static-html /opt/atrium/bin/atrium-renderer-static-html
COPY packages/atrium-modulator/src/ /opt/atrium/bin/atrium-modulator/
RUN chmod 0755 /opt/atrium/bin/atrium-worker /opt/atrium/bin/atrium-renderer-static-html

USER atrium-worker
WORKDIR /var/lib/atrium-worker
VOLUME ["/var/lib/atrium-worker"]
ENTRYPOINT ["/opt/atrium/bin/atrium-worker"]
