//! Screenshot destination checks run before a copied fixture is mounted or any output is made.

use std::path::{Component, Path, PathBuf};

/// Checks the exact screenshot directory used by the test runner, without creating it.
pub(crate) fn validate_directory(
    requested: Option<&str>,
    copy_source: Option<&Path>,
) -> Result<PathBuf, String> {
    let output = requested.map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join(".cache/ui-snap/direct"),
        PathBuf::from,
    );
    if !output.is_absolute()
        || output
            .components()
            .any(|part| matches!(part, Component::ParentDir | Component::CurDir))
    {
        return Err(format!(
            "screenshot directory must be absolute and contain no traversal: {}",
            output.display()
        ));
    }
    if output.exists() && !output.is_dir() {
        return Err(format!(
            "screenshot output is not a directory: {}",
            output.display()
        ));
    }
    let Some(source) = copy_source else {
        return Ok(output);
    };
    let source = source
        .canonicalize()
        .map_err(|error| format!("resolve copy source {}: {error}", source.display()))?;
    let output = resolve_destination(&output)?;
    if contains(&source, &output)? || contains(&output, &source)? {
        return Err(format!(
            "copy source and screenshot output must be separate directories: {} and {}",
            source.display(),
            output.display()
        ));
    }
    if output.exists()
        && output
            .read_dir()
            .map_err(|error| format!("inspect screenshot output {}: {error}", output.display()))?
            .next()
            .transpose()
            .map_err(|error| format!("read screenshot output {}: {error}", output.display()))?
            .is_some()
    {
        return Err(format!(
            "copy screenshots require an empty output directory: {}",
            output.display()
        ));
    }
    Ok(output)
}

fn resolve_destination(path: &Path) -> Result<PathBuf, String> {
    let mut missing = Vec::new();
    let mut existing = path;
    while !existing.exists() {
        let name = existing.file_name().ok_or_else(|| {
            format!(
                "screenshot output has no existing ancestor: {}",
                path.display()
            )
        })?;
        missing.push(name);
        existing = existing
            .parent()
            .ok_or_else(|| format!("screenshot output has no parent: {}", path.display()))?;
    }
    let mut resolved = existing
        .canonicalize()
        .map_err(|error| format!("resolve screenshot output {}: {error}", existing.display()))?;
    for name in missing.into_iter().rev() {
        resolved.push(name);
    }
    Ok(resolved)
}

fn contains(directory: &Path, path: &Path) -> Result<bool, String> {
    if path.starts_with(directory) {
        return Ok(true);
    }
    if !directory.exists() {
        return Ok(false);
    }
    for ancestor in path.ancestors().filter(|ancestor| ancestor.exists()) {
        // Canonical path spelling alone misses case aliases on macOS. File identity also
        // handles a symlinked existing parent of a screenshot directory not created yet.
        if same_file::is_same_file(directory, ancestor).map_err(|error| {
            format!(
                "compare directory identity {} and {}: {error}",
                directory.display(),
                ancestor.display()
            )
        })? {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn overlap_is_rejected_before_output_creation_in_both_directions() {
        let root = tempfile::tempdir().expect("path test root");
        let source = root.path().join("source");
        fs::create_dir(&source).expect("source");
        fs::write(source.join("Auto"), b"original").expect("source save");
        for output in [&source, &source.join("new-output"), root.path()] {
            let error = validate_directory(output.to_str(), Some(&source)).expect_err("overlap");
            assert!(error.contains("must be separate"));
        }
        assert_eq!(
            fs::read(source.join("Auto")).expect("retained save"),
            b"original"
        );
        assert!(!source.join("new-output").exists());
    }

    #[test]
    fn directory_aliases_cannot_bypass_overlap_validation() {
        let root = tempfile::tempdir().expect("alias test root");
        let source = root.path().join("Original");
        fs::create_dir(&source).expect("source");
        let alias = root.path().join("original");
        if alias.exists() {
            for output in [&alias, &alias.join("new-output")] {
                assert!(validate_directory(output.to_str(), Some(&source)).is_err());
            }
        }
        #[cfg(unix)]
        {
            let linked = root.path().join("linked");
            std::os::unix::fs::symlink(&source, &linked).expect("source alias");
            assert!(validate_directory(linked.join("new-output").to_str(), Some(&source)).is_err());
            let nested = source.join("nested");
            fs::create_dir(&nested).expect("nested source");
            assert!(validate_directory(linked.to_str(), Some(&nested)).is_err());
            let descendant_alias = root.path().join("descendant-link");
            std::os::unix::fs::symlink(&nested, &descendant_alias).expect("descendant alias");
            assert!(
                validate_directory(descendant_alias.join("new-run").to_str(), Some(&source))
                    .is_err()
            );
        }
        assert!(!source.join("new-output").exists());
    }

    #[test]
    fn disjoint_destination_stays_uncreated_and_relative_paths_are_rejected() {
        let root = tempfile::tempdir().expect("separate path test root");
        let source = root.path().join("source");
        let output = root.path().join("screenshots/new-run");
        fs::create_dir(&source).expect("source");
        validate_directory(output.to_str(), Some(&source)).expect("separate output");
        assert!(!root.path().join("screenshots").exists());
        assert!(validate_directory(Some("screenshots"), Some(&source)).is_err());
        assert!(
            validate_directory(root.path().join("other/../source").to_str(), Some(&source))
                .is_err()
        );
        fs::create_dir_all(&output).expect("existing output");
        let original = source.join("Auto");
        fs::write(&original, b"original save").expect("original save");
        fs::hard_link(&original, output.join("copied-workbench.png")).expect("output alias");
        assert!(validate_directory(output.to_str(), Some(&source)).is_err());
        assert_eq!(
            fs::read(&original).expect("retained source"),
            b"original save"
        );
    }
}
