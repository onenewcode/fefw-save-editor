#[path = "../src/game_data.rs"]
mod game_data;

use game_data::GameDataLayout;

#[test]
fn disk_layout_profiles_require_complete_explicit_regions() {
    let json = r#"{
        "descriptor_range": {"start": 32, "end": 64},
        "row_range": {"start": 64, "end": 96},
        "row_size": 32,
        "row_count": 1,
        "string_range": {"start": 96, "end": 128},
        "pointer_base": 32,
        "key_offset": 8,
        "string_types": ["fixture_text_ref"]
    }"#;
    let layout: GameDataLayout = serde_json::from_str(json).expect("explicit profile deserializes");
    assert_eq!(layout.descriptor_range, 32..64);
    assert_eq!(layout.string_types, ["fixture_text_ref"]);

    let mut value: serde_json::Value = serde_json::from_str(json).expect("fixture JSON");
    value["runtime_offset"] = 0x48.into();
    assert!(serde_json::from_value::<GameDataLayout>(value).is_err());
    assert!(serde_json::from_str::<GameDataLayout>(r#"{"row_size":32}"#).is_err());
}
