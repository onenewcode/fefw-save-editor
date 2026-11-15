use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use fefw_assets::CatalogResolver;
use fefw_assets::catalog::{
    CatalogClassification, CatalogClassificationRef, CatalogControlKind, CatalogEntity,
    CatalogEntityKind, CatalogEntitySource, CatalogMessage, CatalogMessageReference,
    CatalogMessageToken, CatalogText, CatalogTextContent, CatalogTextEncoding, CatalogTextState,
    ItemDisplayInfo, LANGUAGE_CATALOG_FORMAT_VERSION, LanguageCatalogArchive, SkillDisplayInfo,
    VersionedLanguageCatalogArchive, encode_versioned_catalog,
};

const SWORD: u32 = 0xCAC4_F645;
const LANCE: u32 = 0xCAC5_F7F6;
const SKILL: u32 = 0x0019_9DFE;
const HEADER_SIZE: usize = 32;
static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

struct CatalogDirectory(PathBuf);

impl CatalogDirectory {
    fn new() -> Self {
        let sequence = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "fefw_versioned_catalog_{}_{}",
            std::process::id(),
            sequence
        ));
        fs::create_dir_all(path.join("en")).expect("create catalog fixture directory");
        Self(path)
    }

    fn write(&self, bytes: &[u8]) {
        fs::write(self.0.join("en/catalog.rkyv"), bytes).expect("write catalog fixture");
    }
}

impl Drop for CatalogDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(role: &str, label: &str, value: &str) -> CatalogText {
    let mut raw = value.as_bytes().to_vec();
    raw.push(0);
    CatalogText {
        role: role.to_owned(),
        content: CatalogTextContent::Resolved {
            reference: CatalogMessageReference {
                source_path: "game.msbt".to_owned(),
                label: label.to_owned(),
            },
            message: CatalogMessage {
                encoding: CatalogTextEncoding::Utf8,
                raw,
                tokens: vec![CatalogMessageToken::Text(value.to_owned())],
            },
        },
    }
}

fn entity(kind: CatalogEntityKind, hash: u32, identity: &str, name: &str) -> CatalogEntity {
    CatalogEntity {
        kind,
        hash,
        id: identity.to_owned(),
        sources: vec![CatalogEntitySource {
            path: format!("GameData/{kind:?}.bin"),
            sha256: "a".repeat(64),
            byte_len: 256,
            row_offset: 64,
        }],
        classification: CatalogClassification::Unmapped,
        raw_kind: Some(0),
        raw_usage: Some(1),
        texts: vec![text("name", "NAME_LABEL", name)],
    }
}

fn archive() -> VersionedLanguageCatalogArchive {
    let mut sword = entity(CatalogEntityKind::Item, SWORD, "IID_鉄の剣", "Shared name");
    sword.texts.push(CatalogText {
        role: "description".to_owned(),
        content: CatalogTextContent::Resolved {
            reference: CatalogMessageReference {
                source_path: "game.msbt".to_owned(),
                label: "MIID_H_IronSword".to_owned(),
            },
            message: CatalogMessage {
                encoding: CatalogTextEncoding::Utf8,
                raw: b"Strength \x0e\x01\0\0\0\x01\0\x05 for one turn.\0".to_vec(),
                tokens: vec![
                    CatalogMessageToken::Text("Strength ".to_owned()),
                    CatalogMessageToken::Control {
                        kind: CatalogControlKind::Start,
                        group: 1,
                        tag: 0,
                        payload: vec![5],
                    },
                    CatalogMessageToken::Text(" for one turn.".to_owned()),
                ],
            },
        },
    });
    let mut skill = entity(
        CatalogEntityKind::Skill,
        SKILL,
        "SID_バトルブロー",
        "Battle Blow",
    );
    skill
        .texts
        .push(text("description", "MSID_H_BattleBlow", "A decisive blow."));
    let mut archive = VersionedLanguageCatalogArchive {
        catalog: LanguageCatalogArchive {
            lang: "en".to_owned(),
            units: Vec::new(),
            jobs: Vec::new(),
            items: vec![
                ItemDisplayInfo {
                    hash: SWORD,
                    name: "Shared name".to_owned(),
                    kind: "Item".to_owned(),
                },
                ItemDisplayInfo {
                    hash: LANCE,
                    name: "Shared name".to_owned(),
                    kind: "Item".to_owned(),
                },
            ],
            skills: vec![SkillDisplayInfo {
                hash: SKILL,
                sid: "SID_バトルブロー".to_owned(),
                name: "Battle Blow".to_owned(),
            }],
            flags: Vec::new(),
            support_chars: Vec::new(),
        },
        profile_sha256: "b".repeat(64),
        entities: vec![
            sword,
            entity(CatalogEntityKind::Item, LANCE, "IID_鉄の槍", "Shared name"),
            skill,
        ],
    };
    archive.sort_indices();
    archive
}

