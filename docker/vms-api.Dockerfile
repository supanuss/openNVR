FROM rust:1.92-slim-bullseye AS builder

WORKDIR /usr/src/app
# Copy the workspace manifests
COPY Cargo.toml Cargo.lock ./
COPY common/Cargo.toml common/
COPY vms-api/Cargo.toml vms-api/
COPY recorder-agent/Cargo.toml recorder-agent/
COPY playback-service/Cargo.toml playback-service/
COPY stream-orchestrator/Cargo.toml stream-orchestrator/
COPY edge-agent/Cargo.toml edge-agent/

# We need pkg-config and libssl-dev for some rust crates (e.g., native-tls/sqlx)
RUN apt-get update && apt-get install -y pkg-config libssl-dev && rm -rf /var/lib/apt/lists/*

# Copy the actual code
COPY common common
COPY vms-api vms-api
COPY recorder-agent recorder-agent
COPY playback-service playback-service
COPY stream-orchestrator stream-orchestrator
COPY edge-agent edge-agent

# Build only vms-api
RUN cargo build --release -p vms-api

FROM debian:bullseye-slim
RUN apt-get update && apt-get install -y ca-certificates libssl1.1 && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /usr/src/app/target/release/vms-api /app/vms-api
CMD ["./vms-api"]
