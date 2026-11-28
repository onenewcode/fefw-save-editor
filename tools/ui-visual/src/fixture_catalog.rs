//! Synthetic entity-backed catalogs for native picker interaction tests.

use fefw_assets::catalog::{
    CatalogClassification, CatalogControlKind, CatalogEntity, CatalogEntityKind,
    CatalogEntitySource, CatalogMessage, CatalogMessageReference, CatalogMessageToken, CatalogText,
    CatalogTextContent, CatalogTextEncoding, ItemDisplayInfo, LanguageCatalogArchive,
    SkillDisplayInfo, VersionedLanguageCatalogArchive, encode_versioned_catalog,
};
use fefw_core::infra::hash::content_sha256;

use super::{FixtureError, Payload, append_unit, create_dir, id_hash, write_file};
use std::path::Path;

const SOURCE: &[u8] =
    b"native picker synthetic definitions; no game resources or production catalog entries";
const PROFILE: &[u8] = b"native picker fixture profile version 1";
const ITEM_IDS: [&str; 4] = [
    "IID_VisualSwordA",
    "IID_VisualSwordB",
    "IID_VisualLance",
    "IID_VisualPotion",
];
const SKILL_IDS: [&str; 16] = [
    "SID_VisualBattleBlow",
    "SID_VisualDrawBack",
    "SID_VisualMight",
    "SID_VisualGuard",
    "SID_VisualFocus",
    "SID_VisualReserve",
    "SID_VisualEffect",
    "SID_VisualLearned",
    "SID_VisualSkill08",
    "SID_VisualSkill09",
    "SID_VisualSkill10",
    "SID_VisualSkill11",
    "SID_VisualSkill12",
    "SID_VisualSkill13",
    "SID_VisualSkill14",
    "SID_VisualSkill15",
];