fn unchecked_envelope(archive: &VersionedLanguageCatalogArchive) -> Vec<u8> {
    let payload =
        rkyv::to_bytes::<rkyv::rancor::Error>(archive).expect("serialize malformed fixture");
    let mut bytes = encode_versioned_catalog(&self::archive()).expect("valid header");
    bytes.truncate(HEADER_SIZE);
    bytes[16..24].copy_from_slice(&(payload.len() as u64).to_le_bytes());
    bytes.extend_from_slice(&payload);
    bytes
}

#[test]
fn legacy_display_does_not_grant_selectable_identities() {
    let directory = CatalogDirectory::new();
    let fixture = archive();
    let legacy = rkyv::to_bytes::<rkyv::rancor::Error>(&fixture.catalog).expect("legacy fixture");
    directory.write(&legacy);
    let mut resolver = CatalogResolver::new();
    resolver
        .load_language(&directory.0, "en")
        .expect("legacy display loads");
    assert_eq!(resolver.item_name(SWORD), "Shared name");
    assert_eq!(resolver.skill_name(SKILL), "Battle Blow");
    assert!(resolver.known_item_ids().contains(&SWORD));
    assert!(resolver.known_skill_ids().contains(&SKILL));
    assert!(!resolver.has_verified_entities());
    assert!(resolver.selectable_item_ids().is_empty());
    assert!(resolver.selectable_skill_ids().is_empty());
    assert!(resolver.item_texts(SWORD).is_empty());
    assert!(resolver.skill_texts(SKILL).is_empty());
}

#[test]
fn verified_catalog_preserves_same_name_identities_and_description_sources() {
    let directory = CatalogDirectory::new();
    let fixture = archive();
    directory.write(&encode_versioned_catalog(&fixture).expect("valid entity catalog"));
    let mut resolver = CatalogResolver::new();
    resolver
        .load_language(&directory.0, "en")
        .expect("entity catalog loads");
    assert!(resolver.has_verified_entities());
    assert_eq!(resolver.selectable_item_ids().len(), 2);
    assert!(resolver.selectable_item_ids().contains(&SWORD));
    assert!(resolver.selectable_item_ids().contains(&LANCE));
    assert_eq!(resolver.item_name(SWORD), resolver.item_name(LANCE));
    assert!(resolver.selectable_skill_ids().contains(&SKILL));
    let texts = resolver.item_texts(SWORD);
    let description = texts
        .iter()
        .find(|text| text.role() == "description")
        .expect("item description");
    assert_eq!(description.label(), Some("MIID_H_IronSword"));
    assert_eq!(
        description.plain_text().as_deref(),
        Some("Strength  for one turn.")
    );
    assert_eq!(
        description.render_template("[unresolved]").as_deref(),
        Some("Strength [unresolved] for one turn.")
    );
    assert_eq!(
        description.raw(),
        Some(b"Strength \x0e\x01\0\0\0\x01\0\x05 for one turn.\0".as_slice())
    );
    assert!(description.has_unresolved_controls());
    assert_eq!(description.encoding(), Some(CatalogTextEncoding::Utf8));
    assert_eq!(resolver.item_info(SWORD).expect("sword").kind, "Item");
    assert_eq!(
        resolver.skill_texts(SKILL)[1].plain_text().as_deref(),
        Some("A decisive blow.")
    );
    assert!(resolver.item_texts(0x1720_7E72).is_empty());
}

