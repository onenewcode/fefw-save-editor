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

use super::model::*;
use crate::error::{AssetError, Result};

/// Catalog Resolver for game entity display metadata.
///
/// Supports on-demand loading of single-language dictionaries via zero-copy `rkyv` binary archives.
pub struct CatalogResolver {
    active_lang: String,
    /// Validated by `load_language`; never mutated after assignment.
    archive_bytes: Option<Vec<u8>>,
    /// Validated by `load_common`; never mutated after assignment.
    common_bytes: Option<Vec<u8>>,
    support_pairs: Vec<SupportPairInfo>,
    support_point_hashes: HashSet<u32>,
    known_item_hashes: HashSet<u32>,
}

impl std::fmt::Debug for CatalogResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CatalogResolver")
            .field("active_lang", &self.active_lang)
            .field("archive_bytes", &self.archive_bytes.as_ref().map(Vec::len))
            .field("common_bytes", &self.common_bytes.as_ref().map(Vec::len))
            .field("support_pairs", &self.support_pairs.len())
            .field("support_point_hashes", &self.support_point_hashes.len())
            .field("known_item_hashes", &self.known_item_hashes.len())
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
            common_bytes: None,
            support_pairs: Vec::new(),
            support_point_hashes: HashSet::new(),
            known_item_hashes: HashSet::new(),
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

    /// Helper to borrow the archived catalog if loaded from rkyv.
    fn archived(&self) -> Option<&ArchivedLanguageCatalogArchive> {
        let bytes = self.archive_bytes.as_deref()?;
        // SAFETY: `load_language` validates these bytes with `rkyv::access` before
        // storing them, and the private buffer is never mutated afterwards.
        Some(unsafe { rkyv::access_unchecked::<ArchivedLanguageCatalogArchive>(bytes) })
    }

    /// Helper to borrow the archived common topology if loaded from rkyv.
    fn archived_common(&self) -> Option<&ArchivedCommonCatalogArchive> {
        let bytes = self.common_bytes.as_deref()?;
        // SAFETY: `load_common` validates these bytes with `rkyv::access` before
        // storing them, and the private buffer is never mutated afterwards.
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
        let dir = Self::find_data_dir().ok_or_else(|| {
            AssetError::CatalogNotFound(
                "Unable to discover FEFW catalog data directory across platform standard paths. Set FEFW_DATA_DIR environment variable.".to_string(),
            )
        })?;
        self.load_language(dir, lang)
    }

    /// Load common language-free topology from `common.rkyv`.
    ///
    /// # Errors
    ///
    /// Returns an error when `common.rkyv` is missing, unreadable, or fails
    /// `rkyv` validation.
    pub fn load_common(&mut self, common_dir: impl AsRef<Path>) -> Result<()> {
        let p = common_dir.as_ref();
        let rkyv_path = p.join("common.rkyv");
        if !rkyv_path.exists() {
            return Err(AssetError::CatalogNotFound(format!(
                "Common binary archive 'common.rkyv' not found in {:?}",
                p
            )));
        }

        let bytes = fs::read(&rkyv_path)?;
        // Validate before storing; archived_common() uses access_unchecked afterwards.
        let archived = rkyv::access::<ArchivedCommonCatalogArchive, rkyv::rancor::Error>(&bytes)
            .map_err(|e| {
                AssetError::Corrupted(format!("Corrupted common.rkyv at {:?}: {e}", rkyv_path))
            })?;

        let mut support_point_hashes =
            HashSet::with_capacity(archived.support_point_characters.len());
        for entry in archived.support_point_characters.iter() {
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

        let pair_count = support_pairs.len();
        let point_count = support_point_hashes.len();

        self.common_bytes = Some(bytes);
        self.support_pairs = support_pairs;
        self.support_point_hashes = support_point_hashes;

        debug!(
            pairs = pair_count,
            point_pairs = point_count,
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
        let lang_dir = root.join(lang);
        let common_dir = root.join("common");

        if !lang_dir.exists() {
            return Err(AssetError::CatalogNotFound(format!(
                "Language directory '{}' does not exist at {:?}",
                lang, lang_dir
            )));
        }

        // Load common if not yet loaded
        if self.support_point_hashes.is_empty() && common_dir.exists() {
            self.load_common(&common_dir)?;
        }

        let rkyv_path = lang_dir.join("catalog.rkyv");
        if !rkyv_path.exists() {
            return Err(AssetError::CatalogNotFound(format!(
                "Zero-copy binary archive 'catalog.rkyv' not found for language '{}' in {:?}",
                lang, lang_dir
            )));
        }

        let bytes = fs::read(&rkyv_path)?;
        // Validate before storing; archived() uses access_unchecked afterwards.
        let archived = rkyv::access::<ArchivedLanguageCatalogArchive, rkyv::rancor::Error>(&bytes)
            .map_err(|e| {
                AssetError::Corrupted(format!("Corrupted catalog.rkyv at {:?}: {e}", rkyv_path))
            })?;

        let mut known_item_hashes = HashSet::with_capacity(archived.items.len());
        for item in archived.items.iter() {
            known_item_hashes.insert(item.hash.to_native());
        }

        let units_count = archived.units.len();
        let jobs_count = archived.jobs.len();
        let items_count = archived.items.len();
        let skills_count = archived.skills.len();
        let flags_count = archived.flags.len();

        let _ = archived;
        self.archive_bytes = Some(bytes);
        self.known_item_hashes = known_item_hashes;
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

    /// Support character name lookup by canonical ID.
    pub fn support_char_name<'a>(&'a self, canonical_id: &'a str) -> Cow<'a, str> {
        if let Some(archived) = self.archived()
            && let Ok(idx) = archived
                .support_chars
                .binary_search_by_key(&canonical_id, |pair| pair.0.as_str())
        {
            return Cow::Borrowed(archived.support_chars[idx].1.as_str());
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

    /// Access all registered item hashes.
    pub fn known_item_ids(&self) -> &HashSet<u32> {
        &self.known_item_hashes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_catalog_resolver_loading() {
        let mut resolver = CatalogResolver::new();
        let res = resolver.load_active_language("en");
        assert!(
            res.is_ok(),
            "Failed to load en data via auto discovery: {:?}",
            res.err()
        );

        // Adebayor PID 0x95155A80
        let unit_name = resolver.unit_name(0x95155A80);
        assert_eq!(unit_name.as_ref(), "Adebayor");

        // Iron Sword 0xCAC4F645
        let item_name = resolver.item_name(0xCAC4F645);
        assert_eq!(item_name.as_ref(), "Iron Sword");

        // Now switch to ja
        let ja_res = resolver.load_active_language("ja");
        assert!(ja_res.is_ok());

        let ja_item = resolver.item_name(0xCAC4F645);
        assert_eq!(ja_item.as_ref(), "鉄の剣");
    }

    #[test]
    fn test_catalog_rkyv_zero_copy_loading() {
        let temp_dir = std::env::temp_dir().join(format!("fefw_rkyv_test_{}", std::process::id()));
        let en_dir = temp_dir.join("en");
        let common_dir = temp_dir.join("common");
        fs::create_dir_all(&en_dir).unwrap();
        fs::create_dir_all(&common_dir).unwrap();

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
        };
        common_archive.sort_indices();
        let common_bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&common_archive).unwrap();
        fs::write(common_dir.join("common.rkyv"), common_bytes).unwrap();

        // Load into CatalogResolver
        let mut resolver = CatalogResolver::new();
        resolver.load_language(&temp_dir, "en").unwrap();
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

        // Cleanup
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_catalog_resolver_rejects_invalid_rkyv() {
        let temp_dir =
            std::env::temp_dir().join(format!("fefw_rkyv_invalid_{}", std::process::id()));
        let en_dir = temp_dir.join("en");
        fs::create_dir_all(&en_dir).unwrap();
        fs::write(en_dir.join("catalog.rkyv"), b"not a valid archive").unwrap();

        let mut resolver = CatalogResolver::new();
        assert!(resolver.load_language(&temp_dir, "en").is_err());
        assert!(!resolver.is_rkyv_backed());

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
