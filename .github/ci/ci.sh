#!/usr/bin/env bash
# Shared CI checks, catalog preparation, and release packaging for both hosts.
set -euo pipefail

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
CONFIG_FILE="$ROOT/.ci/config.json"
CATALOG_CACHE="$ROOT/.cache/fefw-assets-data.tar.zst"
export PATH="$HOME/.cargo/bin:$PATH"

die() {
    echo "CI failed: $*" >&2
    exit 1
}

require_cmd() {
    command -v "$1" >/dev/null 2>&1 || die "missing required command: $1"
}

load_configuration() {
    require_cmd jq
    [[ -f "$CONFIG_FILE" ]] || die "missing $CONFIG_FILE"

    TOOLCHAIN=$(jq -er '.toolchain // empty' "$CONFIG_FILE") || die "missing toolchain"
    [[ "$TOOLCHAIN" == "stable" ]] || die "CI must follow the current stable compiler"

    CATALOG_REPO=$(jq -er '.catalog.repository // empty' "$CONFIG_FILE") || die "missing catalog repository"
    [[ "$CATALOG_REPO" =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]] || die "invalid catalog repository"

    CATALOG_TAG=$(jq -er '.catalog.tag // empty' "$CONFIG_FILE") || die "missing catalog tag"
    [[ "$CATALOG_TAG" =~ ^[A-Za-z0-9_.-]+$ ]] || die "invalid catalog tag"

    CATALOG_SHA256=$(jq -er '.catalog.sha256 // empty' "$CONFIG_FILE") || die "missing catalog SHA-256"
    [[ "$CATALOG_SHA256" =~ ^[0-9a-f]{64}$ ]] || die "invalid catalog SHA-256"

    CATALOG_COMMIT=$(jq -er '.cnb_catalog.commit // empty' "$CONFIG_FILE" 2>/dev/null || true)
    CNB_CATALOG_SHA256=$(jq -er '.cnb_catalog.sha256 // empty' "$CONFIG_FILE" 2>/dev/null || true)
    if [[ -n "$CATALOG_COMMIT" ]]; then
        [[ "$CATALOG_COMMIT" =~ ^[0-9a-f]{40}$ ]] || die "invalid CNB catalog commit"
        [[ "$CNB_CATALOG_SHA256" =~ ^[0-9a-f]{64}$ ]] || die "invalid CNB catalog SHA-256"
    fi
}

publish_configuration() {
    if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
        {
            printf 'toolchain=%s\n' "$TOOLCHAIN"
            printf 'catalog-repository=%s\n' "$CATALOG_REPO"
            printf 'catalog-tag=%s\n' "$CATALOG_TAG"
            printf 'catalog-sha256=%s\n' "$CATALOG_SHA256"
        } >> "$GITHUB_OUTPUT"
    fi

    jq -nc \
        --arg toolchain "$TOOLCHAIN" \
        --arg repo "$CATALOG_REPO" \
        --arg tag "$CATALOG_TAG" \
        --arg sha "$CATALOG_SHA256" \
        '{"toolchain": $toolchain, "catalog-repository": $repo, "catalog-tag": $tag, "catalog-sha256": $sha}'
}

run_fast() {
    local skip_actionlint="${1:-false}"

    publish_configuration
    install_toolchain rustfmt
    cargo "+$TOOLCHAIN" fmt --all --check

    local base_sha="${BASE_SHA:-}"
    if [[ -n "$base_sha" && ! "$base_sha" =~ ^0+$ ]]; then
        [[ "$base_sha" =~ ^[0-9a-f]{40,64}$ ]] || die "invalid Git base revision"
        git fetch --no-tags --depth=1 origin "$base_sha"
        git diff --check "$base_sha" HEAD
    else
        git show --format= --diff-merges=first-parent --check HEAD
        git diff --check
    fi

    if [[ "$skip_actionlint" != "true" ]]; then
        actionlint -shellcheck=
    fi
}

install_toolchain() {
    local args=(--profile minimal)
    local component
    for component in "$@"; do
        args+=(--component "$component")
    done
    rustup toolchain install "$TOOLCHAIN" "${args[@]}"
}

file_sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{print $1}'
    else
        openssl dgst -sha256 "$1" | awk '{print $NF}'
    fi
}

