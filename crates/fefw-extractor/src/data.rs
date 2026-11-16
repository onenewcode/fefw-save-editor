//! Game catalog data release tooling: pack, verify, install, fetch, and upload.
//!
//! The generated catalog under `crates/fefw-assets/data/` is not tracked by Git. It is
//! published as a GitHub Release asset (`fefw-assets-data.tar.zst` plus a detached
//! `.sha256`), and every build consumes a local copy that the `fefw-assets` build script
//! requires to exist.
//!
//! The archive is a Zstandard-compressed tar with a self-describing layout:
//!
//! ```text
//! manifest.json            # format version, generator, per-file SHA-256 and byte length
//! data/common/common.rkyv  # language-free topology archive
//! data/<lang>/catalog.rkyv # localized catalog archives
//! ```
//!
//! `pack` writes that archive, `verify` re-reads and validates it, `install` replaces a
//! local data directory atomically, `fetch` downloads the release asset and installs it,
//! and `upload` publishes the archive and checksum through the GitHub Releases API using
//! the system `curl` binary (no TLS or HTTP crate dependency).

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use fefw_core::{Result, SaveError};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// File name of the published catalog data archive.
pub const DATA_ARCHIVE_NAME: &str = "fefw-assets-data.tar.zst";
/// File name of the archive manifest.
pub const DATA_MANIFEST_NAME: &str = "manifest.json";
/// Layout version of the data archive itself (not of the `rkyv` catalogs).
pub const DATA_ARCHIVE_FORMAT_VERSION: u32 = 1;
/// Default GitHub repository that publishes the catalog data.
pub const DEFAULT_DATA_REPOSITORY: &str = "onenewcode/fefw-save-editor";
/// Root entry inside the archive that holds the catalog tree.
const DATA_ROOT: &str = "data";

fn data_error(message: impl Into<String>) -> SaveError {
    SaveError::Corrupted(message.into())
}

/// One archived catalog file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataFile {
    /// Archive-relative path with `/` separators, for example `data/en/catalog.rkyv`.
    pub path: String,
    /// Lowercase hexadecimal SHA-256 of the file contents.
    pub sha256: String,
    /// File length in bytes.
    pub bytes: u64,
}

/// `manifest.json` stored at the archive root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataManifest {
    pub format_version: u32,
    pub generator: String,
    pub created_at: u64,
    /// `COMMON_CATALOG_FORMAT_VERSION` of the packaged `common.rkyv`.
    pub common_format_version: u32,
    /// Zero denotes legacy display archives; positive values identify the language envelope.
    #[serde(default)]
    pub language_format_version: u32,
    /// Language codes present in the archive, sorted.
    pub languages: Vec<String>,
    /// Every packaged file, sorted by path.
    pub files: Vec<DataFile>,
}

impl DataManifest {
    /// Scan a local catalog data directory and describe it.
    ///
    /// # Errors
    ///
    /// Returns an error when the directory is missing, empty, or unreadable, or when the
    /// mandatory `common/common.rkyv` archive is absent.
    pub fn scan(data_dir: &Path) -> Result<Self> {
        if !data_dir.is_dir() {
            return Err(data_error(format!(
                "catalog data directory {} does not exist; run `fefw-extractor extract` or \
                 `fefw-extractor data fetch` first",
                data_dir.display()
            )));
        }

        let mut relative_paths = Vec::new();
        collect_files(data_dir, Path::new(""), &mut relative_paths)?;
        relative_paths.sort();

        let mut files = Vec::with_capacity(relative_paths.len());
        let mut languages = BTreeSet::new();
        let mut language_formats = BTreeSet::new();
        for relative in &relative_paths {
            let absolute = data_dir.join(relative);
            let bytes = fs::read(&absolute)?;
            let archive_path = format!("{DATA_ROOT}/{relative}");
            if let Some(language) = language_of(&archive_path) {
                languages.insert(language.to_owned());
                language_formats.insert(
                    fefw_assets::catalog::language_catalog_format_version(&bytes).map_err(
                        |error| {
                            data_error(format!("{language} catalog envelope is invalid: {error}"))
                        },
                    )?,
                );
            }
            files.push(DataFile {
                path: archive_path,
                sha256: sha256_hex(&bytes),
                bytes: bytes.len() as u64,
            });
        }

        if !files
            .iter()
            .any(|file| file.path == format!("{DATA_ROOT}/common/common.rkyv"))
        {
            return Err(data_error(format!(
                "{} does not contain common/common.rkyv; the language-free topology archive \
                 is mandatory",
                data_dir.display()
            )));
        }
        if languages.is_empty() {
            return Err(data_error(format!(
                "{} contains no data/<language>/catalog.rkyv archive",
                data_dir.display()
            )));
        }
        if language_formats.len() != 1 {
            return Err(data_error(
                "catalog data mixes legacy and entity-backed language archives; rebuild all languages before packaging",
            ));
        }

        Ok(Self {
            format_version: DATA_ARCHIVE_FORMAT_VERSION,
            generator: format!("fefw-extractor {}", env!("CARGO_PKG_VERSION")),
            created_at: now_secs(),
            common_format_version: fefw_assets::catalog::COMMON_CATALOG_FORMAT_VERSION,
            language_format_version: *language_formats.first().expect("nonempty language set"),
            languages: languages.into_iter().collect(),
            files,
        })
    }

