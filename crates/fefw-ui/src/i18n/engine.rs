//! Runtime-discovered UI locale packs with strict No-Fallback semantics.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use serde::Deserialize;
use tracing::{error, info, trace, warn};

use super::bundle::{LocaleBundle, LocaleMeta};
use super::error::{I18nError, Result};
use super::locator::UiLocaleLocator;

fn is_locale_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("yml") || ext.eq_ignore_ascii_case("yaml"))
}

#[derive(Deserialize)]
struct LocaleHeader {
    #[serde(rename = "_meta")]
    meta: LocaleMeta,
}

#[derive(Debug, Clone)]
struct LocaleSource {
    meta: LocaleMeta,
    path: PathBuf,
}

/// UI localization engine backed by runtime locale packs.
///
/// Discovery reads only each pack's `_meta` header. Full translation
/// dictionaries are loaded on first use and cached per language.
pub struct UiI18n {
    current_locale: RwLock<String>,
    sources: RwLock<HashMap<String, LocaleSource>>,
    bundles: RwLock<HashMap<String, Arc<LocaleBundle>>>,
    failed_bundles: RwLock<HashSet<String>>,
}

impl std::fmt::Debug for UiI18n {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let locale = self
            .current_locale
            .try_read()
            .ok()
            .map(|locale| locale.clone());
        let source_count = self.sources.try_read().ok().map(|sources| sources.len());
        let bundle_count = self.bundles.try_read().ok().map(|bundles| bundles.len());
        f.debug_struct("UiI18n")
            .field("current_locale", &locale)
            .field("source_count", &source_count)
            .field("bundle_count", &bundle_count)
            .finish()
    }
}

