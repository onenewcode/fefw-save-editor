//! Single assets-to-core rule converter.

use fefw_assets::catalog::{
    AssetsCatalogFingerprint, CatalogCapabilityReason, CatalogItemCapability, CatalogRuleEvidence,
    CatalogStackability, CatalogWriteAccess,
};
use fefw_core::domain::{
    CatalogFingerprint, ConvoyTopology, EditAction, EvidenceLevel, EvidenceProfile, FormatFamily,
    ScopeId, StackHome, Stackability, StackabilityUnknownReason,
};

use crate::error::CatalogBridgeError;
use crate::{
    ASSETS_RULE_SCHEMA_ID, ASSETS_RULE_SCHEMA_VERSION, CORE_RULE_SCHEMA_ID,
    CORE_RULE_SCHEMA_VERSION,
};

/// Input to the one registered assets-to-core converter.
///
/// The caller obtains item capabilities from an assets catalog snapshot and
/// supplies the archive identity captured with that snapshot. Localized names
/// are intentionally absent from this value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogRuleInput {
    pub schema_id: String,
    pub schema_version: u32,
    pub core_schema_id: String,
    pub core_schema_version: u32,
    pub build: String,
    pub save_version: Option<u32>,
    pub format_family: FormatFamily,
    pub codec_version: u16,
    pub scope: ScopeId,
    pub observed_slot_count: Option<u16>,
    pub assets_fingerprint: AssetsCatalogFingerprint,
    pub expected_core_fingerprint: Option<CatalogFingerprint>,
    pub evidence: CatalogRuleEvidence,
    pub items: Vec<CatalogItemCapability>,
}

/// Converted topology and the source fingerprint used for drift checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogRuleOutput {
    pub topology: ConvoyTopology,
    pub assets_fingerprint: AssetsCatalogFingerprint,
    pub core_fingerprint: CatalogFingerprint,
}

/// Converts one validated language-free catalog input into core topology rules.
///
/// The converter validates schema identity, maps every explicit `Unknown` value,
/// delegates home/capacity invariants to the canonical topology, and checks an
/// optional expected fingerprint before returning the result.
pub fn convert(input: CatalogRuleInput) -> Result<CatalogRuleOutput, CatalogBridgeError> {
    if input.schema_id != ASSETS_RULE_SCHEMA_ID {
        return Err(CatalogBridgeError::SchemaId {
            expected: ASSETS_RULE_SCHEMA_ID,
            actual: input.schema_id,
        });
    }
    if input.schema_version != ASSETS_RULE_SCHEMA_VERSION {
        return Err(CatalogBridgeError::SchemaVersion {
            expected: ASSETS_RULE_SCHEMA_VERSION,
            actual: input.schema_version,
        });
    }
    if input.core_schema_id != CORE_RULE_SCHEMA_ID {
        return Err(CatalogBridgeError::CoreSchemaId {
            expected: CORE_RULE_SCHEMA_ID,
            actual: input.core_schema_id,
        });
    }
    if input.core_schema_version != CORE_RULE_SCHEMA_VERSION {
        return Err(CatalogBridgeError::CoreSchemaVersion {
            expected: CORE_RULE_SCHEMA_VERSION,
            actual: input.core_schema_version,
        });
    }

    let validation = map_evidence(input.evidence);
    let core_fingerprint = CatalogFingerprint::from_u64(input.assets_fingerprint.as_u64());
    let mut profile = EvidenceProfile::new(
        input.build,
        input.save_version,
        input.format_family,
        input.codec_version,
        input.scope,
        core_fingerprint,
        validation,
    );
    for action in EditAction::ALL {
        profile = profile.with_action_evidence(action, validation);
    }

    let mut seen_ids = std::collections::BTreeSet::new();
    let mut item_rules = Vec::with_capacity(input.items.len());
    for item in input.items {
        if !seen_ids.insert(item.item_hash) {
            return Err(CatalogBridgeError::DuplicateItem {
                item_hash: item.item_hash,
            });
        }
        if item.write_access == CatalogWriteAccess::Writable && !item.evidence.can_admit_writes() {
            return Err(CatalogBridgeError::CapabilityEvidenceMismatch {
                item_hash: item.item_hash,
            });
        }
        item_rules.push((item.item_hash, map_stackability(item.stackability)));
    }

    let topology = ConvoyTopology::try_new_131072(profile, input.observed_slot_count, item_rules)
        .map_err(map_topology_error)?;
    let actual_fingerprint = topology.rule_fingerprint();
    if let Some(expected) = input.expected_core_fingerprint
        && expected != actual_fingerprint
    {
        return Err(CatalogBridgeError::FingerprintMismatch {
            expected: expected.to_string(),
            actual: actual_fingerprint.to_string(),
        });
    }

    Ok(CatalogRuleOutput {
        topology,
        assets_fingerprint: input.assets_fingerprint,
        core_fingerprint: actual_fingerprint,
    })
}

const _: fn(CatalogRuleInput) -> Result<CatalogRuleOutput, CatalogBridgeError> = convert;

fn map_stackability(stackability: CatalogStackability) -> Stackability {
    match stackability {
        CatalogStackability::Regular => Stackability::Regular,
        CatalogStackability::Stack {
            home_ordinal,
            home_slot,
            capacity,
        } => Stackability::Stack {
            home: StackHome::new(home_ordinal, home_slot),
            capacity,
        },
        CatalogStackability::Unknown(reason) => Stackability::Unknown {
            reason: match reason {
                CatalogCapabilityReason::RuleMetadataUnavailable
                | CatalogCapabilityReason::UnknownItem => {
                    StackabilityUnknownReason::MissingCatalogRule
                }
                CatalogCapabilityReason::UnverifiedEvidence { .. } => {
                    StackabilityUnknownReason::UnverifiedRule
                }
                _ => StackabilityUnknownReason::MissingCatalogRule,
            },
        },
    }
}