    /// Verify every described file inside `root` and reject unexpected files.
    ///
    /// # Errors
    ///
    /// Returns an error on a missing file, a length or SHA-256 mismatch, or an extra file.
    pub fn verify_dir(&self, root: &Path) -> Result<()> {
        let mut expected = BTreeSet::new();
        for file in &self.files {
            let relative = file
                .path
                .strip_prefix(&format!("{DATA_ROOT}/"))
                .ok_or_else(|| {
                    data_error(format!(
                        "manifest path {} is not under {DATA_ROOT}/",
                        file.path
                    ))
                })?;
            expected.insert(relative.to_owned());

            let absolute = root.join(relative);
            let bytes = fs::read(&absolute).map_err(|error| {
                data_error(format!(
                    "missing catalog file {} ({}): {error}",
                    absolute.display(),
                    file.path
                ))
            })?;
            if bytes.len() as u64 != file.bytes {
                return Err(data_error(format!(
                    "catalog file {} has {} bytes, manifest records {}",
                    absolute.display(),
                    bytes.len(),
                    file.bytes
                )));
            }
            let actual = sha256_hex(&bytes);
            if actual != file.sha256 {
                return Err(data_error(format!(
                    "catalog file {} SHA-256 mismatch: expected {}, found {actual}",
                    absolute.display(),
                    file.sha256
                )));
            }
        }

        let mut actual_paths = Vec::new();
        collect_files(root, Path::new(""), &mut actual_paths)?;
        for path in actual_paths {
            if !expected.contains(&path) {
                return Err(data_error(format!(
                    "{} is not described by the data manifest; the archive and the local \
                     catalog disagree",
                    root.join(&path).display()
                )));
            }
        }
        Ok(())
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn collect_files(root: &Path, prefix: &Path, output: &mut Vec<String>) -> Result<()> {
    let mut entries = fs::read_dir(root.join(prefix))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<io::Result<Vec<_>>>()?;
    entries.sort();
    for path in entries {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| data_error(format!("non-UTF-8 catalog path {}", path.display())))?;
        // Finder and editor droppings must never enter the release archive.
        if name.starts_with('.') {
            continue;
        }
        let relative = prefix.join(name);
        let file_type = path.symlink_metadata()?.file_type();
        if file_type.is_symlink() {
            return Err(data_error(format!(
                "refusing to archive symbolic link {}",
                path.display()
            )));
        }
        if file_type.is_dir() {
            collect_files(root, &relative, output)?;
        } else if file_type.is_file() {
            let normalized = relative
                .components()
                .map(|component| match component {
                    Component::Normal(part) => part.to_string_lossy().into_owned(),
                    _ => String::new(),
                })
                .collect::<Vec<_>>()
                .join("/");
            output.push(normalized);
        }
    }
    Ok(())
}

fn language_of(archive_path: &str) -> Option<&str> {
    let rest = archive_path.strip_prefix(&format!("{DATA_ROOT}/"))?;
    let (language, file) = rest.split_once('/')?;
    (file == "catalog.rkyv" && language != "common").then_some(language)
}

/// Path of the detached SHA-256 file published next to the archive.
#[must_use]
pub fn checksum_path(archive: &Path) -> PathBuf {
    let mut name = archive.as_os_str().to_os_string();
    name.push(".sha256");
    PathBuf::from(name)
}

/// Pack `data_dir` into `<out_dir>/fefw-assets-data.tar.zst` plus its `.sha256` file.
///
/// # Errors
///
/// Returns an error when the catalog directory is incomplete or a file cannot be read or
/// written.
/// Verify that a catalog tree is actually loadable by the runtime, not just that its bytes
/// match a manifest. This checks the common layout version and every declared language.
pub(crate) fn validate_runtime_catalogs(data_dir: &Path, manifest: &DataManifest) -> Result<()> {
    if manifest.common_format_version != fefw_assets::catalog::COMMON_CATALOG_FORMAT_VERSION {
        return Err(data_error(format!(
            "manifest declares common layout version {}, this build reads {}",
            manifest.common_format_version,
            fefw_assets::catalog::COMMON_CATALOG_FORMAT_VERSION
        )));
    }
    let mut common = fefw_assets::CatalogResolver::new();
    common
        .load_common(data_dir.join("common"))
        .map_err(|error| {
            data_error(format!(
                "common catalog is not readable at runtime: {error}"
            ))
        })?;
    let mut source_profile = None;
    let mut entity_keys = None;
    let mut capabilities = None;
    let mut classifications = None;
    for language in &manifest.languages {
        let mut resolver = fefw_assets::CatalogResolver::new();
        resolver
            .load_language(data_dir, language)
            .map_err(|error| {
                data_error(format!(
                    "{language} catalog is not readable at runtime: {error}"
                ))
            })?;
        let version = if resolver.has_verified_entities() {
            fefw_assets::catalog::LANGUAGE_CATALOG_FORMAT_VERSION
        } else {
            0
        };
        if manifest.language_format_version != version {
            return Err(data_error(format!(
                "{language} catalog format {version} differs from manifest version {}",
                manifest.language_format_version
            )));
        }
        if resolver.has_verified_entities() {
            crate::extraction_report::validate_installed(data_dir, language, &resolver)?;
            let profile = resolver.source_profile_sha256().map(str::to_owned);
            let keys: Vec<_> = resolver.entity_keys().collect();
            let fingerprint = resolver.catalog_capabilities().fingerprint();
            let current_classifications: Vec<_> = keys
                .iter()
                .filter(|(kind, _)| *kind == fefw_assets::catalog::CatalogEntityKind::Item)
                .map(|(_, hash)| (*hash, resolver.item_classification(*hash)))
                .collect();
            if source_profile
                .as_ref()
                .is_some_and(|previous| previous != &profile)
                || entity_keys
                    .as_ref()
                    .is_some_and(|previous| previous != &keys)
                || capabilities.is_some_and(|previous| previous != fingerprint)
                || classifications
                    .as_ref()
                    .is_some_and(|previous| previous != &current_classifications)
            {
                return Err(data_error(format!(
                    "{language} catalog definitions differ from the other languages"
                )));
            }
            source_profile = Some(profile);
            entity_keys = Some(keys);
            capabilities = Some(fingerprint);
            classifications = Some(current_classifications);
        }
    }
    Ok(())
}

/// Remap `common/common.rkyv` support character PID hashes to matching native Unit definitions.
pub(crate) fn rebuild_common(data_dir: &Path, en_lang: &str) -> Result<usize> {
    use fefw_assets::catalog::{
        ArchivedCommonCatalogArchive, COMMON_CATALOG_FORMAT_VERSION, CatalogEntityKind,
        CommonCatalogArchive,
    };
    use std::collections::HashMap;

    let common_path = data_dir.join("common").join("common.rkyv");
    let raw = fs::read(&common_path)?;
    let archived = rkyv::access::<ArchivedCommonCatalogArchive, rkyv::rancor::Error>(&raw)
        .map_err(|error| data_error(format!("invalid common catalog archive: {error}")))?;
    if archived.format_version.to_native() != COMMON_CATALOG_FORMAT_VERSION {
        return Err(data_error(format!(
            "unsupported common catalog version {}, expected {COMMON_CATALOG_FORMAT_VERSION}",
            archived.format_version.to_native()
        )));
    }
    let mut common: CommonCatalogArchive =
        rkyv::deserialize::<CommonCatalogArchive, rkyv::rancor::Error>(archived).map_err(
            |error| data_error(format!("failed to deserialize common catalog: {error}")),
        )?;

    let mut resolver = fefw_assets::CatalogResolver::new();
    resolver.load_language(data_dir, en_lang).map_err(|error| {
        data_error(format!(
            "failed to load reference language '{en_lang}': {error}"
        ))
    })?;

    let mut by_name: HashMap<String, Vec<(String, u32)>> = HashMap::new();
    for (kind, hash) in resolver.entity_keys() {
        if kind != CatalogEntityKind::Unit {
            continue;
        }
        let Some(info) = resolver.unit_info(hash) else {
            continue;
        };
        if !info.name.is_empty() {
            by_name
                .entry(info.name.to_owned())
                .or_default()
                .push((info.pid.to_owned(), hash));
        }
    }

    let mut updated = 0usize;
    let mut unresolved = Vec::new();
    for (canonical_id, pid_hash) in &mut common.support_char_pids {
        if resolver.unit_info(*pid_hash).is_some() {
            continue;
        }
        let Some(candidates) = by_name.get(canonical_id) else {
            unresolved.push(canonical_id.clone());
            continue;
        };
        let best = candidates
            .iter()
            .min_by_key(|(pid, _)| {
                let is_base_pid = pid
                    .strip_prefix("PID_")
                    .is_some_and(|rest| !rest.contains('_'));
                (!is_base_pid, pid.len(), pid.clone())
            })
            .expect("non-empty candidates");
        *pid_hash = best.1;
        updated += 1;
    }

    if !unresolved.is_empty() {
        tracing::warn!(
            count = unresolved.len(),
            ids = ?unresolved,
            "some canonical support character IDs did not match any native unit in '{en_lang}'"
        );
    }

    common.sort_indices();
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&common)
        .map_err(|error| data_error(format!("failed to serialize common catalog: {error}")))?;
    let mut report = crate::diagnostics::ExtractionReport::default();
    crate::export::write_common(data_dir, &bytes, &mut report)?;
    Ok(updated)
}

pub fn pack(data_dir: &Path, out_dir: &Path) -> Result<PathBuf> {
    // A previous install may have been killed between its two renames; restore the original
    // directory before scanning so a release is never built from a half-published tree.
    recover_interrupted_install(data_dir)?;
    let manifest = DataManifest::scan(data_dir)?;
    verify_manifest_shape(&manifest)?;
    // A release must be loadable, not merely complete and checksummed.
    validate_runtime_catalogs(data_dir, &manifest)?;
    fs::create_dir_all(out_dir)?;

    let archive_path = out_dir.join(DATA_ARCHIVE_NAME);
    let temp_path = out_dir.join(format!(".{DATA_ARCHIVE_NAME}.{}.tmp", std::process::id()));

    let result = write_archive(&manifest, data_dir, &temp_path);
    if let Err(error) = result {
        let _ = fs::remove_file(&temp_path);
        return Err(error);
    }

    // Prepare both published files before replacing either one. If the checksum cannot be
    // published, restore the previous archive so the pair never diverges.
    verify_archive(&temp_path)?;
    let checksum_path = checksum_path(&archive_path);
    let checksum = format!(
        "{}  {DATA_ARCHIVE_NAME}\n",
        sha256_hex(&fs::read(&temp_path)?)
    );
    let old_archive = fs::read(&archive_path).ok();
    let old_checksum = fs::read(&checksum_path).ok();
    let checksum_tmp = out_dir.join(format!(
        ".{}.{}.tmp",
        checksum_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("checksum"),
        std::process::id()
    ));
    if let Err(error) = fs::write(&checksum_tmp, checksum) {
        let _ = fs::remove_file(&temp_path);
        return Err(error.into());
    }
    if let Err(error) = fs::rename(&temp_path, &archive_path) {
        let _ = fs::remove_file(&temp_path);
        let _ = fs::remove_file(&checksum_tmp);
        return Err(error.into());
    }
    if let Err(error) = fs::rename(&checksum_tmp, &checksum_path) {
        let _ = fs::remove_file(&checksum_tmp);
        match old_archive {
            Some(bytes) => {
                let restore_tmp = out_dir.join(format!(
                    ".restore-{DATA_ARCHIVE_NAME}.{}",
                    std::process::id()
                ));
                if fs::write(&restore_tmp, &bytes)
                    .and_then(|()| fs::rename(&restore_tmp, &archive_path))
                    .is_err()
                {
                    let _ = fs::remove_file(&restore_tmp);
                    return Err(data_error(format!(
                        "checksum publish failed ({error}) and the previous archive could not be restored"
                    )));
                }
            }
            None => {
                let _ = fs::remove_file(&archive_path);
            }
        }
        if let Some(bytes) = old_checksum {
            let restore_tmp = out_dir.join(format!(".restore-checksum.{}", std::process::id()));
            let _ = fs::write(&restore_tmp, bytes)
                .and_then(|()| fs::rename(&restore_tmp, &checksum_path));
            let _ = fs::remove_file(&restore_tmp);
        }
        return Err(data_error(format!("checksum publish failed: {error}")));
    }
    Ok(archive_path)
}

fn write_archive(manifest: &DataManifest, data_dir: &Path, target: &Path) -> Result<()> {
    let file = fs::File::create(target)?;
    let encoder = zstd::Encoder::new(file, 19)?.auto_finish();
    let mut builder = tar::Builder::new(encoder);

    let manifest_bytes = serde_json::to_vec_pretty(manifest)
        .map_err(|error| data_error(format!("cannot serialize data manifest: {error}")))?;
    let mut header = tar::Header::new_gnu();
    header.set_size(manifest_bytes.len() as u64);
    header.set_mode(0o644);
    header.set_mtime(manifest.created_at);
    header.set_cksum();
    builder
        .append_data(&mut header, DATA_MANIFEST_NAME, manifest_bytes.as_slice())
        .map_err(|error| data_error(format!("cannot write {DATA_MANIFEST_NAME}: {error}")))?;

    for entry in &manifest.files {
        let relative = entry
            .path
            .strip_prefix(&format!("{DATA_ROOT}/"))
            .ok_or_else(|| {
                data_error(format!("manifest path {} escapes {DATA_ROOT}/", entry.path))
            })?;
        builder
            .append_path_with_name(data_dir.join(relative), &entry.path)
            .map_err(|error| data_error(format!("cannot archive {}: {error}", entry.path)))?;
    }

    builder
        .finish()
        .map_err(|error| data_error(format!("cannot finish data archive: {error}")))?;
    drop(builder);
    Ok(())
}