#[test]
fn switching_back_to_legacy_clears_verified_identity_and_text_state() {
    let directory = CatalogDirectory::new();
    let fixture = archive();
    directory.write(&encode_versioned_catalog(&fixture).expect("valid entity catalog"));
    let mut resolver = CatalogResolver::new();
    resolver
        .load_language(&directory.0, "en")
        .expect("entity catalog loads");
    directory
        .write(&rkyv::to_bytes::<rkyv::rancor::Error>(&fixture.catalog).expect("legacy fixture"));
    resolver
        .load_language(&directory.0, "en")
        .expect("legacy display loads");
    assert!(!resolver.has_verified_entities());
    assert!(resolver.selectable_item_ids().is_empty());
    assert!(resolver.selectable_skill_ids().is_empty());
    assert!(resolver.item_texts(SWORD).is_empty());
    assert_eq!(resolver.item_name(SWORD), "Shared name");
}

#[test]
fn failed_version_or_metadata_load_preserves_active_catalog() {
    let directory = CatalogDirectory::new();
    let fixture = archive();
    let valid = encode_versioned_catalog(&fixture).expect("valid entity catalog");
    directory.write(&valid);
    let mut resolver = CatalogResolver::new();
    resolver
        .load_language(&directory.0, "en")
        .expect("entity catalog loads");
    let fingerprint = resolver.catalog_capabilities().fingerprint();
    let mut unsupported = valid.clone();
    unsupported[8..12].copy_from_slice(&(LANGUAGE_CATALOG_FORMAT_VERSION + 1).to_le_bytes());
    let mut unpublished_version_one = valid.clone();
    unpublished_version_one[8..12].copy_from_slice(&1u32.to_le_bytes());
    let mut truncated = valid.clone();
    truncated.pop();
    let mut missing_metadata = fixture.clone();
    missing_metadata.entities.clear();
    let mut wrong_identity = fixture.clone();
    wrong_identity.entities[0].id = "IID_WRONG_ID".to_owned();
    let mut wrong_name = fixture.clone();
    wrong_name.catalog.items[0].name = "Description mistaken for an item".to_owned();
    let mut wrong_message = fixture.clone();
    let CatalogTextContent::Resolved { message, .. } =
        &mut wrong_message.entities[0].texts[0].content
    else {
        panic!("fixture name is resolved");
    };
    message.raw[0] ^= 1;
    for malformed in [
        unsupported,
        unpublished_version_one,
        truncated,
        unchecked_envelope(&missing_metadata),
        unchecked_envelope(&wrong_identity),
        unchecked_envelope(&wrong_name),
        unchecked_envelope(&wrong_message),
        valid[..8].to_vec(),
    ] {
        directory.write(&malformed);
        assert!(resolver.load_language(&directory.0, "en").is_err());
        assert_eq!(resolver.active_language(), "en");
        assert_eq!(resolver.item_name(SWORD), "Shared name");
        assert!(resolver.has_verified_entities());
        assert!(resolver.selectable_item_ids().contains(&SWORD));
        assert_eq!(resolver.catalog_capabilities().fingerprint(), fingerprint);
        assert_eq!(
            resolver.skill_texts(SKILL)[1].plain_text().as_deref(),
            Some("A decisive blow.")
        );
    }
}

