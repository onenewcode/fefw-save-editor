//! Catalog Resolver & On-Demand Language Loader.
//!
//! Supports on-demand loading of single-language dictionaries via zero-copy `rkyv` binary archives
//! (or direct YAML fallback during development), maintaining a minimal memory footprint and instant language switching.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use tracing::{debug, info};

use super::model::*;
use crate::error::{AssetError, Result};

#[derive(Debug, Clone, Deserialize)]
struct LocalizedRaw {
    name: String,
    #[serde(default)]
    id_tag: Option<String>,
    #[serde(default)]
    kind: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct SupportsWrapper {
    pairs: Vec<SupportPairWrapper>,
}

#[derive(Debug, Clone, Deserialize)]
struct SupportPairWrapper {
    a: String,
    b: String,
    #[serde(default)]
    max: String,
    #[serde(default)]
    flags: HashMap<String, u32>,
}

#[derive(Debug, Clone, Deserialize)]
struct SupportPointsWrapper {
    characters: Vec<String>,
    #[serde(default)]
    #[allow(dead_code)]
    max_points: u32,
    pairs: Vec<Vec<u64>>, // [idx_a, idx_b, pair_hash]
}

#[derive(Debug, Clone, Default, Deserialize)]
struct LangSupportsWrapper {
    #[serde(default)]
    characters: HashMap<String, String>,
}

/// Catalog Resolver for game entity display metadata.
///
/// Supports on-demand loading of single-language dictionaries,
/// saving memory and allowing dynamic language switching.
pub struct CatalogResolver {
    active_lang: String,
    archive_bytes: Option<Vec<u8>>,
    units: HashMap<u32, UnitDisplayInfo>,
    jobs: HashMap<u32, JobDisplayInfo>,
    items: HashMap<u32, ItemDisplayInfo>,
    skills: HashMap<u32, SkillDisplayInfo>,
    flags: HashMap<u32, FlagDisplayInfo>,
    support_chars: HashMap<String, String>,
    support_pairs: Vec<SupportPairInfo>,
    support_point_hashes: HashSet<u32>,
    support_point_characters: HashMap<u32, (String, String)>,
    known_item_hashes: HashSet<u32>,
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
            units: HashMap::new(),
            jobs: HashMap::new(),
            items: HashMap::new(),
            skills: HashMap::new(),
            flags: HashMap::new(),
            support_chars: HashMap::new(),
            support_pairs: Vec::new(),
            support_point_hashes: HashSet::new(),
            support_point_characters: HashMap::new(),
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
        rkyv::access::<ArchivedLanguageCatalogArchive, rkyv::rancor::Error>(bytes).ok()
    }

