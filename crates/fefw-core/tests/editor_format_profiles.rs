use fefw_core::domain::convoy_topology::{
    ActionCapability, CapabilityAccess, CapabilityReason, CatalogFingerprint, ConvoyLayoutState,
    ConvoyTopology, EditAction, EvidenceLevel, EvidenceProfile, FormatFamily, PayloadPath,
    REGULAR_SLOTS_131072, STACK_CAPACITY_131072, STACK_SLOTS_131072, ScopeId, StackHome,
    Stackability, StackabilityUnknownReason, TOTAL_SLOTS_131072, TopologyError,
};

fn fingerprint() -> CatalogFingerprint {
    CatalogFingerprint::from_u64(0xA11C_E5C0_DEC0_DE01)
}

fn confirmed_profile() -> EvidenceProfile {
    EvidenceProfile::source_confirmed_131072(fingerprint())
}

fn game_validated_profile() -> EvidenceProfile {
    let mut profile = EvidenceProfile::new(
        "1.1.1",
        Some(131_072),
        FormatFamily::Transporter999Plus330,
        1,
        ScopeId::main_transporter(),
        fingerprint(),
        EvidenceLevel::GameValidated,
    );
    for action in EditAction::ALL {
        profile = profile.with_action_evidence(action, EvidenceLevel::GameValidated);
    }
    profile
}

fn stack_rule(item_hash: u32, ordinal: u16) -> (u32, Stackability) {
    (
        item_hash,
        Stackability::Stack {
            home: StackHome::new(ordinal, REGULAR_SLOTS_131072 + ordinal),
            capacity: STACK_CAPACITY_131072,
        },
    )
}

#[test]
fn layout_131072_has_999_regular_and_330_fixed_stack_homes() {
    let topology = ConvoyTopology::try_new_131072(
        confirmed_profile(),
        Some(TOTAL_SLOTS_131072),
        [
            (0x1000_0001, Stackability::Regular),
            stack_rule(0x2000_0001, 0),
            stack_rule(0x2000_0002, 329),
        ],
    )
    .expect("valid 131072 topology");

    assert_eq!(topology.regular_slots(), 999);
    assert_eq!(topology.stack_slots(), 330);
    assert_eq!(topology.expected_slots(), 1329);
    assert_eq!(topology.homes().len(), usize::from(STACK_SLOTS_131072));
    assert_eq!(topology.stack_home(0), Some(StackHome::new(0, 999)));
    assert_eq!(topology.stack_home(329), Some(StackHome::new(329, 1328)));
    assert_eq!(
        topology.layout_state(),
        ConvoyLayoutState::Initialized {
            observed_slots: TOTAL_SLOTS_131072
        }
    );
    assert_eq!(topology.stackability(0x1000_0001), Stackability::Regular);
    assert!(matches!(
        topology.stackability(0x2000_0002),
        Stackability::Stack {
            home: StackHome { .. },
            capacity: 999
        }
    ));

    let capability = topology.scope_capability();
    assert_eq!(capability.access, CapabilityAccess::ReadOnly);
    for action in [
        EditAction::Set,
        EditAction::Add,
        EditAction::Replace,
        EditAction::Remove,
        EditAction::Batch,
        EditAction::Repair,
    ] {
        assert!(
            !capability.allows(action),
            "source-confirmed 131072 must not be writable without sample/game validation"
        );
    }
}

#[test]
fn wrong_home_is_rejected() {
    let error = ConvoyTopology::try_new_131072(
        confirmed_profile(),
        Some(TOTAL_SLOTS_131072),
        [(
            0x2000_0001,
            Stackability::Stack {
                home: StackHome::new(0, 1000),
                capacity: STACK_CAPACITY_131072,
            },
        )],
    )
    .expect_err("a home must equal 999 + ordinal");

    assert_eq!(
        error,
        TopologyError::InvalidStackHome {
            item_hash: 0x2000_0001,
            ordinal: 0,
            slot: 1000,
            expected_slot: 999,
        }
    );
}

#[test]
fn duplicate_home_is_rejected() {
    let error = ConvoyTopology::try_new_131072(
        confirmed_profile(),
        Some(TOTAL_SLOTS_131072),
        [stack_rule(0x2000_0001, 7), stack_rule(0x2000_0002, 7)],
    )
    .expect_err("two items cannot share a fixed home");

    assert_eq!(
        error,
        TopologyError::DuplicateStackHome {
            ordinal: 7,
            slot: 1006,
        }
    );
}

#[test]
fn uninitialized_count_is_read_only() {
    let topology =
        ConvoyTopology::try_new_131072(confirmed_profile(), Some(0), [stack_rule(0x2000_0001, 0)])
            .expect("valid declared layout with an uninitialized observed count");

    assert_eq!(
        topology.layout_state(),
        ConvoyLayoutState::Uninitialized { observed_slots: 0 }
    );
    let capability = topology.scope_capability();
    assert_eq!(
        capability.reason,
        CapabilityReason::Uninitialized { observed_slots: 0 }
    );
    assert_eq!(
        capability.action(EditAction::Add).access(),
        CapabilityAccess::ReadOnly
    );
    assert!(!capability.action(EditAction::Add).allows_write());
}