download_from_github() {
    local destination=$1
    local token=${GITHUB_TOKEN:-${GH_TOKEN:-}}
    local accept='application/vnd.github+json'
    local url="https://api.github.com/repos/$CATALOG_REPO/releases/tags/$CATALOG_TAG"
    local response asset_id

    if [[ -z "$token" ]] && command -v gh >/dev/null 2>&1; then
        token=$(gh auth token 2>/dev/null || true)
    fi

    if [[ -n "$token" ]]; then
        response=$(curl --fail --silent --show-error --location --retry 3 --max-time 120 \
            --header "Accept: $accept" --header "Authorization: Bearer $token" "$url") || return 1
        asset_id=$(jq -er --arg name fefw-assets-data.tar.zst \
            '.assets[] | select(.name == $name) | .id' <<<"$response") || return 1
        curl --fail --silent --show-error --location --retry 3 --max-time 600 \
            --header "Accept: application/octet-stream" \
            --header "Authorization: Bearer $token" \
            --output "$destination" \
            "https://api.github.com/repos/$CATALOG_REPO/releases/assets/$asset_id"
        return
    fi

    curl --fail --silent --show-error --location --retry 3 --max-time 600 \
        --header "Accept: application/octet-stream" \
        --output "$destination" \
        "https://github.com/$CATALOG_REPO/releases/download/$CATALOG_TAG/fefw-assets-data.tar.zst"
}

download_from_cnb() {
    local destination=$1
    [[ -n "$CATALOG_COMMIT" ]] || die "CNB build requires cnb_catalog.commit in $CONFIG_FILE"
    [[ -n "${CNB_TOKEN:-}" ]] || die "CNB build requires the temporary build token"
    curl --fail --silent --show-error --location --retry 3 --max-time 600 \
        --header "Authorization: Bearer $CNB_TOKEN" \
        --output "$destination" \
        "https://api.cnb.cool/$CATALOG_REPO/-/commit-assets/download/$CATALOG_COMMIT/fefw-assets-data.tar.zst"
}

download_catalog() {
    local destination=$1
    local source=${FEFW_CATALOG_SOURCE:-}
    if [[ -z "$source" ]]; then
        if [[ -n "${CNB:-}" ]]; then
            source=cnb
        else
            source=github
        fi
    fi
    case "$source" in
        github)
            download_from_github "$destination"
            ;;
        cnb)
            download_from_cnb "$destination"
            ;;
        *)
            die "invalid FEFW_CATALOG_SOURCE: $source"
            ;;
    esac
}

catalog() {
    local source=${FEFW_CATALOG_SOURCE:-}
    if [[ -z "$source" ]]; then
        if [[ -n "${CNB:-}" ]]; then
            source=cnb
        else
            source=github
        fi
    fi
    mkdir -p "$(dirname "$CATALOG_CACHE")"
    if [[ ! -f "$CATALOG_CACHE" ]]; then
        local part="$CATALOG_CACHE.download"
        trap 'rm -f "$part"' RETURN
        download_catalog "$part"
        mv "$part" "$CATALOG_CACHE"
        trap - RETURN
    fi

    local expected=$CATALOG_SHA256
    if [[ "$source" == "cnb" ]]; then
        expected=$CNB_CATALOG_SHA256
    fi
    [[ "$(file_sha256 "$CATALOG_CACHE")" == "$expected" ]] || die "catalog SHA-256 mismatch"
    rm -rf "$ROOT/crates/fefw-assets/data"
    mkdir -p "$ROOT/crates/fefw-assets/data"
    tar -xf "$CATALOG_CACHE" -C "$ROOT/crates/fefw-assets"
    cargo "+$TOOLCHAIN" run --locked --quiet -p fefw-extractor -- \
        data verify --archive "$CATALOG_CACHE"
}

run_platform() {
    install_toolchain clippy rustfmt
    local expected_host=${1:-}
    if [[ -n "$expected_host" ]]; then
        local actual_host
        actual_host=$(rustc "+$TOOLCHAIN" -vV | sed -n 's/^host: //p')
        [[ "$actual_host" == "$expected_host" ]] \
            || die "runner host $actual_host does not match $expected_host"
    fi
    cargo "+$TOOLCHAIN" clippy --locked --workspace --all-targets -- -D warnings
    cargo "+$TOOLCHAIN" test --locked --workspace --all-targets
    if [[ "$(rustc "+$TOOLCHAIN" -vV | sed -n 's/^host: //p')" == "x86_64-unknown-linux-gnu" ]]; then
        cargo "+$TOOLCHAIN" test --locked --workspace --doc
    fi
    cargo "+$TOOLCHAIN" build --locked --bin fefw-ui --bin fefw-editor
}

