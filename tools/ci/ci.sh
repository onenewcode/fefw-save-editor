#!/usr/bin/env bash
# CI input validation and fast checks for GitHub Actions and local verification.
set -euo pipefail

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
CONFIG_FILE="$ROOT/.ci/config.json"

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
    rustup toolchain install "$TOOLCHAIN" --profile minimal --component rustfmt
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

main() {
    cd "$ROOT"

    local cmd="${1:-}"
    shift || true

    local skip_actionlint="false"
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --skip-actionlint)
                skip_actionlint="true"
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
        *)
            echo "Usage: $0 {config|fast} [--skip-actionlint]" >&2
            exit 2
            ;;
    esac
}

main "$@"
