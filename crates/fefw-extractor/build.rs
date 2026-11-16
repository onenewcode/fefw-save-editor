use std::path::{Path, PathBuf};
use std::process::Command;

fn git(root: &Path, arguments: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(arguments)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=../../Cargo.toml");
    println!("cargo:rerun-if-changed=../../Cargo.lock");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=../fefw-assets/src");
    println!("cargo:rerun-if-changed=../fefw-core/src");
    let manifest = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo provides manifest directory"),
    );
    let root = manifest
        .parent()
        .and_then(Path::parent)
        .expect("workspace crate path");
    for name in ["HEAD", "index"] {
        if let Some(path) = git(root, &["rev-parse", "--git-path", name]) {
            let path = PathBuf::from(path);
            let path = if path.is_absolute() {
                path
            } else {
                root.join(path)
            };
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
    if let Some(revision) = git(root, &["rev-parse", "HEAD"]) {
        println!("cargo:rustc-env=FEFW_EXTRACTOR_REVISION={revision}");
    }
    if let Some(status) = git(
        root,
        &[
            "status",
            "--porcelain",
            "--untracked-files=normal",
            "--",
            "Cargo.toml",
            "Cargo.lock",
            "crates/fefw-extractor",
            "crates/fefw-assets",
            "crates/fefw-core",
        ],
    ) {
        println!(
            "cargo:rustc-env=FEFW_EXTRACTOR_DIRTY={}",
            !status.is_empty()
        );
    }
}
