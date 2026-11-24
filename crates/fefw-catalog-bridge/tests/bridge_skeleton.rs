use fefw_catalog_bridge::{
    ASSETS_RULE_ARCHIVE_PATH, ASSETS_RULE_SCHEMA_ID, ASSETS_RULE_SCHEMA_VERSION,
    CORE_RULE_SCHEMA_ID, CORE_RULE_SCHEMA_VERSION, CatalogBridge, CatalogBridgeError,
};

#[test]
fn w0_bridge_registration_is_implemented() {
    let bridge = CatalogBridge::new();
    assert!(bridge.converter_implemented());
    let _ = CatalogBridgeError::NotImplemented;
    assert_eq!(ASSETS_RULE_SCHEMA_ID, "fefw.assets.editor-rules");
    assert_eq!(ASSETS_RULE_SCHEMA_VERSION, 1);
    assert_eq!(CORE_RULE_SCHEMA_ID, "edr.core.rules");
    assert_eq!(CORE_RULE_SCHEMA_VERSION, 1);
    assert_eq!(ASSETS_RULE_ARCHIVE_PATH, "common/editor_rules.rkyv");
}