#[test]
fn encoder_rejects_help_aliases_collisions_and_missing_provenance() {
    for (identity, hash) in [
        ("MIID_ShieldsPortrait", 0x1720_7E72),
        ("IID_H_CookingTools", 0x51BB_C3A2),
        ("MSID_H_Mars3", 0x0657_2A0C),
        ("SID_H_Mars3", 0x9A3C_3C3D),
    ] {
        let mut fixture = archive();
        let kind = if identity.contains("SID_") {
            CatalogEntityKind::Skill
        } else {
            CatalogEntityKind::Item
        };
        fixture.entities = vec![entity(kind, hash, identity, "Message content")];
        fixture.catalog.items.clear();
        fixture.catalog.skills.clear();
        match kind {
            CatalogEntityKind::Item => fixture.catalog.items.push(ItemDisplayInfo {
                hash,
                name: "Message content".to_owned(),
                kind: "Item".to_owned(),
            }),
            CatalogEntityKind::Skill => fixture.catalog.skills.push(SkillDisplayInfo {
                hash,
                sid: identity.to_owned(),
                name: "Message content".to_owned(),
            }),
            _ => unreachable!("fixture contains only item and skill message identities"),
        }
        assert!(
            encode_versioned_catalog(&fixture).is_err(),
            "message identity {identity} must be refused"
        );
    }
    let mut duplicate = archive();
    duplicate.entities.push(duplicate.entities[0].clone());
    duplicate
        .catalog
        .items
        .push(duplicate.catalog.items[0].clone());
    duplicate.sort_indices();
    assert!(encode_versioned_catalog(&duplicate).is_err());
    let mut missing_source = archive();
    missing_source.entities[0].sources[0].sha256.clear();
    assert!(encode_versioned_catalog(&missing_source).is_err());
    let mut invalid_profile = archive();
    invalid_profile.profile_sha256 = "B".repeat(64);
    assert!(encode_versioned_catalog(&invalid_profile).is_err());
    let mut duplicate_role = archive();
    duplicate_role.entities[0]
        .texts
        .push(text("name", "SECOND_NAME", "Shared name"));
    assert!(encode_versioned_catalog(&duplicate_role).is_err());
}

#[test]
fn encoder_rejects_unloadable_language_and_support_indices() {
    for language in ["", "common", "../en", "nested/en"] {
        let mut fixture = archive();
        fixture.catalog.lang = language.to_owned();
        assert!(encode_versioned_catalog(&fixture).is_err(), "{language:?}");
    }
    for keys in [["second", "first"], ["same", "same"]] {
        let mut fixture = archive();
        fixture.catalog.support_chars = keys
            .into_iter()
            .map(|key| (key.to_owned(), "Display name".to_owned()))
            .collect();
        let error = encode_versioned_catalog(&fixture)
            .expect_err("invalid support index rejected before publication");
        assert!(error.to_string().contains("support_chars"), "{error}");
    }
}

#[test]
fn missing_localized_name_uses_native_identity_without_losing_candidate() {
    let mut fixture = archive();
    let item = fixture
        .entities
        .iter_mut()
        .find(|entity| entity.hash == SWORD)
        .expect("sword entity");
    item.texts.retain(|text| text.role != "name");
    fixture
        .catalog
        .items
        .iter_mut()
        .find(|item| item.hash == SWORD)
        .expect("sword display")
        .name = "IID_鉄の剣".to_owned();
    let directory = CatalogDirectory::new();
    directory.write(
        &encode_versioned_catalog(&fixture).expect("missing translation preserves identity"),
    );
    let mut resolver = CatalogResolver::new();
    resolver
        .load_language(&directory.0, "en")
        .expect("catalog loads");
    assert_eq!(resolver.item_name(SWORD), "IID_鉄の剣");
    assert!(resolver.selectable_item_ids().contains(&SWORD));
}

