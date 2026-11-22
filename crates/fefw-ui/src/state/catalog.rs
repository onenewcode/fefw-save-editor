//! Catalog language switching, display names, insertion identities and descriptions.

use fefw_assets::catalog::{CatalogTextRef, CatalogTextState};
use fefw_assets::{CatalogResolver, FlagCategory, ItemKind, JobChoice, UnitChoice};
use tracing::{info, warn};

use crate::application::workspace::CatalogIdentityPolicy;

use super::AppState;

/// One description role displayed beneath a selected catalog identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogDescription {
    pub title: String,
    pub text: String,
    pub unresolved_controls: bool,
}

impl AppState {
    /// Switches the UI bundle and game catalog together, leaving both unchanged on validation failure.
    pub fn set_app_language(&mut self, code: &str) -> Result<(), String> {
        let Some(locale) = self.i18n.locale_meta(code) else {
            let message = self.t("status.language_switch_failed");
            self.language_pair_error = Some(message.clone());
            return Err(message);
        };
        if !self.i18n.bundle_available(code) {
            let message = self.t("status.language_switch_failed");
            self.language_pair_error = Some(message.clone());
            return Err(message);
        }

        let mut probe = CatalogResolver::new();
        if let Err(error) = match &self.catalog_root {
            Some(root) => probe.load_language(root, locale.catalog_code()),
            None => probe.load_active_language(locale.catalog_code()),
        } {
            warn!(
                locale = %code,
                catalog = locale.catalog_code(),
                error = %error,
                "refusing to switch: catalog for the requested language is unavailable"
            );
            let message = format!("{} ({error})", self.t("status.language_switch_failed"));
            self.language_pair_error = Some(message.clone());
            return Err(message);
        }

        if !self.i18n.set_locale(code) {
            let message = self.t("status.language_switch_failed");
            self.language_pair_error = Some(message.clone());
            return Err(message);
        }
        self.catalog = probe;
        let identities = self.catalog_identity_policy();
        if let Some(workspace) = self.workspace.as_mut() {
            workspace.set_catalog_identities(identities);
        }
        self.language_pair_error = None;
        self.current_language = self.i18n.current_locale();
        self.config.current_language = Some(self.current_language.clone());
        let _ = self.save_config();
        info!(
            locale = %code,
            catalog = locale.catalog_code(),
            "switched UI and catalog language"
        );
        Ok(())
    }

    fn catalog_name(
        &self,
        lookup: impl FnOnce(&CatalogResolver) -> Option<String>,
        fallback: impl FnOnce() -> String,
    ) -> String {
        lookup(&self.catalog)
            .filter(|name| self.catalog_text_is_compatible(name))
            .unwrap_or_else(fallback)
    }

    pub fn unit_name(&self, person_id: u32, fallback_idx: Option<usize>) -> String {
        self.catalog_name(
            |catalog| {
                catalog
                    .unit_info(person_id)
                    .map(|info| info.name.to_owned())
            },
            || {
                fallback_idx.map_or_else(
                    || self.t("catalog.unknown_unit"),
                    |index| {
                        self.t("catalog.unit_number")
                            .replace("{number}", &(index + 1).to_string())
                    },
                )
            },
        )
    }

    /// Real character identities from the active game catalog, for the new-record flow.
    ///
    /// An empty result means no language catalog is loaded; callers should report that state
    /// rather than inventing a character identity.
    pub fn character_choices(&self) -> Vec<UnitChoice> {
        self.catalog
            .character_choices()
            .into_iter()
            .map(|mut choice| {
                if !self.catalog_text_is_compatible(&choice.name) {
                    choice.name = self.t("catalog.unknown_unit");
                }
                choice
            })
            .collect()
    }

    /// Real class identities from the active game catalog, for the new-record flow.
    pub fn class_choices(&self) -> Vec<JobChoice> {
        self.catalog
            .class_choices()
            .into_iter()
            .map(|mut choice| {
                if !self.catalog_text_is_compatible(&choice.name) {
                    choice.name = self.t("catalog.unknown_class");
                }
                choice
            })
            .collect()
    }

