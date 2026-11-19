//! Build-time guard: the generated game catalog data must be present.
//!
//! `crates/fefw-assets/data/` is not tracked by Git. It is published as a GitHub Release
//! asset and fetched locally, so a build without it would silently produce a binary whose
//! `CatalogResolver` cannot resolve a single display name. Failing the build here keeps the
//! failure at compile time, where the fix is obvious, instead of at the first save load.

use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=FEFW_DATA_DIR");
    println!("cargo:rerun-if-env-changed=FEFW_DATA_BOOTSTRAP");

    let manifest_dir = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"),
    );
    let data_dir = std::env::var_os("FEFW_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest_dir.join("data"));
    println!("cargo:rerun-if-changed={}", data_dir.display());

    let mut problems = Vec::new();
    if !data_dir.join("common").join("common.rkyv").is_file() {
        problems.push("common/common.rkyv (language-free support topology)".to_owned());
    }
    let languages = language_archives(&data_dir);
    if languages.is_empty() {
        problems.push("data/<language>/catalog.rkyv (at least one localized catalog)".to_owned());
    }

    if problems.is_empty() {
        return;
    }

    // Narrow, explicit bootstrap path: the fetch command lives in `fefw-extractor`, which
    // itself depends on this crate, so the very first build has to opt out of the check.
    // Accept the exact value `1` only: an inherited `0` (or any other value) must not
    // silently disable the missing-data guard.
    if std::env::var_os("FEFW_DATA_BOOTSTRAP").as_deref() == Some(std::ffi::OsStr::new("1")) {
        println!(
            "cargo:warning=FEFW_DATA_BOOTSTRAP=1 is set: building fefw-assets without catalog data"
        );
        return;
    }

    panic!(
        "\n\nfefw-assets cannot build: the generated game catalog data is missing.\n\
         \n\
         Looked in: {data}\n\
         Missing:\n{missing}\
         \n\
         The catalog is published as a GitHub Release asset instead of being tracked in Git.\n\
         Install it with one of:\n\
         \n\
           tools/fetch_data.sh                          # bootstrap wrapper around the command below\n\
           FEFW_DATA_BOOTSTRAP=1 cargo run -p fefw-extractor -- data fetch\n\
           FEFW_DATA_DIR=/path/to/catalog/data          # reuse an existing catalog\n\
         \n\
         The catalog is fetched from GitHub Releases (repository onenewcode/fefw-save-editor);\n\
         set FEFW_DATA_RELEASE_TAG to pin a specific release tag.\n\
         \n",
        data = data_dir.display(),
        missing = problems
            .iter()
            .map(|problem| format!("  - {problem}\n"))
            .collect::<String>(),
    );
}

fn language_archives(data_dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(data_dir) else {
        return Vec::new();
    };
    let mut languages = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .filter(|entry| entry.path().join("catalog.rkyv").is_file())
        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
        .filter(|name| name != "common")
        .collect::<Vec<_>>();
    languages.sort();
    languages
}