#[test]
fn text_roles_retain_each_missing_state_and_reference() {
    let mut fixture = archive();
    let item = fixture
        .entities
        .iter_mut()
        .find(|entity| entity.hash == SWORD)
        .expect("sword");
    item.texts.extend([
        CatalogText {
            role: "optional_help".to_owned(),
            content: CatalogTextContent::NoReference,
        },
        CatalogText {
            role: "enhanced_help".to_owned(),
            content: CatalogTextContent::MissingResource(CatalogMessageReference {
                source_path: "missing.msbt".to_owned(),
                label: "MIID_H_Enhanced".to_owned(),
            }),
        },
        CatalogText {
            role: "command_help".to_owned(),
            content: CatalogTextContent::MissingLabel(CatalogMessageReference {
                source_path: "game.msbt".to_owned(),
                label: "MIID_H_Command".to_owned(),
            }),
        },
        text("empty_help", "MIID_H_Empty", ""),
    ]);
    let directory = CatalogDirectory::new();
    directory.write(&encode_versioned_catalog(&fixture).expect("missing states are valid"));
    let mut resolver = CatalogResolver::new();
    resolver
        .load_language(&directory.0, "en")
        .expect("load catalog");
    let texts = resolver.item_texts(SWORD);
    for (role, state, path, label) in [
        ("optional_help", CatalogTextState::NoReference, None, None),
        (
            "enhanced_help",
            CatalogTextState::MissingResource,
            Some("missing.msbt"),
            Some("MIID_H_Enhanced"),
        ),
        (
            "command_help",
            CatalogTextState::MissingLabel,
            Some("game.msbt"),
            Some("MIID_H_Command"),
        ),
    ] {
        let text = texts
            .iter()
            .find(|text| text.role() == role)
            .expect("text role");
        assert_eq!(text.state(), state);
        assert_eq!(text.source_path(), path);
        assert_eq!(text.label(), label);
        assert_eq!(text.raw(), None);
        assert_eq!(text.encoding(), None);
        assert_eq!(text.plain_text(), None);
        assert_eq!(text.render_template("?"), None);
        assert!(!text.has_unresolved_controls());
    }
    let empty = texts
        .iter()
        .find(|text| text.role() == "empty_help")
        .expect("empty resolved role");
    assert_eq!(empty.state(), CatalogTextState::Resolved);
    assert_eq!(empty.plain_text().as_deref(), Some(""));
    assert_eq!(empty.raw(), Some([0].as_slice()));
}

#[test]
fn unknown_classification_and_explicit_other_are_distinct() {
    let mut fixture = archive();
    fixture
        .entities
        .iter_mut()
        .find(|entity| entity.hash == LANCE)
        .expect("lance")
        .classification = CatalogClassification::Mapped("Item".to_owned());
    let directory = CatalogDirectory::new();
    directory.write(&encode_versioned_catalog(&fixture).expect("classification states valid"));
    let mut resolver = CatalogResolver::new();
    resolver
        .load_language(&directory.0, "en")
        .expect("load classifications");
    assert_eq!(
        resolver.item_classification(SWORD),
        Some(CatalogClassificationRef::Unmapped)
    );
    assert_eq!(
        resolver.item_classification(LANCE),
        Some(CatalogClassificationRef::Mapped(
            fefw_assets::ItemKind::Other
        ))
    );
    assert_eq!(resolver.item_classification(SKILL), None);
    assert_eq!(resolver.item_classification(0), None);
    let mut invalid = fixture.clone();
    invalid
        .catalog
        .items
        .iter_mut()
        .find(|item| item.hash == SWORD)
        .expect("sword display")
        .kind = "Sword".to_owned();
    assert!(encode_versioned_catalog(&invalid).is_err());
    invalid
        .entities
        .iter_mut()
        .find(|entity| entity.hash == SWORD)
        .expect("sword")
        .classification = CatalogClassification::Mapped("Sword".to_owned());
    assert!(encode_versioned_catalog(&invalid).is_ok());
    invalid
        .entities
        .iter_mut()
        .find(|entity| entity.hash == SKILL)
        .expect("skill")
        .classification = CatalogClassification::Mapped("Item".to_owned());
    assert!(encode_versioned_catalog(&invalid).is_err());
}

