FROM ubuntu:24.04 AS dependencies

ENV PATH=/root/.cargo/bin:/opt/osxcross/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin

RUN sed -i \
    -e 's|http://archive.ubuntu.com/ubuntu|http://mirrors.tuna.tsinghua.edu.cn/ubuntu|g' \
    -e 's|http://security.ubuntu.com/ubuntu|http://mirrors.tuna.tsinghua.edu.cn/ubuntu|g' \
    /etc/apt/sources.list.d/ubuntu.sources

RUN apt-get update \
    && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
       bash build-essential bzip2 ca-certificates clang cmake coreutils curl git \
       gzip jq libbz2-dev libclang-dev libgtk-4-dev \
       libgstreamer-plugins-base1.0-dev libgstreamer1.0-dev liblzma-dev libssl-dev \
       libxml2-dev lld llvm ninja-build patch pkg-config python3 sed tar unzip \
       xz-utils zip zstd zlib1g-dev \
    && rm -rf /var/lib/apt/lists/*

COPY .ci/config.json /etc/fefw-ci.json

FROM dependencies AS osxcross

RUN osxcross_commit=$(jq -er '.cnb_release.osxcross_commit' /etc/fefw-ci.json) \
    && git clone --filter=blob:none --no-checkout https://github.com/tpoechtrager/osxcross.git /tmp/osxcross \
    && git -C /tmp/osxcross checkout --detach "$osxcross_commit"

RUN sdk_version=$(jq -er '.macos_sdk.version' /etc/fefw-ci.json) \
    && sdk_url=$(jq -er '.macos_sdk.url' /etc/fefw-ci.json) \
    && sdk_sha256=$(jq -er '.macos_sdk.sha256' /etc/fefw-ci.json) \
    && sdk_archive="/tmp/osxcross/tarballs/MacOSX$sdk_version.sdk.tar.xz" \
    && mkdir -p /tmp/osxcross/tarballs \
    && curl --fail --silent --show-error --location --retry 3 --max-time 900 \
       "$sdk_url" -o "$sdk_archive" \
    && printf '%s  %s\n' "$sdk_sha256" "$sdk_archive" | sha256sum --check --strict -

RUN deployment_target=$(jq -er '.cnb_release.macos_deployment_target' /etc/fefw-ci.json) \
    && sdk_version=$(jq -er '.macos_sdk.version' /etc/fefw-ci.json) \
    && cd /tmp/osxcross \
    && UNATTENDED=1 BUILD_FLAVOR=stable TARGET_DIR=/opt/osxcross \
       DEFAULT_DEPLOYMENT_TARGET="$deployment_target" ENABLE_ARCHS=arm64 ./build.sh \
    && ln -sfn "MacOSX$sdk_version.sdk" /opt/osxcross/SDK/MacOSX.sdk

FROM dependencies AS release

RUN curl --fail --silent --show-error https://sh.rustup.rs -o /tmp/rustup.sh \
    && sh /tmp/rustup.sh -y --profile minimal \
       --default-toolchain "$(jq -er '.toolchain' /etc/fefw-ci.json)" \
       --component clippy --component rustfmt --component llvm-tools \
       --target aarch64-apple-darwin --target x86_64-pc-windows-msvc \
    && rm /tmp/rustup.sh

RUN cargo_xwin_version=$(jq -er '.cnb_release.cargo_xwin_version' /etc/fefw-ci.json) \
    && cargo install --locked --version "$cargo_xwin_version" cargo-xwin

COPY --from=osxcross /opt/osxcross /opt/osxcross
