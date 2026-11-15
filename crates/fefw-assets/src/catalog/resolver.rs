//! Catalog Resolver & On-Demand Language Loader.
//!
//! Exclusively loads language dictionaries (`data/<lang>/catalog.rkyv`) and common game topology
//! (`data/common/common.rkyv`) via zero-copy `rkyv` binary archives. Each archive is validated
//! once at load time; queries borrow the validated archive without repeating validation.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use tracing::{debug, info};

use super::capabilities::{CatalogCapabilitySnapshot, CatalogItemCapability, CatalogStackability};
use super::model::*;
use super::versioned::{
    ArchivedCatalogClassification, ArchivedCatalogEntity, ArchivedVersionedLanguageCatalogArchive,
    CATALOG_HEADER_SIZE, CatalogClassificationRef, CatalogEntityKind, CatalogEntitySourceRef,
    CatalogTextRef, validate_versioned_archive, versioned_payload,
};
use crate::error::{AssetError, Result};

fn strictly_sorted_by_key<T, K: PartialOrd>(entries: &[T], key: impl Fn(&T) -> K) -> bool {
    entries.windows(2).all(|pair| key(&pair[0]) < key(&pair[1]))
}

/// A language code must be a single path component (the exporter's rule), so `zh-TW`
/// stays valid while `../en`, `a/b`, `common`, and the empty string are rejected before
/// any path is joined.
fn is_safe_language_component(value: &str) -> bool {
    !value.is_empty()
        && !value.eq_ignore_ascii_case("common")
        && !value.contains('/')
        && !value.contains('\\')
        && matches!(
            Path::new(value).components().next(),
            Some(std::path::Component::Normal(_))
        )
        && Path::new(value).components().count() == 1
}

/// Canonicalize when possible, otherwise keep the path as given, for stable identity
/// comparison between explicitly configured and auto-discovered data roots.
fn normalized_dir(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Catalog Resolver for game entity display metadata.
///
/// Supports on-demand loading of single-language dictionaries via zero-copy `rkyv` binary archives.
pub struct CatalogResolver {
    active_lang: String,
    /// Validated by `load_language`; never mutated after assignment.
    archive_bytes: Option<Vec<u8>>,
    versioned: bool,
    /// Validated by `load_common`; never mutated after assignment.
    common_bytes: Option<Vec<u8>>,
    /// Normalized `common/` directory the validated common state was read from, if any.
    common_source: Option<PathBuf>,
    support_pairs: Vec<SupportPairInfo>,
    support_point_hashes: HashSet<u32>,
    /// Language-free canonical support id to unit PID hash, from `common.rkyv`.
    support_char_pids: HashMap<String, u32>,
    known_item_hashes: HashSet<u32>,
    known_skill_ids: HashSet<u32>,
    selectable_item_ids: HashSet<u32>,
    selectable_skill_ids: HashSet<u32>,
    capabilities: CatalogCapabilitySnapshot,
}

struct CommonState {
    bytes: Vec<u8>,
    support_pairs: Vec<SupportPairInfo>,
    support_point_hashes: HashSet<u32>,
    /// Language-free canonical support id to unit PID hash, from `common.rkyv`.
    support_char_pids: HashMap<String, u32>,
}

/// What `load_language` should do with the cached common topology for the target root.
enum CommonAction {
    Reuse,
    Replace(CommonState),
    Clear,
}

impl std::fmt::Debug for CatalogResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CatalogResolver")
            .field("active_lang", &self.active_lang)
            .field("archive_bytes", &self.archive_bytes.as_ref().map(Vec::len))
            .field("common_bytes", &self.common_bytes.as_ref().map(Vec::len))
            .field("common_source", &self.common_source)
            .field("support_pairs", &self.support_pairs.len())
            .field("support_point_hashes", &self.support_point_hashes.len())
            .field("support_char_pids", &self.support_char_pids.len())
            .field("known_item_hashes", &self.known_item_hashes.len())
            .field("known_skill_ids", &self.known_skill_ids.len())
            .field("versioned", &self.versioned)
            .field("selectable_item_ids", &self.selectable_item_ids.len())
            .field("selectable_skill_ids", &self.selectable_skill_ids.len())
            .field("capabilities", &self.capabilities.len())
            .finish()
    }
}

impl Default for CatalogResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl CatalogResolver {
    /// Create a new empty CatalogResolver.
    pub fn new() -> Self {
        Self {
            active_lang: String::new(),
            archive_bytes: None,
            versioned: false,
            common_bytes: None,
            common_source: None,
            support_pairs: Vec::new(),
            support_point_hashes: HashSet::new(),
            support_char_pids: HashMap::new(),
            known_item_hashes: HashSet::new(),
            known_skill_ids: HashSet::new(),
            selectable_item_ids: HashSet::new(),
            selectable_skill_ids: HashSet::new(),
            capabilities: CatalogCapabilitySnapshot::empty(),
        }
    }

    /// Retrieve the currently active language code.
    pub fn active_language(&self) -> &str {
        &self.active_lang
    }

    /// Returns true if the currently loaded language is backed by a zero-copy rkyv binary archive.
    pub fn is_rkyv_backed(&self) -> bool {
        self.archive_bytes.is_some()
    }

    fn archived(&self) -> Option<&ArchivedLanguageCatalogArchive> {
        if let Some(archive) = self.archived_versioned() {
            return Some(&archive.catalog);
        }
        let bytes = self.archive_bytes.as_deref()?;
        // SAFETY: `load_language` validates these exact bytes with `rkyv::access`
        // before moving the owning `Vec<u8>` into `archive_bytes`; the private buffer
        // is never mutated or replaced with unvalidated bytes afterwards.
        Some(unsafe { rkyv::access_unchecked::<ArchivedLanguageCatalogArchive>(bytes) })
    }

    fn archived_versioned(&self) -> Option<&ArchivedVersionedLanguageCatalogArchive> {
        if !self.versioned {
            return None;
        }
        let bytes = self.archive_bytes.as_deref()?.get(CATALOG_HEADER_SIZE..)?;
        // SAFETY: `load_language` validates this payload and its envelope before installing
        // the immutable buffer together with the versioned flag.
        Some(unsafe { rkyv::access_unchecked::<ArchivedVersionedLanguageCatalogArchive>(bytes) })
    }

    fn archived_common(&self) -> Option<&ArchivedCommonCatalogArchive> {
        let bytes = self.common_bytes.as_deref()?;
        // SAFETY: `load_common` validates state bytes with `rkyv::access` before
        // moving the owning `Vec<u8>` into `common_bytes`; the private buffer is
        // never mutated or replaced with unvalidated bytes afterwards.
        Some(unsafe { rkyv::access_unchecked::<ArchivedCommonCatalogArchive>(bytes) })
    }

    /// Discovers the game catalog data directory in a cross-platform manner without hardcoded paths.
    pub fn find_data_dir() -> Option<PathBuf> {
        crate::locator::AssetLocator::resolve_data_dir().ok()
    }

    /// Automatically discovers catalog data directory across platform standard paths and loads the language.
    ///
    /// # Errors
    ///
    /// Returns an error when the data directory or requested language archive
    /// cannot be found, read, or validated.
    pub fn load_active_language(&mut self, lang: &str) -> Result<()> {
        let dir = crate::locator::AssetLocator::resolve_data_dir()?;
        self.load_language(dir, lang)
    }