#[test]
fn source_sets_retain_multiple_rows_and_reject_invalid_provenance() {
    let mut fixture = archive();
    let entity = &mut fixture.entities[0];
    entity.sources.push(CatalogEntitySource {
        path: "GameData/Item_P0.bin".to_owned(),
        sha256: "c".repeat(64),
        byte_len: 512,
        row_offset: 128,
    });
    let directory = CatalogDirectory::new();
    directory.write(&encode_versioned_catalog(&fixture).expect("multiple sources valid"));
    let mut resolver = CatalogResolver::new();
    resolver
        .load_language(&directory.0, "en")
        .expect("load sources");
    let sources = resolver.entity_sources(fixture.entities[0].kind, fixture.entities[0].hash);
    assert_eq!(sources.len(), 2);
    assert_eq!(sources[1].path, "GameData/Item_P0.bin");
    assert_eq!(sources[1].sha256, "c".repeat(64));
    assert_eq!(sources[1].byte_len, 512);
    assert_eq!(sources[1].row_offset, 128);
    for invalid_kind in 0..4 {
        let mut invalid = fixture.clone();
        match invalid_kind {
            0 => invalid.entities[0].sources.clear(),
            1 => {
                let duplicate = invalid.entities[0].sources[0].clone();
                invalid.entities[0].sources.push(duplicate);
            }
            2 => {
                invalid.entities[0].sources[0].row_offset = invalid.entities[0].sources[0].byte_len
            }
            _ => invalid.entities[0].sources[1].path = invalid.entities[0].sources[0].path.clone(),
        }
        assert!(
            encode_versioned_catalog(&invalid).is_err(),
            "invalid provenance case {invalid_kind}"
        );
    }
}

#[test]
fn source_files_have_one_fingerprint_across_entity_definitions() {
    let mut fixture = archive();
    for (index, entity) in fixture.entities.iter_mut().enumerate() {
        entity.sources[0].path = "GameData/Shared.bin".to_owned();
        entity.sources[0].row_offset = 32 + index as u64 * 32;
    }
    let directory = CatalogDirectory::new();
    directory.write(&encode_versioned_catalog(&fixture).expect("distinct rows can share a file"));
    let mut resolver = CatalogResolver::new();
    resolver
        .load_language(&directory.0, "en")
        .expect("load shared source file");
    for entity in &fixture.entities {
        let sources = resolver.entity_sources(entity.kind, entity.hash);
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].path, "GameData/Shared.bin");
        assert_eq!(sources[0].sha256, "a".repeat(64));
        assert_eq!(sources[0].byte_len, 256);
        assert_eq!(sources[0].row_offset, entity.sources[0].row_offset);
    }
    for conflict in ["digest", "length"] {
        let mut invalid = fixture.clone();
        let source = &mut invalid
            .entities
            .last_mut()
            .expect("skill definition")
            .sources[0];
        match conflict {
            "digest" => source.sha256 = "b".repeat(64),
            _ => source.byte_len = 512,
        }
        let error =
            encode_versioned_catalog(&invalid).expect_err("one file cannot have two fingerprints");
        assert!(
            error.to_string().contains("contradictory source file"),
            "{conflict}: {error}"
        );
        directory.write(&unchecked_envelope(&invalid));
        assert!(
            resolver.load_language(&directory.0, "en").is_err(),
            "runtime must reject {conflict} conflicts across domains"
        );
        assert!(resolver.selectable_item_ids().contains(&SWORD));
        assert_eq!(
            resolver.entity_sources(CatalogEntityKind::Skill, SKILL)[0].sha256,
            "a".repeat(64)
        );
    }
}

#[test]
fn source_and_message_paths_reject_normalization_aliases() {
    let directory = CatalogDirectory::new();
    directory.write(&encode_versioned_catalog(&archive()).expect("canonical paths remain valid"));
    let mut resolver = CatalogResolver::new();
    resolver
        .load_language(&directory.0, "en")
        .expect("load canonical paths");
    for path in [
        "",
        "GameData//Item.bin",
        "GameData/./Item.bin",
        "GameData/../Item.bin",
        "./Item.bin",
        "Item.bin/",
        "/Item.bin",
        "GameData\\Item.bin",
    ] {
        let mut invalid = archive();
        invalid.entities[0].sources[0].path = path.to_owned();
        assert!(
            encode_versioned_catalog(&invalid).is_err(),
            "noncanonical source path {path:?}"
        );
        directory.write(&unchecked_envelope(&invalid));
        assert!(
            resolver.load_language(&directory.0, "en").is_err(),
            "runtime source path {path:?}"
        );
        for state in [
            CatalogTextState::MissingResource,
            CatalogTextState::MissingLabel,
            CatalogTextState::Resolved,
        ] {
            let mut invalid = archive();
            let reference = CatalogMessageReference {
                source_path: path.to_owned(),
                label: "HELP_LABEL".to_owned(),
            };
            invalid.entities[0].texts.push(CatalogText {
                role: "path_probe".to_owned(),
                content: match state {
                    CatalogTextState::MissingResource => {
                        CatalogTextContent::MissingResource(reference)
                    }
                    CatalogTextState::MissingLabel => CatalogTextContent::MissingLabel(reference),
                    _ => CatalogTextContent::Resolved {
                        reference,
                        message: CatalogMessage {
                            encoding: CatalogTextEncoding::Utf8,
                            raw: vec![0],
                            tokens: vec![],
                        },
                    },
                },
            });
            assert!(
                encode_versioned_catalog(&invalid).is_err(),
                "noncanonical {state:?} message path {path:?}"
            );
            directory.write(&unchecked_envelope(&invalid));
            assert!(
                resolver.load_language(&directory.0, "en").is_err(),
                "runtime {state:?} message path {path:?}"
            );
        }
    }
    assert_eq!(resolver.item_name(SWORD), "Shared name");
}