/// Read an archive, validate its manifest and every entry, and return the manifest.
///
/// # Errors
///
/// Returns an error when the archive is not a valid `tar.zst` catalog bundle, when a path
/// escapes the `data/` root, or when any checksum does not match.
/// Check the catalog shape the resolver needs: a common archive, matching language list,
/// and a compatible layout version. Digest checks alone cannot detect these omissions.
fn verify_manifest_shape(manifest: &DataManifest) -> Result<()> {
    if manifest.language_format_version != 0
        && manifest.language_format_version != fefw_assets::catalog::LANGUAGE_CATALOG_FORMAT_VERSION
    {
        return Err(data_error(format!(
            "unsupported language catalog version {} in manifest",
            manifest.language_format_version
        )));
    }
    let common_path = format!("{DATA_ROOT}/common/common.rkyv");
    if !manifest.files.iter().any(|file| file.path == common_path) {
        return Err(data_error(format!("manifest is missing {common_path}")));
    }
    if manifest.common_format_version != fefw_assets::catalog::COMMON_CATALOG_FORMAT_VERSION {
        return Err(data_error(format!(
            "manifest declares common layout version {}, this build reads {}",
            manifest.common_format_version,
            fefw_assets::catalog::COMMON_CATALOG_FORMAT_VERSION
        )));
    }
    let declared: BTreeSet<String> = manifest.languages.iter().cloned().collect();
    if declared.is_empty() {
        return Err(data_error("manifest declares no languages"));
    }
    let mut found = BTreeSet::new();
    for file in &manifest.files {
        if let Some(rest) = file.path.strip_prefix(&format!("{DATA_ROOT}/"))
            && let Some((language, name)) = rest.split_once('/')
            && name == "catalog.rkyv"
            && language != "common"
        {
            found.insert(language.to_string());
            if manifest.language_format_version != 0 {
                let report_path = format!(
                    "data/{language}/{}",
                    crate::extraction_report::filename(&file.sha256)
                );
                if !manifest.files.iter().any(|entry| entry.path == report_path) {
                    return Err(data_error(format!(
                        "manifest is missing source/coverage report {report_path}"
                    )));
                }
            }
        }
    }
    if found != declared {
        return Err(data_error(format!(
            "manifest languages {:?} do not match catalog files {:?}",
            manifest.languages,
            found.into_iter().collect::<Vec<_>>()
        )));
    }
    Ok(())
}

pub fn verify_archive(archive: &Path) -> Result<DataManifest> {
    let entries = read_archive(archive)?;
    let manifest = entries.manifest;
    verify_manifest_shape(&manifest)?;
    let mut seen = BTreeSet::new();
    for file in &manifest.files {
        if !seen.insert(file.path.clone()) {
            return Err(data_error(format!(
                "data manifest lists {} more than once",
                file.path
            )));
        }
    }
    for (path, bytes) in entries.files {
        let expected = manifest
            .files
            .iter()
            .find(|file| file.path == path)
            .ok_or_else(|| data_error(format!("archive entry {path} is not in the manifest")))?;
        if bytes.len() as u64 != expected.bytes || sha256_hex(&bytes) != expected.sha256 {
            return Err(data_error(format!(
                "archive entry {path} does not match its manifest checksum"
            )));
        }
    }
    let present = entries.seen;
    for file in &manifest.files {
        if !present.contains(&file.path) {
            return Err(data_error(format!(
                "archive is missing manifest entry {}",
                file.path
            )));
        }
    }
    Ok(manifest)
}

struct ArchiveEntries {
    manifest: DataManifest,
    files: Vec<(String, Vec<u8>)>,
    seen: BTreeSet<String>,
}

fn read_archive(archive: &Path) -> Result<ArchiveEntries> {
    let file = fs::File::open(archive).map_err(|error| {
        data_error(format!(
            "cannot open catalog data archive {}: {error}",
            archive.display()
        ))
    })?;
    let decoder = zstd::Decoder::new(file)
        .map_err(|error| data_error(format!("cannot decompress {}: {error}", archive.display())))?;
    let mut tar = tar::Archive::new(decoder);
    let mut manifest = None;
    let mut files = Vec::new();
    let mut seen = BTreeSet::new();

    let entries = tar
        .entries()
        .map_err(|error| data_error(format!("cannot read {}: {error}", archive.display())))?;
    for entry in entries {
        let mut entry =
            entry.map_err(|error| data_error(format!("cannot read archive entry: {error}")))?;
        let path = entry
            .path()
            .map_err(|error| data_error(format!("invalid archive entry path: {error}")))?
            .to_string_lossy()
            .into_owned();
        validate_archive_path(&path)?;
        if !entry.header().entry_type().is_file() {
            return Err(data_error(format!(
                "archive entry {path} is not a regular file"
            )));
        }
        let mut bytes = Vec::new();
        entry
            .read_to_end(&mut bytes)
            .map_err(|error| data_error(format!("cannot read archive entry {path}: {error}")))?;
        if !seen.insert(path.clone()) {
            return Err(data_error(format!(
                "archive entry {path} appears more than once"
            )));
        }
        if path == DATA_MANIFEST_NAME {
            manifest = Some(
                serde_json::from_slice::<DataManifest>(&bytes).map_err(|error| {
                    data_error(format!("invalid {DATA_MANIFEST_NAME}: {error}"))
                })?,
            );
        } else {
            files.push((path, bytes));
        }
    }

    let manifest = manifest.ok_or_else(|| {
        data_error(format!(
            "{} has no {DATA_MANIFEST_NAME}; it is not a FEFW catalog data archive",
            archive.display()
        ))
    })?;
    if manifest.format_version != DATA_ARCHIVE_FORMAT_VERSION {
        return Err(data_error(format!(
            "data archive layout version {} is not supported by this build (expected {}); \
             regenerate the archive with `fefw-extractor data pack`",
            manifest.format_version, DATA_ARCHIVE_FORMAT_VERSION
        )));
    }
    Ok(ArchiveEntries {
        manifest,
        files,
        seen,
    })
}

fn validate_archive_path(path: &str) -> Result<()> {
    if path == DATA_MANIFEST_NAME {
        return Ok(());
    }
    let relative = path
        .strip_prefix(&format!("{DATA_ROOT}/"))
        .ok_or_else(|| data_error(format!("archive entry {path} is outside the data/ root")))?;
    let candidate = Path::new(relative);
    if candidate.is_absolute()
        || candidate
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(data_error(format!(
            "archive entry {path} is not a safe relative path"
        )));
    }
    Ok(())
}

/// Recovers a data directory left in an inconsistent state by an interrupted install.
///
/// `install_archive` renames `data_dir` to a `.retired-<pid>` sibling, then the staging tree
/// to `data_dir`. A hard kill between those renames leaves `data_dir` missing and only the
/// retired copy present. This restores that copy (so the next scan/install sees the last good
/// catalog) and clears leftover `.staging-*`/`.retired-*` siblings, making install reentrant.
pub fn recover_interrupted_install(data_dir: &Path) -> Result<()> {
    let Some(parent) = data_dir.parent() else {
        return Ok(());
    };
    let Some(name) = data_dir.file_name().and_then(|name| name.to_str()) else {
        return Ok(());
    };
    let retired_prefix = format!(".{name}.retired-");
    let staging_prefix = format!(".{name}.staging-");
    let siblings = match fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(_) => return Ok(()),
    };
    let mut retired: Vec<PathBuf> = Vec::new();
    let mut staging: Vec<PathBuf> = Vec::new();
    for entry in siblings.flatten() {
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            continue;
        };
        if file_name.starts_with(&retired_prefix) {
            retired.push(entry.path());
        } else if file_name.starts_with(&staging_prefix) {
            staging.push(entry.path());
        }
    }
    if !data_dir.exists() {
        // Restore the most recently written retired copy as the live directory.
        retired.sort();
        if let Some(newest) = retired.pop() {
            fs::rename(&newest, data_dir)?;
        }
    }
    // Any remaining retired/staging siblings are stale leftovers from a finished or failed
    // attempt; remove them so they cannot confuse a later recovery.
    for path in retired.into_iter().chain(staging) {
        let _ = fs::remove_dir_all(path);
    }
    Ok(())
}