fn digest(bytes: &[u8]) -> String {
    content_sha256(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn entity(
    kind: CatalogEntityKind,
    identity: &str,
    name: &str,
    row: usize,
    language: &str,
) -> CatalogEntity {
    CatalogEntity {
        kind,
        hash: id_hash(identity),
        id: identity.to_owned(),
        sources: vec![CatalogEntitySource {
            path: "GameData/VisualFixture.bin".to_owned(),
            sha256: digest(SOURCE),
            byte_len: SOURCE.len() as u64,
            row_offset: row as u64,
        }],
        raw_kind: None,
        raw_usage: None,
        classification: if kind == CatalogEntityKind::Item {
            CatalogClassification::Mapped("Sword".to_owned())
        } else {
            CatalogClassification::Unmapped
        },
        texts: vec![
            plain_text("name", identity, name, language),
            plain_text(
                "description",
                identity,
                "Synthetic preview description.\nThis text belongs to one entity and never becomes another selectable item.",
                language,
            ),
            CatalogText {
                role: "enhanced_description".to_owned(),
                content: CatalogTextContent::Resolved {
                    reference: CatalogMessageReference {
                        source_path: format!("Msg/{language}/VisualFixture.msbt"),
                        label: format!("{identity}_enhanced_description"),
                    },
                    message: CatalogMessage {
                        encoding: CatalogTextEncoding::Utf8,
                        raw: b"Effect \x0e\x01\0\x02\0\x02\0\x03\0 remains unresolved.\0".to_vec(),
                        tokens: vec![
                            CatalogMessageToken::Text("Effect ".to_owned()),
                            CatalogMessageToken::Control {
                                kind: CatalogControlKind::Start,
                                group: 1,
                                tag: 2,
                                payload: vec![3, 0],
                            },
                            CatalogMessageToken::Text(" remains unresolved.".to_owned()),
                        ],
                    },
                },
            },
        ],
    }
}

fn plain_text(role: &str, identity: &str, text: &str, language: &str) -> CatalogText {
    CatalogText {
        role: role.to_owned(),
        content: CatalogTextContent::Resolved {
            reference: CatalogMessageReference {
                source_path: format!("Msg/{language}/VisualFixture.msbt"),
                label: format!("{identity}_{role}"),
            },
            message: CatalogMessage {
                encoding: CatalogTextEncoding::Utf8,
                raw: text.as_bytes().iter().copied().chain([0]).collect(),
                tokens: vec![CatalogMessageToken::Text(text.to_owned())],
            },
        },
    }
}

pub(super) fn build(catalog_root: &Path, saves: &Path) -> Result<(), FixtureError> {
    create_dir(catalog_root)?;
    create_dir(saves)?;
    for language in ["en", "zh", "ja"] {
        let items = ITEM_IDS
            .iter()
            .enumerate()
            .map(|(index, identity)| {
                entity(
                    CatalogEntityKind::Item,
                    identity,
                    match index {
                        0 | 1 => "Fixture Sword",
                        2 => "Fixture Lance",
                        _ => "Fixture Potion",
                    },
                    index,
                    language,
                )
            })
            .collect::<Vec<_>>();
        let skills = SKILL_IDS
            .iter()
            .enumerate()
            .map(|(index, identity)| {
                entity(
                    CatalogEntityKind::Skill,
                    identity,
                    match index {
                        0 => "Battle Blow",
                        1 => "Draw Back",
                        2 => "Mighty Strike",
                        3 => "Guard",
                        4 => "Focus",
                        _ => "Fixture Skill",
                    },
                    index + ITEM_IDS.len(),
                    language,
                )
            })
            .collect::<Vec<_>>();
        let mut archive = VersionedLanguageCatalogArchive {
            catalog: LanguageCatalogArchive {
                lang: language.to_owned(),
                units: Vec::new(),
                jobs: Vec::new(),
                flags: Vec::new(),
                support_chars: Vec::new(),
                items: items
                    .iter()
                    .map(|entity| ItemDisplayInfo {
                        hash: entity.hash,
                        name: entity_name(entity),
                        kind: "Sword".to_owned(),
                    })
                    .collect(),
                skills: skills
                    .iter()
                    .map(|entity| SkillDisplayInfo {
                        hash: entity.hash,
                        sid: entity.id.clone(),
                        name: entity_name(entity),
                    })
                    .collect(),
            },
            profile_sha256: digest(PROFILE),
            entities: items.into_iter().chain(skills).collect(),
        };
        archive.sort_indices();
        create_dir(&catalog_root.join(language))?;
        let bytes = encode_versioned_catalog(&archive)
            .map_err(|error| FixtureError::caused_by("encode synthetic native catalog", error))?;
        write_file(&catalog_root.join(language).join("catalog.rkyv"), &bytes)?;
    }
    let item_hashes = ITEM_IDS.map(id_hash);
    let mut skill_hashes = SKILL_IDS.map(id_hash);
    let mut payload = Payload {
        bytes: vec![0; 4],
        ..Payload::default()
    };
    let pool = payload.bytes.len();
    payload.bytes.extend_from_slice(&[0; 8]);
    super::write_u16_le(&mut payload.bytes[pool + 6..pool + 8], 2);
    append_unit(
        &mut payload,
        0,
        id_hash("PID_VisualFirst"),
        id_hash("JID_VisualClass"),
        &item_hashes,
        &skill_hashes,
    );
    skill_hashes.swap(3, 4);
    append_unit(
        &mut payload,
        1,
        id_hash("PID_VisualSecond"),
        id_hash("JID_VisualClass"),
        &item_hashes,
        &skill_hashes,
    );
    payload.finish_node(pool);
    payload.blocks.push(("UnitPool", pool));
    let save = payload.finish()?;
    write_file(
        &saves.join("Auto"),
        &save
            .to_bytes(3)
            .map_err(|error| FixtureError::caused_by("encode synthetic native save", error))?,
    )
}

fn entity_name(entity: &CatalogEntity) -> String {
    match &entity.texts[0].content {
        CatalogTextContent::Resolved { message, .. } => message.plain_text(),
        _ => entity.id.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fefw_assets::CatalogResolver;
    use fefw_core::domain::SaveFile;

    #[test]
    fn generated_catalogs_are_isolated_and_match_save_identities() {
        let directory = tempfile::tempdir().expect("fixture directory");
        let catalog = directory.path().join("catalog");
        let saves = directory.path().join("saves");
        build(&catalog, &saves).expect("synthetic catalog fixture");
        let save = SaveFile::from_file(saves.join("Auto")).expect("synthetic save");
        let units = save.units().expect("units");
        assert_eq!(units.len(), 2);
        let mut resolver = CatalogResolver::new();
        for language in ["en", "zh", "ja"] {
            resolver
                .load_language(&catalog, language)
                .expect("synthetic catalog loads");
            assert!(resolver.has_verified_entities());
            assert_eq!(resolver.selectable_item_ids().len(), 4);
            assert_eq!(resolver.selectable_skill_ids().len(), 16);
            for unit in &units {
                assert!(
                    unit.items
                        .iter()
                        .all(|item| resolver.selectable_item_ids().contains(&item.id))
                );
                assert!(
                    unit.skill_lists
                        .iter()
                        .flatten()
                        .all(|id| resolver.selectable_skill_ids().contains(id))
                );
            }
            assert!(
                resolver
                    .skill_texts(id_hash(SKILL_IDS[0]))
                    .iter()
                    .any(|text| text.has_unresolved_controls())
            );
        }
    }
}