    pub fn item_name(&self, item_id: u32) -> String {
        self.catalog_name(
            |catalog| catalog.item_info(item_id).map(|info| info.name.to_owned()),
            || self.t("catalog.unknown_item"),
        )
    }

    pub fn item_kind(&self, item_id: u32) -> ItemKind {
        self.catalog
            .item_info(item_id)
            .map(|info| info.item_kind())
            .unwrap_or_default()
    }

    pub fn item_kind_label(&self, kind: ItemKind) -> String {
        let key = match kind {
            ItemKind::Sword => "catalog.item_sword",
            ItemKind::Lance => "catalog.item_lance",
            ItemKind::Axe => "catalog.item_axe",
            ItemKind::Bow => "catalog.item_bow",
            ItemKind::BlackMagic | ItemKind::DarkMagic => "catalog.item_tome",
            ItemKind::WhiteMagic => "catalog.item_staff",
            ItemKind::Consumable => "catalog.item_consumable",
            ItemKind::Fist | ItemKind::Shield | ItemKind::Accessory | ItemKind::Other => {
                "catalog.item_other"
            }
        };
        self.t(key)
    }

    pub fn job_name(&self, job_id: u32) -> String {
        self.catalog_name(
            |catalog| catalog.job_info(job_id).map(|info| info.name.to_owned()),
            || self.t("catalog.unknown_class"),
        )
    }

    /// Localized display name for a skill / combat art id.
    ///
    /// Unknown skills use the interface language without exposing their stored identity.
    pub fn skill_name(&self, skill_id: u32) -> String {
        self.catalog_name(
            |catalog| {
                catalog
                    .skill_info(skill_id)
                    .map(|info| info.name.to_owned())
            },
            || self.t("catalog.unknown_skill"),
        )
    }

    /// Localized display name for a support bond participant.
    ///
    /// Canonical support ids resolve to localized names through their unit PID hashes.
    pub fn support_char_name(&self, canonical_id: &str) -> String {
        self.catalog
            .support_char_pid(canonical_id)
            .map(|_| self.catalog.support_char_name(canonical_id).into_owned())
            .filter(|name| self.catalog_text_is_compatible(name))
            .unwrap_or_else(|| self.t("catalog.unknown_unit"))
    }

    pub fn flag_display_name(&self, name: &str, label: &str) -> String {
        let name = name.trim();
        let label = label.trim();
        let display = if !label.is_empty() && name != label {
            if Self::is_flag_placeholder(label) {
                ""
            } else {
                label
            }
        } else {
            name
        };
        if !display.is_empty()
            && !Self::is_flag_placeholder(display)
            && self.catalog_text_is_compatible(display)
        {
            display.to_string()
        } else {
            self.t("catalog.unknown_flag")
        }
    }

    pub fn flag_display_info(&self, hash: u32) -> (String, FlagCategory) {
        if let Some(info) = self.catalog.flag_info(hash) {
            return (
                self.flag_display_name(info.name, info.label),
                info.flag_category(),
            );
        }
        (self.t("catalog.unknown_flag"), FlagCategory::General)
    }

    /// Raw catalog identity and label used by flag search, even when the visible name is
    /// replaced by a localized unknown label.
    pub fn flag_search_text(&self, hash: u32) -> String {
        self.catalog
            .flag_info(hash)
            .map(|info| format!("{} {}", info.name, info.label))
            .unwrap_or_default()
    }

    pub(crate) fn support_name_or_unknown(&self, value: &str) -> String {
        if self.catalog_text_is_compatible(value) {
            value.to_string()
        } else {
            self.t("catalog.unknown_unit")
        }
    }