/// Replace `data_dir` with the contents of `archive`.
///
/// The archive is fully verified before anything is written. Extraction happens in a
/// sibling staging directory that is renamed into place, so an interrupted install never
/// leaves a half-written catalog behind.
///
/// # Errors
///
/// Returns an error when verification fails or the staging directory cannot be published.
pub fn install_archive(archive: &Path, data_dir: &Path) -> Result<DataManifest> {
    recover_interrupted_install(data_dir)?;
    let entries = read_archive(archive)?;
    let manifest = entries.manifest;
    let parent = data_dir
        .parent()
        .ok_or_else(|| data_error(format!("{} has no parent directory", data_dir.display())))?;
    fs::create_dir_all(parent)?;

    let staging = parent.join(format!(
        ".{}.staging-{}",
        data_dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("data"),
        std::process::id()
    ));
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }

    let write_result = (|| -> Result<()> {
        for (path, bytes) in &entries.files {
            let relative = path
                .strip_prefix(&format!("{DATA_ROOT}/"))
                .expect("archive paths were validated during read");
            let target = staging.join(relative);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&target, bytes)?;
        }
        manifest.verify_dir(&staging)?;
        verify_manifest_shape(&manifest)?;
        // Reject an archive whose catalogs the runtime cannot load before replacing the
        // installed directory.
        validate_runtime_catalogs(&staging, &manifest)
    })();
    if let Err(error) = write_result {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }

    let retired = parent.join(format!(
        ".{}.retired-{}",
        data_dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("data"),
        std::process::id()
    ));
    if retired.exists() {
        fs::remove_dir_all(&retired)?;
    }
    if data_dir.exists() {
        fs::rename(data_dir, &retired)?;
    }
    if let Err(error) = fs::rename(&staging, data_dir) {
        if let Err(rollback_error) = fs::rename(&retired, data_dir) {
            // Keep both trees: neither is safe to delete without inspecting why the rename
            // failed, and the original data may still be in `retired`.
            return Err(data_error(format!(
                "cannot publish {} ({error}) and rollback failed ({rollback_error}); retained {} and {}",
                data_dir.display(),
                staging.display(),
                retired.display()
            )));
        }
        let _ = fs::remove_dir_all(&staging);
        return Err(data_error(format!(
            "cannot publish {}: {error}",
            data_dir.display()
        )));
    }
    if retired.exists()
        && let Err(error) = fs::remove_dir_all(&retired)
    {
        // The new catalog is already installed; cleanup failure must not turn success into
        // an error or trigger a rollback of a committed install.
        tracing::warn!(
            path = %retired.display(),
            error = %error,
            "catalog installed but retired directory cleanup failed"
        );
    }
    Ok(manifest)
}

/// Download the published catalog archive and install it into `data_dir`.
///
/// `tag` selects a specific release; without it the newest release that carries the
/// catalog asset is used.
///
/// # Errors
///
/// Returns an error when the release or asset cannot be found, the download or checksum
/// verification fails, or the archive cannot be installed.
pub fn fetch(repo: &str, tag: Option<&str>, data_dir: &Path) -> Result<DataManifest> {
    let release = resolve_release(repo, tag)?;
    let asset = release
        .asset(DATA_ARCHIVE_NAME)
        .ok_or_else(|| {
            data_error(format!(
                "release {} does not contain {DATA_ARCHIVE_NAME}; publish it with \
                 `fefw-extractor data upload --tag {}`",
                release.tag_name, release.tag_name
            ))
        })?
        .clone();

    let temp_path = std::env::temp_dir().join(format!(
        "{DATA_ARCHIVE_NAME}.{}.download",
        std::process::id()
    ));
    let result = (|| -> Result<DataManifest> {
        download_asset(repo, &asset, Some(&temp_path))?;
        if let Some(checksum_asset) = release.asset(&format!("{DATA_ARCHIVE_NAME}.sha256")) {
            let published = String::from_utf8(download_asset(repo, checksum_asset, None)?)
                .map_err(|error| data_error(format!("checksum asset is not UTF-8: {error}")))?;
            verify_checksum(&temp_path, &published)?;
        } else {
            tracing::warn!(
                tag = %release.tag_name,
                "release has no detached checksum; verifying the archive manifest only"
            );
        }
        install_archive(&temp_path, data_dir)
    })();
    let _ = fs::remove_file(&temp_path);
    let manifest = result?;
    tracing::info!(
        tag = %release.tag_name,
        languages = manifest.languages.len(),
        files = manifest.files.len(),
        path = %data_dir.display(),
        "installed catalog data from GitHub Releases"
    );
    Ok(manifest)
}

/// Publish `archive` and its checksum to the release `tag`, creating the release when needed.
///
/// # Errors
///
/// Returns an error when no GitHub token is available, when the release cannot be created,
/// or when the asset upload fails.
pub fn upload(repo: &str, tag: &str, archive: &Path) -> Result<()> {
    if !archive.is_file() {
        return Err(data_error(format!(
            "{} does not exist; run `fefw-extractor data pack` first",
            archive.display()
        )));
    }
    // Validate and normalize everything before the first release mutation: a mismatched
    // digest or an unexpected file name would otherwise leave the tag with a new archive and
    // a stale (or missing) checksum that `fetch` cannot resolve.
    let manifest = verify_archive(archive)?;
    let digest = sha256_hex(&fs::read(archive)?);
    let checksum = checksum_path(archive);
    if checksum.is_file() {
        let published = fs::read_to_string(&checksum)?;
        let declared = published.split_whitespace().next().unwrap_or("");
        if !declared.eq_ignore_ascii_case(&digest) {
            return Err(data_error(format!(
                "{} declares {declared} but {} hashes to {digest}; re-run \
                 `fefw-extractor data pack` before uploading",
                checksum.display(),
                archive.display()
            )));
        }
    }
    for path in [archive, checksum.as_path()] {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| data_error(format!("invalid asset path {}", path.display())))?;
        let expected = if path == archive {
            DATA_ARCHIVE_NAME
        } else {
            "fefw-assets-data.tar.zst.sha256"
        };
        if name != expected {
            return Err(data_error(format!(
                "asset must be named {expected} so `data fetch` can find it, found {name}"
            )));
        }
    }
    if !checksum.is_file() {
        fs::write(&checksum, format!("{digest}  {DATA_ARCHIVE_NAME}\n"))?;
    }

    let token = github_token()?;
    let release_id = ensure_release(repo, tag, &token)?;
    tracing::info!(
        tag,
        languages = manifest.languages.len(),
        files = manifest.files.len(),
        "validated catalog data archive before upload"
    );
    // Upload the checksum last: the archive is discoverable only once its digest is listed.
    let checksum_name = checksum
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| data_error("invalid checksum asset path".to_string()))?;
    let archive_name = archive
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| data_error("invalid archive asset path".to_string()))?;
    delete_asset(repo, release_id, archive_name, &token)?;
    upload_asset(repo, release_id, archive_name, archive, &token)?;
    tracing::info!(asset = archive_name, tag, "uploaded catalog data archive");
    delete_asset(repo, release_id, checksum_name, &token)?;
    upload_asset(repo, release_id, checksum_name, &checksum, &token)?;
    tracing::info!(asset = checksum_name, tag, "uploaded catalog data checksum");
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
struct ReleaseResponse {
    tag_name: String,
    id: u64,
    #[serde(default)]
    assets: Vec<AssetResponse>,
}

#[derive(Debug, Clone, Deserialize)]
struct AssetResponse {
    id: u64,
    name: String,
    browser_download_url: String,
}

impl ReleaseResponse {
    fn asset(&self, name: &str) -> Option<&AssetResponse> {
        self.assets.iter().find(|asset| asset.name == name)
    }
}

fn api_base() -> String {
    std::env::var("FEFW_GITHUB_API").unwrap_or_else(|_| "https://api.github.com".to_owned())
}

fn resolve_release(repo: &str, tag: Option<&str>) -> Result<ReleaseResponse> {
    let tag = tag
        .map(str::to_owned)
        .or_else(|| std::env::var("FEFW_DATA_RELEASE_TAG").ok())
        .filter(|tag| !tag.trim().is_empty());

    if let Some(tag) = tag {
        let url = format!("{}/repos/{repo}/releases/tags/{tag}", api_base());
        return get_json(&url);
    }

    // Only an explicit 404 falls back to the release list: auth, network, and JSON failures
    // keep their context instead of being reported as "no release publishes the asset".
    let latest: ReleaseResponse =
        match get_json(&format!("{}/repos/{repo}/releases/latest", api_base())) {
            Ok(latest) => latest,
            Err(error) if is_not_found(&error) => {
                return newest_release_with_asset(repo);
            }
            Err(error) => return Err(error),
        };
    if latest.asset(DATA_ARCHIVE_NAME).is_some() {
        return Ok(latest);
    }
    newest_release_with_asset(repo)
}

fn newest_release_with_asset(repo: &str) -> Result<ReleaseResponse> {
    // Application releases carry the catalog asset as well, but older tags may predate the
    // data pipeline. Use the newest release that actually publishes the archive.
    let releases: Vec<ReleaseResponse> =
        get_json(&format!("{}/repos/{repo}/releases?per_page=30", api_base()))?;
    releases
        .into_iter()
        .find(|release| release.asset(DATA_ARCHIVE_NAME).is_some())
        .ok_or_else(|| {
            data_error(format!(
                "no release in {repo} publishes {DATA_ARCHIVE_NAME}; publish one with \
                 `fefw-extractor data upload --tag <tag>`"
            ))
        })
}

fn get_json<T: for<'de> Deserialize<'de>>(url: &str) -> Result<T> {
    let bytes = download_bytes(url)?;
    serde_json::from_slice(&bytes).map_err(|error| {
        data_error(format!(
            "cannot parse GitHub API response from {url}: {error}; response was: {}",
            String::from_utf8_lossy(&bytes[..bytes.len().min(400)])
        ))
    })
}