impl UiI18n {
    /// Discover locale packs using [`UiLocaleLocator`].
    ///
    /// Missing or unreadable resources leave the engine empty rather than
    /// propagating an error; callers can inspect [`UiI18n::list_locales`] and
    /// translate keys to raw literals until a pack is available.
    ///
    /// # Panics
    ///
    /// Panics if an internal lock is poisoned.
    #[expect(
        clippy::new_without_default,
        reason = "locale discovery performs filesystem I/O; Default must stay side-effect free"
    )]
    pub fn new() -> Self {
        match UiLocaleLocator::resolve_locales_dir() {
            Ok(dir) => match Self::from_dir(&dir) {
                Ok(engine) => engine,
                Err(error) => {
                    error!(
                        path = %dir.display(),
                        error = %error,
                        "failed to discover UI locale packs"
                    );
                    Self::empty()
                }
            },
            Err(error) => {
                error!(error = %error, "failed to locate UI locale packs");
                Self::empty()
            }
        }
    }

    /// Discover locale packs from an explicit directory.
    ///
    /// # Errors
    ///
    /// Returns an error when the directory cannot be read. Invalid individual
    /// packs are logged and skipped so one bad file does not disable the rest.
    ///
    /// # Panics
    ///
    /// Panics if an internal lock is poisoned.
    pub fn from_dir(dir: impl AsRef<Path>) -> Result<Self> {
        let dir = dir.as_ref();
        let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        let engine = Self::empty();
        engine.discover(&dir)?;
        Ok(engine)
    }

    fn empty() -> Self {
        Self {
            current_locale: RwLock::new(String::new()),
            sources: RwLock::new(HashMap::new()),
            bundles: RwLock::new(HashMap::new()),
            failed_bundles: RwLock::new(HashSet::new()),
        }
    }

    fn discover(&self, dir: &Path) -> Result<()> {
        if !dir.is_dir() {
            return Err(I18nError::LocaleNotFound(format!(
                "UI locale directory does not exist: {}",
                dir.display()
            )));
        }

        let mut paths = Vec::new();
        for entry in fs::read_dir(dir)? {
            match entry {
                Ok(entry) => {
                    let path = entry.path();
                    if path.is_file() && is_locale_file(&path) {
                        paths.push(path);
                    }
                }
                Err(error) => {
                    warn!(
                        dir = %dir.display(),
                        error = %error,
                        "failed to read a UI locale directory entry"
                    );
                }
            }
        }
        paths.sort();

        let mut sources = HashMap::with_capacity(paths.len());
        for path in paths {
            match read_locale_meta(&path) {
                Ok(meta) => {
                    if sources.contains_key(&meta.code) {
                        warn!(
                            path = %path.display(),
                            locale = %meta.code,
                            "duplicate UI locale code; keeping the first pack"
                        );
                        continue;
                    }
                    sources.insert(meta.code.clone(), LocaleSource { meta, path });
                }
                Err(error) => {
                    warn!(
                        path = %path.display(),
                        error = %error,
                        "skipping invalid UI locale pack"
                    );
                }
            }
        }

        let default_locale = if sources.contains_key("en-US") {
            "en-US".to_string()
        } else {
            sources.keys().min().cloned().unwrap_or_default()
        };
        let count = sources.len();

        if count == 0 {
            warn!(dir = %dir.display(), "no UI locale packs found");
        } else {
            info!(
                dir = %dir.display(),
                locales = count,
                default = %default_locale,
                "discovered UI locale packs"
            );
        }

        *self.sources.write().expect("sources lock poisoned") = sources;
        *self
            .current_locale
            .write()
            .expect("current_locale lock poisoned") = default_locale;

        Ok(())
    }

    /// Return the active locale code, or an empty string when no pack exists.
    ///
    /// # Panics
    ///
    /// Panics if an internal lock is poisoned.
    pub fn current_locale(&self) -> String {
        self.current_locale
            .read()
            .expect("current_locale lock poisoned")
            .clone()
    }

    /// List discovered locale metadata without loading translation strings.
    ///
    /// # Panics
    ///
    /// Panics if an internal lock is poisoned.
    pub fn list_locales(&self) -> Vec<LocaleMeta> {
        let sources = self.sources.read().expect("sources lock poisoned");
        let mut locales: Vec<LocaleMeta> =
            sources.values().map(|source| source.meta.clone()).collect();
        locales.sort_by(|left, right| left.code.cmp(&right.code));
        locales
    }

    /// Return metadata for a registered locale code.
    ///
    /// # Panics
    ///
    /// Panics if an internal lock is poisoned.
    pub fn locale_meta(&self, code: &str) -> Option<LocaleMeta> {
        self.sources
            .read()
            .expect("sources lock poisoned")
            .get(code)
            .map(|source| source.meta.clone())
    }

    /// Return metadata for the active locale.
    ///
    /// # Panics
    ///
    /// Panics if an internal lock is poisoned.
    pub fn active_locale(&self) -> Option<LocaleMeta> {
        let code = self.current_locale();
        if code.is_empty() {
            return None;
        }
        self.locale_meta(&code)
    }

    /// Set the active locale after loading its translation dictionary.
    ///
    /// Returns `false` when the locale is not registered or its pack cannot be
    /// parsed. A failed switch leaves the previous locale active.
    ///
    /// # Panics
    ///
    /// Panics if an internal lock is poisoned.
    pub fn set_locale(&self, code: &str) -> bool {
        let registered = self
            .sources
            .read()
            .expect("sources lock poisoned")
            .contains_key(code);
        if !registered {
            warn!(locale = code, "requested UI locale is not registered");
            return false;
        }

        self.failed_bundles
            .write()
            .expect("failed_bundles lock poisoned")
            .remove(code);
        match self.load_bundle(code) {
            Ok(_) => {
                *self
                    .current_locale
                    .write()
                    .expect("current_locale lock poisoned") = code.to_string();
                info!(locale = code, "switched UI locale");
                true
            }
            Err(error) => {
                error!(
                    locale = code,
                    error = %error,
                    "failed to load UI locale pack"
                );
                false
            }
        }
    }

    /// Translate a key into a cheaply cloned shared string.
    ///
    /// Cache hits clone only the `Arc`, not the text. Missing keys return an
    /// `Arc` containing the key itself, matching the No-Fallback policy.
    ///
    /// # Panics
    ///
    /// Panics if an internal lock is poisoned.
    pub fn t(&self, key: &str) -> Arc<str> {
        let active = self.current_locale();
        if active.is_empty() {
            trace!(key, "no active UI locale; returning key literal");
            return Arc::from(key);
        }
        if self
            .failed_bundles
            .read()
            .expect("failed_bundles lock poisoned")
            .contains(&active)
        {
            trace!(
                key,
                locale = %active,
                "active UI locale failed to load; returning key literal"
            );
            return Arc::from(key);
        }

        match self.load_bundle(&active) {
            Ok(bundle) => {
                if let Some(value) = bundle.strings.get(key) {
                    return Arc::clone(value);
                }
                trace!(
                    key,
                    locale = %active,
                    "untranslated UI i18n key; returning key literal"
                );
            }
            Err(error) => {
                error!(
                    locale = %active,
                    error = %error,
                    "failed to load active UI locale pack"
                );
            }
        }

        Arc::from(key)
    }

    /// Translate a key into an owned `String`.
    ///
    /// Prefer [`UiI18n::t`] when a shared value is sufficient; this method
    /// allocates only for callers that explicitly need an owned string.
    ///
    /// # Panics
    ///
    /// Panics if an internal lock is poisoned.
    pub fn t_owned(&self, key: &str) -> String {
        self.t(key).as_ref().to_owned()
    }

    /// Translate a key or return the provided default when it is missing.
    ///
    /// # Panics
    ///
    /// Panics if an internal lock is poisoned.
    pub fn t_with_default(&self, key: &str, default: &str) -> Arc<str> {
        let translated = self.t(key);
        if translated.as_ref() == key {
            Arc::from(default)
        } else {
            translated
        }
    }

    /// Register or replace an external YAML locale pack.
    ///
    /// # Errors
    ///
    /// Returns an error for unsupported extensions, unreadable files, missing
    /// `_meta` blocks, empty locale codes, or malformed YAML.
    ///
    /// # Panics
    ///
    /// Panics if an internal lock is poisoned.
    pub fn register_external_pack<P: AsRef<Path>>(&self, path: P) -> Result<LocaleMeta> {
        let path = path.as_ref();
        let path = with_locale_path(path, path.canonicalize())?;
        if !is_locale_file(&path) {
            return Err(I18nError::Corrupted(format!(
                "unsupported locale file extension: {}",
                path.display()
            )));
        }
        let content = with_locale_path(&path, fs::read_to_string(&path))?;
        let (meta, strings) = with_locale_path(&path, parse_locale_pack(&content))?;
        let bundle = Arc::new(LocaleBundle {
            meta: meta.clone(),
            strings,
        });

        self.failed_bundles
            .write()
            .expect("failed_bundles lock poisoned")
            .remove(&meta.code);
        {
            let mut sources = self.sources.write().expect("sources lock poisoned");
            if sources.contains_key(&meta.code) {
                warn!(
                    locale = %meta.code,
                    path = %path.display(),
                    "overriding a registered UI locale pack"
                );
            }
            sources.insert(
                meta.code.clone(),
                LocaleSource {
                    meta: meta.clone(),
                    path: path.clone(),
                },
            );
        }
        self.bundles
            .write()
            .expect("bundles lock poisoned")
            .insert(meta.code.clone(), bundle);

        {
            let mut current = self
                .current_locale
                .write()
                .expect("current_locale lock poisoned");
            if current.is_empty() {
                current.clone_from(&meta.code);
            }
        }

        info!(
            path = %path.display(),
            locale = %meta.code,
            "registered external UI locale pack"
        );
        Ok(meta)
    }

    /// Report whether the UI bundle for `code` can be loaded, without switching to it.
    pub fn bundle_available(&self, code: &str) -> bool {
        self.load_bundle(code).is_ok()
    }

    fn load_bundle(&self, code: &str) -> Result<Arc<LocaleBundle>> {
        if let Some(bundle) = self
            .bundles
            .read()
            .expect("bundles lock poisoned")
            .get(code)
            .cloned()
        {
            return Ok(bundle);
        }
        if self
            .failed_bundles
            .read()
            .expect("failed_bundles lock poisoned")
            .contains(code)
        {
            return Err(I18nError::Corrupted(format!(
                "UI locale '{code}' previously failed to load"
            )));
        }

        let result = self.load_bundle_uncached(code);
        if result.is_err() {
            self.failed_bundles
                .write()
                .expect("failed_bundles lock poisoned")
                .insert(code.to_string());
        }
        result
    }

    fn load_bundle_uncached(&self, code: &str) -> Result<Arc<LocaleBundle>> {
        let source = self
            .sources
            .read()
            .expect("sources lock poisoned")
            .get(code)
            .cloned()
            .ok_or_else(|| {
                I18nError::LocaleNotFound(format!("UI locale '{code}' is not registered"))
            })?;
        if !is_locale_file(&source.path) {
            return Err(I18nError::Corrupted(format!(
                "unsupported locale file extension: {}",
                source.path.display()
            )));
        }
        let content = with_locale_path(&source.path, fs::read_to_string(&source.path))?;
        let strings = with_locale_path(&source.path, parse_locale_strings(&content))?;
        let bundle = Arc::new(LocaleBundle {
            meta: source.meta,
            strings,
        });

        let mut bundles = self.bundles.write().expect("bundles lock poisoned");
        Ok(bundles.entry(code.to_string()).or_insert(bundle).clone())
    }
}