    fn catalog_text_is_compatible(&self, value: &str) -> bool {
        let value = value.trim();
        if value.is_empty()
            || value.contains("0x")
            || value.contains('_')
            || [
                "PID_", "JID_", "IID_", "SID_", "MJID_", "MID_", "MSID_", "SUPPORT_", "GID_",
                "CID_",
            ]
            .iter()
            .any(|prefix| value.starts_with(prefix))
            || (value.starts_with('<') && value.ends_with('>'))
        {
            return false;
        }
        match self.current_language.as_str() {
            "en-US" => !value.chars().any(|character| {
                matches!(
                    character as u32,
                    0x3040..=0x30FF
                        | 0x3400..=0x4DBF
                        | 0x4E00..=0x9FFF
                        | 0xF900..=0xFAFF
                        | 0xAC00..=0xD7AF
                )
            }),
            "zh-CN" => !value
                .chars()
                .any(|character| matches!(character as u32, 0x3040..=0x30FF)),
            _ => true,
        }
    }

    fn is_flag_placeholder(value: &str) -> bool {
        let value = value.trim();
        let lowercase = value.to_lowercase();
        (value.starts_with('<') && value.ends_with('>'))
            || ["flag 0x", "unknown flag 0x", "标记 0x", "フラグ 0x"]
                .iter()
                .any(|prefix| lowercase.starts_with(prefix))
    }

    /// All item identities backed by the active catalog's source definitions.
    pub fn selectable_item_ids(&self) -> Vec<u32> {
        let mut ids: Vec<_> = self.catalog.selectable_item_ids().iter().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// All skill identities backed by the active catalog's source definitions.
    pub fn selectable_skill_ids(&self) -> Vec<u32> {
        let mut ids: Vec<_> = self
            .catalog
            .selectable_skill_ids()
            .iter()
            .copied()
            .collect();
        ids.sort_unstable();
        ids
    }

    /// Reports why a picker has no identities when only legacy display data is available.
    pub fn catalog_choices_empty_text(&self, no_match_key: &str) -> String {
        if self.catalog.has_verified_entities() {
            self.t(no_match_key)
        } else {
            self.t("catalog.definitions_required")
        }
    }

    /// Supplies the application boundary with the same identities used by all pickers.
    pub fn catalog_identity_policy(&self) -> CatalogIdentityPolicy {
        CatalogIdentityPolicy::new(
            self.catalog.selectable_item_ids().iter().copied(),
            self.catalog.selectable_skill_ids().iter().copied(),
        )
    }

    /// Localized item descriptions with explicit incomplete-parameter state.
    pub fn item_descriptions(&self, hash: u32) -> Vec<CatalogDescription> {
        self.description_projection(self.catalog.item_texts(hash))
    }

    /// Localized skill descriptions with explicit incomplete-parameter state.
    pub fn skill_descriptions(&self, hash: u32) -> Vec<CatalogDescription> {
        self.description_projection(self.catalog.skill_texts(hash))
    }

    fn description_projection(&self, texts: Vec<CatalogTextRef<'_>>) -> Vec<CatalogDescription> {
        texts
            .into_iter()
            .filter(|text| text.role() != "name")
            .map(|text| CatalogDescription {
                title: self.t(match text.role() {
                    "enhanced_description" => "catalog.enhanced_description",
                    "command" | "command_help" | "command_description" => {
                        "catalog.command_description"
                    }
                    _ => "catalog.description",
                }),
                text: match text.state() {
                    CatalogTextState::NoReference => self.t("catalog.no_description"),
                    CatalogTextState::MissingResource => {
                        self.t("catalog.description_resource_missing")
                    }
                    CatalogTextState::MissingLabel => self.t("catalog.description_label_missing"),
                    CatalogTextState::Resolved => text
                        .render_template(&self.t("catalog.unresolved_content"))
                        .filter(|text| !text.is_empty())
                        .unwrap_or_else(|| self.t("catalog.no_description")),
                },
                unresolved_controls: text.has_unresolved_controls(),
            })
            .collect()
    }
}