fn map_evidence(evidence: CatalogRuleEvidence) -> EvidenceLevel {
    match evidence {
        CatalogRuleEvidence::Unknown => EvidenceLevel::Unknown,
        CatalogRuleEvidence::Inferred => EvidenceLevel::Inferred,
        CatalogRuleEvidence::SourceConfirmed => EvidenceLevel::SourceConfirmed,
        CatalogRuleEvidence::SampleValidated => EvidenceLevel::SampleValidated,
        CatalogRuleEvidence::GameValidated => EvidenceLevel::GameValidated,
    }
}

fn map_topology_error(error: fefw_core::domain::TopologyError) -> CatalogBridgeError {
    match error {
        fefw_core::domain::TopologyError::InvalidStackHome {
            item_hash,
            ordinal,
            slot,
            expected_slot,
        } => CatalogBridgeError::InvalidHome {
            item_hash,
            ordinal,
            slot,
            expected_slot,
        },
        fefw_core::domain::TopologyError::DuplicateStackHome { ordinal, slot } => {
            CatalogBridgeError::DuplicateHome { ordinal, slot }
        }
        fefw_core::domain::TopologyError::DuplicateItem { item_hash } => {
            CatalogBridgeError::DuplicateItem { item_hash }
        }
        fefw_core::domain::TopologyError::InvalidStackCapacity {
            item_hash,
            capacity,
            max,
        } => CatalogBridgeError::InvalidCapacity {
            item_hash,
            capacity,
            max,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fefw_assets::catalog::{CatalogCapabilityReason, CatalogItemCapability, ItemKind};

    fn item(hash: u32, stackability: CatalogStackability) -> CatalogItemCapability {
        CatalogItemCapability {
            item_hash: hash,
            kind: ItemKind::Other,
            stackability,
            write_access: CatalogWriteAccess::Unknown,
            evidence: CatalogRuleEvidence::Unknown,
            reason: CatalogCapabilityReason::RuleMetadataUnavailable,
        }
    }

    fn input(items: Vec<CatalogItemCapability>) -> CatalogRuleInput {
        CatalogRuleInput {
            schema_id: ASSETS_RULE_SCHEMA_ID.to_string(),
            schema_version: ASSETS_RULE_SCHEMA_VERSION,
            core_schema_id: CORE_RULE_SCHEMA_ID.to_string(),
            core_schema_version: CORE_RULE_SCHEMA_VERSION,
            build: "1.1.1".to_string(),
            save_version: Some(131_072),
            format_family: FormatFamily::Transporter999Plus330,
            codec_version: 1,
            scope: ScopeId::main_transporter(),
            observed_slot_count: Some(1329),
            assets_fingerprint: AssetsCatalogFingerprint::from_u64(0x1234),
            expected_core_fingerprint: None,
            evidence: CatalogRuleEvidence::SampleValidated,
            items,
        }
    }

    #[test]
    fn converts_regular_stack_and_unknown_without_guessing() {
        let output = convert(input(vec![
            item(1, CatalogStackability::Regular),
            item(
                2,
                CatalogStackability::Stack {
                    home_ordinal: 3,
                    home_slot: 1002,
                    capacity: 99,
                },
            ),
            item(
                3,
                CatalogStackability::Unknown(CatalogCapabilityReason::UnknownItem),
            ),
        ]))
        .expect("valid catalog input converts");

        assert_eq!(output.topology.stackability(1), Stackability::Regular);
        assert!(matches!(
            output.topology.stackability(3),
            Stackability::Unknown { .. }
        ));
        assert_eq!(
            output.topology.profile().catalog_fingerprint,
            CatalogFingerprint::from_u64(output.assets_fingerprint.as_u64())
        );
    }

    #[test]
    fn rejects_schema_and_version_mismatch() {
        let mut wrong_id = input(Vec::new());
        wrong_id.schema_id = "other".to_string();
        assert!(matches!(
            convert(wrong_id),
            Err(CatalogBridgeError::SchemaId { .. })
        ));

        let mut wrong_version = input(Vec::new());
        wrong_version.schema_version += 1;
        assert!(matches!(
            convert(wrong_version),
            Err(CatalogBridgeError::SchemaVersion { .. })
        ));

        let mut wrong_core_id = input(Vec::new());
        wrong_core_id.core_schema_id = "other-core".to_string();
        assert!(matches!(
            convert(wrong_core_id),
            Err(CatalogBridgeError::CoreSchemaId { .. })
        ));
    }

    #[test]
    fn rejects_fingerprint_mismatch_and_invalid_home() {
        let mut wrong_fingerprint = input(Vec::new());
        wrong_fingerprint.expected_core_fingerprint = Some(CatalogFingerprint::from_u64(42));
        assert!(matches!(
            convert(wrong_fingerprint),
            Err(CatalogBridgeError::FingerprintMismatch { .. })
        ));

        let invalid_home = input(vec![item(
            9,
            CatalogStackability::Stack {
                home_ordinal: 0,
                home_slot: 1000,
                capacity: 1,
            },
        )]);
        assert!(matches!(
            convert(invalid_home),
            Err(CatalogBridgeError::InvalidHome { .. })
        ));
    }
}