fn read_locale_meta(path: &Path) -> Result<LocaleMeta> {
    if !is_locale_file(path) {
        return Err(I18nError::Corrupted(format!(
            "unsupported locale file extension: {}",
            path.display()
        )));
    }
    let content = with_locale_path(path, fs::read_to_string(path))?;
    let meta = parse_locale_header(path, &content)?;
    normalize_meta(meta)
}

fn parse_locale_header(path: &Path, content: &str) -> Result<LocaleMeta> {
    with_locale_path(
        path,
        serde_yaml::from_str::<LocaleHeader>(content)
            .map(|header| header.meta)
            .map_err(I18nError::from),
    )
}

fn with_locale_path<T, E>(path: &Path, result: std::result::Result<T, E>) -> Result<T>
where
    E: Into<I18nError>,
{
    result.map_err(|source| I18nError::LocalePack {
        path: path.to_path_buf(),
        source: Box::new(source.into()),
    })
}

fn parse_locale_pack(content: &str) -> Result<(LocaleMeta, HashMap<String, Arc<str>>)> {
    let value: serde_yaml::Value = serde_yaml::from_str(content)?;
    let meta_value = value
        .get("_meta")
        .ok_or_else(|| I18nError::Corrupted("missing '_meta' block in locale pack".to_string()))?;
    let meta: LocaleMeta = serde_yaml::from_value(meta_value.clone())?;
    let mut strings = HashMap::new();
    flatten_yaml("", &value, &mut strings);
    Ok((normalize_meta(meta)?, strings))
}