#[test]
fn malformed_raw_tokens_are_rejected_before_a_catalog_can_be_loaded() {
    for invalid_kind in 0..5 {
        let mut fixture = archive();
        let CatalogTextContent::Resolved { message, .. } =
            &mut fixture.entities[0].texts[0].content
        else {
            panic!("resolved fixture")
        };
        match invalid_kind {
            0 => {
                message.raw.pop();
            }
            1 => message.raw[0] ^= 1,
            2 => message.tokens = vec![CatalogMessageToken::Text("wrong projection".to_owned())],
            3 => message.tokens = vec![CatalogMessageToken::Text("\u{e}".to_owned())],
            _ => {
                message.tokens = vec![CatalogMessageToken::Control {
                    kind: CatalogControlKind::End,
                    group: 1,
                    tag: 0,
                    payload: vec![1],
                }]
            }
        }
        assert!(
            encode_versioned_catalog(&fixture).is_err(),
            "invalid message case {invalid_kind}"
        );
    }
}

fn identity_hash(identity: &str) -> u32 {
    identity
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
            hash.wrapping_mul(0x100_0000_01b3) ^ u64::from(byte)
        }) as u32
}

#[test]
fn verified_classes_include_ascii_and_missing_names_without_legacy_heuristics() {
    let mut fixture = archive();
    for identity in ["JID_ASCII", "JID_ASCII_VARIANT", "JID_NoTranslation"] {
        let name = if identity == "JID_NoTranslation" {
            identity
        } else {
            "Same class name"
        };
        let hash = identity_hash(identity);
        let mut definition = entity(CatalogEntityKind::Job, hash, identity, name);
        if identity == "JID_NoTranslation" {
            definition.texts = vec![CatalogText {
                role: "name".to_owned(),
                content: CatalogTextContent::NoReference,
            }];
        }
        fixture.entities.push(definition);
        fixture
            .catalog
            .jobs
            .push(fefw_assets::catalog::JobDisplayInfo {
                hash,
                jid: identity.to_owned(),
                name: name.to_owned(),
                kind: "unknown".to_owned(),
            });
    }
    fixture.sort_indices();
    let directory = CatalogDirectory::new();
    directory.write(&encode_versioned_catalog(&fixture).expect("native ASCII classes valid"));
    let mut resolver = CatalogResolver::new();
    resolver
        .load_language(&directory.0, "en")
        .expect("load classes");
    let choices = resolver.class_choices();
    assert_eq!(choices.len(), 3);
    assert_eq!(
        choices
            .iter()
            .filter(|choice| choice.name == "Same class name")
            .count(),
        2
    );
    assert!(
        choices
            .iter()
            .any(|choice| choice.jid == "JID_NoTranslation" && choice.name == choice.jid)
    );
}

