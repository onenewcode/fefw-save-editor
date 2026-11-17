#!/usr/bin/env sh
# Fetch the published game catalog data into crates/fefw-assets/data.
#
# The catalog is not tracked by Git; it ships as the `fefw-assets-data.tar.zst` GitHub
# Release asset. This wrapper only exists for the bootstrap case: `fefw-assets` fails the
# build when the data is missing, so the first fetch has to opt out of that check while the
# extractor binary itself is compiled.
#
# Usage:
#   tools/fetch_data.sh                  # newest release that publishes the catalog
#   tools/fetch_data.sh --tag data-v1    # pinned release tag
#   FEFW_DATA_RELEASE_TAG=data-v1 tools/fetch_data.sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$repo_root"

FEFW_DATA_BOOTSTRAP=1 cargo run --quiet -p fefw-extractor -- data fetch "$@"
