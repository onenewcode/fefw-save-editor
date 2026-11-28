use std::fs;
use std::path::Path;

use fefw_assets::catalog::{
    CatalogClassification, CatalogControlKind, CatalogEntity, CatalogEntityKind,
    CatalogEntitySource, CatalogMessage, CatalogMessageReference, CatalogMessageToken, CatalogText,
    CatalogTextContent, CatalogTextEncoding, ItemDisplayInfo, LanguageCatalogArchive,
    SkillDisplayInfo, VersionedLanguageCatalogArchive, encode_versioned_catalog,
};
use fefw_core::infra::hash::{content_sha256, id_hash};

pub const DESCRIPTION: &str = "First description paragraph. This item remains available through its native identity, even when another item has the same displayed name. Its complete effect and conditions belong to this preview.\nSecond paragraph keeps its line break. A long explanation remains readable inside the description region while search, selection, and Apply keep their own places in the picker. The remaining sentences are retained rather than shortened into a misleading fragment.";
pub const ENHANCED_DESCRIPTION: &str = "Strength [Unresolved content] for one turn.";

fn digest(bytes: &[u8]) -> String {
    content_sha256(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn entity(kind: CatalogEntityKind, identity: &str, name: &str, language: &str) -> CatalogEntity {
    CatalogEntity {
        kind,
        hash: id_hash(identity),
        id: identity.to_owned(),
        sources: vec![CatalogEntitySource {
            path: format!("GameData/Fixture{kind:?}.bin"),
            sha256: digest(b"synthetic catalog definition rows for native UI tests"),
            byte_len: 256,
            row_offset: 32,
        }],
        classification: if kind == CatalogEntityKind::Item {
            CatalogClassification::Mapped("Sword".to_owned())
        } else {
            CatalogClassification::Unmapped
        },
        raw_kind: None,
        raw_usage: None,
        texts: [
            ("name", name, false),
            ("description", DESCRIPTION, false),
            ("enhanced_description", ENHANCED_DESCRIPTION, true),
        ]
        .into_iter()
        .map(|(role, text, unresolved_controls)| CatalogText {
            role: role.to_owned(),
            content: CatalogTextContent::Resolved {
                reference: CatalogMessageReference {
                    source_path: format!("Msg/{language}/fixture.msbt"),
                    label: format!("{identity}_{role}"),
                },
                message: if unresolved_controls {
                    CatalogMessage {
                        encoding: CatalogTextEncoding::Utf8,
                        raw: b"Strength \x0e\x01\0\x02\0\x02\0\x03\0 for one turn.\0".to_vec(),
                        tokens: vec![
                            CatalogMessageToken::Text("Strength ".to_owned()),
                            CatalogMessageToken::Control {
                                kind: CatalogControlKind::Start,
                                group: 1,
                                tag: 2,
                                payload: vec![3, 0],
                            },
                            CatalogMessageToken::Text(" for one turn.".to_owned()),
                        ],
                    }
                } else {
                    CatalogMessage {
                        encoding: CatalogTextEncoding::Utf8,
                        raw: text.as_bytes().iter().copied().chain([0]).collect(),
                        tokens: vec![CatalogMessageToken::Text(text.to_owned())],
                    }
                },
            },
        })
        .collect(),
    }
}

pub fn archive(language: &str) -> VersionedLanguageCatalogArchive {
    let mut entities = [
        (CatalogEntityKind::Item, "IID_鉄の剣", "Fixture Sword"),
        (CatalogEntityKind::Item, "IID_銀の剣", "Fixture Sword"),
        (CatalogEntityKind::Skill, "SID_バトルブロー", "Battle Blow"),
        (CatalogEntityKind::Skill, "SID_試験戦技", "Battle Blow"),
        (CatalogEntityKind::Skill, "SID_引き寄せ", "Draw Back"),
        (
            CatalogEntityKind::Skill,
            "SID_黒魔術ＬＶ１",
            "Black Magic Lv. 1",
        ),
        (
            CatalogEntityKind::Skill,
            "SID_白魔術ＬＶ１",
            "White Magic Lv. 1",
        ),
        (CatalogEntityKind::Skill, "SID_魔術の基本", "Magic Basics"),
        (
            CatalogEntityKind::Skill,
            "SID_[e]嵐歩[付与]",
            "Gale Step Effect",
        ),
    ]
    .into_iter()
    .map(|(kind, identity, name)| entity(kind, identity, name, language))
    .collect::<Vec<_>>();
    entities.sort_by_key(|entity| (entity.kind, entity.hash));
    let mut archive = VersionedLanguageCatalogArchive {
        catalog: LanguageCatalogArchive {
            lang: language.to_owned(),
            units: Vec::new(),
            jobs: Vec::new(),
            flags: Vec::new(),
            support_chars: Vec::new(),
            items: entities
                .iter()
                .filter(|entity| entity.kind == CatalogEntityKind::Item)
                .map(|entity| ItemDisplayInfo {
                    hash: entity.hash,
                    name: entity_name(entity),
                    kind: "Sword".to_owned(),
                })
                .collect(),
            skills: entities
                .iter()
                .filter(|entity| entity.kind == CatalogEntityKind::Skill)
                .map(|entity| SkillDisplayInfo {
                    hash: entity.hash,
                    sid: entity.id.clone(),
                    name: entity_name(entity),
                })
                .collect(),
        },
        profile_sha256: digest(b"synthetic verified catalog profile for UI contracts"),
        entities,
    };
    archive.sort_indices();
    archive
}

fn entity_name(entity: &CatalogEntity) -> String {
    match &entity.texts[0].content {
        CatalogTextContent::Resolved { message, .. } => message.plain_text(),
        _ => entity.id.clone(),
    }
}

pub fn write(root: &Path) {
    for language in ["en", "zh", "ja"] {
        fs::create_dir_all(root.join(language)).expect("fixture language directory");
        fs::write(
            root.join(language).join("catalog.rkyv"),
            encode_versioned_catalog(&archive(language)).expect("verified fixture archive"),
        )
        .expect("write fixture catalog");
    }
}