run_linux() {
    run_fast "${SKIP_ACTIONLINT:-false}"
    catalog
    run_platform x86_64-unknown-linux-gnu
    local msrv
    msrv=$(sed -n 's/^rust-version = "\(.*\)"$/\1/p' "$ROOT/Cargo.toml")
    [[ -n "$msrv" ]] || die "missing workspace rust-version"
    rustup toolchain install "$msrv" --profile minimal
    cargo "+$msrv" test --locked --workspace
}

package_release() {
    local tag=${1:-}
    [[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.-]+)?$ ]] \
        || die "invalid release tag: $tag"

    install_toolchain
    catalog
    cargo "+$TOOLCHAIN" build --locked --release --bin fefw-ui --bin fefw-editor

    local package_dir="$ROOT/dist/package"
    local archive_name="fefw-editor-linux-x86_64.tar.gz"
    rm -rf "$ROOT/dist"
    mkdir -p "$package_dir"
    cp "$ROOT/target/release/fefw-ui" "$ROOT/target/release/fefw-editor" "$package_dir/"
    cp -R "$ROOT/crates/fefw-assets/data" "$ROOT/crates/fefw-ui/locales" "$package_dir/"
    tar -czf "$ROOT/dist/$archive_name" -C "$package_dir" .
    tar -tzf "$ROOT/dist/$archive_name" >/dev/null
    cp "$CATALOG_CACHE" "$ROOT/dist/"

    for archive in "$ROOT"/dist/*.tar.gz "$ROOT"/dist/*.tar.zst; do
        [[ -f "$archive" ]] || continue
        (
            cd "$ROOT/dist"
            sha256sum "$(basename "$archive")" > "$(basename "$archive").sha256"
        )
    done

    (
        cd "$ROOT/dist"
        shopt -s nullglob
        local artifacts=(*.tar.gz *.tar.zst *.sha256)
        [[ ${#artifacts[@]} -eq 4 ]] \
            || die "expected four release artifacts, found ${#artifacts[@]}"
        sha256sum --check --strict ./*.sha256
    )
}

release() {
    local tag=${1:-}
    local skip_actionlint=${2:-false}
    if [[ -n "${GITHUB_ACTIONS:-}" ]]; then
        package_release "$tag"
        return
    fi
    [[ -n "${CNB_TOKEN:-}" ]] || die "CNB release requires the temporary build token"
    SKIP_ACTIONLINT="$skip_actionlint" run_linux
    package_release "$tag"
}

main() {
    cd "$ROOT"

    local cmd="${1:-}"
    [[ -n "$cmd" ]] || {
        echo "Usage: $0 {config|fast|platform|linux|catalog|release|package} [options]" >&2
        exit 2
    }
    shift || true

    local skip_actionlint="false"
    local expected_host=""
    local release_tag=""
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --skip-actionlint)
                skip_actionlint="true"
                ;;
            --expected-host)
                [[ $# -ge 2 ]] || die "--expected-host requires a value"
                expected_host=$2
                shift
                ;;
            --tag)
                [[ $# -ge 2 ]] || die "--tag requires a value"
                release_tag=$2
                shift
                ;;
            *)
                die "unknown argument: $1"
                ;;
        esac
        shift
    done

    load_configuration

    case "$cmd" in
        config)
            publish_configuration
            ;;
        fast)
            run_fast "$skip_actionlint"
            ;;
        platform)
            run_platform "$expected_host"
            ;;
        linux)
            SKIP_ACTIONLINT="$skip_actionlint" run_linux
            ;;
        catalog)
            catalog
            ;;
        release)
            release "$release_tag" "$skip_actionlint"
            ;;
        package)
            package_release "$release_tag"
            ;;
        *)
            echo "Usage: $0 {config|fast|platform|linux|catalog|release|package} [options]" >&2
            echo "  fast [--skip-actionlint]" >&2
            echo "  platform --expected-host <triple>" >&2
            echo "  linux [--skip-actionlint]" >&2
            echo "  catalog" >&2
            echo "  release --tag <vX.Y.Z>" >&2
            echo "  package --tag <vX.Y.Z>" >&2
            exit 2
            ;;
    esac
}

main "$@"
