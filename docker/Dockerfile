# A build container with everything `cargo xtask check` needs, for hosts whose
# OS cannot provide Tauri 2's system libraries (webkit2gtk-4.1 and libsoup-3.0
# need Ubuntu 22.04 or later). See "Checking in Docker" in the README and D83.
#
# Built and run by docker/check.sh; the repository is mounted, not copied.
FROM ubuntu:24.04

ARG RUST_VERSION=1.98.1
ARG NODE_VERSION=24.23.0
ARG PLAYWRIGHT_VERSION=1.64.0

ENV DEBIAN_FRONTEND=noninteractive \
    RUSTUP_HOME=/usr/local/rustup \
    PATH=/usr/local/cargo/bin:/usr/local/node/bin:$PATH \
    PLAYWRIGHT_BROWSERS_PATH=/ms-playwright

# Tauri 2's Linux prerequisites, a C toolchain, and what the gate shells out to.
RUN apt-get update && apt-get install -y --no-install-recommends \
        build-essential pkg-config curl ca-certificates git file xz-utils \
        libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libdbus-1-dev \
        libayatana-appindicator3-dev librsvg2-dev libssl-dev \
        xvfb xauth \
    && rm -rf /var/lib/apt/lists/*

# Rust, pinned to the host's toolchain, with the plugin target and the lints.
RUN curl -sSf https://sh.rustup.rs | CARGO_HOME=/usr/local/cargo sh -s -- -y \
        --no-modify-path --profile minimal --default-toolchain "$RUST_VERSION" \
        --component clippy,rustfmt --target wasm32-wasip2 \
    && chmod -R a+rX /usr/local/rustup /usr/local/cargo

# Node, and the Chromium (with its system libraries) that the UI flows drive,
# at the Playwright version in app/ui/package-lock.json.
RUN curl -sSfL "https://nodejs.org/dist/v$NODE_VERSION/node-v$NODE_VERSION-linux-x64.tar.xz" \
        | tar -xJ -C /usr/local && mv "/usr/local/node-v$NODE_VERSION-linux-x64" /usr/local/node \
    && npx -y "playwright@$PLAYWRIGHT_VERSION" install --with-deps chromium \
    && rm -rf /var/lib/apt/lists/* /root/.npm \
    && chmod -R a+rX "$PLAYWRIGHT_BROWSERS_PATH"

# Mount points for the named volumes docker/check.sh uses. A new named volume
# copies these permissions, so the host user the container runs as can write.
RUN mkdir -p /cargo /home/dev /work/target && chmod 1777 /cargo /home/dev /work/target
ENV CARGO_HOME=/cargo HOME=/home/dev

WORKDIR /work
CMD ["cargo", "xtask", "check"]