#[test]
fn verified_characters_require_both_unit_definitions_and_support_proof() {
    let mut fixture = archive();
    for identity in ["PID_Playable", "PID_Enemy"] {
        let hash = identity_hash(identity);
        fixture
            .entities
            .push(entity(CatalogEntityKind::Unit, hash, identity, identity));
        fixture
            .catalog
            .units
            .push(fefw_assets::catalog::UnitDisplayInfo {
                hash,
                pid: identity.to_owned(),
                name: identity.to_owned(),
                kind: "unknown".to_owned(),
            });
    }
    fixture.sort_indices();
    let directory = CatalogDirectory::new();
    directory.write(&encode_versioned_catalog(&fixture).expect("native units valid"));
    let mut resolver = CatalogResolver::new();
    resolver
        .load_language(&directory.0, "en")
        .expect("load without support proof");
    assert!(resolver.character_choices().is_empty());
    let mut common = fefw_assets::catalog::CommonCatalogArchive {
        format_version: fefw_assets::catalog::COMMON_CATALOG_FORMAT_VERSION,
        support_pairs: vec![],
        support_point_characters: vec![],
        support_char_pids: vec![
            ("Playable".to_owned(), identity_hash("PID_Playable")),
            ("NotDefined".to_owned(), identity_hash("PID_Missing")),
        ],
    };
    common.sort_indices();
    fs::create_dir(directory.0.join("common")).expect("common directory");
    fs::write(
        directory.0.join("common/common.rkyv"),
        rkyv::to_bytes::<rkyv::rancor::Error>(&common).expect("encode support proof"),
    )
    .expect("write common");
    resolver
        .load_language(&directory.0, "en")
        .expect("load with support proof");
    let choices = resolver.character_choices();
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0].pid, "PID_Playable");
}

#[test]
fn name_templates_validate_and_render_controls_in_both_utf16_orders() {
    for encoding in [CatalogTextEncoding::Utf16Le, CatalogTextEncoding::Utf16Be] {
        let mut raw = Vec::new();
        for word in [
            0x5263u16, 0x0e, 0x1234, 0x5678, 2, 0, 0x0f, 0x1234, 0x5678, 0x8aac, 0,
        ] {
            raw.extend_from_slice(&if encoding == CatalogTextEncoding::Utf16Le {
                word.to_le_bytes()
            } else {
                word.to_be_bytes()
            });
        }
        let message = CatalogMessage {
            encoding,
            raw: raw.clone(),
            tokens: vec![
                CatalogMessageToken::Text("剣".to_owned()),
                CatalogMessageToken::Control {
                    kind: CatalogControlKind::Start,
                    group: 0x1234,
                    tag: 0x5678,
                    payload: vec![0, 0],
                },
                CatalogMessageToken::Control {
                    kind: CatalogControlKind::End,
                    group: 0x1234,
                    tag: 0x5678,
                    payload: vec![],
                },
                CatalogMessageToken::Text("説".to_owned()),
            ],
        };
        assert_eq!(message.plain_text(), "剣説");
        assert_eq!(message.render_template("[?]"), "剣[?][?]説");
        assert!(message.has_unresolved_controls());
        let mut fixture = archive();
        let item = fixture
            .entities
            .iter_mut()
            .find(|entity| entity.hash == SWORD)
            .expect("sword");
        item.texts[0].content = CatalogTextContent::Resolved {
            reference: CatalogMessageReference {
                source_path: "game.msbt".to_owned(),
                label: "MIID_Name".to_owned(),
            },
            message,
        };
        fixture
            .catalog
            .items
            .iter_mut()
            .find(|item| item.hash == SWORD)
            .expect("display")
            .name = "剣説".to_owned();
        let directory = CatalogDirectory::new();
        directory.write(&encode_versioned_catalog(&fixture).expect("UTF16 name tokens valid"));
        let mut resolver = CatalogResolver::new();
        resolver
            .load_language(&directory.0, "en")
            .expect("load UTF16 name");
        let names = resolver.item_texts(SWORD);
        let name = names
            .iter()
            .find(|text| text.role() == "name")
            .expect("name role");
        assert_eq!(name.plain_text().as_deref(), Some("剣説"));
        assert_eq!(name.render_template("[?]").as_deref(), Some("剣[?][?]説"));
        assert_eq!(name.raw(), Some(raw.as_slice()));
        assert_eq!(name.encoding(), Some(encoding));
    }
}