#[test]
fn anomalous_count_is_read_only() {
    let topology = ConvoyTopology::try_new_131072(
        confirmed_profile(),
        Some(TOTAL_SLOTS_131072 - 1),
        [stack_rule(0x2000_0001, 0)],
    )
    .expect("an anomalous observed count is represented, not normalized");

    assert_eq!(
        topology.layout_state(),
        ConvoyLayoutState::Anomalous {
            observed_slots: TOTAL_SLOTS_131072 - 1,
            expected_slots: TOTAL_SLOTS_131072,
        }
    );
    let capability = topology.scope_capability();
    assert_eq!(
        capability.reason,
        CapabilityReason::Anomalous {
            observed_slots: TOTAL_SLOTS_131072 - 1,
            expected_slots: TOTAL_SLOTS_131072,
        }
    );
    for action in EditAction::ALL {
        if action != EditAction::Read {
            assert!(!capability.allows(action));
        }
    }
}

#[test]
fn unknown_profile_is_unknown_and_never_defaults_to_stack() {
    let topology = ConvoyTopology::try_new_131072(EvidenceProfile::unknown(), None, Vec::new())
        .expect("unknown profile can be represented");

    assert!(matches!(
        topology.stackability(0x2000_0001),
        Stackability::Unknown {
            reason: StackabilityUnknownReason::UnknownProfile
        }
    ));
    let capability = topology.scope_capability();
    assert_eq!(capability.access, CapabilityAccess::Unknown);
    assert_eq!(capability.reason, CapabilityReason::UnknownProfile);
    assert_eq!(
        capability.action(EditAction::Add).access(),
        CapabilityAccess::Unknown
    );
    assert!(!capability.action(EditAction::Add).allows_write());
}

#[test]
fn known_profile_without_catalog_rule_stays_unknown() {
    let topology =
        ConvoyTopology::try_new_131072(confirmed_profile(), Some(TOTAL_SLOTS_131072), Vec::new())
            .expect("valid empty rule set");

    assert!(matches!(
        topology.stackability(0xDEAD_BEEF),
        Stackability::Unknown {
            reason: StackabilityUnknownReason::MissingCatalogRule
        }
    ));
}

#[test]
fn rule_fingerprint_changes_with_home_and_catalog_fingerprint() {
    let base = ConvoyTopology::try_new_131072(
        confirmed_profile(),
        Some(TOTAL_SLOTS_131072),
        [stack_rule(0x2000_0001, 0)],
    )
    .expect("base topology");
    let different_home = ConvoyTopology::try_new_131072(
        confirmed_profile(),
        Some(TOTAL_SLOTS_131072),
        [stack_rule(0x2000_0001, 1)],
    )
    .expect("topology with a different home");
    let different_catalog = ConvoyTopology::try_new_131072(
        EvidenceProfile::source_confirmed_131072(CatalogFingerprint::from_u64(
            0x55AA_55AA_55AA_55AA,
        )),
        Some(TOTAL_SLOTS_131072),
        [stack_rule(0x2000_0001, 0)],
    )
    .expect("topology with a different catalog fingerprint");

    assert_ne!(base.rule_fingerprint(), different_home.rule_fingerprint());
    assert_ne!(
        base.rule_fingerprint(),
        different_catalog.rule_fingerprint()
    );
}

#[test]
fn scope_identity_distinguishes_main_and_embedded_payloads() {
    let main = ScopeId::main_transporter();
    let embedded = ScopeId::embedded_block(0x1234_5678, 2, "Transporter", [7, 11]);

    assert!(main.is_known());
    assert!(embedded.is_known());
    assert_eq!(main.payload(), PayloadPath::Main);
    assert_eq!(embedded.payload(), PayloadPath::embedded(0x1234_5678, 2));
    assert_ne!(main, embedded);
    assert_ne!(main.canonical_bytes(), embedded.canonical_bytes());
}

#[test]
fn unknown_catalog_fingerprint_stays_unknown_and_read_only() {
    let profile = EvidenceProfile::source_confirmed_131072(CatalogFingerprint::UNKNOWN);
    let topology = ConvoyTopology::try_new_131072(
        profile,
        Some(TOTAL_SLOTS_131072),
        [stack_rule(0x2000_0001, 0)],
    )
    .expect("unknown catalog identity is representable");

    assert!(matches!(
        topology.stackability(0x2000_0001),
        Stackability::Unknown {
            reason: StackabilityUnknownReason::UnknownCatalogFingerprint
        }
    ));
    let capability = topology.scope_capability();
    assert_eq!(capability.access, CapabilityAccess::ReadOnly);
    assert_eq!(
        capability.reason,
        CapabilityReason::UnknownCatalogFingerprint
    );
    assert!(!capability.action(EditAction::Add).allows_write());
}

