# Tools

## Catalog data

Prepare the catalog required for Rust builds:

```bash
tools/fetch_data.sh
```

See the [extractor guide](../crates/fefw-extractor/README.md) for extraction, validation and
packaging. Extraction regenerates language catalogs; bundles also require `common/common.rkyv`.

## Verification

The [testing guide](../docs/testing/README.md) owns workspace checks. Run headless UI tests with
`cargo test -p fefw-ui`; use [`ui-visual/`](ui-visual/README.md) for native inspection and screenshots.

Validate workflows with actionlint and ShellCheck installed:

```bash
bash -c 'shopt -s nullglob; actionlint .github/workflows/*.yml .github/workflows/*.yaml'
```

The shared [Rust preparation action](../.github/actions/prepare-rust/action.yml) owns toolchain,
host, cache and catalog setup from `.ci/config.json`. Check its metadata and Bash separately;
actionlint checks the caller workflows.
