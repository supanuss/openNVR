FROM rust:1.92-slim-bullseye AS builder

WORKDIR /usr/src/app

# Install GStreamer development files, pkg-config, and other build deps
RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    libglib2.0-dev \
    libgstreamer1.0-dev \
    libgstreamer-plugins-base1.0-dev \
    gstreamer1.0-plugins-base \
    gstreamer1.0-plugins-good \
    gstreamer1.0-plugins-bad \
    gstreamer1.0-plugins-ugly \
    gstreamer1.0-libav \
    gstreamer1.0-tools \
    gstreamer1.0-x \
    gstreamer1.0-alsa \
    gstreamer1.0-gl \
    gstreamer1.0-gtk3 \
    gstreamer1.0-qt5 \
    gstreamer1.0-pulseaudio \
    && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml Cargo.lock ./
COPY common common
COPY vms-api vms-api
COPY recorder-agent recorder-agent
COPY stream-orchestrator stream-orchestrator
COPY playback-service playback-service
COPY edge-agent edge-agent
COPY p2p-webrtc-agent p2p-webrtc-agent
COPY clouddeploy clouddeploy

# Build all workspace members
RUN cargo build --release

# -------------------------
# vms-api Stage
# -------------------------
FROM debian:bullseye-slim AS vms-api
RUN apt-get update && apt-get install -y ca-certificates libssl1.1 && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /usr/src/app/target/release/vms-api /app/vms-api
CMD ["./vms-api"]

# -------------------------
# playback-service Stage
# -------------------------
FROM debian:bullseye-slim AS playback-service
RUN apt-get update && apt-get install -y ca-certificates libssl1.1 && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /usr/src/app/target/release/playback-service /app/playback-service
CMD ["./playback-service"]

# -------------------------
# edge-agent Stage
# -------------------------
FROM debian:bullseye-slim AS edge-agent
RUN apt-get update && apt-get install -y ca-certificates libssl1.1 && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /usr/src/app/target/release/edge-agent /app/edge-agent
CMD ["./edge-agent"]

# -------------------------
# stream-orchestrator Stage
# -------------------------
FROM debian:bullseye-slim AS stream-orchestrator
RUN apt-get update && apt-get install -y ca-certificates libssl1.1 && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /usr/src/app/target/release/stream-orchestrator /app/stream-orchestrator
CMD ["./stream-orchestrator"]

# -------------------------
# recorder-agent Stage
# -------------------------
FROM debian:bullseye-slim AS recorder-agent
RUN apt-get update && apt-get install -y \
    ca-certificates \
    libssl1.1 \
    libglib2.0-0 \
    libgstreamer1.0-0 \
    libgstreamer-plugins-base1.0-0 \
    gstreamer1.0-plugins-base \
    gstreamer1.0-plugins-good \
    gstreamer1.0-plugins-bad \
    gstreamer1.0-plugins-ugly \
    gstreamer1.0-libav \
    gstreamer1.0-tools \
    gstreamer1.0-rtsp \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /usr/src/app/target/release/recorder-agent /app/recorder-agent
CMD ["./recorder-agent"]

# -------------------------
# clouddeploy Stage
# -------------------------
FROM debian:bullseye-slim AS clouddeploy
RUN apt-get update && apt-get install -y ca-certificates libssl1.1 && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /usr/src/app/target/release/clouddeploy /app/clouddeploy
CMD ["./clouddeploy"]