    /// Discovers the game catalog data directory in a cross-platform manner without hardcoded paths.
    pub fn find_data_dir() -> Option<PathBuf> {
        if let Ok(dir) = crate::locator::AssetLocator::resolve_data_dir() {
            return Some(dir);
        }

        let is_valid_catalog = |p: &Path| -> bool {
            p.is_dir()
                && (p.join("common").join("supports.yml").exists()
                    || p.join("en").join("catalog.rkyv").exists()
                    || p.join("en").join("units.yml").exists()
                    || p.join("ja").join("catalog.rkyv").exists()
                    || p.join("ja").join("units.yml").exists())
        };

        if let Ok(dir_str) = std::env::var("FEFW_DATA_DIR") {
            let p = PathBuf::from(dir_str);
            if is_valid_catalog(&p) {
                return Some(p);
            }
        }

        if let Ok(exe) = std::env::current_exe()
            && let Some(exe_dir) = exe.parent()
        {
            let candidate = exe_dir.join("data");
            if is_valid_catalog(&candidate) {
                return Some(candidate);
            }

            let candidate = exe_dir.join("crates").join("fefw-assets").join("data");
            if is_valid_catalog(&candidate) {
                return Some(candidate);
            }

            if let Some(contents) = exe_dir.parent() {
                let candidate = contents.join("Resources").join("data");
                if is_valid_catalog(&candidate) {
                    return Some(candidate);
                }
            }
        }

        if let Ok(cwd) = std::env::current_dir() {
            let mut curr = Some(cwd.as_path());
            for _ in 0..5 {
                if let Some(dir) = curr {
                    let c1 = dir.join("crates").join("fefw-assets").join("data");
                    if is_valid_catalog(&c1) {
                        return Some(c1);
                    }
                    let c2 = dir.join("data");
                    if is_valid_catalog(&c2) {
                        return Some(c2);
                    }
                    curr = dir.parent();
                } else {
                    break;
                }
            }
        }

        if let Some(home) = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
        {
            let mac_path = home
                .join("Library")
                .join("Application Support")
                .join("fefw")
                .join("data");
            if is_valid_catalog(&mac_path) {
                return Some(mac_path);
            }
            let linux_path = std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".local").join("share"))
                .join("fefw")
                .join("data");
            if is_valid_catalog(&linux_path) {
                return Some(linux_path);
            }
        }

        let sys_linux = PathBuf::from("/usr/share/fefw/data");
        if is_valid_catalog(&sys_linux) {
            return Some(sys_linux);
        }

        for var in &["APPDATA", "LOCALAPPDATA"] {
            if let Ok(appdata) = std::env::var(var) {
                let p = PathBuf::from(appdata).join("fefw").join("data");
                if is_valid_catalog(&p) {
                    return Some(p);
                }
            }
        }

        None
    }

    /// Automatically discovers catalog data directory across platform standard paths and loads the language.
    pub fn load_active_language(&mut self, lang: &str) -> Result<()> {
        let dir = Self::find_data_dir().ok_or_else(|| {
            AssetError::LocaleNotFound(
                "Unable to discover FEFW catalog data directory across platform standard paths. Set FEFW_DATA_DIR environment variable.".to_string(),
            )
        })?;
        self.load_language(dir, lang)
    }

    /// Load common language-free topology (supports.yml, support_points.yml).
    pub fn load_common(&mut self, common_dir: impl AsRef<Path>) -> Result<()> {
        let p = common_dir.as_ref();

        // 1. Load common/supports.yml
        let supports_path = p.join("supports.yml");
        if supports_path.exists() {
            let content = fs::read_to_string(&supports_path)?;
            let wrapper: SupportsWrapper = serde_yaml::from_str(&content)?;
            self.support_pairs = wrapper
                .pairs
                .into_iter()
                .map(|p| SupportPairInfo {
                    a: p.a,
                    b: p.b,
                    max: p.max,
                    flags: p.flags,
                })
                .collect();
        }

        // 2. Load common/support_points.yml
        let sp_path = p.join("support_points.yml");
        if sp_path.exists() {
            let content = fs::read_to_string(&sp_path)?;
            let wrapper: SupportPointsWrapper = serde_yaml::from_str(&content)?;
            let mut map = HashMap::new();
            let mut hashes = HashSet::new();
            for pair in wrapper.pairs {
                if pair.len() >= 3 {
                    let a_idx = pair[0] as usize;
                    let b_idx = pair[1] as usize;
                    let hash = pair[2] as u32;
                    if let (Some(a), Some(b)) =
                        (wrapper.characters.get(a_idx), wrapper.characters.get(b_idx))
                    {
                        map.insert(hash, (a.clone(), b.clone()));
                        hashes.insert(hash);
                    }
                }
            }
            self.support_point_characters = map;
            self.support_point_hashes = hashes;
        }

        debug!(
            pairs = self.support_pairs.len(),
            point_pairs = self.support_point_characters.len(),
            "loaded common language-free support topology"
        );

        Ok(())
    }

    /// Load game entity dictionaries for a specific language (e.g. "en", "ja", "zh").
    ///
    /// Priority:
    /// 1. `catalog.rkyv` (instant zero-copy loading).
    /// 2. `*.yml` files (fallback for dev troubleshooting).
    pub fn load_language(&mut self, data_root: impl AsRef<Path>, lang: &str) -> Result<()> {
        let root = data_root.as_ref();
        let lang_dir = root.join(lang);
        let common_dir = root.join("common");

        if !lang_dir.exists() {
            return Err(AssetError::LocaleNotFound(format!(
                "Language directory '{}' does not exist at {:?}",
                lang, lang_dir
            )));
        }

        // Load common if not yet loaded
        if self.support_point_hashes.is_empty() && common_dir.exists() {
            let _ = self.load_common(&common_dir);
        }

        // 1. Check for compiled rkyv binary archive first
        let rkyv_path = lang_dir.join("catalog.rkyv");
        if rkyv_path.exists() {
            let bytes = fs::read(&rkyv_path)?;
            let archived =
                rkyv::access::<ArchivedLanguageCatalogArchive, rkyv::rancor::Error>(&bytes)
                    .map_err(|e| {
                        AssetError::Corrupted(format!(
                            "Corrupted catalog.rkyv at {:?}: {e}",
                            rkyv_path
                        ))
                    })?;

            let mut known_item_hashes = HashSet::with_capacity(archived.items.len());
            for item in archived.items.iter() {
                known_item_hashes.insert(item.hash.to_native());
            }

            self.archive_bytes = Some(bytes);
            self.units.clear();
            self.jobs.clear();
            self.items.clear();
            self.skills.clear();
            self.flags.clear();
            self.support_chars.clear();
            self.known_item_hashes = known_item_hashes;
            self.active_lang = lang.to_string();
            return Ok(());
        }

        // 2. Fallback: Parse loose YAML files
        self.load_from_yaml_directory(&lang_dir, lang)?;
        Ok(())
    }

    /// Load data dictionaries from loose YAML files in `lang_dir`.
    fn load_from_yaml_directory(&mut self, lang_dir: &Path, lang: &str) -> Result<()> {
        // 1. Units
        let units_path = lang_dir.join("units.yml");
        let mut units = HashMap::new();
        if units_path.exists() {
            let content = fs::read_to_string(&units_path)?;
            let raw: HashMap<String, LocalizedRaw> = serde_yaml::from_str(&content)?;
            for (k, v) in raw {
                if let Ok(hash) = u32::from_str_radix(&k, 16) {
                    units.insert(
                        hash,
                        UnitDisplayInfo {
                            hash,
                            pid: v.id_tag.unwrap_or_default(),
                            name: v.name,
                            kind: v.kind.unwrap_or_else(|| "char".to_string()),
                        },
                    );
                }
            }
        }

        // 2. Jobs
        let jobs_path = lang_dir.join("jobs.yml");
        let mut jobs = HashMap::new();
        if jobs_path.exists() {
            let content = fs::read_to_string(&jobs_path)?;
            let raw: HashMap<String, LocalizedRaw> = serde_yaml::from_str(&content)?;
            for (k, v) in raw {
                if let Ok(hash) = u32::from_str_radix(&k, 16) {
                    jobs.insert(
                        hash,
                        JobDisplayInfo {
                            hash,
                            jid: v.id_tag.unwrap_or_default(),
                            name: v.name,
                            kind: v.kind.unwrap_or_else(|| "basic".to_string()),
                        },
                    );
                }
            }
        }

        // 3. Items
        let items_path = lang_dir.join("items.yml");
        let mut items = HashMap::new();
        let mut known_item_hashes = HashSet::new();
        if items_path.exists() {
            let content = fs::read_to_string(&items_path)?;
            let raw: HashMap<String, LocalizedRaw> = serde_yaml::from_str(&content)?;
            for (k, v) in raw {
                if let Ok(hash) = u32::from_str_radix(&k, 16) {
                    let kind = classify_item_kind(&v.name);
                    items.insert(
                        hash,
                        ItemDisplayInfo {
                            hash,
                            name: v.name,
                            kind,
                        },
                    );
                    known_item_hashes.insert(hash);
                }
            }
        }

        // 4. Skills
        let skills_path = lang_dir.join("skills.yml");
        let mut skills = HashMap::new();
        if skills_path.exists() {
            let content = fs::read_to_string(&skills_path)?;
            let raw: HashMap<String, LocalizedRaw> = serde_yaml::from_str(&content)?;
            for (k, v) in raw {
                if let Ok(hash) = u32::from_str_radix(&k, 16) {
                    skills.insert(
                        hash,
                        SkillDisplayInfo {
                            hash,
                            sid: v.id_tag.unwrap_or_default(),
                            name: v.name,
                        },
                    );
                }
            }
        }

        // 5. Flags
        let flags_path = lang_dir.join("flags.yml");
        let mut flags = HashMap::new();
        if flags_path.exists() {
            let content = fs::read_to_string(&flags_path)?;
            let raw: HashMap<String, LocalizedRaw> = serde_yaml::from_str(&content)?;
            for (k, v) in raw {
                if let Ok(hash) = u32::from_str_radix(&k, 16) {
                    let (name, label) = match v.id_tag {
                        Some(id) => (id, v.name),
                        None => (v.name.clone(), v.name),
                    };
                    let category = classify_flag_category(&name).to_string();
                    flags.insert(
                        hash,
                        FlagDisplayInfo {
                            hash,
                            name,
                            label,
                            category,
                        },
                    );
                }
            }
        }

        // 6. Supports
        let supports_path = lang_dir.join("supports.yml");
        let mut support_chars = HashMap::new();
        if supports_path.exists() {
            let content = fs::read_to_string(&supports_path)?;
            if let Ok(wrapper) = serde_yaml::from_str::<LangSupportsWrapper>(&content) {
                support_chars = wrapper.characters;
            }
        }

        self.archive_bytes = None;
        self.units = units;
        self.jobs = jobs;
        self.items = items;
        self.skills = skills;
        self.flags = flags;
        self.support_chars = support_chars;
        self.known_item_hashes = known_item_hashes;
        self.active_lang = lang.to_string();

        info!(
            lang,
            units = self.units.len(),
            jobs = self.jobs.len(),
            items = self.items.len(),
            skills = self.skills.len(),
            flags = self.flags.len(),
            "loaded language catalog dictionary"
        );

        Ok(())
    }

    /// Read all loose YAML files in `lang_dir` and construct a sorted `LanguageCatalogArchive`.
    pub fn build_archive_from_yaml(
        lang_dir: impl AsRef<Path>,
        lang: &str,
    ) -> Result<LanguageCatalogArchive> {
        let p = lang_dir.as_ref();
        let mut units = Vec::new();
        let mut jobs = Vec::new();
        let mut items = Vec::new();
        let mut skills = Vec::new();
        let mut flags = Vec::new();
        let mut support_chars = Vec::new();

        // 1. Units
        let units_path = p.join("units.yml");
        if units_path.exists() {
            let content = fs::read_to_string(&units_path)?;
            let raw: HashMap<String, LocalizedRaw> = serde_yaml::from_str(&content)?;
            for (k, v) in raw {
                if let Ok(hash) = u32::from_str_radix(&k, 16) {
                    units.push(UnitDisplayInfo {
                        hash,
                        pid: v.id_tag.unwrap_or_default(),
                        name: v.name,
                        kind: v.kind.unwrap_or_else(|| "char".to_string()),
                    });
                }
            }
        }

        // 2. Jobs
        let jobs_path = p.join("jobs.yml");
        if jobs_path.exists() {
            let content = fs::read_to_string(&jobs_path)?;
            let raw: HashMap<String, LocalizedRaw> = serde_yaml::from_str(&content)?;
            for (k, v) in raw {
                if let Ok(hash) = u32::from_str_radix(&k, 16) {
                    jobs.push(JobDisplayInfo {
                        hash,
                        jid: v.id_tag.unwrap_or_default(),
                        name: v.name,
                        kind: v.kind.unwrap_or_else(|| "basic".to_string()),
                    });
                }
            }
        }

        // 3. Items
        let items_path = p.join("items.yml");
        if items_path.exists() {
            let content = fs::read_to_string(&items_path)?;
            let raw: HashMap<String, LocalizedRaw> = serde_yaml::from_str(&content)?;
            for (k, v) in raw {
                if let Ok(hash) = u32::from_str_radix(&k, 16) {
                    let kind = classify_item_kind(&v.name);
                    items.push(ItemDisplayInfo {
                        hash,
                        name: v.name,
                        kind,
                    });
                }
            }
        }

        // 4. Skills
        let skills_path = p.join("skills.yml");
        if skills_path.exists() {
            let content = fs::read_to_string(&skills_path)?;
            let raw: HashMap<String, LocalizedRaw> = serde_yaml::from_str(&content)?;
            for (k, v) in raw {
                if let Ok(hash) = u32::from_str_radix(&k, 16) {
                    skills.push(SkillDisplayInfo {
                        hash,
                        sid: v.id_tag.unwrap_or_default(),
                        name: v.name,
                    });
                }
            }
        }

        // 5. Flags
        let flags_path = p.join("flags.yml");
        if flags_path.exists() {
            let content = fs::read_to_string(&flags_path)?;
            let raw: HashMap<String, LocalizedRaw> = serde_yaml::from_str(&content)?;
            for (k, v) in raw {
                if let Ok(hash) = u32::from_str_radix(&k, 16) {
                    let (name, label) = match v.id_tag {
                        Some(id) => (id, v.name),
                        None => (v.name.clone(), v.name),
                    };
                    let category = classify_flag_category(&name).to_string();
                    flags.push(FlagDisplayInfo {
                        hash,
                        name,
                        label,
                        category,
                    });
                }
            }
        }

        // 6. Supports
        let supports_path = p.join("supports.yml");
        if supports_path.exists() {
            let content = fs::read_to_string(&supports_path)?;
            if let Ok(wrapper) = serde_yaml::from_str::<LangSupportsWrapper>(&content) {
                for (k, v) in wrapper.characters {
                    support_chars.push((k, v));
                }
            }
        }

        let mut archive = LanguageCatalogArchive {
            lang: lang.to_string(),
            units,
            jobs,
            items,
            skills,
            flags,
            support_chars,
        };
        archive.sort_indices();
        Ok(archive)
    }

    /// Compile a language's loose YAML files into a binary `catalog.rkyv` file.
    pub fn compile_language_to_rkyv(data_root: impl AsRef<Path>, lang: &str) -> Result<PathBuf> {
        let root = data_root.as_ref();
        let lang_dir = root.join(lang);
        let archive = Self::build_archive_from_yaml(&lang_dir, lang)?;

        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&archive)
            .map_err(|e| AssetError::Corrupted(format!("rkyv serialization failed: {e}")))?;

        let out_path = lang_dir.join("catalog.rkyv");
        fs::write(&out_path, bytes)?;
        Ok(out_path)
    }

    // --- Query API (Strict No-Fallback) ---

    /// Unit display name lookup by PID hash.
    pub fn unit_name(&self, pid_hash: u32) -> String {
        if let Some(archived) = self.archived() {
            if let Ok(idx) = archived
                .units
                .binary_search_by_key(&pid_hash, |u| u.hash.to_native())
            {
                return archived.units[idx].name.as_str().to_string();
            }
        } else if let Some(u) = self.units.get(&pid_hash) {
            return u.name.clone();
        }
        format!("Unknown Unit 0x{pid_hash:08X}")
    }

    pub fn unit_info(&self, pid_hash: u32) -> Option<UnitDisplayInfo> {
        if let Some(archived) = self.archived()
            && let Ok(idx) = archived
                .units
                .binary_search_by_key(&pid_hash, |u| u.hash.to_native())
        {
            let u = &archived.units[idx];
            return Some(UnitDisplayInfo {
                hash: u.hash.to_native(),
                pid: u.pid.as_str().to_string(),
                name: u.name.as_str().to_string(),
                kind: u.kind.as_str().to_string(),
            });
        }
        self.units.get(&pid_hash).cloned()
    }

    /// Job display name lookup by JID hash.
    pub fn job_name(&self, jid_hash: u32) -> String {
        if let Some(archived) = self.archived() {
            if let Ok(idx) = archived
                .jobs
                .binary_search_by_key(&jid_hash, |j| j.hash.to_native())
            {
                return archived.jobs[idx].name.as_str().to_string();
            }
        } else if let Some(j) = self.jobs.get(&jid_hash) {
            return j.name.clone();
        }
        format!("Unknown Class 0x{jid_hash:08X}")
    }

    pub fn job_info(&self, jid_hash: u32) -> Option<JobDisplayInfo> {
        if let Some(archived) = self.archived()
            && let Ok(idx) = archived
                .jobs
                .binary_search_by_key(&jid_hash, |j| j.hash.to_native())
        {
            let j = &archived.jobs[idx];
            return Some(JobDisplayInfo {
                hash: j.hash.to_native(),
                jid: j.jid.as_str().to_string(),
                name: j.name.as_str().to_string(),
                kind: j.kind.as_str().to_string(),
            });
        }
        self.jobs.get(&jid_hash).cloned()
    }

    /// Item display name lookup by IID hash.
    pub fn item_name(&self, iid_hash: u32) -> String {
        if let Some(archived) = self.archived() {
            if let Ok(idx) = archived
                .items
                .binary_search_by_key(&iid_hash, |i| i.hash.to_native())
            {
                return archived.items[idx].name.as_str().to_string();
            }
        } else if let Some(i) = self.items.get(&iid_hash) {
            return i.name.clone();
        }
        format!("Unknown Item 0x{iid_hash:08X}")
    }

    pub fn item_info(&self, iid_hash: u32) -> Option<ItemDisplayInfo> {
        if let Some(archived) = self.archived()
            && let Ok(idx) = archived
                .items
                .binary_search_by_key(&iid_hash, |i| i.hash.to_native())
        {
            let it = &archived.items[idx];
            return Some(ItemDisplayInfo {
                hash: it.hash.to_native(),
                name: it.name.as_str().to_string(),
                kind: it.kind.as_str().to_string(),
            });
        }
        self.items.get(&iid_hash).cloned()
    }

    /// Skill display name lookup by SID hash.
    pub fn skill_name(&self, sid_hash: u32) -> String {
        if let Some(archived) = self.archived() {
            if let Ok(idx) = archived
                .skills
                .binary_search_by_key(&sid_hash, |s| s.hash.to_native())
            {
                return archived.skills[idx].name.as_str().to_string();
            }
        } else if let Some(s) = self.skills.get(&sid_hash) {
            return s.name.clone();
        }
        format!("Unknown Skill 0x{sid_hash:08X}")
    }

    pub fn skill_info(&self, sid_hash: u32) -> Option<SkillDisplayInfo> {
        if let Some(archived) = self.archived()
            && let Ok(idx) = archived
                .skills
                .binary_search_by_key(&sid_hash, |s| s.hash.to_native())
        {
            let s = &archived.skills[idx];
            return Some(SkillDisplayInfo {
                hash: s.hash.to_native(),
                sid: s.sid.as_str().to_string(),
                name: s.name.as_str().to_string(),
            });
        }
        self.skills.get(&sid_hash).cloned()
    }

    /// Flag readable label lookup by Flag hash.
    pub fn flag_label(&self, flag_hash: u32) -> String {
        if let Some(archived) = self.archived() {
            if let Ok(idx) = archived
                .flags
                .binary_search_by_key(&flag_hash, |f| f.hash.to_native())
            {
                let f = &archived.flags[idx];
                if !f.label.is_empty() {
                    return f.label.as_str().to_string();
                } else {
                    return f.name.as_str().to_string();
                }
            }
        } else if let Some(f) = self.flags.get(&flag_hash) {
            if !f.label.is_empty() {
                return f.label.clone();
            } else {
                return f.name.clone();
            }
        }
        format!("Unknown Flag 0x{flag_hash:08X}")
    }

    pub fn flag_info(&self, flag_hash: u32) -> Option<FlagDisplayInfo> {
        if let Some(archived) = self.archived()
            && let Ok(idx) = archived
                .flags
                .binary_search_by_key(&flag_hash, |f| f.hash.to_native())
        {
            let f = &archived.flags[idx];
            return Some(FlagDisplayInfo {
                hash: f.hash.to_native(),
                name: f.name.as_str().to_string(),
                label: f.label.as_str().to_string(),
                category: f.category.as_str().to_string(),
            });
        }
        self.flags.get(&flag_hash).cloned()
    }

    /// Support character name lookup by canonical ID.
    pub fn support_char_name(&self, canonical_id: &str) -> String {
        if let Some(archived) = self.archived() {
            if let Ok(idx) = archived
                .support_chars
                .binary_search_by_key(&canonical_id, |pair| pair.0.as_str())
            {
                return archived.support_chars[idx].1.as_str().to_string();
            }
        } else if let Some(name) = self.support_chars.get(canonical_id) {
            return name.clone();
        }
        canonical_id.to_string()
    }

    /// Support pair character IDs lookup by 32-bit constant support pair hash.
    pub fn support_pair_chars(&self, pair_hash: u32) -> Option<(&str, &str)> {
        self.support_point_characters
            .get(&pair_hash)
            .map(|(a, b)| (a.as_str(), b.as_str()))
    }

    /// Localized support pair character names lookup by 32-bit support pair hash.
    pub fn support_pair_chars_localized(&self, pair_hash: u32) -> Option<(String, String)> {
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

fn classify_item_kind(name: &str) -> String {
    let lower = name.to_lowercase();

    if lower.contains("sword")
        || lower.contains("blade")
        || lower.contains("katana")
        || lower.contains("rapier")
        || lower.contains("calamity")
        || lower.contains("edge")
        || lower.contains("saber")
        || name.ends_with('剣')
        || name.ends_with('刀')
    {
        return "Sword".to_string();
    }

    if lower.contains("lance")
        || lower.contains("spear")
        || lower.contains("pike")
        || lower.contains("javelin")
        || lower.contains("halberd")
        || name.ends_with('槍')
    {
        return "Lance".to_string();
    }

    if lower.contains("axe")
        || lower.contains("hatchet")
        || lower.contains("poleax")
        || lower.contains("hammer")
        || lower.contains("cleaver")
        || name.ends_with('斧')
    {
        return "Axe".to_string();
    }

    if lower.contains("bow") || lower.contains("yumi") || name.ends_with('弓') {
        return "Bow".to_string();
    }

    if lower.contains("staff")
        || lower.contains("rod")
        || lower.contains("cane")
        || lower.contains("wand")
        || name.ends_with('杖')
    {
        return "Staff".to_string();
    }

    if lower.contains("vulnerary")
        || lower.contains("concoction")
        || lower.contains("elixir")
        || lower.contains("seal")
        || lower.contains("water")
        || lower.contains("drop")
        || lower.contains("herb")
        || lower.contains("key")
        || name.contains("薬")
        || name.ends_with("プ")
        || name.ends_with("水")
    {
        return "Consumable".to_string();
    }

    if lower.contains("ring")
        || lower.contains("band")
        || lower.contains("amulet")
        || lower.contains("charm")
        || lower.contains("gem")
        || lower.contains("brooch")
        || name.contains("指輪")
        || name.contains("腕輪")
    {
        return "Accessory".to_string();
    }

    if lower.contains("tome")
        || lower.contains("grimoire")
        || name.contains("魔導書")
        || name.contains("魔弾")
        || name.contains("魔輪")
    {
        return "Tome".to_string();
    }

    if lower.contains("fist")
        || lower.contains("knuckle")
        || lower.contains("gauntlet")
        || lower.contains("claw")
        || lower.contains("cestus")
        || name.ends_with('拳')
        || name.ends_with('爪')
    {
        return "Fist".to_string();
    }

    if lower.contains("shield") || lower.contains("buckler") || name.ends_with('盾') {
        return "Shield".to_string();
    }

    "Item".to_string()
}

fn classify_flag_category(name: &str) -> &'static str {
    if name.starts_with("面識_") {
        "met"
    } else if name.starts_with("加入_") {
        "recruited"
    } else if name.starts_with("支援会話_") {
        "support"
    } else if name.starts_with("実績_") {
        "achievement"
    } else if name.starts_with("機能開放_") {
        "feature"
    } else if name.starts_with("兵种解放_") || name.starts_with("兵種解放_") {
        "class"
    } else {
        "general"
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
        assert_eq!(unit_name, "Adebayor");

        // Iron Sword 0xCAC4F645
        let item_name = resolver.item_name(0xCAC4F645);
        assert_eq!(item_name, "Iron Sword");

        // Now switch to ja
        let ja_res = resolver.load_active_language("ja");
        assert!(ja_res.is_ok());

        let ja_item = resolver.item_name(0xCAC4F645);
        assert_eq!(ja_item, "鉄の剣");
    }

    #[test]
    fn test_catalog_rkyv_compilation_and_zero_copy_loading() {
        let temp_dir = std::env::temp_dir().join(format!("fefw_rkyv_test_{}", std::process::id()));
        let en_dir = temp_dir.join("en");
        let common_dir = temp_dir.join("common");
        fs::create_dir_all(&en_dir).unwrap();
        fs::create_dir_all(&common_dir).unwrap();

        // Create sample YAML in temp_dir
        fs::write(
            en_dir.join("units.yml"),
            "\"95155a80\":\n  name: \"Adebayor\"\n  id_tag: \"PID_ADEBAYOR\"\n  kind: \"char\"\n",
        )
        .unwrap();
        fs::write(
            en_dir.join("items.yml"),
            "\"cac4f645\":\n  name: \"Iron Sword\"\n",
        )
        .unwrap();

        // Compile YAML to catalog.rkyv
        let compiled_path = CatalogResolver::compile_language_to_rkyv(&temp_dir, "en");
        assert!(
            compiled_path.is_ok(),
            "Compilation failed: {:?}",
            compiled_path.err()
        );
        assert!(en_dir.join("catalog.rkyv").exists());

        // Load into CatalogResolver
        let mut resolver = CatalogResolver::new();
        resolver.load_language(&temp_dir, "en").unwrap();
        assert!(
            resolver.is_rkyv_backed(),
            "Expected resolver to load from rkyv binary archive"
        );

        // Verify zero-copy query results
        assert_eq!(resolver.unit_name(0x95155A80), "Adebayor");
        assert_eq!(resolver.item_name(0xCAC4F645), "Iron Sword");
        assert_eq!(resolver.unit_name(0x12345678), "Unknown Unit 0x12345678");

        // Cleanup
        let _ = fs::remove_dir_all(&temp_dir);
    }
}