#[test]
fn missing_build_identity_stays_unknown_and_read_only() {
    let mut profile = confirmed_profile();
    profile.build.clear();
    let topology = ConvoyTopology::try_new_131072(
        profile,
        Some(TOTAL_SLOTS_131072),
        [stack_rule(0x2000_0001, 0)],
    )
    .expect("missing build identity is representable");

    assert!(matches!(
        topology.stackability(0x2000_0001),
        Stackability::Unknown {
            reason: StackabilityUnknownReason::IncompleteProfile
        }
    ));
    assert_eq!(
        topology.scope_capability().reason,
        CapabilityReason::UnsupportedBuild
    );
    assert_eq!(
        topology
            .scope_capability()
            .action(EditAction::Read)
            .access(),
        CapabilityAccess::Unknown
    );
}

#[test]
fn unverified_action_evidence_keeps_rule_unknown() {
    let profile =
        game_validated_profile().with_action_evidence(EditAction::Add, EvidenceLevel::Unknown);
    let topology = ConvoyTopology::try_new_131072(
        profile,
        Some(TOTAL_SLOTS_131072),
        [stack_rule(0x2000_0001, 0)],
    )
    .expect("unverified action evidence is representable");

    assert!(matches!(
        topology.stackability(0x2000_0001),
        Stackability::Unknown {
            reason: StackabilityUnknownReason::UnverifiedRule
        }
    ));
    assert!(matches!(
        topology.scope_capability().action(EditAction::Add).reason(),
        CapabilityReason::EvidenceRequired {
            action: EditAction::Add,
            actual: EvidenceLevel::Unknown
        }
    ));
}

#[test]
fn game_validated_profile_admits_each_write_action() {
    let topology = ConvoyTopology::try_new_131072(
        game_validated_profile(),
        Some(TOTAL_SLOTS_131072),
        [stack_rule(0x2000_0001, 0)],
    )
    .expect("game-validated profile");
    let capability = topology.scope_capability();

    assert_eq!(capability.access, CapabilityAccess::Writable);
    for action in EditAction::ALL {
        if action != EditAction::Read {
            assert!(capability.action(action).allows_write(), "{action:?}");
        }
    }
}

#[test]
fn action_capability_cannot_grant_write_without_game_validation() {
    let capability = ActionCapability::new(
        EditAction::Add,
        CapabilityAccess::Writable,
        CapabilityReason::Verified,
        EvidenceLevel::SampleValidated,
    );

    assert_eq!(capability.access(), CapabilityAccess::ReadOnly);
    assert!(matches!(
        capability.reason(),
        CapabilityReason::EvidenceRequired {
            action: EditAction::Add,
            actual: EvidenceLevel::SampleValidated
        }
    ));
    assert!(!capability.allows_write());
}

#[test]
fn rule_fingerprint_changes_with_scope_version_build_and_codec() {
    let base = ConvoyTopology::try_new_131072(
        confirmed_profile(),
        Some(TOTAL_SLOTS_131072),
        [stack_rule(0x2000_0001, 0)],
    )
    .expect("base topology");

    let mut embedded_profile = confirmed_profile();
    embedded_profile.scope = ScopeId::embedded_block(0x1234_5678, 1, "Transporter", []);
    let embedded = ConvoyTopology::try_new_131072(
        embedded_profile,
        Some(TOTAL_SLOTS_131072),
        [stack_rule(0x2000_0001, 0)],
    )
    .expect("embedded scope topology");

    let mut versioned_profile = confirmed_profile();
    versioned_profile.save_version = Some(131_073);
    versioned_profile.build = "1.1.2".to_owned();
    versioned_profile.codec_version = 2;
    let versioned = ConvoyTopology::try_new_131072(
        versioned_profile,
        Some(TOTAL_SLOTS_131072),
        [stack_rule(0x2000_0001, 0)],
    )
    .expect("versioned topology");

    assert_ne!(base.rule_fingerprint(), embedded.rule_fingerprint());
    assert_ne!(base.rule_fingerprint(), versioned.rule_fingerprint());
}

#[test]
fn duplicate_item_identity_is_rejected() {
    let error = ConvoyTopology::try_new_131072(
        confirmed_profile(),
        Some(TOTAL_SLOTS_131072),
        [
            (0x2000_0001, Stackability::Regular),
            (0x2000_0001, Stackability::Regular),
        ],
    )
    .expect_err("duplicate item identities must not be overwritten");

    assert_eq!(
        error,
        TopologyError::DuplicateItem {
            item_hash: 0x2000_0001
        }
    );
}
