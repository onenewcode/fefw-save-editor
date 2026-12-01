FROM ubuntu:24.04

ENV PATH=/root/.cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin

RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    build-essential ca-certificates coreutils curl git jq libgtk-4-dev \
    libgstreamer-plugins-base1.0-dev libgstreamer1.0-dev pkg-config tar zstd \
    && rm -rf /var/lib/apt/lists/*

COPY .ci/config.json /etc/fefw-ci.json

RUN curl --fail --silent --show-error https://sh.rustup.rs -o /tmp/rustup.sh \
    && sh /tmp/rustup.sh -y --profile minimal --component clippy --component rustfmt \
       --default-toolchain "$(jq -er '.toolchain' /etc/fefw-ci.json)" \
    && rm /tmp/rustup.sh
