use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use fefw_assets::catalog::{CatalogClassificationRef, CatalogEntityKind, CatalogTextState};
use fefw_assets::{CatalogResolver, ItemKind};
use fefw_core::infra::hash::id_hash;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

const ITEM_ID: &str = "IID_盾たちの肖像画";
const VARIANT_ID: &str = "IID_盾たちの肖像画_別品";
const SKILL_ID: &str = "SID_試験技能";

struct Fixture {
    root: PathBuf,
    rom: PathBuf,
    output: PathBuf,
    profile_path: PathBuf,
    profile: Value,
}

impl Fixture {
    fn new() -> Self {
        let number = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "fefw_record_extraction_{}_{}",
            std::process::id(),
            number
        ));
        fs::create_dir(&root).expect("create isolated extraction fixture");
        let rom = root.join("romfs");
        let output = root.join("out");
        fs::create_dir_all(rom.join("GameData")).expect("create GameData");
        fs::create_dir_all(&output).expect("create output directory");
        let mut fixture = Self {
            profile_path: root.join("profile.json"),
            root,
            rom,
            output,
            profile: json!({"format_version": 1, "tables": []}),
        };
        fixture.replace_items(&[ITEM_ID, VARIANT_ID]);
        fixture.add_table(
            "GameData/Skill.bin",
            "skill",
            "Skill.msbt",
            &[(SKILL_ID, "MSID_TestSkill", "MSID_H_TestSkill")],
        );
        for language in ["en", "zh"] {
            let directory = fixture.rom.join("Msg").join(language);
            fs::create_dir_all(&directory).expect("create language messages");
            let (name, alternate, skill_name, before, after) = if language == "zh" {
                (
                    "盾的肖像画",
                    "另一幅肖像画的说明。",
                    "试验技能",
                    "一回合力量",
                    "增加。",
                )
            } else {
                (
                    "Shield Portrait",
                    "A different portrait.",
                    "Test Skill",
                    "Gain ",
                    " strength for one turn.",
                )
            };
            let mut items = vec![
                ("MIID_ShieldsPortrait", terminated(name)),
                ("MIID_H_ShieldsPortrait", controlled_text(before, after)),
                ("MIID_H_ShieldsPortraitVariant", terminated(alternate)),
                ("MIID_Unreferenced", terminated("Unused name")),
                ("MIID_H_Unreferenced", terminated("Unused help text.")),
            ];
            let mut skills = vec![
                ("MSID_TestSkill", terminated(skill_name)),
                ("MSID_H_TestSkill", controlled_text("Effect ", " remains.")),
            ];
            if language == "zh" {
                items.reverse();
                skills.reverse();
            }
            fs::write(directory.join("Item.msbt"), msbt(&items)).expect("write item messages");
            fs::write(directory.join("Skill.msbt"), msbt(&skills)).expect("write skill messages");
        }
        fixture.write_profile();
        fixture
    }

    fn replace_items(&mut self, ids: &[&str]) {
        self.profile["tables"]
            .as_array_mut()
            .expect("table array")
            .retain(|table| table["kind"] != "item");
        let rows: Vec<_> = ids
            .iter()
            .enumerate()
            .map(|(index, id)| {
                (
                    *id,
                    "MIID_ShieldsPortrait",
                    if index == 0 {
                        "MIID_H_ShieldsPortrait"
                    } else {
                        "MIID_H_ShieldsPortraitVariant"
                    },
                )
            })
            .collect();
        self.add_table("GameData/Item.bin", "item", "Item.msbt", &rows);
    }

    fn add_table(&mut self, path: &str, kind: &str, messages: &str, rows: &[(&str, &str, &str)]) {
        let (bytes, layout) = game_table(rows);
        fs::write(self.rom.join(path), &bytes).expect("write descriptor-backed table");
        let categories = if kind == "item" {
            json!([{"raw_kind": 13, "raw_usage": 26, "category": "Shield"}])
        } else {
            json!([])
        };
        self.profile["tables"].as_array_mut().expect("table array").push(json!({
            "path": path,
            "sha256": Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect::<String>(),
            "kind": kind,
            "layout": layout,
            "texts": [
                {"field": "FixtureName", "role": "name", "message_file": messages},
                {"field": "FixtureHelp", "role": "help", "message_file": messages}
            ],
            "raw_kind_field": "FixtureKind",
            "raw_usage_field": "FixtureUsage",
            "item_categories": categories,
            "merge": "unique"
        }));
    }

    fn write_profile(&self) {
        fs::write(
            &self.profile_path,
            serde_json::to_vec(&self.profile).expect("serialize profile"),
        )
        .expect("write profile");
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_fefw-extractor"));
        command
            .arg("extract")
            .arg("--rom")
            .arg(&self.rom)
            .arg("--out")
            .arg(&self.output)
            .env("RUST_LOG", "fefw_extractor=info")
            .env("NO_COLOR", "1");
        command
    }

    fn extract(&self, language: Option<&str>) -> Output {
        let mut command = self.command();
        command.arg("--profile").arg(&self.profile_path);
        if let Some(language) = language {
            command.arg("--lang").arg(language);
        }
        command.output().expect("run extractor")
    }

    fn resolver(&self, language: &str) -> CatalogResolver {
        let mut resolver = CatalogResolver::new();
        resolver
            .load_language(&self.output, language)
            .expect("load extracted catalog");
        resolver
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn log(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn terminated(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

fn controlled_text(before: &str, after: &str) -> Vec<u8> {
    let mut bytes = before.as_bytes().to_vec();
    bytes.extend_from_slice(&[0x0E, 4, 0, 2, 0, 4, 0, 0, 7, 0, 9]);
    bytes.extend_from_slice(after.as_bytes());
    bytes.push(0);
    bytes
}

fn push_string(bytes: &mut Vec<u8>, text: &str) -> u64 {
    let pointer = u64::try_from(bytes.len() - 32).expect("fixture pointer fits");
    bytes.extend_from_slice(text.as_bytes());
    bytes.push(0);
    pointer
}

fn set_pointer(bytes: &mut [u8], offset: usize, pointer: u64) {
    bytes[offset..offset + 8].copy_from_slice(&pointer.to_le_bytes());
}

fn game_table(rows: &[(&str, &str, &str)]) -> (Vec<u8>, Value) {
    let row_start = 160;
    let row_size = 48;
    let string_start = row_start + row_size * rows.len();
    let mut bytes = vec![0; string_start];
    for (index, (name, field_type, width, offset)) in [
        ("FixtureName", "fixture_message_ref", 8_i32, 24_i32),
        ("FixtureHelp", "fixture_message_ref", 8, 32),
        ("FixtureKind", "u8", 1, 40),
        ("FixtureUsage", "u8", 1, 41),
    ]
    .into_iter()
    .enumerate()
    {
        let descriptor = 32 + index * 32;
        let name_pointer = push_string(&mut bytes, name);
        let type_pointer = push_string(&mut bytes, field_type);
        set_pointer(&mut bytes, descriptor, name_pointer);
        set_pointer(&mut bytes, descriptor + 8, type_pointer);
        bytes[descriptor + 24..descriptor + 28].copy_from_slice(&width.to_le_bytes());
        bytes[descriptor + 28..descriptor + 32].copy_from_slice(&offset.to_le_bytes());
    }
    for (index, (id, name, help)) in rows.iter().enumerate() {
        let row = row_start + index * row_size;
        let id_pointer = push_string(&mut bytes, id);
        let name_pointer = push_string(&mut bytes, name);
        let help_pointer = push_string(&mut bytes, help);
        set_pointer(&mut bytes, row + 8, id_pointer);
        set_pointer(&mut bytes, row + 24, name_pointer);
        set_pointer(&mut bytes, row + 32, help_pointer);
        bytes[row + 40] = 13;
        bytes[row + 41] = 26;
    }
    for unrelated in [
        "IID_ShieldsPortrait",
        "IID_H_ShieldsPortrait",
        "SID_H_TestSkill",
    ] {
        push_string(&mut bytes, unrelated);
    }
    let layout = json!({
        "descriptor_range": {"start": 32, "end": row_start},
        "row_range": {"start": row_start, "end": string_start},
        "row_size": row_size,
        "row_count": rows.len(),
        "string_range": {"start": string_start, "end": bytes.len()},
        "pointer_base": 32,
        "key_offset": 8,
        "string_types": ["fixture_message_ref"]
    });
    (bytes, layout)
}

fn msbt(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let count = u32::try_from(entries.len()).expect("fixture count");
    let mut labels = Vec::new();
    labels.extend_from_slice(&1_u32.to_le_bytes());
    labels.extend_from_slice(&count.to_le_bytes());
    labels.extend_from_slice(&12_u32.to_le_bytes());
    for (index, (label, _)) in entries.iter().enumerate().rev() {
        labels.push(u8::try_from(label.len()).expect("fixture label length"));
        labels.extend_from_slice(label.as_bytes());
        labels.extend_from_slice(&u32::try_from(index).expect("fixture index").to_le_bytes());
    }
    let mut texts = Vec::new();
    texts.extend_from_slice(&count.to_le_bytes());
    let mut offset = 4 + entries.len() * 4;
    for (_, message) in entries {
        texts.extend_from_slice(&u32::try_from(offset).expect("fixture offset").to_le_bytes());
        offset += message.len();
    }
    for (_, message) in entries {
        texts.extend_from_slice(message);
    }
    let mut bytes = vec![0; 32];
    bytes[..8].copy_from_slice(b"MsgStdBn");
    bytes[8..10].copy_from_slice(&[0xFF, 0xFE]);
    bytes[0x0D] = 3;
    bytes[0x0E..0x10].copy_from_slice(&2_u16.to_le_bytes());
    for (tag, body) in [(b"LBL1", labels), (b"TXT2", texts)] {
        bytes.extend_from_slice(tag);
        bytes.extend_from_slice(
            &u32::try_from(body.len())
                .expect("fixture section size")
                .to_le_bytes(),
        );
        bytes.extend_from_slice(&[0; 8]);
        bytes.extend_from_slice(&body);
        bytes.resize(bytes.len().next_multiple_of(16), 0xAB);
    }
    let length = u32::try_from(bytes.len()).expect("fixture file size");
    bytes[0x12..0x16].copy_from_slice(&length.to_le_bytes());
    bytes
}

fn existing_output(fixture: &Fixture) -> PathBuf {
    let language = fixture.output.join("en");
    fs::create_dir_all(&language).expect("create existing output");
    let path = language.join("catalog.rkyv");
    fs::write(&path, b"previous archive must survive").expect("write existing output");
    path
}

fn assert_preserved(path: &Path) {
    assert_eq!(
        fs::read(path).expect("read existing output"),
        b"previous archive must survive"
    );
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn extraction_report(fixture: &Fixture, language: &str) -> (PathBuf, Value) {
    let directory = fixture.output.join(language);
    let catalog = fs::read(directory.join("catalog.rkyv")).expect("read generated archive");
    let path = directory.join(format!("extraction-report-{}.json", digest(&catalog)));
    let report =
        serde_json::from_slice(&fs::read(&path).expect("matching extraction report exists"))
            .expect("report is valid JSON");
    (path, report)
}

fn report_input<'report>(report: &'report Value, path: &str) -> &'report Value {
    report["inputs"]
        .as_array()
        .expect("report inputs array")
        .iter()
        .find(|input| input["path"] == path)
        .unwrap_or_else(|| panic!("missing report input {path}"))
}

#[test]
fn null_missing_resource_missing_label_and_empty_messages_stay_distinct() {
    let mut fixture = Fixture::new();
    let source_path = fixture.rom.join("GameData/Item.bin");
    let mut bytes = fs::read(&source_path).expect("read table");
    set_pointer(&mut bytes, 192, 0);
    fs::write(&source_path, &bytes).expect("write null help pointer");
    fixture.profile["tables"][0]["sha256"] = digest(&bytes).into();
    fixture.profile["tables"][1]["texts"][1]["message_file"] = "AbsentSkill.msbt".into();
    fixture.write_profile();
    fs::write(
        fixture.rom.join("Msg/en/Item.msbt"),
        msbt(&[("MIID_ShieldsPortrait", terminated(""))]),
    )
    .expect("write resolved empty name without help label");
    let result = fixture.extract(Some("en"));
    assert!(result.status.success(), "{}", log(&result));
    let resolver = fixture.resolver("en");
    let first = resolver.item_texts(id_hash(ITEM_ID));
    let no_reference = first
        .iter()
        .find(|text| text.role() == "help")
        .expect("null role retained");
    assert_eq!(no_reference.state(), CatalogTextState::NoReference);
    assert_eq!(no_reference.label(), None);
    assert_eq!(no_reference.source_path(), None);
    assert_eq!(no_reference.raw(), None);
    let empty_name = first
        .iter()
        .find(|text| text.role() == "name")
        .expect("name role retained");
    assert_eq!(empty_name.state(), CatalogTextState::Resolved);
    assert_eq!(empty_name.plain_text().as_deref(), Some(""));
    assert_eq!(empty_name.raw(), Some([0].as_slice()));
    assert_eq!(resolver.item_name(id_hash(ITEM_ID)), ITEM_ID);
    let second = resolver.item_texts(id_hash(VARIANT_ID));
    let missing_label = second
        .iter()
        .find(|text| text.role() == "help")
        .expect("unresolved label retained");
    assert_eq!(missing_label.state(), CatalogTextState::MissingLabel);
    assert_eq!(missing_label.label(), Some("MIID_H_ShieldsPortraitVariant"));
    assert_eq!(missing_label.source_path(), Some("Item.msbt"));
    assert_eq!(missing_label.plain_text(), None);
    let skill = resolver.skill_texts(id_hash(SKILL_ID));
    let missing_resource = skill
        .iter()
        .find(|text| text.role() == "help")
        .expect("unresolved resource retained");
    assert_eq!(missing_resource.state(), CatalogTextState::MissingResource);
    assert_eq!(missing_resource.label(), Some("MSID_H_TestSkill"));
    assert_eq!(missing_resource.source_path(), Some("AbsentSkill.msbt"));
    let (_, report) = extraction_report(&fixture, "en");
    assert_eq!(report["roles"]["help"]["no_reference"], 1);
    assert_eq!(report["roles"]["help"]["missing_label"], 1);
    assert_eq!(report["roles"]["help"]["missing_resource"], 1);
    assert_eq!(report["roles"]["name"]["empty_resolved"], 2);
    assert_eq!(
        report_input(&report, "Msg/en/AbsentSkill.msbt")["state"]["status"],
        "missing"
    );
}

#[test]
fn absent_text_bindings_and_empty_label_table_remain_queryable() {
    let mut fixture = Fixture::new();
    fixture.profile["tables"][0]["texts"] = json!([]);
    fixture.write_profile();
    fs::write(fixture.rom.join("Msg/en/Skill.msbt"), msbt(&[])).expect("write empty label table");
    let result = fixture.extract(Some("en"));
    assert!(result.status.success(), "{}", log(&result));
    let resolver = fixture.resolver("en");
    let texts = resolver.item_texts(id_hash(ITEM_ID));
    for role in ["name", "description"] {
        let text = texts
            .iter()
            .find(|text| text.role() == role)
            .expect("unbound role recorded");
        assert_eq!(text.state(), CatalogTextState::NoReference);
    }
    let texts = resolver.skill_texts(id_hash(SKILL_ID));
    for role in ["name", "help"] {
        let text = texts
            .iter()
            .find(|text| text.role() == role)
            .expect("missing label recorded");
        assert_eq!(text.state(), CatalogTextState::MissingLabel);
    }
    assert_eq!(resolver.selectable_item_ids().len(), 2);
    assert_eq!(resolver.selectable_skill_ids().len(), 1);
}

#[test]
fn mapped_other_is_distinct_from_unmapped_in_catalog_and_report() {
    let mut fixture = Fixture::new();
    fixture.profile["tables"][0]["item_categories"][0]["category"] = "Item".into();
    fixture.write_profile();
    let result = fixture.extract(Some("en"));
    assert!(result.status.success(), "{}", log(&result));
    let resolver = fixture.resolver("en");
    assert_eq!(
        resolver.item_classification(id_hash(ITEM_ID)),
        Some(CatalogClassificationRef::Mapped(ItemKind::Other))
    );
    let (mapped_report_path, mapped_report) = extraction_report(&fixture, "en");
    assert_eq!(mapped_report["classifications"]["mapped"]["Item"], 2);
    assert_eq!(mapped_report["classifications"]["unmapped"], 0);
    let mapped_report_bytes = fs::read(&mapped_report_path).expect("mapped report bytes");
    fixture.profile["tables"][0]["item_categories"] = json!([]);
    fixture.write_profile();
    let result = fixture.extract(Some("en"));
    assert!(result.status.success(), "{}", log(&result));
    let resolver = fixture.resolver("en");
    assert_eq!(
        resolver.item_classification(id_hash(ITEM_ID)),
        Some(CatalogClassificationRef::Unmapped)
    );
    let (unmapped_path, unmapped_report) = extraction_report(&fixture, "en");
    assert_ne!(mapped_report_path, unmapped_path);
    assert_eq!(unmapped_report["classifications"]["unmapped"], 2);
    assert_eq!(
        fs::read(mapped_report_path).expect("old report retained"),
        mapped_report_bytes
    );
}

#[test]
fn compressed_source_digests_and_reports_are_reproducible() {
    let mut fixture = Fixture::new();
    let source_path = fixture.rom.join("Msg/en/Item.msbt");
    let original = fs::read(&source_path).expect("read message source");
    let compressed = zstd::encode_all(original.as_slice(), 3).expect("compress message source");
    fs::write(fixture.rom.join("Msg/en/Item.msbt.zst"), &compressed)
        .expect("write compressed source");
    fs::remove_file(source_path).expect("remove uncompressed source");
    for text in fixture.profile["tables"][0]["texts"]
        .as_array_mut()
        .expect("text bindings")
    {
        text["message_file"] = "Item.msbt.zst".into();
    }
    fixture.write_profile();
    let result = fixture.extract(Some("en"));
    assert!(result.status.success(), "{}", log(&result));
    let (report_path, report) = extraction_report(&fixture, "en");
    let catalog_path = fixture.output.join("en/catalog.rkyv");
    let catalog_bytes = fs::read(&catalog_path).expect("catalog bytes");
    let report_bytes = fs::read(&report_path).expect("report bytes");
    assert_eq!(report["format_version"], 1);
    assert_eq!(report["language"], "en");
    assert_eq!(
        report["profile_sha256"],
        digest(&fs::read(&fixture.profile_path).expect("profile bytes"))
    );
    assert_eq!(report["catalog_sha256"], digest(&catalog_bytes));
    assert_eq!(report["generator"]["version"], env!("CARGO_PKG_VERSION"));
    assert!(report["generator"].get("revision").is_some());
    assert!(report["generator"].get("dirty").is_some());
    assert_eq!(report["entity_counts"]["item"], 2);
    assert_eq!(report["entity_counts"]["skill"], 1);
    let input = report_input(&report, "Msg/en/Item.msbt.zst");
    assert_eq!(input["kind"], "message");
    assert_eq!(input["state"]["status"], "present");
    assert_eq!(
        input["state"]["byte_len"],
        u64::try_from(compressed.len()).expect("compressed size")
    );
    assert_eq!(input["state"]["sha256"], digest(&compressed));
    assert_ne!(input["state"]["sha256"], digest(&original));
    let table = fs::read(fixture.rom.join("GameData/Item.bin")).expect("table bytes");
    let input = report_input(&report, "GameData/Item.bin");
    assert_eq!(input["kind"], "table");
    assert_eq!(
        input["state"]["byte_len"],
        u64::try_from(table.len()).expect("table size")
    );
    assert_eq!(input["state"]["sha256"], digest(&table));
    assert_eq!(report["roles"]["help"]["resolved"], 3);
    assert_eq!(report["roles"]["help"]["unresolved_controls"], 2);
    assert_eq!(report["roles"]["description"]["no_reference"], 3);
    assert_eq!(report["classifications"]["mapped"]["Shield"], 2);
    assert_eq!(report["classifications"]["unmapped"], 0);
    let repeated = fixture.extract(Some("en"));
    assert!(repeated.status.success(), "{}", log(&repeated));
    assert_eq!(
        fs::read(&report_path).expect("repeated report"),
        report_bytes
    );
    assert_eq!(
        fs::read(&catalog_path).expect("repeated catalog"),
        catalog_bytes
    );
    assert_eq!(
        fs::read_dir(fixture.output.join("en"))
            .expect("output files")
            .count(),
        2
    );
}

#[test]
fn identical_records_keep_one_identity_and_all_contributing_sources() {
    let mut fixture = Fixture::new();
    fixture.add_table(
        "GameData/Item_P1.bin",
        "item",
        "Item.msbt",
        &[(ITEM_ID, "MIID_ShieldsPortrait", "MIID_H_ShieldsPortrait")],
    );
    fixture.write_profile();
    let result = fixture.extract(Some("en"));
    assert!(result.status.success(), "{}", log(&result));
    let resolver = fixture.resolver("en");
    assert_eq!(resolver.selectable_item_ids().len(), 2);
    let sources = resolver.entity_sources(CatalogEntityKind::Item, id_hash(ITEM_ID));
    assert_eq!(
        sources.iter().map(|source| source.path).collect::<Vec<_>>(),
        ["GameData/Item.bin", "GameData/Item_P1.bin"]
    );
    for source in sources {
        let bytes = fs::read(fixture.rom.join(source.path)).expect("source table");
        assert_eq!(source.sha256, digest(&bytes));
        assert_eq!(
            source.byte_len,
            u64::try_from(bytes.len()).expect("source byte length")
        );
        assert_eq!(source.row_offset, 160);
    }
    let (_, report) = extraction_report(&fixture, "en");
    assert_eq!(report["merges"].as_array().expect("merge records").len(), 1);
    assert_eq!(report["merges"][0]["kind"], "item");
    assert_eq!(report["merges"][0]["id"], ITEM_ID);
    assert_eq!(report["merges"][0]["action"], "coalesced");
    assert_eq!(report["merges"][0]["previous_path"], "GameData/Item.bin");
    assert_eq!(report["merges"][0]["incoming_path"], "GameData/Item_P1.bin");
    for path in ["GameData/Item.bin", "GameData/Item_P1.bin"] {
        assert_eq!(
            report_input(&report, path)["state"]["sha256"],
            digest(&fs::read(fixture.rom.join(path)).expect("contributing source"))
        );
    }
}

#[test]
fn noncanonical_resource_paths_fail_before_catalog_or_report_publication() {
    for path in [
        "nested//Item.msbt",
        "nested/./Item.msbt",
        "nested/Item.msbt/",
    ] {
        for field in ["table", "message"] {
            let mut fixture = Fixture::new();
            if field == "table" {
                fixture.profile["tables"][0]["path"] = path.into();
            } else {
                fixture.profile["tables"][0]["texts"][0]["message_file"] = path.into();
            }
            fixture.write_profile();
            let output = fixture.extract(Some("en"));
            assert!(!output.status.success(), "accepted {field} path {path}");
            assert!(
                log(&output).contains("canonical relative path"),
                "{}",
                log(&output)
            );
            assert_eq!(
                fs::read_dir(&fixture.output)
                    .expect("output remains empty")
                    .count(),
                0
            );
        }
    }
    for directory in ["USen//", "USen/.", "USen/"] {
        let mut fixture = Fixture::new();
        fixture.profile["language_directories"] = json!({"en": directory});
        fixture.write_profile();
        let output = fixture.extract(Some("en"));
        assert!(
            !output.status.success(),
            "accepted language directory {directory}"
        );
        assert!(
            log(&output).contains("safe language/directory components"),
            "{}",
            log(&output)
        );
        assert_eq!(
            fs::read_dir(&fixture.output)
                .expect("output remains empty")
                .count(),
            0
        );
    }
}

#[test]
fn canonical_nested_message_paths_pass_extraction_and_installed_validation() {
    let mut fixture = Fixture::new();
    for language in ["en", "zh"] {
        let directory = fixture.rom.join("Msg").join(language);
        fs::create_dir(directory.join("nested")).expect("nested message directory");
        fs::rename(
            directory.join("Item.msbt"),
            directory.join("nested/Item.msbt"),
        )
        .expect("move message to canonical nested path");
    }
    for text in fixture.profile["tables"][0]["texts"]
        .as_array_mut()
        .expect("text bindings")
    {
        text["message_file"] = "nested/Item.msbt".into();
    }
    fixture.write_profile();
    let output = fixture.extract(None);
    assert!(output.status.success(), "{}", log(&output));
    let common = fefw_assets::catalog::CommonCatalogArchive {
        format_version: fefw_assets::catalog::COMMON_CATALOG_FORMAT_VERSION,
        support_pairs: Vec::new(),
        support_point_characters: Vec::new(),
        support_char_pids: Vec::new(),
    };
    fs::create_dir(fixture.output.join("common")).expect("common directory");
    fs::write(
        fixture.output.join("common/common.rkyv"),
        rkyv::to_bytes::<rkyv::rancor::Error>(&common).expect("serialize common fixture"),
    )
    .expect("write common fixture");
    let verified = Command::new(env!("CARGO_BIN_EXE_fefw-extractor"))
        .args(["data", "verify", "--data"])
        .arg(&fixture.output)
        .output()
        .expect("verify extracted staging tree");
    assert!(verified.status.success(), "{}", log(&verified));
    for language in ["en", "zh"] {
        let (_, report) = extraction_report(&fixture, language);
        let path = format!("Msg/{language}/nested/Item.msbt");
        assert_eq!(report_input(&report, &path)["state"]["status"], "present");
    }
    let (report_path, mut report) = extraction_report(&fixture, "en");
    report["inputs"]
        .as_array_mut()
        .expect("source inventory")
        .push(json!({
            "kind": "message", "path": "Msg/en/nested//Item.msbt", "state": {"status": "missing"}
        }));
    fs::write(
        &report_path,
        serde_json::to_vec(&report).expect("serialize noncanonical report"),
    )
    .expect("write noncanonical source spelling");
    let rejected = Command::new(env!("CARGO_BIN_EXE_fefw-extractor"))
        .args(["data", "verify", "--data"])
        .arg(&fixture.output)
        .output()
        .expect("validate noncanonical report");
    assert!(!rejected.status.success());
    assert!(
        log(&rejected).contains("invalid or duplicate input source"),
        "{}",
        log(&rejected)
    );
}

#[test]
fn record_identities_and_text_roles_survive_language_order_changes() {
    let fixture = Fixture::new();
    let result = fixture.extract(None);
    assert!(result.status.success(), "{}", log(&result));
    assert!(log(&result).contains("extraction diagnostics summary"));
    let english = fixture.resolver("en");
    let chinese = fixture.resolver("zh");
    assert!(english.has_verified_entities());
    assert_eq!(english.selectable_item_ids(), chinese.selectable_item_ids());
    assert_eq!(
        english.selectable_skill_ids(),
        chinese.selectable_skill_ids()
    );
    assert_eq!(english.selectable_item_ids().len(), 2);
    assert_eq!(english.selectable_skill_ids().len(), 1);
    for id in [ITEM_ID, VARIANT_ID] {
        assert!(english.selectable_item_ids().contains(&id_hash(id)));
        assert_eq!(english.item_name(id_hash(id)), "Shield Portrait");
        assert_eq!(chinese.item_name(id_hash(id)), "盾的肖像画");
    }
    for invalid in [
        "MIID_ShieldsPortrait",
        "IID_ShieldsPortrait",
        "IID_H_ShieldsPortrait",
        "MIID_H_ShieldsPortrait",
    ] {
        assert!(
            !english.known_item_ids().contains(&id_hash(invalid)),
            "message/alias leaked: {invalid}"
        );
    }
    assert!(
        !english
            .known_skill_ids()
            .contains(&id_hash("MSID_TestSkill"))
    );
    assert!(
        !english
            .known_skill_ids()
            .contains(&id_hash("SID_H_TestSkill"))
    );
    assert_eq!(english.skill_name(id_hash(SKILL_ID)), "Test Skill");
    assert_eq!(chinese.skill_name(id_hash(SKILL_ID)), "试验技能");
    assert_eq!(
        english
            .item_info(id_hash(ITEM_ID))
            .expect("item metadata")
            .item_kind(),
        ItemKind::Shield
    );
    let item_texts = english.item_texts(id_hash(ITEM_ID));
    let help = item_texts
        .iter()
        .find(|text| text.role() == "help")
        .expect("item help");
    assert_eq!(help.label(), Some("MIID_H_ShieldsPortrait"));
    assert_eq!(help.state(), CatalogTextState::Resolved);
    assert_eq!(
        help.raw(),
        Some(controlled_text("Gain ", " strength for one turn.").as_slice())
    );
    assert!(help.has_unresolved_controls());
    assert_eq!(
        help.plain_text().as_deref(),
        Some("Gain  strength for one turn.")
    );
    assert_eq!(
        help.render_template("<unknown>").as_deref(),
        Some("Gain <unknown> strength for one turn.")
    );
    let skill_texts = english.skill_texts(id_hash(SKILL_ID));
    let help = skill_texts
        .iter()
        .find(|text| text.role() == "help")
        .expect("skill help");
    assert_eq!(
        help.raw(),
        Some(controlled_text("Effect ", " remains.").as_slice())
    );
    assert!(help.has_unresolved_controls());
}

#[test]
fn changed_source_fingerprint_rejects_extraction_without_replacing_output() {
    let fixture = Fixture::new();
    let output = existing_output(&fixture);
    fs::write(
        fixture.rom.join("GameData/Item.bin"),
        b"different game build",
    )
    .expect("replace source with another version");
    let result = fixture.extract(Some("en"));
    assert!(!result.status.success());
    assert!(
        log(&result).contains("source fingerprint mismatch"),
        "{}",
        log(&result)
    );
    assert_preserved(&output);
}

#[test]
fn message_and_help_keys_cannot_be_native_item_records() {
    for id in ["MIID_ShieldsPortrait", "IID_H_ShieldsPortrait"] {
        let mut fixture = Fixture::new();
        fixture.replace_items(&[id]);
        fixture.write_profile();
        let output = existing_output(&fixture);
        let result = fixture.extract(Some("en"));
        assert!(!result.status.success(), "accepted {id}");
        assert!(
            log(&result).contains("not a native entity identity"),
            "{}",
            log(&result)
        );
        assert_preserved(&output);
    }
}

#[test]
fn message_keys_cannot_be_native_skill_records() {
    let mut fixture = Fixture::new();
    fixture.profile["tables"]
        .as_array_mut()
        .expect("table array")
        .retain(|table| table["kind"] != "skill");
    fixture.add_table(
        "GameData/Skill.bin",
        "skill",
        "Skill.msbt",
        &[("MSID_TestSkill", "MSID_TestSkill", "MSID_H_TestSkill")],
    );
    fixture.write_profile();
    let result = fixture.extract(Some("en"));
    assert!(!result.status.success());
    assert!(
        log(&result).contains("not a native entity identity"),
        "{}",
        log(&result)
    );
    assert!(!fixture.output.join("en/catalog.rkyv").exists());
}

#[test]
fn extraction_requires_a_profile_instead_of_inventing_identities() {
    let fixture = Fixture::new();
    let output = existing_output(&fixture);
    let result = fixture
        .command()
        .arg("--lang")
        .arg("en")
        .output()
        .expect("run without profile");
    assert!(!result.status.success());
    assert!(log(&result).contains("--profile"), "{}", log(&result));
    assert_preserved(&output);
}

#[test]
fn missing_language_fails_without_writing_another_language() {
    let fixture = Fixture::new();
    let result = fixture.extract(Some("de"));
    assert!(!result.status.success());
    assert_eq!(result.status.code(), Some(1), "{}", log(&result));
    assert!(
        log(&result).contains("language_not_found"),
        "{}",
        log(&result)
    );
    assert!(!fixture.output.join("en").exists());
    assert!(!fixture.output.join("zh").exists());
}

#[test]
fn reserved_common_language_preserves_existing_topology() {
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.rom.join("Msg/common")).expect("create reserved input language");
    fs::create_dir_all(fixture.output.join("common")).expect("create common output");
    let common = fixture.output.join("common/common.rkyv");
    fs::write(&common, b"existing common topology").expect("write topology sentinel");
    let result = fixture.extract(Some("common"));
    assert!(!result.status.success());
    assert!(
        log(&result).contains("unsafe_language_code"),
        "{}",
        log(&result)
    );
    assert_eq!(
        fs::read(&common).expect("read topology"),
        b"existing common topology"
    );
    assert_eq!(
        fs::read_dir(fixture.output.join("common"))
            .expect("list common output")
            .count(),
        1
    );
}

#[test]
fn malformed_message_resource_fails_before_replacing_catalog() {
    let fixture = Fixture::new();
    let output = existing_output(&fixture);
    fs::write(fixture.rom.join("Msg/en/Item.msbt"), b"not an MSBT file")
        .expect("write malformed resource");
    let result = fixture.extract(Some("en"));
    assert!(!result.status.success());
    assert_preserved(&output);
}

#[test]
fn unavailable_translation_retains_identity_without_fabricating_description() {
    let fixture = Fixture::new();
    fs::remove_file(fixture.rom.join("Msg/en/Item.msbt")).expect("remove translation resource");
    let result = fixture.extract(Some("en"));
    assert!(result.status.success(), "{}", log(&result));
    assert!(
        log(&result).contains("missing_message_resource"),
        "{}",
        log(&result)
    );
    let resolver = fixture.resolver("en");
    assert!(resolver.selectable_item_ids().contains(&id_hash(ITEM_ID)));
    assert_eq!(resolver.item_name(id_hash(ITEM_ID)), ITEM_ID);
    let texts = resolver.item_texts(id_hash(ITEM_ID));
    let help = texts
        .iter()
        .find(|text| text.role() == "help")
        .expect("missing help role is retained");
    assert_eq!(help.state(), CatalogTextState::MissingResource);
    assert_eq!(help.source_path(), Some("Item.msbt"));
    assert_eq!(help.label(), Some("MIID_H_ShieldsPortrait"));
    assert_eq!(help.raw(), None);
    assert_eq!(help.plain_text(), None);
}

#[test]
fn conflicting_table_rows_require_an_explicit_replacement_order() {
    let mut fixture = Fixture::new();
    fixture.add_table(
        "GameData/Item_P1.bin",
        "item",
        "Item.msbt",
        &[(
            ITEM_ID,
            "MIID_ShieldsPortrait",
            "MIID_H_ShieldsPortraitVariant",
        )],
    );
    fixture.write_profile();
    let failed = fixture.extract(Some("en"));
    assert!(!failed.status.success());
    assert!(
        log(&failed).contains("conflicting definition"),
        "{}",
        log(&failed)
    );
    assert!(!fixture.output.join("en/catalog.rkyv").exists());
    fixture.profile["tables"]
        .as_array_mut()
        .expect("table array")
        .last_mut()
        .expect("replacement table")["merge"] = "replace".into();
    fixture.write_profile();
    let result = fixture.extract(Some("en"));
    assert!(result.status.success(), "{}", log(&result));
    let resolver = fixture.resolver("en");
    assert_eq!(resolver.selectable_item_ids().len(), 2);
    let texts = resolver.item_texts(id_hash(ITEM_ID));
    let help = texts
        .iter()
        .find(|text| text.role() == "help")
        .expect("replacement help");
    assert_eq!(help.plain_text().as_deref(), Some("A different portrait."));
}

#[test]
fn kind_without_matching_usage_does_not_inherit_the_category() {
    let mut fixture = Fixture::new();
    fixture.profile["tables"][0]["item_categories"][0]["raw_usage"] = 27.into();
    fixture.write_profile();
    let result = fixture.extract(Some("en"));
    assert!(result.status.success(), "{}", log(&result));
    let resolver = fixture.resolver("en");
    assert_eq!(
        resolver
            .item_info(id_hash(ITEM_ID))
            .expect("item metadata")
            .item_kind(),
        ItemKind::Other
    );
    assert_eq!(
        resolver.item_classification(id_hash(ITEM_ID)),
        Some(CatalogClassificationRef::Unmapped)
    );
}

#[test]
fn duplicate_regional_languages_require_an_explicit_directory() {
    let mut fixture = Fixture::new();
    fs::rename(fixture.rom.join("Msg/en"), fixture.rom.join("Msg/USen"))
        .expect("rename first English region");
    let european = fixture.rom.join("Msg/EUen");
    fs::create_dir(&european).expect("create second English region");
    fs::write(
        european.join("Item.msbt"),
        msbt(&[("MIID_ShieldsPortrait", terminated("European portrait"))]),
    )
    .expect("write distinguishable European item name");
    let failed = fixture.extract(Some("en"));
    assert!(!failed.status.success());
    assert!(!fixture.output.join("en/catalog.rkyv").exists());
    fixture.profile["language_directories"] = json!({"en": "USen"});
    fixture.write_profile();
    let result = fixture.extract(Some("en"));
    assert!(result.status.success(), "{}", log(&result));
    assert_eq!(
        fixture.resolver("en").item_name(id_hash(ITEM_ID)),
        "Shield Portrait"
    );
}

#[test]
fn unrelated_regional_duplicates_do_not_block_requested_language() {
    let fixture = Fixture::new();
    fs::rename(fixture.rom.join("Msg/en"), fixture.rom.join("Msg/USen"))
        .expect("rename first English region");
    fs::create_dir(fixture.rom.join("Msg/EUen")).expect("create conflicting English region");
    let result = fixture.extract(Some("zh"));
    assert!(result.status.success(), "{}", log(&result));
    assert_eq!(
        fixture.resolver("zh").item_name(id_hash(ITEM_ID)),
        "盾的肖像画"
    );
    assert!(!fixture.output.join("en").exists());
}

#[cfg(unix)]
#[test]
fn message_metadata_errors_do_not_replace_existing_catalog() {
    let fixture = Fixture::new();
    let output = existing_output(&fixture);
    let message = fixture.rom.join("Msg/en/Item.msbt");
    fs::remove_file(&message).expect("remove original message file");
    std::os::unix::fs::symlink("Item.msbt", &message)
        .expect("create self-referencing message link");
    assert!(
        message.try_exists().is_err(),
        "fixture must raise a metadata error"
    );
    let result = fixture.extract(Some("en"));
    assert!(!result.status.success(), "{}", log(&result));
    assert_preserved(&output);
}