    /// Load common language-free topology from `common.rkyv`.
    ///
    /// # Errors
    ///
    /// Returns an error when `common.rkyv` is missing, unreadable, or fails
    /// `rkyv` validation.
    fn read_common(common_dir: impl AsRef<Path>) -> Result<CommonState> {
        let common_dir = common_dir.as_ref();
        let rkyv_path = common_dir.join("common.rkyv");
        let bytes = fs::read(&rkyv_path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                AssetError::CatalogNotFound(format!(
                    "Common binary archive 'common.rkyv' not found in {:?}",
                    common_dir
                ))
            } else {
                AssetError::Io(std::io::Error::new(
                    error.kind(),
                    format!("{}: {error}", rkyv_path.display()),
                ))
            }
        })?;
        let archived = rkyv::access::<ArchivedCommonCatalogArchive, rkyv::rancor::Error>(&bytes)
            .map_err(|e| {
                AssetError::Corrupted(format!(
                    "Corrupted common.rkyv at {:?}: {e} (regenerate the catalog data with \
                     `fefw-extractor common`)",
                    rkyv_path
                ))
            })?;

        // Reject an archive from another layout generation explicitly: its offsets would
        // otherwise produce an unrelated pointer-range error deep inside `rkyv`.
        let format_version = archived.format_version.to_native();
        if format_version != COMMON_CATALOG_FORMAT_VERSION {
            return Err(AssetError::Corrupted(format!(
                "common.rkyv at {:?} has layout version {format_version}, this build reads \
                 version {COMMON_CATALOG_FORMAT_VERSION}; regenerate the catalog data with \
                 `fefw-extractor common`",
                rkyv_path
            )));
        }

        let point_entries = archived.support_point_characters.as_slice();
        if !strictly_sorted_by_key(point_entries, |entry| entry.0.to_native()) {
            return Err(AssetError::Corrupted(format!(
                "Corrupted common.rkyv at {:?}: support_point_characters has unsorted or duplicate keys",
                rkyv_path
            )));
        }

        let mut support_point_hashes = HashSet::with_capacity(point_entries.len());
        for entry in point_entries {
            support_point_hashes.insert(entry.0.to_native());
        }

        let mut support_pairs = Vec::with_capacity(archived.support_pairs.len());
        for pair in archived.support_pairs.iter() {
            let mut flags = HashMap::with_capacity(pair.flags.len());
            for item in pair.flags.iter() {
                flags.insert(item.0.as_str().to_string(), item.1.to_native());
            }
            support_pairs.push(SupportPairInfo {
                a: pair.a.as_str().to_string(),
                b: pair.b.as_str().to_string(),
                max: pair.max.as_str().to_string(),
                flags,
            });
        }

        let mut support_chars = HashMap::with_capacity(archived.support_char_pids.len());
        for entry in archived.support_char_pids.iter() {
            support_chars.insert(entry.0.as_str().to_string(), entry.1.to_native());
        }

        Ok(CommonState {
            bytes,
            support_pairs,
            support_point_hashes,
            support_char_pids: support_chars,
        })
    }

    /// Load common language-free topology from `common.rkyv`.
    ///
    /// # Errors
    ///
    /// Returns an error when `common.rkyv` is missing, unreadable, or fails
    /// `rkyv` validation.
    pub fn load_common(&mut self, common_dir: impl AsRef<Path>) -> Result<()> {
        let common_dir = common_dir.as_ref();
        let state = Self::read_common(common_dir)?;
        let pair_count = state.support_pairs.len();
        let point_count = state.support_point_hashes.len();
        let mapped_chars = state.support_char_pids.len();

        self.common_bytes = Some(state.bytes);
        self.support_pairs = state.support_pairs;
        self.support_point_hashes = state.support_point_hashes;
        self.support_char_pids = state.support_char_pids;
        self.common_source = Some(normalized_dir(common_dir));

        debug!(
            pairs = pair_count,
            point_pairs = point_count,
            mapped_support_chars = mapped_chars,
            "loaded common zero-copy language-free support topology"
        );

        Ok(())
    }

    /// Load game entity dictionaries for a specific language (e.g. "en", "ja", "zh") from `catalog.rkyv`.
    ///
    /// # Errors
    ///
    /// Returns an error when the language directory or archive is missing,
    /// unreadable, or fails `rkyv` validation.
    pub fn load_language(&mut self, data_root: impl AsRef<Path>, lang: &str) -> Result<()> {
        let root = data_root.as_ref();

        if !is_safe_language_component(lang) {
            return Err(AssetError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("Invalid language code '{lang}': must be a single path component"),
            )));
        }

        let lang_dir = root.join(lang);
        let common_dir = root.join("common");

        if !lang_dir.exists() {
            return Err(AssetError::CatalogNotFound(format!(
                "Language directory '{}' does not exist at {:?}",
                lang, lang_dir
            )));
        }

        let rkyv_path = lang_dir.join("catalog.rkyv");
        let bytes = fs::read(&rkyv_path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                AssetError::CatalogNotFound(format!(
                    "Zero-copy binary archive 'catalog.rkyv' not found for language '{}' in {:?}",
                    lang, lang_dir
                ))
            } else {
                AssetError::Io(std::io::Error::new(
                    error.kind(),
                    format!("{}: {error}", rkyv_path.display()),
                ))
            }
        })?;
        let versioned = match versioned_payload(&bytes)? {
            Some(payload) => {
                let archive = rkyv::access::<
                    ArchivedVersionedLanguageCatalogArchive,
                    rkyv::rancor::Error,
                >(payload)
                .map_err(|error| {
                    AssetError::Corrupted(format!(
                        "Corrupted catalog.rkyv at {rkyv_path:?}: {error}"
                    ))
                })?;
                validate_versioned_archive(archive)?;
                Some(archive)
            }
            None => None,
        };
        let archived = match versioned {
            Some(archive) => &archive.catalog,
            None => rkyv::access::<ArchivedLanguageCatalogArchive, rkyv::rancor::Error>(&bytes)
                .map_err(|error| {
                    AssetError::Corrupted(format!(
                        "Corrupted catalog.rkyv at {rkyv_path:?}: {error}"
                    ))
                })?,
        };

        // The exporter stamps the language into the archive; refuse an archive whose
        // declared language differs from the directory it was found in. Doing this before
        // any state is committed keeps the previous language, names, and indices intact.
        if archived.lang.as_str() != lang {
            return Err(AssetError::Corrupted(format!(
                "Language archive at {:?} declares language '{}' but '{}' was requested",
                rkyv_path,
                archived.lang.as_str(),
                lang
            )));
        }

        let checks = [
            (
                "units",
                strictly_sorted_by_key(archived.units.as_slice(), |e| e.hash.to_native()),
            ),
            (
                "jobs",
                strictly_sorted_by_key(archived.jobs.as_slice(), |e| e.hash.to_native()),
            ),
            (
                "items",
                strictly_sorted_by_key(archived.items.as_slice(), |e| e.hash.to_native()),
            ),
            (
                "skills",
                strictly_sorted_by_key(archived.skills.as_slice(), |e| e.hash.to_native()),
            ),
            (
                "flags",
                strictly_sorted_by_key(archived.flags.as_slice(), |e| e.hash.to_native()),
            ),
            (
                "support_chars",
                archived
                    .support_chars
                    .as_slice()
                    .windows(2)
                    .all(|pair| pair[0].0.as_str() < pair[1].0.as_str()),
            ),
        ];
        if let Some((field, _)) = checks.iter().find(|(_, sorted)| !sorted) {
            return Err(AssetError::Corrupted(format!(
                "Corrupted catalog.rkyv at {:?}: {field} has unsorted or duplicate keys",
                rkyv_path
            )));
        }

        // The common topology is auxiliary: without it, support bonds fall back to the
        // canonical identifiers, while every localized unit, item and class name still works.
        // Reuse the cached topology only when it came from this exact root; otherwise read
        // this root's `common/`. On failure clear it, so names from root B never mix with
        // support topology cached from root A.
        let common_source = normalized_dir(&common_dir);
        let common_action = if self.common_source.as_deref() == Some(common_source.as_path()) {
            CommonAction::Reuse
        } else {
            match Self::read_common(&common_dir) {
                Ok(state) => CommonAction::Replace(state),
                Err(error) => {
                    if self.common_source.is_some() || common_dir.is_dir() {
                        tracing::warn!(
                            error = %error,
                            path = %common_dir.join("common.rkyv").display(),
                            "ignoring unusable common topology; support bonds will fall back to \
                             canonical ids"
                        );
                    }
                    CommonAction::Clear
                }
            }
        };

        let mut known_item_hashes = HashSet::with_capacity(archived.items.len());
        for item in archived.items.iter() {
            known_item_hashes.insert(item.hash.to_native());
        }

        let units_count = archived.units.len();
        let jobs_count = archived.jobs.len();
        let items_count = archived.items.len();
        let mut known_skill_ids = HashSet::with_capacity(archived.skills.len());
        for skill in archived.skills.iter() {
            known_skill_ids.insert(skill.hash.to_native());
        }
        let skills_count = archived.skills.len();
        let flags_count = archived.flags.len();
        let mut selectable_item_ids = HashSet::new();
        let mut selectable_skill_ids = HashSet::new();
        if let Some(archive) = versioned {
            for entity in archive.entities.iter() {
                match CatalogEntityKind::from_archived(&entity.kind) {
                    CatalogEntityKind::Item => {
                        selectable_item_ids.insert(entity.hash.to_native());
                    }
                    CatalogEntityKind::Skill => {
                        selectable_skill_ids.insert(entity.hash.to_native());
                    }
                    CatalogEntityKind::Unit | CatalogEntityKind::Job | CatalogEntityKind::Flag => {}
                }
            }
        }
        let capabilities =
            CatalogCapabilitySnapshot::from_validated_archived(archived).map_err(|error| {
                AssetError::Corrupted(format!(
                    "catalog.rkyv at {:?} has invalid capability identities: {error}",
                    rkyv_path
                ))
            })?;

        let _ = archived;
        match common_action {
            CommonAction::Reuse => {}
            CommonAction::Replace(state) => {
                self.common_bytes = Some(state.bytes);
                self.support_pairs = state.support_pairs;
                self.support_point_hashes = state.support_point_hashes;
                self.support_char_pids = state.support_char_pids;
                self.common_source = Some(common_source);
            }
            CommonAction::Clear => {
                self.common_bytes = None;
                self.support_pairs = Vec::new();
                self.support_point_hashes = HashSet::new();
                self.support_char_pids = HashMap::new();
                self.common_source = None;
            }
        }
        self.versioned = versioned.is_some();
        self.archive_bytes = Some(bytes);
        self.known_item_hashes = known_item_hashes;
        self.known_skill_ids = known_skill_ids;
        self.selectable_item_ids = selectable_item_ids;
        self.selectable_skill_ids = selectable_skill_ids;
        self.capabilities = capabilities;
        self.active_lang = lang.to_string();

        info!(
            lang,
            units = units_count,
            jobs = jobs_count,
            items = items_count,
            skills = skills_count,
            flags = flags_count,
            "loaded zero-copy rkyv language catalog"
        );

        Ok(())
    }

    // --- Query API (Strict No-Fallback) ---

    /// Unit display name lookup by PID hash.
    pub fn unit_name(&self, pid_hash: u32) -> Cow<'_, str> {
        self.unit_info(pid_hash).map_or_else(
            || Cow::Owned(format!("Unknown Unit 0x{pid_hash:08X}")),
            |u| Cow::Borrowed(u.name),
        )
    }

    pub fn unit_info(&self, pid_hash: u32) -> Option<UnitDisplayRef<'_>> {
        let archived = self.archived()?;
        let idx = archived
            .units
            .binary_search_by_key(&pid_hash, |u| u.hash.to_native())
            .ok()?;
        let u = &archived.units[idx];
        Some(UnitDisplayRef {
            hash: u.hash.to_native(),
            pid: u.pid.as_str(),
            name: u.name.as_str(),
            kind: u.kind.as_str(),
        })
    }

    /// Job display name lookup by JID hash.
    pub fn job_name(&self, jid_hash: u32) -> Cow<'_, str> {
        self.job_info(jid_hash).map_or_else(
            || Cow::Owned(format!("Unknown Class 0x{jid_hash:08X}")),
            |j| Cow::Borrowed(j.name),
        )
    }

    pub fn job_info(&self, jid_hash: u32) -> Option<JobDisplayRef<'_>> {
        let archived = self.archived()?;
        let idx = archived
            .jobs
            .binary_search_by_key(&jid_hash, |j| j.hash.to_native())
            .ok()?;
        let j = &archived.jobs[idx];
        Some(JobDisplayRef {
            hash: j.hash.to_native(),
            jid: j.jid.as_str(),
            name: j.name.as_str(),
            kind: j.kind.as_str(),
        })
    }

    /// Item display name lookup by IID hash.
    pub fn item_name(&self, iid_hash: u32) -> Cow<'_, str> {
        self.item_info(iid_hash).map_or_else(
            || Cow::Owned(format!("Unknown Item 0x{iid_hash:08X}")),
            |i| Cow::Borrowed(i.name),
        )
    }

    pub fn item_info(&self, iid_hash: u32) -> Option<ItemDisplayRef<'_>> {
        let archived = self.archived()?;
        let idx = archived
            .items
            .binary_search_by_key(&iid_hash, |i| i.hash.to_native())
            .ok()?;
        let it = &archived.items[idx];
        Some(ItemDisplayRef {
            hash: it.hash.to_native(),
            name: it.name.as_str(),
            kind: it.kind.as_str(),
        })
    }

    /// Language-free catalog capability snapshot for the active archive.
    pub fn catalog_capabilities(&self) -> &CatalogCapabilitySnapshot {
        &self.capabilities
    }

    /// Read-only capability for one known item. Holdings are not consulted.
    pub fn item_capability(&self, iid_hash: u32) -> Option<&CatalogItemCapability> {
        self.capabilities.item(iid_hash)
    }

    /// Stackability for one IID. A missing rule is Unknown, never a name-based guess.
    pub fn item_stackability(&self, iid_hash: u32) -> CatalogStackability {
        self.capabilities.stackability(iid_hash)
    }

    /// Skill display name lookup by SID hash.
    pub fn skill_name(&self, sid_hash: u32) -> Cow<'_, str> {
        self.skill_info(sid_hash).map_or_else(
            || Cow::Owned(format!("Unknown Skill 0x{sid_hash:08X}")),
            |s| Cow::Borrowed(s.name),
        )
    }

    pub fn skill_info(&self, sid_hash: u32) -> Option<SkillDisplayRef<'_>> {
        let archived = self.archived()?;
        let idx = archived
            .skills
            .binary_search_by_key(&sid_hash, |s| s.hash.to_native())
            .ok()?;
        let s = &archived.skills[idx];
        Some(SkillDisplayRef {
            hash: s.hash.to_native(),
            sid: s.sid.as_str(),
            name: s.name.as_str(),
        })
    }

    /// Flag readable label lookup by Flag hash.
    pub fn flag_label(&self, flag_hash: u32) -> Cow<'_, str> {
        self.flag_info(flag_hash).map_or_else(
            || Cow::Owned(format!("Unknown Flag 0x{flag_hash:08X}")),
            |f| Cow::Borrowed(if f.label.is_empty() { f.name } else { f.label }),
        )
    }

    pub fn flag_info(&self, flag_hash: u32) -> Option<FlagDisplayRef<'_>> {
        let archived = self.archived()?;
        let idx = archived
            .flags
            .binary_search_by_key(&flag_hash, |f| f.hash.to_native())
            .ok()?;
        let f = &archived.flags[idx];
        Some(FlagDisplayRef {
            hash: f.hash.to_native(),
            name: f.name.as_str(),
            label: f.label.as_str(),
            category: f.category.as_str(),
        })
    }

    /// Support character PID hash lookup by canonical (language-free) support ID.
    ///
    /// `common.rkyv` stores the canonical support id to unit PID hash mapping because the
    /// canonical ids are English names. The active language catalog then resolves the hash
    /// to its own localized display name, so bonds never show the canonical identifiers.
    pub fn support_char_pid(&self, canonical_id: &str) -> Option<u32> {
        self.support_char_pids.get(canonical_id).copied()
    }

    /// Support character display name lookup by canonical ID, in the active language.
    ///
    /// Resolution order:
    /// 1. The active language catalog's own `support_chars` table, when it carries the id.
    /// 2. The canonical id's unit PID hash from `common.rkyv`, named by the active language
    ///    catalog (the normal path: support ids are language-free canonical identifiers).
    /// 3. The canonical id itself, which the caller may replace with its own placeholder.
    ///
    /// A language catalog may carry an empty name for an untranslated entry, which must fall
    /// through to the next source instead of producing a blank bond participant.
    pub fn support_char_name<'a>(&'a self, canonical_id: &'a str) -> Cow<'a, str> {
        if let Some(archived) = self.archived()
            && let Ok(idx) = archived
                .support_chars
                .binary_search_by_key(&canonical_id, |pair| pair.0.as_str())
        {
            let name = archived.support_chars[idx].1.as_str();
            if !name.is_empty() {
                return Cow::Borrowed(name);
            }
        }
        if let Some(unit) = self
            .support_char_pid(canonical_id)
            .and_then(|pid_hash| self.unit_info(pid_hash))
            && !unit.name.is_empty()
        {
            return Cow::Borrowed(unit.name);
        }
        Cow::Borrowed(canonical_id)
    }

    /// Support pair character IDs lookup by 32-bit constant support pair hash.
    pub fn support_pair_chars(&self, pair_hash: u32) -> Option<(&str, &str)> {
        let archived = self.archived_common()?;
        let idx = archived
            .support_point_characters
            .binary_search_by_key(&pair_hash, |entry| entry.0.to_native())
            .ok()?;
        let entry = &archived.support_point_characters[idx];
        Some((entry.1.as_str(), entry.2.as_str()))
    }

    /// Localized support pair character names lookup by 32-bit support pair hash.
    pub fn support_pair_chars_localized(
        &self,
        pair_hash: u32,
    ) -> Option<(Cow<'_, str>, Cow<'_, str>)> {
        let (a, b) = self.support_pair_chars(pair_hash)?;
        Some((self.support_char_name(a), self.support_char_name(b)))
    }

    /// Access all predefined support relationship pairs.
    pub fn support_pairs(&self) -> &[SupportPairInfo] {
        &self.support_pairs
    }

    /// Access all known 32-bit support point pair hashes.
    pub fn support_point_hashes(&self) -> &HashSet<u32> {
        &self.support_point_hashes
    }

    /// Named playable characters of the game, sorted by localized name for a picker.
    ///
    /// Supports are only authored for the playable cast, and `common.rkyv` stores the
    /// language-free canonical id → PID hash mapping for them. Deriving the picker from that
    /// mapping keeps it to real characters instead of every raw identifier in the catalog
    /// (which also carries monsters, battle-only ids, and untranslated placeholders).
    ///
    /// The list is empty when the language-free support map is unavailable: the catalog carries no
    /// other proof that a unit id belongs to the playable cast, and offering every named unit
    /// would present monsters and battle-only ids as characters.
    /// Entity-backed catalogs also require a matching native unit definition; that definition
    /// alone does not establish playability without the support mapping.
    pub fn character_choices(&self) -> Vec<UnitChoice> {
        let mut by_hash: HashMap<u32, UnitChoice> = HashMap::new();
        for (canonical_id, hash) in &self.support_char_pids {
            let definition = self.entity_definition(CatalogEntityKind::Unit, *hash);
            if self.versioned && definition.is_none() {
                continue;
            }
            let name = self.support_char_name(canonical_id).into_owned();
            if name.is_empty() {
                continue;
            }
            by_hash.entry(*hash).or_insert_with(|| UnitChoice {
                hash: *hash,
                pid: definition.map_or_else(
                    || canonical_id.clone(),
                    |entity| entity.id.as_str().to_owned(),
                ),
                name,
                kind: "char".to_string(),
            });
        }
        let mut choices: Vec<UnitChoice> = by_hash.into_values().collect();
        choices.sort_by(|a, b| a.name.cmp(&b.name).then(a.hash.cmp(&b.hash)));
        choices
    }

    /// Selectable class identities the active language catalog carries, sorted by name.
    ///
    /// Entity-backed archives offer the validated native job definitions, including ASCII IDs
    /// and untranslated names. Headerless legacy data retains its historical heuristic:
    /// the class table also stores message keys (`MJID_*`), derived Latin canonical
    /// aliases (`JID_Hunter`), generic monster variants (`JID_*_H_*`), placeholder entries, and
    /// untranslated or description-carrying rows. Save records hash the game's *native*
    /// identifier — every class observed in a shipped save uses a Japanese-named row such as
    /// `JID_猟兵`, whose hash differs from the derived `JID_Hunter` alias — so the picker keeps
    /// only native identifiers. That also makes the offered hash set independent of the active
    /// language, instead of depending on which display names a translation happens to collide.
    pub fn class_choices(&self) -> Vec<JobChoice> {
        let Some(archived) = self.archived() else {
            return Vec::new();
        };
        let mut by_hash: HashMap<u32, JobChoice> = HashMap::new();
        for job in archived.jobs.iter() {
            let jid = job.jid.as_str();
            let name = job.name.as_str();
            let selectable = self.versioned
                || (jid.starts_with("JID_")
                    && !jid.contains("_H_")
                    && !jid.is_ascii()
                    && jid != "JID_無職"
                    && name != jid
                    && !name.contains('\n'));
            if !selectable {
                continue;
            }
            let display = if name.is_empty() { jid } else { name };
            let choice = JobChoice {
                hash: job.hash.to_native(),
                jid: jid.to_owned(),
                name: display.to_owned(),
                kind: job.kind.as_str().to_owned(),
            };
            by_hash.entry(choice.hash).or_insert(choice);
        }
        let mut choices: Vec<JobChoice> = by_hash.into_values().collect();
        choices.sort_by(|a, b| a.name.cmp(&b.name).then(a.hash.cmp(&b.hash)));
        choices
    }

    /// Access all registered item hashes.
    pub fn known_item_ids(&self) -> &HashSet<u32> {
        &self.known_item_hashes
    }

    /// Access all registered skill / combat art hashes.
    pub fn known_skill_ids(&self) -> &HashSet<u32> {
        &self.known_skill_ids
    }

    /// Item identities backed by validated source records in the active catalog.
    pub fn selectable_item_ids(&self) -> &HashSet<u32> {
        &self.selectable_item_ids
    }

    /// Skill identities backed by validated source records in the active catalog.
    pub fn selectable_skill_ids(&self) -> &HashSet<u32> {
        &self.selectable_skill_ids
    }

    /// Whether the active catalog carries validated entity provenance instead of legacy display data.
    pub fn has_verified_entities(&self) -> bool {
        self.versioned
    }

    /// Source-layout profile fingerprint shared by the extracted language catalogs.
    pub fn source_profile_sha256(&self) -> Option<&str> {
        self.archived_versioned()
            .map(|archive| archive.profile_sha256.as_str())
    }

    /// Native definition keys in their stable, language-independent order.
    pub fn entity_keys(&self) -> impl Iterator<Item = (CatalogEntityKind, u32)> + '_ {
        self.archived_versioned().into_iter().flat_map(|archive| {
            archive.entities.iter().map(|entity| {
                (
                    CatalogEntityKind::from_archived(&entity.kind),
                    entity.hash.to_native(),
                )
            })
        })
    }

    /// Returns an item's explicitly assigned text roles, preserving source message bytes.
    pub fn item_texts(&self, item_hash: u32) -> Vec<CatalogTextRef<'_>> {
        self.entity_texts(CatalogEntityKind::Item, item_hash)
    }

    /// Returns a skill's explicitly assigned text roles, preserving source message bytes.
    pub fn skill_texts(&self, skill_hash: u32) -> Vec<CatalogTextRef<'_>> {
        self.entity_texts(CatalogEntityKind::Skill, skill_hash)
    }

    /// Distinguishes an unmapped item from an explicit classification as `Other`.
    pub fn item_classification(&self, item_hash: u32) -> Option<CatalogClassificationRef> {
        let entity = self.entity_definition(CatalogEntityKind::Item, item_hash)?;
        match &entity.classification {
            ArchivedCatalogClassification::Unmapped => Some(CatalogClassificationRef::Unmapped),
            ArchivedCatalogClassification::Mapped(category) => category
                .as_str()
                .parse()
                .ok()
                .map(CatalogClassificationRef::Mapped),
        }
    }

    /// Borrows every contributing source row retained for one native definition.
    pub fn entity_sources(
        &self,
        kind: CatalogEntityKind,
        hash: u32,
    ) -> Vec<CatalogEntitySourceRef<'_>> {
        self.entity_definition(kind, hash)
            .map_or_else(Vec::new, |entity| {
                entity
                    .sources
                    .iter()
                    .map(CatalogEntitySourceRef::from)
                    .collect()
            })
    }

    fn entity_definition(
        &self,
        kind: CatalogEntityKind,
        hash: u32,
    ) -> Option<&ArchivedCatalogEntity> {
        let archive = self.archived_versioned()?;
        let index = archive
            .entities
            .binary_search_by_key(&(kind, hash), |entity| {
                (
                    CatalogEntityKind::from_archived(&entity.kind),
                    entity.hash.to_native(),
                )
            })
            .ok()?;
        Some(&archive.entities[index])
    }

    /// Borrows every assigned text role and resolution state for one native entity.
    pub fn entity_texts(&self, kind: CatalogEntityKind, hash: u32) -> Vec<CatalogTextRef<'_>> {
        self.entity_definition(kind, hash)
            .map_or_else(Vec::new, |entity| {
                entity.texts.iter().map(CatalogTextRef::from).collect()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::capabilities::CatalogCapabilityReason;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEST_DIR: AtomicU64 = AtomicU64::new(0);

    fn workspace_data_dir() -> PathBuf {
        std::env::var_os("FEFW_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data"))
    }

    struct TestDataDir(PathBuf);

    impl TestDataDir {
        fn new(test_name: &str) -> Self {
            let id = NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "fefw_assets_{test_name}_{}_{id}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(path.join("en")).expect("create language directory");
            fs::create_dir_all(path.join("common")).expect("create common directory");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDataDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn language_archive(name: &str, hash: u32, support_chars: Vec<(String, String)>) -> Vec<u8> {
        let mut archive = LanguageCatalogArchive {
            lang: "en".to_string(),
            units: vec![UnitDisplayInfo {
                hash,
                pid: "PID_TEST".to_string(),
                name: name.to_string(),
                kind: "char".to_string(),
            }],
            jobs: vec![],
            items: vec![],
            skills: vec![],
            flags: vec![],
            support_chars,
        };
        archive.sort_indices();
        rkyv::to_bytes::<rkyv::rancor::Error>(&archive)
            .expect("serialize language archive")
            .to_vec()
    }

    fn common_archive(hashes: &[u32]) -> Vec<u8> {
        let mut archive = CommonCatalogArchive {
            format_version: COMMON_CATALOG_FORMAT_VERSION,
            support_pairs: vec![],
            support_point_characters: hashes
                .iter()
                .map(|&hash| (hash, "Adebayor".to_string(), "Sirocco".to_string()))
                .collect(),
            support_char_pids: vec![],
        };
        archive.sort_indices();
        rkyv::to_bytes::<rkyv::rancor::Error>(&archive)
            .expect("serialize common archive")
            .to_vec()
    }

    #[test]
    fn test_catalog_resolver_loading() {
        let mut resolver = CatalogResolver::new();
        let res = resolver.load_language(workspace_data_dir(), "en");
        assert!(
            res.is_ok(),
            "Failed to load en data from the crate archive: {:?}",
            res.err()
        );

        let adebayor_hash = resolver
            .entity_keys()
            .filter(|(kind, _)| *kind == CatalogEntityKind::Unit)
            .find(|(_, hash)| {
                resolver
                    .unit_info(*hash)
                    .is_some_and(|u| u.name == "Adebayor")
            })
            .map_or(0x9515_5A80, |(_, hash)| hash);
        let unit_name = resolver.unit_name(adebayor_hash);
        assert_eq!(unit_name.as_ref(), "Adebayor");

        // Iron Sword 0xCAC4F645
        let item_name = resolver.item_name(0xCAC4F645);
        assert_eq!(item_name.as_ref(), "Iron Sword");
        let en_fingerprint = resolver.catalog_capabilities().fingerprint();

        // Now switch to ja
        let ja_res = resolver.load_language(workspace_data_dir(), "ja");
        assert!(ja_res.is_ok());

        let ja_item = resolver.item_name(0xCAC4F645);
        assert_eq!(ja_item.as_ref(), "鉄の剣");
        assert_eq!(
            resolver.catalog_capabilities().fingerprint(),
            en_fingerprint,
            "shipped language catalogs must expose the same language-free rule fingerprint"
        );
    }

    #[test]
    fn test_catalog_capabilities_are_language_independent_and_read_only() {
        let temp_dir = TestDataDir::new("rkyv_capabilities");
        fs::create_dir_all(temp_dir.path().join("ja")).expect("create ja directory");

        fn write_archive(root: &Path, lang: &str, name: &str) {
            let mut archive = LanguageCatalogArchive {
                lang: lang.to_string(),
                units: vec![],
                jobs: vec![],
                items: vec![ItemDisplayInfo {
                    hash: 0x1000_0001,
                    name: name.to_string(),
                    kind: "Consumable".to_string(),
                }],
                skills: vec![SkillDisplayInfo {
                    hash: 0x2000_0001,
                    sid: "SID_TEST".to_string(),
                    name: name.to_string(),
                }],
                flags: vec![],
                support_chars: vec![],
            };
            archive.sort_indices();
            let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&archive)
                .expect("serialize capability archive");
            fs::write(root.join(lang).join("catalog.rkyv"), bytes)
                .expect("write capability archive");
        }

        write_archive(temp_dir.path(), "en", "Potion");
        write_archive(temp_dir.path(), "ja", "傷薬");

        let mut resolver = CatalogResolver::new();
        resolver.load_language(temp_dir.path(), "en").unwrap();
        let en_fingerprint = resolver.catalog_capabilities().fingerprint();
        let capability = resolver
            .item_capability(0x1000_0001)
            .expect("catalog items remain searchable without holdings");
        assert_eq!(resolver.item_name(0x1000_0001).as_ref(), "Potion");
        assert!(matches!(
            capability.stackability,
            CatalogStackability::Unknown(CatalogCapabilityReason::RuleMetadataUnavailable)
        ));
        assert!(!capability.allows_write());

        resolver.load_language(temp_dir.path(), "ja").unwrap();
        assert_eq!(
            resolver.catalog_capabilities().fingerprint(),
            en_fingerprint,
            "switching language must not change the language-free rule fingerprint"
        );
        assert_eq!(resolver.item_name(0x1000_0001).as_ref(), "傷薬");
        assert!(
            !resolver
                .item_capability(0x1000_0001)
                .expect("item remains known")
                .allows_write()
        );
        assert!(matches!(
            resolver.item_stackability(0xDEAD_BEEF),
            CatalogStackability::Unknown(CatalogCapabilityReason::UnknownItem)
        ));
    }

    #[test]
    fn test_catalog_rkyv_zero_copy_loading() {
        let temp_dir = TestDataDir::new("rkyv_zero_copy");
        let en_dir = temp_dir.path().join("en");
        let common_dir = temp_dir.path().join("common");

        let mut archive = LanguageCatalogArchive {
            lang: "en".to_string(),
            units: vec![UnitDisplayInfo {
                hash: 0x95155A80,
                pid: "PID_ADEBAYOR".to_string(),
                name: "Adebayor".to_string(),
                kind: "char".to_string(),
            }],
            jobs: vec![],
            items: vec![ItemDisplayInfo {
                hash: 0xCAC4F645,
                name: "Iron Sword".to_string(),
                kind: "Sword".to_string(),
            }],
            skills: vec![],
            flags: vec![],
            support_chars: vec![],
        };
        archive.sort_indices();

        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&archive).unwrap();
        fs::write(en_dir.join("catalog.rkyv"), bytes).unwrap();

        let mut common_archive = CommonCatalogArchive {
            format_version: COMMON_CATALOG_FORMAT_VERSION,
            support_pairs: vec![SupportPairArchiveEntry {
                a: "Adebayor".to_string(),
                b: "Sirocco".to_string(),
                max: "A".to_string(),
                flags: vec![("A".to_string(), 12345)],
            }],
            support_point_characters: vec![(
                0x11223344,
                "Adebayor".to_string(),
                "Sirocco".to_string(),
            )],
            support_char_pids: vec![
                ("Adebayor".to_string(), 0x95155A80),
                ("Sirocco".to_string(), 0x9999_8888),
            ],
        };
        common_archive.sort_indices();
        let common_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&common_archive).unwrap();
        fs::write(common_dir.join("common.rkyv"), common_bytes).unwrap();

        // Load into CatalogResolver
        let mut resolver = CatalogResolver::new();
        resolver.load_language(temp_dir.path(), "en").unwrap();
        assert!(
            resolver.is_rkyv_backed(),
            "Expected resolver to load from rkyv binary archive"
        );

        // Verify zero-copy query results
        assert_eq!(resolver.unit_name(0x95155A80).as_ref(), "Adebayor");
        assert_eq!(resolver.item_name(0xCAC4F645).as_ref(), "Iron Sword");
        assert_eq!(
            resolver.unit_name(0x12345678).as_ref(),
            "Unknown Unit 0x12345678"
        );

        // Verify common zero-copy queries
        assert_eq!(
            resolver.support_pair_chars(0x11223344),
            Some(("Adebayor", "Sirocco"))
        );
        assert!(resolver.support_point_hashes().contains(&0x11223344));
        assert_eq!(resolver.support_pairs().len(), 1);

        // A support participant named through its language-free PID hash resolves to the
        // active language's unit name instead of the canonical English identifier.
        assert_eq!(resolver.support_char_pid("Adebayor"), Some(0x95155A80));
        assert_eq!(resolver.support_char_name("Adebayor").as_ref(), "Adebayor");
        // An id with no PID mapping and no catalog entry stays the canonical id.
        assert_eq!(resolver.support_char_pid("Sirocco"), Some(0x9999_8888));
        assert_eq!(resolver.support_char_name("Sirocco").as_ref(), "Sirocco");
        assert_eq!(
            resolver.support_char_name("Unmapped").as_ref(),
            "Unmapped",
            "an unknown support id keeps its canonical form"
        );
    }

    /// A picker must receive real catalog identities: named entries only, with playable
    /// characters separated from enemies/NPCs, and classes listed from the same language
    /// catalog. Fixture rows carry unique hashes because `load_language` now rejects
    /// archives whose lookup keys are not strictly ascending.
    #[test]
    fn catalog_choice_lists_expose_real_identities() {
        let temp_dir =
            std::env::temp_dir().join(format!("fefw_rkyv_choices_{}", std::process::id()));
        let en_dir = temp_dir.join("en");
        fs::create_dir_all(&en_dir).unwrap();

        let mut archive = LanguageCatalogArchive {
            lang: "en".to_string(),
            units: vec![
                UnitDisplayInfo {
                    hash: 0x2000_0002,
                    pid: "PID_B".to_string(),
                    name: "Byleth".to_string(),
                    kind: "char".to_string(),
                },
                UnitDisplayInfo {
                    hash: 0x2000_0001,
                    pid: "PID_A".to_string(),
                    name: "Adebayor".to_string(),
                    kind: "char".to_string(),
                },
                UnitDisplayInfo {
                    hash: 0x2000_0003,
                    pid: "PID_E".to_string(),
                    name: "Bandit".to_string(),
                    kind: "enemy".to_string(),
                },
                UnitDisplayInfo {
                    hash: 0x2000_0004,
                    pid: "PID_N".to_string(),
                    name: String::new(),
                    kind: "npc".to_string(),
                },
                // A named character without a support entry is not part of the playable
                // cast and must not leak into the picker.
                UnitDisplayInfo {
                    hash: 0x2000_0005,
                    pid: "PID_S".to_string(),
                    name: "Sirocco".to_string(),
                    kind: "char".to_string(),
                },
            ],
            jobs: vec![
                JobDisplayInfo {
                    hash: 0x3000_0002,
                    jid: "JID_兵士".to_string(),
                    name: "Soldier".to_string(),
                    kind: "basic".to_string(),
                },
                JobDisplayInfo {
                    hash: 0x3000_0001,
                    jid: "JID_貴族".to_string(),
                    name: "Noble".to_string(),
                    kind: "basic".to_string(),
                },
                // Generic monster class with a description instead of a name, a placeholder
                // class, and an untranslated raw id.
                JobDisplayInfo {
                    hash: 0x3000_0003,
                    jid: "JID_H_VATES".to_string(),
                    name: "A magic user who deals\nhigh damage.".to_string(),
                    kind: "basic".to_string(),
                },
                JobDisplayInfo {
                    hash: 0x3000_0004,
                    jid: "JID_None".to_string(),
                    name: "None".to_string(),
                    kind: "basic".to_string(),
                },
                JobDisplayInfo {
                    hash: 0x3000_0005,
                    jid: "JID_RAW".to_string(),
                    name: "JID_RAW".to_string(),
                    kind: "basic".to_string(),
                },
                // A display name carried by both the game's native identifier and a derived
                // canonical alias: only the native row may be offered, because saves hash
                // native ids.
                JobDisplayInfo {
                    hash: 0x3000_0006,
                    jid: "JID_猟兵".to_string(),
                    name: "Hunter".to_string(),
                    kind: "basic".to_string(),
                },
                JobDisplayInfo {
                    hash: 0x3000_0007,
                    jid: "JID_HUNTER".to_string(),
                    name: "Hunter".to_string(),
                    kind: "basic".to_string(),
                },
            ],
            items: vec![],
            skills: vec![],
            flags: vec![],
            support_chars: vec![],
        };
        archive.sort_indices();
        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&archive).unwrap();
        fs::write(en_dir.join("catalog.rkyv"), bytes).unwrap();

        let mut common_archive = CommonCatalogArchive {
            format_version: COMMON_CATALOG_FORMAT_VERSION,
            support_pairs: vec![],
            support_point_characters: vec![],
            support_char_pids: vec![
                ("Adebayor".to_string(), 0x2000_0001),
                ("Byleth".to_string(), 0x2000_0002),
            ],
        };
        common_archive.sort_indices();
        let common_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&common_archive).unwrap();
        fs::create_dir_all(temp_dir.join("common")).unwrap();
        fs::write(temp_dir.join("common").join("common.rkyv"), common_bytes).unwrap();

        let mut resolver = CatalogResolver::new();
        resolver.load_language(&temp_dir, "en").unwrap();

        // The character picker is the playable cast from the support map, not every raw unit id:
        // enemies, blank names, and support-less characters are absent. Duplicate hashes cannot
        // appear here because the loader rejects non-strict archives.
        let characters = resolver.character_choices();
        let names: Vec<&str> = characters
            .iter()
            .map(|choice| choice.name.as_str())
            .collect();
        assert_eq!(names, ["Adebayor", "Byleth"]);
        assert!(characters.iter().all(|choice| choice.kind == "char"));
        // Each offered hash resolves back through the normal lookup, so the label and the
        // identity the record receives cannot disagree.
        for choice in &characters {
            assert_eq!(resolver.unit_name(choice.hash), choice.name);
        }

        // Classes are listed from the same catalog, sorted the same way, and only the native
        // identifier is offered; the derived Latin alias has no save-format meaning.
        let classes = resolver.class_choices();
        let names: Vec<&str> = classes.iter().map(|choice| choice.name.as_str()).collect();
        assert_eq!(names, ["Hunter", "Noble", "Soldier"]);
        assert_eq!(classes[1].hash, 0x3000_0001);
        assert_eq!(resolver.job_name(classes[1].hash), "Noble");
        assert_eq!(classes[1].jid, "JID_貴族");
        let hunter = classes
            .iter()
            .find(|choice| choice.name == "Hunter")
            .unwrap();
        assert_eq!(hunter.jid, "JID_猟兵");
        assert_eq!(hunter.hash, 0x3000_0006);
        // The listing names the hash a record would receive.
        assert_eq!(resolver.job_name(hunter.hash), "Hunter");

        let _ = fs::remove_dir_all(&temp_dir);
    }

    /// The tracked catalogs must offer a non-empty character picker in every shipped language,
    /// because the new-record flow only writes real catalog identities.
    #[test]
    fn shipped_catalogs_offer_character_and_class_choices() {
        let data_dir = CatalogResolver::find_data_dir()
            .expect("the tracked catalog data directory must be discoverable");
        for lang in ["en", "zh", "ja"] {
            let mut resolver = CatalogResolver::new();
            resolver.load_language(&data_dir, lang).unwrap();
            let characters = resolver.character_choices();
            assert!(
                characters.len() >= 60,
                "{lang} offers too few named characters: {}",
                characters.len()
            );
            assert!(
                characters
                    .iter()
                    .any(|choice| choice.name.chars().count() > 1),
                "{lang} character names are blank"
            );
            let classes = resolver.class_choices();
            assert!(
                classes.len() >= 80,
                "{lang} offers too few native classes: {}",
                classes.len()
            );
            for choice in &classes {
                assert!(choice.jid.starts_with("JID_"), "{lang}: {}", choice.jid);
                assert!(
                    !choice.jid.is_ascii(),
                    "{lang} offered a derived Latin class alias: {}",
                    choice.jid
                );
                if !resolver.has_verified_entities() {
                    assert_ne!(choice.name, choice.jid, "{lang} kept a raw class id");
                }
                assert!(!choice.name.contains('\n'), "{lang} kept a description");
            }
            let translated_classes = classes
                .iter()
                .filter(|choice| choice.name != choice.jid)
                .count();
            assert!(
                translated_classes >= 80,
                "{lang} offers too few translated classes: {translated_classes}"
            );
            // Identity is the hash: display names may repeat, but every offered class must
            // be a distinct native identity (same-name entries are kept separately).
            let mut unique_hashes: Vec<u32> = classes.iter().map(|choice| choice.hash).collect();
            unique_hashes.sort_unstable();
            unique_hashes.dedup();
            assert_eq!(
                unique_hashes.len(),
                classes.len(),
                "{lang} lists one class hash twice"
            );
            // Save records hash the game's native class identifier; the picker must offer that
            // row instead of a derived English alias with the same display name.
            assert!(
                classes.iter().any(|choice| choice.jid == "JID_猟兵"),
                "{lang} is missing the native Hunter class"
            );
            assert!(
                !classes.iter().any(|choice| choice.jid == "JID_Hunter"),
                "{lang} offers a derived English alias as a class"
            );
            for choice in characters.iter().take(5) {
                assert!(
                    !choice.pid.is_empty(),
                    "{lang} lost the canonical pid of {}",
                    choice.name
                );
            }
        }

        // The offered class hashes are a save-format identity, not a localized name, so every
        // shipped language must expose exactly the same set; a load failure fails the test.
        let shipped = ["en", "zh", "zh-TW", "ja", "de", "fr", "es", "it", "ko"];
        let mut hash_sets: Vec<(String, Vec<u32>)> = Vec::new();
        for lang in shipped {
            let mut resolver = CatalogResolver::new();
            resolver
                .load_language(&data_dir, lang)
                .unwrap_or_else(|error| {
                    panic!("shipped language {lang} failed to load: {error:?}")
                });
            let mut hashes: Vec<u32> = resolver.class_choices().iter().map(|c| c.hash).collect();
            hashes.sort_unstable();
            hash_sets.push((lang.to_string(), hashes));
        }
        let reference = hash_sets[0].1.clone();
        for (lang, set) in &hash_sets {
            assert_eq!(set, &reference, "class choice hashes differ in {lang}");
        }
    }

    /// Without the language-free support topology there is no proof a named unit belongs to
    /// the playable cast, so the picker must stay empty instead of exposing monsters.
    #[test]
    fn character_choices_require_the_support_topology() {
        let temp_dir =
            std::env::temp_dir().join(format!("fefw_rkyv_no_common_{}", std::process::id()));
        let en_dir = temp_dir.join("en");
        fs::create_dir_all(&en_dir).unwrap();
        let mut archive = LanguageCatalogArchive {
            lang: "en".to_string(),
            units: vec![UnitDisplayInfo {
                hash: 0x2000_0001,
                pid: "PID_A".to_string(),
                name: "Adebayor".to_string(),
                kind: "char".to_string(),
            }],
            jobs: vec![],
            items: vec![],
            skills: vec![],
            flags: vec![],
            support_chars: vec![],
        };
        archive.sort_indices();
        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&archive).unwrap();
        fs::write(en_dir.join("catalog.rkyv"), bytes).unwrap();

        let mut resolver = CatalogResolver::new();
        resolver.load_language(&temp_dir, "en").unwrap();
        assert!(
            resolver.character_choices().is_empty(),
            "a catalog without the support map must not invent a playable cast"
        );
        let _ = fs::remove_dir_all(&temp_dir);
    }

    /// The tracked archives must name every support bond participant without blanks.
    ///
    /// Support ids are language-free canonical English identifiers, so a bare lookup shows
    /// English names in a translated interface. Each id must resolve to a name from the active
    /// language catalog, and a catalog that leaves a name empty must fall back to the canonical
    /// id rather than render a blank participant.
    #[test]
    fn shipped_support_bond_names_follow_the_active_language() {
        let data_dir = CatalogResolver::find_data_dir()
            .expect("the tracked catalog data directory must be discoverable");

        // Fully translated catalogs must show translated names, not canonical English ids.
        for (lang, expected) in [("zh", "嘉丝敏"), ("ja", "ジャスミン")] {
            let mut resolver = CatalogResolver::new();
            resolver.load_language(&data_dir, lang).unwrap();
            assert_eq!(
                resolver.support_char_name("Jasmine").as_ref(),
                expected,
                "{lang} must name the participant from its own catalog"
            );
            let mut checked = 0;
            for hash in resolver.support_point_hashes() {
                let Some((a, b)) = resolver.support_pair_chars(*hash) else {
                    continue;
                };
                for id in [&a.to_string(), &b.to_string()] {
                    let name = resolver.support_char_name(id).into_owned();
                    assert!(
                        !name.is_empty(),
                        "{lang} left {id} blank in bond {hash:08X}"
                    );
                    assert_ne!(
                        name, *id,
                        "{lang} left support participant {id} untranslated in bond {hash:08X}"
                    );
                    checked += 1;
                }
            }
            assert!(checked > 0, "{lang} has no support point topology to check");
        }

        // A catalog with untranslated unit names (the shipped `es`/`it` archives) must keep the
        // canonical id, never an empty string, so a bond row never renders as " & ".
        for lang in ["es", "it"] {
            let mut resolver = CatalogResolver::new();
            resolver.load_language(&data_dir, lang).unwrap();
            for hash in resolver.support_point_hashes() {
                let Some((a, b)) = resolver.support_pair_chars(*hash) else {
                    continue;
                };
                for id in [a, b] {
                    let name = resolver.support_char_name(id);
                    assert!(
                        !name.is_empty(),
                        "{lang} rendered an empty participant for {id} in bond {hash:08X}"
                    );
                }
            }
        }
    }

    #[test]
    fn test_catalog_resolver_rejects_invalid_rkyv() {
        let temp_dir = TestDataDir::new("rkyv_invalid");
        let en_dir = temp_dir.path().join("en");
        fs::write(en_dir.join("catalog.rkyv"), b"not a valid archive").unwrap();

        let mut resolver = CatalogResolver::new();
        assert!(resolver.load_language(temp_dir.path(), "en").is_err());
        assert!(!resolver.is_rkyv_backed());
    }

    #[test]
    fn test_catalog_resolver_rejects_unsorted_language_archive() {
        let temp_dir = TestDataDir::new("rkyv_unsorted_language");
        let mut archive = LanguageCatalogArchive {
            lang: "en".to_string(),
            units: vec![
                UnitDisplayInfo {
                    hash: 20,
                    pid: "PID_B".to_string(),
                    name: "B".to_string(),
                    kind: "char".to_string(),
                },
                UnitDisplayInfo {
                    hash: 10,
                    pid: "PID_A".to_string(),
                    name: "A".to_string(),
                    kind: "char".to_string(),
                },
            ],
            jobs: vec![],
            items: vec![],
            skills: vec![],
            flags: vec![],
            support_chars: vec![
                ("b".to_string(), "B".to_string()),
                ("a".to_string(), "A".to_string()),
            ],
        };
        archive.units.sort_by_key(|unit| unit.hash);
        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&archive)
            .expect("serialize unsorted language archive");
        fs::write(temp_dir.path().join("en/catalog.rkyv"), bytes)
            .expect("write unsorted language archive");

        let error = CatalogResolver::new()
            .load_language(temp_dir.path(), "en")
            .expect_err("unsorted support_chars must be rejected");
        assert!(
            matches!(&error, AssetError::Corrupted(message) if message.contains("support_chars")),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn test_catalog_resolver_rejects_unsorted_common_archive() {
        let temp_dir = TestDataDir::new("rkyv_unsorted_common");
        let archive = CommonCatalogArchive {
            format_version: COMMON_CATALOG_FORMAT_VERSION,
            support_pairs: vec![],
            support_point_characters: vec![
                (20, "B".to_string(), "D".to_string()),
                (10, "A".to_string(), "C".to_string()),
            ],
            support_char_pids: vec![],
        };
        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&archive)
            .expect("serialize unsorted common archive");
        fs::write(temp_dir.path().join("common/common.rkyv"), bytes)
            .expect("write unsorted common archive");

        let error = CatalogResolver::new()
            .load_common(temp_dir.path().join("common"))
            .expect_err("unsorted support_point_characters must be rejected");
        assert!(
            matches!(&error, AssetError::Corrupted(message) if message.contains("support_point_characters")),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn test_catalog_resolver_rejects_duplicate_support_chars() {
        let temp_dir = TestDataDir::new("rkyv_duplicate_support_chars");
        fs::write(
            temp_dir.path().join("en/catalog.rkyv"),
            language_archive(
                "Adebayor",
                0x95155A80,
                vec![
                    ("Adebayor".to_string(), "Ade".to_string()),
                    ("Adebayor".to_string(), "Adebayor".to_string()),
                ],
            ),
        )
        .expect("write duplicate support_chars archive");

        let error = CatalogResolver::new()
            .load_language(temp_dir.path(), "en")
            .expect_err("duplicate support_chars keys must be rejected");
        assert!(
            matches!(&error, AssetError::Corrupted(message) if message.contains("support_chars") && message.contains("duplicate")),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn test_catalog_resolver_rejects_duplicate_language_keys() {
        let temp_dir = TestDataDir::new("rkyv_duplicate_language");
        let archive = LanguageCatalogArchive {
            lang: "en".to_string(),
            units: vec![
                UnitDisplayInfo {
                    hash: 10,
                    pid: "PID_A".to_string(),
                    name: "A".to_string(),
                    kind: "char".to_string(),
                },
                UnitDisplayInfo {
                    hash: 10,
                    pid: "PID_B".to_string(),
                    name: "B".to_string(),
                    kind: "char".to_string(),
                },
            ],
            jobs: vec![],
            items: vec![],
            skills: vec![],
            flags: vec![],
            support_chars: vec![
                ("a".to_string(), "A".to_string()),
                ("a".to_string(), "B".to_string()),
            ],
        };
        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&archive)
            .expect("serialize duplicate-key language archive");
        fs::write(temp_dir.path().join("en/catalog.rkyv"), bytes)
            .expect("write duplicate-key language archive");

        let error = CatalogResolver::new()
            .load_language(temp_dir.path(), "en")
            .expect_err("duplicate language keys must be rejected");
        assert!(
            matches!(&error, AssetError::Corrupted(message) if message.contains("units") && message.contains("duplicate")),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn test_catalog_resolver_rejects_duplicate_common_keys() {
        let temp_dir = TestDataDir::new("rkyv_duplicate_common");
        fs::write(
            temp_dir.path().join("common/common.rkyv"),
            common_archive(&[0x11223344, 0x11223344]),
        )
        .expect("write duplicate-key common archive");

        let error = CatalogResolver::new()
            .load_common(temp_dir.path().join("common"))
            .expect_err("duplicate common keys must be rejected");
        assert!(
            matches!(&error, AssetError::Corrupted(message) if message.contains("support_point_characters") && message.contains("duplicate")),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn test_workspace_catalogs_satisfy_strict_sort_invariants() {
        let data_root = workspace_data_dir();
        for lang in ["en", "ja"] {
            CatalogResolver::new()
                .load_language(&data_root, lang)
                .expect("workspace language archive should satisfy strict validation");
        }
        CatalogResolver::new()
            .load_common(data_root.join("common"))
            .expect("workspace common archive should satisfy strict validation");
    }

    #[test]
    fn test_failed_language_reload_preserves_previous_catalog() {
        let temp_dir = TestDataDir::new("failed_reload");
        fs::write(
            temp_dir.path().join("common/common.rkyv"),
            common_archive(&[0x11223344]),
        )
        .expect("write common archive");
        fs::write(
            temp_dir.path().join("en/catalog.rkyv"),
            language_archive(
                "Adebayor",
                0x95155A80,
                vec![("Adebayor".to_string(), "Ade".to_string())],
            ),
        )
        .expect("write initial language archive");

        let mut resolver = CatalogResolver::new();
        resolver
            .load_language(temp_dir.path(), "en")
            .expect("load initial language");
        fs::write(
            temp_dir.path().join("en/catalog.rkyv"),
            b"not a valid archive",
        )
        .expect("write corrupted language archive");

        assert!(resolver.load_language(temp_dir.path(), "en").is_err());
        assert_eq!(resolver.active_language(), "en");
        assert_eq!(resolver.unit_name(0x95155A80).as_ref(), "Adebayor");
        assert_eq!(resolver.support_char_name("Adebayor").as_ref(), "Ade");
        assert_eq!(
            resolver.support_pair_chars(0x11223344),
            Some(("Adebayor", "Sirocco"))
        );
    }

    #[test]
    fn test_failed_common_reload_preserves_previous_topology() {
        let temp_dir = TestDataDir::new("failed_common_reload");
        let common_dir = temp_dir.path().join("common");
        fs::write(
            common_dir.join("common.rkyv"),
            common_archive(&[0x11223344]),
        )
        .expect("write initial common archive");

        let mut resolver = CatalogResolver::new();
        resolver
            .load_common(&common_dir)
            .expect("load initial common archive");
        fs::write(common_dir.join("common.rkyv"), b"not a valid archive")
            .expect("write corrupted common archive");

        assert!(resolver.load_common(&common_dir).is_err());
        assert_eq!(
            resolver.support_pair_chars(0x11223344),
            Some(("Adebayor", "Sirocco"))
        );
        assert!(resolver.support_point_hashes().contains(&0x11223344));
    }

    fn write_language_archive(root: &Path, dir: &str, lang: &str, hash: u32, name: &str) {
        let target = root.join(dir);
        fs::create_dir_all(&target).expect("create language directory");
        let mut archive = LanguageCatalogArchive {
            lang: lang.to_string(),
            units: vec![UnitDisplayInfo {
                hash,
                pid: "PID_TEST".to_string(),
                name: name.to_string(),
                kind: "char".to_string(),
            }],
            jobs: vec![],
            items: vec![],
            skills: vec![],
            flags: vec![],
            support_chars: vec![],
        };
        archive.sort_indices();
        let bytes =
            rkyv::to_bytes::<rkyv::rancor::Error>(&archive).expect("serialize language archive");
        fs::write(target.join("catalog.rkyv"), bytes).expect("write language archive");
    }

    #[test]
    fn test_load_language_rejects_mislaid_archive_language() {
        let temp_dir = TestDataDir::new("mislaid_archive_language");
        write_language_archive(temp_dir.path(), "en", "en", 0x1234, "English");
        // A structurally valid *English* archive placed in the `ja` directory.
        write_language_archive(temp_dir.path(), "ja", "en", 0x1234, "Mislaid");

        let mut resolver = CatalogResolver::new();
        resolver
            .load_language(temp_dir.path(), "en")
            .expect("load en");

        let error = resolver
            .load_language(temp_dir.path(), "ja")
            .expect_err("mislaid ja archive must be rejected");
        assert!(
            matches!(&error, AssetError::Corrupted(message)
                if message.contains("declares language 'en'") && message.contains("'ja'")),
            "unexpected error: {error:?}"
        );
        // Previous language, names, and active index are untouched.
        assert_eq!(resolver.active_language(), "en");
        assert_eq!(resolver.unit_name(0x1234).as_ref(), "English");
    }

    #[test]
    fn test_load_language_preserves_released_zh_tw_spelling() {
        let temp_dir = TestDataDir::new("zh_tw_component");
        write_language_archive(temp_dir.path(), "zh-TW", "zh-TW", 0x1234, "Probe");
        let mut resolver = CatalogResolver::new();
        resolver
            .load_language(temp_dir.path(), "zh-TW")
            .expect("zh-TW is a valid released language component");
        assert_eq!(resolver.active_language(), "zh-TW");
        assert_eq!(resolver.unit_name(0x1234).as_ref(), "Probe");
    }

    #[test]
    fn test_load_language_rejects_non_component_language_code() {
        let temp_dir = TestDataDir::new("invalid_language_code");
        let mut resolver = CatalogResolver::new();
        for bad in ["", "common", "../en", "a/b", "a\\b", "."] {
            assert!(
                resolver.load_language(temp_dir.path(), bad).is_err(),
                "language code {bad:?} must be rejected before path joining"
            );
        }
    }

    fn seed_root(root: &Path, name: &str, common_hash: Option<u32>) {
        write_language_archive(root, "en", "en", 0x1234, name);
        if let Some(hash) = common_hash {
            fs::write(root.join("common/common.rkyv"), common_archive(&[hash]))
                .expect("write common archive");
        }
    }

    #[test]
    fn test_cross_root_language_load_refreshes_common_topology() {
        let root_a = TestDataDir::new("cross_root_refresh_a");
        let root_b = TestDataDir::new("cross_root_refresh_b");
        seed_root(root_a.path(), "Alpha", Some(0xAAAA));
        seed_root(root_b.path(), "Beta", Some(0xBBBB));

        let mut resolver = CatalogResolver::new();
        resolver.load_language(root_a.path(), "en").expect("load A");
        assert!(resolver.support_point_hashes().contains(&0xAAAA));

        resolver.load_language(root_b.path(), "en").expect("load B");
        assert_eq!(resolver.unit_name(0x1234).as_ref(), "Beta");
        assert!(resolver.support_point_hashes().contains(&0xBBBB));
        assert!(
            !resolver.support_point_hashes().contains(&0xAAAA),
            "root A's topology must not survive a switch to root B"
        );
    }

    #[test]
    fn test_cross_root_without_common_clears_previous_topology() {
        let root_a = TestDataDir::new("cross_root_clear_a");
        let root_b = TestDataDir::new("cross_root_clear_b");
        seed_root(root_a.path(), "Alpha", Some(0xAAAA));
        seed_root(root_b.path(), "Beta", None);
        let _ = fs::remove_file(root_b.path().join("common/common.rkyv"));

        let mut resolver = CatalogResolver::new();
        resolver.load_language(root_a.path(), "en").expect("load A");
        assert!(resolver.support_point_hashes().contains(&0xAAAA));

        resolver.load_language(root_b.path(), "en").expect("load B");
        assert_eq!(resolver.unit_name(0x1234).as_ref(), "Beta");
        assert!(
            resolver.support_point_hashes().is_empty(),
            "missing common in B must clear A's topology"
        );
        assert_eq!(resolver.support_pair_chars(0xAAAA), None);
    }

    #[test]
    fn test_cross_root_language_failure_keeps_both_states() {
        let root_a = TestDataDir::new("cross_root_fail_a");
        let root_b = TestDataDir::new("cross_root_fail_b");
        seed_root(root_a.path(), "Alpha", Some(0xAAAA));
        seed_root(root_b.path(), "Beta", Some(0xBBBB));

        let mut resolver = CatalogResolver::new();
        resolver.load_language(root_a.path(), "en").expect("load A");
        fs::write(
            root_b.path().join("en/catalog.rkyv"),
            b"not a valid archive",
        )
        .expect("corrupt B language archive");

        assert!(resolver.load_language(root_b.path(), "en").is_err());
        assert_eq!(resolver.active_language(), "en");
        assert_eq!(resolver.unit_name(0x1234).as_ref(), "Alpha");
        assert!(resolver.support_point_hashes().contains(&0xAAAA));
        assert!(!resolver.support_point_hashes().contains(&0xBBBB));
    }

    fn write_jobs_archive(root: &Path, dir: &str, lang: &str, jobs: Vec<JobDisplayInfo>) {
        let target = root.join(dir);
        fs::create_dir_all(&target).expect("create directory");
        let mut archive = LanguageCatalogArchive {
            lang: lang.to_string(),
            units: vec![],
            jobs,
            items: vec![],
            skills: vec![],
            flags: vec![],
            support_chars: vec![],
        };
        archive.sort_indices();
        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&archive).expect("serialize");
        fs::write(target.join("catalog.rkyv"), bytes).expect("write archive");
    }

    #[test]
    fn test_class_choices_keep_missing_translations_and_same_name_identities() {
        let temp = TestDataDir::new("class_choice_identity");
        let jobs = vec![
            JobDisplayInfo {
                hash: 0x10,
                jid: "JID_猟兵".to_string(),
                name: String::new(),
                kind: "class".to_string(),
            },
            JobDisplayInfo {
                hash: 0x20,
                jid: "JID_双生甲".to_string(),
                name: "Twin".to_string(),
                kind: "class".to_string(),
            },
            JobDisplayInfo {
                hash: 0x21,
                jid: "JID_双生乙".to_string(),
                name: "Twin".to_string(),
                kind: "class".to_string(),
            },
            JobDisplayInfo {
                hash: 0x30,
                jid: "JID_無名".to_string(),
                name: "JID_無名".to_string(),
                kind: "class".to_string(),
            },
            JobDisplayInfo {
                hash: 0x40,
                jid: "JID_Hunter".to_string(),
                name: "Hunter".to_string(),
                kind: "class".to_string(),
            },
        ];
        write_jobs_archive(temp.path(), "en", "en", jobs);

        let mut resolver = CatalogResolver::new();
        resolver.load_language(temp.path(), "en").expect("load en");
        let choices = resolver.class_choices();
        let hashes: Vec<u32> = choices.iter().map(|c| c.hash).collect();

        assert!(
            hashes.contains(&0x10),
            "a class with an empty translation must stay selectable"
        );
        assert!(
            hashes.contains(&0x20) && hashes.contains(&0x21),
            "same display name but distinct hashes must both be kept"
        );
        assert!(
            !hashes.contains(&0x30),
            "name == jid placeholder rows must be excluded"
        );
        assert!(
            !hashes.contains(&0x40),
            "derived ASCII aliases must be excluded"
        );
        let blank = choices
            .iter()
            .find(|c| c.hash == 0x10)
            .expect("blank class");
        assert_eq!(
            blank.name, "JID_猟兵",
            "an untranslated class must display its native id"
        );
    }
}