fn auth_args(token: Option<&str>) -> Vec<OsString> {
    token
        .map(|token| {
            vec![
                OsString::from("-H"),
                OsString::from(format!("Authorization: Bearer {token}")),
            ]
        })
        .unwrap_or_default()
}

fn download_bytes(url: &str) -> Result<Vec<u8>> {
    let mut args = vec![
        OsString::from("--fail"),
        OsString::from("--silent"),
        OsString::from("--show-error"),
        OsString::from("--location"),
        OsString::from("--max-time"),
        OsString::from("120"),
        OsString::from("-H"),
        OsString::from("Accept: application/vnd.github+json"),
    ];
    args.extend(auth_args(github_token().ok().as_deref()));
    args.push(OsString::from(url));
    run_curl(&args)
}

/// Download one release asset, either into `target` or into memory.
///
/// Private repositories reject the `github.com/.../releases/download/...` browser URL even
/// with a bearer token, so an authenticated download goes through the API asset endpoint
/// and follows its redirect to the storage backend. Anonymous downloads use the browser URL.
fn download_asset(repo: &str, asset: &AssetResponse, target: Option<&Path>) -> Result<Vec<u8>> {
    let token = github_token().ok();
    let url = match &token {
        Some(_) => format!("{}/repos/{repo}/releases/assets/{}", api_base(), asset.id),
        None => asset.browser_download_url.clone(),
    };
    let mut args = vec![
        OsString::from("--fail"),
        OsString::from("--silent"),
        OsString::from("--show-error"),
        OsString::from("--location"),
        OsString::from("--max-time"),
        OsString::from("600"),
        OsString::from("-H"),
        OsString::from("Accept: application/octet-stream"),
    ];
    args.extend(auth_args(token.as_deref()));
    if let Some(target) = target {
        args.push(OsString::from("--output"));
        args.push(target.as_os_str().to_os_string());
    }
    args.push(OsString::from(url));
    run_curl(&args)
}

