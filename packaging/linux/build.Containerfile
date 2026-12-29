FROM docker.io/library/ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive CARGO_HOME=/cargo RUSTUP_HOME=/rustup PATH=/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
RUN apt-get update -qq && apt-get install -y -qq --no-install-recommends \
    build-essential ca-certificates curl python3 file patchelf desktop-file-utils appstream zsync \
    libxkbcommon-dev libwayland-dev libxkbcommon-x11-0 libxcursor1 libxi6 libxrandr2 libxrender1 libwayland-cursor0 libwayland-egl1 \
    && rm -rf /var/lib/apt/lists/*
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal -t wasm32-unknown-unknown && chmod -R a+rwX /cargo /rustup
