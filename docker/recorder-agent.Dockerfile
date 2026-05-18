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
COPY common/Cargo.toml common/
COPY vms-api/Cargo.toml vms-api/
COPY recorder-agent/Cargo.toml recorder-agent/
COPY playback-service/Cargo.toml playback-service/
COPY stream-orchestrator/Cargo.toml stream-orchestrator/
COPY edge-agent/Cargo.toml edge-agent/

COPY common common
COPY vms-api vms-api
COPY recorder-agent recorder-agent
COPY playback-service playback-service
COPY stream-orchestrator stream-orchestrator
COPY edge-agent edge-agent

RUN cargo build --release -p recorder-agent

FROM debian:bullseye-slim
# Install runtime GStreamer libraries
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