/// Runs `curl` and, on failure, appends the HTTP status code so callers can tell a
/// "resource is genuinely absent" (404) apart from authentication, network, and decoding
/// failures instead of treating every error alike.
fn run_curl(args: &[OsString]) -> Result<Vec<u8>> {
    let mut args_with_status = args.to_vec();
    args_with_status.push(OsString::from("--write-out"));
    args_with_status.push(OsString::from("\n%{http_code}"));
    let output = Command::new("curl")
        .args(&args_with_status)
        .output()
        .map_err(|error| {
            data_error(format!(
                "cannot run `curl` ({error}); install curl or fetch the archive manually"
            ))
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let status = stdout
            .trim_end()
            .rsplit('\n')
            .next()
            .unwrap_or("")
            .trim()
            .to_owned();
        let detail = if status.is_empty() || status == "000" {
            "no HTTP status (transport or DNS failure)".to_owned()
        } else {
            format!("HTTP {status}")
        };
        return Err(data_error(format!(
            "curl failed ({detail}, {}): {}",
            output.status,
            stderr.trim()
        )));
    }
    let mut stdout = output.stdout;
    // Strip the trailing status line added by --write-out.
    if let Some(index) = stdout.iter().rposition(|byte| *byte == b'\n') {
        stdout.truncate(index);
    }
    Ok(stdout)
}

/// True when a curl failure represents a 404, the only status that means "not published".
fn is_not_found(error: &SaveError) -> bool {
    error.to_string().contains("HTTP 404")
}

fn verify_checksum(archive: &Path, published: &str) -> Result<()> {
    let expected = published
        .split_whitespace()
        .next()
        .ok_or_else(|| data_error("published checksum file is empty"))?
        .to_ascii_lowercase();
    let actual = sha256_hex(&fs::read(archive)?);
    if expected != actual {
        return Err(data_error(format!(
            "downloaded archive SHA-256 mismatch: published {expected}, found {actual}"
        )));
    }
    Ok(())
}

fn github_token() -> Result<String> {
    for variable in ["GITHUB_TOKEN", "GH_TOKEN"] {
        if let Ok(token) = std::env::var(variable)
            && !token.trim().is_empty()
        {
            return Ok(token);
        }
    }
    // Reuse an existing `gh` login instead of requiring a second credential store.
    if let Ok(output) = Command::new("gh").args(["auth", "token"]).output()
        && output.status.success()
    {
        let token = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if !token.is_empty() {
            return Ok(token);
        }
    }
    Err(data_error(
        "no GitHub token found; set GITHUB_TOKEN (or GH_TOKEN) with `repo` scope, or log in \
         with `gh auth login`",
    ))
}

fn ensure_release(repo: &str, tag: &str, token: &str) -> Result<u64> {
    let lookup = format!("{}/repos/{repo}/releases/tags/{tag}", api_base());
    let mut args = vec![
        OsString::from("--fail"),
        OsString::from("--silent"),
        OsString::from("--show-error"),
        OsString::from("--location"),
        OsString::from("-H"),
        OsString::from("Accept: application/vnd.github+json"),
        OsString::from("-H"),
        OsString::from(format!("Authorization: Bearer {token}")),
    ];
    args.push(OsString::from(&lookup));
    match run_curl(&args) {
        Ok(bytes) => {
            let release = serde_json::from_slice::<ReleaseResponse>(&bytes).map_err(|error| {
                data_error(format!(
                    "cannot parse release lookup for {tag}: {error}; refusing to create a \
                     duplicate release"
                ))
            })?;
            return Ok(release.id);
        }
        Err(error) if is_not_found(&error) => {}
        Err(error) => {
            return Err(data_error(format!("cannot look up release {tag}: {error}")));
        }
    }

    let body = serde_json::json!({
        "tag_name": tag,
        "name": tag,
        "body": "Game catalog data archive for FEFW Save Editor (`fefw-extractor data fetch`).",
        "draft": false,
        "prerelease": false,
    })
    .to_string();
    let args = vec![
        OsString::from("--fail"),
        OsString::from("--silent"),
        OsString::from("--show-error"),
        OsString::from("-X"),
        OsString::from("POST"),
        OsString::from("-H"),
        OsString::from("Accept: application/vnd.github+json"),
        OsString::from("-H"),
        OsString::from("Content-Type: application/json"),
        OsString::from("-H"),
        OsString::from(format!("Authorization: Bearer {token}")),
        OsString::from("--data-binary"),
        OsString::from(body),
        OsString::from(format!("{}/repos/{repo}/releases", api_base())),
    ];
    let bytes = run_curl(&args)?;
    let release: ReleaseResponse = serde_json::from_slice(&bytes)
        .map_err(|error| data_error(format!("cannot parse created release: {error}")))?;
    tracing::info!(tag = %release.tag_name, "created GitHub release");
    Ok(release.id)
}

fn delete_asset(repo: &str, release_id: u64, name: &str, token: &str) -> Result<()> {
    let release: ReleaseResponse = get_json(&format!(
        "{}/repos/{repo}/releases/{release_id}",
        api_base()
    ))?;
    let Some(asset) = release.asset(name) else {
        return Ok(());
    };
    let args = vec![
        OsString::from("--fail"),
        OsString::from("--silent"),
        OsString::from("--show-error"),
        OsString::from("-X"),
        OsString::from("DELETE"),
        OsString::from("-H"),
        OsString::from("Accept: application/vnd.github+json"),
        OsString::from("-H"),
        OsString::from(format!("Authorization: Bearer {token}")),
        OsString::from(format!(
            "{}/repos/{repo}/releases/assets/{}",
            api_base(),
            asset.id
        )),
    ];
    run_curl(&args)?;
    tracing::info!(asset = name, "removed previous catalog data asset");
    Ok(())
}

fn upload_asset(repo: &str, release_id: u64, name: &str, path: &Path, token: &str) -> Result<()> {
    let url =
        format!("https://uploads.github.com/repos/{repo}/releases/{release_id}/assets?name={name}");
    let mut data = OsString::from("@");
    data.push(path.as_os_str());
    let args = vec![
        OsString::from("--fail"),
        OsString::from("--silent"),
        OsString::from("--show-error"),
        OsString::from("-X"),
        OsString::from("POST"),
        OsString::from("-H"),
        OsString::from("Accept: application/vnd.github+json"),
        OsString::from("-H"),
        OsString::from("Content-Type: application/octet-stream"),
        OsString::from("-H"),
        OsString::from(format!("Authorization: Bearer {token}")),
        OsString::from("--data-binary"),
        data,
        OsString::from(url),
        OsString::from("--max-time"),
        OsString::from("600"),
    ];
    run_curl(&args)?;
    Ok(())
}

/// Resolve the default catalog data directory used by the maintenance commands.
#[must_use]
pub fn default_data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("FEFW_DATA_DIR") {
        return PathBuf::from(dir);
    }
    PathBuf::from("crates").join("fefw-assets").join("data")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "fefw_data_{name}_{}_{}",
                std::process::id(),
                now_secs()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample_language_bytes(language: &str) -> Vec<u8> {
        let mut archive = fefw_assets::catalog::LanguageCatalogArchive {
            lang: language.to_string(),
            units: vec![],
            jobs: vec![],
            items: vec![],
            skills: vec![],
            flags: vec![],
            support_chars: vec![],
        };
        archive.sort_indices();
        rkyv::to_bytes::<rkyv::rancor::Error>(&archive)
            .expect("serialize language archive")
            .to_vec()
    }

    fn sample_common_bytes() -> Vec<u8> {
        let mut archive = fefw_assets::catalog::CommonCatalogArchive {
            format_version: fefw_assets::catalog::COMMON_CATALOG_FORMAT_VERSION,
            support_pairs: vec![],
            support_point_characters: vec![],
            support_char_pids: vec![],
        };
        archive.sort_indices();
        rkyv::to_bytes::<rkyv::rancor::Error>(&archive)
            .expect("serialize common archive")
            .to_vec()
    }

    fn write_entity_language(root: &Path, language: &str, profile: &str) {
        let archive = fefw_assets::catalog::VersionedLanguageCatalogArchive {
            catalog: fefw_assets::catalog::LanguageCatalogArchive {
                lang: language.to_owned(),
                units: Vec::new(),
                jobs: Vec::new(),
                items: Vec::new(),
                skills: Vec::new(),
                flags: Vec::new(),
                support_chars: Vec::new(),
            },
            profile_sha256: profile.to_owned(),
            entities: Vec::new(),
        };
        let bytes = fefw_assets::catalog::encode_versioned_catalog(&archive)
            .expect("encode entity archive");
        let report = crate::extraction_report::LanguageExtractionReport::build(
            &archive,
            &bytes,
            format!("Msg/{language}"),
            Vec::new(),
            Vec::new(),
        );
        let directory = root.join(language);
        fs::create_dir_all(&directory).expect("create language");
        fs::write(directory.join("catalog.rkyv"), &bytes).expect("write language");
        fs::write(
            directory.join(crate::extraction_report::filename(&report.catalog_sha256)),
            serde_json::to_vec_pretty(&report).expect("report json"),
        )
        .expect("write report");
    }

    #[test]
    fn packaging_rejects_mixed_generations_and_different_source_profiles() {
        let source = TempDir::new("mixed_generations");
        let out = TempDir::new("mixed_out");
        sample_catalog(source.path());
        fs::create_dir(source.path().join("zh")).expect("create second language");
        write_entity_language(source.path(), "zh", &"a".repeat(64));
        let error =
            pack(source.path(), out.path()).expect_err("mixed catalog generations rejected");
        assert!(error.to_string().contains("mixes legacy"), "{error}");
        write_entity_language(source.path(), "en", &"b".repeat(64));
        let error = pack(source.path(), out.path()).expect_err("different profiles rejected");
        assert!(error.to_string().contains("definitions differ"), "{error}");
        assert!(!out.path().join(DATA_ARCHIVE_NAME).exists());
    }

    #[test]
    fn entity_catalog_pack_and_install_preserve_generation_and_provenance() {
        let source = TempDir::new("entity_roundtrip");
        let out = TempDir::new("entity_out");
        sample_catalog(source.path());
        write_entity_language(source.path(), "en", &"c".repeat(64));
        let archive = pack(source.path(), out.path()).expect("pack entity catalogs");
        let manifest = verify_archive(&archive).expect("verify entity archive");
        assert_eq!(
            manifest.language_format_version,
            fefw_assets::catalog::LANGUAGE_CATALOG_FORMAT_VERSION
        );
        let installed = out.path().join("installed");
        install_archive(&archive, &installed).expect("install versioned catalog");
        let mut resolver = fefw_assets::CatalogResolver::new();
        resolver
            .load_language(&installed, "en")
            .expect("load installed catalog");
        assert_eq!(
            resolver.source_profile_sha256(),
            Some("c".repeat(64).as_str())
        );
        assert!(resolver.has_verified_entities());
    }

    #[test]
    fn packaging_requires_current_report_and_validates_recorded_coverage() {
        let source = TempDir::new("report_validation");
        let out = TempDir::new("report_validation_out");
        sample_catalog(source.path());
        write_entity_language(source.path(), "en", &"d".repeat(64));
        let catalog = fs::read(source.path().join("en/catalog.rkyv")).expect("catalog");
        let report_path = source
            .path()
            .join("en")
            .join(crate::extraction_report::filename(&sha256_hex(&catalog)));
        let original = fs::read(&report_path).expect("report");
        fs::remove_file(&report_path).expect("remove current report");
        let error =
            pack(source.path(), out.path()).expect_err("missing report must block packaging");
        assert!(
            error.to_string().contains("missing source/coverage report"),
            "{error}"
        );
        let mut report: serde_json::Value = serde_json::from_slice(&original).expect("report json");
        report["classifications"]["unmapped"] = serde_json::json!(1);
        fs::write(
            &report_path,
            serde_json::to_vec(&report).expect("tampered report"),
        )
        .expect("write report");
        let error =
            pack(source.path(), out.path()).expect_err("false coverage must block packaging");
        assert!(
            error.to_string().contains("coverage does not match"),
            "{error}"
        );
        assert!(!out.path().join(DATA_ARCHIVE_NAME).exists());
        fs::write(&report_path, original).expect("restore report");
        pack(source.path(), out.path()).expect("correct report permits packaging");
    }

    #[test]
    fn classification_alias_reports_survive_pack_and_install_round_trip() {
        use crate::extraction_report::{
            InputKind, InputSource, InputState, LanguageExtractionReport,
        };
        use fefw_assets::catalog::{
            CatalogClassification, CatalogClassificationRef, CatalogEntity, CatalogEntityKind,
            CatalogEntitySource, ItemDisplayInfo, LanguageCatalogArchive,
            VersionedLanguageCatalogArchive, encode_versioned_catalog,
        };

        let source = TempDir::new("classification_alias_report");
        let out = TempDir::new("classification_alias_report_out");
        sample_catalog(source.path());
        let table_bytes = [0u8; 128];
        let table_hash = sha256_hex(&table_bytes);
        let mut archive = VersionedLanguageCatalogArchive {
            catalog: LanguageCatalogArchive {
                lang: "en".to_owned(),
                units: Vec::new(),
                jobs: Vec::new(),
                items: Vec::new(),
                skills: Vec::new(),
                flags: Vec::new(),
                support_chars: Vec::new(),
            },
            profile_sha256: "a".repeat(64),
            entities: Vec::new(),
        };
        for (identity, alias, category, row_offset) in [
            ("IID_試験道具", "Other", "Item", 32),
            ("IID_鉄の剣", "sword", "Sword", 64),
        ] {
            let hash = fefw_core::infra::hash::id_hash(identity);
            archive.catalog.items.push(ItemDisplayInfo {
                hash,
                name: identity.to_owned(),
                kind: category.to_owned(),
            });
            archive.entities.push(CatalogEntity {
                kind: CatalogEntityKind::Item,
                hash,
                id: identity.to_owned(),
                sources: vec![CatalogEntitySource {
                    path: "GameData/Item.bin".to_owned(),
                    sha256: table_hash.clone(),
                    byte_len: table_bytes.len() as u64,
                    row_offset,
                }],
                raw_kind: None,
                raw_usage: None,
                classification: CatalogClassification::Mapped(alias.to_owned()),
                texts: Vec::new(),
            });
        }
        archive.sort_indices();
        let bytes = encode_versioned_catalog(&archive).expect("classification aliases are valid");
        let report = LanguageExtractionReport::build(
            &archive,
            &bytes,
            "Msg/USen".to_owned(),
            vec![InputSource {
                kind: InputKind::Table,
                path: "GameData/Item.bin".to_owned(),
                state: InputState::Present {
                    byte_len: table_bytes.len() as u64,
                    sha256: table_hash,
                },
            }],
            Vec::new(),
        );
        assert_eq!(report.classifications.mapped.get("Item"), Some(&1));
        assert_eq!(report.classifications.mapped.get("Sword"), Some(&1));
        assert_eq!(report.classifications.mapped.len(), 2);
        let directory = source.path().join("en");
        fs::write(directory.join("catalog.rkyv"), &bytes).expect("write alias catalog");
        fs::write(
            directory.join(crate::extraction_report::filename(&report.catalog_sha256)),
            serde_json::to_vec(&report).expect("serialize alias report"),
        )
        .expect("write alias report");
        let package =
            pack(source.path(), out.path()).expect("canonical report keys allow packaging");
        let installed = out.path().join("installed");
        install_archive(&package, &installed).expect("alias report validates after installation");
        let mut resolver = fefw_assets::CatalogResolver::new();
        resolver
            .load_language(&installed, "en")
            .expect("load installed alias catalog");
        crate::extraction_report::validate_installed(&installed, "en", &resolver)
            .expect("builder and verifier agree on classification aliases");
        for (identity, category) in [
            ("IID_試験道具", fefw_assets::ItemKind::Other),
            ("IID_鉄の剣", fefw_assets::ItemKind::Sword),
        ] {
            assert_eq!(
                resolver.item_classification(fefw_core::infra::hash::id_hash(identity)),
                Some(CatalogClassificationRef::Mapped(category)),
            );
        }
    }

    fn sample_catalog(root: &Path) {
        fs::create_dir_all(root.join("common")).expect("create common");
        fs::create_dir_all(root.join("en")).expect("create en");
        fs::write(
            root.join("common").join("common.rkyv"),
            sample_common_bytes(),
        )
        .expect("write common");
        fs::write(
            root.join("en").join("catalog.rkyv"),
            sample_language_bytes("en"),
        )
        .expect("write en");
        fs::write(root.join("en").join("notes.txt"), b"inspection notes\n").expect("write note");
    }

    #[test]
    fn pack_verify_and_install_round_trip() {
        let source = TempDir::new("roundtrip_src");
        sample_catalog(source.path());
        fs::write(source.path().join(".DS_Store"), b"junk").expect("write junk");

        let out = TempDir::new("roundtrip_out");
        let archive = pack(source.path(), out.path()).expect("pack catalog");
        assert!(archive.is_file());
        assert!(checksum_path(&archive).is_file());

        let manifest = verify_archive(&archive).expect("verify archive");
        assert_eq!(manifest.languages, vec!["en".to_string()]);
        assert_eq!(manifest.files.len(), 3);
        assert!(
            manifest
                .files
                .iter()
                .all(|file| !file.path.contains(".DS_Store")),
            "hidden files must not be archived"
        );

        let installed = TempDir::new("roundtrip_dest");
        let data_dir = installed.path().join("data");
        fs::create_dir_all(data_dir.join("ja")).expect("create stale language");
        fs::write(data_dir.join("ja").join("catalog.rkyv"), b"STALE").expect("write stale");

        install_archive(&archive, &data_dir).expect("install archive");
        assert_eq!(
            fs::read(data_dir.join("en").join("catalog.rkyv")).expect("read en"),
            sample_language_bytes("en")
        );
        assert!(
            !data_dir.join("ja").exists(),
            "install must replace the whole catalog, not merge into it"
        );
    }

    #[test]
    fn verify_rejects_checksum_mismatch_and_path_escape() {
        let source = TempDir::new("tamper_src");
        sample_catalog(source.path());
        let out = TempDir::new("tamper_out");
        let archive = pack(source.path(), out.path()).expect("pack catalog");

        let mut manifest = verify_archive(&archive).expect("verify archive");
        manifest.files[0].sha256 = "0".repeat(64);
        let tampered = out.path().join("tampered.tar.zst");
        write_archive(&manifest, source.path(), &tampered).expect("write tampered archive");
        let error = verify_archive(&tampered).expect_err("checksum mismatch must fail");
        assert!(error.to_string().contains("checksum"), "{error}");

        let escaping = out.path().join("escaping.tar.zst");
        fs::write(
            &escaping,
            zstd::encode_all(raw_tar(&[("../escape", b"evil")]).as_slice(), 1).expect("compress"),
        )
        .expect("write escaping archive");

        let error = verify_archive(&escaping).expect_err("path escape must fail");
        assert!(
            error.to_string().contains("outside the data/ root"),
            "{error}"
        );
    }

    #[test]
    fn install_refuses_archive_without_manifest() {
        let out = TempDir::new("no_manifest");
        let archive = out.path().join("plain.tar.zst");
        let file = fs::File::create(&archive).expect("create archive");
        let encoder = zstd::Encoder::new(file, 1).expect("encoder").auto_finish();
        let mut builder = tar::Builder::new(encoder);
        builder
            .append_path_with_name(
                {
                    let file = out.path().join("note.txt");
                    fs::write(&file, b"hello").expect("write note");
                    file
                },
                "data/en/catalog.rkyv",
            )
            .expect("append entry");
        builder.finish().expect("finish archive");
        drop(builder);

        let data_dir = out.path().join("data");
        let error = install_archive(&archive, &data_dir).expect_err("missing manifest");
        assert!(error.to_string().contains(DATA_MANIFEST_NAME), "{error}");
        assert!(!data_dir.exists());
    }

    /// Build a raw tar byte stream so the test can exercise paths the `tar` crate refuses to
    /// write itself (such as `../escape`).
    fn raw_tar(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for (name, data) in entries {
            let mut header = [0u8; 512];
            header[..name.len()].copy_from_slice(name.as_bytes());
            header[100..107].copy_from_slice(b"0000644");
            header[108..115].copy_from_slice(b"0000000");
            header[116..123].copy_from_slice(b"0000000");
            header[124..135].copy_from_slice(format!("{:011o}", data.len()).as_bytes());
            header[136..147].copy_from_slice(b"00000000000");
            header[148..156].copy_from_slice(b"        ");
            header[156] = b'0';
            let checksum = header.iter().map(|byte| u32::from(*byte)).sum::<u32>();
            header[148..155].copy_from_slice(format!("{checksum:06o}\0").as_bytes());
            bytes.extend_from_slice(&header);
            bytes.extend_from_slice(data);
            let padding = (512 - data.len() % 512) % 512;
            bytes.extend(std::iter::repeat_n(0u8, padding));
        }
        bytes.extend(std::iter::repeat_n(0u8, 1024));
        bytes
    }

    #[test]
    fn scan_requires_common_and_a_language_archive() {
        let empty = TempDir::new("scan_empty");
        let error = DataManifest::scan(empty.path()).expect_err("empty catalog");
        assert!(error.to_string().contains("common/common.rkyv"), "{error}");

        let partial = TempDir::new("scan_partial");
        fs::create_dir_all(partial.path().join("common")).expect("create common");
        fs::write(partial.path().join("common").join("common.rkyv"), b"C").expect("write common");
        let error = DataManifest::scan(partial.path()).expect_err("no language archive");
        assert!(error.to_string().contains("catalog.rkyv"), "{error}");
    }
    #[test]
    fn pack_rejects_catalogs_the_runtime_cannot_load() {
        let source = TempDir::new("unreadable_pack_src");
        fs::create_dir_all(source.path().join("common")).unwrap();
        fs::create_dir_all(source.path().join("en")).unwrap();
        fs::write(source.path().join("common/common.rkyv"), b"COMMON").unwrap();
        fs::write(source.path().join("en/catalog.rkyv"), b"ENGLISH").unwrap();
        let out = TempDir::new("unreadable_pack_out");

        let error = pack(source.path(), out.path()).unwrap_err();
        assert!(
            error.to_string().contains("not readable at runtime"),
            "{error}"
        );
        assert!(!out.path().join(DATA_ARCHIVE_NAME).exists());
    }

    #[test]
    fn install_rejects_unreadable_catalogs_before_replacing_the_target() {
        let source = TempDir::new("unreadable_install_src");
        sample_catalog(source.path());
        // Keep a self-consistent manifest, but make the archived bytes unreadable.
        fs::write(source.path().join("common/common.rkyv"), b"COMMON").unwrap();
        fs::write(source.path().join("en/catalog.rkyv"), b"ENGLISH").unwrap();
        let manifest = DataManifest::scan(source.path()).unwrap();
        let out = TempDir::new("unreadable_install_out");
        let archive = out.path().join("bad.tar.zst");
        write_archive(&manifest, source.path(), &archive).unwrap();

        let dest = TempDir::new("unreadable_install_dest");
        let data_dir = dest.path().join("data");
        fs::create_dir_all(&data_dir).unwrap();
        fs::write(data_dir.join("Auto"), b"OLD").unwrap();

        let error = install_archive(&archive, &data_dir).unwrap_err();
        assert!(
            error.to_string().contains("not readable at runtime"),
            "{error}"
        );
        assert_eq!(fs::read(data_dir.join("Auto")).unwrap(), b"OLD");
        assert_eq!(
            verify_archive(&archive).unwrap().files.len(),
            manifest.files.len()
        );
    }
    #[test]
    fn verify_rejects_duplicate_archive_entries() {
        let source = TempDir::new("duplicate_src");
        sample_catalog(source.path());
        let manifest = DataManifest::scan(source.path()).unwrap();
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).unwrap();
        let common = fs::read(source.path().join("common/common.rkyv")).unwrap();
        let en = fs::read(source.path().join("en/catalog.rkyv")).unwrap();
        let raw = raw_tar(&[
            (DATA_MANIFEST_NAME, manifest_bytes.as_slice()),
            ("data/common/common.rkyv", common.as_slice()),
            ("data/en/catalog.rkyv", en.as_slice()),
            ("data/en/catalog.rkyv", en.as_slice()),
        ]);
        let out = TempDir::new("duplicate_out");
        let archive = out.path().join("duplicate.tar.zst");
        fs::write(
            &archive,
            zstd::encode_all(raw.as_slice(), 1).expect("compress"),
        )
        .unwrap();

        let error = verify_archive(&archive).unwrap_err();
        assert!(
            error.to_string().contains("appears more than once"),
            "{error}"
        );
    }

    #[test]
    fn verify_rejects_manifest_shape_that_cannot_preserve_the_resolver() {
        let source = TempDir::new("shape_src");
        sample_catalog(source.path());
        let out = TempDir::new("shape_out");

        let mut missing_common = DataManifest::scan(source.path()).unwrap();
        missing_common
            .files
            .retain(|file| file.path != "data/common/common.rkyv");
        let archive = out.path().join("missing_common.tar.zst");
        write_archive(&missing_common, source.path(), &archive).unwrap();
        let error = verify_archive(&archive).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("missing data/common/common.rkyv"),
            "{error}"
        );

        let mut wrong_languages = DataManifest::scan(source.path()).unwrap();
        wrong_languages.languages = vec!["ja".to_string()];
        let archive = out.path().join("wrong_languages.tar.zst");
        write_archive(&wrong_languages, source.path(), &archive).unwrap();
        let error = verify_archive(&archive).unwrap_err();
        assert!(
            error.to_string().contains("do not match catalog files"),
            "{error}"
        );

        let mut wrong_version = DataManifest::scan(source.path()).unwrap();
        wrong_version.common_format_version += 1;
        let archive = out.path().join("wrong_version.tar.zst");
        write_archive(&wrong_version, source.path(), &archive).unwrap();
        let error = verify_archive(&archive).unwrap_err();
        assert!(
            error.to_string().contains("common layout version"),
            "{error}"
        );
    }
    #[test]
    fn interrupted_install_restores_the_retired_copy() {
        let temp = TempDir::new("recover_retired");
        let root = temp.path();
        let data_dir = root.join("data");
        // Simulate a kill between the two renames: data_dir renamed away, staging left behind.
        let retired = root.join(".data.retired-999");
        std::fs::create_dir_all(retired.join("common")).unwrap();
        std::fs::write(retired.join("common/catalog.rkyv"), b"old-catalog").unwrap();
        let staging = root.join(".data.staging-999");
        std::fs::create_dir_all(&staging).unwrap();

        recover_interrupted_install(&data_dir).expect("recovery succeeds");

        assert!(
            data_dir.is_dir(),
            "the retired copy is restored as data_dir"
        );
        assert_eq!(
            std::fs::read(data_dir.join("common/catalog.rkyv")).unwrap(),
            b"old-catalog"
        );
        assert!(!retired.exists(), "the retired sibling is consumed");
        assert!(!staging.exists(), "the stale staging sibling is removed");
    }

    #[test]
    fn recovery_cleans_stale_siblings_when_data_dir_exists() {
        let temp = TempDir::new("recover_stale");
        let root = temp.path();
        let data_dir = root.join("data");
        std::fs::create_dir_all(data_dir.join("en")).unwrap();
        std::fs::write(data_dir.join("en/catalog.rkyv"), b"live").unwrap();
        let retired = root.join(".data.retired-1");
        let staging = root.join(".data.staging-1");
        std::fs::create_dir_all(&retired).unwrap();
        std::fs::create_dir_all(&staging).unwrap();

        recover_interrupted_install(&data_dir).expect("recovery succeeds");

        assert_eq!(
            std::fs::read(data_dir.join("en/catalog.rkyv")).unwrap(),
            b"live",
            "a present data_dir is never overwritten by recovery"
        );
        assert!(!retired.exists() && !staging.exists());
    }

    #[test]
    fn pack_publishes_archive_and_checksum_as_a_pair() {
        let source = TempDir::new("pair_src");
        sample_catalog(source.path());
        let out = TempDir::new("pair_out");

        let archive = pack(source.path(), out.path()).unwrap();
        let checksum = fs::read_to_string(checksum_path(&archive)).unwrap();
        let digest = sha256_hex(&fs::read(&archive).unwrap());
        assert!(checksum.starts_with(&digest), "{checksum}");
        // A second pack must keep both files consistent with each other.
        let archive = pack(source.path(), out.path()).unwrap();
        let checksum = fs::read_to_string(checksum_path(&archive)).unwrap();
        assert!(checksum.starts_with(&sha256_hex(&fs::read(&archive).unwrap())));
    }

    #[test]
    fn install_failure_keeps_the_previous_catalog() {
        let source = TempDir::new("install_keep_src");
        sample_catalog(source.path());
        let manifest = DataManifest::scan(source.path()).unwrap();
        // A manifest that does not match the archived bytes fails while staging.
        let mut tampered = manifest.clone();
        tampered.files[0].sha256 = "0".repeat(64);
        let out = TempDir::new("install_keep_out");
        let archive = out.path().join("tampered.tar.zst");
        write_archive(&tampered, source.path(), &archive).unwrap();

        let dest = TempDir::new("install_keep_dest");
        let data_dir = dest.path().join("data");
        fs::create_dir_all(&data_dir).unwrap();
        fs::write(data_dir.join("Keep"), b"ORIGINAL").unwrap();

        assert!(install_archive(&archive, &data_dir).is_err());
        assert_eq!(fs::read(data_dir.join("Keep")).unwrap(), b"ORIGINAL");
    }
    #[test]
    fn upload_rejects_a_stale_checksum_and_misnamed_asset() {
        let source = TempDir::new("upload_reject_src");
        sample_catalog(source.path());
        let out = TempDir::new("upload_reject_out");
        let archive = pack(source.path(), out.path()).unwrap();

        // A stale checksum must be refused before any release mutation happens.
        fs::write(
            checksum_path(&archive),
            format!("{}  {DATA_ARCHIVE_NAME}\n", "0".repeat(64)),
        )
        .unwrap();
        let error = upload("fixture/local", "v1", &archive).unwrap_err();
        assert!(error.to_string().contains("before uploading"), "{error}");

        // A misnamed archive would not be discoverable by `data fetch`.
        let renamed = out.path().join("custom-name.tar.zst");
        fs::copy(&archive, &renamed).unwrap();
        let error = upload("fixture/local", "v1", &renamed).unwrap_err();
        assert!(
            error.to_string().contains("so `data fetch` can find it"),
            "{error}"
        );
    }

    #[test]
    fn upload_requires_a_readable_archive() {
        let out = TempDir::new("upload_unreadable_out");
        let archive = out.path().join(DATA_ARCHIVE_NAME);
        fs::write(&archive, b"not a tar.zst archive").unwrap();
        let error = upload("fixture/local", "v1", &archive).unwrap_err();
        assert!(!error.to_string().is_empty());
        assert!(!checksum_path(&archive).exists() || fs::read(checksum_path(&archive)).is_ok());
    }

    #[test]
    fn rebuild_common_remaps_derived_pids_to_native_base_units() {
        use fefw_assets::catalog::{
            COMMON_CATALOG_FORMAT_VERSION, CatalogClassification, CatalogEntity, CatalogEntityKind,
            CatalogEntitySource, CatalogMessage, CatalogMessageReference, CatalogMessageToken,
            CatalogText, CatalogTextContent, CatalogTextEncoding, CommonCatalogArchive,
            LanguageCatalogArchive, UnitDisplayInfo, VersionedLanguageCatalogArchive,
            encode_versioned_catalog,
        };

        let root = TempDir::new("rebuild_common");
        let mut common = CommonCatalogArchive {
            format_version: COMMON_CATALOG_FORMAT_VERSION,
            support_pairs: vec![],
            support_point_characters: vec![],
            support_char_pids: vec![("Jasmine".to_owned(), 0x4C73_C162)],
        };
        common.sort_indices();
        let common_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&common).unwrap();
        fs::create_dir_all(root.path().join("common")).unwrap();
        fs::write(root.path().join("common/common.rkyv"), common_bytes).unwrap();

        let make_unit = |hash: u32, pid: &str| {
            let msg = CatalogMessage {
                encoding: CatalogTextEncoding::Utf8,
                raw: b"Jasmine\0".to_vec(),
                tokens: vec![CatalogMessageToken::Text("Jasmine".to_owned())],
            };
            let ref_msg = CatalogMessageReference {
                source_path: "Person.msbt.zst".to_owned(),
                label: "MPID_Jasmine".to_owned(),
            };
            CatalogEntity {
                kind: CatalogEntityKind::Unit,
                hash,
                id: pid.to_owned(),
                sources: vec![CatalogEntitySource {
                    path: "GameData/Person.bin".to_owned(),
                    sha256: "a".repeat(64),
                    byte_len: 1024,
                    row_offset: 0,
                }],
                classification: CatalogClassification::Unmapped,
                raw_kind: None,
                raw_usage: None,
                texts: vec![
                    CatalogText {
                        role: "name".to_owned(),
                        content: CatalogTextContent::Resolved {
                            reference: ref_msg,
                            message: msg,
                        },
                    },
                    CatalogText {
                        role: "description".to_owned(),
                        content: CatalogTextContent::NoReference,
                    },
                ],
            }
        };

        let variant_hash = fefw_core::infra::hash::id_hash("PID_SC14_06_ジャスミン");
        let base_hash = fefw_core::infra::hash::id_hash("PID_ジャスミン");
        let mut en = VersionedLanguageCatalogArchive {
            profile_sha256: "b".repeat(64),
            catalog: LanguageCatalogArchive {
                lang: "en".to_owned(),
                units: vec![
                    UnitDisplayInfo {
                        hash: variant_hash,
                        pid: "PID_SC14_06_ジャスミン".to_owned(),
                        name: "Jasmine".to_owned(),
                        kind: "unknown".to_owned(),
                    },
                    UnitDisplayInfo {
                        hash: base_hash,
                        pid: "PID_ジャスミン".to_owned(),
                        name: "Jasmine".to_owned(),
                        kind: "unknown".to_owned(),
                    },
                ],
                jobs: vec![],
                items: vec![],
                skills: vec![],
                flags: vec![],
                support_chars: vec![],
            },
            entities: vec![
                make_unit(variant_hash, "PID_SC14_06_ジャスミン"),
                make_unit(base_hash, "PID_ジャスミン"),
            ],
        };
        en.sort_indices();
        let en_bytes = encode_versioned_catalog(&en).unwrap();
        fs::create_dir_all(root.path().join("en")).unwrap();
        fs::write(root.path().join("en/catalog.rkyv"), en_bytes).unwrap();

        let updated = rebuild_common(root.path(), "en").unwrap();
        assert_eq!(updated, 1);

        let mut resolver = fefw_assets::CatalogResolver::new();
        resolver.load_language(root.path(), "en").unwrap();
        assert_eq!(resolver.support_char_pid("Jasmine"), Some(base_hash));
        assert_eq!(resolver.support_char_name("Jasmine").as_ref(), "Jasmine");
    }
}
