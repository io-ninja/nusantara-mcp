# syntax=docker/dockerfile:1
# NUSANTARA MCP — Rust (rmcp), multi-stage.
# Build:  docker build -t nusantara-mcp .
# Run:    docker run --rm --network host -e PORT=8096 -e MCP_HOST=0.0.0.0 \
#           -e NUSANTARA_API_BASE=http://127.0.0.1:8094 nusantara-mcp
# Atau pakai docker-compose.yml (cara yang disarankan di VPS).

FROM rust:1-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock tools.json ./
COPY src ./src
RUN cargo build --release --locked

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates wget \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 app
WORKDIR /app
ENV PORT=8096
ENV MCP_HOST=0.0.0.0
ENV NUSANTARA_API_BASE=http://127.0.0.1:8094
COPY --from=build /app/target/release/nusantara-mcp ./nusantara-mcp
COPY data ./data
USER app
EXPOSE 8096
CMD ["./nusantara-mcp"]
