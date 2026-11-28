use std::fs;
use std::path::{Path, PathBuf};

fn rust_sources(directory: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(directory).expect("presentation directory exists") {
        let path = entry.expect("presentation entry is readable").path();
        if path.is_dir() {
            paths.extend(rust_sources(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            paths.push(path);
        }
    }
    paths.sort();
    paths
}

#[test]
fn features_consume_shared_controls_without_application_shortcuts() {
    let source_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for directory in ["views", "components"] {
        for path in rust_sources(&source_root.join(directory)) {
            let source = fs::read_to_string(&path).expect("presentation source is readable");
            assert!(
                !source.contains("nsh_base"),
                "{} must consume crate::ui",
                path.display()
            );
            assert!(
                !source.contains("mod+s"),
                "{} adds an application shortcut",
                path.display()
            );
            if directory == "components" {
                assert!(
                    !source.contains("on_key"),
                    "{} must leave keyboard ownership with controls",
                    path.display()
                );
            }
        }
    }
    let app = fs::read_to_string(source_root.join("app.rs")).expect("composition root exists");
    assert!(
        !app.contains("on_key"),
        "the composition root must not dispatch global keystrokes"
    );
}

#[test]
fn feature_geometry_uses_named_dimensions_and_the_spacing_scale() {
    let source_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut violations = Vec::new();
    for directory in ["views", "components"] {
        for path in rust_sources(&source_root.join(directory)) {
            let source = fs::read_to_string(&path).expect("presentation source is readable");
            for (line_index, line) in source.lines().enumerate() {
                for expression in line.split("px(").skip(1) {
                    let Some((argument, _)) = expression.split_once(')') else {
                        continue;
                    };
                    if let Ok(value) = argument.trim().parse::<f32>()
                        && value != 0.0
                        && value != 1.0
                    {
                        violations.push(format!(
                            "{}:{}: px({argument})",
                            path.display(),
                            line_index + 1
                        ));
                    }
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "use spacing utilities or named geometry; zero flex constraints and one-point borders remain structural:\n{}",
        violations.join("\n")
    );
}
