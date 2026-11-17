//! Opt-in export of the synthetic UI fixture for manual and visual review.
//!
//! The automated suites build their fixture in a temporary directory and delete it. Reviewing
//! every screen of the running desktop app needs the same fixture on disk, so this test writes
//! it when `FEFW_EXPORT_UI_FIXTURE` names a destination directory:
//!
//! ```bash
//! FEFW_EXPORT_UI_FIXTURE=/tmp/fefw-ui-fixture \
//!   cargo test -p fefw-ui --test ui_fixture_export
//! ```
//!
//! Without the variable the test does nothing, so it stays inert in the regular suite.

mod support;

use std::fs;
use std::path::PathBuf;

#[test]
fn export_manual_review_fixture_when_requested() {
    let Some(destination) = std::env::var_os("FEFW_EXPORT_UI_FIXTURE") else {
        return;
    };
    let destination = PathBuf::from(destination);
    fs::create_dir_all(&destination).expect("create fixture directory");

    let save = support::synthetic_save_bytes();
    for name in ["Auto", "Chapter_One", "Chapter_Two"] {
        fs::write(destination.join(name), &save).expect("write synthetic save");
    }
    fs::create_dir_all(destination.join("nested")).expect("create nested directory");
    fs::write(destination.join("nested/Route_Ism"), &save).expect("write nested save");
    // Root `Global` is excluded from the managed workspace and `Auto.bak` is a protected backup;
    // both are present so the running app shows the same exclusions the automated suites assert.
    fs::write(destination.join("Global"), b"excluded root catalog").expect("write root Global");
    fs::write(destination.join("Auto.bak"), &save).expect("write backup");

    println!("exported UI fixture to {}", destination.display());
}
