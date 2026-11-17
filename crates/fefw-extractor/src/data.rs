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

use fefw_assets::catalog::{ArchivedCommonCatalogArchive, CommonCatalogArchive};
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
        for relative in &relative_paths {
            let absolute = data_dir.join(relative);
            let bytes = fs::read(&absolute)?;
            let archive_path = format!("{DATA_ROOT}/{relative}");
            if let Some(language) = language_of(&archive_path) {
                languages.insert(language.to_owned());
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

        Ok(Self {
            format_version: DATA_ARCHIVE_FORMAT_VERSION,
            generator: format!("fefw-extractor {}", env!("CARGO_PKG_VERSION")),
            created_at: now_secs(),
            common_format_version: fefw_assets::catalog::COMMON_CATALOG_FORMAT_VERSION,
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

fn sha256_hex(bytes: &[u8]) -> String {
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
pub fn pack(data_dir: &Path, out_dir: &Path) -> Result<PathBuf> {
    let manifest = DataManifest::scan(data_dir)?;
    fs::create_dir_all(out_dir)?;

    let archive_path = out_dir.join(DATA_ARCHIVE_NAME);
    let temp_path = out_dir.join(format!(".{DATA_ARCHIVE_NAME}.{}.tmp", std::process::id()));

    let result = write_archive(&manifest, data_dir, &temp_path);
    if let Err(error) = result {
        let _ = fs::remove_file(&temp_path);
        return Err(error);
    }

    fs::rename(&temp_path, &archive_path)?;
    let checksum = format!(
        "{}  {DATA_ARCHIVE_NAME}\n",
        sha256_hex(&fs::read(&archive_path)?)
    );
    fs::write(checksum_path(&archive_path), checksum)?;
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
pub fn verify_archive(archive: &Path) -> Result<DataManifest> {
    let entries = read_archive(archive)?;
    let manifest = entries.manifest;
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
        seen.insert(path.clone());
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
        manifest.verify_dir(&staging)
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
        let _ = fs::rename(&retired, data_dir);
        let _ = fs::remove_dir_all(&staging);
        return Err(data_error(format!(
            "cannot publish {}: {error}",
            data_dir.display()
        )));
    }
    if retired.exists() {
        fs::remove_dir_all(&retired)?;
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
    let checksum = checksum_path(archive);
    if !checksum.is_file() {
        let digest = sha256_hex(&fs::read(archive)?);
        fs::write(&checksum, format!("{digest}  {DATA_ARCHIVE_NAME}\n"))?;
    }

    let token = github_token()?;
    let release_id = ensure_release(repo, tag, &token)?;
    for path in [archive, checksum.as_path()] {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| data_error(format!("invalid asset path {}", path.display())))?;
        delete_asset(repo, release_id, name, &token)?;
        upload_asset(repo, release_id, name, path, &token)?;
        tracing::info!(asset = name, tag, "uploaded catalog data asset");
    }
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

    let latest: ReleaseResponse =
        get_json(&format!("{}/repos/{repo}/releases/latest", api_base()))?;
    if latest.asset(DATA_ARCHIVE_NAME).is_some() {
        return Ok(latest);
    }

    // Application releases carry the catalog asset as well, but older tags may predate the
    // data pipeline. Fall back to the newest release that actually publishes the archive.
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

fn run_curl(args: &[OsString]) -> Result<Vec<u8>> {
    let output = Command::new("curl").args(args).output().map_err(|error| {
        data_error(format!(
            "cannot run `curl` ({error}); install curl or fetch the archive manually"
        ))
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(data_error(format!(
            "curl failed ({}): {}",
            output.status,
            stderr.trim()
        )));
    }
    Ok(output.stdout)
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
    if let Ok(bytes) = run_curl(&args)
        && let Ok(release) = serde_json::from_slice::<ReleaseResponse>(&bytes)
    {
        return Ok(release.id);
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

/// Default location of the tracked, language-free support topology source.
#[must_use]
pub fn default_topology_source() -> PathBuf {
    PathBuf::from("crates")
        .join("fefw-assets")
        .join("catalog-source")
        .join("support_topology.yml")
}

/// Regenerate the tracked topology source from a compiled `data/common/common.rkyv`.
///
/// The source only carries canonical identifiers and hashes, so it stays language-free and
/// can be reviewed in a diff. `fefw-extractor common` compiles it back into the binary
/// archive.
///
/// # Errors
///
/// Returns an error when `common.rkyv` is missing, unreadable, or fails `rkyv` validation,
/// or when the YAML cannot be written.
pub fn export_topology(data_dir: &Path, out: &Path) -> Result<()> {
    let archive_path = data_dir.join("common").join("common.rkyv");
    let bytes = fs::read(&archive_path).map_err(|error| {
        data_error(format!(
            "cannot read {}: {error}; run `fefw-extractor data fetch` first",
            archive_path.display()
        ))
    })?;
    let archived = rkyv::access::<ArchivedCommonCatalogArchive, rkyv::rancor::Error>(&bytes)
        .map_err(|error| {
            data_error(format!(
                "{} is not a valid common catalog archive: {error}",
                archive_path.display()
            ))
        })?;
    let archive: CommonCatalogArchive =
        rkyv::deserialize::<CommonCatalogArchive, rkyv::rancor::Error>(archived)
            .map_err(|error| data_error(format!("cannot deserialize common catalog: {error}")))?;

    let document = TopologySourceDocument {
        support_pairs: archive
            .support_pairs
            .iter()
            .map(|pair| TopologyPair {
                a: pair.a.clone(),
                b: pair.b.clone(),
                max: pair.max.clone(),
                flags: pair.flags.iter().cloned().collect(),
            })
            .collect(),
        support_point_characters: archive
            .support_point_characters
            .iter()
            .map(|(hash, a, b)| TopologyPoint {
                hash: *hash,
                a: a.clone(),
                b: b.clone(),
            })
            .collect(),
        support_characters: archive
            .support_char_pids
            .iter()
            .map(|(id, pid_hash)| TopologyCharacter {
                id: id.clone(),
                pid_hash: *pid_hash,
            })
            .collect(),
    };

    let yaml = serde_yaml::to_string(&document)
        .map_err(|error| data_error(format!("cannot serialize support topology: {error}")))?;
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    let header = "# Language-free support topology source for the game catalog.\n\
                  # Regenerate from a fetched catalog with:\n\
                  #   fefw-extractor data export-topology\n\
                  # Compile into data/common/common.rkyv with:\n\
                  #   fefw-extractor common\n";
    fs::write(out, format!("{header}{yaml}"))?;
    tracing::info!(
        path = %out.display(),
        pairs = document.support_pairs.len(),
        points = document.support_point_characters.len(),
        characters = document.support_characters.len(),
        "exported support topology source"
    );
    Ok(())
}

#[derive(Debug, Serialize)]
struct TopologySourceDocument {
    support_pairs: Vec<TopologyPair>,
    support_point_characters: Vec<TopologyPoint>,
    support_characters: Vec<TopologyCharacter>,
}

#[derive(Debug, Serialize)]
struct TopologyPair {
    a: String,
    b: String,
    max: String,
    flags: std::collections::BTreeMap<String, u32>,
}

#[derive(Debug, Serialize)]
struct TopologyPoint {
    hash: u32,
    a: String,
    b: String,
}

#[derive(Debug, Serialize)]
struct TopologyCharacter {
    id: String,
    pid_hash: u32,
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

    fn sample_catalog(root: &Path) {
        fs::create_dir_all(root.join("common")).expect("create common");
        fs::create_dir_all(root.join("en")).expect("create en");
        fs::write(root.join("common").join("common.rkyv"), b"COMMON").expect("write common");
        fs::write(root.join("en").join("catalog.rkyv"), b"ENGLISH").expect("write en");
        fs::write(root.join("en").join("flags.yml"), b"flags: []\n").expect("write yml");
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
            b"ENGLISH"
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
}