fn parse_locale_strings(content: &str) -> Result<HashMap<String, Arc<str>>> {
    let value: serde_yaml::Value = serde_yaml::from_str(content)?;
    let mut strings = HashMap::new();
    flatten_yaml("", &value, &mut strings);
    Ok(strings)
}

fn normalize_meta(mut meta: LocaleMeta) -> Result<LocaleMeta> {
    let code = meta.code.trim().to_string();
    if code.is_empty() {
        return Err(I18nError::Corrupted(
            "locale pack '_meta.code' is empty".to_string(),
        ));
    }
    meta.code = code;

    if meta.name.trim().is_empty() {
        meta.name = meta.code.clone();
    }
    if meta.english_name.trim().is_empty() {
        meta.english_name = meta.name.clone();
    }
    if meta.direction.trim().is_empty() {
        meta.direction = "ltr".to_string();
    }
    meta.catalog = meta
        .catalog
        .take()
        .map(|catalog| catalog.trim().to_string())
        .filter(|catalog| !catalog.is_empty());

    Ok(meta)
}

fn flatten_yaml(prefix: &str, value: &serde_yaml::Value, output: &mut HashMap<String, Arc<str>>) {
    match value {
        serde_yaml::Value::Mapping(mapping) => {
            for (key, value) in mapping {
                let key = match key {
                    serde_yaml::Value::String(key) => key.clone(),
                    other => format!("{other:?}"),
                };
                if key == "_meta" {
                    continue;
                }
                let next_prefix = if prefix.is_empty() {
                    key
                } else {
                    format!("{prefix}.{key}")
                };
                flatten_yaml(&next_prefix, value, output);
            }
        }
        serde_yaml::Value::String(value) => {
            output.insert(prefix.to_string(), Arc::from(value.as_str()));
        }
        serde_yaml::Value::Number(value) => {
            output.insert(prefix.to_string(), Arc::from(value.to_string()));
        }
        serde_yaml::Value::Bool(value) => {
            output.insert(prefix.to_string(), Arc::from(value.to_string()));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locales_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("locales")
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("fefw_i18n_test_{}_{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temporary locale directory should be created");
        dir
    }

    #[test]
    fn test_ui_i18n_translation_and_dynamic_locale() {
        let engine = UiI18n::from_dir(locales_dir()).expect("workspace locales should load");

        assert_eq!(engine.current_locale(), "en-US");
        assert_eq!(engine.t("units.title").as_ref(), "Units & Stats");
        assert_eq!(
            engine.t("status.save_in_progress").as_ref(),
            "Saving… the file is written on a background thread."
        );

        assert!(engine.set_locale("zh-CN"));
        assert_eq!(engine.current_locale(), "zh-CN");
        assert_eq!(engine.t("units.title").as_ref(), "角色与属性");
        assert_eq!(
            engine.t("status.save_in_progress").as_ref(),
            "正在保存…文件在后台线程写入。"
        );

        assert!(engine.set_locale("ja-JP"));
        assert_eq!(engine.current_locale(), "ja-JP");
        assert_eq!(engine.t("units.title").as_ref(), "ユニットと能力値");

        assert_eq!(engine.t("non.existent.key").as_ref(), "non.existent.key");
        assert_eq!(engine.t_owned("units.title"), "ユニットと能力値");
    }

    #[test]
    fn test_ui_i18n_t_reuses_cached_arc() {
        let engine = UiI18n::from_dir(locales_dir()).expect("workspace locales should load");

        let first = engine.t("units.title");
        let second = engine.t("units.title");
        assert_eq!(first.as_ref(), "Units & Stats");
        assert!(
            Arc::ptr_eq(&first, &second),
            "cache hits must clone the Arc, not the text"
        );
        assert_eq!(engine.t("missing.key").as_ref(), "missing.key");
    }

    #[test]
    fn test_ui_i18n_discovers_packs_without_loading_strings() {
        let engine = UiI18n::from_dir(locales_dir()).expect("workspace locales should load");

        assert_eq!(engine.list_locales().len(), 3);
        assert!(
            engine
                .bundles
                .read()
                .expect("bundles lock should be available")
                .is_empty(),
            "discovery must not load translation dictionaries"
        );
    }

    #[test]
    fn test_ui_i18n_loads_only_active_locale() {
        let engine = UiI18n::from_dir(locales_dir()).expect("workspace locales should load");

        assert!(engine.set_locale("zh-CN"));
        let bundles = engine
            .bundles
            .read()
            .expect("bundles lock should be available");
        assert_eq!(bundles.len(), 1);
        assert!(bundles.contains_key("zh-CN"));
    }

    #[test]
    fn test_ui_i18n_discovers_new_pack_without_code_change() {
        let dir = temp_dir("new_pack");
        fs::write(
            dir.join("es-ES.yml"),
            "_meta:\n  code: es-ES\n  name: Español\n  english_name: Spanish\n  direction: ltr\n  catalog: es\napp:\n  title: Editor de guardado\n",
        )
        .expect("test locale pack should be written");

        let engine = UiI18n::from_dir(&dir).expect("new locale pack should load");
        let locales = engine.list_locales();
        assert_eq!(locales.len(), 1);
        assert_eq!(locales[0].code, "es-ES");
        assert_eq!(locales[0].catalog_code(), "es");
        assert_eq!(engine.current_locale(), "es-ES");
        assert_eq!(engine.t("app.title").as_ref(), "Editor de guardado");

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_ui_i18n_skips_malformed_pack() {
        let dir = temp_dir("malformed_pack");
        fs::write(
            dir.join("en-US.yml"),
            "_meta:\n  code: en-US\n  name: English\n  english_name: English\napp:\n  title: English title\n",
        )
        .expect("valid locale pack should be written");
        fs::write(dir.join("broken.yml"), "_meta: [\n").expect("broken pack should be written");

        let engine = UiI18n::from_dir(&dir).expect("valid packs should still load");
        assert_eq!(engine.list_locales().len(), 1);
        assert_eq!(engine.t("app.title").as_ref(), "English title");

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_ui_i18n_retries_failed_locale_after_set_locale() {
        let dir = temp_dir("failed_retry");
        let path = dir.join("en-US.yml");
        fs::write(
            &path,
            "_meta:\n  code: en-US\n  name: English\napp:\n  title: Original title\n",
        )
        .expect("initial pack should be written");

        let engine = UiI18n::from_dir(&dir).expect("initial discovery should succeed");
        fs::remove_file(&path).expect("pack should be removed to force a load failure");
        assert_eq!(engine.t("app.title").as_ref(), "app.title");
        assert!(
            engine
                .failed_bundles
                .read()
                .expect("failed_bundles lock should be available")
                .contains("en-US")
        );

        fs::write(
            &path,
            "_meta:\n  code: en-US\n  name: English\napp:\n  title: Fixed title\n",
        )
        .expect("fixed body should be written");
        assert!(engine.set_locale("en-US"));
        assert_eq!(engine.t("app.title").as_ref(), "Fixed title");

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_ui_i18n_duplicate_code_keeps_first_pack() {
        let dir = temp_dir("duplicate_pack");
        fs::write(
            dir.join("a.yml"),
            "_meta:\n  code: en-US\n  name: First\napp:\n  title: First title\n",
        )
        .expect("first locale pack should be written");
        fs::write(
            dir.join("b.yml"),
            "_meta:\n  code: en-US\n  name: Second\napp:\n  title: Second title\n",
        )
        .expect("second locale pack should be written");

        let engine = UiI18n::from_dir(&dir).expect("duplicate packs should not fail discovery");
        assert_eq!(engine.list_locales().len(), 1);
        assert_eq!(engine.t("app.title").as_ref(), "First title");

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_ui_i18n_registers_external_yaml_pack() {
        let dir = temp_dir("external_yaml");
        let path = dir.join("fr-FR.yml");
        fs::write(
            &path,
            "_meta:\n  code: fr-FR\n  name: Français\n  english_name: French\n  catalog: fr\napp:\n  title: Éditeur de sauvegarde\n",
        )
        .expect("external YAML pack should be written");

        let engine = UiI18n::empty();
        let meta = engine
            .register_external_pack(&path)
            .expect("external pack should register");
        assert_eq!(meta.code, "fr-FR");
        assert_eq!(meta.catalog_code(), "fr");
        assert_eq!(engine.current_locale(), "fr-FR");
        assert_eq!(engine.t("app.title").as_ref(), "Éditeur de sauvegarde");

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_ui_i18n_rejects_json_and_unsupported_pack() {
        let dir = temp_dir("reject_json");
        let path = dir.join("fr-FR.json");
        fs::write(&path, "{}").expect("json file should be written");

        let engine = UiI18n::empty();
        assert!(engine.register_external_pack(&path).is_err());

        let txt_path = dir.join("notes.txt");
        fs::write(&txt_path, "hello").expect("txt file should be written");
        assert!(engine.register_external_pack(&txt_path).is_err());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_ui_i18n_empty_directory_is_valid() {
        let dir = temp_dir("empty");
        let engine = UiI18n::from_dir(&dir).expect("empty directory should be valid");
        assert_eq!(engine.list_locales().len(), 0);
        assert_eq!(engine.current_locale(), "");
        assert_eq!(engine.t("app.title").as_ref(), "app.title");

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_locale_meta_catalog_mapping() {
        let explicit = LocaleMeta {
            code: "zh-TW".to_string(),
            name: "繁體中文".to_string(),
            english_name: "Traditional Chinese".to_string(),
            direction: "ltr".to_string(),
            catalog: Some("zh-TW".to_string()),
        };
        assert_eq!(explicit.catalog_code(), "zh-TW");

        let fallback = LocaleMeta {
            code: "en-US".to_string(),
            name: "English".to_string(),
            english_name: "English".to_string(),
            direction: "ltr".to_string(),
            catalog: None,
        };
        assert_eq!(fallback.catalog_code(), "en");
    }
}
